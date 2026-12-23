/// Test for conditional statements inside series (run:) blocks
/// This tests the parser's ability to handle nested if-statements within series

#[cfg(test)]
mod conditional_in_series_tests {
    use rune_runtime::{builtins::Context, core::eval_condition, rune_parser::parse_rune};
    use serde_json::json;

    #[test]
    fn comparison_operands_handle_precedence_and_failed_arithmetic() {
        let ctx = Context::from([
            ("score".into(), json!(2)),
            ("threshold".into(), json!(16)),
            ("label".into(), json!("a>=b")),
        ]);
        assert!(eval_condition(
            &ctx,
            "score * (5 + 4) >= threshold + 1",
            None
        ));
        assert!(eval_condition(&ctx, "threshold < score * (5 + 4)", None));
        assert!(eval_condition(&ctx, "label == \"a>=b\"", None));
        assert!(eval_condition(&ctx, "label contains \">=\"", None));
        assert!(eval_condition(&ctx, "missing == null", None));
        assert!(!eval_condition(&ctx, "missing * 100 >= missing * 4", None));
        assert!(!eval_condition(&ctx, "score / 0 == null", None));
    }

    #[test]
    fn logical_operators_in_native_conditions() {
        let ctx = Context::from([
            (
                "body".into(),
                json!({ "a": 1, "b": 2, "flag": true, "off": false, "text": "a and b" }),
            ),
            ("not_found".into(), json!(true)),
        ]);

        // and / &&
        assert!(eval_condition(&ctx, "body.a == 1 and body.b == 2", None));
        assert!(eval_condition(&ctx, "body.a == 1 && body.b == 2", None));
        assert!(!eval_condition(&ctx, "body.a == 1 and body.b == 9", None));
        assert!(!eval_condition(&ctx, "body.a == 9 && body.b == 2", None));

        // or / ||
        assert!(eval_condition(&ctx, "body.a == 1 or body.b == 9", None));
        assert!(eval_condition(&ctx, "body.a == 9 || body.b == 2", None));
        assert!(!eval_condition(&ctx, "body.a == 9 or body.b == 9", None));

        // Precedence: `and` binds tighter than `or`, parentheses override
        assert!(eval_condition(
            &ctx,
            "body.a == 1 or body.a == 9 and body.b == 9",
            None
        ));
        assert!(!eval_condition(
            &ctx,
            "(body.a == 1 or body.a == 9) and body.b == 9",
            None
        ));
        assert!(eval_condition(
            &ctx,
            "(body.a == 1) and (body.b == 2)",
            None
        ));

        // Negation and bare truthy values
        assert!(eval_condition(&ctx, "body.flag", None));
        assert!(!eval_condition(&ctx, "body.off", None));
        assert!(eval_condition(&ctx, "not body.off", None));
        assert!(eval_condition(&ctx, "!body.off", None));
        assert!(eval_condition(&ctx, "not (body.a == 9)", None));
        assert!(eval_condition(&ctx, "not body.off and body.flag", None));
        assert!(eval_condition(&ctx, "not_found", None));

        // Logical operators inside string literals must not split the condition
        assert!(eval_condition(&ctx, "body.text == \"a and b\"", None));
        assert!(eval_condition(
            &ctx,
            "body.text contains \"and\" and body.a === 1",
            None
        ));
    }

    #[test]
    fn test_parse_conditional_in_run_series() {
        let rune_code = r#"
@Event/ws_update/update_score
run:
  score = get-memory global_score
  if score == null:
    score = 0
  new_score = score + 1
  set-memory global_score new_score
"#;

        let result = parse_rune(rune_code);
        if let Err(ref e) = result {
            eprintln!("Parse error: {:?}", e);
        }
        assert!(
            result.is_ok(),
            "Should parse conditional in series. Error: {:?}",
            result.err()
        );

        let doc = result.unwrap();
        let event_sections: Vec<_> = doc
            .sections
            .iter()
            .filter(|s| s.path.first().map(|p| p == "Event").unwrap_or(false))
            .collect();

        assert_eq!(event_sections.len(), 1, "Should have one Event section");

        let event_section = event_sections[0];
        assert!(
            event_section.series.contains_key("run"),
            "Should have run series"
        );

        let run_items = &event_section.series["run"];
        assert!(run_items.len() > 0, "Run series should have items");
    }

    #[test]
    fn test_parse_nested_map_in_run_series() {
        let rune_code = r#"
@Event/test_event
run:
  value = 10
  object = {"key": "value"}
  another = 20
"#;

        let result = parse_rune(rune_code);
        assert!(result.is_ok(), "Should parse object assignments in series");

        let doc = result.unwrap();
        let event_sections: Vec<_> = doc
            .sections
            .iter()
            .filter(|s| s.path.first().map(|p| p == "Event").unwrap_or(false))
            .collect();

        assert_eq!(event_sections.len(), 1);
    }

    #[test]
    fn test_parse_complex_conditional_in_series() {
        let rune_code = r#"
@Logic/game
run:
  state = get-memory game_state
  if state == null:
    state = {"round": 0, "players": []}
  if state.round > 5:
    log "Game almost over"
  set-memory game_state state
"#;

        let result = parse_rune(rune_code);
        assert!(
            result.is_ok(),
            "Should parse multiple conditionals in series"
        );
    }

    #[test]
    fn test_parse_conditional_with_map_after() {
        let rune_code = r#"
@Event/update
run:
  data = parse-json body
  if data != null:
    x = 1
  response = {"status": "ok"}
"#;

        let result = parse_rune(rune_code);
        assert!(
            result.is_ok(),
            "Should parse conditional followed by map assignment"
        );
    }
}
