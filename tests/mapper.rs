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
    when src.enterprise == "US": "STATE"
    when source.enterprise == "CA":
        "BRTAX"
    else: "VAT"

@Mapper/Tax
config {
    output = Tax
}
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
fn mapper_reads_named_and_unnamed_values_without_ambient_context() {
    let app = state(
        r#"
@Values
prefix = "ROOT"
@Values/mappingValues
taxTypes = ["GST", "VAT"]
label = "named"
@Values/other
suffix = "other"

@Mapper/Child
value = src
label = ctx

@Mapper/Test
copied = values.taxTypes
qualified = values.mappingValues.taxTypes
joined = values.prefix + "_" + values.suffix
selection:
    when src.type in values.taxTypes: values.mappingValues.label
    else: "unknown"
child = map each Child values.taxTypes with values.mappingValues.label
"#,
    );
    let mut vars = Context::new();
    vars.insert("input".into(), json!({"type":"GST"}));
    vars.insert("values".into(), json!({"taxTypes":["SHADOW"]}));
    assert_eq!(
        execute("Test input", &vars, &app).unwrap(),
        json!({
            "copied":["GST","VAT"], "qualified":["GST","VAT"], "joined":"ROOT_other",
            "selection":"named",
            "child":[{"value":"GST","label":"named"},{"value":"VAT","label":"named"}]
        })
    );
    assert!(parse_rune("@Values/mappingValues\nbad = [not-json]\n").is_err());
}

#[test]
fn duplicate_mapper_values_require_explicit_namespace() {
    let app = state(
        r#"
@Values
label = "root"
@Values/first
label = "first"
@Values/second
label = "second"
@Values/shadow
other = "named"
@Values/objects
shadow = {"missing": "object-value"}
@Mapper/Qualified
root = values.root.label
first = values.first.label
second = values.second.label
@Mapper/Ambiguous
value = values.label ?? "fallback"
@Mapper/Missing
value = values.absent ?? "fallback"
@Mapper/NamespacePrecedence
value = values.shadow.missing ?? "fallback"
"#,
    );
    let mut vars = Context::new();
    vars.insert("input".into(), json!({}));
    assert_eq!(
        execute("Qualified input", &vars, &app).unwrap(),
        json!({"root":"root", "first":"first", "second":"second"})
    );
    let before = vars.clone();
    assert!(execute("Ambiguous input", &vars, &app)
        .unwrap_err()
        .contains("ambiguous"));
    assert_eq!(
        execute("Missing input", &vars, &app).unwrap(),
        json!({"value":"fallback"})
    );
    assert_eq!(
        execute("NamespacePrecedence input", &vars, &app).unwrap(),
        json!({"value":"fallback"})
    );
    assert_eq!(vars, before);
    let reserved = state("@Values/root\nitem = 1\n@Mapper/A\nitem = values.item\n");
    assert!(execute("A input", &vars, &reserved)
        .unwrap_err()
        .contains("reserved"));
}

#[test]
fn src_is_an_alias_in_mapper_expressions_and_composition() {
    let app = state(
        r#"
@Mapper/Child
value = src.value
whole = src
parent = context.name

@Mapper/Parent
original = source.name
alias = src.name
combined = src.name + "_" + to-string src.number
missing = optional src.absent
fallback = src.absent ?? "default"
selection:
    when src.name == "sample": src.name
    else: "other"
child = map Child src.child with src
children = map each Child src.children with source
"#,
    );
    let mut ctx = Context::new();
    ctx.insert(
        "input".into(),
        json!({"name":"sample", "number":3, "child":{"value":1}, "children":[{"value":2}]}),
    );
    ctx.insert("src".into(), json!({"name":"ambient"}));
    let identity = state("@Mapper/Identity\nvalue = src.name\n");
    assert_eq!(
        execute("Identity src", &ctx, &identity).unwrap(),
        json!({"value":"ambient"})
    );
    let result = execute("Parent input", &ctx, &app).unwrap();
    assert_eq!(
        result,
        json!({
            "original":"sample", "alias":"sample", "combined":"sample_3",
            "missing":null, "fallback":"default", "selection":"sample",
            "child":{"value":1,"whole":{"value":1},"parent":"sample"},
            "children":[{"value":2,"whole":{"value":2},"parent":"sample"}]
        })
    );
    let invalid = state("@Mapper/Invalid\nvalue = src.absent\n");
    let before = ctx.clone();
    assert!(execute("Invalid input", &ctx, &invalid)
        .unwrap_err()
        .contains("missing path"));
    assert_eq!(ctx, before);
    let invalid = state("@Mapper/Invalid\nvalue = srcExtra.name\n");
    assert!(execute("Invalid input", &ctx, &invalid).is_err());
}

#[test]
fn ctx_is_an_explicit_context_alias_in_mapper_expressions_and_composition() {
    let app = state(
        r#"
@Mapper/Child
value = src.value
alias = ctx.name
original = context.name
whole = ctx

@Mapper/Parent
name = ctx.name
fallback = ctx.missing ?? "default"
missing = optional ctx.missing
combined = src.value + "_" + ctx.name
selected:
    when ctx.name == "explicit": ctx.name
    else: "other"
child = map Child src.child with ctx
children = map each Child ctx.children with context
"#,
    );
    let mut vars = Context::new();
    vars.insert("input".into(), json!({"value":"item", "child":{"value":1}}));
    vars.insert(
        "options".into(),
        json!({"name":"explicit", "children":[{"value":2}]}),
    );
    vars.insert("ctx".into(), json!({"name":"ambient"}));
    let result = execute("Parent input with options", &vars, &app).unwrap();
    assert_eq!(result["name"], "explicit");
    assert_eq!(result["combined"], "item_explicit");
    assert_eq!(result["fallback"], "default");
    assert_eq!(result["missing"], Value::Null);
    assert_eq!(result["selected"], "explicit");
    assert_eq!(result["child"]["alias"], "explicit");
    assert_eq!(result["child"]["original"], "explicit");
    assert_eq!(result["child"]["whole"], vars["options"]);
    assert_eq!(result["children"][0]["alias"], "explicit");

    let before = vars.clone();
    let error = execute("Parent input", &vars, &app).unwrap_err();
    assert!(error.contains("missing path"));
    assert_eq!(vars, before);
    let invalid = state("@Mapper/Invalid\nvalue = ctxExtra.name\n");
    assert!(execute("Invalid input with options", &vars, &invalid).is_err());
    let identity = state("@Mapper/Identity\nvalue = ctx.name\n");
    assert_eq!(
        execute("Identity input with ctx", &vars, &identity).unwrap(),
        json!({"value":"ambient"})
    );
}

#[test]
fn inheritance_overrides_before_evaluation_and_preserves_output_names() {
    let app = state(
        r#"
@Mapper/Base
phone = src.requiredPhone
config = src.config
input = src.input
output = src.output
conditional:
    when src.missing == true: "bad"
    else: "bad"

@Mapper/Extra
city = src.city

@Mapper/Child(Base & Extra)
config {
    input = Required
    output = Result
}
phone = src.phone ?? ""
conditional = "replaced"

@Schema/Required
city = string
@Schema/Result
phone = string
city = string
"#,
    );
    let mut vars = Context::new();
    vars.insert(
        "input".into(),
        json!({"city":"Example", "config":"c", "input":"i", "output":"o"}),
    );
    assert_eq!(
        execute("Child input", &vars, &app).unwrap(),
        json!({
            "phone":"", "city":"Example", "config":"c", "input":"i", "output":"o", "conditional":"replaced"
        })
    );
    let longhand = state("@Mapper/Base\nfield = src.field\n@Mapper/Child\nconfig {\nextends = Base\n}\nfield = \"override\"\n");
    assert_eq!(
        execute("Child input", &vars, &longhand).unwrap(),
        json!({"field":"override"})
    );
}

#[test]
fn inherited_schemas_validate_source_and_final_output() {
    let app = state(
        r#"
@Schema/ParentInput
first = string
@Schema/ChildInput
second = string
@Schema/ParentOutput
result = string
@Schema/ChildOutput
extra = string
@Mapper/Base
config {
    input = ParentInput
    output = ParentOutput
}
result = src.first
@Mapper/Child(Base)
config {
    input = ChildInput
    output = ChildOutput
}
result = src.second
extra = "yes"
"#,
    );
    let mut vars = Context::new();
    vars.insert("value".into(), json!({"first":"a", "second":"b"}));
    assert_eq!(
        execute("Child value", &vars, &app).unwrap(),
        json!({"result":"b","extra":"yes"})
    );
    vars.insert("value".into(), json!({"second":"b"}));
    assert!(execute("Child value", &vars, &app)
        .unwrap_err()
        .contains("Base` input"));
    vars.insert("value".into(), json!({"first":"a"}));
    assert!(execute("Child value", &vars, &app)
        .unwrap_err()
        .contains("Child` input"));
    let invalid = state(
        r#"
@Schema/ParentOutput
result = string
@Mapper/Base
config {
    output = ParentOutput
}
result = "good"
@Mapper/Child(Base)
result = 1
"#,
    );
    assert!(execute("Child value", &vars, &invalid)
        .unwrap_err()
        .contains("Base` output"));
}

#[test]
fn inheritance_rejects_conflicts_cycles_and_invalid_config() {
    let mut vars = Context::new();
    vars.insert("value".into(), json!({}));
    for source in [
        "@Mapper/A\nx = 1\n@Mapper/B\nx = 2\n@Mapper/C(A & B)\ny = 3\n",
        "@Mapper/A(B)\nx = 1\n@Mapper/B(A)\ny = 2\n",
        "@Mapper/C(Missing)\nx = 1\n",
        "@Mapper/A\nx = 1\n@Mapper/C(A)\nconfig {\nextends = A\n}\n",
        "@Mapper/C\nconfig {\nunknown = Value\n}\n",
        "@Mapper/C\nconfig {\nextends = A | B\n}\n",
        "@Mapper/A\nx = 1\n@Mapper/C(A &)\ny = 1\n",
        "@Mapper/A\nx = 1\n@Mapper/B\nx.y = 2\n@Mapper/C(A & B)\nz = 3\n",
    ] {
        assert!(
            execute("C value", &vars, &state(source)).is_err(),
            "{source}"
        );
    }
    let app = state("@Mapper/A\nx = 1\n@Mapper/B\nx = 2\n@Mapper/C(A & B)\nx = 3\n");
    assert_eq!(execute("C value", &vars, &app).unwrap(), json!({"x":3}));
    let app =
        state("@Mapper/A\nx = 1\n@Mapper/B(A)\ny = 2\n@Mapper/D(A)\nz = 3\n@Mapper/C(B & D)\n");
    assert_eq!(
        execute("C value", &vars, &app).unwrap(),
        json!({"x":1,"y":2,"z":3})
    );
}

#[test]
fn mapper_config_survives_document_roundtrip() {
    let source = r#"
@Schema/Required
config = string
@Mapper/Parent
config {
    input = Required
}
config = src.config
input = "field"
@Mapper/Child(Parent)
output = "field"
"#;
    let doc = parse_rune(source).unwrap();
    let json = doc.to_json();
    assert_eq!(
        json["Mapper"]["Parent"]["$mapper_config"]["input"],
        "Required"
    );
    let roundtrip = rune_runtime::rune_ast::RuneDocument::from_json(&json);
    let text = roundtrip.to_string();
    let parsed = parse_rune(&text).unwrap();
    assert_eq!(parsed.to_json()["Mapper"], json["Mapper"]);
    assert_eq!(parsed.to_json()["Schema"], json["Schema"]);
    let mut vars = Context::new();
    vars.insert("value".into(), json!({"config":"ok"}));
    let app = AppState {
        schemas: Arc::new(extract_schemas(&parsed)),
        data_sources: Arc::new(extract_data_sources(&parsed)),
        doc: Arc::new(parsed),
        path: PathBuf::from("mapper-roundtrip.rune"),
    };
    assert_eq!(
        execute("Child value", &vars, &app).unwrap(),
        json!({
            "config":"ok", "input":"field", "output":"field"
        })
    );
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
config {
    input = Input
}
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
    let invalid = state("@Mapper/Invalid\nconfig {\noutput = Unknown\n}\nfield = source.name\n");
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
        "@Values/imported\nlabel = \"imported\"\n@Mapper/Child\nvalue = source.value\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("main.rune"),
        "import \"child.rune\"\n@Mapper/Parent\nchild = map Child source\n@Mapper/Inherited(Child)\nextra = values.label\n",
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
    assert_eq!(
        execute("Inherited input", &ctx, &state).unwrap(),
        json!({"value":"ok", "extra":"imported"})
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

#[test]
fn developer_preflights_mapper_definitions_and_calls() {
    let cases = [
        ("@Mapper/Bad\nx = request.secret\n", "invalid or unscoped"),
        ("@Mapper/Bad\nx = src.x +\n", "invalid or unscoped"),
        ("@Mapper/Bad\nx:\n    when src.x == 1: \"yes\"\n", "requires else"),
        ("@Mapper/Bad\nx = map Missing src\n", "unknown mapper"),
        ("@Mapper/Bad(Missing)\nx = 1\n", "unknown mapper"),
        ("@Mapper/Bad\nx = map Bad src\n", "recursive"),
        ("@Mapper/Bad(Other)\n@Mapper/Other(Bad)\n", "inheritance cycle"),
        ("@Mapper/Bad\nx = 1\nx.y = 2\n", "conflicting output paths"),
        ("@Mapper/Bad\nx = values.unknown\n", "unknown values path"),
        ("@Values/one\nname = \"one\"\n@Values/two\nname = \"two\"\n@Mapper/Bad\nx = values.name ?? \"default\"\n", "ambiguous values"),
        ("@Mapper/Bad\nconfig {\ninput = Missing\n}\nx = 1\n", "unknown schema"),
    ];
    for (source, expected) in cases {
        let doc = parse_rune(source).unwrap();
        let diagnostics = rune_runtime::cli::developer::check(&doc);
        assert!(
            diagnostics.iter().any(|d| d.severity == "error"
                && d.code == "mapper-definition"
                && d.message.contains(expected)),
            "{source}: {diagnostics:?}"
        );
    }

    let doc = parse_rune("@Route/GET/test\nrun:\n    result = map Missing item\n").unwrap();
    assert!(rune_runtime::cli::developer::check(&doc)
        .iter()
        .any(|d| d.code == "mapper-reference" && d.message.contains("unknown mapper")));
    let doc = parse_rune("@Route/GET/test\nrun:\n    result = map\n").unwrap();
    assert!(rune_runtime::cli::developer::check(&doc)
        .iter()
        .any(|d| d.code == "mapper-reference" && d.message.contains("expected")));
    let doc =
        parse_rune("@Mapper/Good\nx = values.missing ?? \"default\"\ny = optional values.absent\n")
            .unwrap();
    assert!(rune_runtime::cli::developer::check(&doc).is_empty());
    let doc = parse_rune("@Widget/Example\nrun:\n    result = map Missing item\n").unwrap();
    assert!(!rune_runtime::cli::developer::check(&doc)
        .iter()
        .any(|d| d.code == "mapper-reference"));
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
