use rune_runtime::{
    apps::guppie::{interpreter::Interpreter, native_3d, native_logic, native_scene},
    cli::vectormetal::graphics,
    rune_parser::{load_rune_document_from_path, parse_rune},
};
use std::{fs, path::Path};

const SCENE: &str = r##"
@Palette/colors
colors = {"r":"#ff0000","g":"#00ff00"}
@Model/red
palette = colors
unit = 0.25
blocks:
    {"from":[-2,-2,0],"size":[4,4,4],"color":"r"}
@Model/green
palette = colors
unit = 0.25
blocks:
    {"from":[-2,-2,0],"size":[4,4,4],"color":"g"}
@Scene/demo
controls = demo
camera = player
things = ["objects"]
@Controls/demo
keys:
    KeyA -> left
@Logic/demo
state:
    player = {"x":0,"y":0,"height":0.5,"angle":0,"pitch":0}
    objects = [{"x":2,"y":0,"z":0,"model":"red","angle":0,"pitch":0,"scale":1,"visible":true},{"x":4,"y":0,"z":0,"model":"green","angle":0,"pitch":0,"scale":1,"visible":true}]
action initialize():
    objects[0].angle = 0
action tick(input):
    objects[0].y += 2
    objects[0].angle += 20
    objects[0].pitch += 15
    objects[0].scale = 0.8
    objects[0].z = 0.2
    if input.left:
        objects[0].x += 0
"##;

fn compile(source: &str) -> anyhow::Result<(native_logic::CompiledLogic, native_3d::Scene3d)> {
    let doc = parse_rune(source)?;
    let logic = native_logic::compile_metadata(&doc, "demo")?;
    let scene = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let compiled = native_3d::compile(&doc, scene, &logic, [128.0, 128.0])?;
    graphics::compile(&compiled.shader)?;
    Ok((logic, compiled))
}

#[test]
fn glass_metadata_shader_and_snapshot_counts() {
    let source = SCENE.replacen("unit = 0.25", "glass = [4,8]\nunit = 0.25", 1);
    let doc = parse_rune(&source).unwrap();
    let assets = rune_runtime::apps::guppie::native_models::compile(&doc).unwrap();
    assert_eq!(assets.glass["red"], [1.0, 2.0]);
    let (logic, scene) = compile(&source).unwrap();
    let config = graphics::compile_with_growable_buffers(&scene.shader, &["objects"]).unwrap();
    assert_eq!(config.pipelines.len(), 2);
    assert!(scene.shader.contains("size = vec2f(1.0, 2.0)"));
    assert!(scene.bindings.contains("(\"Glass\", 6, 1)"));
    let (game, _) = Interpreter::new(&doc, "demo").unwrap();
    let (storage, draws) = scene.plan.render_requirements(game.state()).unwrap();
    assert_eq!(storage, vec![("objects", 2)]);
    assert_eq!(draws, vec![("Models", 72, 1), ("Glass", 6, 1)]);
    assert!(logic.source.contains("struct State"));
    for dimensions in ["[0,1]", "[65,1]", "[1]", "[-1,1]"] {
        let invalid = SCENE.replacen("unit = 0.25", &format!("glass = {dimensions}\nunit = 0.25"), 1);
        assert!(compile(&invalid).is_err(), "{dimensions}");
    }
}

#[test]
fn imported_sprites_are_validated_but_not_rendered() {
    let sprite = r##"
@Sprite/test/icon
palette = colors
size = [2,2]
origin = [1,2]
pixels:
    "rg"
    "gr"
"##;
    let source = format!("{SCENE}\n{sprite}");
    let (_, scene) = compile(&source).unwrap();
    assert!(!scene.shader.contains("@Shader/Sprite"));
    for (from, to) in [
        ("size = [2,2]", "size = [3,2]"),
        ("\"rg\"", "\"rx\""),
        ("palette = colors\nsize", "palette = missing\nsize"),
        ("size = [2,2]", "unexpected = 1\nsize = [2,2]"),
    ] {
        assert!(compile(&source.replace(from, to)).is_err(), "{from} -> {to}");
    }
    assert!(compile(&format!("{source}\n{sprite}")).is_err());
}

#[test]
fn native_build_accepts_unused_sprites_but_rejects_weapon_binding() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("game.rune");
    let app = "@App\ntype = guppie\ngame = demo\n@Game/demo\nscene = demo\ntitle = Demo\nsize = [128,128]\ntick_rate = 60\n";
    let source = format!(
        "{app}{}\n@Sprite/test/icon\npalette = colors\nsize = [1,1]\npixels:\n    \"r\"\n",
        SCENE.replace("@Scene/demo\n", "@Scene/demo\nlogic = demo\n")
    );
    fs::write(&path, &source).unwrap();
    assert_cmd::Command::cargo_bin("vectrune").unwrap().arg("build").arg(&path).assert().success();
    fs::write(&path, source.replace("camera = player", "camera = player\nweapon = weapon")).unwrap();
    let result = assert_cmd::Command::cargo_bin("vectrune").unwrap().arg("build").arg(&path).arg("--force").assert().failure();
    assert!(String::from_utf8_lossy(&result.get_output().stderr).contains("unsupported field"));
}

#[test]
fn imported_maps_are_validated_without_rendering() {
    let map = r##"
@Map/test/sky
floor = "#070917"
sky = {"seed":101,"zenith":"#060814","horizon":"#0d2038","cloud":"#16385e","speed":0.04}
legend = {".":{}}
spawn = {"x":0.5,"y":0.5}
grid:
    ".."
    ".."
"##;
    let source = format!("{SCENE}\n{map}");
    let (_, scene) = compile(&source).unwrap();
    assert!(!scene.shader.contains("@Shader/Sky"));
    for (from, to) in [
        ("\"seed\":101", "\"seed\":-1"),
        ("\"speed\":0.04", "\"speed\":11"),
        ("\"horizon\":\"#0d2038\"", "\"horizon\":\"bad\""),
        ("floor = \"#070917\"", "floor = missing"),
        ("\"..\"\n    \"..\"", "\"..\"\n    \".\""),
        ("\"..\"\n    \"..\"", "\"é.\"\n    \"é.\""),
        ("\"..\"\n    \"..\"", "\"\"\n    \"\""),
        ("legend = {\".\":{}}", "unknown = 1\nlegend = {\".\":{}}"),
        ("\"x\":0.5", "\"x\":3"),
    ] {
        assert!(compile(&source.replacen(from, to, 1)).is_err(), "{from} -> {to}");
    }
    assert!(compile(&format!("{source}\n{map}")).is_err());
    let textured = source.replace("floor = \"#070917\"", "floor = wall");
    let texture = "\n@Texture/wall\npalette = colors\nsize = [8,8]\npixels:\n    \"rrrrrrrr\"\n    \"rrrrrrrr\"\n    \"rrrrrrrr\"\n    \"rrrrrrrr\"\n    \"rrrrrrrr\"\n    \"rrrrrrrr\"\n    \"rrrrrrrr\"\n    \"rrrrrrrr\"\n";
    assert!(compile(&format!("{textured}{texture}")).is_ok());
}

fn sky_scene() -> String {
    format!(
        "{}\n@Map/day\nsky = {{\"seed\":101,\"zenith\":\"#123456\",\"horizon\":\"#789abc\",\"cloud\":\"#abcdef\",\"speed\":0.04}}\nlegend = {{\".\":{{}}}}\ngrid:\n    \".\"\n@Map/night\nsky = {{\"seed\":7,\"zenith\":\"#400000\",\"horizon\":\"#500000\",\"cloud\":\"#600000\",\"speed\":0,\"below\":\"#200000\",\"cloud_wave\":0.5,\"cloud_glow\":0.2}}\nlegend = {{\".\":{{}}}}\ngrid:\n    \".\"\n",
        SCENE.replace("camera = player\n", "camera = player\nmap = day\n")
            .replace("    player = {", "    level_map = \"day\"\n    player = {")
    )
}

#[test]
fn sky_map_selection_and_validation_match_preview_state() {
    let source = sky_scene();
    let (_, scene) = compile(&source).unwrap();
    assert!(scene.shader.contains("@Pipeline/Sky"));
    let doc = parse_rune(&source).unwrap();
    let (game, _) = Interpreter::new(&doc, "demo").unwrap();
    let mut state = game.state().clone();
    let sky_id = |state: &serde_json::Value| {
        let writes = scene.plan.encode(state).unwrap();
        f32::from_ne_bytes(writes[0].2[20..24].try_into().unwrap())
    };
    assert_eq!(sky_id(&state), 0.0);
    state["level_map"] = "night".into();
    assert_eq!(sky_id(&state), 1.0);
    assert!(scene.plan.render_requirements(&state).unwrap().1.contains(&("Sky", 6, 1)));
    state["level_map"] = "missing".into();
    assert!(scene.plan.encode(&state).is_err());
    assert!(compile(&source.replace("map = day", "map = missing")).is_err());
    assert!(compile(&source.replace("level_map = \"day\"", "level_map = 1")).is_err());
    let (_, static_scene) = compile(&source.replace("    level_map = \"day\"\n", "")).unwrap();
    assert!(static_scene.bindings.contains("(\"Sky\", 6, 1)"));
}

#[test]
fn compiled_and_preview_sky_selection_upload_identical_bytes() {
    let source = sky_scene().replace("    objects[0].y += 2", "    level_map = \"night\"\n    objects[0].y += 2");
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    let section = doc.sections.iter().find(|s| s.path == ["Scene", "demo"]).unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let program = format!(r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{logic}
{bindings}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    for step in 0..2 {{
        if step == 1 {{ game.a_tick(&Default::default()); }}
        let mut bytes = Vec::new();
        game.upload(|_, _, data| {{ bytes.extend_from_slice(data); Ok::<(), ()>(()) }}).unwrap();
        println!("{{bytes:?}}");
    }}
    game.f_level_map = "missing".into();
    assert!(game.validate().is_err());
}}
"#, logic = logic.source, bindings = scene.bindings);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sky.rs");
    let executable = dir.path().join("sky");
    fs::write(&file, program).unwrap();
    let output = std::process::Command::new("rustc").args(["--edition=2021", "-Awarnings"])
        .arg(&file).arg("-o").arg(&executable).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let output = std::process::Command::new(executable).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    for (step, line) in String::from_utf8(output.stdout).unwrap().lines().enumerate() {
        if step == 1 { preview.tick(&Default::default()).unwrap(); }
        let expected: Vec<u8> = serde_json::from_str(line).unwrap();
        let actual: Vec<u8> = scene.plan.encode(preview.state()).unwrap()
            .into_iter().flat_map(|(_, _, bytes)| bytes).collect();
        assert_eq!(actual, expected, "snapshot {step}");
    }
}

#[test]
fn native_build_accepts_referenced_inherited_control_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("game.rune");
    let app = "@App\ntype = guppie\ngame = demo\n@Game/demo\nscene = demo\ntitle = Demo\nsize = [128,128]\ntick_rate = 60\n";
    let source = format!("{app}{}",
        SCENE.replace("@Scene/demo\n", "@Scene/demo\nlogic = demo\n")
            .replace("@Controls/demo\nkeys:\n    KeyA -> left",
                "@Controls/base\nkeys:\n    KeyA -> left\ncommands:\n    Enter -> initialize\n@Controls/mid\nextends = base\n@Controls/demo\nextends = mid\nkeys:\n    KeyA -> null\n    KeyB -> left\ncommands:\n    Enter -> null"));
    let doc = parse_rune(&source).unwrap();
    let logic = native_logic::compile_metadata(&doc, "demo").unwrap();
    let section = doc.sections.iter().find(|s| s.path == ["Scene", "demo"]).unwrap();
    let controls = native_scene::compile(&doc, section, &logic).unwrap();
    assert!(!controls.keys.contains_key("KeyA"));
    assert!(!controls.commands.contains_key("Enter"));
    assert_eq!(controls.keys.get("KeyB").map(String::as_str), Some("left"));
    fs::write(&path, &source).unwrap();
    assert_cmd::Command::cargo_bin("vectrune").unwrap().arg("build").arg(&path).assert().success();
    fs::write(&path, source.replace("@Controls/base\n", "@Controls/base\nextends = demo\n")).unwrap();
    let result = assert_cmd::Command::cargo_bin("vectrune").unwrap().arg("build").arg(&path).arg("--force").assert().failure();
    assert!(String::from_utf8_lossy(&result.get_output().stderr).contains("inheritance cycle"));
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
fn gpu_sky_changes_with_map_and_camera_and_stays_behind_models() {
    use rune_runtime::apps::pixel3d::raster::{sky_pixel, Sky};
    let sky = Sky {
        seed: 101, zenith: 0xff563412, horizon: 0xffbc9a78, cloud: 0xffefcdab,
        speed: 0.04, below: None, cloud_wave: 0.0, cloud_glow: 0.0,
    };
    let expected = [(16, 16), (64, 16), (110, 30), (10, 90)].map(|(x, y)| {
        let cx = 2.0 * x as f64 / 128.0 - 1.0;
        let v = (64.0 - (y as f64 + 0.5)) / 128.0;
        let angle = ((66_f64.to_radians() / 2.0).tan() * cx).atan2(1.0);
        let pixel = sky_pixel(&sky, angle, v, 0.0);
        (x, y, (pixel & 255) as i32, ((pixel >> 8) & 255) as i32, ((pixel >> 16) & 255) as i32)
    });
    let checks = format!(r#"
        let first = render(&game, &mut gpu)?;
        let center = (64 * 128 + 64) * 4;
        assert!(first[center] > 150 && first[center + 1] < 5, "opaque model must cover sky");
        game.f_objects.0.f_visible = false;
        game.f_objects.1.f_visible = false;
        let day = render(&game, &mut gpu)?;
        assert_ne!(day, first, "sky must appear behind models");
        for (x, y, red, green, blue) in {expected:?} {{
            let i = (y * 128 + x) * 4;
            let rgb = &day[i..i+3];
            assert!((rgb[0] as i32 - red).abs() <= 3 && (rgb[1] as i32 - green).abs() <= 3 && (rgb[2] as i32 - blue).abs() <= 3,
                "sky reference mismatch at {{x}},{{y}}: {{rgb:?}} expected {{red}},{{green}},{{blue}}");
        }}
        time.set(3.0);
        let animated = render(&game, &mut gpu)?;
        assert_ne!(day, animated, "clouds must move with frame time");
        time.set(0.0);
        game.f_player.f_angle = 90.0;
        let turned = render(&game, &mut gpu)?;
        assert_ne!(day, turned, "sky must follow camera direction");
        game.f_player.f_angle = 0.0;
        game.f_level_map = "night".into();
        let night = render(&game, &mut gpu)?;
        assert_ne!(day, night, "state selects a different map sky");
        game.f_level_map = "missing".into();
        assert!(game.validate().is_err());
"#);
    capture_with_checks(&sky_scene(), "", Some(&checks));
}

#[test]
fn native_build_accepts_unused_maps_but_rejects_map_without_sky() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("game.rune");
    let app = "@App\ntype = guppie\ngame = demo\n@Game/demo\nscene = demo\ntitle = Demo\nsize = [128,128]\ntick_rate = 60\n";
    let source = format!(
        "{app}{}\n@Map/sky\nfloor = \"#123456\"\nlegend = {{\".\":{{}}}}\ngrid:\n    \".\"\n",
        SCENE.replace("@Scene/demo\n", "@Scene/demo\nlogic = demo\n")
    );
    fs::write(&path, &source).unwrap();
    assert_cmd::Command::cargo_bin("vectrune").unwrap().arg("build").arg(&path).assert().success();
    fs::write(&path, source.replace("camera = player", "camera = player\nmap = sky")).unwrap();
    let result = assert_cmd::Command::cargo_bin("vectrune").unwrap().arg("build").arg(&path).arg("--force").assert().failure();
    assert!(String::from_utf8_lossy(&result.get_output().stderr).contains("must have a sky"));
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
fn gpu_glass_composes_with_opaque_depth_and_instance_transforms() {
    let source = SCENE
        .replacen("unit = 0.25", "glass = [8,8]\nunit = 0.25", 1)
        .replacen("\"from\":[-2,-2,0]", "\"from\":[-2,12,0]", 1)
        .replacen("\"z\":0,\"model\":\"red\",\"angle\":0,\"pitch\":0",
            "\"z\":0.5,\"model\":\"red\",\"dissolve\":0,\"angle\":0,\"pitch\":90", 1);
    capture_with_checks(&source, "", Some(r#"
        let center = (64 * 128 + 64) * 4;
        game.f_objects.0.f_visible = false;
        let baseline = render(&game, &mut gpu)?;
        game.f_objects.0.f_visible = true;
        let glass = render(&game, &mut gpu)?;
        assert_ne!(&baseline[center..center+4], &glass[center..center+4], "visible glass must tint the background");
        game.f_objects.0.f_dissolve = 1.0;
        let dissolved = render(&game, &mut gpu)?;
        assert_eq!(&baseline[center..center+4], &dissolved[center..center+4], "fully dissolved panes must not tint");
        game.f_objects.0.f_dissolve = 0.0;
        game.f_objects.0.f_pitch = 0.0;
        let horizontal = render(&game, &mut gpu)?;
        assert_eq!(&baseline[center..center+4], &horizontal[center..center+4], "rotation must change the pane plane");
        game.f_objects.0.f_pitch = 90.0;
        game.f_objects.1.f_x = 1.0;
        let occluded = render(&game, &mut gpu)?;
        game.f_objects.0.f_visible = false;
        let foreground = render(&game, &mut gpu)?;
        assert_eq!(&foreground[center..center+4], &occluded[center..center+4], "foreground opaque geometry must occlude glass");
"#));
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
fn gpu_dynamic_glass_uses_live_instances_and_nearest_pane() {
    let source = SCENE
        .replacen("unit = 0.25", "glass = [8,8]\nunit = 0.25", 1)
        .replacen("\"from\":[-2,-2,0]", "\"from\":[-2,12,0]", 1)
        .replace("@Scene/demo\n", "@Scene/demo\nlogic = demo\n")
        .replace(
            "objects = [{\"x\":2,\"y\":0,\"z\":0,\"model\":\"red\",\"angle\":0,\"pitch\":0,\"scale\":1,\"visible\":true},{\"x\":4,\"y\":0,\"z\":0,\"model\":\"green\",\"angle\":0,\"pitch\":0,\"scale\":1,\"visible\":true}]",
            "objects = []",
        )
        .replace(
            "    objects[0].angle = 0\naction tick(input):\n    objects[0].y += 2\n    objects[0].angle += 20\n    objects[0].pitch += 15\n    objects[0].scale = 0.8\n    objects[0].z = 0.2\n    if input.left:\n        objects[0].x += 0",
            "    objects.push({\"x\":4,\"y\":0,\"z\":0,\"pitch\":0,\"model\":\"green\"})\naction tick(input):\n    stop when objects.length == 0\n    if input.left:\n        objects[0].x += 0\naction add():\n    objects.push({\"x\":2,\"y\":0,\"z\":0.5,\"pitch\":90,\"model\":\"red\"})\naction add_far():\n    objects.push({\"x\":3,\"y\":0.85,\"z\":0.5,\"pitch\":90,\"model\":\"red\"})\naction remove():\n    delete objects[1]",
        );
    capture_with_checks(&source, "", Some(r#"
        game.a_initialize();
        let baseline = render(&game, &mut gpu)?;
        game.a_add();
        let near = render(&game, &mut gpu)?;
        assert_ne!(baseline, near, "dynamic glass must tint the background");
        game.f_objects[1].f_model = "green".into();
        let changed = render(&game, &mut gpu)?;
        let center = (64 * 128 + 64) * 4;
        assert!(near[center + 2] > changed[center + 2] && changed[center + 2] == 0,
            "changing the model must remove its pane");
        game.f_objects[1].f_model = "red".into();
        game.a_add_far();
        let overlap = render(&game, &mut gpu)?;
        assert_eq!(&near[center..center+4], &overlap[center..center+4], "only the nearest pane may tint a pixel");
        game.a_remove();
        let far = render(&game, &mut gpu)?;
        assert_ne!(baseline, far, "remaining pane must stay visible");
        game.a_remove();
        assert_eq!(render(&game, &mut gpu)?, baseline, "removed pane slots must not tint");
"#));
}

#[test]
fn voxel_terrain_uses_sparse_data_and_pixel3d_texture_semantics() {
    let doc = load_rune_document_from_path(Path::new("examples/guppie/voxel-movement-probe.rune"))
        .unwrap();
    let logic = native_logic::compile_metadata(&doc, "voxel_movement_probe").unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "voxel_movement_probe"])
        .unwrap();
    let compiled = native_3d::compile(&doc, scene, &logic, [128.0, 128.0]).unwrap();
    let config =
        graphics::compile_with_growable_buffers(&compiled.shader, &["objects", "terrain_data"])
            .unwrap();
    assert_eq!(
        config
            .buffers
            .iter()
            .map(|buffer| buffer.name.as_str())
            .collect::<Vec<_>>(),
        ["camera", "objects", "terrain_data"]
    );
    assert!(compiled.shader.contains("fn terrain_trace"));
    assert!(compiled.shader.contains("@Pipeline/Terrain"));
    assert!(compiled.shader.contains("effects.y * instance.settings.y"));
    assert!(compiled.shader.contains("if emissive"));
    assert!(compiled.shader.contains("fract(uv.x)"));
    assert!(compiled.bindings.contains("render_buffer"));
    assert!(compiled.bindings.contains("0.72_f64"));
    assert!(compiled.bindings.contains("(\"Terrain\", 6, 1)"));

    let (mut preview, _) = Interpreter::new(&doc, "voxel_movement_probe").unwrap();
    preview.invoke("initialize", &[]).unwrap();
    let writes = compiled.plan.encode(preview.state()).unwrap();
    let player = writes
        .iter()
        .find(|(name, offset, _)| name == "objects" && *offset == 0)
        .unwrap();
    assert!((f32::from_ne_bytes(player.2[36..40].try_into().unwrap()) - 0.72).abs() < 1e-6);
    let terrain = writes
        .into_iter()
        .filter(|(name, _, _)| name == "terrain_data")
        .collect::<Vec<_>>();
    assert!(!terrain.is_empty());
    assert_eq!(
        u32::from_ne_bytes(terrain[0].2[0..4].try_into().unwrap()),
        8
    );
    assert_eq!(
        u32::from_ne_bytes(terrain[0].2[12..16].try_into().unwrap()),
        4
    );
    assert_eq!(
        u32::from_ne_bytes(terrain[1].2[4..8].try_into().unwrap()),
        2
    );
}

#[test]
fn gallery_reuses_existing_models_and_compiles_perspective_shader() {
    let doc = load_rune_document_from_path(Path::new(
        "examples/games/guppie/model_gallery/gallery.rune",
    ))
    .unwrap();
    let logic = native_logic::compile_metadata(&doc, "gallery").unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "gallery"])
        .unwrap();
    let compiled = native_3d::compile(&doc, scene, &logic, [960.0, 540.0]).unwrap();
    let config = graphics::compile(&compiled.shader).unwrap();
    assert!(config.pipelines[0].depth);
    assert_eq!(config.buffers[1].count, 3);
    // Both stairs instances share one geometry range; the primitive exhibit
    // has its own range selected by the uploaded model ID.
    assert_eq!(compiled.shader.matches("origin = vec3f(").count(), 12);
    assert!(compiled.shader.contains("switch u32(obj.settings.w)"));
    assert_eq!(compiled.bindings.matches("else { 0.0 }, 0_f64,").count(), 2);
    assert_eq!(compiled.bindings.matches("else { 0.0 }, 1_f64,").count(), 1);
}

#[test]
fn host_record_scene_bindings_render_side_level_boss() {
    let source = format!(
        r##"{scene}
@SideMap/host_map
materials = ["stone"]
legend = {{"B":{{"entity":"boss","model":"red"}}}}
grid:
    "B"
@Logic/demo
state:
    player = {{"x":0,"y":0,"height":0.5,"angle":0,"pitch":0}}
    selected = {{"visible":false}}
action load():
    local built = side_level("host_map")
    selected = built.boss
action change():
    selected.x = 3
    selected.model = "green"
action hide():
    selected.visible = false
"##,
        scene = SCENE.split("@Logic/demo").next().unwrap().replace("things = [\"objects\"]", "things = [\"selected\"]")
    );
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|section| section.path == ["Scene", "demo"])
        .unwrap();
    let compiled = native_3d::compile(&doc, scene, &logic, [128., 128.]).unwrap();
    let hidden = compiled.plan.encode(preview.state()).unwrap();
    assert_eq!(hidden.iter().find(|(name, offset, _)| name == "objects" && *offset == 0).unwrap().2, vec![0; 48]);
    let mut expected = vec![hidden.into_iter().flat_map(|(_, _, data)| data).collect::<Vec<_>>()];
    preview.invoke("load", &[]).unwrap();
    let visible = compiled.plan.encode(preview.state()).unwrap();
    let data = &visible.iter().find(|(name, offset, _)| name == "objects" && *offset == 0).unwrap().2;
    assert_eq!(f32::from_ne_bytes(data[24..28].try_into().unwrap()), 1.0);
    expected.push(visible.into_iter().flat_map(|(_, _, data)| data).collect());
    for action in ["change", "hide"] {
        preview.invoke(action, &[]).unwrap();
        expected.push(compiled.plan.encode(preview.state()).unwrap()
            .into_iter().flat_map(|(_, _, data)| data).collect());
    }
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let program = format!(r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{logic}
{bindings}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    let mut alias = None;
    for step in 0..4 {{
        if step == 1 {{ game.a_load(); alias = game.f_selected.clone(); }}
        if step == 2 {{
            game.a_change();
            assert_eq!(alias.as_ref().unwrap().get("x").unwrap().as_f64(), Some(3.0));
        }}
        if step == 3 {{ game.a_hide(); }}
        let mut bytes = Vec::new();
        game.upload(|_, _, data| {{ bytes.extend_from_slice(data); Ok::<(), ()>(()) }}).unwrap();
        println!("{{bytes:?}}");
    }}
    let record = game.f_selected.as_ref().unwrap();
    record.set("visible", true.into()).unwrap();
    record.set("model", "unknown".into()).unwrap();
    assert!(game.validate().unwrap_err().contains("unknown model"));
    record.set("model", "red".into()).unwrap();
    record.set("x", "bad".into()).unwrap();
    assert!(game.validate().unwrap_err().contains("invalid x"));
    record.set("visible", "bad".into()).unwrap();
    assert!(game.validate().unwrap_err().contains("invalid visible"));
    game.f_selected = None;
    game.validate().unwrap();
}}
"#, logic=logic.source, bindings=compiled.bindings);
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("Cargo.toml"), "[package]\nname = \"host-model-test\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[dependencies]\nserde = { version = \"1\", features = [\"derive\"] }\nserde_json = \"1\"\nryu-js = \"1\"\n").unwrap();
    fs::write(dir.path().join("src/main.rs"), program).unwrap();
    let output = std::process::Command::new("cargo").args(["run", "--quiet", "--offline"])
        .env("RUSTFLAGS", "-Awarnings").current_dir(dir.path()).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let actual = String::from_utf8(output.stdout).unwrap().lines()
        .map(|line| serde_json::from_str::<Vec<u8>>(line).unwrap()).collect::<Vec<_>>();
    assert_eq!(actual, expected);
}

#[test]
fn interpreted_3d_snapshot_updates_and_rejects_invalid_state() {
    let doc = parse_rune(SCENE).unwrap();
    let (mut game, logic) = Interpreter::new(&doc, "demo").unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let plan = native_3d::compile(&doc, scene, &logic, [128.0, 128.0])
        .unwrap()
        .plan;
    let writes = plan.encode(game.state()).unwrap();
    let floats = |bytes: &[u8]| {
        bytes
            .chunks_exact(4)
            .map(|part| f32::from_ne_bytes(part.try_into().unwrap()))
            .collect::<Vec<_>>()
    };
    assert_eq!(writes.len(), 3);
    assert_eq!(writes[0].0, "camera");
    assert_eq!(floats(&writes[0].2), [0., 0., 0.5, 0., 0., 0., 0., 2.]);
    assert_eq!(
        floats(&writes[1].2),
        [2., 0., 0., 0., 0., 1., 1., 0., 0., 0., 0., 0.]
    );
    assert_eq!(writes[2].1, 48);
    assert_eq!(floats(&writes[2].2)[7], 1.);
    game.tick(&Default::default()).unwrap();
    let moved = plan.encode(game.state()).unwrap();
    assert_eq!(
        floats(&moved[1].2),
        [2., 2., 0.2, 20., 15., 0.8, 1., 0., 0., 0., 0., 0.]
    );
    for (path, value) in [
        ("/player/height", serde_json::json!(0)),
        ("/player/pitch", serde_json::json!(86)),
        ("/objects/0/scale", serde_json::json!(0)),
        ("/objects/0/model", serde_json::json!("green")),
        ("/objects/0/x", serde_json::json!(1_000_001)),
    ] {
        let mut state = game.state().clone();
        *state.pointer_mut(path).unwrap() = value;
        assert!(plan.encode(&state).is_err(), "{path}");
    }
}

#[test]
fn fixed_model_dissolve_is_packed_and_validated() {
    let source = SCENE.replace("\"model\":\"red\"", "\"model\":\"red\",\"dissolve\":0.5");
    let doc = parse_rune(&source).unwrap();
    let (game, logic) = Interpreter::new(&doc, "demo").unwrap();
    let section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    graphics::compile(&scene.shader).unwrap();
    for (value, expected) in [(0.0, 0.0_f32), (0.5, 0.5), (1.0, 1.0)] {
        let mut state = game.state().clone();
        state["objects"][0]["dissolve"] = serde_json::json!(value);
        let bytes = &scene.plan.encode(&state).unwrap()[1].2;
        assert_eq!(
            f32::from_ne_bytes(bytes[32..36].try_into().unwrap()),
            expected
        );
    }
    for value in [
        serde_json::json!(-0.1),
        serde_json::json!(1.1),
        serde_json::json!("bad"),
        serde_json::Value::Null,
    ] {
        let mut state = game.state().clone();
        state["objects"][0]["dissolve"] = value;
        assert!(scene.plan.encode(&state).is_err());
    }
}

#[test]
fn shared_state_camera_uploads_current_values() {
    let source = SCENE
        .replace(
            "    player = {\"x\":0,\"y\":0,\"height\":0.5,\"angle\":0,\"pitch\":0}",
            "    player = {\"x\":0,\"y\":0,\"height\":0.5,\"angle\":0,\"pitch\":0}\n    target = {\"x\":1,\"y\":2,\"height\":0.5,\"angle\":0,\"pitch\":0}",
        )
        .replace(
            "action initialize():\n    objects[0].angle = 0",
            "action initialize():\n    player = target\n    target.x = 3",
        );
    let (logic, scene) = compile(&source).unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let program = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{logic}
{bindings}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    game.a_initialize();
    let mut camera = Vec::new();
    game.upload(|name, _, bytes| {{
        if name == "camera" {{ camera.extend_from_slice(bytes); }}
        Ok::<(), ()>(())
    }}).unwrap();
    assert_eq!(f32::from_ne_bytes(camera[0..4].try_into().unwrap()), 3.0);
    assert_eq!(f32::from_ne_bytes(camera[4..8].try_into().unwrap()), 2.0);
}}
"#,
        logic = logic.source,
        bindings = scene.bindings
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("shared_camera.rs");
    let executable = dir.path().join("shared_camera");
    fs::write(&file, program).unwrap();
    let output = std::process::Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&file)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = std::process::Command::new(executable).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn native_camera_accepts_pixel3d_z_as_eye_height() {
    let source = SCENE.replace("\"height\":0.5", "\"z\":2.25");
    let (mut preview, logic) = Interpreter::new(&parse_rune(&source).unwrap(), "demo").unwrap();
    let doc = parse_rune(&source).unwrap();
    let section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    let writes = scene.plan.encode(preview.state()).unwrap();
    let values = writes[0]
        .2
        .chunks_exact(4)
        .map(|p| f32::from_ne_bytes(p.try_into().unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(values[2], 2.25);
    graphics::compile(&scene.shader).unwrap();
    preview.tick(&Default::default()).unwrap();
    let moved = scene.plan.encode(preview.state()).unwrap();
    let moved_values = moved[0]
        .2
        .chunks_exact(4)
        .map(|p| f32::from_ne_bytes(p.try_into().unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(moved_values[2], 2.25);
    let invalid_doc = parse_rune(&source.replace("\"z\":2.25", "\"z\":2.25,\"height\":1")).unwrap();
    let invalid_logic = native_logic::compile_metadata(&invalid_doc, "demo").unwrap();
    let invalid_scene = invalid_doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    assert!(native_3d::compile(&invalid_doc, invalid_scene, &invalid_logic, [128., 128.]).is_err());
}

#[test]
fn interpreted_and_compiled_3d_uploads_match() {
    let doc = parse_rune(SCENE).unwrap();
    let (mut game, logic) = Interpreter::new(&doc, "demo").unwrap();
    let section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let source = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{logic}
{bindings}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    for step in 0..2 {{
        if step == 1 {{ game.a_tick(&Default::default()); }}
        let mut bytes = Vec::new();
        game.upload(|_, _, data| {{ bytes.extend_from_slice(data); Ok::<(), ()>(()) }}).unwrap();
        println!("{{bytes:?}}");
    }}
}}
"#,
        logic = logic.source,
        bindings = scene.bindings
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("parity.rs");
    let executable = dir.path().join("parity");
    fs::write(&file, source).unwrap();
    let output = std::process::Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&file)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = std::process::Command::new(executable).output().unwrap();
    assert!(output.status.success());
    for (step, line) in String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .enumerate()
    {
        if step == 1 {
            game.tick(&Default::default()).unwrap();
        }
        let expected: Vec<u8> = serde_json::from_str(line).unwrap();
        let actual: Vec<u8> = scene
            .plan
            .encode(game.state())
            .unwrap()
            .into_iter()
            .flat_map(|(_, _, bytes)| bytes)
            .collect();
        assert_eq!(actual, expected, "snapshot {step}");
    }
}

#[test]
fn individual_model_records_match_preview_across_replacement_and_visibility() {
    let source = SCENE
        .replace("@Scene/demo\n", "@Scene/demo\nlogic = demo\n")
        .replace("things = [\"objects\"]", "things = [\"objects\", \"actor\"]")
        .replace(
            "    player = {",
            "    actor = {\"x\":2,\"y\":1,\"model\":\"red\",\"visible\":true}\n    player = {",
        );
    let source = format!(r#"{source}
action swap():
    actor = {{"x":4,"y":3,"model":"green","scale":2,"visible":true}}
action hide():
    actor = {{"visible":false}}
action unknown():
    actor = {{"x":1,"y":1,"model":"missing","visible":true}}
action missing_x():
    actor = {{"y":1,"model":"red","visible":true}}
"#);
    let doc = parse_rune(&source).unwrap();
    let (mut preview, logic) = Interpreter::new(&doc, "demo").unwrap();
    let section = doc.sections.iter().find(|s| s.path == ["Scene", "demo"]).unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    graphics::compile_with_growable_buffers(&scene.shader, &["objects"]).unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let program = format!(r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{logic}
{bindings}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    for step in 0..3 {{
        if step == 1 {{ game.a_swap(); }}
        if step == 2 {{ game.a_hide(); }}
        let mut bytes = Vec::new();
        game.upload(|_, _, data| {{ bytes.extend_from_slice(data); Ok::<(), ()>(()) }}).unwrap();
        println!("{{bytes:?}}");
    }}
    game.a_unknown();
    assert!(game.validate().unwrap_err().contains("unknown model"));
    game.a_missing_x();
    assert!(game.validate().unwrap_err().contains("invalid actor transform"));
}}
"#, logic=logic.source, bindings=scene.bindings);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("individual-model.rs");
    let binary = dir.path().join("individual-model");
    fs::write(&file, program).unwrap();
    let compiled = std::process::Command::new("rustc").args(["--edition=2021", "-Awarnings"])
        .arg(&file).arg("-o").arg(&binary).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let output = std::process::Command::new(binary).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    for (step, line) in String::from_utf8(output.stdout).unwrap().lines().enumerate() {
        if step == 1 { preview.invoke("swap", &[]).unwrap(); }
        if step == 2 { preview.invoke("hide", &[]).unwrap(); }
        let native: Vec<u8> = serde_json::from_str(line).unwrap();
        let interpreted = scene.plan.encode(preview.state()).unwrap()
            .into_iter().flat_map(|(_, _, bytes)| bytes).collect::<Vec<_>>();
        assert_eq!(native, interpreted, "snapshot {step}");
    }
    preview.invoke("unknown", &[]).unwrap();
    assert!(scene.plan.encode(preview.state()).is_err());
    preview.invoke("missing_x", &[]).unwrap();
    assert!(scene.plan.encode(preview.state()).is_err());
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
fn gpu_renders_individual_model_records_and_replacements() {
    let source = SCENE
        .replace("@Scene/demo\n", "@Scene/demo\nlogic = demo\n")
        .replace("things = [\"objects\"]", "things = [\"actor\", \"objects\"]")
        .replace("    player = {", "    actor = {\"x\":1.5,\"y\":0,\"model\":\"red\",\"visible\":true}\n    player = {");
    let source = format!(r#"{source}
action swap_actor():
    actor = {{"x":1.5,"y":0,"model":"green","visible":true}}
action hide_actor():
    actor = {{"visible":false}}
"#);
    capture_with_checks(&source, "", Some(r#"
        let red = render(&game, &mut gpu)?;
        let center = (64 * 128 + 64) * 4;
        assert!(red[center] > 150 && red[center + 1] < 5);
        game.a_swap_actor();
        let green = render(&game, &mut gpu)?;
        assert!(green[center + 1] > 150 && green[center] < 5);
        game.a_hide_actor();
        let hidden = render(&game, &mut gpu)?;
        assert!(hidden[center] > 150 && hidden[center + 1] < 5);
    "#));
}

fn lit_scene() -> String {
    SCENE.replace("camera = player\n", "camera = player\nlights = lights\n")
        .replace("    objects = [", "    lights = []\n    objects = [")
        .replace(
            "    objects[0].angle = 0",
            "    lights.push({\"x\":1.5,\"y\":0,\"z\":0.5,\"radius\":2,\"intensity\":0.75,\"color\":\"#20e9ff\"})\n    objects[0].angle = 0",
        )
        .replace("    objects[0].y += 2", "    lights[0].intensity = 0.5 + 0.25 * cos(60)\n    lights[0].y = sin(30)\n    objects[0].y += 2")
}

#[test]
fn point_light_snapshots_match_compiled_execution_and_reject_invalid_values() {
    let source = lit_scene();
    let doc = parse_rune(&source).unwrap();
    let (mut game, logic) = Interpreter::new(&doc, "demo").unwrap();
    let section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    graphics::compile(&scene.shader).unwrap();
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let program = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{logic}
{bindings}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    game.a_initialize();
    for step in 0..2 {{
        if step == 1 {{ game.a_tick(&Default::default()); }}
        let mut bytes = Vec::new();
        game.upload(|_, _, data| {{ bytes.extend_from_slice(data); Ok::<(), ()>(()) }}).unwrap();
        println!("{{bytes:?}}");
    }}
    game.f_lights[0].f_radius = 0.0;
    let mut called = false;
    assert!(game.upload(|_, _, _| {{ called = true; Ok::<(), ()>(()) }}).is_err());
    assert!(!called);
}}
"#,
        logic = logic.source,
        bindings = scene.bindings
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("parity.rs");
    let executable = dir.path().join("parity");
    fs::write(&file, program).unwrap();
    let output = std::process::Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&file)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = std::process::Command::new(executable).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    game.invoke("initialize", &[]).unwrap();
    for (step, line) in String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .enumerate()
    {
        if step == 1 {
            game.tick(&Default::default()).unwrap();
        }
        let expected: Vec<u8> = serde_json::from_str(line).unwrap();
        let writes = scene.plan.encode(game.state()).unwrap();
        assert_eq!(
            writes
                .iter()
                .filter(|(name, _, _)| name == "lights")
                .count(),
            8
        );
        let actual: Vec<u8> = writes.into_iter().flat_map(|(_, _, bytes)| bytes).collect();
        assert_eq!(actual, expected);
    }
    for (field, invalid) in [
        ("radius", serde_json::json!(0)),
        ("radius", serde_json::json!(65)),
        ("intensity", serde_json::json!(1.1)),
        ("color", serde_json::json!("#123")),
        ("color", serde_json::json!(-1)),
        ("x", serde_json::json!(1e100)),
    ] {
        let mut state = game.state().clone();
        state["lights"][0][field] = invalid;
        assert!(scene.plan.encode(&state).is_err(), "{field}");
    }
    let mut state = game.state().clone();
    let light = state["lights"][0].clone();
    state["lights"] = serde_json::json!(vec![light; 9]);
    assert!(scene.plan.encode(&state).is_err());
}

#[test]
fn point_light_numeric_colors_and_invalid_schemas() {
    let numeric = lit_scene().replace("\"#20e9ff\"", "2157055");
    let doc = parse_rune(&numeric).unwrap();
    let (mut game, logic) = Interpreter::new(&doc, "demo").unwrap();
    let section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [128., 128.]).unwrap();
    game.invoke("initialize", &[]).unwrap();
    let writes = scene.plan.encode(game.state()).unwrap();
    let light = &writes
        .iter()
        .find(|(name, _, _)| name == "lights")
        .unwrap()
        .2;
    let values = light
        .chunks_exact(4)
        .map(|p| f32::from_ne_bytes(p.try_into().unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(values, [1.5, 0., 0.5, 2., 32., 233., 255., 0.75]);
    let host = fs::canonicalize("runtime/guppie/host.rs").unwrap();
    let lifecycle = fs::canonicalize("runtime/guppie/native.rs").unwrap();
    let program = format!(
        r#"
#[path = {host:?}] mod host;
#[path = {lifecycle:?}] mod lifecycle;
{logic}
{bindings}
fn main() {{
    use host::Snapshot;
    let mut game = State::default();
    game.a_initialize();
    let mut light = Vec::new();
    game.upload(|name, offset, data| {{
        if name == "lights" && offset == 0 {{ light.extend_from_slice(data); }}
        Ok::<(), ()>(())
    }}).unwrap();
    println!("{{light:?}}");
    game.f_lights[0].f_color = 0.5;
    assert!(game.validate().is_err());
}}
"#,
        logic = logic.source,
        bindings = scene.bindings
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("numeric.rs");
    let executable = dir.path().join("numeric");
    fs::write(&file, program).unwrap();
    let output = std::process::Command::new("rustc")
        .args(["--edition=2021", "-Awarnings"])
        .arg(&file)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = std::process::Command::new(executable).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Vec<u8>>(&output.stdout).unwrap(),
        *light
    );
    let mut invalid = game.state().clone();
    invalid["lights"][0]["color"] = serde_json::json!(0.5);
    assert!(scene.plan.encode(&invalid).is_err());
    invalid["lights"][0]["color"] = serde_json::json!(16777216);
    assert!(scene.plan.encode(&invalid).is_err());

    for (from, to) in [
        ("lights = lights", "lights = missing"),
        ("\"radius\":2,", ""),
        ("\"intensity\":0.75", "\"intensity\":true"),
        ("sin(30)", "sin(\"bad\")"),
        ("cos(60)", "cos(1, 2)"),
    ] {
        assert!(compile(&lit_scene().replace(from, to)).is_err(), "{from}");
    }
}

#[test]
fn lighting_probe_runs_language_actions() {
    let doc =
        load_rune_document_from_path(Path::new("examples/guppie/lighting-probe.rune")).unwrap();
    let (mut game, logic) = Interpreter::new(&doc, "lighting_probe").unwrap();
    let section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "lighting_probe"])
        .unwrap();
    let scene = native_3d::compile(&doc, section, &logic, [960., 540.]).unwrap();
    graphics::compile(&scene.shader).unwrap();
    game.invoke("initialize", &[]).unwrap();
    assert_eq!(game.state()["lamps"][0]["color"], "#20e9ff");
    game.invoke("change_color", &[]).unwrap();
    assert_eq!(game.state()["lamps"][0]["color"], "#ff2ba6");
    game.tick(&Default::default()).unwrap();
    assert_ne!(game.state()["lamps"][0]["intensity"], 0.8);
    assert!(scene.plan.encode(game.state()).is_ok());
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
fn dynamic_point_lights_illuminate_models_and_clear() {
    capture_with_checks(
        &lit_scene(),
        "",
        Some(
            r#"
        game.a_initialize();
        let lit = render(&game)?;
        let center = (64 * 128 + 64) * 4;
        assert!(lit[center] > 150 && lit[center + 1] > 100 && lit[center + 2] > 100,
            "cyan light must illuminate the red model: {:?}", &lit[center..center+4]);
        for (actual, expected) in lit[center..center+3].iter().zip([227i32, 174, 191]) {
            assert!((*actual as i32 - expected).abs() <= 3,
                "native GPU pixel differs from the Rune-Web reference: {:?}", &lit[center..center+4]);
        }
        game.f_lights[0].f_intensity = 0.0;
        let unlit = render(&game)?;
        assert!(unlit[center] > 150 && unlit[center + 1] < 5 && unlit[center + 2] < 5);
        game.f_lights.clear();
        assert_eq!(render(&game)?, unlit, "removed lights must not remain in GPU storage");
        game.f_objects.0.f_visible = false;
        let background = render(&game)?;
        assert!(background[0] < 5 && background[1] < 5 && background[2] < 5);
"#,
        ),
    );
}

#[test]
fn imported_gallery_runs_interpreted_updates() {
    let doc = load_rune_document_from_path(Path::new(
        "examples/games/guppie/model_gallery/gallery.rune",
    ))
    .unwrap();
    let (mut game, logic) = Interpreter::new(&doc, "gallery").unwrap();
    let scene = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "gallery"])
        .unwrap();
    let plan = native_3d::compile(&doc, scene, &logic, [960., 540.])
        .unwrap()
        .plan;
    game.invoke("initialize", &[]).unwrap();
    let before = plan.encode(game.state()).unwrap();
    game.tick(&std::collections::BTreeMap::from([("left".into(), true)]))
        .unwrap();
    let after = plan.encode(game.state()).unwrap();
    assert_ne!(before[0].2, after[0].2);
    assert_ne!(before[1].2, after[1].2);
}

#[test]
fn rejects_unsupported_3d_values_and_missing_state() {
    for (from, to) in [
        ("things = [\"objects\"]", "things = [\"missing\"]"),
        (
            "things = [\"objects\"]",
            "things = [\"objects\", \"objects\"]",
        ),
        ("camera = player", "camera = missing"),
        ("\"height\":0.5", "\"height\":\"high\""),
        ("\"height\":0.5", "\"height\":0.5,\"z\":1"),
        ("\"model\":\"red\"", "\"model\":\"missing\""),
        (
            "\"model\":\"red\"",
            "\"model\":\"red\",\"dissolve\":\"invalid\"",
        ),
        (
            "{\"from\":[-2,-2,0],\"size\":[4,4,4],\"color\":\"r\"}",
            "{\"from\":[-2,-2,0],\"size\":[4,4,4],\"color\":\"r\",\"order\":1001}",
        ),
        (
            "palette = colors\nunit",
            "palette = colors\nglass = [0,1]\nunit",
        ),
        (
            "@Scene/demo",
            "@Animation/demo\nframes = [\"red\"]\n@Scene/demo\nfov = 180",
        ),
    ] {
        assert!(compile(&SCENE.replace(from, to)).is_err(), "{from} -> {to}");
    }
    let error = match compile(&SCENE.replace("unit = 0.25", "unit = 1e-300")) {
        Ok(_) => panic!("subnormal geometry must be rejected"),
        Err(error) => error,
    };
    assert!(
        error
            .to_string()
            .contains("too small for 32-bit GPU coordinates"),
        "{error:#}"
    );
}

#[test]
fn cli_rejects_unsupported_3d_declarations() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("game.rune");
    let app = "@App\ntype = guppie\ngame = demo\n@Game/demo\nscene = demo\ntitle = Demo\nsize = [128,128]\ntick_rate = 60\n";
    let source = SCENE.replace("@Scene/demo\n", "@Scene/demo\nlogic = demo\n");
    for (from, to, expected) in [
        (
            "@Scene/demo\n",
            "@Animation/demo\nframes = [\"red\"]\n@Scene/demo\n",
            "unsupported or unreferenced",
        ),
        (
            "camera = player",
            "camera = player\nrender = custom",
            "unsupported field",
        ),
        (
            "\"model\":\"red\"",
            "\"model\":\"missing\"",
            "unknown model",
        ),
        (
            "\"model\":\"red\"",
            "\"model\":\"red\",\"dissolve\":\"invalid\"",
            "invalid type",
        ),
        (
            "palette = colors\nunit",
            "palette = colors\nglass = [0,1]\nunit",
            "glass",
        ),
    ] {
        fs::write(&path, format!("{app}{}", source.replace(from, to))).unwrap();
        let output = assert_cmd::Command::cargo_bin("vectrune")
            .unwrap()
            .arg("build")
            .arg(&path)
            .assert()
            .failure();
        let error = String::from_utf8_lossy(&output.get_output().stderr);
        assert!(error.contains(expected), "{expected}: {error}");
    }
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
fn native_3d_renders_depth_camera_and_language_updates() {
    capture_scenario(SCENE, "");
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
fn dissolve_discards_fragments_without_occluding_far_models() {
    let source = SCENE.replace("\"model\":\"red\"", "\"model\":\"red\",\"dissolve\":0");
    capture_with_checks(
        &source,
        "",
        Some(
            r#"
        game.a_initialize();
        let solid = render(&game)?;
        game.f_objects.0.f_visible = false;
        let background = render(&game)?;
        game.f_objects.0.f_visible = true;
        game.f_objects.0.f_dissolve = 1.0;
        assert_eq!(render(&game)?, background, "full dissolve must not occlude");
        game.f_objects.0.f_dissolve = 0.5;
        let partial = render(&game)?;
        let mut holes = 0;
        let mut retained = 0;
        for y in 0..128usize {{
            for x in 0..128usize {{
                let i = (y * 128 + x) * 4;
                if solid[i] > 150 && solid[i + 1] < 5 && background[i + 1] > 150 {{
                    let hash = ((x as u32 / 2).wrapping_mul(73856093)) ^ ((y as u32 / 2).wrapping_mul(19349663));
                    let noise = (hash ^ (hash >> 13)).wrapping_mul(1274126177) as f64 / 4294967296.0;
                    if noise < 0.5 {{
                        assert_eq!(&partial[i..i+4], &background[i..i+4]);
                        holes += 1;
                    }} else {{
                        assert_eq!(&partial[i..i+4], &solid[i..i+4]);
                        retained += 1;
                    }}
                }}
            }}
        }}
        assert!(holes > 20 && retained > 20);
        for invalid in [-0.1, 1.1, f64::NAN, f64::INFINITY] {{
            game.f_objects.0.f_dissolve = invalid;
            assert!(game.validate().is_err());
        }}
"#,
        ),
    );
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
fn dynamic_collections_render_mutations_and_clear_stale_slots() {
    let source = SCENE
        .replace("@Scene/demo\n", "@Scene/demo\nlogic = demo\n")
        .replace(
            "objects = [{\"x\":2,\"y\":0,\"z\":0,\"model\":\"red\",\"angle\":0,\"pitch\":0,\"scale\":1,\"visible\":true},{\"x\":4,\"y\":0,\"z\":0,\"model\":\"green\",\"angle\":0,\"pitch\":0,\"scale\":1,\"visible\":true}]",
            "objects = []",
        )
        .replace(
            "    objects[0].angle = 0\naction tick(input):\n    objects[0].y += 2\n    objects[0].angle += 20\n    objects[0].pitch += 15\n    objects[0].scale = 0.8\n    objects[0].z = 0.2",
            "    objects = []\naction tick(input):\n    stop when objects.length == 0\n    objects[0].y += 2\naction add():\n    objects.push({\"x\":2,\"y\":0,\"model\":\"red\"})\n    objects.push({\"x\":4,\"y\":0,\"model\":\"green\"})\naction change_model():\n    objects[0].model = \"green\"\naction remove():\n    delete objects[0]\naction clear():\n    objects = []",
        );
    capture_with_checks(
        &source,
        "",
        Some(
            r#"
        let center = (64 * 128 + 64) * 4;
        game.a_initialize();
        let empty = render(&game)?;
        assert!(empty[center] < 5 && empty[center + 1] < 5);
        game.a_add();
        let both = render(&game)?;
        assert!(both[center] > 150 && both[center + 1] < 5, "near red must occlude green");
        game.a_change_model();
        let changed = render(&game)?;
        assert!(changed[center + 1] > 150 && changed[center] < 5, "model changes must select the new catalog geometry");
        game.a_tick(&Default::default());
        let moved = render(&game)?;
        assert!(moved[center + 1] > 150 && moved[center] < 5, "moving red must reveal green");
        game.a_remove();
        let removed = render(&game)?;
        assert!(removed[center + 1] > 150 && removed[center] < 5);
        game.a_clear();
        let cleared = render(&game)?;
        assert_eq!(empty, cleared, "cleared slots must not retain old geometry");
        for _ in 0..40 {{ game.a_add(); }}
        assert_eq!(game.f_objects.len(), 80);
        assert_eq!(game.draw_counts(), [("Models", 2880, 1)]);
        let many = render(&game)?;
        assert!(many[center] > 150 && many[center + 1] < 5, "grown buffer must render instances");
        game.a_clear();
        assert_eq!(render(&game)?, empty, "shrinking the draw must hide all stale data");
"#,
        ),
    );
}

#[test]
#[ignore = "requires a native GPU, Cargo graphics toolchain and platform SDK"]
fn native_shapes_and_order_match_pixel3d() {
    use rune_runtime::apps::pixel3d::{
        self,
        raster::{Camera3D, Thing3D},
    };

    let models = r##"
@Model/sphere
palette = colors
unit = 0.25
shapes:
    {"type":"sphere","center":[0,0,2],"radius":2,"color":"r"}
@Model/cylinder
palette = colors
unit = 0.25
shapes:
    {"type":"cylinder","center":[0,0,2],"radius":2,"height":4,"color":"r"}
@Model/ramp
palette = colors
unit = 0.25
shapes:
    {"type":"ramp","from":[-2,-2,0],"size":[4,4,4],"color":"r"}
@Model/ordered
palette = colors
unit = 0.25
blocks:
    {"from":[-2,-2,0],"size":[4,4,4],"color":"g","order":5}
    {"from":[-2,-2,0],"size":[4,4,4],"color":"r","order":-5}
@Model/tolerance
palette = colors
unit = 0.25
shapes:
    {"type":"ramp","from":[-2,-2,0],"size":[4,4,4],"color":"r"}
    {"type":"ramp","from":[-1.999996,-2,0],"size":[4,4,4],"color":"g"}
"##;
    let original =
        r#"{"x":4,"y":0,"z":0,"model":"green","angle":0,"pitch":0,"scale":1,"visible":true}]"#;
    let expanded = format!(
        r#"{{"x":4,"y":0,"z":0,"model":"green","angle":0,"pitch":0,"scale":1,"visible":true}},{}]"#,
        ["sphere", "cylinder", "ramp", "ordered", "tolerance"]
            .iter()
            .map(|name| format!(r#"{{"x":2,"y":0,"z":0,"model":"{name}","angle":0,"pitch":0,"scale":1,"visible":false}}"#))
            .collect::<Vec<_>>().join(",")
    );
    let source = format!("{}\n{models}", SCENE.replace(original, &expanded));
    let doc = parse_rune(&source).unwrap();
    let assets = pixel3d::compile_assets(&doc).unwrap();
    let mut extra = String::from("game.f_objects.0.f_y = 0.0; game.f_objects.0.f_visible = false; game.f_objects.1.f_visible = false;\n");
    for (index, name) in ["sphere", "cylinder", "ramp", "ordered", "tolerance"]
        .iter()
        .enumerate()
    {
        let model = serde_json::from_value(assets["models"][*name].clone()).unwrap();
        let mut thing = Thing3D {
            x: 2.0,
            y: 0.0,
            sprite: String::new(),
            model: Some(name.to_string()),
            dissolve: None,
            z: Some(0.0),
            angle: Some(0.0),
            scale: Some(1.0),
            visible: Some(true),
        };
        let field = index + 2;
        let mut scenarios = vec![(0.0_f64, 0.0, 0.0, 0.0, 2.0), (12.0, 8.0, 30.0, 20.0, 2.0)];
        if *name == "sphere" || *name == "cylinder" {
            scenarios.push((0.0, 0.0, 0.0, 0.0, 0.0));
        }
        for (camera_angle, camera_pitch, object_angle, object_pitch, object_x) in scenarios {
            let camera = Camera3D {
                x: 0.0,
                y: 0.0,
                angle: camera_angle,
            };
            thing.angle = Some(object_angle);
            thing.x = object_x;
            let mut pixels = vec![0u32; 128 * 128];
            let mut depth = vec![f64::INFINITY; 128 * 128];
            pixel3d::model::render_model_oriented(
                &model,
                &thing,
                &camera,
                0.5,
                camera_pitch,
                object_pitch,
                [
                    camera_angle.to_radians().cos(),
                    camera_angle.to_radians().sin(),
                ],
                (33.0_f64.to_radians()).tan(),
                128,
                128,
                &mut pixels,
                &mut depth,
            );
            let mut checks = Vec::new();
            for y in (16..112).step_by(4) {
                for x in (16..112).step_by(4) {
                    let expected = pixels[y * 128 + x];
                    if (-1..=1).all(|dy| {
                        (-1..=1).all(|dx| {
                            (pixels[(y as isize + dy) as usize * 128 + (x as isize + dx) as usize]
                                != 0)
                                == (expected != 0)
                        })
                    }) {
                        checks.push((
                            y * 128 + x,
                            expected & 255,
                            (expected >> 8) & 255,
                            (expected >> 16) & 255,
                        ));
                    }
                }
            }
            assert!(checks.len() > 200);
            assert!(
                checks.iter().filter(|(_, r, g, b)| r + g + b > 0).count() > 30,
                "{name}"
            );
            extra.push_str(&format!(r#"
        game.f_player.f_angle = {camera_angle:?};
        game.f_player.f_pitch = {camera_pitch:?};
        game.f_objects.{field}.f_angle = {object_angle:?};
        game.f_objects.{field}.f_pitch = {object_pitch:?};
        game.f_objects.{field}.f_x = {object_x:?};
        game.f_objects.{field}.f_visible = true;
        let image = render(&game)?;
        for (index, red, green, blue) in {checks:?} {{
            let pixel = &image[index * 4..index * 4 + 3];
            assert!((pixel[0] as i32 - red as i32).abs() <= 3 && (pixel[1] as i32 - green as i32).abs() <= 3 && (pixel[2] as i32 - blue as i32).abs() <= 3,
                "{name} mismatch at {{index}}: {{pixel:?}} expected {{red}} {{green}} {{blue}}");
        }}
        game.f_objects.{field}.f_visible = false;
"#));
        }
    }
    extra.push_str(r#"
        game.f_player.f_angle = 0.0;
        game.f_player.f_pitch = 0.0;
        game.f_objects.5.f_angle = 0.0;
        game.f_objects.5.f_pitch = 0.0;
        game.f_objects.5.f_visible = true;
        game.f_objects.0.f_visible = true;
        let tied = render(&game)?;
        let center = (64 * 128 + 64) * 4;
        assert!(tied[center] > 150 && tied[center + 1] < 5, "earlier instance wins equal depth");
        game.f_objects.0.f_x = 3.0;
        let nearer = render(&game)?;
        assert!(nearer[center + 1] > 150 && nearer[center] < 5, "ordered instance must occlude a farther instance");
"#);
    capture_scenario(&source, &extra);
}

fn capture_scenario(source: &str, extra: &str) {
    capture_with_checks(source, extra, None);
}

fn capture_with_checks(source: &str, extra: &str, checks: Option<&str>) {
    let (logic, scene) = compile(source).unwrap();
    let doc = parse_rune(source).unwrap();
    let scene_section = doc
        .sections
        .iter()
        .find(|s| s.path == ["Scene", "demo"])
        .unwrap();
    let adapter = native_scene::compile(&doc, scene_section, &logic).unwrap();
    let config = serde_json::to_string(
        &graphics::compile_with_growable_buffers(&scene.shader, &["objects"]).unwrap(),
    )
    .unwrap();
    let workspace = tempfile::tempdir().unwrap();
    for (name, contents) in [
        (
            "Cargo.toml",
            include_str!("../runtime/vectormetal-graphics/Cargo.toml"),
        ),
        (
            "Cargo.lock",
            include_str!("../runtime/vectormetal-graphics/Cargo.lock"),
        ),
        (
            "config.rs",
            include_str!("../runtime/vectormetal-graphics/config.rs"),
        ),
        (
            "upload.rs",
            include_str!("../runtime/vectormetal-graphics/upload.rs"),
        ),
        ("lifecycle.rs", include_str!("../runtime/guppie/native.rs")),
        ("host.rs", include_str!("../runtime/guppie/host.rs")),
        (
            "graphics.rs",
            include_str!("../runtime/vectormetal-graphics/main.rs"),
        ),
        ("app.json", "{}"),
    ] {
        fs::write(workspace.path().join(name), contents).unwrap();
    }
    let program = format!(
        r#"
#[cfg(test)] #[path = "lifecycle.rs"] mod lifecycle;
#[cfg(test)] #[path = "host.rs"] mod host;
#[cfg(test)] #[path = "graphics.rs"] mod graphics;
#[cfg(test)]
mod test_3d {{
    use super::*;
    use host::Snapshot;
    {logic}
    {adapter}
    {bindings}
    #[test]
    fn capture_models() -> anyhow::Result<()> {{
        let config: graphics::config::Config = serde_json::from_str({config:?})?;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let (mut gpu, format) = pollster::block_on(graphics::Gpu::new(&instance, None, config))?;
        let mut game = State::default();
        let time = std::cell::Cell::new(0.0_f32);
        let capture = |gpu: &graphics::Gpu, draws: &[(&str, u32, u32)]| -> anyhow::Result<Vec<u8>> {{
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {{
                label: None, size: wgpu::Extent3d {{ width: 128, height: 128, depth_or_array_layers: 1 }},
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
                format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[],
            }});
            gpu.render_with_draw_counts(&texture.create_view(&Default::default()), graphics::Frame {{
                resolution: [128.0, 128.0], time: time.get(), delta: 0.0, pointer: [0.0; 2],
                pressed: 0, index: 0, scroll: 0.0, scroll_velocity: 0.0,
            }}, draws)?;
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {{
                label: None, size: 128 * 128 * 4, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
            }});
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo {{
                buffer: &buffer, layout: wgpu::TexelCopyBufferLayout {{ offset: 0, bytes_per_row: Some(512), rows_per_image: Some(128) }},
            }}, wgpu::Extent3d {{ width: 128, height: 128, depth_or_array_layers: 1 }});
            gpu.queue.submit([encoder.finish()]);
            let (tx, rx) = std::sync::mpsc::channel();
            buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {{ tx.send(result).unwrap(); }});
            gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
            rx.recv()??;
            Ok(buffer.slice(..).get_mapped_range().to_vec())
        }};
        let render = |game: &State, gpu: &mut graphics::Gpu| -> anyhow::Result<Vec<u8>> {{
            game.validate().map_err(anyhow::Error::msg)?;
            for (name, count) in game.storage_requirements() {{ gpu.grow_storage(name, count)?; }}
            game.upload(|name, offset, data| gpu.upload_storage(name, offset, data))?;
            capture(gpu, &game.draw_counts())
        }};
        let mut host = host::Host::start(State::default(), 60,
            [("KeyA".to_owned(), "left".to_owned())].into_iter().collect(), std::collections::BTreeMap::new()).unwrap();
        host.frame(std::time::Duration::ZERO, |name, offset, data| gpu.upload_storage(name, offset, data)).unwrap();
        let first = capture(&gpu, &host.render_requirements().1)?;
        host.frame(std::time::Duration::from_millis(17), |name, offset, data| gpu.upload_storage(name, offset, data)).unwrap();
        let second = capture(&gpu, &host.render_requirements().1)?;
        assert_ne!(first, second, "compiled scene lifecycle must update rendered model state");
        game.a_initialize();
        let before = render(&game)?;
        let center = (64 * 128 + 64) * 4;
        assert!(before[center] > 150 && before[center + 1] < 5, "near red model must occlude far green: {{:?}}", &before[center..center+4]);
        game.validate().map_err(anyhow::Error::msg)?;
        game.upload(|name, offset, data| {{
            if name == "objects" && offset == 0 {{
                let mut selected = data.to_vec();
                selected[28..32].copy_from_slice(&1.0_f32.to_ne_bytes());
                gpu.upload_storage(name, offset, &selected)
            }} else {{
                gpu.upload_storage(name, offset, data)
            }}
        }})?;
        let changed_model_id = capture(&gpu, &game.draw_counts())?;
        assert!(changed_model_id[center + 1] > 150 && changed_model_id[center] < 5,
            "GPU model selection must use the uploaded catalog ID");
        game.f_objects.0.f_visible = false;
        let hidden = render(&game)?;
        assert!(hidden[center + 1] > 150 && hidden[center] < 5, "hidden instance must reveal far model");
        let red_pixels = before.chunks_exact(4).filter(|pixel| pixel[0] > 150 && pixel[1] < 5).count();
        let green_pixels = hidden.chunks_exact(4).filter(|pixel| pixel[1] > 150 && pixel[0] < 5).count();
        assert!(red_pixels > green_pixels * 3, "near model should appear larger: {{red_pixels}} vs {{green_pixels}}");
        game.f_objects.0.f_visible = true;
        game.a_tick(&std::collections::BTreeMap::new());
        let moved = render(&game)?;
        assert!(moved[center + 1] > 150 && moved[center] < 5, "moving near instance must reveal far model: {{:?}}", &moved[center..center+4]);
        game.f_player.f_angle = 45.0;
        let diagonal = render(&game)?;
        assert!(diagonal[center] > 150 && diagonal[center + 1] < 5, "positive yaw must turn toward +y");
        game.f_objects.0.f_angle = 0.0;
        game.f_objects.0.f_pitch = 0.0;
        game.f_objects.0.f_scale = 1.0;
        game.f_objects.0.f_z = 0.0;
        let untransformed = render(&game)?;
        assert_ne!(diagonal, untransformed, "instance angle, pitch, scale and height must affect geometry");
        game.f_player.f_angle = 90.0;
        let turned = render(&game)?;
        assert!(turned[center] < 5 && turned[center + 1] < 5, "yaw must look along +y");
        game.f_player.f_angle = 0.0;
        game.f_player.f_pitch = 20.0;
        let pitched = render(&game)?;
        assert!(pitched[center + 1] < 5, "positive pitch must look above the far model");
        let bottom = (108 * 128 + 64) * 4;
        assert!(pitched[bottom + 1] > 150, "positive pitch moves level objects down");
        game.f_player.f_pitch = 0.0;
        game.f_player.f_height = 2.0;
        let raised = render(&game)?;
        assert!(raised[center + 1] < 5, "height is an absolute eye position");
        game.f_player.f_height = 0.5;
        game.f_player.f_y = 2.0;
        let translated_camera = render(&game)?;
        assert!(translated_camera[center + 1] < 5, "camera position must translate the view");
        game.f_player.f_y = 0.0;
        game.f_player.f_pitch = 86.0;
        assert!(game.validate().is_err());
        game.f_player.f_pitch = 0.0;
        game.f_objects.0.f_scale = -1.0;
        assert!(game.validate().is_err());
        game.f_objects.0.f_scale = 1e-300;
        assert!(game.validate().is_err());
        game.f_objects.0.f_scale = 1.0;
        game.f_objects.0.f_x = f64::NAN;
        assert!(game.validate().is_err());
        game.f_objects.0.f_x = 2.0;
        game.f_objects.0.f_model = "green".into();
        assert!(game.validate().is_err());
        game.f_objects.0.f_model = "red".into();
        {extra}
        Ok(())
    }}
}}
"#,
        logic = logic.source,
        adapter = adapter.source,
        bindings = scene.bindings
    );
    let program = if let Some(checks) = checks {
        let start = program
            .find("        let mut host = host::Host::start")
            .unwrap();
        let end = program.rfind("        Ok(())\n    }\n}").unwrap();
        format!("{}{checks}{}", &program[..start], &program[end..])
    } else {
        program
    };
    let program = program.replace("render(&game)?", "render(&game, &mut gpu)?");
    fs::write(
        workspace.path().join("main.rs"),
        format!(
            "{}\n{program}",
            include_str!("../runtime/vectormetal-graphics/main.rs")
        ),
    )
    .unwrap();
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/vectormetal-graphics");
    fs::create_dir_all(&cache).unwrap();
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(cache.join("build.lock"))
        .unwrap();
    lock.lock().unwrap();
    let output = std::process::Command::new("cargo")
        .args([
            "test",
            "--locked",
            "--release",
            "--quiet",
            "--manifest-path",
        ])
        .arg(workspace.path().join("Cargo.toml"))
        .arg("capture_models")
        .env("CARGO_TARGET_DIR", cache)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
