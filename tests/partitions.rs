use axum::body::Body;
use axum::http::{Request, StatusCode};
use rune_runtime::partitions::{compile_partial, export_partials, extract_partitions};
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

    let doc = load_rune_document_from_path(&root).expect("root load should not read partition file");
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
    let eldoria_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples/games/eldoria/eldoria.rune");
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

    // Static export writes hive.json to the partials directory.
    let out_dir = tempfile::tempdir().unwrap();
    let count = export_partials(&doc, out_dir.path(), None).expect("export partials");
    assert_eq!(count, 1);
    let hive_json = out_dir.path().join("hive.json");
    assert!(hive_json.exists(), "expected hive.json to be written");
    let parsed: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&hive_json).unwrap()).unwrap();
    assert_eq!(parsed["name"], "hive");
    assert!(parsed["sprites"]["bee_lion_sentry"].is_object());
}

#[tokio::test]
async fn sprite2d_router_serves_hive_partial_lazily_on_demand() {
    let eldoria_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples/games/eldoria/eldoria.rune");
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
