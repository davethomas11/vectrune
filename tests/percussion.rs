use rune_runtime::{
    apps::rune_web::{ast::MusicDefinition, parser::parse_rune_web_frontend},
    rune_parser::parse_rune,
};
use std::collections::HashMap;

const KIT: &str = r#"
@Voice/kick
layers:
    oscillator sine
@Voice/noise
layers:
    noise
@Kit/warehouse
kick = {"voice":"KICK","note":"A1"}
snare = {"voice":"voice:noise","note":"Eb3"}
hat = {"voice":"noise"}

@Percussion/break
kit = warehouse
kick = "x... ..x. .... ...."
snare = ".... x... .... x..."
hat = "x.x. x.x. x.x. x.x."
"#;

fn scores(source: &str) -> Result<HashMap<String, MusicDefinition>, String> {
    let doc = parse_rune(&format!("@Page/home\nview:\n    p \"Kit\"\n{source}"))
        .map_err(|error| error.to_string())?;
    parse_rune_web_frontend(&doc, "home")
        .map(|frontend| frontend.music)
        .map_err(|error| error.to_string())
}

#[test]
fn named_patterns_compile_to_playable_tracks_alongside_legacy_drums() {
    let music = scores(&format!(
        r#"
@Music/both
percussion = "pattern:BREAK"
drums:
    crash:1
lead = C4:1
@Music/bare
percussion = break
@Music/legacy
percussion = "kick:4 snare:4"
{KIT}
"#
    ))
    .unwrap();
    let both = &music["both"];
    assert_eq!(both.drums.as_deref(), Some("crash:1"));
    assert_eq!(both.instruments["percussion/warehouse/kick"], "voice:kick");
    assert_eq!(
        both.instruments["percussion/warehouse/snare"],
        "voice:noise"
    );
    assert!(both.tracks["percussion/warehouse/kick"].starts_with("A1:16 R:16"));
    assert!(both.tracks["percussion/warehouse/snare"].contains("EB3:16"));
    assert!(both.tracks["percussion/warehouse/hat"].starts_with("C4:16 R:16 C4:16"));
    assert_eq!(both.voices.len(), 2);
    assert!(music["bare"].drums.is_none());
    assert_eq!(music["bare"].tracks, both.tracks);
    assert!(music["legacy"].tracks.is_empty());
    assert_eq!(music["legacy"].drums.as_deref(), Some("kick:4 snare:4"));
}

#[test]
fn patterns_can_be_reused_in_arrangements_and_have_multiple_bars() {
    let music = scores(&format!(r#"
{KIT}
@Percussion/fill
kit = warehouse
kick:
    x... .... .... ..x.
    x... .... x... ....
@Music/arranged
sections = {{"groove":{{"bars":1,"percussion":"pattern:break"}},"fill":{{"bars":2,"percussion":"fill","lead":"A4:1"}}}}
arrangement = [{{"section":"groove","repeat":2}},"fill"]
"#)).unwrap();
    let song = &music["arranged"];
    assert!(!song.sections["groove"].tracks.contains_key("percussion"));
    assert_eq!(song.sections["groove"].tracks.len(), 3);
    assert_eq!(song.sections["fill"].bars, 2.0);
    let notes = &song.sections["fill"].tracks["percussion/warehouse/kick"];
    assert_eq!(notes.split(" | ").count(), 2);
    assert_eq!(
        notes
            .split_whitespace()
            .filter(|token| *token == "A1:16")
            .count(),
        4
    );
}

#[test]
fn kit_rows_are_checked_for_instrument_references_meter_and_alignment() {
    for (source, reason) in [
        ("@Music/theme\npercussion = \"pattern:unknown\"", "Unknown Percussion"),
        ("@Percussion/new\nkit = other\nkick = \"x... .... .... ....\"", "Unknown Kit"),
        ("@Percussion/new\nkit = warehouse\ncowbell = \"x... .... .... ....\"", "Unknown pad"),
        ("@Percussion/new\nkit = warehouse\nkick = \"x.x.\"", "16 steps"),
        ("@Percussion/new\nkit = warehouse\nkick = \"@... .... .... ....\"", "16 steps"),
        ("@Percussion/new\nkit = warehouse\nkick = \"x... .... .... .... | x... .... .... ....\"\nhat = \"x... .... .... ....\"", "same 1–64 bars"),
        ("@Kit/missing\nkick = {\"voice\":\"missing\"}", "Unknown Voice in Kit"),
        ("@Kit/bad-pitch\nkick = {\"voice\":\"kick\",\"note\":\"Q9\"}", "Invalid note"),
        ("@Music/waltz\nmeter = 3/4\npercussion = break", "does not match Music meter"),
    ] {
        let error = scores(&format!("{KIT}\n{source}\n")).unwrap_err();
        assert!(error.contains(reason), "{source}: {error}");
    }
    let music = scores(&format!(
        r#"
{KIT}
@Percussion/waltz
kit = warehouse
meter = 3/4
kick = "x... .... ...."
@Music/groove
meter = 3/4
percussion = waltz
"#
    ))
    .unwrap();
    assert_eq!(
        music["groove"].tracks["percussion/warehouse/kick"]
            .split_whitespace()
            .count(),
        12
    );
}
