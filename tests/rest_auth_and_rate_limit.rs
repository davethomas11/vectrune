use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use rune_runtime::{
    apps::rest::{
        auth::{hmac_sha256_hex, sha256_hex, sign_cookie_payload},
        build_rest_router, swagger,
    },
    core::{extract_data_sources, extract_schemas, AppState},
    rune_parser::parse_rune,
};
use serde_json::{json, Value as JsonValue};
use std::{path::PathBuf, sync::Arc};
use tower::ServiceExt;

async fn build_router_from_source(
    source: &str,
) -> (axum::Router, rune_runtime::rune_ast::RuneDocument) {
    let doc = parse_rune(source).expect("parse rune");
    let state = AppState {
        doc: Arc::new(doc.clone()),
        schemas: Arc::new(extract_schemas(&doc)),
        data_sources: Arc::new(extract_data_sources(&doc)),
        path: PathBuf::from("."),
    };
    let router = build_rest_router(state).await;
    (router, doc)
}

async fn send(
    router: &axum::Router,
    req: Request<Body>,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let resp = router.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    (status, headers, String::from_utf8_lossy(&bytes).to_string())
}

#[tokio::test]
async fn comprehensive_rest_auth_rbac_scopes_context_and_openapi() {
    let hashed_pw = format!("sha256:{}", sha256_hex(b"hashed-pass"));
    let source = format!(
        r##"@App
name = Secure Orders API
version = 2.0
type = REST
swagger = true
cors = true
default_auth = JWTAuth

@Authentication/JWTAuth
type = jwt
algorithm = HS256
secret = super-secret-jwt-key
issuer = OrdersAPI
audience = OrdersClients
token_endpoint = /auth/token
token_expiry = 3600
users:
    {{"username":"alice","password":"secret","roles":["admin"],"scopes":["orders:read","orders:write"]}}
    {{"username":"bob","password":"secret","roles":["viewer"],"scopes":["orders:read"]}}

@Authentication/PartnerKey
type = api_key
in = header
header = X-API-Key
keys:
    {{"key":"key-partner-1","client":"partner-sync","roles":["service"],"scopes":["orders:read"]}}

@Authentication/QueryKey
type = api_key
in = query
query = api_key
key = query-secret-99
client = feed-reader
scopes = ["orders:read"]

@Authentication/BasicAuth
type = basic
realm = Admin Area
users:
    {{"username":"ops","password":"{hashed_pw}","roles":["admin"],"scopes":["ops:read"]}}

@Authentication/BotBearer
type = bearer
tokens:
    {{"token":"svc-opaque-token","subject":"deploy-bot","roles":["bot"],"scopes":["deploy:run"]}}

@Authentication/OAuth2App
type = oauth2
authorization_url = https://idp.example.com/authorize
token_url = https://idp.example.com/token
scopes = ["orders:read", "orders:write"]
tokens:
    {{"token":"oauth-tok-1","subject":"oauth-user","roles":["editor"],"scopes":["orders:read","orders:write"]}}

@Authentication/WebhookHmac
type = hmac
secret = whsec_test_123
header = X-Signature-256
subject = github-hook
scopes = ["webhooks:receive"]

@Authentication/SessionCookie
type = cookie
name = sid
secret = cookie-sign-secret

@Route/GET /health
auth = none
run:
    respond 200 {{"ok":true,"authenticated":auth.authenticated}}

@Route/GET /whoami
run:
    respond 200 {{"sub":auth.sub,"scheme":auth.scheme,"roles":auth.roles,"scopes":auth.scopes}}

@Route/GET /orders
auth = [JWTAuth, PartnerKey, QueryKey, OAuth2App]
scopes = ["orders:read"]
run:
    respond 200 {{"caller":auth.sub,"scheme":auth.scheme}}

@Route/PATCH /orders/{{id}}
auth = JWTAuth
roles = ["admin"]
scopes = ["orders:write"]
run:
    parse-json
    respond 200 {{"id":id,"by":auth.sub,"status":body.status}}

@Route/GET /ops
auth = BasicAuth
roles = ["admin"]
run:
    respond 200 {{"ops":auth.sub}}

@Route/POST /deploy
auth = BotBearer
scopes = ["deploy:run"]
run:
    respond 200 {{"bot":auth.sub}}

@Route/POST /webhooks/github
auth = WebhookHmac
run:
    parse-json
    respond 200 {{"event":body.event,"verified_by":auth.sub}}

@Route/GET /session/me
auth = SessionCookie
run:
    respond 200 {{"user":auth.sub,"scheme":auth.scheme}}
"##
    );

    let (router, doc) = build_router_from_source(&source).await;

    // 1. Public route with auth = none works without credentials + CORS headers present
    let (status, headers, body) = send(
        &router,
        Request::builder()
            .uri("/health")
            .header("Origin", "https://example.com")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers.contains_key("access-control-allow-origin"));
    assert!(body.contains("\"authenticated\":false") || body.contains("\"authenticated\": false"));

    // 2. Default auth blocks /whoami without token (401 + WWW-Authenticate)
    let (status, headers, _) = send(
        &router,
        Request::builder()
            .uri("/whoami")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(headers.contains_key(header::WWW_AUTHENTICATE));

    // 3. Issue JWT for admin (alice) via JSON body & viewer (bob) via Basic auth
    let (status, _, alice_tok_body) = send(
        &router,
        Request::builder()
            .method(Method::POST)
            .uri("/auth/token")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"username":"alice","password":"secret"}"#))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let alice_json: JsonValue = serde_json::from_str(&alice_tok_body).unwrap();
    let alice_jwt = alice_json["access_token"].as_str().unwrap().to_string();

    let bob_basic = format!("Basic {}", BASE64.encode("bob:secret"));
    let (status, _, bob_tok_body) = send(
        &router,
        Request::builder()
            .method(Method::POST)
            .uri("/auth/token")
            .header(header::AUTHORIZATION, bob_basic)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let bob_jwt = serde_json::from_str::<JsonValue>(&bob_tok_body).unwrap()["access_token"]
        .as_str()
        .unwrap()
        .to_string();

    // 4. /whoami injects auth.sub / auth.roles / auth.scopes
    let (status, _, body) = send(
        &router,
        Request::builder()
            .uri("/whoami")
            .header(header::AUTHORIZATION, format!("Bearer {alice_jwt}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("alice"), "{body}");
    assert!(body.contains("JWTAuth"), "{body}");

    // 5. RBAC/Scope check on PATCH /orders/{id}: bob gets 403, alice gets 200
    let (status, _, _) = send(
        &router,
        Request::builder()
            .method(Method::PATCH)
            .uri("/orders/ord-42")
            .header(header::AUTHORIZATION, format!("Bearer {bob_jwt}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"status":"shipped"}"#))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _, body) = send(
        &router,
        Request::builder()
            .method(Method::PATCH)
            .uri("/orders/ord-42")
            .header(header::AUTHORIZATION, format!("Bearer {alice_jwt}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"status":"shipped"}"#))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body.contains("ord-42") && body.contains("alice") && body.contains("shipped"),
        "{body}"
    );

    // 6. Multi-scheme OR auth on /orders: API Key header, API Key query, and OAuth2 token all work
    let (status, _, body) = send(
        &router,
        Request::builder()
            .uri("/orders")
            .header("X-API-Key", "key-partner-1")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("partner-sync"), "{body}");

    let (status, _, body) = send(
        &router,
        Request::builder()
            .uri("/orders?api_key=query-secret-99")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("feed-reader"), "{body}");

    let (status, _, body) = send(
        &router,
        Request::builder()
            .uri("/orders")
            .header(header::AUTHORIZATION, "Bearer oauth-tok-1")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("oauth-user"), "{body}");

    // 7. Basic Auth with sha256 hashed password + WWW-Authenticate Basic realm
    let (status, headers, _) = send(
        &router,
        Request::builder().uri("/ops").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(headers
        .get(header::WWW_AUTHENTICATE)
        .unwrap()
        .to_str()
        .unwrap()
        .contains("Basic realm=\"Admin Area\""));

    let ops_basic = format!("Basic {}", BASE64.encode("ops:hashed-pass"));
    let (status, _, body) = send(
        &router,
        Request::builder()
            .uri("/ops")
            .header(header::AUTHORIZATION, ops_basic)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("ops"), "{body}");

    // 8. Static Bearer Token
    let (status, _, body) = send(
        &router,
        Request::builder()
            .method(Method::POST)
            .uri("/deploy")
            .header(header::AUTHORIZATION, "Bearer svc-opaque-token")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("deploy-bot"), "{body}");

    // 9. HMAC Webhook signature verification preserves JSON body for handler
    let payload = r#"{"event":"push"}"#;
    let sig = format!(
        "sha256={}",
        hmac_sha256_hex(b"whsec_test_123", payload.as_bytes())
    );
    let (status, _, _) = send(
        &router,
        Request::builder()
            .method(Method::POST)
            .uri("/webhooks/github")
            .header("X-Signature-256", "sha256=deadbeef")
            .body(Body::from(payload))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _, body) = send(
        &router,
        Request::builder()
            .method(Method::POST)
            .uri("/webhooks/github")
            .header("X-Signature-256", sig)
            .body(Body::from(payload))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body.contains("push") && body.contains("github-hook"),
        "{body}"
    );

    // 10. Signed Cookie Session
    let cookie_val = sign_cookie_payload(
        &json!({"sub": "carol", "roles": ["member"], "exp": chrono::Utc::now().timestamp() + 600}),
        "cookie-sign-secret",
    );
    let (status, _, body) = send(
        &router,
        Request::builder()
            .uri("/session/me")
            .header(header::COOKIE, format!("theme=dark; sid={cookie_val}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body.contains("carol") && body.contains("SessionCookie"),
        "{body}"
    );

    // 11. OpenAPI 3.0 includes securitySchemes, security, PATCH, and 401/403
    let openapi: JsonValue = serde_json::from_str(&swagger::generate_openapi_json(&doc)).unwrap();
    assert_eq!(openapi["info"]["title"], "Secure Orders API");
    let schemes = openapi["components"]["securitySchemes"]
        .as_object()
        .unwrap();
    for expected in [
        "JWTAuth",
        "PartnerKey",
        "QueryKey",
        "BasicAuth",
        "BotBearer",
        "OAuth2App",
        "WebhookHmac",
        "SessionCookie",
    ] {
        assert!(
            schemes.contains_key(expected),
            "Missing OpenAPI securityScheme {expected}"
        );
    }
    assert_eq!(schemes["OAuth2App"]["type"], "oauth2");
    assert_eq!(schemes["PartnerKey"]["type"], "apiKey");
    assert_eq!(schemes["BasicAuth"]["scheme"], "basic");
    assert!(openapi["paths"]["/orders/{id}"]["patch"]["security"].is_array());
    assert!(openapi["paths"]["/orders/{id}"]["patch"]["responses"]["401"].is_object());
    assert!(openapi["paths"]["/orders/{id}"]["patch"]["responses"]["403"].is_object());
}

#[tokio::test]
async fn rest_rate_limiting_enforces_limits_and_headers() {
    let source = r##"@App
name = Rate Limited API
version = 1.0
type = REST
swagger = true
rate_limit = {"requests": 2, "window": 60, "key": "ip"}

@Route/GET /ping
run:
    respond 200 "pong"

@Route/GET /unlimited
rate_limit = none
run:
    respond 200 "free"
"##;
    let (router, doc) = build_router_from_source(source).await;

    for expected_rem in ["1", "0"] {
        let (status, headers, body) = send(
            &router,
            Request::builder()
                .uri("/ping")
                .header("X-Forwarded-For", "10.0.0.1")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "pong");
        assert_eq!(headers.get("X-RateLimit-Limit").unwrap(), "2");
        assert_eq!(headers.get("X-RateLimit-Remaining").unwrap(), expected_rem);
    }

    // 3rd request from same IP -> 429 Too Many Requests with Retry-After
    let (status, headers, body) = send(
        &router,
        Request::builder()
            .uri("/ping")
            .header("X-Forwarded-For", "10.0.0.1")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(headers.contains_key(header::RETRY_AFTER));
    assert!(body.contains("rate_limited"));

    // Different IP still allowed
    let (status, _, _) = send(
        &router,
        Request::builder()
            .uri("/ping")
            .header("X-Forwarded-For", "10.0.0.2")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Exempt route never rate-limited
    for _ in 0..5 {
        let (status, _, _) = send(
            &router,
            Request::builder()
                .uri("/unlimited")
                .header("X-Forwarded-For", "10.0.0.1")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
    }

    let openapi: JsonValue = serde_json::from_str(&swagger::generate_openapi_json(&doc)).unwrap();
    assert!(openapi["paths"]["/ping"]["get"]["responses"]["429"].is_object());
    assert!(openapi["paths"]["/unlimited"]["get"]["responses"]
        .get("429")
        .is_none());
}
