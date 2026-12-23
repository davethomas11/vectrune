use assert_cmd::Command;
use serde_json::Value;
use std::fs;

fn cli() -> Command {
    assert_cmd::cargo::cargo_bin_cmd!("vectrune")
}

#[test]
fn check_reports_imported_mapper_errors_without_running_app() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app.rune");
    let mappings = dir.path().join("mappings.rune");
    fs::write(&app, "import \"mappings.rune\"\n@App\ntype = REST\n@Route/GET/test\nrun:\n    result = map Missing input\n").unwrap();
    fs::write(&mappings, "@Mapper/Unused\nfield = values.unknown\n").unwrap();
    let report = json(cli().arg("check").arg(&app).arg("--json"), false);
    let text = report.to_string();
    assert!(
        text.contains("mapper-definition") && text.contains("unknown values path"),
        "{text}"
    );
    assert!(
        text.contains("mappings.rune") && text.contains("@Mapper/Unused"),
        "{text}"
    );
    assert!(
        text.contains("mapper-reference") && text.contains("unknown mapper"),
        "{text}"
    );
}

#[test]
fn is_set_checks_presence_for_negative_and_null_request_values() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.rune"),
        include_str!("../examples/language/presence_check.rune"),
    )
    .unwrap();
    let suite = dir.path().join("presence.test.rune");
    fs::write(
        &suite,
        r#"import "app.rune"

@Test/NegativeValuesArePresent
run:
    request = { method: "POST", path: "/response", body: { response: -1 } }
    reply = test-request request
    assert reply.status == 200
    assert reply.body.present == true
    request.body.response = -0.5
    reply = test-request request
    assert reply.status == 200
    assert reply.body.present == true

@Test/NullAndMissingAreDistinct
run:
    request = { method: "POST", path: "/response", body: { response: null } }
    reply = test-request request
    assert reply.status == 200
    assert reply.body.present == true
    request.body = {}
    reply = test-request request
    assert reply.status == 200
    assert reply.body.present == false
"#,
    )
    .unwrap();
    let report = json(cli().arg("test").arg(suite).arg("--json"), true);
    assert_eq!(report["passed"], 2, "{report}");
}

#[test]
fn memory_keys_can_resolve_to_separate_learner_records() {
    let suite = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples/data/memory/learner_records.test.rune");
    let report = json(cli().arg("test").arg(suite).arg("--json"), true);
    assert_eq!(report["passed"], 3, "{report}");
}

#[test]
fn values_arrays_are_available_as_lists_in_route_context() {
    let source = include_str!("../examples/language/values_arrays.rune");
    let doc = rune_runtime::rune_parser::parse_rune(source).unwrap();
    let exported = rune_runtime::rune_parser::parse_rune(&doc.to_string()).unwrap();
    let values = |doc: rune_runtime::rune_ast::RuneDocument| {
        doc.sections
            .into_iter()
            .find(|section| section.path == ["Values"])
            .unwrap()
            .kv
    };
    assert_eq!(values(doc), values(exported));
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app.rune");
    let suite = dir.path().join("values.test.rune");
    fs::write(&app, source).unwrap();
    fs::write(
        &suite,
        r#"import "app.rune"

@Test/ListConstants
run:
    request = { path: "/values" }
    response = test-request request
    assert response.status == 200
    assert response.body.points[0] == 1
    assert response.body.points[1] == 2
    assert response.body.levels[0].badges[0] == "first"
    assert response.body.levels[1].visible == false
    assert response.body.empty == []
    assert response.body.literal == "[1,2]"
"#,
    )
    .unwrap();
    let report = json(cli().arg("test").arg(&suite).arg("--json"), true);
    assert_eq!(report["passed"], 1, "{report}");
}

fn json(command: &mut Command, success: bool) -> Value {
    let output = command.output().unwrap();
    assert_eq!(
        output.status.success(),
        success,
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("stdout must be a single JSON document")
}

#[test]
fn if_comparisons_evaluate_arithmetic_operands() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.rune"),
        include_str!("../examples/language/arithmetic_comparisons.rune"),
    )
    .unwrap();
    let suite = dir.path().join("scoring.test.rune");
    fs::write(
        &suite,
        r#"import "app.rune"

@Test/TwoArithmeticOperands
run:
    request = { path: "/score/below-threshold" }
    response = test-request request
    assert response.status == 200
    assert response.body.passed == false

@Test/ArithmeticAndPlainOperand
run:
    request = { path: "/score/above-threshold" }
    response = test-request request
    assert response.status == 200
    assert response.body.passed == true
"#,
    )
    .unwrap();
    let report = json(cli().arg("test").arg(suite).arg("--json"), true);
    assert_eq!(report["passed"], 2, "{report}");
}

#[test]
fn explicit_app_paths_keep_directory_test_projects_isolated() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first");
    let second = dir.path().join("second");
    for (app, setting) in [(&first, "first"), (&second, "second")] {
        fs::create_dir(app).unwrap();
        fs::write(
            app.join("app.rune"),
            format!(
                r#"@App
name = {setting}
type = REST

@Values
setting = "{setting}"

@Route/GET /settings
run:
    respond 200 {{ setting: setting }}
"#
            ),
        )
        .unwrap();
        fs::write(
            app.join("app.test.rune"),
            format!(
                r#"import "app.rune"

@Test/Settings
run:
    request = {{ path: "/settings" }}
    response = test-request request
    assert response.status == 200
    assert response.body.setting == "{setting}"
"#
            ),
        )
        .unwrap();
    }
    fs::write(
        second.join("extra.test.rune"),
        "@Test/OnlySecond\nrun:\n    assert true\n",
    )
    .unwrap();

    let merged = json(
        cli().current_dir(dir.path()).args(["test", "--json"]),
        false,
    );
    assert_eq!(merged["failed"], 1, "{merged}");
    let isolated = || {
        let mut command = cli();
        command
            .current_dir(dir.path())
            .args(["test", "--app", "first", "--app", "second", "--json"]);
        command
    };

    let report = json(isolated().args(["--filter", "Settings"]), true);
    assert_eq!(report["passed"], 2, "{report}");
    assert_eq!(report["tests"][0]["name"], "first::Settings");
    assert_eq!(report["tests"][1]["name"], "second::Settings");
    let listed = json(isolated().args(["--list", "--filter", "Settings"]), true);
    assert_eq!(
        listed["tests"],
        serde_json::json!(["first::Settings", "second::Settings"])
    );
    let filtered = json(isolated().args(["--filter", "OnlySecond"]), true);
    assert_eq!(filtered["passed"], 1, "{filtered}");
    assert_eq!(filtered["tests"][0]["name"], "second::OnlySecond");
}

const APP: &str = r#"@App
name = Test API
type = REST
@Route/POST /echo
run:
    data = parse-json body
    respond 201 data
@Route/GET /text
run:
    respond 200 "héllo, world"
@Route/GET /legacy
run:
    unknown-legacy-command
    respond 200 "OK"
"#;

#[test]
fn tests_real_routes_nested_objects_and_strict_assertions() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("app.rune"), APP).unwrap();
    let suite = dir.path().join("suite.rune");
    fs::write(&suite, r#"import "app.rune"
@Test/echo
run:
    req = { method: "POST", path: "/echo", headers: { "x-numeric": "123" }, body: { name: "Alice, = <3", role: "admin", tags: ["a", "b"], code: "007" } }
    res = test-request req
    assert res.status == 201
    assert res.body.name == "Alice, = <3"
    assert res.body.tags[0] == "a"
    assert res.body.role contains "min"
    assert res.body.code == "007"
@Test/text
run:
    req = { path: "/text" }
    res = test-request req
    assert res.status >= 200
    assert res.text == "héllo, world"
    assert res.headers["content-type"] contains "text/plain"
    legacy = { path: "/legacy" }
    legacyRes = test-request legacy
    assert legacyRes.status == 200
@Test/missing
run:
    assert missing == alsoMissing
@Test/failure
run:
    assert 1 == 2
@Test/unknown
run:
    typoo-command
    assert true
@Test/empty_assertions
run:
    value = 3
"#).unwrap();
    let report = json(
        cli()
            .args(["test"])
            .arg(&suite)
            .args(["--filter", "echo", "--json"]),
        true,
    );
    assert_eq!(report["passed"], 1);
    assert_eq!(report["tests"][0]["assertions"], 5);
    let report = json(
        cli()
            .arg("test")
            .arg(&suite)
            .args(["--filter", "text", "--json"]),
        true,
    );
    assert_eq!(report["tests"][0]["assertions"], 4);
    let report = json(
        cli()
            .args(["--log-level", "info", "test"])
            .arg(&suite)
            .arg("--json"),
        false,
    );
    assert_eq!(report["passed"], 2);
    assert_eq!(report["failed"], 4);
    let errors = report["tests"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["error"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(errors.contains("Unresolved assertion operand"), "{errors}");
    assert!(errors.contains("actual: 1"), "{errors}");
    assert!(errors.contains("no assertions"), "{errors}");
    assert!(
        errors.contains("Unknown builtin: typoo-command"),
        "{errors}"
    );
}

#[test]
fn discovery_imports_and_read_only_listing() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("node_modules")).unwrap();
    fs::write(
        dir.path().join("node_modules/broken.rune"),
        "import \"absent\"",
    )
    .unwrap();
    fs::write(dir.path().join("app.rune"), APP).unwrap();
    fs::write(
        dir.path().join("suite.rune"),
        "import \"app.rune\"\n@Test/example\nrun:\n    assert true\n",
    )
    .unwrap();
    let report = json(
        cli().arg("test").arg(dir.path()).args(["--list", "--json"]),
        true,
    );
    assert_eq!(report["tests"], serde_json::json!(["example"]));
    json(cli().arg("test").arg(dir.path()).arg("--json"), true);
    json(cli().current_dir(dir.path()).args(["test", "--json"]), true);
    json(cli().arg("check").arg(dir.path()).arg("--json"), true);
    // List and check do not execute startup; doctor likewise only inspects the project.
    fs::write(
        dir.path().join("startup.rune"),
        "@App\nrun:\n    csv.write should-not-exist.csv []\n",
    )
    .unwrap();
    json(
        cli().arg("test").arg(dir.path()).args(["--list", "--json"]),
        true,
    );
    json(cli().arg("doctor").arg(dir.path()).arg("--json"), true);
    assert!(!dir.path().join("should-not-exist.csv").exists());
}

#[test]
fn check_reports_missing_imports_references_and_unsupported_routes() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("app.rune");
    fs::write(&entry, "import \"missing.rune\"").unwrap();
    let report = json(cli().arg("check").arg(&entry).arg("--json"), false);
    assert_eq!(report["diagnostics"][0]["code"], "load");
    fs::write(&entry, "@Route/TRACE /users/{id}\nauth = missing\nrun:\n    validate body #Unknown\n@Route/GET /users/{id}\n@Route/GET /users/{name}\n").unwrap();
    let report = json(cli().arg("check").arg(&entry).arg("--json"), false);
    let codes = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect::<Vec<_>>();
    for code in [
        "route-method",
        "auth-reference",
        "schema-reference",
        "route-conflict",
    ] {
        assert!(codes.contains(&code), "{codes:?}");
    }
    json(cli().arg("doctor").arg(&entry).arg("--json"), false);
}

#[test]
fn failure_does_not_leak_memory_and_no_matches_is_a_failure() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("app.rune");
    fs::write(
        &entry,
        r#"@App
type = REST
@Memory
value = "initial"
@Route/GET /value
run:
    result = get-memory value
    respond 200 result
@Test/a_mutates
run:
    set-memory value "changed"
    assert false
@Test/b_clean
run:
    req = { path: "/value" }
    res = test-request req
    assert res.body == "initial"
"#,
    )
    .unwrap();
    let report = json(cli().arg("test").arg(&entry).arg("--json"), false);
    assert_eq!(report["passed"], 1, "{report}");
    assert_eq!(report["tests"][1]["passed"], true, "{report}");
    let report = json(
        cli()
            .arg("test")
            .arg(&entry)
            .args(["--filter", "nonexistent", "--json"]),
        false,
    );
    assert_eq!(report["tests"], serde_json::json!([]));
}

#[test]
fn frontend_props_and_schema_warnings_are_linted() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("app.rune");
    fs::write(&entry, "@Schema/User\nname = strng\n").unwrap();
    let report = json(cli().arg("check").arg(&entry).arg("--json"), true);
    assert_eq!(report["diagnostics"][0]["severity"], "warning");
    json(
        cli()
            .arg("check")
            .arg(&entry)
            .args(["--deny-warnings", "--json"]),
        false,
    );
    fs::write(
        &entry,
        r#"@Frontend
type = rune-web
page = home
@Component/Alert
props: [message]
view:
    p "{message}"
@Page/home
view:
    Alert
"#,
    )
    .unwrap();
    let report = json(cli().arg("check").arg(&entry).arg("--json"), false);
    assert_eq!(report["diagnostics"][0]["code"], "frontend");
    assert!(report["diagnostics"][0]["message"]
        .as_str()
        .unwrap()
        .contains("message"));
}

#[test]
fn doctor_reports_the_running_binary_and_invalid_tests_fail_preflight() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("app.rune");
    fs::write(&entry, APP).unwrap();
    let report = json(cli().arg("doctor").arg(&entry).arg("--json"), true);
    assert!(report["executable"].as_str().unwrap().contains("vectrune"));
    assert_eq!(report["version"], env!("CARGO_PKG_VERSION"));
    let report = json(cli().arg("test").arg(&entry).arg("--json"), false);
    assert_eq!(report["tests"], serde_json::json!([]));
    fs::write(&entry, "@Test\nrun:\n    assert true\n").unwrap();
    let report = json(cli().arg("test").arg(&entry).arg("--json"), false);
    assert_eq!(report["command"], "test");
    assert_eq!(report["diagnostics"][0]["code"], "test-name");
}

#[test]
fn fixtures_share_context_and_teardown_runs_after_failure() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("suite.rune");
    fs::write(
        &entry,
        r#"@App
type = REST
@TestSuite
setup:
    state = { phase: "suite" }
teardown:
    cleaned = get-memory cleaned
    assert cleaned == "yes"
@TestFixture/User
setup:
    assert state.phase == "suite"
    alice = { name: "Alice" }
teardown:
    assert state.phase == "test-cleaned"
    set-memory cleaned "yes"
@Test/Failure
fixtures = [User]
setup:
    assert alice.name == "Alice"
run:
    assert false
teardown:
    state.phase = "test-cleaned"
"#,
    )
    .unwrap();
    let report = json(cli().arg("test").arg(&entry).arg("--json"), false);
    assert_eq!(report["schema_version"], 1);
    let test = &report["tests"][0];
    assert_eq!(test["assertions"], 5, "{report}");
    assert!(
        !test["error"].as_str().unwrap().contains("teardown"),
        "{report}"
    );
    assert_eq!(test["location"]["line"], 21, "{report}");
    assert_eq!(test["location"]["column"], 5);
    assert_eq!(test["location"]["source"], "    assert false");
}

#[test]
fn startup_and_teardown_failures_cannot_pass_tests() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("suite.rune");
    fs::write(
        &entry,
        "@App\ntype = REST\nrun:\n    typoo-startup\n@Test/A\nrun:\n    assert true\n",
    )
    .unwrap();
    let report = json(cli().arg("test").arg(&entry).arg("--json"), false);
    assert!(
        report["tests"][0]["error"]
            .as_str()
            .unwrap()
            .contains("Unknown builtin"),
        "{report}"
    );
    assert_eq!(report["tests"][0]["location"]["line"], 4);
    fs::write(
        &entry,
        "@Test/A\nrun:\n    assert true\nteardown:\n    assert false\n",
    )
    .unwrap();
    let report = json(cli().arg("test").arg(&entry).arg("--json"), false);
    assert!(
        report["tests"][0]["error"]
            .as_str()
            .unwrap()
            .contains("teardown"),
        "{report}"
    );
    assert_eq!(report["tests"][0]["location"]["line"], 5);
    fs::write(
        &entry,
        "@Memory\nsource = missing.json\n@Test/A\nrun:\n    assert true\n",
    )
    .unwrap();
    let report = json(cli().arg("test").arg(&entry).arg("--json"), false);
    assert!(
        report["tests"][0]["error"]
            .as_str()
            .unwrap()
            .contains("Memory source"),
        "{report}"
    );
}

#[test]
fn linter_suggests_commands_at_the_statement_location() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("suite.rune");
    fs::write(&entry, "@Route/GET /health\nrun:\n    repond 200 OK\n").unwrap();
    let report = json(
        cli()
            .arg("check")
            .arg(&entry)
            .args(["--deny-warnings", "--json"]),
        false,
    );
    let diagnostic = &report["diagnostics"][0];
    assert_eq!(diagnostic["code"], "unknown-command");
    assert_eq!(diagnostic["location"]["line"], 3);
    assert_eq!(diagnostic["suggestion"], "Did you mean `respond`?");
}

#[test]
fn linter_accepts_matching_lookup_assignments_with_a_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("app.rune");
    let source = include_str!("../examples/language/matching_lookup_fallback.rune");
    fs::write(&entry, source).unwrap();
    let check = || {
        let mut command = cli();
        command
            .arg("check")
            .arg(&entry)
            .args(["--deny-warnings", "--json"]);
        command
    };
    let report = json(&mut check(), true);
    assert_eq!(report["diagnostics"], serde_json::json!([]));

    fs::write(
        &entry,
        format!("{source}\n@Route/GET /typo\nrun:\n    item = repond items[]id ?? null\n"),
    )
    .unwrap();
    let report = json(&mut check(), false);
    assert_eq!(report["diagnostics"].as_array().unwrap().len(), 1);
    assert_eq!(report["diagnostics"][0]["code"], "unknown-command");
    assert_eq!(
        report["diagnostics"][0]["location"]["source"],
        "    item = repond items[]id ?? null"
    );
}

#[test]
fn formatting_is_idempotent_import_aware_and_preserves_opaque_blocks() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("suite.rune");
    let imported = dir.path().join("data.rune");
    fs::write(&imported, "@Schema / User\nname=string\n").unwrap();
    let opaque = "@Component/Whitespace\nview:\n  pre:\n    code \"a  b\\n  c\"  \n@Style/main\ncss:\n  .x:\n    color = red  \n@Raw\nsource >\n    first  \n      second\n\n";
    fs::write(
        &entry,
        format!("import \"data.rune\"\n@Test / A\nrun:\n  assert true\n{opaque}"),
    )
    .unwrap();
    let before = fs::read_to_string(&entry).unwrap();
    let report = json(
        cli().arg("fmt").arg(&entry).args(["--check", "--json"]),
        false,
    );
    assert_eq!(report["schema_version"], 1);
    assert_eq!(fs::read_to_string(&entry).unwrap(), before);
    json(cli().arg("fmt").arg(&entry).arg("--json"), true);
    let formatted = fs::read_to_string(&entry).unwrap();
    assert!(
        formatted.contains("@Test/A\nrun:\n    assert true\n"),
        "{formatted}"
    );
    assert!(formatted.ends_with(opaque), "{formatted}");
    assert_eq!(
        fs::read_to_string(imported).unwrap(),
        "@Schema/User\nname = string\n"
    );
    let report = json(
        cli().arg("fmt").arg(&entry).args(["--check", "--json"]),
        true,
    );
    assert_eq!(report["changed"], serde_json::json!([]));
    let crlf = formatted.replace('\n', "\r\n");
    fs::write(&entry, &crlf).unwrap();
    json(
        cli().arg("fmt").arg(&entry).args(["--check", "--json"]),
        true,
    );
    assert_eq!(fs::read_to_string(&entry).unwrap(), crlf);
}

#[test]
fn formatting_wraps_nested_objects_at_configurable_width() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("controls.rune");
    let source = concat!(
        "@Controls/game\r\n",
        r#"touch = {"joystick":{"x":"move_x","y":"move_y","size":96},"buttons":[{"input":"fire","label":"SWORD","offset":[12,12]}],"label":"Keep \"quoted, [text]\" here"}"#,
        "\r\n",
    );
    fs::write(&entry, &source).unwrap();
    json(
        cli().arg("fmt").arg(&entry).args(["--check", "--json"]),
        false,
    );
    assert_eq!(fs::read_to_string(&entry).unwrap(), source);
    json(
        cli()
            .arg("fmt")
            .arg(&entry)
            .args(["--line-width", "48", "--json"]),
        true,
    );
    let formatted = fs::read_to_string(&entry).unwrap();
    assert!(
        formatted.contains("touch = {\r\n    \"joystick\": {\r\n"),
        "{formatted}"
    );
    assert!(
        formatted.lines().all(|line| line.chars().count() <= 48),
        "{formatted}"
    );
    assert!(!formatted.replace("\r\n", "").contains('\n'));
    json(
        cli()
            .arg("fmt")
            .arg(&entry)
            .args(["--line-width", "48", "--check", "--json"]),
        true,
    );
    assert_eq!(fs::read_to_string(&entry).unwrap(), formatted);
    json(
        cli()
            .arg("fmt")
            .arg(&entry)
            .args(["--line-width", "200", "--json"]),
        true,
    );
    let wider = fs::read_to_string(&entry).unwrap();
    assert!(
        wider.lines().all(|line| line.chars().count() <= 200),
        "{wider}"
    );
    assert!(wider.contains("touch = {\"joystick\""), "{wider}");
    assert_ne!(wider, formatted);
    json(
        cli()
            .arg("fmt")
            .arg(&entry)
            .args(["--line-width", "200", "--check", "--json"]),
        true,
    );
    cli()
        .arg("fmt")
        .arg(&entry)
        .args(["--line-width", "0"])
        .assert()
        .failure();
}

#[test]
fn formatting_wraps_executable_collections_without_changing_tokens() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("game.rune");
    fs::write(&entry, concat!(
        "@Logic/game\nstate:\n    count = 2\n    items = []\n",
        "    labels = [{\"name\":\"literal { bracket\",\"value\":1},{\"name\":\"second\",\"value\":2}]\n",
        "action update:\n",
        "    ui = {\"meters\":[{\"label\":\"NIX\",\"value\":count,\"max\":max(1, count),\"icon\":\"heart\"}],\"notice\":count == 2 ? \"quoted, [text]\" : \"other\"}\n",
        "    if count == 2:\n",
        "        items.push({\"value\":count + 1,\"nested\":[1,2,3],\"label\":\"keep \\\"quotes\\\"\"})\n",
    )).unwrap();
    json(
        cli()
            .arg("fmt")
            .arg(&entry)
            .args(["--line-width", "60", "--json"]),
        true,
    );
    let formatted = fs::read_to_string(&entry).unwrap();
    assert!(formatted.contains("    ui = {\n"), "{formatted}");
    assert!(formatted.contains("        items.push(\n"), "{formatted}");
    assert!(
        formatted.lines().all(|line| line.chars().count() <= 60),
        "{formatted}"
    );
    json(
        cli()
            .arg("fmt")
            .arg(&entry)
            .args(["--line-width", "60", "--check", "--json"]),
        true,
    );
    assert_eq!(fs::read_to_string(&entry).unwrap(), formatted);
}

#[test]
fn formatting_preserves_ordered_block_headers_and_bodies() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("view.rune");
    let source = concat!(
        "@Example\nname=example\n",
        "Group role=\"list\" data-id={group.id} {\n",
        "    Item title=\"Hello: {name}\" { text = name } <- items\n",
        "}\n",
        "@Page/home\nview {\n",
        "    div class=\"cards\" {\n        p { text = \"Hello\" }\n    }\n}\n",
    );
    fs::write(&entry, source).unwrap();
    json(cli().arg("fmt").arg(&entry).arg("--json"), true);
    let formatted = fs::read_to_string(&entry).unwrap();
    assert!(formatted.contains("name = example\n"), "{formatted}");
    assert!(formatted.contains("Group role=\"list\" data-id={group.id} {\n    Item title=\"Hello: {name}\" { text = name } <- items\n}\n"), "{formatted}");
    assert!(
        formatted.contains("    div class=\"cards\" {\n        p { text = \"Hello\" }\n    }\n"),
        "{formatted}"
    );
    json(
        cli().arg("fmt").arg(&entry).args(["--check", "--json"]),
        true,
    );
}

#[cfg(unix)]
#[test]
fn watch_recovers_from_failed_assertions_missing_imports_and_atomic_saves() {
    use std::{
        io::{BufRead, BufReader},
        process::{Command as Process, Stdio},
        sync::mpsc,
        time::Duration,
    };
    struct Guard(std::process::Child);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    fn next_run(receiver: &mpsc::Receiver<String>, success: bool) {
        loop {
            let line = receiver
                .recv_timeout(Duration::from_secs(15))
                .expect("watch report");
            let report: Value = serde_json::from_str(&line).expect("JSON Lines watch report");
            assert_eq!(report["schema_version"], 1);
            if report["event"] == "watching" {
                assert_eq!(report["success"], success, "{report}");
                return;
            }
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    fs::create_dir(&project).unwrap();
    let shared = dir.path().join("shared.rune");
    fs::write(&shared, "@Test/Shared\nrun:\n    assert true\n").unwrap();
    let entry = project.join("api.test.rune");
    fs::write(&entry, "import \"../shared.rune\"\n").unwrap();
    let mut child = Guard(
        Process::new(assert_cmd::cargo::cargo_bin!("vectrune"))
            .arg("test")
            .arg(&entry)
            .args(["--watch", "--json"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let stdout = child.0.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if tx.send(line.unwrap()).is_err() {
                break;
            }
        }
    });
    next_run(&rx, true);
    let replacement = dir.path().join("save.tmp");
    fs::write(&replacement, "@Test/Shared\nrun:\n    assert false\n").unwrap();
    fs::rename(&replacement, &shared).unwrap();
    next_run(&rx, false);
    fs::write(&entry, "import \"../new.rune\"\n").unwrap();
    next_run(&rx, false);
    fs::write(
        dir.path().join("new.rune"),
        "@Test/New\nrun:\n    assert true\n",
    )
    .unwrap();
    next_run(&rx, true);
    let status = Process::new("kill")
        .args(["-INT", &child.0.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    assert!(child.0.wait().unwrap().success());
}

#[test]
fn find_and_find_index_distinguish_numeric_looking_strings() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.rune"),
        include_str!("../examples/language/find_string_ids.rune"),
    )
    .unwrap();
    let suite = dir.path().join("find.test.rune");
    fs::write(
        &suite,
        r#"import "app.rune"

@Test/StringIds
run:
    request = { path: "/items/1.10" }
    reply = test-request request
    assert reply.status == 200
    assert reply.body.item.id == "1.10"
    assert reply.body.index == 1
    request.path = "/items/1.100"
    reply = test-request request
    assert reply.body.item == null
    assert reply.body.index == -1

@Test/QuotedIds
run:
    items = [{ id: "1.1" }, { id: "1.10" }, { id: "x==y" }]
    picked = items.find it.id == "1.10"
    assert picked.id == "1.10"
    index = items.find-index it.id=="1.10"
    assert index == 1
    different = items.find it.id != "1.10"
    assert different.id == "1.1"
    reversed = items.find "x==y" == it.id
    assert reversed.id == "x==y"
    id = "1.10"
    wrapped = items.find "it.id == id"
    assert wrapped.id == "1.10"

@Test/NumberAndStringStillMatch
run:
    request = { path: "/items/5" }
    reply = test-request request
    assert reply.status == 200
    assert reply.body.item.id == 5
    assert reply.body.index == 2
"#,
    )
    .unwrap();
    let report = json(cli().arg("test").arg(suite).arg("--json"), true);
    assert_eq!(report["passed"], 3, "{report}");
}
