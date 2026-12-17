use rune_runtime::{
    apps::{pixel::native_audio::Mixer, rune_web::parser::parse_rune_web_frontend},
    rune_parser::{load_rune_document_from_path, parse_rune},
};

#[test]
fn imported_rack_can_be_reused_and_overridden_without_changing_inline_effects() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("racks.rune"),
        r#"
@AudioEffects/Stage/Sweep
channels = ["lead", "bass"]
filter = {"type":"lowpass","cutoff":800,"lfo":{"rate":1.25,"depth":2,"wave":"triangle"}}
delay = {"time":0.24}
crush = {"bits":8}
tracks = {"lead":{"delay":0.65}}
@AudioEffects/stage/pulse
filter = {"cutoff":900,"lfo":{"division":"1/8T","depth":2,"wave":"square"}}
"#,
    )
    .unwrap();
    let app = directory.path().join("app.rune");
    std::fs::write(
        &app,
        r#"
import "racks.rune"
@Page/home
view:
    p "Audio effects"
@Music/reused
effects = "STAGE/sweep"
lead = A4:1
@Music/override
effects = stage/sweep
delay = {"time":0.12}
drive = {"bits":16,"drive":0.3}
track_effects = {"lead":{"delay":0,"filter":0,"drive":1}}
lead = C4:1
@Music/inline
effects = {"delay":{"time":0.31}}
delay = {"time":0.9}
reverb = {"wet":0.2}
lead = C4:1
@Music/dry
effects = null
lead = C4:1
@Music/synced
effects = stage/pulse
tempo = 140
lead = C4:1
@Music/mastered
effects = stage/sweep
master_effects = "stage/pulse"
lead = C4:1

"#,
    )
    .unwrap();
    let doc = load_rune_document_from_path(&app).unwrap();
    let music = parse_rune_web_frontend(&doc, "home").unwrap().music;
    let reused = music["reused"].effects.as_ref().unwrap();
    let overridden = music["override"].effects.as_ref().unwrap();
    let inline = music["inline"].effects.as_ref().unwrap();
    assert_eq!(reused["filter"]["lfo"]["wave"], "triangle");
    assert_eq!(reused["channels"], serde_json::json!(["lead", "bass"]));
    assert_eq!(reused["tracks"]["lead"]["delay"], 0.65);
    assert_eq!(reused["delay"]["time"], 0.24);
    assert_eq!(overridden["filter"], reused["filter"]);
    assert_eq!(overridden["delay"]["time"], 0.12);
    assert_eq!(overridden["drive"]["bits"].as_f64(), Some(16.0));
    assert!(overridden.get("crush").is_none());
    assert_eq!(
        music["override"].track_effects.as_ref().unwrap()["lead"]["delay"].as_f64(),
        Some(0.0)
    );
    assert_eq!(inline["delay"]["time"], 0.31);
    assert_eq!(inline["reverb"]["wet"], 0.2);
    assert!(music["dry"].effects.is_none());
    let synced = &music["synced"].effects.as_ref().unwrap()["filter"]["lfo"];
    assert_eq!(synced["division"], "1/8T");
    assert!(synced.get("rate").is_none());
    let mastered = &music["mastered"];
    assert_eq!(mastered.effects.as_ref().unwrap()["delay"]["time"], 0.24);
    assert_eq!(
        mastered.master_effects.as_ref().unwrap()["filter"]["lfo"]["division"],
        "1/8T"
    );
}

#[test]
fn invalid_audio_effects_fail_during_compilation() {
    for (source, reason) in [
        (
            "@Music/song\neffects = missing\nlead = A4:1",
            "Unknown AudioEffects",
        ),
        (
            "@AudioEffects\nreverb = {}",
            "Expected @AudioEffects/<name>",
        ),
        (
            "@AudioEffects/rack\ndelay = {}\n@AudioEffects/RACK\nreverb = {}",
            "Duplicate AudioEffects",
        ),
        ("@AudioEffects/rack\nflter = {}", "Unknown music effect"),
        (
            "@AudioEffects/rack\nchannels = [\"lead\"]\nfilter = {}\n@Music/song\nmaster_effects = rack\nlead = A4:1",
            "master_effects processes the whole mix",
        ),
        (
            "@AudioEffects/rack\nchannels = [3]",
            "array of channel names",
        ),
        (
            "@Music/song\ntrack_effects = {\"lead\":{\"delay\":2}}\nlead = A4:1",
            "must be between 0 and 1",
        ),
        (
            "@AudioEffects/rack\nfilter = {\"lfo\":{\"rate\":0}}",
            "Filter LFO rate",
        ),
        (
            "@AudioEffects/rack\nfilter = {\"lfo\":{\"wave\":\"noise\"}}",
            "Invalid filter LFO",
        ),
        (
            "@Music/song\nfilter = {\"lfo\":{\"depth\":5}}\nlead = A4:1",
            "Filter LFO depth",
        ),
        (
            "@AudioEffects/rack\nfilter = {\"lfo\":{\"division\":\"1/5\"}}",
            "Unknown filter LFO division",
        ),
        (
            "@AudioEffects/rack\nfilter = {\"lfo\":{\"division\":\"1/8\",\"rate\":2}}",
            "either rate or division",
        ),
    ] {
        let doc = parse_rune(&format!(
            "@Page/home\nview:\n    p \"Audio effects\"\n{source}\n"
        ))
        .unwrap();
        let error = parse_rune_web_frontend(&doc, "home").err().unwrap();
        assert!(error.to_string().contains(reason), "{source}: {error}");
    }
}

#[test]
fn native_filter_lfo_alternates_cutoff_in_rendered_pcm() {
    use std::sync::atomic::Ordering;

    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    let (mut mixer, bridge) = Mixer::new(48000);
    bridge
        .install(
            &context,
            include_str!("../runtime/rune-web/dist/rune-native-audio.js"),
        )
        .unwrap();
    context.with(|ctx| {
        ctx.eval::<(), _>(
            r#"
const audio = new AudioContext();
const filter = audio.createBiquadFilter();
filter.frequency.value = 300;
filter.Q.value = 0.707;
filter.connect(audio.destination);
const lfo = audio.createOscillator();
lfo.type = 'square';
lfo.frequency.value = 1;
const depth = audio.createGain();
depth.gain.value = 2400;
lfo.connect(depth);
depth.connect(filter.detune);
lfo.start(0);
lfo.frequency.setValueAtTime(2, 0.5);
const carrier = audio.createOscillator();
carrier.frequency.value = 1000;
const level = audio.createGain();
level.gain.value = 0.25;
carrier.connect(level);
level.connect(filter);
carrier.start(0);
carrier.stop(1.0);
"#,
        )
        .unwrap();
    });
    mixer.commands();
    let pcm: Vec<_> = (0..48000).map(|_| mixer.sample()).collect();
    let energy = |start, end| {
        pcm[start..end]
            .iter()
            .map(|sample| f64::from(*sample).powi(2))
            .sum::<f64>()
    };
    assert!(energy(9600, 14400) > 10.0);
    assert!(energy(28800, 33600) < 0.05);
    assert!(energy(39360, 44160) > 10.0);
    assert_eq!(bridge.stats.dropped.load(Ordering::Relaxed), 0);
}

#[test]
fn voice_effects_resolve_a_rack_and_render_the_lfo_in_native_pcm() {
    let doc = parse_rune(
        r#"
@Page/home
view:
    p "Voice filter"
@AudioEffects/wobble
filter = {"cutoff":300,"q":0.7,"lfo":{"division":"1/2","depth":2,"wave":"square"}}
@Voice/bell
effects = "Wobble"
envelope = {"attack":0,"decay":0,"sustain":1,"release":0}
layers:
    oscillator sine
@Music/song
tempo = 120
bars = 1
loop = false
instruments = {"lead":"voice:bell"}
lead = B5:1
"#,
    )
    .unwrap();
    let music = parse_rune_web_frontend(&doc, "home").unwrap().music;
    assert!(music["song"].effects.is_none());
    let voice = serde_json::to_value(&music["song"].voices["bell"]).unwrap();
    assert_eq!(voice["effects"]["filter"]["lfo"]["division"], "1/2");

    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    let (mut mixer, bridge) = Mixer::new(48000);
    bridge
        .install(
            &context,
            include_str!("../runtime/rune-web/dist/rune-native-audio.js"),
        )
        .unwrap();
    context.with(|ctx| {
        ctx.eval::<(), _>(include_str!("../runtime/rune-web/dist/rune-ascii-audio.js"))
            .unwrap();
        ctx.eval::<(), _>(format!(
            "__RuneAsciiAudio.register({}); __RuneAsciiAudio.play('song');",
            serde_json::to_string(&music).unwrap()
        ))
        .unwrap();
    });
    mixer.commands();
    let pcm: Vec<_> = (0..48000).map(|_| mixer.sample()).collect();
    let energy = |start, end| {
        pcm[start..end]
            .iter()
            .map(|sample| f64::from(*sample).powi(2))
            .sum::<f64>()
    };
    assert!(energy(9600, 14400) > 1.0);
    assert!(energy(28800, 33600) < energy(9600, 14400) * 0.01);
}
