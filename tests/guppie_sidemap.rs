use rune_runtime::apps::guppie::{
    native_sidemaps,
    sidemap::{side_level, side_level_named, SideLevelOptions, SideMap},
};
use serde_json::{json, Value};
use std::path::Path;

fn fixture() -> (SideMap, SideMap) {
    let input: Value = serde_json::from_str(include_str!("fixtures/guppie_sidemap.json")).unwrap();
    (
        serde_json::from_value(input["foreground"].clone()).unwrap(),
        serde_json::from_value(input["background"].clone()).unwrap(),
    )
}

fn assert_json(actual: &Value, expected: &Value) {
    match (actual, expected) {
        (Value::Number(a), Value::Number(b)) => assert_eq!(a.as_f64(), b.as_f64()),
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len());
            for (a, b) in a.iter().zip(b) {
                assert_json(a, b);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(a.len(), b.len(), "{actual} != {expected}");
            for (key, value) in a {
                assert_json(value, &b[key]);
            }
        }
        _ => assert_eq!(actual, expected),
    }
}

#[test]
fn native_level_matches_web_fixture() {
    let (fg, bg) = fixture();
    let level = side_level("fg", &fg, Some(&bg), &SideLevelOptions::default()).unwrap();
    let chunks: serde_json::Map<String, Value> = level
        .world
        .chunks()
        .map(|(id, cells)| {
            (
                id.to_string(),
                Value::Array(
                    cells
                        .iter()
                        .enumerate()
                        .filter_map(|(index, block)| (*block != 0).then(|| json!([index, block])))
                        .collect(),
                ),
            )
        })
        .collect();
    let spawn = level.spawn;
    let actual = json!({
        "width":level.width,"height":level.height,"plane_y":level.plane_y,
        "spawn":{"x":spawn.x,"y":spawn.y,"z":spawn.z,"angle":spawn.angle,"pitch":spawn.pitch,"vz":spawn.vz},
        "scenery":level.scenery,"entities":level.entities,"barriers":level.barriers,
        "hazards":level.hazards,"ladders":level.ladders,"boss_doors":level.boss_doors,
        "checkpoints":level.checkpoints,"pickups":level.pickups,"boss":level.boss,"chunks":chunks,
    });
    let expected: Value =
        serde_json::from_str(include_str!("fixtures/guppie_sidemap_expected.json")).unwrap();
    assert_json(&actual, &expected);
}

#[test]
fn host_record_remains_shared_after_level_is_dropped() {
    let (fg, bg) = fixture();
    let level = side_level("fg", &fg, Some(&bg), &SideLevelOptions::default()).unwrap();
    let record = level.boss.as_ref().unwrap().clone();
    let alias = record.clone();
    alias.set("new_field", json!(12)).unwrap();
    assert_eq!(
        level.boss.as_ref().unwrap().get("new_field"),
        Some(json!(12))
    );
    drop(level);
    record.set("new_field", json!(13)).unwrap();
    assert_eq!(alias.get("new_field"), Some(json!(13)));
}

#[test]
fn invalid_maps_and_terrain_report_errors() {
    let (mut fg, bg) = fixture();
    fg.rows[0].pop();
    assert!(side_level("fg", &fg, Some(&bg), &SideLevelOptions::default()).is_err());
    let (mut fg, bg) = fixture();
    fg.legend.get_mut("#").unwrap().center_voxel = Some(99.0);
    assert!(
        side_level("fg", &fg, Some(&bg), &SideLevelOptions::default())
            .unwrap_err()
            .contains("center_voxel")
    );
    let (mut fg, bg) = fixture();
    fg.legend.get_mut("#").unwrap().depth = Some([5.0, 1.0]);
    assert!(
        side_level("fg", &fg, Some(&bg), &SideLevelOptions::default())
            .unwrap_err()
            .contains("center_voxel")
    );
    let (fg, bg) = fixture();
    assert!(side_level(
        "fg",
        &fg,
        Some(&bg),
        &SideLevelOptions {
            depth_y: Some(2.0),
            ..Default::default()
        }
    )
    .is_err());
    assert!(side_level(
        "fg",
        &fg,
        Some(&bg),
        &SideLevelOptions {
            materials: Some(vec![]),
            ..Default::default()
        }
    )
    .is_err());
    let (mut fg, bg) = fixture();
    fg.legend.get_mut("P").unwrap().y = Some(f64::NAN);
    assert!(
        side_level("fg", &fg, Some(&bg), &SideLevelOptions::default())
            .unwrap_err()
            .contains("finite")
    );
}

#[test]
fn options_override_map_defaults() {
    let (fg, _) = fixture();
    let level = side_level(
        "fg",
        &fg,
        None,
        &SideLevelOptions {
            plane_y: Some(6.0),
            depth_y: Some(12.0),
            margin_z: Some(8.0),
            materials: Some(vec!["a".into(), "b".into(), "c".into(), "d".into()]),
        },
    )
    .unwrap();
    assert_eq!(level.world.dimensions(), [9, 12, 10]);
    assert_eq!(level.world.materials(), &["a", "b", "c", "d"]);
    assert_eq!(level.spawn.y, 6.0);
    assert_eq!(level.ladders[0]["y"], 6.0);
}

#[test]
fn named_maps_report_missing_and_malformed_declarations() {
    use rune_runtime::rune_parser::parse_rune;
    let doc = parse_rune("@SideMap/maps/first\nmaterials = [\"stone\"]\nlegend = {\"#\":{\"voxel\":1}}\ngrid:\n    \"##\"\n").unwrap();
    let maps = native_sidemaps::compile(&doc).unwrap();
    assert_eq!(maps.len(), 1);
    assert!(side_level_named(&maps, "", None, &SideLevelOptions::default()).is_err());
    assert!(
        side_level_named(&maps, "missing", None, &SideLevelOptions::default())
            .unwrap_err()
            .contains("Unknown @SideMap/missing")
    );
    assert!(side_level_named(
        &maps,
        "maps/first",
        Some("missing"),
        &SideLevelOptions::default()
    )
    .unwrap_err()
    .contains("Unknown @SideMap/missing"));
    let level =
        side_level_named(&maps, "maps/first", Some(""), &SideLevelOptions::default()).unwrap();
    assert_eq!(level.world.get(0., 5., 0.).unwrap(), 1);
    let malformed =
        parse_rune("@SideMap/bad\nlegend = {\"#\":{\"voxel\":\"solid\"}}\ngrid:\n    \"#\"\n")
            .unwrap();
    assert!(native_sidemaps::compile(&malformed).is_err());
    let duplicate = parse_rune(
        "@SideMap/a\nlegend = {}\ngrid:\n    \".\"\n@SideMap/a\nlegend = {}\ngrid:\n    \".\"\n",
    )
    .unwrap();
    assert!(native_sidemaps::compile(&duplicate)
        .unwrap_err()
        .to_string()
        .contains("duplicate @SideMap/a"));
}

#[test]
fn end_of_row_does_not_process_a_nul_legend_entry() {
    let (mut fg, _) = fixture();
    fg.legend.insert(
        "\0".into(),
        serde_json::from_value(json!({
            "spawn": true, "model": "unexpected", "entity": "ghost"
        }))
        .unwrap(),
    );
    let with_nul = side_level("fg", &fg, None, &SideLevelOptions::default()).unwrap();
    fg.legend.remove("\0");
    let without_nul = side_level("fg", &fg, None, &SideLevelOptions::default()).unwrap();
    assert_eq!(with_nul.entities, without_nul.entities);
    assert_eq!(with_nul.spawn.x, without_nul.spawn.x);
    assert_eq!(with_nul.spawn.z, without_nul.spawn.z);
}

#[test]
fn all_neon_circuit_side_maps_construct_from_real_sections() {
    use rune_runtime::rune_parser::load_rune_document_from_path;
    let expected: Value =
        serde_json::from_str(include_str!("fixtures/guppie_neon_sidemap_metrics.json")).unwrap();
    for (number, name) in [
        "volt", "cryo", "mag", "pyro", "phase", "saw", "storm", "glacier", "ghost", "hydra",
        "prism", "omega",
    ]
    .into_iter()
    .enumerate()
    {
        let path = format!(
            "examples/games/pixel-3d/neon_circuit/levels/{:02}_{name}.rune",
            number + 1
        );
        let doc = load_rune_document_from_path(Path::new(&path)).unwrap();
        let maps = native_sidemaps::compile(&doc).unwrap();
        let fg = format!("lvl_{:02}_fg", number + 1);
        let bg = format!("lvl_{:02}_bg", number + 1);
        let foreground = &maps[&fg];
        let level = side_level_named(
            &maps,
            &fg,
            Some(&bg),
            &SideLevelOptions {
                margin_z: Some(24.0),
                ..Default::default()
            },
        )
        .unwrap_or_else(|error| panic!("{path}: {error}"));
        assert_eq!(
            level.world.dimensions(),
            [
                foreground.width,
                foreground.depth_y.unwrap_or(20.0) as usize,
                foreground.height + 24
            ]
        );
        let mut totals = vec![0; level.world.materials().len() + 1];
        for (_, cells) in level.world.chunks() {
            for block in cells {
                if *block > 0 {
                    totals[*block as usize] += 1;
                }
            }
        }
        let boss = level.boss.as_ref().unwrap();
        let actual = json!({
            "counts":[level.scenery.len(),level.entities.len(),level.barriers.len(),level.hazards.len(),
                level.ladders.len(),level.boss_doors.len(),level.checkpoints.len(),level.pickups.len()],
            "chunks":level.world.resident_chunks(),"totals":totals,"spawn_z":level.spawn.z,
            "boss":boss.get("model"),"hp":boss.get("hp")
        });
        assert_json(&actual, &expected[format!("{:02}", number + 1)]);
    }
}
