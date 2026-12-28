//! Lambda entrypoint for Vectrune
//! Handles AWS Lambda events and invokes the Vectrune runtime via the
//! AWS Lambda Runtime HTTP API (`AWS_LAMBDA_RUNTIME_API`).

use serde_json::{json, Value};
use std::future::Future;

pub mod aws_lambda;
use aws_lambda::cold_start;
use aws_lambda::handler::execution_event;

pub type Error = Box<dyn std::error::Error + Send + Sync>;

#[derive(Debug, Default, Clone)]
pub struct LambdaContext {
    #[allow(dead_code)]
    pub request_id: String,
}

#[derive(Debug, Clone)]
pub struct LambdaEvent<T> {
    pub payload: T,
    pub context: LambdaContext,
}

impl<T> LambdaEvent<T> {
    pub fn new(payload: T, context: LambdaContext) -> Self {
        Self { payload, context }
    }

    pub fn into_parts(self) -> (T, LambdaContext) {
        (self.payload, self.context)
    }
}

pub async fn invoke_once<F, Fut>(
    client: &reqwest::Client,
    runtime_api: &str,
    handler: F,
) -> Result<(), Error>
where
    F: Fn(LambdaEvent<Value>) -> Fut,
    Fut: Future<Output = Result<Value, Error>>,
{
    let next_url = format!("http://{runtime_api}/2018-06-01/runtime/invocation/next");
    let resp = client.get(&next_url).send().await?;
    let request_id = resp
        .headers()
        .get("lambda-runtime-aws-request-id")
        .and_then(|v| v.to_str().ok())
        .ok_or("Missing Lambda-Runtime-Aws-Request-Id header")?
        .to_string();
    let payload: Value = resp.json().await?;
    let event = LambdaEvent::new(
        payload,
        LambdaContext {
            request_id: request_id.clone(),
        },
    );

    match handler(event).await {
        Ok(output) => {
            let response_url =
                format!("http://{runtime_api}/2018-06-01/runtime/invocation/{request_id}/response");
            client
                .post(&response_url)
                .json(&output)
                .send()
                .await?
                .error_for_status()?;
        }
        Err(err) => {
            let error_url =
                format!("http://{runtime_api}/2018-06-01/runtime/invocation/{request_id}/error");
            let body = json!({
                "errorMessage": err.to_string(),
                "errorType": "VectruneError"
            });
            let _ = client
                .post(&error_url)
                .header("Lambda-Runtime-Function-Error-Type", "Unhandled")
                .json(&body)
                .send()
                .await;
        }
    }
    Ok(())
}

pub async fn launch() -> Result<(), Error> {
    let rune_path = std::env::var("RUNE_FILE").unwrap_or_else(|_| "rune/app.rune".to_string());
    cold_start(&rune_path).await;
    let runtime_api = std::env::var("AWS_LAMBDA_RUNTIME_API")
        .map_err(|_| "AWS_LAMBDA_RUNTIME_API environment variable is not set")?;
    let client = reqwest::Client::builder().no_proxy().build()?;
    loop {
        invoke_once(&client, &runtime_api, execution_event).await?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        extract::{Path, State},
        http::{HeaderMap, StatusCode},
        routing::{get, post},
        Json, Router,
    };
    use std::sync::{Arc, Mutex};

    #[tokio::test]
    async fn runtime_api_roundtrip_posts_response() {
        let recorded: Arc<Mutex<Option<(String, Value)>>> = Arc::new(Mutex::new(None));
        let recorded_state = Arc::clone(&recorded);

        let app = Router::new()
            .route(
                "/2018-06-01/runtime/invocation/next",
                get(|| async {
                    let mut headers = HeaderMap::new();
                    headers.insert("Lambda-Runtime-Aws-Request-Id", "req-123".parse().unwrap());
                    (headers, Json(json!({ "httpMethod": "GET", "path": "/ping" })))
                }),
            )
            .route(
                "/2018-06-01/runtime/invocation/{id}/response",
                post(
                    |State(store): State<Arc<Mutex<Option<(String, Value)>>>>,
                     Path(id): Path<String>,
                     Json(body): Json<Value>| async move {
                        *store.lock().unwrap() = Some((id, body));
                        StatusCode::ACCEPTED
                    },
                ),
            )
            .with_state(recorded_state);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        invoke_once(&client, &addr.to_string(), |ev| async move {
            let (payload, ctx) = ev.into_parts();
            Ok(json!({ "ok": true, "id": ctx.request_id, "path": payload["path"] }))
        })
        .await
        .unwrap();

        server.abort();
        let got = recorded.lock().unwrap().clone().expect("response posted");
        assert_eq!(got.0, "req-123");
        assert_eq!(got.1, json!({ "ok": true, "id": "req-123", "path": "/ping" }));
    }
}
