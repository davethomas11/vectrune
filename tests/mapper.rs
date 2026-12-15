use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use rune_runtime::{
    apps::build_app_router,
    builtins::{builtin::mapper::execute, Context},
    core::{extract_data_sources, extract_schemas, AppState},
    rune_parser::parse_rune,
};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Arc};
use tower::ServiceExt;

const MAPPERS: &str = r#"
@Schema/Tax
name = string
amount = number

@Mapper/Defaults
name:
    when source.enterprise == "US": "STATE"
    when source.enterprise == "CA":
        "BRTAX"
    else: "VAT"

@Mapper/Tax
output = Tax
name:
    when source.kind in ["VAT", "GST",
                         "STATE"]: source.kind
    else: context.name
amount = source.amount
optional = source.missing ?? ""

@Mapper/Order
taxes.items = map each Tax source.taxes with context
literal = "source.not_a_path"
"#;

fn state(source: &str) -> AppState {
    let doc = parse_rune(source).unwrap();
    AppState {
        schemas: Arc::new(extract_schemas(&doc)),
        data_sources: Arc::new(extract_data_sources(&doc)),
        doc: Arc::new(doc),
        path: PathBuf::from("mapper-test.rune"),
    }
}

#[test]
fn composition_condition_order_schemas_and_context() {
    let state = state(MAPPERS);
    let mut ctx = Context::new();
    ctx.insert(
        "order".into(),
        json!({"enterprise":"CA","taxes":[
            {"kind":"GST","amount":2},{"kind":"unknown","amount":3}
        ]}),
    );
    let context = execute("Defaults order", &ctx, &state).unwrap();
    assert_eq!(context, json!({"name":"BRTAX"}));
    ctx.insert("defaults".into(), context);
    assert_eq!(
        execute("Order order with defaults", &ctx, &state).unwrap(),
        json!({
            "taxes":{"items":[
                {"name":"GST","amount":2,"optional":""},
                {"name":"BRTAX","amount":3,"optional":""}
            ]},
            "literal":"source.not_a_path"
        })
    );
    ctx.insert("empty".into(), json!({"taxes":[]}));
    assert_eq!(
        execute("Order empty with defaults", &ctx, &state).unwrap()["taxes"]["items"],
        json!([])
    );
    assert!(execute("Order order", &ctx, &state).is_err());
}

#[test]
fn errors_are_atomic_and_do_not_disclose_values() {
    let state = state(MAPPERS);
    let mut ctx = Context::new();
    ctx.insert(
        "input".into(),
        json!({"kind":"private-value","amount":"bad"}),
    );
    ctx.insert("defaults".into(), json!({"name":"STATE"}));
    ctx.insert("result".into(), json!("unchanged"));
    let before = ctx.clone();
    let error = execute("Tax input with defaults", &ctx, &state).unwrap_err();
    assert!(error.contains("output"));
    assert!(!error.contains("private-value"));
    assert_eq!(ctx, before);
    ctx.insert("input".into(), json!({"kind":"GST"}));
    assert!(execute("Tax input with defaults", &ctx, &state)
        .unwrap_err()
        .contains("amount"));
}

#[test]
fn string_construction_and_optional_paths_are_pure_and_strict() {
    let app = state(
        r#"
@Mapper/Strings
key = source.name + "_" + to-string source.number + "+" + context.suffix
missing = optional source.missing
empty = optional source.empty
explicitNull = optional source.nullValue
exponent = to-string 1e+2
fallback = optional source.missing ?? "default"
"#,
    );
    let mut ctx = Context::new();
    ctx.insert(
        "input".into(),
        json!({"name":"A","number":42,"empty":"","nullValue":null}),
    );
    ctx.insert("opts".into(), json!({"suffix":"Z"}));
    assert_eq!(
        execute("Strings input with opts", &ctx, &app).unwrap(),
        json!({
            "key":"A_42+Z", "missing":null, "empty":"", "explicitNull":null,
            "exponent":"100.0", "fallback":"default"
        })
    );
    for expr in [
        "source.missing",
        "to-string source.missing",
        "optional request.secret",
        "source.number + source.name",
        "\"a\" + source.missing",
    ] {
        let invalid = state(&format!("@Mapper/Invalid\nvalue = {expr}\n"));
        let before = ctx.clone();
        assert!(execute("Invalid input", &ctx, &invalid).is_err(), "{expr}");
        assert_eq!(ctx, before);
    }
}

#[test]
fn rejects_conflicting_paths_cycles_and_bad_fallbacks() {
    let mut ctx = Context::new();
    ctx.insert("input".into(), json!({}));
    for source in [
        "@Mapper/A\nx = {}\nx.y = 1\n",
        "@Mapper/A\nx = map A source\n",
        "@Mapper/A\nx = request.secret ?? \"safe\"\n",
        "@Mapper/A\nx = map each A source.missing\n",
        "@Mapper/A\nx:\n    when source.missing == 1: 2\n    else: 3\n",
        "@Mapper/A\nx:\n    when true: 2\n    else: request.secret\n",
        "@Mapper/A\nx = source.value ?? request.secret\n",
        "@Mapper/A\nx = map each Missing source.items\n",
    ] {
        assert!(
            execute("A input", &ctx, &state(source)).is_err(),
            "{source}"
        );
    }
}

#[test]
fn input_schema_scope_duplicates_and_limits() {
    let source = r#"
@Schema/Input
name = string
@Mapper/Child
input = Input
name = source.name
@Mapper/Parent
child = map Child source
"#;
    let app = state(source);
    let mut ctx = Context::new();
    ctx.insert("items".into(), json!([{"name":"a"}, {"name":"b"}]));
    assert_eq!(
        execute("each Parent items", &ctx, &app).unwrap(),
        json!([
            {"child":{"name":"a"}},{"child":{"name":"b"}}
        ])
    );
    ctx.insert("bad".into(), json!({"name":1}));
    assert!(execute("Parent bad", &ctx, &app)
        .unwrap_err()
        .contains("input"));
    ctx.insert("items".into(), json!(vec![json!({"name":"x"}); 100_001]));
    assert!(execute("each Child items", &ctx, &app)
        .unwrap_err()
        .contains("limit"));
    assert!(parse_rune("@Mapper/A\nx = 1\nx = 2\n").is_err());
    assert!(parse_rune("@Mapper/A\nx:\n    else: 1\nx = 2\n").is_err());
    ctx.insert("empty".into(), json!([]));
    let invalid = state("@Mapper/Invalid\noutput = Unknown\nfield = source.name\n");
    assert!(execute("each Invalid empty", &ctx, &invalid).is_err());
    let invalid = state("@Mapper/Invalid\nfield = map each Missing source.items\n");
    assert!(execute("each Invalid empty", &ctx, &invalid).is_err());
    let long = format!(
        "@Mapper/Invalid\nfield = {}\n",
        vec!["source.x"; 70].join(" ?? ")
    );
    assert!(execute("each Invalid empty", &ctx, &state(&long))
        .unwrap_err()
        .contains("limit"));
}

#[test]
fn mapper_composition_across_imports() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("child.rune"),
        "@Mapper/Child\nvalue = source.value\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("main.rune"),
        "import \"child.rune\"\n@Mapper/Parent\nchild = map Child source\n",
    )
    .unwrap();
    let doc =
        rune_runtime::rune_parser::load_rune_document_from_path(&dir.path().join("main.rune"))
            .unwrap();
    let state = AppState {
        schemas: Arc::new(extract_schemas(&doc)),
        data_sources: Arc::new(extract_data_sources(&doc)),
        doc: Arc::new(doc),
        path: dir.path().join("main.rune"),
    };
    let mut ctx = Context::new();
    ctx.insert("input".into(), json!({"value": "ok"}));
    assert_eq!(
        execute("Parent input", &ctx, &state).unwrap(),
        json!({"child": {"value":"ok"}})
    );
}

#[test]
fn developer_checks_schemas_and_ignores_conditional_branches() {
    let doc = parse_rune(MAPPERS).unwrap();
    assert!(rune_runtime::cli::developer::check(&doc).is_empty());
    let doc = parse_rune(&MAPPERS.replace("output = Tax", "output = Missing")).unwrap();
    assert!(rune_runtime::cli::developer::check(&doc)
        .iter()
        .any(|d| d.code == "mapper-schema"));
}

#[tokio::test]
async fn backend_assignment_runs_mappers() {
    let source = format!(
        r#"
@App
type = REST
@Route/POST/map
run:
    request = parse-json body
    defaults = map Defaults request
    result = map Order request with defaults
    respond 200 result
{MAPPERS}
"#
    );
    let response = build_app_router(state(&source))
        .await
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/map")
                .body(Body::from(
                    r#"{"enterprise":"US","taxes":[{"kind":"unknown","amount":1}]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["taxes"]["items"][0]["name"], "STATE");
}
