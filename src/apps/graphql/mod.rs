use crate::apps::rest::{add_token_endpoints, apply_route_layers, auth};
use crate::core::{execute_steps, execute_steps_with_auth, AppState};
use crate::rune_ast::Value as RuneValue;
use crate::util::{log, LogLevel};
use async_graphql::dynamic::{
    Field, FieldFuture, FieldValue, InputValue, Object, Scalar, Schema, TypeRef,
};
use async_graphql::http::{playground_source, GraphQLPlaygroundConfig};
use async_graphql_axum::{GraphQLRequest, GraphQLResponse};
use axum::{
    response::IntoResponse,
    routing::{get, post},
    Extension, Router,
};
use std::collections::HashMap;
use tower_http::cors::{Any, CorsLayer};

fn check_resolver_auth(
    auth_ctx: Option<&auth::AuthContext>,
    required_roles: &[String],
    required_scopes: &[String],
) -> Result<(), async_graphql::Error> {
    if required_roles.is_empty() && required_scopes.is_empty() {
        return Ok(());
    }
    let Some(ctx) = auth_ctx.filter(|c| c.authenticated) else {
        return Err(async_graphql::Error::new("Unauthorized"));
    };
    if !required_roles.is_empty() && !required_roles.iter().any(|r| ctx.roles.contains(r)) {
        return Err(async_graphql::Error::new(format!(
            "Forbidden: missing required role ({})",
            required_roles.join(" or ")
        )));
    }
    if !required_scopes.is_empty() {
        let missing: Vec<&String> = required_scopes
            .iter()
            .filter(|s| !ctx.scopes.contains(*s))
            .collect();
        if !missing.is_empty() {
            return Err(async_graphql::Error::new(format!(
                "Forbidden: missing required scope(s): {}",
                missing
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
    }
    Ok(())
}

pub async fn build_graphql_router(state: AppState) -> Router {
    // Memory initialization moved to core::initialize_memory_from_doc
    crate::core::initialize_memory_from_doc(&state.doc, &state.path).await;

    // 2. Build Schema
    let mut query_object = Object::new("Query");
    let mut mutation_object = Object::new("Mutation");

    // Pre-calculate schemas for easy access
    let schemas = state.schemas.clone();

    // Helper to map Rune Schema to GraphQL Type
    fn map_type(rune_type: &str) -> TypeRef {
        match rune_type {
            "number" => TypeRef::named_nn(TypeRef::FLOAT),
            "string" => TypeRef::named_nn(TypeRef::STRING),
            "bool" => TypeRef::named_nn(TypeRef::BOOLEAN),
            _ => TypeRef::named_nn(rune_type),
        }
    }

    let mutation_has_fields = state.doc.sections.iter().any(|s| {
        s.path.len() >= 2 && &s.path[0..2] == vec!["GraphQL", "Mutation"] && !s.series.is_empty()
    });

    let mut schema_builder = if mutation_has_fields {
        Schema::build("Query", Some("Mutation"), None)
    } else {
        Schema::build("Query", None, None)
    };

    // Register all schemas as GraphQL Objects
    for (name, section) in schemas.iter() {
        let mut obj = Object::new(name);
        for (field_name, field_type) in &section.kv {
            let type_name = field_type.as_str().unwrap_or("string").to_string();
            obj = obj.field(Field::new(field_name, map_type(&type_name), |ctx| {
                FieldFuture::new(async move {
                    let parent = ctx.parent_value.as_value().unwrap();
                    let field_name = ctx.field().name();
                    let val = match parent {
                        async_graphql::Value::Object(map) => map
                            .get(field_name)
                            .cloned()
                            .unwrap_or(async_graphql::Value::Null),
                        _ => async_graphql::Value::Null,
                    };
                    Ok(Some(FieldValue::from(val)))
                })
            }));
        }
        schema_builder = schema_builder.register(obj);
    }

    // Register Queries
    for query_section in state
        .doc
        .sections
        .iter()
        .filter(|s| s.path.len() >= 2 && &s.path[0..2] == vec!["GraphQL", "Query"])
    {
        for (field_name, field_value) in &query_section.series {
            let mut name = field_name.clone();
            let mut arg_defs = Vec::new();
            if let Some(pos) = field_name.find('(') {
                name = field_name[..pos].trim().to_string();
                let args_str = &field_name[pos + 1..field_name.len() - 1];
                for arg_part in args_str.split(',') {
                    let parts: Vec<&str> = arg_part.split(':').map(|s| s.trim()).collect();
                    if parts.len() == 2 {
                        arg_defs.push((parts[0].to_string(), parts[1].to_string()));
                    }
                }
            }

            // Infer return type
            let return_type = if query_section.path.len() > 2 {
                TypeRef::named_nn(query_section.path[2].clone())
            } else if name.ends_with('s') {
                // Plural: treat as list, auto uppercase first char
                let singular = name.trim_end_matches('s');
                let type_name = format!("{}{}", singular[..1].to_uppercase(), &singular[1..]);
                TypeRef::named_nn_list_nn(&type_name)
            } else {
                let type_name = format!("{}{}", name[..1].to_uppercase(), &name[1..]);
                TypeRef::named_nn(&type_name)
            };

            let steps = field_value.clone();
            let state_clone = state.clone();
            let arg_defs_clone = arg_defs.clone();
            let req_roles = auth::string_list(query_section.kv.get("roles"));
            let req_scopes = auth::string_list(query_section.kv.get("scopes"));

            let mut field = Field::new(name, return_type, move |ctx| {
                let steps = steps.clone();
                let state_clone = state_clone.clone();
                let arg_defs = arg_defs_clone.clone();
                let req_roles = req_roles.clone();
                let req_scopes = req_scopes.clone();
                FieldFuture::new(async move {
                    let auth_ctx = ctx.data_opt::<auth::AuthContext>().cloned();
                    check_resolver_auth(auth_ctx.as_ref(), &req_roles, &req_scopes)?;
                    let auth_json = auth_ctx.map(|c| c.to_json());
                    let mut path_params = HashMap::new();
                    for (arg_name, _arg_type) in &arg_defs {
                        if let Some(val) = ctx.args.get(arg_name) {
                            let v = val.as_value();
                            let s = match v {
                                async_graphql::Value::String(s) => s.clone(),
                                _ => v.to_string().trim_matches('"').to_string(),
                            };
                            log(
                                LogLevel::Debug,
                                &format!("GraphQL Arg (Query): {} = {}", arg_name, s),
                            );
                            path_params.insert(arg_name.clone(), s);
                        }
                    }

                    log(
                        LogLevel::Debug,
                        &format!("Executing GraphQL Query steps: {:?}", steps),
                    );
                    let (_code, resp) = execute_steps_with_auth(
                        state_clone,
                        steps,
                        None,
                        Some(path_params),
                        auth_json,
                    )
                    .await;
                    log(LogLevel::Debug, &format!("GraphQL Query Resp: {}", resp));
                    let json_res: serde_json::Value =
                        serde_json::from_str(&resp).unwrap_or(serde_json::Value::String(resp));
                    let gql_val = async_graphql::Value::from_json(json_res)
                        .unwrap_or(async_graphql::Value::Null);
                    Ok(Some(FieldValue::from(gql_val)))
                })
            });

            for (arg_name, arg_type) in &arg_defs {
                field = field.argument(InputValue::new(arg_name, map_type(arg_type)));
            }

            query_object = query_object.field(field);
        }
    }

    // Register Mutations
    for mutation_section in state
        .doc
        .sections
        .iter()
        .filter(|s| s.path.len() >= 2 && &s.path[0..2] == vec!["GraphQL", "Mutation"])
    {
        for (field_name, field_value) in &mutation_section.series {
            let mut name = field_name.clone();
            let mut arg_defs = Vec::new();
            if let Some(pos) = field_name.find('(') {
                name = field_name[..pos].trim().to_string();
                let args_str = &field_name[pos + 1..field_name.len() - 1];
                for arg_part in args_str.split(',') {
                    let parts: Vec<&str> = arg_part.split(':').map(|s| s.trim()).collect();
                    if parts.len() == 2 {
                        arg_defs.push((parts[0].to_string(), parts[1].to_string()));
                    }
                }
            }

            // Infer return type
            let return_type = if mutation_section.path.len() > 2 {
                TypeRef::named_nn(mutation_section.path[2].clone())
            } else {
                TypeRef::named_nn("JSON")
            };

            let steps = field_value.clone();
            let state_clone = state.clone();
            let arg_defs_clone = arg_defs.clone();
            let req_roles = auth::string_list(mutation_section.kv.get("roles"));
            let req_scopes = auth::string_list(mutation_section.kv.get("scopes"));

            let mut field = Field::new(name, return_type, move |ctx| {
                let steps = steps.clone();
                let state_clone = state_clone.clone();
                let arg_defs = arg_defs_clone.clone();
                let req_roles = req_roles.clone();
                let req_scopes = req_scopes.clone();
                FieldFuture::new(async move {
                    let auth_ctx = ctx.data_opt::<auth::AuthContext>().cloned();
                    check_resolver_auth(auth_ctx.as_ref(), &req_roles, &req_scopes)?;
                    let auth_json = auth_ctx.map(|c| c.to_json());
                    let mut path_params = HashMap::new();
                    for (arg_name, _arg_type) in &arg_defs {
                        if let Some(val) = ctx.args.get(arg_name) {
                            let v = val.as_value();
                            let s = match v {
                                async_graphql::Value::String(s) => s.clone(),
                                _ => v.to_string().trim_matches('"').to_string(),
                            };
                            log(
                                LogLevel::Debug,
                                &format!("GraphQL Arg (Mutation): {} = {}", arg_name, s),
                            );
                            path_params.insert(arg_name.clone(), s);
                        }
                    }

                    log(
                        LogLevel::Debug,
                        &format!("Executing GraphQL Mutation steps: {:?}", steps),
                    );
                    let (_code, resp) = execute_steps_with_auth(
                        state_clone,
                        steps,
                        None,
                        Some(path_params),
                        auth_json,
                    )
                    .await;
                    log(LogLevel::Debug, &format!("GraphQL Mutation Resp: {}", resp));
                    let json_res: serde_json::Value =
                        serde_json::from_str(&resp).unwrap_or(serde_json::Value::String(resp));
                    let gql_val = async_graphql::Value::from_json(json_res)
                        .unwrap_or(async_graphql::Value::Null);
                    Ok(Some(FieldValue::from(gql_val)))
                })
            });

            for (arg_name, arg_type) in &arg_defs {
                field = field.argument(InputValue::new(arg_name, map_type(arg_type)));
            }

            mutation_object = mutation_object.field(field);
        }
    }

    // Add health and execute to query for backward compatibility
    query_object = query_object.field(Field::new(
        "health",
        TypeRef::named_nn(TypeRef::STRING),
        |_| FieldFuture::new(async { Ok(Some(FieldValue::value("OK"))) }),
    ));

    let state_clone = state.clone();
    query_object = query_object.field(
        Field::new("execute", TypeRef::named_nn(TypeRef::STRING), move |ctx| {
            let state = state_clone.clone();
            FieldFuture::new(async move {
                let steps: Vec<RuneValue> = if let Some(steps_accessor) = ctx.args.get("steps") {
                    let steps_val = steps_accessor.list()?;
                    steps_val
                        .iter()
                        .map(|v| RuneValue::String(v.string().unwrap_or("").to_string()))
                        .collect()
                } else {
                    Vec::new()
                };
                let (_code, resp) = execute_steps(state, steps, None, None).await;
                Ok(Some(FieldValue::value(resp)))
            })
        })
        .argument(InputValue::new(
            "steps",
            TypeRef::named_nn_list_nn(TypeRef::STRING),
        )),
    );

    // Build schema only once, after all objects are registered
    let schema = if mutation_has_fields {
        schema_builder
            .register(query_object)
            .register(mutation_object)
            .register(Scalar::new("JSON"))
            .finish()
            .map_err(|e| e.to_string())
            .unwrap()
    } else {
        schema_builder
            .register(query_object)
            .register(Scalar::new("JSON"))
            .finish()
            .map_err(|e| e.to_string())
            .unwrap()
    };

    let graphql_handler = move |auth_ext: Option<Extension<auth::AuthContext>>,
                                req: GraphQLRequest| {
        let schema = schema.clone();
        async move {
            let mut inner = req.into_inner();
            if let Some(Extension(auth_ctx)) = auth_ext {
                inner = inner.data(auth_ctx);
            }
            GraphQLResponse::from(schema.execute(inner).await)
        }
    };

    let auth_schemes = auth::extract_auth_schemes(&state.doc);
    let app_section = state
        .doc
        .sections
        .iter()
        .find(|s| s.path.first().map(String::as_str) == Some("App"));

    let default_auth_names = app_section
        .and_then(|s| s.kv.get("default_auth"))
        .map(|v| auth::string_list(Some(v)))
        .unwrap_or_default();

    let graphql_auth_policy = if !default_auth_names.is_empty()
        && !(default_auth_names.len() == 1 && default_auth_names[0].eq_ignore_ascii_case("none"))
    {
        let schemes: Vec<auth::AuthScheme> = default_auth_names
            .iter()
            .filter_map(|n| auth_schemes.get(n).cloned())
            .collect();
        if schemes.is_empty() {
            None
        } else {
            Some(auth::RouteAuthPolicy {
                schemes,
                required_roles: Vec::new(),
                required_scopes: Vec::new(),
            })
        }
    } else {
        None
    };

    let app_limiter = auth::parse_rate_limit(app_section.and_then(|s| s.kv.get("rate_limit")))
        .map(auth::RateLimiter::new);

    let post_graphql = apply_route_layers(
        Router::new().route("/graphql", post(graphql_handler)),
        graphql_auth_policy,
        app_limiter.clone(),
    );

    let mut router = Router::new()
        .route("/graphql", get(graphql_playground))
        .merge(post_graphql);

    router = add_token_endpoints(router, &auth_schemes, app_limiter);

    if let Some(cors_val) = app_section.and_then(|s| s.kv.get("cors")) {
        let cors = match cors_val {
            RuneValue::Bool(true) => Some(
                CorsLayer::new()
                    .allow_origin(Any)
                    .allow_methods(Any)
                    .allow_headers(Any),
            ),
            RuneValue::Bool(false) => None,
            other => {
                let origins: Vec<axum::http::HeaderValue> = auth::string_list(Some(other))
                    .into_iter()
                    .filter_map(|o| axum::http::HeaderValue::from_str(&o).ok())
                    .collect();
                if origins.is_empty() {
                    None
                } else {
                    Some(
                        CorsLayer::new()
                            .allow_origin(origins)
                            .allow_methods(Any)
                            .allow_headers(Any),
                    )
                }
            }
        };
        if let Some(layer) = cors {
            router = router.layer(layer);
        }
    }

    router
}

async fn graphql_playground() -> impl IntoResponse {
    axum::response::Html(playground_source(GraphQLPlaygroundConfig::new("/graphql")))
}
