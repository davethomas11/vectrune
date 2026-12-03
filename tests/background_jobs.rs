#[path = "support/ports.rs"]
mod ports;

use std::{
    fs,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::Duration,
};

struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn port() -> u16 {
    ports::next_free_port()
}

fn app(kind: &str, port: u16, job: &str) -> String {
    let routes = if kind == "REST" {
        "@Route/GET /health\nrun:\n    respond 200 \"ok\"\n"
    } else {
        ""
    };
    format!("@App\ntype = {kind}\nhost = 127.0.0.1\nport = {port}\n{routes}\n{job}\n")
}

fn spawn(path: &Path, log: &Path, args: &[&str]) -> Running {
    let file = fs::File::create(log).unwrap();
    Running(
        Command::new(assert_cmd::cargo::cargo_bin!("vectrune"))
            .arg(path)
            .args(args)
            .stdout(Stdio::from(file.try_clone().unwrap()))
            .stderr(Stdio::from(file))
            .spawn()
            .unwrap(),
    )
}

async fn wait_for_log(child: &mut Running, path: &Path, text: &str, count: usize) {
    for _ in 0..150 {
        let output = fs::read_to_string(path).unwrap_or_default();
        if output.matches(text).count() >= count {
            return;
        }
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "process stopped: {output}"
        );
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    panic!(
        "missing log {text}: {}",
        fs::read_to_string(path).unwrap_or_default()
    );
}

#[cfg(unix)]
async fn stop(child: &mut Running) {
    assert!(Command::new("kill")
        .args(["-INT", &child.0.id().to_string()])
        .status()
        .unwrap()
        .success());
    for _ in 0..100 {
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(status.success(), "exit status {status}");
            return;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    panic!("Ctrl-C did not stop server");
}

#[tokio::test]
async fn rest_jobs_run_once_and_at_interval_with_watch_restart() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app.rune");
    let log = dir.path().join("server.log");
    let port = port();
    let job = "@BackgroundJob/once\nmode = once\nrun:\n    log \"unique-once-marker\"\n@BackgroundJob/periodic\nmode = interval\ninterval_ms = 50\nrun:\n    log \"unique-periodic-marker\"";
    fs::write(&file, app("REST", port, job)).unwrap();
    let mut child = spawn(&file, &log, &["--watch", "--log-level", "info"]);
    wait_for_log(&mut child, &log, "unique-once-marker", 1).await;
    wait_for_log(&mut child, &log, "unique-periodic-marker", 2).await;
    assert_eq!(
        reqwest::get(format!("http://127.0.0.1:{port}/health"))
            .await
            .unwrap()
            .status(),
        200
    );
    fs::write(
        &file,
        app(
            "REST",
            port,
            &job.replace("unique-once-marker", "unique-restarted-marker"),
        ),
    )
    .unwrap();
    wait_for_log(&mut child, &log, "unique-restarted-marker", 1).await;
    #[cfg(unix)]
    stop(&mut child).await;
}

#[tokio::test]
async fn graphql_job_runs_after_router_initialization() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app.rune");
    let log = dir.path().join("server.log");
    let port = port();
    fs::write(
        &file,
        app(
            "GraphQL",
            port,
            "@BackgroundJob/init\nmode = once\nrun:\n    log \"graphql-job-marker\"",
        ),
    )
    .unwrap();
    let mut child = spawn(&file, &log, &["--log-level", "info"]);
    wait_for_log(&mut child, &log, "graphql-job-marker", 1).await;
    let response: serde_json::Value = reqwest::Client::new()
        .post(format!("http://127.0.0.1:{port}/graphql"))
        .json(&serde_json::json!({"query":"{ health }"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(response.get("errors").is_none(), "{response}");
    #[cfg(unix)]
    stop(&mut child).await;
}

#[tokio::test]
async fn failures_stop_server_by_default_or_disable_job_when_continuing() {
    for (policy, should_exit) in [("", true), ("on_failure = continue\n", false)] {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("app.rune");
        let log = dir.path().join("server.log");
        let port = port();
        let job = format!("@BackgroundJob/broken\nmode = interval\ninterval_ms = 10\n{policy}run:\n    value = parse-json missing");
        fs::write(&file, app("REST", port, &job)).unwrap();
        let mut child = spawn(&file, &log, &["--log-level", "info"]);
        if should_exit {
            let mut status = None;
            for _ in 0..100 {
                if let Some(exit) = child.0.try_wait().unwrap() {
                    status = Some(exit);
                    break;
                }
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
            assert!(!status.expect("job did not stop service").success());
            assert!(fs::read_to_string(&log).unwrap().contains("background job"));
            assert!(TcpListener::bind(("127.0.0.1", port)).is_ok());
        } else {
            wait_for_log(&mut child, &log, "failed and was stopped", 1).await;
            assert_eq!(
                reqwest::get(format!("http://127.0.0.1:{port}/health"))
                    .await
                    .unwrap()
                    .status(),
                200
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert_eq!(
                fs::read_to_string(&log)
                    .unwrap()
                    .matches("failed and was stopped")
                    .count(),
                1
            );
            #[cfg(unix)]
            stop(&mut child).await;
        }
    }
}

#[test]
fn invalid_jobs_fail_before_running_any_steps() {
    for job in [
        "@BackgroundJob/bad\nrun:\n    log \"must-not-run\"",
        "@BackgroundJob/bad\nmode = interval\ninterval_ms = 0\nrun:\n    log \"must-not-run\"",
        "@BackgroundJob/bad\nmode = interval\ninterval_ms = 2.5\nrun:\n    log \"must-not-run\"",
        "@BackgroundJob/bad\nmode = once\ninterval_ms = 2\nrun:\n    log \"must-not-run\"",
        "@BackgroundJob/bad\nmode = once\non_failure = ignore\nrun:\n    log \"must-not-run\"",
        "@BackgroundJob/bad\nmode = once\nrun:\n    log \"must-not-run\"\n    unknown",
        "@Values\n___last_exec_result___ = protected\n@BackgroundJob/bad\nmode = once\nrun:\n    log \"must-not-run\"\n    parse-json",
        "@Values\n___last_exec_result___ = protected\n@BackgroundJob/bad\nmode = once\nrun:\n    log \"must-not-run\"",
        "@BackgroundJob/bad\nmode = once\nrun:\n    log \"must-not-run\"\n    value = to-string",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("app.rune");
        fs::write(&file, app("REST", port(), job)).unwrap();
        let output = Command::new(assert_cmd::cargo::cargo_bin!("vectrune"))
            .arg(file)
            .output()
            .unwrap();
        assert!(!output.status.success());
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(!stdout.contains("[INFO] must-not-run"), "{stdout}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("BackgroundJob"));
    }
}

#[tokio::test]
async fn missing_to_string_source_stops_service() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app.rune");
    let log = dir.path().join("server.log");
    fs::write(
        &file,
        app(
            "REST",
            port(),
            "@BackgroundJob/broken\nmode = once\nrun:\n    text = to-string missing",
        ),
    )
    .unwrap();
    let mut child = spawn(&file, &log, &["--log-level", "info"]);
    for _ in 0..100 {
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(!status.success());
            assert!(fs::read_to_string(&log)
                .unwrap()
                .contains("value not found: missing"));
            return;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    panic!("missing source did not stop service");
}

#[tokio::test]
async fn background_fetch_runs_and_reports_upstream_failure() {
    let upstream = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_port = upstream.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let router = axum::Router::new()
            .route(
                "/ok",
                axum::routing::get(|| async { axum::Json(serde_json::json!({"message":"ready"})) }),
            )
            .route(
                "/missing",
                axum::routing::get(|| async { axum::http::StatusCode::NOT_FOUND }),
            );
        axum::serve(upstream, router).await.unwrap();
    });
    for (endpoint, success) in [("ok", true), ("missing", false)] {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("app.rune");
        let log = dir.path().join("server.log");
        let job = format!(
            "@Values\nendpoint = \"http://127.0.0.1:{upstream_port}/{endpoint}\"\n\
             @BackgroundJob/request\nmode = once\nrun:\n    result = fetch-json endpoint\n    log \"upstream: {{result.message}}\""
        );
        fs::write(&file, app("REST", port(), &job)).unwrap();
        let mut child = spawn(&file, &log, &["--log-level", "info"]);
        if success {
            wait_for_log(&mut child, &log, "upstream: ready", 1).await;
            #[cfg(unix)]
            stop(&mut child).await;
        } else {
            let mut exited = false;
            for _ in 0..100 {
                if let Some(status) = child.0.try_wait().unwrap() {
                    assert!(!status.success());
                    let output = fs::read_to_string(&log).unwrap();
                    assert!(output.contains("HTTP 404"), "{output}");
                    assert!(!output.contains("upstream:"), "{output}");
                    exited = true;
                    break;
                }
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
            assert!(exited, "failed fetch did not stop service");
        }
    }
    server.abort();
}

#[tokio::test]
async fn background_fetch_example_is_executable() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app.rune");
    let log = dir.path().join("server.log");
    let port = port();
    let source = fs::read_to_string("examples/api/background_fetch.rune")
        .unwrap()
        .replace("port = 3000", &format!("port = {port}"))
        .replace("127.0.0.1:3000/status", &format!("127.0.0.1:{port}/status"));
    fs::write(&file, source).unwrap();
    let mut child = spawn(&file, &log, &["--log-level", "info"]);
    wait_for_log(&mut child, &log, "Status: ready", 1).await;
    #[cfg(unix)]
    stop(&mut child).await;
}

#[cfg(unix)]
#[tokio::test]
async fn shutdown_aborts_inflight_fetch_after_grace_period() {
    let upstream = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_port = upstream.local_addr().unwrap().port();
    let (started, received) = tokio::sync::oneshot::channel();
    let started = std::sync::Arc::new(std::sync::Mutex::new(Some(started)));
    let server = tokio::spawn(async move {
        let router = axum::Router::new().route(
            "/slow",
            axum::routing::get(move || {
                let started = started.clone();
                async move {
                    if let Some(sender) = started.lock().unwrap().take() {
                        let _ = sender.send(());
                    }
                    tokio::time::sleep(Duration::from_secs(10)).await;
                    axum::Json(serde_json::json!({"message":"late"}))
                }
            }),
        );
        axum::serve(upstream, router).await.unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app.rune");
    let log = dir.path().join("server.log");
    let port = port();
    let job = format!(
        "@Values\nendpoint = \"http://127.0.0.1:{upstream_port}/slow\"\n\
         @BackgroundJob/request\nmode = once\nrun:\n    result = fetch-json endpoint"
    );
    fs::write(&file, app("REST", port, &job)).unwrap();
    let mut child = spawn(&file, &log, &["--log-level", "info"]);
    tokio::time::timeout(Duration::from_secs(5), received)
        .await
        .expect("fetch did not start")
        .unwrap();
    assert_eq!(
        reqwest::get(format!("http://127.0.0.1:{port}/health"))
            .await
            .unwrap()
            .status(),
        200
    );
    assert!(Command::new("kill")
        .args(["-INT", &child.0.id().to_string()])
        .status()
        .unwrap()
        .success());
    let start = tokio::time::Instant::now();
    let status = loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            break status;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "shutdown did not complete"
        );
        tokio::time::sleep(Duration::from_millis(30)).await;
    };
    assert!(!status.success());
    assert!(fs::read_to_string(&log)
        .unwrap()
        .contains("aborted during shutdown"));
    server.abort();
}

#[test]
fn rest_startup_failure_prevents_jobs_from_running() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app.rune");
    let text = app(
        "REST",
        port(),
        "@BackgroundJob/once\nmode = once\nrun:\n    log \"should-not-start-job\"",
    )
    .replace("type = REST\n", "type = REST\nrun:\n    load-rune\n");
    fs::write(&file, text).unwrap();
    let output = Command::new(assert_cmd::cargo::cargo_bin!("vectrune"))
        .arg(file)
        .arg("--log-level")
        .arg("info")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!String::from_utf8_lossy(&output.stdout).contains("should-not-start-job"));
    assert!(String::from_utf8_lossy(&output.stderr).contains("@App run failed"));
}

#[test]
fn multi_app_invalid_job_prevents_all_startup_and_jobs() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.rune");
    let second = dir.path().join("second.rune");
    let occupied = TcpListener::bind("127.0.0.1:0").unwrap();
    let first_content = app(
        "REST",
        occupied.local_addr().unwrap().port(),
        "@BackgroundJob/first\nmode = once\nrun:\n    log \"should-not-run\"",
    )
    .replace(
        "type = REST\n",
        "type = REST\nrun:\n    log \"should-not-initialize\"\n",
    );
    fs::write(&first, first_content).unwrap();
    fs::write(
        &second,
        app(
            "REST",
            port(),
            "@BackgroundJob/invalid\nmode = once\nrun:\n    unknown",
        ),
    )
    .unwrap();
    let output = Command::new(assert_cmd::cargo::cargo_bin!("vectrune"))
        .arg(first)
        .arg("--secondary-app")
        .arg(second)
        .arg("--log-level")
        .arg("info")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("invalid jobs"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.contains("should-not-run"));
    assert!(!stdout.contains("should-not-initialize"));
}

#[tokio::test]
async fn multi_app_failure_stops_all_servers() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.rune");
    let second = dir.path().join("second.rune");
    let log = dir.path().join("group.log");
    let ports = [port(), port()];
    fs::write(&first, app("REST", ports[0], "")).unwrap();
    fs::write(
        &second,
        app(
            "REST",
            ports[1],
            "@BackgroundJob/broken\nmode = once\nrun:\n    value = parse-json missing",
        ),
    )
    .unwrap();
    let mut child = spawn(
        &first,
        &log,
        &[
            "--secondary-app",
            second.to_str().unwrap(),
            "--log-level",
            "info",
        ],
    );
    let mut status = None;
    for _ in 0..100 {
        if let Some(exit) = child.0.try_wait().unwrap() {
            status = Some(exit);
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert!(!status.expect("group did not stop").success());
    for port in ports {
        assert!(TcpListener::bind(("127.0.0.1", port)).is_ok());
    }
    assert!(fs::read_to_string(&log).unwrap().contains("background job"));
}

#[tokio::test]
async fn multi_app_watch_restarts_jobs_without_duplicates() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.rune");
    let second = dir.path().join("second.rune");
    let log = dir.path().join("group.log");
    let ports = [port(), port()];
    let job =
        "@BackgroundJob/heartbeat\nmode = interval\ninterval_ms = 80\nrun:\n    log \"group-tick\"";
    fs::write(&first, app("REST", ports[0], job)).unwrap();
    fs::write(&second, app("REST", ports[1], "")).unwrap();
    let mut child = spawn(
        &first,
        &log,
        &[
            "--secondary-app",
            second.to_str().unwrap(),
            "--watch",
            "--log-level",
            "info",
        ],
    );
    wait_for_log(&mut child, &log, "group-tick", 2).await;
    fs::write(
        &first,
        app(
            "REST",
            ports[0],
            &job.replace("group-tick", "new-group-tick"),
        ),
    )
    .unwrap();
    wait_for_log(&mut child, &log, "new-group-tick", 1).await;
    let old_count = fs::read_to_string(&log)
        .unwrap()
        .lines()
        .filter(|line| line.contains("group-tick") && !line.contains("new-group-tick"))
        .count();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let count_after = fs::read_to_string(&log)
        .unwrap()
        .lines()
        .filter(|line| line.contains("group-tick") && !line.contains("new-group-tick"))
        .count();
    assert_eq!(old_count, count_after, "old job continued after restart");
    for port in ports {
        assert_eq!(
            reqwest::get(format!("http://127.0.0.1:{port}/health"))
                .await
                .unwrap()
                .status(),
            200
        );
    }
    #[cfg(unix)]
    stop(&mut child).await;
}

#[tokio::test]
async fn json_value_example_is_executable() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app.rune");
    let log = dir.path().join("server.log");
    let doc = app(
        "REST",
        port(),
        r#"@Values
raw = "{\"message\":\"hello\"}"
@BackgroundJob/example
mode = once
run:
    payload = parse-json raw
    message = payload.message
    report = { message: message, tags: ["example", "ready"] }
    report_text = to-string report
    log "Report: {report_text}"
    log "Message: {report.message}"
"#,
    );
    fs::write(&file, doc).unwrap();
    let mut child = spawn(&file, &log, &["--log-level", "info"]);
    wait_for_log(&mut child, &log, "Message: hello", 1).await;
    assert!(fs::read_to_string(&log)
        .unwrap()
        .contains(r#"Report: {"message":"hello","tags":["example","ready"]}"#));
    #[cfg(unix)]
    stop(&mut child).await;
}

#[tokio::test]
async fn unassigned_json_parsing_runs_in_a_background_job() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app.rune");
    let log = dir.path().join("server.log");
    fs::write(
        &file,
        app(
            "REST",
            port(),
            r#"@Values
raw = "{\"message\":\"hello\"}"
@BackgroundJob/example
mode = once
run:
    parse-json raw
    log "Parsed: {body.message}"
"#,
        ),
    )
    .unwrap();
    let mut child = spawn(&file, &log, &["--log-level", "info"]);
    wait_for_log(&mut child, &log, "Parsed: hello", 1).await;
    #[cfg(unix)]
    stop(&mut child).await;
}

#[tokio::test]
async fn object_expression_failure_stops_job_and_service() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app.rune");
    let log = dir.path().join("server.log");
    fs::write(
        &file,
        app(
            "REST",
            port(),
            "@BackgroundJob/invalid\nmode = once\nrun:\n    report = { value: absent }\n    log \"must-not-run\"",
        ),
    )
    .unwrap();
    let mut child = spawn(&file, &log, &["--log-level", "info"]);
    for _ in 0..150 {
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(!status.success());
            let output = fs::read_to_string(&log).unwrap();
            assert!(output.contains("Unknown variable: absent"), "{output}");
            assert!(!output.contains("must-not-run"), "{output}");
            return;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    panic!("failed job did not stop the service");
}

#[test]
fn example_parses_and_compiles() {
    let path = PathBuf::from("examples/api/background_jobs.rune");
    let doc = rune_runtime::rune_parser::load_rune_document_from_path(&path).unwrap();
    let state = rune_runtime::core::AppState {
        schemas: std::sync::Arc::new(rune_runtime::core::extract_schemas(&doc)),
        data_sources: std::sync::Arc::new(rune_runtime::core::extract_data_sources(&doc)),
        doc: std::sync::Arc::new(doc),
        path: PathBuf::from("examples/api"),
    };
    assert_eq!(
        rune_runtime::background_jobs::compile(&state)
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn verify_schema_is_preflighted_in_background_jobs() {
    let source = "@App\ntype = REST\n@Schema/Order\nitems = [Missing]\n@BackgroundJob/check\nmode = once\nrun:\n    verify raw as Order into order\n";
    let doc = rune_runtime::rune_parser::parse_rune(source).unwrap();
    let state = rune_runtime::core::AppState {
        schemas: std::sync::Arc::new(rune_runtime::core::extract_schemas(&doc)),
        data_sources: std::sync::Arc::new(rune_runtime::core::extract_data_sources(&doc)),
        doc: std::sync::Arc::new(doc),
        path: PathBuf::new(),
    };
    let error = match rune_runtime::background_jobs::compile(&state) {
        Ok(_) => panic!("missing schema must fail job compilation"),
        Err(error) => error,
    };
    assert!(format!("{error:#}").contains("unknown schema `Missing`"));
}

#[tokio::test]
async fn background_job_can_verify_json() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app.rune");
    let log = dir.path().join("server.log");
    let job = r#"@Schema/Order
id = number
@Values
raw = "{\"id\":42}"
@BackgroundJob/check
mode = once
run:
    verify raw as Order into order
    log "verified order {order.id}""#;
    fs::write(&file, app("REST", port(), job)).unwrap();
    let mut child = spawn(&file, &log, &["--log-level", "info"]);
    wait_for_log(&mut child, &log, "verified order 42", 1).await;
    #[cfg(unix)]
    stop(&mut child).await;
}
