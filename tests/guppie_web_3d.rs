use rune_runtime::{
    apps::guppie::{interpreter::Interpreter, native_3d},
    rune_parser::load_rune_document_from_path,
};
use std::{collections::BTreeMap, path::Path, process::{Command, Stdio}};

#[test]
fn browser_encoder_matches_native_scene_snapshots() {
    for (source, logic_name, scene_name, size) in [
        ("examples/games/guppie/starfall/starfall.rune", "relay", "relay", [864.0, 540.0]),
        ("examples/games/guppie/model_gallery/gallery.rune", "gallery", "gallery", [960.0, 540.0]),
        ("examples/games/guppie/neon_circuit/neon_circuit.rune", "neon_circuit", "neon_circuit_guppie", [960.0, 540.0]),
    ] {
        let doc = load_rune_document_from_path(Path::new(source)).unwrap();
        let (mut game, metadata) = Interpreter::new(&doc, logic_name).unwrap();
        let scene = doc.sections.iter().find(|s| s.path == ["Scene", scene_name]).unwrap();
        let plan = native_3d::compile(&doc, scene, &metadata, size).unwrap().plan;
        game.invoke("initialize", &[]).unwrap();
        // Compare complete native and web GPU uploads, including lights and terrain.
        let steps = match logic_name {
            "relay" => 7,
            "neon_circuit" => 14, // title, selector and all twelve stages
            _ => 1,
        };
        for step in 0..steps {
            match (logic_name, step) {
                ("relay", 1..) => game.invoke("next", &[]).unwrap(),
                ("neon_circuit", 1) => game.invoke("advance", &[]).unwrap(),
                ("neon_circuit", 2..) => game.invoke("load_stage", &[serde_json::json!(step - 2)]).unwrap(),
                _ => {}
            }
            let writes = plan.encode(game.state()).unwrap();
            let mut expected = BTreeMap::<String, Vec<u8>>::new();
            for (name, offset, bytes) in writes {
                let buffer = expected.entry(name).or_default();
                let offset = offset as usize;
                buffer.resize(buffer.len().max(offset + bytes.len()), 0);
                buffer[offset..offset + bytes.len()].copy_from_slice(&bytes);
            }
            expected.entry("objects".into()).or_default();
            let program = format!(r#"
function stateValue(state, path) {{
  for (const part of path.replace(/\[(\d+)\]/g, '.$1').split('.')) {{
    if (state == null || !(part in Object(state))) throw Error(`Missing ${{path}}`);
    state = state[part];
  }}
  return state;
}}
{}
const data = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const encoded = encodeScene3d(data.state, data.plan);
const buffers = Object.fromEntries(encoded.writes.map(([name, value]) => [name, [...new Uint8Array(value.buffer, value.byteOffset, value.byteLength)]]));
console.log(JSON.stringify(buffers));
"#, include_str!("../runtime/guppie/web-3d.js"));
            let mut child = Command::new("node").args(["-e", &program]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            serde_json::to_writer(child.stdin.take().unwrap(), &serde_json::json!({"state":game.state(), "plan":plan})).unwrap();
            let output = child.wait_with_output().unwrap();
            assert!(output.status.success(), "{source} step {step}: {}", String::from_utf8_lossy(&output.stderr));
            let actual: BTreeMap<String, Vec<u8>> = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(actual, expected, "{source} step {step}");
        }
    }
}
