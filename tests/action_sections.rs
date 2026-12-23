use rune_runtime::{
    apps::{pixel, pixel3d, sprite2d},
    rune_parser::{load_rune_document_from_path, parse_rune},
};
use std::fs;

#[test]
fn game_hosts_compile_standalone_tick_actions() {
    for (file, logic, compile) in [
        ("moon-basket", "basket", 0),
        ("beacon-garden", "garden", 1),
        ("kite-courier", "sky", 2),
    ] {
        let source =
            fs::read_to_string(format!("examples/games/engine_practice/{file}.rune")).unwrap();
        let (before, tail) = source.split_once("action tick(input):\n").unwrap();
        let (body, after) = tail.split_once("\n@Page/").unwrap();
        let modified = format!(
            "{before}\n@Page/{after}\n@Action/{logic}/tick\nparams = [input]\nrun:\n{body}\n"
        );
        let doc = parse_rune(&modified).unwrap();
        let (script, start, assertion) = match compile {
            0 => (
                pixel::compile(&doc).unwrap().script,
                "__RunePixel.start(); __RunePixel.step({right:true})",
                "__RunePixel.app.state.basket.x === 133",
            ),
            1 => (
                pixel3d::compile(&doc).unwrap().script,
                "__RunePixel3D.start(); __RunePixel3D.step({left:true})",
                "__RunePixel3D.app.state.camera.angle === -4",
            ),
            _ => (
                sprite2d::compile(&doc).unwrap().script,
                "__RuneSprite2D.start(); __RuneSprite2D.step({up:true})",
                "__RuneSprite2D.app.state.kite.y === 85",
            ),
        };
        let runtime = rquickjs::Runtime::new().unwrap();
        let context = rquickjs::Context::full(&runtime).unwrap();
        context.with(|ctx| {
            ctx.eval::<(), _>(script.as_str()).unwrap();
            ctx.eval::<(), _>(start).unwrap();
            assert!(ctx.eval::<bool, _>(assertion).unwrap(), "{file}");
        });
    }
}

#[test]
fn imported_actions_with_same_name_belong_to_separate_logics() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("one.rune"),
        "@Action/reset\nlogic = first\nrun:\n    n = 0\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("two.rune"),
        "@Action/reset\nlogic = second\nrun:\n    n = 0\n",
    )
    .unwrap();
    fs::write(dir.path().join("app.rune"), "import \"one.rune\"\nimport \"two.rune\"\n@Page/demo\nlogic = first\nview:\n    p \"Hi\"\n@Logic/first\nstate:\n    n = 1\n@Logic/second\nstate:\n    n = 2\n").unwrap();
    let doc = load_rune_document_from_path(&dir.path().join("app.rune")).unwrap();
    let frontend =
        rune_runtime::apps::rune_web::parser::parse_rune_web_frontend(&doc, "demo").unwrap();
    assert!(frontend.logic_definitions["first"]
        .actions
        .contains_key("reset"));
    assert!(frontend.logic_definitions["second"]
        .actions
        .contains_key("reset"));
    fs::write(
        dir.path().join("two.rune"),
        "@Action/first/reset\nrun:\n    n = 0\n",
    )
    .unwrap();
    let doc = load_rune_document_from_path(&dir.path().join("app.rune")).unwrap();
    let error =
        rune_runtime::apps::rune_web::parser::parse_rune_web_frontend(&doc, "demo").unwrap_err();
    assert!(error.to_string().contains("duplicate action"));
}

#[test]
fn pong_imports_all_actions_into_match_logic() {
    let mut doc =
        load_rune_document_from_path(std::path::Path::new("examples/games/guppie/pong/pong.rune"))
            .unwrap();
    let page = parse_rune("@Page/pong_test\nlogic = match\nview:\n    p \"Pong\"\n").unwrap();
    doc.merge(page);
    let frontend =
        rune_runtime::apps::rune_web::parser::parse_rune_web_frontend(&doc, "pong_test").unwrap();
    let actions = &frontend.logic_definitions["match"].actions;
    for name in [
        "initialize",
        "reset",
        "serve",
        "start",
        "pause",
        "tick",
        "point",
    ] {
        assert!(actions.contains_key(name), "missing {name}");
    }
    assert_eq!(actions["tick"].params, ["input"]);
}
