use assert_cmd::Command;
use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use rune_runtime::apps::build_vectrune_router;
use rune_runtime::core::{extract_data_sources, extract_schemas};
use rune_runtime::rune_parser::parse_rune;
use serde_json::{json, Value};
use std::io::Write;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use tempfile::TempDir;
use tower::ServiceExt;

async fn build_test_router(source: &str) -> axum::Router {
    let doc = parse_rune(source).expect("parse_rune");
    let schemas = Arc::new(extract_schemas(&doc));
    let data_sources = Arc::new(extract_data_sources(&doc));
    build_vectrune_router(Arc::new(doc), schemas, data_sources, PathBuf::from(".")).await
}

async fn post_mcp(
    app: &axum::Router,
    endpoint: &str,
    payload: Value,
    extra_headers: &[(&str, &str)],
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(endpoint)
        .header("content-type", "application/json");
    for (k, v) in extra_headers {
        builder = builder.header(*k, *v);
    }
    let req = builder
        .body(Body::from(serde_json::to_string(&payload).unwrap()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let json_val = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            panic!(
                "Invalid JSON response ({e}): {}",
                String::from_utf8_lossy(&bytes)
            )
        })
    };
    (status, json_val)
}

#[tokio::test]
async fn mcp_http_tools_resources_prompts_end_to_end() {
    let source = std::fs::read_to_string("examples/api/notes_mcp.rune")
        .expect("read examples/api/notes_mcp.rune");
    let app = build_test_router(&source).await;

    // 1. GET /mcp discovery endpoint
    let get_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/mcp")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(get_resp.status(), StatusCode::OK);
    let get_bytes = to_bytes(get_resp.into_body(), usize::MAX).await.unwrap();
    let info: Value = serde_json::from_slice(&get_bytes).unwrap();
    assert_eq!(info["name"], "notes-mcp");
    assert_eq!(info["tools"], 3);
    assert_eq!(info["resources"], 2);
    assert_eq!(info["prompts"], 1);

    // 2. initialize
    let (status, init) = post_mcp(
        &app,
        "/mcp",
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2025-03-26" }
        }),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(init["result"]["serverInfo"]["name"], "notes-mcp");
    assert_eq!(init["result"]["serverInfo"]["version"], "1.0.0");
    assert!(init["result"]["capabilities"]["tools"].is_object());
    assert!(init["result"]["capabilities"]["resources"].is_object());
    assert!(init["result"]["capabilities"]["prompts"].is_object());
    assert!(init["result"]["instructions"]
        .as_str()
        .unwrap()
        .contains("notes"));

    // 3. notifications/initialized -> 202 Accepted
    let (status, body) = post_mcp(
        &app,
        "/mcp",
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert!(body.is_null());

    // 4. tools/list
    let (status, tools_resp) = post_mcp(
        &app,
        "/mcp",
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let tools = tools_resp["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 3);
    let add_note = tools.iter().find(|t| t["name"] == "add_note").unwrap();
    assert_eq!(
        add_note["inputSchema"]["properties"]["title"]["type"],
        "string"
    );
    assert_eq!(
        add_note["inputSchema"]["properties"]["body"]["type"],
        "string"
    );
    let req_fields = add_note["inputSchema"]["required"].as_array().unwrap();
    assert!(req_fields.iter().any(|v| v == "title"));
    assert!(req_fields.iter().any(|v| v == "body"));
    assert!(!req_fields.iter().any(|v| v == "tag"));

    let get_note = tools.iter().find(|t| t["name"] == "get_note").unwrap();
    assert_eq!(
        get_note["inputSchema"]["properties"]["id"]["type"],
        "integer"
    );
    assert_eq!(get_note["annotations"]["readOnlyHint"], true);

    // 5. tools/call -> get_note (found)
    let (status, found) = post_mcp(
        &app,
        "/mcp",
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "get_note", "arguments": { "id": 1 } }
        }),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["result"]["isError"], false);
    assert_eq!(
        found["result"]["structuredContent"]["title"],
        "Welcome to Vectrune MCP"
    );

    // 6. tools/call -> get_note (not found -> isError: true)
    let (status, missing) = post_mcp(
        &app,
        "/mcp",
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": { "name": "get_note", "arguments": { "id": 999 } }
        }),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(missing["result"]["isError"], true);
    assert!(missing["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("Note not found"));

    // 7. tools/call -> add_note (mutates memory)
    let (status, added) = post_mcp(
        &app,
        "/mcp",
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "add_note",
                "arguments": {
                    "title": "MCP via Vectrune",
                    "body": "Built in minutes",
                    "tag": "demo"
                }
            }
        }),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(added["result"]["isError"], false);
    assert_eq!(added["result"]["structuredContent"]["id"], 3);
    assert_eq!(
        added["result"]["structuredContent"]["title"],
        "MCP via Vectrune"
    );

    // 8. resources/list & resources/templates/list & resources/read
    let (_, res_list) = post_mcp(
        &app,
        "/mcp",
        json!({ "jsonrpc": "2.0", "id": 6, "method": "resources/list" }),
        &[],
    )
    .await;
    assert_eq!(res_list["result"]["resources"].as_array().unwrap().len(), 1);
    assert_eq!(res_list["result"]["resources"][0]["uri"], "notes://all");

    let (_, tmpl_list) = post_mcp(
        &app,
        "/mcp",
        json!({ "jsonrpc": "2.0", "id": 7, "method": "resources/templates/list" }),
        &[],
    )
    .await;
    assert_eq!(
        tmpl_list["result"]["resourceTemplates"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        tmpl_list["result"]["resourceTemplates"][0]["uriTemplate"],
        "notes://item/{id}"
    );

    let (_, read_item) = post_mcp(
        &app,
        "/mcp",
        json!({
            "jsonrpc": "2.0",
            "id": 8,
            "method": "resources/read",
            "params": { "uri": "notes://item/3" }
        }),
        &[],
    )
    .await;
    let item_text = read_item["result"]["contents"][0]["text"].as_str().unwrap();
    let item_json: Value = serde_json::from_str(item_text).unwrap();
    assert_eq!(item_json["title"], "MCP via Vectrune");

    // 9. prompts/list & prompts/get
    let (_, prompts_list) = post_mcp(
        &app,
        "/mcp",
        json!({ "jsonrpc": "2.0", "id": 9, "method": "prompts/list" }),
        &[],
    )
    .await;
    assert_eq!(
        prompts_list["result"]["prompts"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        prompts_list["result"]["prompts"][0]["name"],
        "summarize_notes"
    );

    let (_, prompt_res) = post_mcp(
        &app,
        "/mcp",
        json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "prompts/get",
            "params": {
                "name": "summarize_notes",
                "arguments": { "topic": "transports", "style": "bullets" }
            }
        }),
        &[],
    )
    .await;
    let prompt_text = prompt_res["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap();
    assert!(prompt_text.contains("transports"));
    assert!(prompt_text.contains("bullets"));
}

#[tokio::test]
async fn mcp_http_auth_and_rbac_enforced() {
    let source = r#"#!RUNE
@App
name = secure-mcp
type = MCP
transport = http
endpoint = /api/mcp
default_auth = KeyAuth

@Authentication/KeyAuth
type = api_key
header = "X-API-Key"
keys:
    {"key":"reader_key","sub":"reader-1","roles":["reader"],"scopes":["read"]}
    {"key":"admin_key","sub":"admin-1","roles":["admin"],"scopes":["read","write"]}

@MCP/Tool/whoami
description = "Return the authenticated subject"
run:
    res = { sub: auth.sub, roles: auth.roles }
    return res

@MCP/Tool/admin_only
description = "Admin-only tool"
roles = ["admin"]
run:
    res = { ok: true, caller: auth.sub }
    return res
"#;

    let app = build_test_router(source).await;

    // Missing API key -> 401
    let (status, _) = post_mcp(
        &app,
        "/api/mcp",
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Reader key -> whoami succeeds
    let (status, resp) = post_mcp(
        &app,
        "/api/mcp",
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": "whoami", "arguments": {} }
        }),
        &[("X-API-Key", "reader_key")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(resp["result"]["structuredContent"]["sub"], "reader-1");

    // Reader key -> admin_only returns JSON-RPC error -32003 Forbidden
    let (status, resp) = post_mcp(
        &app,
        "/api/mcp",
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "admin_only", "arguments": {} }
        }),
        &[("X-API-Key", "reader_key")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(resp["error"]["code"], -32003);

    // Admin key -> admin_only succeeds
    let (status, resp) = post_mcp(
        &app,
        "/api/mcp",
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": { "name": "admin_only", "arguments": {} }
        }),
        &[("X-API-Key", "admin_key")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(resp["result"]["structuredContent"]["ok"], true);
    assert_eq!(resp["result"]["structuredContent"]["caller"], "admin-1");
}

#[test]
fn mcp_stdio_binary_end_to_end() {
    let bin = assert_cmd::cargo::cargo_bin("vectrune");
    let mut child = std::process::Command::new(bin)
        .arg("examples/api/notes_mcp.rune")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn vectrune stdio MCP server");

    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            "{}",
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": { "protocolVersion": "2025-03-26" }
            })
        )
        .unwrap();
        writeln!(
            stdin,
            "{}",
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
        )
        .unwrap();
        writeln!(
            stdin,
            "{}",
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": { "name": "list_notes", "arguments": {} }
            })
        )
        .unwrap();
    }

    let output = child.wait_with_output().expect("wait for vectrune");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8(output.stdout).expect("utf8 stdout");
    let lines: Vec<Value> = stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("valid JSON-RPC line on stdout"))
        .collect();
    assert_eq!(
        lines.len(),
        2,
        "expected 2 JSON-RPC responses, got: {stdout}"
    );
    assert_eq!(lines[0]["id"], 1);
    assert_eq!(lines[0]["result"]["serverInfo"]["name"], "notes-mcp");
    assert_eq!(lines[1]["id"], 2);
    assert_eq!(lines[1]["result"]["isError"], false);
    assert!(lines[1]["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("Welcome to Vectrune MCP"));
}

#[test]
fn vectrune_check_validates_mcp_apps() {
    // Valid example passes check
    Command::cargo_bin("vectrune")
        .unwrap()
        .args(["check", "examples/api/notes_mcp.rune"])
        .assert()
        .success();

    // Invalid MCP app (missing run block) fails check
    let tmp = TempDir::new().unwrap();
    let bad_path = tmp.path().join("bad_mcp.rune");
    std::fs::write(
        &bad_path,
        "#!RUNE\n@App\nname = bad\ntype = MCP\n\n@MCP/Tool/empty\ndescription = \"No run block\"\n",
    )
    .unwrap();

    Command::cargo_bin("vectrune")
        .unwrap()
        .args(["check", bad_path.to_str().unwrap()])
        .assert()
        .failure();
}
