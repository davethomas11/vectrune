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
