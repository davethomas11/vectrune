use rune_runtime::lambda_main::aws_lambda::{cold_start, handler::execution_event};
use rune_runtime::lambda_main::LambdaEvent;
use serde_json::json;

#[tokio::test]
async fn lambda_rejects_background_jobs_instead_of_ignoring_them() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app.rune");
    std::fs::write(
        &file,
        "@App\ntype = REST\n@BackgroundJob/example\nmode = once\nrun:\n    log \"never\"\n",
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
        .contains("@BackgroundJob is not supported in Lambda"));
}
