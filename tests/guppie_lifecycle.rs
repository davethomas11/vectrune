use rune_runtime::{
    apps::rune_web::{jscodegen::JsCodegen, parser::parse_rune_web_frontend},
    rune_parser::{load_rune_document_from_path, parse_rune},
};
use std::{collections::HashMap, path::Path};

const LIFECYCLE: &str = include_str!("../runtime/guppie/lifecycle.js");

#[test]
fn pong_actions_run_through_the_shared_cpu_lifecycle() {
    let mut doc =
        load_rune_document_from_path(Path::new("examples/games/guppie/pong/pong.rune")).unwrap();
    doc.merge(parse_rune("@Page/pong_test\nlogic = match\nview:\n    p \"Pong\"\n").unwrap());
    let frontend = parse_rune_web_frontend(&doc, "pong_test").unwrap();
    let script = JsCodegen::new(
        frontend.page_views["pong_test"].view_tree.clone(),
        frontend.logic_definitions["match"].clone(),
        "{}".into(),
        None,
        HashMap::new(),
        None,
        None,
        None,
        frontend.sounds,
        frontend.music,
    )
    .generate_logic_test();
    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    context.with(|ctx| {
        ctx.eval::<(), _>(script).unwrap();
        ctx.eval::<(), _>(LIFECYCLE).unwrap();
        ctx.eval::<(), _>(r#"
          const lifecycle = GuppieLifecycle.create({
            tickRate: 60, keys: {KeyS: 'down', ArrowDown: 'down'}, commands: {Enter: 'start', Space: 'pause'},
            initialize: () => __RuneWeb.invoke('initialize', []),
            tick: input => __RuneWeb.invoke('tick', [input]),
            command: name => __RuneWeb.invoke(name, []),
            render: () => {},
          });
          lifecycle.start();
          lifecycle.keyDown('Enter'); lifecycle.keyDown('Enter', true);
          lifecycle.keyDown('KeyS'); lifecycle.keyDown('ArrowDown'); lifecycle.keyUp('KeyS');
          lifecycle.advance(0); lifecycle.advance(1000/60);
        "#).unwrap();
        let snapshot: String = ctx.eval("__RuneWeb.snapshot()").unwrap();
        let state: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
        assert_eq!(state["state"]["status"], "playing");
        assert_eq!(state["state"]["left_y"], 289.25);
        assert_eq!(state["state"]["serve_ticks"], 59);
        ctx.eval::<(), _>(r#"
          lifecycle.suspend();
          lifecycle.advance(10000); lifecycle.advance(10000 + 1000/60);
        "#).unwrap();
        let snapshot: String = ctx.eval("__RuneWeb.snapshot()").unwrap();
        let state: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
        assert_eq!(state["state"]["left_y"], 289.25);
        assert_eq!(state["state"]["serve_ticks"], 58);
    });
}

#[test]
fn lifecycle_bounds_catch_up_and_rejects_bad_inputs() {
    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    context.with(|ctx| {
        ctx.eval::<(), _>(LIFECYCLE).unwrap();
        let result: bool = ctx.eval(r#"
          let ticks = 0, renders = 0, initialized = 0;
          const game = GuppieLifecycle.create({
            tickRate: 60, keys: {}, commands: {},
            initialize: () => initialized++, tick: () => ticks++,
            command: () => {}, render: () => renders++,
          });
          game.start(); game.advance(0);
          const count = game.advance(1000);
          let backwards = false, repeatStart = false, invalid = false;
          try { game.advance(999); } catch (e) { backwards = e instanceof RangeError; }
          try { game.start(); } catch (e) { repeatStart = true; }
          try { GuppieLifecycle.create({tickRate: 0}); } catch (e) { invalid = e instanceof RangeError; }
          count === 5 && ticks === 5 && renders === 2 && initialized === 1 && backwards && repeatStart && invalid;
        "#).unwrap();
        assert!(result);
    });
}

#[test]
fn lifecycle_propagates_callback_errors() {
    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    context.with(|ctx| {
        ctx.eval::<(), _>(LIFECYCLE).unwrap();
        let result: bool = ctx.eval(r#"
          const fail = () => { throw new Error('callback failed'); };
          const options = {tickRate: 60, keys: {}, commands: {},
                           initialize: () => {}, tick: () => {},
                           command: () => {}, render: () => {}};
          let failures = 0;
          function expectFailure(f) {
            try { f(); } catch (e) { if (e.message === 'callback failed') failures++; }
          }
          expectFailure(() => GuppieLifecycle.create({...options, initialize: fail}).start());
          const tickGame = GuppieLifecycle.create({...options, tick: fail});
          tickGame.start(); tickGame.advance(0);
          expectFailure(() => tickGame.advance(1000/60));
          const renderGame = GuppieLifecycle.create({...options, render: fail});
          renderGame.start();
          expectFailure(() => renderGame.advance(0));
          const commandGame = GuppieLifecycle.create({...options, commands: {KeyR: 'reset'}, command: fail});
          commandGame.start();
          expectFailure(() => commandGame.keyDown('KeyR'));
          failures === 4;
        "#).unwrap();
        assert!(result);
    });
}
