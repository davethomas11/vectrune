use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use rune_runtime::{
    apps::graphql::build_graphql_router,
    core::{extract_data_sources, extract_schemas, AppState},
    rune_parser::parse_rune,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use tower::ServiceExt;

const GRAPHQL_AUTH_DOC: &str = r#"#!RUNE

@App
name = SecureBookGraphQL
version = 1.0.0
type = GraphQL
port = 4000
cors = true
default_auth = JWTAuth
rate_limit = {"requests": 4, "window": 60, "key": "auth"}

@Authentication/JWTAuth
type = jwt
algorithm = HS256
secret = "graphql-jwt-secret"
issuer = "books.vectrune.dev"
audience = "books-graphql"
token_endpoint = "/auth/token"
users:
    {"username":"alice","password":"alice-pass","roles":["admin"],"scopes":["books:read","books:write"]}
    {"username":"bob","password":"bob-pass","roles":["viewer"],"scopes":["books:read"]}

@Schema/Book
id = number
title = string
owner = string

@GraphQL/Query
books:
    books = memory.get "gql_books"
    return books

@GraphQL/Mutation/Book
roles = ["admin"]
scopes = ["books:write"]
addBook(title: string):
    new_book = { id: 99, title: title, owner: auth.sub }
    return new_book

@Memory/gql_books
+ id = 1
  title = "The Rust Book"
  owner = "alice"
"#;

async fn body_json(resp: axum::response::Response) -> Value {
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

#[tokio::test]
async fn graphql_enforces_jwt_auth_resolver_rbac_context_and_rate_limit() {
    let doc = parse_rune(GRAPHQL_AUTH_DOC).expect("parse graphql rune doc");
    let state = AppState {
        doc: Arc::new(doc.clone()),
        schemas: Arc::new(extract_schemas(&doc)),
        data_sources: Arc::new(extract_data_sources(&doc)),
        path: PathBuf::from("test_graphql_auth.rune"),
    };
    let app = build_graphql_router(state).await;

    // 1. Unauthenticated POST /graphql -> 401
    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/graphql")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"query": "{ books { id title } }"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    // 2. Obtain JWTs for alice (admin) and bob (viewer)
    let alice_tok_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/auth/token")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"username":"alice","password":"alice-pass"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(alice_tok_res.status(), StatusCode::OK);
    let alice_json = body_json(alice_tok_res).await;
    let alice_token = alice_json["access_token"]
        .as_str()
        .or_else(|| alice_json["token"].as_str())
        .unwrap()
        .to_string();

    let bob_tok_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/auth/token")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"username":"bob","password":"bob-pass"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bob_tok_res.status(), StatusCode::OK);
    let bob_json = body_json(bob_tok_res).await;
    let bob_token = bob_json["access_token"]
        .as_str()
        .or_else(|| bob_json["token"].as_str())
        .unwrap()
        .to_string();

    // 3. Query books with bob -> 200 OK + data.books + CORS header
    let query_ok = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/graphql")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {bob_token}"))
                .body(Body::from(
                    json!({"query": "{ books { id title owner } }"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(query_ok.status(), StatusCode::OK);
    assert_eq!(
        query_ok
            .headers()
            .get("access-control-allow-origin")
            .unwrap(),
        "*"
    );
    let q_json = body_json(query_ok).await;
    assert_eq!(q_json["data"]["books"][0]["title"], "The Rust Book");

    // 4. Mutation addBook with bob (viewer) -> GraphQL Forbidden error
    let mut_forbidden = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/graphql")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {bob_token}"))
                .body(Body::from(
                    json!({"query": "mutation { addBook(title: \"Blocked\") { id title owner } }"})
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mut_forbidden.status(), StatusCode::OK);
    let mf_json = body_json(mut_forbidden).await;
    assert!(mf_json["errors"][0]["message"]
        .as_str()
        .unwrap_or("")
        .contains("Forbidden"));

    // 5. Mutation addBook with alice (admin) -> injects auth.sub into owner
    let mut_ok = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/graphql")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {alice_token}"))
                .body(Body::from(
                    json!({"query": "mutation { addBook(title: \"Vectrune Guide\") { id title owner } }"})
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mut_ok.status(), StatusCode::OK);
    let mo_json = body_json(mut_ok).await;
    assert_eq!(mo_json["data"]["addBook"]["title"], "Vectrune Guide");
    assert_eq!(mo_json["data"]["addBook"]["owner"], "alice");

    // 6. Rate limiting (4 req/60s per auth subject): alice already made 1 request, 3 more succeed, 5th -> 429
    for _ in 0..3 {
        let r = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/graphql")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {alice_token}"))
                    .body(Body::from(json!({"query": "{ health }"}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK);
    }
    let limited = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/graphql")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {alice_token}"))
                .body(Body::from(json!({"query": "{ health }"}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(limited.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(limited.headers().get("retry-after").is_some());
}
