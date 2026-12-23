use axum::body::Body;
use axum::http::{header::CONTENT_TYPE, Request, StatusCode};
use rune_runtime::partitions::{
    compile_partial, export_partials, extract_partials, extract_partitions,
    partitions_manifest_json, PartialKind,
};
use rune_runtime::rune_parser::load_rune_document_from_path;
use std::path::Path;
use tower::ServiceExt;

#[test]
fn root_load_does_not_read_partition_files_from_disk() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("app.rune");
    // Reference a partition file that does NOT exist on disk yet.
    // Loading the root document must succeed because partitions stay on disk until needed.
    std::fs::write(
        &root,
        r#"#!RUNE
@App
name = Lazy Partition Demo
type = sprite2d
scene = main

@Partition/chapter_one
source = "missing_until_needed.rune"
label = "Chapter One"
"#,
    )
    .unwrap();

    let doc =
        load_rune_document_from_path(&root).expect("root load should not read partition file");
    let parts = extract_partitions(&doc).expect("extract partition manifest");
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].name, "chapter_one");
    assert_eq!(parts[0].label, "Chapter One");
    assert_eq!(parts[0].url, "/partials/chapter_one.json");
    assert!(!parts[0].preload);

    // Requesting compilation before the file exists fails on demand.
    assert!(compile_partial(&doc, "chapter_one", None).is_err());
}

#[test]
fn compiles_and_exports_eldoria_hive_partial_json() {
    let eldoria_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/games/sprite2d/eldoria/eldoria.rune");
    let doc = load_rune_document_from_path(&eldoria_path).expect("load eldoria.rune");

    // Verify Hive sprites were NOT eagerly merged into the root document.
    assert!(
        !doc.sections
            .iter()
            .any(|s| s.path == ["Sprite", "bee_lion_sentry"]),
        "Hive partition sprites must not be eagerly loaded into the root document"
    );

    let partial = compile_partial(&doc, "hive", Some("eldoria")).expect("compile hive partial");
    assert_eq!(partial["name"], "hive");
    assert_eq!(partial["label"], "Chapter 1: The Hive");
    assert!(partial["sprites"]["hive_threshold"].is_object());
    assert!(partial["sprites"]["bee_lion_sentry"].is_object());
    assert!(partial["actions"]["on_hive_loaded"].is_object());
    assert!(partial["actions"]["leave_hive_to_glen"].is_object());
    assert!(partial["music"]["eldoria_hive"].is_object());
    assert!(partial["sounds"]["eldoria_hive_hum"].is_object());

    // Static export writes hive.json plus the 7 lazy cutscene PNGs to the partials directory.
    let out_dir = tempfile::tempdir().unwrap();
    let count = export_partials(&doc, out_dir.path(), None).expect("export partials");
    assert_eq!(count, 8);
    let hive_json = out_dir.path().join("hive.json");
    assert!(hive_json.exists(), "expected hive.json to be written");
    for png in [
        "TowerEscape.png",
        "MaraFerryParting.png",
        "SunskipPlay.png",
        "ElaraForestClearing.png",
        "PyropeRowanFire.png",
        "StarheartRelease.png",
        "CompanyByTheHearth.png",
    ] {
        assert!(
            out_dir.path().join(png).exists(),
            "expected {png} to be exported"
        );
    }
    let parsed: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&hive_json).unwrap()).unwrap();
    assert_eq!(parsed["name"], "hive");
    assert!(parsed["sprites"]["bee_lion_sentry"].is_object());
}

#[tokio::test]
async fn sprite2d_router_serves_hive_partial_lazily_on_demand() {
    let eldoria_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/games/sprite2d/eldoria/eldoria.rune");
    let doc = load_rune_document_from_path(&eldoria_path).expect("load eldoria.rune");
    let router = rune_runtime::apps::sprite2d::router(&doc).await;

    let response = router
        .oneshot(
            Request::builder()
                .uri("/partials/hive.json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 10 * 1024 * 1024)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["name"], "hive");
    assert!(body["sprites"]["hive_hex_cluster"].is_object());
    assert!(body["actions"]["hive_interact"].is_object());
}

fn write_test_png(path: &Path, width: u32, height: u32) {
    let img = image::RgbaImage::from_pixel(width, height, image::Rgba([240, 120, 40, 255]));
    img.save(path).unwrap();
}

#[tokio::test]
async fn partial_lazy_image_loader_defers_pngs_serves_raw_and_exports() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("scene_demo.rune");
    let scenes_dir = dir.path().join("scenes");
    std::fs::create_dir_all(&scenes_dir).unwrap();

    // Note: fire_a.png and fire_b.png do NOT exist yet during initial compile_assets!
    // Root compilation must succeed without reading or base64-inlining them.
    std::fs::write(
        &root,
        r#"#!RUNE
@App
name = Lazy Cutscene Demo
type = sprite2d
scene = main
resolution = [960, 540]

@Scene/main
logic = main
layers = [{"type": "sprites", "state": "scenery"}]

@Logic/main
state:
    scenery = []
action start:
    scenery = []
action tick:
    scenery = scenery

@Sprite/eager_icon
size = [16, 16]
shapes:
    rect 0 0 16 16 fill=#ffffff

@Partial/PyropeRowanFire
control = friends_fire
type = lazy_image_loader
label = "By the Fire"
preload = true

@Partial/CampfireLayers
control = [fire_bg, fire_embers]
type = lazy_image_loader

@Sprite/friends_fire
type = png
src = "scenes/friends_fire.png"
origin = [0, 0]

@Sprite/fire_bg
type = png
src = "scenes/fire_bg.png"
origin = [0, 0]

@Sprite/fire_embers
type = png
src = "scenes/fire_embers.png"
"#,
    )
    .unwrap();

    let doc = load_rune_document_from_path(&root).expect("load root doc");
    let partials = extract_partials(&doc).expect("extract partials");
    assert_eq!(partials.len(), 2);
    assert_eq!(partials[0].name, "PyropeRowanFire");
    assert_eq!(partials[0].kind, PartialKind::LazyImageLoader);
    assert!(partials[0].preload);
    assert_eq!(partials[0].url, "/partials/PyropeRowanFire.png");
    assert_eq!(partials[1].name, "CampfireLayers");
    assert_eq!(partials[1].images.len(), 2);
    assert_eq!(
        partials[1].images[0].url,
        "/partials/CampfireLayers/fire_bg.png"
    );
    assert_eq!(
        partials[1].images[1].url,
        "/partials/CampfireLayers/fire_embers.png"
    );

    // Eager compile_assets must NOT include controlled sprites or read missing PNGs from disk.
    let eager_assets =
        rune_runtime::apps::sprite2d::assets::compile_assets(&doc).expect("compile eager assets");
    assert!(eager_assets["sprites"]["eager_icon"].is_object());
    assert!(eager_assets["sprites"].get("friends_fire").is_none());
    assert!(eager_assets["sprites"].get("fire_bg").is_none());
    assert!(eager_assets["sprites"].get("fire_embers").is_none());

    // Manifest includes both partials with their lazy_image_loader descriptors.
    let manifest = partitions_manifest_json(&doc).expect("manifest");
    assert_eq!(manifest["PyropeRowanFire"]["kind"], "lazy_image_loader");
    assert_eq!(manifest["PyropeRowanFire"]["preload"], true);
    assert_eq!(
        manifest["PyropeRowanFire"]["assets"][0]["url"],
        "/partials/PyropeRowanFire.png"
    );
    assert_eq!(
        manifest["CampfireLayers"]["assets"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    // Loading before PNGs exist on disk fails on demand.
    assert!(compile_partial(&doc, "PyropeRowanFire", None).is_err());

    // Now write the actual PNGs to disk.
    write_test_png(&scenes_dir.join("friends_fire.png"), 64, 36);
    write_test_png(&scenes_dir.join("fire_bg.png"), 32, 18);
    write_test_png(&scenes_dir.join("fire_embers.png"), 16, 16);

    // On-demand host compile_partial returns dimensions and URL without base64 bloat.
    let compiled = compile_partial(&doc, "PyropeRowanFire", None).expect("compile lazy image");
    assert_eq!(compiled["sprites"]["friends_fire"]["width"], 64);
    assert_eq!(compiled["sprites"]["friends_fire"]["height"], 36);
    assert_eq!(
        compiled["sprites"]["friends_fire"]["origin"],
        serde_json::json!([0.0, 0.0])
    );
    assert_eq!(
        compiled["sprites"]["friends_fire"]["url"],
        "/partials/PyropeRowanFire.png"
    );
    assert!(compiled["sprites"]["friends_fire"].get("dataUri").is_none());

    // Dev server router serves raw binary PNG on demand with image/png Content-Type.
    let router = rune_runtime::apps::sprite2d::router(&doc).await;
    let res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/partials/PyropeRowanFire.png")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers().get(CONTENT_TYPE).unwrap(), "image/png");
    let png_bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    assert_eq!(&png_bytes[..8], b"\x89PNG\r\n\x1a\n");

    let res2 = router
        .oneshot(
            Request::builder()
                .uri("/partials/CampfireLayers/fire_embers.png")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res2.status(), StatusCode::OK);
    assert_eq!(res2.headers().get(CONTENT_TYPE).unwrap(), "image/png");

    // Static export copies raw PNGs into --partials-dir.
    let out_dir = tempfile::tempdir().unwrap();
    let count = export_partials(&doc, out_dir.path(), None).expect("export partials");
    assert_eq!(count, 3);
    assert!(out_dir.path().join("PyropeRowanFire.png").exists());
    assert!(out_dir.path().join("CampfireLayers/fire_bg.png").exists());
    assert!(out_dir
        .path()
        .join("CampfireLayers/fire_embers.png")
        .exists());
}
