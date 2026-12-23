use rune_runtime::{apps::rune_web::parser::parse_rune_web_frontend, rune_parser::parse_rune};

const FLUTE: &str = include_str!("../examples/games/sprite2d/evergreen/voices.rune");

fn score(voices: &str, instrument: &str) -> Result<serde_json::Value, String> {
    let source = format!(
        "@Page/home\nview:\n    p \"Voice\"\n{voices}\n@Music/song\ntempo = 100\nbars = 1\ninstruments = {{\"lead\":\"{instrument}\"}}\nlead = D4:1\n"
    );
    let doc = parse_rune(&source).map_err(|e| e.to_string())?;
    let frontend = parse_rune_web_frontend(&doc, "home").map_err(|e| e.to_string())?;
    Ok(serde_json::to_value(&frontend.music["song"]).unwrap())
}

#[test]
fn modeled_voices_embed_only_used_models_without_changing_the_score() {
    let song = score(FLUTE, "voice:EVERGREEN/FLUTE").unwrap();
    assert_eq!(song["instruments"]["lead"], "voice:evergreen/flute");
    assert_eq!(song["voices"].as_object().unwrap().len(), 1);
    let voice = &song["voices"]["evergreen/flute"];
    assert_eq!(voice["layers"].as_array().unwrap().len(), 5);
    assert_eq!(voice["layers"][4]["kind"], "noise");
    assert_eq!(voice["layers"][4]["envelope"], "breath");
    assert_eq!(voice["vibrato"]["depth"], 8.0);
    assert_eq!(voice["envelope"]["release"], 0.16);
    assert_eq!(song["lead"], "D4:1");
    assert_eq!(song["tempo"], 100.0);
    let strings = score(FLUTE, "voice:evergreen/strings").unwrap();
    assert_eq!(
        strings["voices"]["evergreen/strings"]["filter"]["start"],
        500.0
    );
    let legacy = score("", "triangle").unwrap();
    assert!(legacy.get("voices").is_none());
    assert_eq!(song["lead"], legacy["lead"]);
    assert_eq!(song["bars"], legacy["bars"]);
}

#[test]
fn malformed_and_unresolved_models_fail_explicitly() {
    assert!(score("", "voice:missing")
        .unwrap_err()
        .contains("Unknown music voice"));
    assert!(score(&format!("{FLUTE}\n{FLUTE}"), "triangle")
        .unwrap_err()
        .contains("Duplicate Voice"));
    for fields in [
        "volume = 0.6\nlayers:\n    oscillator sine",
        "unknown = 1\nlayers:\n    oscillator sine",
        "envelope = {\"attack\":-1}\nlayers:\n    oscillator sine",
        "envelope = {\"attak\":0.1}\nlayers:\n    oscillator sine",
        "filter = {\"type\":\"lowpass\",\"cutoff\":10}\nlayers:\n    oscillator sine",
        "vibrato = {\"rate\":5,\"depth\":51}\nlayers:\n    oscillator sine",
        "layers:\n    oscillator sine ratio=NaN",
        "layers:\n    oscillator sawtooth detune=101",
        "layers:\n    oscillator sine level=0",
        "layers:\n    oscillator sine envelope=absent",
        "layers:\n    oscillator sine mystery=1",
        "layers:\n    oscillator sine level=0.2 level=0.3",
        "layers:\n    noise ratio=1",
        "layers:\n    noise cutoff=2000",
        "layers:\n    oscillator flute",
        "volume = 0.2",
    ] {
        assert!(
            score(&format!("@Voice/bad\n{fields}"), "triangle").is_err(),
            "{fields}"
        );
    }

    let oversized = format!("@Voice/bad\nlayers:\n{}", "    oscillator sine\n".repeat(9));
    assert!(score(&oversized, "triangle").is_err());
}

#[test]
fn fm_voice_exports_to_web_and_produces_audio_rate_sidebands_in_native_scores() {
    use rune_runtime::apps::{
        ascii_animator::{compile, Engine},
        pixel::native_audio::Mixer,
    };
    use std::sync::atomic::Ordering;

    let declaration = r#"
@Voice/fm_bell
volume = 0.25
envelope = {"attack":0.01,"decay":0,"sustain":1,"release":0.1}
fm = true
modulator = {"ratio":2,"depth":0.6,"envelope":{"attack":0.01,"decay":0,"sustain":1,"release":0.1}}
layers:
    oscillator sine level=1
"#;
    let fm = score(declaration, "voice:fm_bell").unwrap();
    let modulator = &fm["voices"]["fm_bell"]["fm"];
    assert_eq!(modulator["ratio"], 2.0);
    assert_eq!(modulator["depth"], 0.6);
    assert_eq!(modulator["envelope"]["sustain"], 1.0);
    let formatted = rune_runtime::cli::formatting::format_source(declaration, 60).unwrap();
    assert_eq!(fm, score(&formatted, "voice:fm_bell").unwrap());
    let plain = declaration.replace("fm = true\n", "fm = false\n");
    let plain = plain
        .lines()
        .filter(|line| !line.starts_with("modulator ="))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(score(&plain, "voice:fm_bell").unwrap()["voices"]["fm_bell"]
        .get("fm")
        .is_none());
    let render = |patch: &str| {
        let source = format!(
            r#"
@App
type = ascii-animator
scene = demo
@AsciiAnimator/demo
size = [8, 2]
fps = 30
logic = demo
{patch}
@AsciiMusic/song
tempo = 120
bars = 1
instruments = {{"lead":"voice:fm_bell"}}
lead:
    A4:1
@Logic/demo
state:
    canvas = []
action initialize:
    music "song"
action tick:
    stop
"#
        );
        let (mut mixer, bridge) = Mixer::new(48_000);
        let stats = bridge.stats.clone();
        let mut engine =
            Engine::with_audio(compile(&parse_rune(&source).unwrap()).unwrap(), bridge).unwrap();
        let mut pcm = Vec::new();
        for _ in 0..18 {
            engine.step().unwrap();
            mixer.commands();
            pcm.extend((0..1600).map(|_| mixer.sample()));
            mixer.publish_clock();
        }
        assert_eq!(stats.dropped.load(Ordering::Relaxed), 0);
        pcm
    };
    let amplitude = |pcm: &[f32], hz: f64| {
        let (sin, cos) =
            pcm[9600..24_000]
                .iter()
                .enumerate()
                .fold((0.0, 0.0), |(sin, cos), (i, sample)| {
                    let angle = i as f64 * hz * std::f64::consts::TAU / 48_000.0;
                    (
                        sin + *sample as f64 * angle.sin(),
                        cos + *sample as f64 * angle.cos(),
                    )
                });
        sin.hypot(cos) * 2.0 / 14_400.0
    };
    let plain_pcm = render(&plain);
    let fm_pcm = render(declaration);
    assert!(amplitude(&plain_pcm, 440.0) > 0.01);
    assert!(amplitude(&plain_pcm, 1320.0) < 0.0001);
    assert!(
        amplitude(&fm_pcm, 1320.0) > 0.001,
        "FM carrier must produce an audible 1320 Hz sideband"
    );
}

#[test]
fn formatter_wraps_voice_json_and_preserves_layer_semantics() {
    let formatted = rune_runtime::cli::formatting::format_source(FLUTE, 60).unwrap();
    assert_eq!(
        score(FLUTE, "voice:evergreen/flute").unwrap(),
        score(&formatted, "voice:evergreen/flute").unwrap()
    );
    assert_eq!(
        score(FLUTE, "voice:evergreen/strings").unwrap(),
        score(&formatted, "voice:evergreen/strings").unwrap()
    );
    for name in ["bass", "bell", "horn", "choir", "marimba", "glass"] {
        let instrument = format!("voice:evergreen/{name}");
        assert_eq!(
            score(FLUTE, &instrument).unwrap(),
            score(&formatted, &instrument).unwrap()
        );
    }
    assert_eq!(
        formatted,
        rune_runtime::cli::formatting::format_source(&formatted, 60).unwrap()
    );
}

#[test]
fn evergreen_voices_produce_native_pcm_through_the_shared_ascii_engine() {
    use rune_runtime::apps::{
        ascii_animator::{compile, Engine},
        pixel::native_audio::Mixer,
    };
    use std::sync::atomic::Ordering;
    for (lead_voice, lead, bass) in [
        (
            "flute",
            "D4:4 F4:4 A4:4 D4:4 F4:4 A4:4 D5:4 A4:4",
            "[D3,F3,A3]:1 [F3,A3,C4]:1",
        ),
        ("bass", "C2:2 G1:2 A1:2 E2:2", "R:1 R:1"),
        ("bell", "E5:4 G5:4 R:2 C6:2 R:2", "R:1 R:1"),
        ("horn", "E4:4 B4:4 E5:2 D5:2 B4:2", "R:1 R:1"),
        ("choir", "A3:1 C4:1", "R:1 R:1"),
        ("marimba", "E4:8 B4:8 E5:4 B4:2 G4:2 E4:2", "R:1 R:1"),
        ("glass", "D5:2 A4:2 F4:2 A4:2", "R:1 R:1"),
    ] {
        let source = format!(
            r#"
@App
type = ascii-animator
scene = demo
@AsciiAnimator/demo
size = [8, 2]
fps = 30
logic = demo
{FLUTE}
@AsciiMusic/song
tempo = 120
volume = 0.07
bars = 2
instruments = {{"lead":"voice:evergreen/{lead_voice}","bass":"voice:evergreen/strings"}}
lead:
    {lead}
bass:
    {bass}
@Logic/demo
state:
    canvas = []
action initialize:
    music "song"
action tick:
    stop
"#
        );
        let (mut mixer, bridge) = Mixer::new(48000);
        let stats = bridge.stats.clone();
        let mut engine =
            Engine::with_audio(compile(&parse_rune(&source).unwrap()).unwrap(), bridge).unwrap();
        let mut energy = 0.0;
        for _ in 0..150 {
            engine.step().unwrap();
            mixer.commands();
            for _ in 0..1600 {
                let sample = mixer.sample();
                assert!(sample.is_finite() && sample.abs() <= 0.5);
                energy += f64::from(sample).powi(2);
            }
            mixer.publish_clock();
        }
        assert!(
            (energy / 240000.0).sqrt() > 0.001,
            "{lead_voice} must produce audible PCM"
        );
        assert_eq!(stats.dropped.load(Ordering::Relaxed), 0);
    }
}

#[test]
fn evergreen_bass_and_bell_change_only_timbres() {
    let source = format!(
        "@Page/home\nview:\n    p \"Score\"\n{FLUTE}\n{}\n{}",
        include_str!("../examples/games/sprite2d/evergreen/sound.rune"),
        include_str!("../examples/games/sprite2d/evergreen/region_music.rune")
    );
    let previous = source
        .replace("voice:evergreen/bass", "sine")
        .replace("voice:evergreen/bell", "bell");
    let current = parse_rune_web_frontend(&parse_rune(&source).unwrap(), "home").unwrap();
    let previous = parse_rune_web_frontend(&parse_rune(&previous).unwrap(), "home").unwrap();
    assert_eq!(current.music.len(), previous.music.len());
    for (name, song) in &current.music {
        if matches!(
            name.as_str(),
            "evergreen" | "village_return" | "shared_light" | "village_home"
        ) {
            assert_eq!(song.instruments["keys"], "voice:evergreen/felt_keys");
            assert_eq!(song.instruments["pluck"], "voice:evergreen/muted_pluck");
        } else {
            assert_eq!(song.instruments["bass"], "voice:evergreen/bass");
            assert_eq!(song.voices["evergreen/bass"].layers.len(), 4);
            assert!(song.voices["evergreen/bass"].vibrato.is_none());
        }
        if song
            .instruments
            .get("sparkle")
            .is_some_and(|v| v == "voice:evergreen/bell")
        {
            assert_eq!(song.instruments["sparkle"], "voice:evergreen/bell");
            let bell = &song.voices["evergreen/bell"];
            assert_eq!(bell.layers.len(), 5);
            assert_eq!(bell.layers[1].ratio, 2.01);
            assert_eq!(bell.layers[4].envelope.as_deref(), Some("strike"));
        }
        if name == "wandering" {
            assert_eq!(song.instruments["lead"], "voice:evergreen/reed");
            assert_eq!(
                song.instruments["harmony"],
                "voice:evergreen/travel_strings"
            );
            assert_eq!(song.instruments["sparkle"], "voice:evergreen/harp");
        }
        for (track, lead, harmony) in [
            ("roots", "glass", "choir"),
            ("guardian_song", "horn", "travel_strings"),
            ("valley_song", "harp", "choir"),
            ("highland_song", "marimba", "travel_strings"),
            ("marsh_song", "glass", "choir"),
        ] {
            if name == track {
                assert_eq!(song.instruments["lead"], format!("voice:evergreen/{lead}"));
                assert_eq!(
                    song.instruments["harmony"],
                    format!("voice:evergreen/{harmony}")
                );
                assert_eq!(song.bars, Some(8));
            }
        }
        let mut current = serde_json::to_value(song).unwrap();
        let mut previous = serde_json::to_value(&previous.music[name]).unwrap();
        for key in ["instruments", "voices"] {
            current.as_object_mut().unwrap().remove(key);
            previous.as_object_mut().unwrap().remove(key);
        }
        assert_eq!(
            current, previous,
            "{name}: notes, timing and effects must stay unchanged"
        );
    }
}
