//! Every path that compares values, driven by `tests/conformance/comparisons.json`.
//! `loose` records what `==` returns on each path today, including where paths disagree,
//! so a change to `==` has to be made on purpose.
use rune_runtime::{
    builtins::Context,
    core::{execute_steps_outcome, AppState, StepOutcome},
    rune_parser::parse_rune,
};
use serde_json::{json, Value};
use std::{collections::HashMap, io::Cursor, sync::Arc};

fn rows() -> Vec<Value> {
    serde_json::from_str(include_str!("conformance/comparisons.json")).unwrap()
}

/// Runs `steps` with `a` and `b` in context and reports which response it gave.
async fn native(steps: &str, a: &Value, b: &Value) -> Value {
    let document = parse_rune(&format!("@Route/GET /test\nrun:\n{steps}")).unwrap();
    let run = document.sections[0].series["run"].clone();
    let state = AppState {
        doc: Arc::new(document),
        schemas: Arc::new(HashMap::new()),
        data_sources: Arc::new(HashMap::new()),
        path: Default::default(),
    };
    let mut ctx = Context::new();
    ctx.insert("a".into(), a.clone());
    ctx.insert("b".into(), b.clone());
    ctx.insert("rows".into(), json!([{ "v": a }]));
    match execute_steps_outcome(state, &run, &mut ctx).await {
        StepOutcome::Responded(200, body) => json!(body == "yes"),
        StepOutcome::Responded(400, _) => json!(false),
        StepOutcome::Responded(status, body) => json!(format!("{status} {body}")),
        StepOutcome::Failed(error) => json!(format!("error: {error}")),
        StepOutcome::Completed => json!("no response"),
    }
}

fn vect(op: &str, a: &Value, b: &Value) -> Value {
    let source = format!(
        "a = {a}\nb = {b}\nif a {op} b:\n    stdio -> \"yes\"\nelse:\n    stdio -> \"no\"\n"
    );
    let program = match rune_runtime::cli::vect::parse_program(&source) {
        Ok(program) => program,
        Err(error) => return json!(format!("error: {error}")),
    };
    let mut output = Vec::new();
    match rune_runtime::cli::vect::run_program_with_io(&program, &mut Cursor::new(""), &mut output)
    {
        Ok(_) => json!(String::from_utf8(output).unwrap().trim() == "yes"),
        Err(error) => json!(format!("error: {error}")),
    }
}

async fn observe(op: &str, a: &Value, b: &Value) -> Value {
    json!({
        "if": native(&format!("    if a {op} b:\n        respond 200 \"yes\"\n    respond 200 \"no\"\n"), a, b).await,
        "expression": native(&format!("    r = {{ eq: a {op} b }}\n    if r.eq == true:\n        respond 200 \"yes\"\n    respond 200 \"no\"\n"), a, b).await,
        "find": native(&format!("    hit = rows.find it.v {op} b\n    if hit != null:\n        respond 200 \"yes\"\n    respond 200 \"no\"\n"), a, b).await,
        "validate": native(&format!("    validate a {op} b \"different\"\n    respond 200 \"yes\"\n"), a, b).await,
        "vect": vect(op, a, b),
    })
}

/// Guards the harness itself: every path must tell obviously equal and different values apart.
#[tokio::test]
async fn every_path_answers_both_ways() {
    for (a, b, expected) in [("x", "x", true), ("x", "y", false)] {
        let actual = observe("==", &json!(a), &json!(b)).await;
        for (path, value) in actual.as_object().unwrap() {
            assert_eq!(*value, json!(expected), "`{path}` on {a} == {b}");
        }
    }
}

#[tokio::test]
async fn loose_equality_stays_as_recorded() {
    let mut changed = Vec::new();
    for row in rows() {
        let actual = observe("==", &row["a"], &row["b"]).await;
        for (path, value) in actual.as_object().unwrap() {
            if row["loose"][path] != *value {
                changed.push(format!(
                    "{} == {} on `{path}`: recorded {}, got {value}",
                    row["a"], row["b"], row["loose"][path]
                ));
            }
        }
    }
    assert!(changed.is_empty(), "{}", changed.join("\n"));
}

/// `===` has one answer, and every path must give it.
#[tokio::test]
async fn strict_equality_agrees_on_every_path() {
    let mut wrong = Vec::new();
    for row in rows() {
        for (a, b) in [(&row["a"], &row["b"]), (&row["b"], &row["a"])] {
            for (op, expected) in [
                ("===", row["strict"].as_bool().unwrap()),
                ("!==", !row["strict"].as_bool().unwrap()),
            ] {
                for (path, value) in observe(op, a, b).await.as_object().unwrap() {
                    if *value != json!(expected) {
                        wrong.push(format!(
                            "{a} {op} {b} on `{path}`: expected {expected}, got {value}"
                        ));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[tokio::test]
async fn strict_operators_inside_text_are_text() {
    let (a, b) = (json!("x === y"), json!("x !== y"));
    for steps in [
        "    if a === \"x === y\":\n        respond 200 \"yes\"\n    respond 200 \"no\"\n",
        "    if b != \"x === y\":\n        respond 200 \"yes\"\n    respond 200 \"no\"\n",
        "    if a===\"x === y\":\n        respond 200 \"yes\"\n    respond 200 \"no\"\n",
        "    if b!==a:\n        respond 200 \"yes\"\n    respond 200 \"no\"\n",
    ] {
        assert_eq!(native(steps, &a, &b).await, json!(true), "{steps}");
    }
}

#[tokio::test]
async fn server_rendered_dotted_keys_are_literal_in_component_scope() {
    let document = parse_rune(
        r#"
@App
name = SSR
type = REST

@Frontend
type = rune-web
path = %ROOT%
page = home
locale = en

@I18N/en
Editor {
    title = "Edit Rune source"
    other = "Other label"
}

@Component/Editor
props: [title]
view:
    h1 "{title}"
    summary "%i18n.Editor.title%"
    textarea aria-label="%i18n.Editor.title%"
    p "{i18n.Editor[title]}"
    p "{i18n.Editor['title']}"

@Page/home
title = SSR
view:
    Editor title=other
"#,
    )
    .unwrap();
    let html = rune_runtime::apps::rune_web::render_html_for_path(&document, "/")
        .await
        .unwrap();
    let body = html.split("<script").next().unwrap();
    assert!(
        body.contains("<summary>Edit Rune source</summary>"),
        "{body}"
    );
    assert!(body.contains("aria-label=\"Edit Rune source\""), "{body}");
    assert!(
        body.contains("<p>Other label</p><p>Edit Rune source</p>"),
        "{body}"
    );
}

/// Server-rendered pages have their own condition evaluator.
#[tokio::test]
async fn strict_equality_works_in_server_rendered_views() {
    let document = parse_rune(
        "@App\nname = SSR\ntype = REST\n\n@Frontend\ntype = rune-web\npath = %ROOT%\npage = home\n\n@Logic/home\nstate:\n    text = \"7\"\n    number = 7\n\n@Page/home\ntitle = SSR\nlogic = home\nview:\n    main:\n        if text === number:\n            p \"WRONG\"\n        if text !== number:\n            p \"DIFFERENT\"\n        if number === 7:\n            p \"SAME\"\n        if text == number:\n            p \"LOOSE_MATCH\"\n        if text != number:\n            p \"LOOSE_MISMATCH\"\n",
    )
    .unwrap();
    let html = rune_runtime::apps::rune_web::render_html_for_path(&document, "/")
        .await
        .unwrap();
    let body = html.split("<script").next().unwrap();
    assert!(!body.contains("WRONG"), "{body}");
    assert!(!body.contains("LOOSE_MISMATCH"), "{body}");
    assert!(
        body.contains("DIFFERENT") && body.contains("SAME") && body.contains("LOOSE_MATCH"),
        "{body}"
    );
}

/// Server-rendered loose `==` / `!=` must agree with the browser evaluator across the conformance matrix.
#[tokio::test]
async fn loose_equality_in_server_rendered_views_matches_browser() {
    let mut mismatches = Vec::new();
    for row in rows() {
        let a = &row["a"];
        let b = &row["b"];
        let expected = row["loose"]["ssr"].as_bool().unwrap();
        assert_eq!(
            row["loose"]["ssr"], row["loose"]["web"],
            "SSR loose equality for {a} == {b} should match browser"
        );
        let source = format!(
            "@App\nname = SSR\ntype = REST\n\n@Frontend\ntype = rune-web\npath = %ROOT%\npage = home\n\n@Logic/home\nstate:\n    a = {a}\n    b = {b}\n\n@Page/home\ntitle = SSR\nlogic = home\nview:\n    main:\n        if a == b:\n            p \"EQ_YES\"\n        if a != b:\n            p \"NE_YES\"\n"
        );
        let document = parse_rune(&source).unwrap();
        let html = rune_runtime::apps::rune_web::render_html_for_path(&document, "/")
            .await
            .unwrap();
        let body = html.split("<script").next().unwrap();
        let eq_yes = body.contains("EQ_YES");
        let ne_yes = body.contains("NE_YES");
        if eq_yes != expected || ne_yes != !expected {
            mismatches.push(format!(
                "{a} == {b}: browser expects {expected}, SSR got eq={eq_yes}, ne={ne_yes}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// `vectrune test` assertions accept the strict operators and fail when they should.
#[test]
fn strict_operators_work_in_test_assertions() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    write("app.rune", "#!RUNE\n@App\nname = T\ntype = REST\n\n@Route/GET/x\nrun:\n    respond 200 { n: 7, s: \"7\" }\n");
    let run = |assertion: &str| {
        write("a.test.rune", &format!("#!RUNE\nimport \"app.rune\"\n\n@Test/Strict\nrun:\n    request = {{ method: \"GET\", path: \"/x\" }}\n    response = test-request request\n    assert {assertion}\n"));
        std::process::Command::new(env!("CARGO_BIN_EXE_vectrune"))
            .args(["test", dir.path().to_str().unwrap(), "--type", "native"])
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(run("response.body.n === 7"));
    assert!(run("response.body.s !== 7"));
    assert!(!run("response.body.s === 7"));
    assert!(!run("response.body.n !== 7"));
}

/// `a.or` and `a.and` are fields, not operators.
#[tokio::test]
async fn fields_named_like_operators_are_fields() {
    let a = json!({ "or": 1, "and": 2, "not": 3, "contains": "xyz" });
    for (condition, expected) in [
        ("a.or == 1", true),
        ("a.or == 99", false),
        ("a.and == 2", true),
        ("a.and == 99", false),
        ("a.not == 3", true),
        ("a.contains == \"xyz\"", true),
        ("a.or == 99 or a.and == 2", true),
        ("a.or == 1 and a.and == 99", false),
        ("a.or", true),
    ] {
        let steps =
            format!("    if {condition}:\n        respond 200 \"yes\"\n    respond 200 \"no\"\n");
        assert_eq!(
            native(&steps, &a, &Value::Null).await,
            json!(expected),
            "{condition}"
        );
    }
}

/// The browser receives a real null in page state, so the server must use one too.
#[tokio::test]
async fn null_page_state_is_null_in_server_rendered_views() {
    let document = parse_rune(
        "@App\nname = SSR\ntype = REST\n\n@Frontend\ntype = rune-web\npath = %ROOT%\npage = home\n\n@Logic/home\nstate:\n    text = \"null\"\n    empty = null\n\n@Page/home\ntitle = SSR\nlogic = home\nview:\n    main:\n        if text === empty:\n            p \"WRONG-STRICT\"\n        if empty:\n            p \"WRONG-TRUTHY\"\n        if text !== empty:\n            p \"DIFFERENT\"\n",
    )
    .unwrap();
    let html = rune_runtime::apps::rune_web::render_html_for_path(&document, "/")
        .await
        .unwrap();
    let body = html.split("<script").next().unwrap();
    assert!(!body.contains("WRONG"), "{body}");
    assert!(body.contains("DIFFERENT"), "{body}");
}
