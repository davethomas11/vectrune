use rune_runtime::{
    builtins::Context,
    core::{execute_steps_outcome, extract_data_sources, extract_schemas, AppState, StepOutcome},
    rune_parser::parse_rune,
};
use serde_json::json;
use std::{path::PathBuf, sync::Arc};

#[tokio::test]
async fn list_map_is_dispatched_and_fails_before_later_steps() {
    let doc = parse_rune(
        r#"
@Route/POST /map
run:
    ids = list.map body.items "Item.ItemID"
    respond 200 ids
"#,
    )
    .unwrap();
    let steps = doc.sections[0].series["run"].clone();
    let state = AppState {
        schemas: Arc::new(extract_schemas(&doc)),
        data_sources: Arc::new(extract_data_sources(&doc)),
        doc: Arc::new(doc),
        path: PathBuf::new(),
    };
    let mut ctx = Context::from([(
        "body".into(),
        json!({"items": [{"Item": {"ItemID": "a"}}, {"Item": {"ItemID": null}}]}),
    )]);
    assert!(matches!(
        execute_steps_outcome(state.clone(), &steps, &mut ctx).await,
        StepOutcome::Responded(200, _)
    ));
    assert_eq!(ctx["ids"], json!(["a", null]));
    let mut ctx = Context::from([
        ("body".into(), json!({"items": [{"Item": {}}]})),
        ("ids".into(), json!("unchanged")),
    ]);
    assert_eq!(
        execute_steps_outcome(state, &steps, &mut ctx).await,
        StepOutcome::Failed("list.map: missing field at index 0".into())
    );
    assert_eq!(ctx["ids"], json!("unchanged"));
}

#[test]
fn list_map_works_in_vectrune_test() {
    use assert_cmd::cargo::cargo_bin_cmd;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app.rune");
    std::fs::write(&file, r#"
@App
type = REST
@Route/POST /map
run:
    data = parse-json body
    ids = list.map data.items "Item.ItemID"
    respond 200 { ids: ids }
@Test/Projection
run:
    req = { method: "POST", path: "/map", body: { items: [{ Item: { ItemID: "a" } }, { Item: { ItemID: "b" } }] } }
    res = test-request req
    assert res.status == 200
    assert res.body.ids[0] == "a"
    assert res.body.ids[1] == "b"
"#).unwrap();
    cargo_bin_cmd!("vectrune")
        .args(["test", file.to_str().unwrap()])
        .assert()
        .success();
}
