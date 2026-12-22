use crate::builtins::builtin::mysql::{
    create_or_reuse_mysql_pool, create_table_mysql, execute_datasource_query as execute_mysql_query,
};
use crate::builtins::builtin::postgres::{
    create_or_reuse_postgres_pool, create_table_columns_string, create_table_postgres,
    execute_datasource_query as execute_postgres_query,
};
use crate::builtins::{BuiltinResult, Context};
use crate::core::AppState;
use crate::rune_ast::{Section, Value};
use crate::util::log;
use crate::util::LogLevel;
use sqlx::types::JsonValue;
use sqlx::{MySql, Pool, Postgres};
use std::collections::HashMap;
use std::sync::Arc;
// --- Shared Helpers ---

async fn get_pool_details(
    datasource_name: &str,
    state: &AppState,
) -> Result<(String, String), BuiltinResult> {
    let datasource_section = state.data_sources.get(datasource_name).ok_or_else(|| {
        BuiltinResult::Error(format!("Data source '{}' not found", datasource_name))
    })?;

    let conn_str = datasource_section
        .kv
        .get("connection")
        .and_then(|v| {
            if let Value::String(s) = v {
                Some(s)
            } else {
                None
            }
        })
        .ok_or_else(|| BuiltinResult::Error("connection string not specified".to_string()))?;

    let conn_type = datasource_section
        .kv
        .get("type")
        .and_then(|v| {
            if let Value::String(t) = v {
                Some(t.clone())
            } else {
                None
            }
        })
        .ok_or_else(|| BuiltinResult::Error("connection type not specified".to_string()))?;

    Ok((conn_str.to_string(), conn_type))
}

async fn get_postgres_pool(
    datasource_name: &str,
    state: &AppState,
) -> Result<Pool<Postgres>, BuiltinResult> {
    let (conn_str, conn_type) = get_pool_details(datasource_name, state).await?;
    if conn_type != "postgres" {
        return Err(BuiltinResult::Error(format!(
            "Data source '{}' is not postgres",
            datasource_name
        )));
    }
    create_or_reuse_postgres_pool(&conn_str)
        .await
        .map_err(|e| BuiltinResult::Error(format!("failed to connect to postgres: {}", e)))
}

async fn get_mysql_pool(
    datasource_name: &str,
    state: &AppState,
) -> Result<Pool<MySql>, BuiltinResult> {
    let (conn_str, conn_type) = get_pool_details(datasource_name, state).await?;
    if conn_type != "mysql" {
        return Err(BuiltinResult::Error(format!(
            "Data source '{}' is not mysql",
            datasource_name
        )));
    }
    create_or_reuse_mysql_pool(&conn_str)
        .await
        .map_err(|e| BuiltinResult::Error(format!("failed to connect to mysql: {}", e)))
}

fn get_id_from_ctx(ctx: &Context) -> String {
    ctx.get("path.params")
        .and_then(|v| v.as_object()?.get("id")?.as_str().map(|s| s.to_string()))
        .or_else(|| {
            ctx.get("body")
                .and_then(|v| v.as_object()?.get("id")?.as_str().map(|s| s.to_string()))
        })
        .unwrap_or_default()
}

#[derive(Debug, PartialEq)]
pub(crate) enum SqlParam {
    String(String),
    Integer(i64),
    Number(f64),
    Bool(bool),
    Id(i32),
}

#[derive(Debug, PartialEq)]
struct DatasourceQuery {
    sql: String,
    params: Vec<SqlParam>,
}

fn validate_identifier(identifier: &str, qualified: bool) -> Result<(), String> {
    let valid_part = |part: &str| {
        let mut chars = part.chars();
        matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    if identifier.split('.').all(valid_part) && (qualified || !identifier.contains('.')) {
        Ok(())
    } else {
        Err(format!("invalid SQL identifier '{}'", identifier))
    }
}

fn sql_placeholder(conn_type: &str, index: usize) -> Result<String, String> {
    match conn_type {
        "mysql" => Ok("?".to_string()),
        "postgres" => Ok(format!("${index}")),
        _ => Err(format!("unsupported connection type '{}'", conn_type)),
    }
}

fn sql_value(
    conn_type: &str,
    value: &JsonValue,
    params: &mut Vec<SqlParam>,
) -> Result<String, String> {
    let param = match value {
        JsonValue::String(s) => SqlParam::String(s.clone()),
        JsonValue::Number(n) if n.is_i64() || n.is_u64() => SqlParam::Integer(
            n.as_i64()
                .ok_or("integer value exceeds signed 64-bit range")?,
        ),
        JsonValue::Number(n) => SqlParam::Number(n.as_f64().ok_or("invalid numeric value")?),
        JsonValue::Bool(b) => SqlParam::Bool(*b),
        _ => return Ok("NULL".to_string()),
    };
    params.push(param);
    sql_placeholder(conn_type, params.len())
}

fn sql_id(conn_type: &str, id: &str, params: &mut Vec<SqlParam>) -> Result<String, String> {
    let id = id
        .parse::<i32>()
        .map_err(|_| "invalid or missing id".to_string())?;
    params.push(SqlParam::Id(id));
    sql_placeholder(conn_type, params.len())
}

fn select_query(
    conn_type: &str,
    name: &str,
    id: Option<&str>,
    delete: bool,
) -> Result<DatasourceQuery, String> {
    validate_identifier(name, true)?;
    let mut params = Vec::new();
    let mut sql = if delete {
        format!("DELETE FROM {name}")
    } else {
        format!("SELECT * FROM {name}")
    };
    if let Some(id) = id {
        let placeholder = sql_id(conn_type, id, &mut params)?;
        sql.push_str(&format!(" WHERE id = {placeholder}"));
        if !delete {
            sql.push_str(" LIMIT 1");
        }
    }
    Ok(DatasourceQuery { sql, params })
}

fn insert_query(
    conn_type: &str,
    name: &str,
    obj: &serde_json::Map<String, JsonValue>,
) -> Result<DatasourceQuery, String> {
    validate_identifier(name, true)?;
    let mut params = Vec::new();
    let mut fields = Vec::new();
    let mut values = Vec::new();
    for (field, value) in obj {
        validate_identifier(field, false)?;
        fields.push(field.as_str());
        values.push(sql_value(conn_type, value, &mut params)?);
    }
    if fields.is_empty() {
        return Err("body has no fields".to_string());
    }
    Ok(DatasourceQuery {
        sql: format!(
            "INSERT INTO {} ({}) VALUES ({})",
            name,
            fields.join(", "),
            values.join(", ")
        ),
        params,
    })
}

fn update_query(
    conn_type: &str,
    name: &str,
    id: &str,
    fields: impl Iterator<Item = (String, JsonValue)>,
) -> Result<DatasourceQuery, String> {
    validate_identifier(name, true)?;
    let mut params = Vec::new();
    let mut assignments = Vec::new();
    for (field, value) in fields {
        validate_identifier(&field, false)?;
        assignments.push(format!(
            "{} = {}",
            field,
            sql_value(conn_type, &value, &mut params)?
        ));
    }
    if assignments.is_empty() {
        return Err("body has no matching schema fields".to_string());
    }
    let id = sql_id(conn_type, id, &mut params)?;
    Ok(DatasourceQuery {
        sql: format!(
            "UPDATE {} SET {} WHERE id = {}",
            name,
            assignments.join(", "),
            id
        ),
        params,
    })
}

async fn execute_query(
    conn_type: &str,
    datasource_name: &str,
    state: &AppState,
    ctx: &mut Context,
    query: DatasourceQuery,
    assign_to: Option<&str>,
) -> BuiltinResult {
    match conn_type {
        "mysql" => {
            let pool = match get_mysql_pool(datasource_name, state).await {
                Ok(p) => p,
                Err(e) => return e,
            };
            execute_mysql_query(&query.sql, &query.params, ctx, &pool, assign_to).await
        }
        "postgres" => {
            let pool = match get_postgres_pool(datasource_name, state).await {
                Ok(p) => p,
                Err(e) => return e,
            };
            execute_postgres_query(&query.sql, &query.params, ctx, &pool, assign_to).await
        }
        _ => BuiltinResult::Error(format!("unsupported connection type '{}'", conn_type)),
    }
}

// --- RESTful Command Generation ---

fn get_section_by_string_key(
    section: &Section,
    key: &str,
    map: &Arc<HashMap<String, Section>>,
) -> Option<Section> {
    section.kv.get(key).cloned().and_then(|v| {
        if let Value::String(name) = v {
            map.get(&name).cloned()
        } else {
            None
        }
    })
}

pub fn get_data_source_commands(
    method: &str,
    section: Section,
    schemas: &Arc<HashMap<String, Section>>,
    data_sources: &Arc<HashMap<String, Section>>,
    single: bool,
) -> Vec<Value> {
    let schema_name = if let Some(Value::String(name)) = section.kv.get("schema") {
        name.clone()
    } else {
        return vec![Value::String(
            "respond 500 \"Schema name not provided\"".into(),
        )];
    };

    let data_source_name = if let Some(Value::String(name)) = section.kv.get("data_source") {
        name.clone()
    } else {
        return vec![Value::String(
            "respond 500 \"Data source name not provided\"".into(),
        )];
    };

    let schema = get_section_by_string_key(&section, "schema", schemas);
    let data_source = get_section_by_string_key(&section, "data_source", data_sources);

    if data_source.is_none() {
        return vec![Value::String(
            format!(
                "respond 500 \"Data source not configured\" with name {}",
                data_source_name
            )
            .into(),
        )];
    }

    if schema.is_none() {
        return vec![Value::String("respond 500 \"Schema not found\"".into())];
    }

    let create_table_command = format!(
        "datasource create_table {} in {}",
        schema_name, data_source_name
    );
    let fetch_command = if single {
        format!(
            "datasource fetch {} from {} into data",
            schema_name, data_source_name
        )
    } else {
        format!(
            "datasource fetch_all {} from {} into data",
            schema_name, data_source_name
        )
    };

    match method {
        "GET" => vec![
            Value::String(create_table_command),
            Value::String(fetch_command),
            Value::String("respond 200 data".to_string()),
        ],
        "POST" => vec![
            Value::String("parse-json".to_string()),
            Value::String("validate body #".to_string() + &schema_name),
            Value::String(create_table_command),
            Value::String(format!(
                "datasource insert {} into {}",
                schema_name, data_source_name
            )),
            Value::String("respond 201 created".to_string()),
        ],
        "PUT" => vec![
            Value::String("parse-json".to_string()),
            Value::String(create_table_command),
            Value::String(format!(
                "datasource update {} in {}",
                schema_name, data_source_name
            )),
            Value::String("respond 200 data_object".to_string()),
        ],
        "DELETE" => vec![
            Value::String(format!(
                "datasource delete {} from {}",
                schema_name, data_source_name
            )),
            Value::String("respond 204".to_string()),
        ],
        _ => vec![],
    }
}

// --- Builtin Entrypoint & Operations ---

pub async fn builtin_data_source(
    args: &[String],
    ctx: &mut Context,
    state: &AppState,
    assign_to: Option<&str>,
) -> BuiltinResult {
    if args.is_empty() {
        return BuiltinResult::Error("missing arguments".to_string());
    }
    let action = &args[0];
    let name = if args.len() > 1 { &args[1] } else { "" };
    let action_args = if args.len() > 2 { &args[2..] } else { &[] };

    match action.as_str() {
        "create_table" => create_table(name, action_args, state).await,
        "fetch_all" => fetch_all_from_datasource(name, action_args, state, ctx, assign_to).await,
        "fetch" => fetch_from_datasource(name, action_args, state, ctx, assign_to).await,
        "insert" => upsert_into_datasource(name, action_args, state, ctx).await,
        "update" => upsert_into_datasource(name, action_args, state, ctx).await,
        "delete" => delete_from_datasource(name, action_args, state, ctx, assign_to).await,
        _ => BuiltinResult::Error(format!("unknown action: {}", action)),
    }
}

pub async fn create_table(name: &str, args: &[String], state: &AppState) -> BuiltinResult {
    if let Err(error) = validate_identifier(name, true) {
        return BuiltinResult::Error(error);
    }
    let schema_section = state.schemas.get(name).unwrap_or_else(|| {
        log(
            LogLevel::Error,
            &format!("datasource.create_table: schema '{}' not found", name),
        );
        panic!("schema not found");
    });
    let datasource_name = if args.len() > 1 && args[0] == "in" {
        &args[1]
    } else {
        return BuiltinResult::Error("missing 'in'".into());
    };
    let (_, conn_type) = match get_pool_details(datasource_name, state).await {
        Ok(v) => v,
        Err(e) => return e,
    };

    let mut columns: Vec<(String, String)> = Vec::new();
    for (field, typ_value) in &schema_section.kv {
        if let Value::String(typ) = typ_value {
            if let Err(error) = validate_identifier(field, false) {
                return BuiltinResult::Error(error);
            }
            let sql_type = match typ.as_str() {
                "string" => "TEXT",
                "number" => "FLOAT",
                "bool" => "BOOLEAN",
                _ => return BuiltinResult::Error(format!("unsupported type '{}'", typ)),
            };
            columns.push((field.clone(), sql_type.to_string()));
        }
    }

    if conn_type == "mysql" {
        columns.insert(
            0,
            (
                "id".to_string(),
                "INT AUTO_INCREMENT PRIMARY KEY".to_string(),
            ),
        );
        let pool = match get_mysql_pool(datasource_name, state).await {
            Ok(p) => p,
            Err(e) => return e,
        };
        create_table_mysql(name, &[create_table_columns_string(&columns)], &pool).await
    } else {
        columns.insert(0, ("id".to_string(), "SERIAL PRIMARY KEY".to_string()));
        let pool = match get_postgres_pool(datasource_name, state).await {
            Ok(p) => p,
            Err(e) => return e,
        };
        create_table_postgres(name, &[create_table_columns_string(&columns)], &pool).await
    }
}

pub async fn fetch_all_from_datasource(
    name: &str,
    args: &[String],
    state: &AppState,
    ctx: &mut Context,
    assign_to: Option<&str>,
) -> BuiltinResult {
    let ds_name = if args.len() > 1 && args[0] == "from" {
        &args[1]
    } else {
        ""
    };
    let (_, conn_type) = match get_pool_details(ds_name, state).await {
        Ok(v) => v,
        Err(e) => return e,
    };
    let target = if args.len() > 3 && args[2] == "into" {
        Some(args[3].as_str())
    } else {
        assign_to
    };

    let query = match select_query(&conn_type, name, None, false) {
        Ok(query) => query,
        Err(error) => return BuiltinResult::Error(error),
    };
    execute_query(&conn_type, ds_name, state, ctx, query, target).await
}

pub async fn fetch_from_datasource(
    name: &str,
    args: &[String],
    state: &AppState,
    ctx: &mut Context,
    assign_to: Option<&str>,
) -> BuiltinResult {
    let ds_name = args.get(1).map(|s| s.as_str()).unwrap_or("");
    let (_, conn_type) = match get_pool_details(ds_name, state).await {
        Ok(v) => v,
        Err(e) => return e,
    };
    let target = if args.len() > 3 && args[2] == "into" {
        Some(args[3].as_str())
    } else {
        assign_to
    };
    let id = get_id_from_ctx(ctx);

    if id.is_empty() {
        return BuiltinResult::Error("missing id".into());
    }
    let query = match select_query(&conn_type, name, Some(&id), false) {
        Ok(query) => query,
        Err(error) => return BuiltinResult::Error(error),
    };
    match execute_query(&conn_type, ds_name, state, ctx, query, target).await {
        BuiltinResult::Ok => {
            // After fetching, move the first result into target variable
            if let Some(var_name) = target {
                if let Some(JsonValue::Array(arr)) = ctx.get(var_name) {
                    if let Some(first) = arr.get(0) {
                        ctx.insert(var_name.into(), first.clone());
                    } else {
                        return BuiltinResult::Respond(404, "no record found".into());
                    }
                }
            }
            BuiltinResult::Ok
        }
        other => other,
    }
}

pub async fn delete_from_datasource(
    name: &str,
    args: &[String],
    state: &AppState,
    ctx: &mut Context,
    assign_to: Option<&str>,
) -> BuiltinResult {
    let ds_name = args.get(1).map(|s| s.as_str()).unwrap_or("");
    let (_, conn_type) = match get_pool_details(ds_name, state).await {
        Ok(v) => v,
        Err(e) => return e,
    };
    let id = get_id_from_ctx(ctx);
    let query = match select_query(&conn_type, name, Some(&id), true) {
        Ok(query) => query,
        Err(error) => return BuiltinResult::Error(error),
    };

    execute_query(&conn_type, ds_name, state, ctx, query, assign_to).await
}

pub async fn upsert_into_datasource(
    name: &str,
    args: &[String],
    state: &AppState,
    ctx: &mut Context,
) -> BuiltinResult {
    let id = get_id_from_ctx(ctx);
    if !id.is_empty() && id != "0" {
        return update_datasource(name, args, state, ctx).await;
    }
    insert_into_datasource(name, args, state, ctx).await
}

pub async fn insert_into_datasource(
    name: &str,
    args: &[String],
    state: &AppState,
    ctx: &mut Context,
) -> BuiltinResult {
    let ds_name = args.get(1).map(|s| s.as_str()).unwrap_or("");
    let (_, conn_type) = match get_pool_details(ds_name, state).await {
        Ok(v) => v,
        Err(e) => return e,
    };
    let obj = match ctx.get("body") {
        Some(v) => match v.as_object() {
            Some(o) => o,
            None => return BuiltinResult::Error("body is not an object".into()),
        },
        None => return BuiltinResult::Error("body missing".into()),
    };
    let query = match insert_query(&conn_type, name, obj) {
        Ok(query) => query,
        Err(error) => return BuiltinResult::Error(error),
    };

    execute_query(&conn_type, ds_name, state, ctx, query, None).await
}

pub async fn update_datasource(
    name: &str,
    args: &[String],
    state: &AppState,
    ctx: &mut Context,
) -> BuiltinResult {
    let schema_section = match state.schemas.get(name) {
        Some(s) => s,
        None => return BuiltinResult::Error(format!("schema '{}' not found", name)),
    };
    let ds_name = args.get(1).map(|s| s.as_str()).unwrap_or("");
    let (_, conn_type) = match get_pool_details(ds_name, state).await {
        Ok(v) => v,
        Err(e) => return e,
    };
    let id = get_id_from_ctx(ctx);
    let obj = match ctx.get("body") {
        Some(v) => match v.as_object() {
            Some(o) => o,
            None => return BuiltinResult::Error("body is not an object".into()),
        },
        None => return BuiltinResult::Error("body missing".into()),
    };

    let fields = schema_section
        .kv
        .keys()
        .filter_map(|f| obj.get(f).map(|v| (f.clone(), v.clone())));
    let query = match update_query(&conn_type, name, &id, fields) {
        Ok(query) => query,
        Err(error) => return BuiltinResult::Error(error),
    };

    execute_query(&conn_type, ds_name, state, ctx, query, None).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn datasource_queries_bind_values_and_reject_injected_identifiers_and_ids() {
        let body = json!({
            "active": true,
            "name": "O'Reilly\\'; DROP TABLE users; --",
            "score": 42,
            "unused": null
        });
        for (engine, placeholders) in [
            ("mysql", vec!["?", "?", "?", "NULL"]),
            ("postgres", vec!["$1", "$2", "$3", "NULL"]),
        ] {
            let query = insert_query(engine, "public.users", body.as_object().unwrap()).unwrap();
            assert_eq!(
                query.sql,
                format!(
                    "INSERT INTO public.users (active, name, score, unused) VALUES ({})",
                    placeholders.join(", ")
                )
            );
            assert_eq!(
                query.params,
                vec![
                    SqlParam::Bool(true),
                    SqlParam::String("O'Reilly\\'; DROP TABLE users; --".into()),
                    SqlParam::Integer(42),
                ]
            );
            let update = update_query(
                engine,
                "users",
                "7",
                vec![
                    ("name".to_string(), json!("updated")),
                    ("unused".to_string(), JsonValue::Null),
                ]
                .into_iter(),
            )
            .unwrap();
            let (value, id) = if engine == "mysql" {
                ("?", "?")
            } else {
                ("$1", "$2")
            };
            assert_eq!(
                update.sql,
                format!("UPDATE users SET name = {value}, unused = NULL WHERE id = {id}")
            );
            assert_eq!(
                update.params,
                vec![SqlParam::String("updated".into()), SqlParam::Id(7)]
            );
            assert!(select_query(engine, "users", Some("1 OR 1=1"), false).is_err());
            assert!(select_query(engine, "users", Some("1; DROP TABLE users"), true).is_err());
            assert!(select_query(engine, "users; DROP TABLE users", None, false).is_err());
            let invalid = json!({"name) VALUES (1); DROP TABLE users; --": "x"});
            assert!(insert_query(engine, "users", invalid.as_object().unwrap()).is_err());
            let oversized = json!({"score": u64::MAX});
            assert!(insert_query(engine, "users", oversized.as_object().unwrap()).is_err());
            assert!(update_query(
                engine,
                "users",
                "1",
                vec![("name = 1 --".into(), json!("x"))].into_iter()
            )
            .is_err());
        }
        assert!(validate_identifier("public.users", true).is_ok());
        for bad in ["", ".users", "users.", "0users", "users name", "users.name"] {
            assert!(validate_identifier(bad, false).is_err(), "{bad}");
        }
    }

    macro_rules! database_test {
        ($name:ident, $url:literal, $kind:literal, $options:ty, $execute:path) => {
            #[tokio::test]
            #[ignore = "requires an isolated database specified by the test URL environment variable"]
            async fn $name() {
                let url = std::env::var($url).expect(concat!("set ", $url));
                let pool = <$options>::new().max_connections(1).connect(&url).await.unwrap();
                sqlx::query("CREATE TEMPORARY TABLE datasource_security_test (id INT PRIMARY KEY, name TEXT, score FLOAT, active BOOLEAN)")
                    .execute(&pool).await.unwrap();
                let mut ctx = Context::new();
                let body = json!({"id": 7, "name": "O'Reilly\\'; DROP TABLE datasource_security_test; --", "score": 42, "active": true});
                let query = insert_query($kind, "datasource_security_test", body.as_object().unwrap()).unwrap();
                assert!(matches!($execute(&query.sql, &query.params, &mut ctx, &pool, None).await, BuiltinResult::Ok));
                let query = select_query($kind, "datasource_security_test", Some("7"), false).unwrap();
                assert!(matches!($execute(&query.sql, &query.params, &mut ctx, &pool, Some("rows")).await, BuiltinResult::Ok));
                assert_eq!(ctx["rows"][0]["name"], body["name"]);
                let query = update_query($kind, "datasource_security_test", "7", vec![("name".into(), json!("updated"))].into_iter()).unwrap();
                assert!(matches!($execute(&query.sql, &query.params, &mut ctx, &pool, None).await, BuiltinResult::Ok));
                let query = select_query($kind, "datasource_security_test", Some("7"), false).unwrap();
                assert!(matches!($execute(&query.sql, &query.params, &mut ctx, &pool, Some("rows")).await, BuiltinResult::Ok));
                assert_eq!(ctx["rows"][0]["name"], "updated");
                let query = select_query($kind, "datasource_security_test", Some("7"), true).unwrap();
                assert!(matches!($execute(&query.sql, &query.params, &mut ctx, &pool, None).await, BuiltinResult::Ok));
                let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM datasource_security_test")
                    .fetch_one(&pool).await.unwrap();
                assert_eq!(count.0, 0);

                let source = format!(
                    "@Schema/sql_source_test\nname = string\nscore = number\nactive = bool\n\n@DataSource/main\ntype = {}\nconnection = \"{}\"\n",
                    $kind, url,
                );
                let doc = crate::rune_parser::parse_rune(&source).unwrap();
                let state = AppState {
                    schemas: Arc::new(crate::core::extract_schemas(&doc)),
                    data_sources: Arc::new(crate::core::extract_data_sources(&doc)),
                    doc: Arc::new(doc),
                    path: std::path::PathBuf::from("."),
                };
                let create_args = vec!["in".to_string(), "main".to_string()];
                assert!(matches!(create_table("sql_source_test", &create_args, &state).await, BuiltinResult::Ok));
                ctx.insert("body".into(), json!({"name": "O'Reilly\\'; --", "score": 42, "active": true}));
                assert!(matches!(insert_into_datasource("sql_source_test", &create_args, &state, &mut ctx).await, BuiltinResult::Ok));
                ctx.insert("path.params".into(), json!({"id": "1"}));
                let fetch_args = vec!["from".to_string(), "main".to_string()];
                assert!(matches!(fetch_from_datasource("sql_source_test", &fetch_args, &state, &mut ctx, Some("record")).await, BuiltinResult::Ok));
                assert_eq!(ctx["record"]["name"], "O'Reilly\\'; --");
                ctx.insert("body".into(), json!({"name": "changed"}));
                assert!(matches!(update_datasource("sql_source_test", &create_args, &state, &mut ctx).await, BuiltinResult::Ok));
                assert!(matches!(fetch_from_datasource("sql_source_test", &fetch_args, &state, &mut ctx, Some("record")).await, BuiltinResult::Ok));
                assert_eq!(ctx["record"]["name"], "changed");
                ctx.insert("path.params".into(), json!({"id": "1 OR 1=1"}));
                assert!(matches!(delete_from_datasource("sql_source_test", &fetch_args, &state, &mut ctx, None).await, BuiltinResult::Error(_)));
                ctx.insert("path.params".into(), json!({"id": "1"}));
                assert!(matches!(delete_from_datasource("sql_source_test", &fetch_args, &state, &mut ctx, None).await, BuiltinResult::Ok));
                sqlx::query("DROP TABLE sql_source_test").execute(&pool).await.unwrap();
            }
        };
    }

    database_test!(
        postgres_datasource_roundtrip,
        "VECTRUNE_TEST_POSTGRES_URL",
        "postgres",
        sqlx::postgres::PgPoolOptions,
        execute_postgres_query
    );
    database_test!(
        mysql_datasource_roundtrip,
        "VECTRUNE_TEST_MYSQL_URL",
        "mysql",
        sqlx::mysql::MySqlPoolOptions,
        execute_mysql_query
    );
}
