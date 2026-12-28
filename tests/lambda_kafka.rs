#![cfg(not(target_arch = "wasm32"))]

#[path = "support/native_package.rs"]
mod native_package;

use rune_runtime::lambda_main::aws_lambda::{cold_start, handler::execution_event};
use rune_runtime::lambda_main::LambdaEvent;
use serde_json::json;

#[tokio::test]
async fn lambda_rejects_kafka_instead_of_ignoring_it() {
    let dir = tempfile::tempdir().unwrap();
    let _package = native_package::install(dir.path(), "kafka", native_package::KAFKA);
    let file = dir.path().join("app.rune");
    std::fs::write(
        &file,
        "import \"pkg:kafka\"\n@App\ntype = REST\nport = 0\n@Kafka/orders\nsecurity = plaintext\n",
    )
    .unwrap();
    cold_start(file.to_str().unwrap()).await;
    let response = execution_event(LambdaEvent::new(json!({}), Default::default()))
        .await
        .unwrap();
    assert_eq!(response["statusCode"], 500);
    assert!(response["body"]
        .as_str()
        .unwrap()
        .contains("Native packages are not supported in Lambda"));
}
