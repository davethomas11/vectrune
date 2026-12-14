use rune_runtime::{
    builtins::Context,
    core::{execute_steps_outcome, extract_data_sources, extract_schemas, AppState, StepOutcome},
    rune_parser::parse_rune,
};
use serde_json::json;
use std::{path::PathBuf, sync::Arc};

async fn run(source: &str, mut ctx: Context) -> (StepOutcome, Context) {
    let doc = parse_rune(source).unwrap();
    let steps = doc
        .sections
        .iter()
        .find(|s| s.path.first().is_some_and(|p| p == "Route"))
        .unwrap()
        .series["run"]
        .clone();
    let state = AppState {
        schemas: Arc::new(extract_schemas(&doc)),
        data_sources: Arc::new(extract_data_sources(&doc)),
        doc: Arc::new(doc),
        path: PathBuf::new(),
    };
    let outcome = execute_steps_outcome(state, &steps, &mut ctx).await;
    (outcome, ctx)
}

#[tokio::test]
async fn maps_arrays_with_index_and_nested_loops() {
    let source = r#"
@Route/POST /test
run:
    output = []
    item = "outer"
    index = 99
    for item, index in body.items:
        mapped = { name: item.name, position: index }
        append output mapped
        for tax in item.taxes:
            append output tax
"#;
    let ctx = Context::from([(
        "body".into(),
        json!({"items": [
            {"name": "a", "taxes": [1, 2]}, {"name": "b", "taxes": [3]}
        ]}),
    )]);
    let (result, ctx) = run(source, ctx).await;
    assert_eq!(result, StepOutcome::Completed);
    assert_eq!(
        ctx["output"],
        json!([
            {"name": "a", "position": 0}, 1, 2, {"name": "b", "position": 1}, 3
        ])
    );
    assert_eq!(ctx["item"], json!("outer"));
    assert_eq!(ctx["index"], json!(99));
    assert!(!ctx.contains_key("mapped"));
    assert!(!ctx.contains_key("tax"));
}

#[tokio::test]
async fn handles_empty_arrays_and_propagates_responses() {
    let source = r#"
@Route/POST /test
run:
    for item in body.items:
        respond 201 item
    respond 204 "empty"
"#;
    for (items, expected) in [(json!([]), 204), (json!(["hello"]), 201)] {
        let ctx = Context::from([("body".into(), json!({"items": items}))]);
        assert!(
            matches!(run(source, ctx).await.0, StepOutcome::Responded(code, _) if code == expected)
        );
    }
}

#[tokio::test]
async fn rejects_invalid_collections_and_bindings() {
    for (header, ctx) in [
        (
            "item in body.items",
            Context::from([("body".into(), json!({"items": 1}))]),
        ),
        ("item in missing", Context::new()),
        (
            "item, item in body.items",
            Context::from([("body".into(), json!({"items": []}))]),
        ),
        ("item body.items", Context::new()),
    ] {
        let source = format!(
            "@Route/POST /test\nrun:\n    for {header}:\n        respond 200 \"unexpected\"\n"
        );
        assert!(
            matches!(run(&source, ctx).await.0, StepOutcome::Failed(_)),
            "{header}"
        );
    }
}

#[tokio::test]
async fn literal_collections_and_errors_propagate() {
    let source = r#"
@Route/POST /test
run:
    output = []
    for item in [1, 2]:
        append output item
"#;
    let (result, ctx) = run(source, Context::new()).await;
    assert_eq!(result, StepOutcome::Completed);
    assert_eq!(ctx["output"], json!([1, 2]));

    let failure = r#"
@Route/POST /test
run:
    for item in [1]:
        append missing item
    respond 200 "unexpected"
"#;
    assert!(matches!(
        run(failure, Context::new()).await.0,
        StepOutcome::Failed(_)
    ));
}

#[tokio::test]
async fn loop_bindings_cannot_shadow_values() {
    let source = r#"
@Values
item = "constant"
@Route/POST /test
run:
    for item in body.items:
        respond 200 item
"#;
    let ctx = Context::from([("body".into(), json!({"items": ["x"]}))]);
    assert!(matches!(run(source, ctx).await.0, StepOutcome::Failed(_)));
}

#[tokio::test]
async fn nested_loops_share_iteration_budget() {
    let source = r#"
@Route/POST /test
run:
    for row in body.rows:
        for value in body.rows:
            ignored = value
"#;
    let ctx = Context::from([("body".into(), json!({"rows": vec![0; 317]}))]);
    assert_eq!(
        run(source, ctx).await.0,
        StepOutcome::Failed("for loop iteration limit exceeded".into())
    );
}

#[test]
fn rest_test_command_executes_loop() {
    use assert_cmd::cargo::cargo_bin_cmd;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app.rune");
    std::fs::write(
        &file,
        r#"
@App
type = REST
@Route/POST /test
run:
    parsed = parse-json body
    for item in parsed.items:
        respond 200 { value: item }
    respond 204 "empty"
@Test/Loop
run:
    req = { method: "POST", path: "/test", body: { items: ["example"] } }
    res = test-request req
    assert res.body.value == "example"
    assert res.status == 200
"#,
    )
    .unwrap();
    cargo_bin_cmd!("vectrune")
        .args(["test", file.to_str().unwrap()])
        .assert()
        .success();
}
