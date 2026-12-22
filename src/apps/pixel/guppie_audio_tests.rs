use super::{guppie_audio_test::install_audio, native_audio::Mixer};
use rquickjs::{Context as JsContext, Runtime};
use std::path::Path;

fn advance(context: &JsContext, mixer: &mut Mixer, seconds: f64) -> Vec<f32> {
    let count = (seconds * 48_000.0) as usize;
    let mut samples = Vec::with_capacity(count);
    while samples.len() < count {
        context
            .with(|ctx| ctx.eval::<(), _>("__RuneNativeAudio.pump()"))
            .unwrap();
        mixer.commands();
        let frames = (count - samples.len()).min(256);
        samples.extend((0..frames).map(|_| mixer.sample()));
        mixer.publish_clock();
    }
    samples
}

fn energy(samples: &[f32]) -> f64 {
    samples
        .iter()
        .map(|sample| f64::from(*sample).powi(2))
        .sum()
}

#[test]
fn guppie_music_controls_reach_native_synthesizer() {
    let assets = serde_json::json!({
        "sounds": {},
        "music": {
            "delayed": {"tempo":120,"bars":1,"loop_track":true,"lead":"-:4 -:4 A4:4 -:4"},
            "continuous": {"tempo":120,"bars":1,"loop_track":true,"lead":"A4:1"},
            "silent": {"tempo":120,"bars":1,"loop_track":true,"lead":"-:1"}
        }
    });
    let runtime = Runtime::new().unwrap();
    let context = JsContext::full(&runtime).unwrap();
    let (mut mixer, bridge) = Mixer::new(48_000);
    install_audio(
        &context,
        &bridge,
        &assets,
        include_str!("../../../runtime/rune-web/dist/rune-native-audio.js"),
        include_str!("../../../runtime/rune-web/dist/rune-guppie-audio.js"),
    )
    .unwrap();
    context
        .with(|ctx| ctx.eval::<(), _>("__RuneGuppieAudio.playMusic('delayed', 2, 0)"))
        .unwrap();
    let started = advance(&context, &mut mixer, 0.4);
    assert!(
        energy(&started[9_600..]) > 1.0,
        "start beat did not skip rests"
    );
    context.with(|ctx| {
        ctx.eval::<(), _>("__RuneGuppieAudio.stopMusic(); __RuneGuppieAudio.playMusic('delayed'); __RuneGuppieAudio.setMusicTempo(240)")
            .map_err(|error| rquickjs::CaughtError::from_error(&ctx, error).to_string())
    }).unwrap();
    let faster = advance(&context, &mut mixer, 1.0);
    assert!(
        energy(&faster[39_000..46_000]) > 0.1,
        "tempo change did not advance the next note"
    );
    context
        .with(|ctx| ctx.eval::<(), _>("__RuneGuppieAudio.playMusic('continuous')"))
        .unwrap();
    advance(&context, &mut mixer, 0.2);
    context
        .with(|ctx| {
            ctx.eval::<(), _>("__RuneGuppieAudio.playMusic('silent', 0, 0.45)")
                .map_err(|error| rquickjs::CaughtError::from_error(&ctx, error).to_string())
        })
        .unwrap();
    let fade = advance(&context, &mut mixer, 0.6);
    assert!(
        energy(&fade[2_400..9_600]) > 0.1,
        "crossfade cut off the outgoing track"
    );
    assert!(energy(&fade[26_400..]) < 0.01, "crossfade did not finish");
}

#[test]
fn native_audio_timeouts_fire_once_and_can_be_cancelled() {
    let runtime = Runtime::new().unwrap();
    let context = JsContext::full(&runtime).unwrap();
    let (mut mixer, bridge) = Mixer::new(48_000);
    bridge
        .install(
            &context,
            include_str!("../../../runtime/rune-web/dist/rune-native-audio.js"),
        )
        .unwrap();
    context.with(|ctx| ctx.eval::<(), _>(
        "globalThis.fired = 0; setTimeout(() => fired++, 20); const cancelled = setTimeout(() => fired += 100, 10); clearTimeout(cancelled);"
    )).unwrap();
    advance(&context, &mut mixer, 0.1);
    context.with(|ctx| {
        assert_eq!(ctx.eval::<i32, _>("fired").unwrap(), 1);
        assert_eq!(
            ctx.eval::<i32, _>("__RuneNativeAudio.pending().timers")
                .unwrap(),
            0
        );
    });
}

#[test]
fn native_guppie_audio_rejects_malformed_music_events() {
    let host = super::guppie_audio_test::Host::new(r#"{"sounds":{},"music":{}}"#, "", "").unwrap();
    for event in [
        "music.play\0theme\01",
        "music.play\0theme\01\0NaN",
        "music.play\0theme\01\02\0extra",
        "music.tempo\0inf",
    ] {
        assert!(host.event(event).is_err(), "{event:?}");
    }
}

#[test]
fn looping_music_continues_and_stop_prevents_later_notes() {
    let runtime = Runtime::new().unwrap();
    let context = JsContext::full(&runtime).unwrap();
    let (mut mixer, bridge) = Mixer::new(48_000);
    let assets = serde_json::json!({
        "sounds": {},
        "music": {"loop": {"tempo":120,"bars":1,"loop_track":true,"lead":"A4:4 A4:4 A4:4 A4:4"}}
    });
    install_audio(
        &context,
        &bridge,
        &assets,
        include_str!("../../../runtime/rune-web/dist/rune-native-audio.js"),
        include_str!("../../../runtime/rune-web/dist/rune-guppie-audio.js"),
    )
    .unwrap();
    context
        .with(|ctx| ctx.eval::<(), _>("__RuneGuppieAudio.playMusic('loop')"))
        .unwrap();
    let pcm = advance(&context, &mut mixer, 5.0);
    assert!(
        energy(&pcm[48_000..72_000]) > 1.0,
        "music ended before the first loop"
    );
    assert!(
        energy(&pcm[168_000..192_000]) > 1.0,
        "music did not continue after the loop"
    );
    assert!(
        energy(&pcm[216_000..235_000]) > 1.0,
        "music did not reach a second loop"
    );
    context
        .with(|ctx| ctx.eval::<(), _>("__RuneGuppieAudio.pauseMusic()"))
        .unwrap();
    let paused = advance(&context, &mut mixer, 1.0);
    assert!(
        energy(&paused[24_000..]) < 0.01,
        "paused music kept playing"
    );
    context
        .with(|ctx| ctx.eval::<(), _>("__RuneGuppieAudio.resumeMusic()"))
        .unwrap();
    let resumed = advance(&context, &mut mixer, 1.0);
    assert!(energy(&resumed[24_000..]) > 1.0, "music did not resume");
    context
        .with(|ctx| ctx.eval::<(), _>("__RuneGuppieAudio.stopMusic()"))
        .unwrap();
    let tail = advance(&context, &mut mixer, 1.0);
    assert!(energy(&tail[24_000..]) < 0.01, "stopped music kept playing");
}

#[test]
fn pong_goal_fanfare_renders_to_native_audio() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/games/guppie/pong/pong.rune");
    let document = crate::rune_parser::load_rune_document_from_path(&path).unwrap();
    let (sounds, music) =
        crate::apps::rune_web::parser::parse_audio_definitions(&document).unwrap();
    assert!(sounds.contains_key("pong_point"));
    let assets = serde_json::json!({ "sounds": sounds, "music": music });
    let runtime = Runtime::new().unwrap();
    let context = JsContext::full(&runtime).unwrap();
    let (mut mixer, bridge) = Mixer::new(48_000);
    install_audio(
        &context,
        &bridge,
        &assets,
        include_str!("../../../runtime/rune-web/dist/rune-native-audio.js"),
        include_str!("../../../runtime/rune-web/dist/rune-guppie-audio.js"),
    )
    .unwrap();
    context
        .with(|ctx| ctx.eval::<(), _>("__RuneGuppieAudio.playSound('pong_point')"))
        .unwrap();
    let audio = advance(&context, &mut mixer, 0.6);
    assert!(energy(&audio[..12_000]) > 0.01);
    assert!(energy(&audio[19_200..28_800]) > 0.01);
    assert!(audio.iter().all(|sample| sample.is_finite()));
}

#[test]
fn pong_title_music_plays_and_loops() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/games/guppie/pong/pong-music.rune");
    let document = crate::rune_parser::load_rune_document_from_path(&path).unwrap();
    let (sounds, music) =
        crate::apps::rune_web::parser::parse_audio_definitions(&document).unwrap();
    let title = &music["pong_title"];
    assert!(title.loop_track);
    assert_eq!(title.bars, Some(8));
    assert_eq!(title.tempo, 64.0);
    for (track, voice) in [
        ("choir", "pong/choir"),
        ("pad", "pong/ambient_pad"),
        ("bells", "pong/ambient_bell"),
    ] {
        assert_eq!(title.instruments[track], format!("voice:{voice}"));
        assert!(title.voices.contains_key(voice));
        let score = &title.tracks[track];
        let bars = score.split('|').collect::<Vec<_>>();
        assert_eq!(bars.len(), 8);
        for bar in bars {
            let beats: f64 = bar
                .split_whitespace()
                .map(|note| 4.0 / note.rsplit_once(':').unwrap().1.parse::<f64>().unwrap())
                .sum();
            assert_eq!(beats, 4.0);
        }
    }
    let assets = serde_json::json!({ "sounds": sounds, "music": music });
    let runtime = Runtime::new().unwrap();
    let context = JsContext::full(&runtime).unwrap();
    let (mut mixer, bridge) = Mixer::new(48_000);
    install_audio(
        &context,
        &bridge,
        &assets,
        include_str!("../../../runtime/rune-web/dist/rune-native-audio.js"),
        include_str!("../../../runtime/rune-web/dist/rune-guppie-audio.js"),
    )
    .unwrap();
    context
        .with(|ctx| ctx.eval::<(), _>("__RuneGuppieAudio.playMusic('pong_title')"))
        .unwrap();
    assert!(energy(&advance(&context, &mut mixer, 0.5)) > 0.01);
    advance(&context, &mut mixer, 30.0);
    let looped = advance(&context, &mut mixer, 0.5);
    assert!(energy(&looped) > 0.01);
    assert!(looped.iter().all(|sample| sample.is_finite()));
    context
        .with(|ctx| ctx.eval::<(), _>("__RuneGuppieAudio.stopMusic()"))
        .unwrap();
    let tail = advance(&context, &mut mixer, 1.0);
    assert!(energy(&tail[24_000..]) < 0.01, "title music did not stop");
}

#[test]
fn pong_theme_keeps_playing_through_multiple_loops() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/games/guppie/pong/pong-music.rune");
    let document = crate::rune_parser::load_rune_document_from_path(&path).unwrap();
    let (sounds, music) =
        crate::apps::rune_web::parser::parse_audio_definitions(&document).unwrap();
    let theme = &music["pong_theme"];
    assert_eq!(theme.bars, Some(16));
    assert_eq!(theme.tempo, 120.0);
    assert!(theme.loop_track);
    for (track, voice) in [
        ("lead", "pong/laser"),
        ("bass", "pong/bass"),
        ("chords", "pong/glass"),
    ] {
        assert_eq!(theme.instruments[track], format!("voice:{voice}"));
        assert!(theme.voices.contains_key(voice));
    }
    for score in [
        theme.lead.as_ref().unwrap(),
        theme.bass.as_ref().unwrap(),
        &theme.tracks["chords"],
    ] {
        let bars = score.split('|').collect::<Vec<_>>();
        assert_eq!(bars.len(), 16);
        for bar in bars {
            let beats: f64 = bar
                .split_whitespace()
                .map(|note| 4.0 / note.rsplit_once(':').unwrap().1.parse::<f64>().unwrap())
                .sum();
            assert_eq!(beats, 4.0, "each bar must last exactly four beats");
        }
    }
    let assets = serde_json::json!({ "sounds": sounds, "music": music });
    let runtime = Runtime::new().unwrap();
    let context = JsContext::full(&runtime).unwrap();
    let (mut mixer, bridge) = Mixer::new(48_000);
    install_audio(
        &context,
        &bridge,
        &assets,
        include_str!("../../../runtime/rune-web/dist/rune-native-audio.js"),
        include_str!("../../../runtime/rune-web/dist/rune-guppie-audio.js"),
    )
    .unwrap();
    context
        .with(|ctx| ctx.eval::<(), _>("__RuneGuppieAudio.playMusic('pong_theme')"))
        .unwrap();
    let mut elapsed = 0.0;
    for start in [1.0, 15.0, 31.0, 33.0, 63.0, 65.0] {
        advance(&context, &mut mixer, start - elapsed);
        let pcm = advance(&context, &mut mixer, 0.5);
        assert!(energy(&pcm) > 0.01, "Pong music stopped at {start:.1}s");
        assert!(pcm.iter().all(|sample| sample.is_finite()));
        elapsed = start + 0.5;
    }
}
