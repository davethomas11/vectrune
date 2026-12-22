#![cfg(not(target_arch = "wasm32"))]

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use rune_runtime::{
    apps::build_app_router,
    core::{extract_data_sources, extract_schemas, AppState},
    rune_parser::parse_rune,
};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tower::ServiceExt;

const MEMORY_APP: &str = r#"
@App
name = MemoryBuiltinsTest
type = REST
version = 1

@Route/POST /load
run:
    parse-json
    sid = body.sid
    got = []
    got = memory.get sid --key-from-context
    respond 200 got

@Route/POST /set
run:
    parse-json
    sid = body.sid
    val = body.val
    memory.set sid val --key-from-context
    respond 200 val

@Route/POST /set-ttl
run:
    parse-json
    sid = body.sid
    val = body.val
    ttl = body.ttl
    memory.set sid val --key-from-context --ttl ttl
    respond 200 val

@Route/POST /push
run:
    parse-json
    sid = body.sid
    val = body.val
    updated = memory.push sid val --key-from-context
    respond 200 updated

@Route/POST /push-ttl
run:
    parse-json
    sid = body.sid
    val = body.val
    ttl = body.ttl
    updated = memory.push sid val --key-from-context --ttl ttl
    respond 200 updated

@Route/POST /cas
run:
    parse-json
    sid = body.sid
    expected = body.expected
    next = body.next
    swapped = memory.cas sid expected next --key-from-context
    respond 200 { swapped: swapped }

@Route/POST /cas-init
run:
    parse-json
    sid = body.sid
    next = body.next
    swapped = memory.cas sid null next --key-from-context
    respond 200 { swapped: swapped }

@Route/POST /drop
run:
    parse-json
    sid = body.sid
    memory.del sid --key-from-context
    respond 200 sid

@Route/POST /bad-del
run:
    parse-json
    sid = body.sid
    memory.del sid --unknown-flag
    respond 200 sid

@Route/POST /bad-get
run:
    parse-json
    sid = body.sid
    got = memory.get sid extra
    respond 200 got

@Route/POST /bad-set
run:
    parse-json
    sid = body.sid
    val = body.val
    memory.set sid val --bogus
    respond 200 val

@Route/POST /bad-set-missing-val
run:
    parse-json
    sid = body.sid
    memory.set sid --key-from-context
    respond 200 sid

@Route/POST /bad-clear
run:
    memory.clear extra
    respond 200 "ok"

@Route/POST /bad-ttl
run:
    parse-json
    sid = body.sid
    val = body.val
    memory.set sid val --key-from-context --ttl 0
    respond 200 val
"#;

async fn test_router() -> axum::Router {
    let doc = parse_rune(MEMORY_APP).expect("parse memory test app");
    let state = AppState {
        schemas: Arc::new(extract_schemas(&doc)),
        data_sources: Arc::new(extract_data_sources(&doc)),
        doc: Arc::new(doc),
        path: PathBuf::from("memory_builtins_test.rune"),
    };
    build_app_router(state).await
}

async fn post_json(app: &axum::Router, uri: &str, payload: Value) -> (StatusCode, String) {
    let req = Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(payload.to_string()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).to_string())
}

#[tokio::test]
async fn memory_del_resolves_key_from_context() {
    let app = test_router().await;
    let sid_a = "issue56_del_a";
    let sid_b = "issue56_del_b";

    let (status, _) = post_json(&app, "/push", json!({"sid": sid_a, "val": 1})).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = post_json(&app, "/push", json!({"sid": sid_b, "val": 2})).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = post_json(&app, "/drop", json!({"sid": sid_a})).await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = post_json(&app, "/load", json!({"sid": sid_a})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_str::<Value>(&body).unwrap(), json!([]));

    let (status, body) = post_json(&app, "/load", json!({"sid": sid_b})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_str::<Value>(&body).unwrap(), json!([2]));

    let _ = post_json(&app, "/drop", json!({"sid": sid_b})).await;
}

#[tokio::test]
async fn memory_rejects_unknown_and_extra_arguments() {
    let app = test_router().await;

    for (route, payload) in [
        ("/bad-del", json!({"sid": "u1"})),
        ("/bad-get", json!({"sid": "u1"})),
        ("/bad-set", json!({"sid": "u1", "val": 1})),
        ("/bad-set-missing-val", json!({"sid": "u1"})),
        ("/bad-clear", json!({})),
        ("/bad-ttl", json!({"sid": "u1", "val": 1})),
    ] {
        let (status, body) = post_json(&app, route, payload).await;
        assert_eq!(
            status,
            StatusCode::INTERNAL_SERVER_ERROR,
            "expected error for {route}, got {status}: {body}"
        );
    }
}

#[tokio::test]
async fn memory_push_is_atomic_under_parallel_updates() {
    let app = test_router().await;
    let sid = "issue56_parallel_push";
    let _ = post_json(&app, "/drop", json!({"sid": sid})).await;

    let mut handles = Vec::with_capacity(200);
    for i in 0..200 {
        let app = app.clone();
        handles.push(tokio::spawn(async move {
            let (status, body) = post_json(&app, "/push", json!({"sid": sid, "val": i})).await;
            assert_eq!(status, StatusCode::OK, "push {i} failed: {body}");
        }));
    }
    for handle in handles {
        handle.await.unwrap();
    }

    let (status, body) = post_json(&app, "/load", json!({"sid": sid})).await;
    assert_eq!(status, StatusCode::OK);
    let items: Vec<Value> = serde_json::from_str(&body).unwrap();
    assert_eq!(items.len(), 200);

    let _ = post_json(&app, "/drop", json!({"sid": sid})).await;
}

#[tokio::test]
async fn memory_push_errors_when_existing_value_is_not_a_list() {
    let app = test_router().await;
    let sid = "issue56_push_non_list";

    let (status, _) = post_json(&app, "/set", json!({"sid": sid, "val": "hello"})).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = post_json(&app, "/push", json!({"sid": sid, "val": 1})).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);

    let (status, body) = post_json(&app, "/load", json!({"sid": sid})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        json!("hello")
    );

    let _ = post_json(&app, "/drop", json!({"sid": sid})).await;
}

#[tokio::test]
async fn memory_cas_handles_init_conflict_and_concurrency() {
    let app = test_router().await;
    let sid = "issue56_cas";
    let _ = post_json(&app, "/drop", json!({"sid": sid})).await;

    // 32 parallel callers race to initialize the key from null -> winner id.
    let mut handles = Vec::with_capacity(32);
    for i in 0..32 {
        let app = app.clone();
        handles.push(tokio::spawn(async move {
            let (status, body) = post_json(&app, "/cas-init", json!({"sid": sid, "next": i})).await;
            assert_eq!(status, StatusCode::OK, "cas-init {i} failed: {body}");
            let v: Value = serde_json::from_str(&body).unwrap();
            (i, v["swapped"].as_bool().unwrap())
        }));
    }
    let mut winners = Vec::new();
    for handle in handles {
        let (i, swapped) = handle.await.unwrap();
        if swapped {
            winners.push(i);
        }
    }
    assert_eq!(winners.len(), 1, "exactly one CAS initializer must win");
    let winner = winners[0];

    // Mismatched expected returns swapped=false and leaves value intact.
    let (status, body) = post_json(
        &app,
        "/cas",
        json!({"sid": sid, "expected": winner + 1, "next": 999}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        json!({"swapped": false})
    );

    // Matching expected succeeds.
    let (status, body) = post_json(
        &app,
        "/cas",
        json!({"sid": sid, "expected": winner, "next": 999}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        json!({"swapped": true})
    );

    let (status, body) = post_json(&app, "/load", json!({"sid": sid})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_str::<Value>(&body).unwrap(), json!(999));

    let _ = post_json(&app, "/drop", json!({"sid": sid})).await;
}

#[tokio::test]
async fn memory_ttl_expires_records() {
    let app = test_router().await;
    let sid = "issue56_ttl";
    let _ = post_json(&app, "/drop", json!({"sid": sid})).await;

    let (status, _) = post_json(
        &app,
        "/set-ttl",
        json!({"sid": sid, "val": "ephemeral", "ttl": 0.06}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = post_json(&app, "/load", json!({"sid": sid})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        json!("ephemeral")
    );

    tokio::time::sleep(Duration::from_millis(90)).await;

    let (status, body) = post_json(&app, "/load", json!({"sid": sid})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_str::<Value>(&body).unwrap(), json!([]));

    // Push with TTL also expires.
    let (status, _) = post_json(
        &app,
        "/push-ttl",
        json!({"sid": sid, "val": 7, "ttl": 0.06}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    tokio::time::sleep(Duration::from_millis(90)).await;
    let (status, body) = post_json(&app, "/load", json!({"sid": sid})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_str::<Value>(&body).unwrap(), json!([]));
}
