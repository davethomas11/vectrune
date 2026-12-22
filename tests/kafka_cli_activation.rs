#![cfg(all(not(target_arch = "wasm32"), unix))]

#[path = "support/native_package.rs"]
mod native_package;

use serde_json::{json, Value};
use std::{
    fs,
    net::TcpListener,
    path::Path,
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

fn fixture(dir: &Path) -> std::path::PathBuf {
    fixture_with_options(dir, &["--cfg", "kafka_package"])
}

fn fixture_with_options(dir: &Path, options: &[&str]) -> std::path::PathBuf {
    let path = dir.join(format!(
        "{}fixture{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    ));
    let output = Command::new("rustc")
        .args(["--crate-type", "cdylib", "--edition", "2021"])
        .args(options)
        .arg("tests/fixtures/native_extension.rs")
        .arg("-o")
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    path
}

#[test]
fn approved_library_without_execution_protocol_fails_startup() {
    let temp = tempfile::tempdir().unwrap();
    let library = fixture_with_options(temp.path(), &["--cfg", "no_execution_protocol"]);
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let _package = native_package::install(project.path(), "kafka", native_package::KAFKA);
    let (_, hash) = rune_runtime::native::approval::inspect(&library).unwrap();
    rune_runtime::native::approval::approve(home.path(), project.path(), "kafka", &library, &hash)
        .unwrap();
    let file = project.path().join("app.rune");
    fs::write(&file, "import \"pkg:kafka\"\n@App\ntype = REST\nport = 0\n@Kafka/orders\nsecurity = plaintext\nbootstrap_servers = \"127.0.0.1:9092\"\ndelivery_timeout_ms = 10000\n").unwrap();
    let output = Command::new(assert_cmd::cargo::cargo_bin!("vectrune"))
        .arg(&file)
        .env("HOME", home.path())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("native package manifest or execution protocol"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
async fn approved_cli_routes_publish_and_receiver_queue_drains_on_shutdown() {
    let temp = tempfile::tempdir().unwrap();
    let library = fixture(temp.path());
    run_scenario(&library, "127.0.0.1:9092", "events", true).await;
}

#[tokio::test]
#[ignore = "loads a trusted test extension and writes to an isolated plaintext broker"]
async fn approved_cli_publishes_to_real_kafka() {
    let library =
        std::env::var("VECTRUNE_KAFKA_TEST_LIBRARY").expect("trusted test library required");
    let bootstrap =
        std::env::var("VECTRUNE_KAFKA_TEST_BOOTSTRAP").expect("isolated bootstrap required");
    let topic = std::env::var("VECTRUNE_KAFKA_TEST_TOPIC").expect("isolated topic required");
    assert!(Path::new(&library).is_absolute());
    run_scenario(Path::new(&library), &bootstrap, &topic, false).await;
}

async fn run_scenario(library: &Path, bootstrap: &str, topic: &str, fixture: bool) {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let kafka_manifest = if fixture {
        native_package::KAFKA
    } else {
        r#"
[native]
owner = "kafka"
actions = ["kafka.publish", "kafka.observe"]
sources = ["KafkaConsumer", "KafkaObserver"]
[native.sections]
Kafka = "producer"
KafkaConsumer = "consumer"
KafkaObserver = "observer"
"#
    };
    let _package = native_package::install(project.path(), "kafka", kafka_manifest);
    let (_, hash) = rune_runtime::native::approval::inspect(library).unwrap();
    rune_runtime::native::approval::approve(home.path(), project.path(), "kafka", library, &hash)
        .unwrap();
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let file = project.path().join("app.rune");
    let mut source = include_str!("../examples/api/kafka_orders.rune")
        .replace("type = REST", &format!("type = REST\nport = {port}"))
        .replace(
            "\"127.0.0.1:9092\"",
            &serde_json::to_string(bootstrap).unwrap(),
        )
        .replace(
            "topic: \"orders\"",
            &format!("topic: {}", serde_json::to_string(topic).unwrap()),
        );
    let sample_dir = tempfile::tempdir().unwrap();
    if fixture {
        let _sender_package = native_package::install(
            project.path(),
            "sender",
            r#"
[native]
owner = "sample"
actions = ["sample.publish"]
[native.sections]
Sender = "settings"
"#,
        );
        let sample = fixture_with_options(sample_dir.path(), &["--cfg", "sample_package"]);
        let (_, hash) = rune_runtime::native::approval::inspect(&sample).unwrap();
        let output = Command::new(assert_cmd::cargo::cargo_bin!("vectrune"))
            .env("HOME", home.path())
            .args(["native", "approve"])
            .arg(&sample)
            .args(["--sha256", &hash, "--package", "sample", "--project"])
            .arg(project.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        source.insert_str(0, "import \"pkg:sender\"\n");
        source.push_str(
            r#"

@Sender/secondary
enabled = true

@Route/POST /sample
run:
    event = { message: "hello" }
    receipt = sample.publish secondary event
    respond 200 receipt
"#,
        );
    }
    fs::write(&file, source).unwrap();
    let log = project.path().join("server.log");
    let log_file = fs::File::create(&log).unwrap();
    let mut child = Running(
        Command::new(assert_cmd::cargo::cargo_bin!("vectrune"))
            .arg(&file)
            .env("HOME", home.path())
            .stdout(Stdio::from(log_file.try_clone().unwrap()))
            .stderr(Stdio::from(log_file))
            .spawn()
            .unwrap(),
    );
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");
    let input = json!({
        "id": 42,
        "name": "Test order",
        "email": "test@example.invalid",
        "skus": [{"id": 1, "price": 2, "amount": 3}]
    });
    let mut response = None;
    for _ in 0..150 {
        if let Ok(result) = client
            .post(format!("{base}/orders"))
            .json(&input)
            .send()
            .await
        {
            response = Some(result);
            break;
        }
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "server stopped: {}",
            fs::read_to_string(&log).unwrap()
        );
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    let response = response.expect("server did not start");
    let status = response.status();
    let body = response.text().await.unwrap();
    assert_eq!(status, 201, "{body}");
    let receipt = serde_json::from_str::<Value>(&body).unwrap();
    assert_eq!(receipt["partition"], 0);
    assert!(receipt["offset"].as_i64().unwrap() >= 0);
    if fixture {
        assert_eq!(receipt["offset"], 42);
    }
    let queued = client
        .post(format!("{base}/ordersAsync"))
        .json(&input)
        .send()
        .await
        .unwrap();
    assert_eq!(queued.status(), 202);
    let queued: Value = queued.json().await.unwrap();
    assert_eq!(queued["queued"], true);
    let id = queued["queueId"].as_str().unwrap();
    let invalid = client
        .post(format!("{base}/orders"))
        .json(&json!({"id": 42, "name": "Invalid"}))
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status(), 400);
    if fixture {
        let result = client.post(format!("{base}/sample")).send().await.unwrap();
        assert_eq!(result.status(), 200);
        assert_eq!(
            result.json::<Value>().await.unwrap(),
            json!({"accepted": true})
        );
    }
    let mut acknowledged = false;
    for _ in 0..100 {
        let status: Value = client
            .get(format!("{base}/ordersAsync/status/{id}"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        if status["status"] == "acknowledged" {
            assert!(status["receipt"]["offset"].as_i64().unwrap() >= 0);
            if fixture {
                assert_eq!(status["receipt"]["offset"], 42);
            }
            acknowledged = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(acknowledged, "queue did not acknowledge");
    assert!(Command::new("kill")
        .args(["-INT", &child.0.id().to_string()])
        .status()
        .unwrap()
        .success());
    for _ in 0..100 {
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(
                status.success(),
                "server failed: {}",
                fs::read_to_string(&log).unwrap()
            );
            return;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    panic!("shutdown did not complete");
}

#[test]
fn native_source_runs_the_receiver_and_stops_on_unacknowledged_work() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let library = fixture_with_options(temp.path(), &["--cfg", "source_package"]);
    let _package = native_package::install(
        project.path(),
        "stream",
        r#"
[native]
owner = "sample"
actions = []
sources = ["SampleStream"]
[native.sections]
SampleStream = "settings"
"#,
    );
    let (_, hash) = rune_runtime::native::approval::inspect(&library).unwrap();
    rune_runtime::native::approval::approve(home.path(), project.path(), "sample", &library, &hash)
        .unwrap();
    let file = project.path().join("app.rune");
    fs::write(
        &file,
        r#"
import "pkg:stream"

@App
type = REST
port = 0

@SampleStream/orders
receiver = handle

@BackgroundJob/handle
mode = receiver
onreceive(record):
    log "received {record.payload}"
    if record.payload == "second":
        respond 422 "rejected"
"#,
    )
    .unwrap();
    let log = project.path().join("server.log");
    let log_file = fs::File::create(&log).unwrap();
    let mut child = Running(
        Command::new(assert_cmd::cargo::cargo_bin!("vectrune"))
            .arg(&file)
            .env("HOME", home.path())
            .stdout(Stdio::from(log_file.try_clone().unwrap()))
            .stderr(Stdio::from(log_file))
            .spawn()
            .unwrap(),
    );
    let status = (0..200)
        .find_map(|_| {
            let status = child.0.try_wait().unwrap();
            if status.is_none() {
                std::thread::sleep(Duration::from_millis(25));
            }
            status
        })
        .expect("service did not stop after a failed handler");
    let log = fs::read_to_string(log).unwrap();
    assert!(!status.success(), "{log}");
    assert!(
        log.contains("received first") && log.contains("received second"),
        "{log}"
    );
    assert!(
        log.contains("native source handler did not acknowledge"),
        "{log}"
    );
}

#[test]
fn global_package_tool_uses_its_own_approval_and_local_aliases_take_precedence() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let staging = tempfile::tempdir().unwrap();
    let _repo = native_package::install_with_files(
        staging.path(),
        "sender",
        r#"
[package]
name = "vectrune-sender"
version = "1.0.0"
[native]
owner = "sender"
actions = ["sender.send"]
[native.sections]
Sender = "settings"
[native.tool]
entrypoint = "tool.rune"
description = "Global sender fixture"
section = "Sender/browser"
[native.tool.options]
subject = "subject"
"#,
        &[("tool.rune", "@App\ntype = REST\n@Sender/browser\n")],
    );
    let manifest: toml::Value =
        toml::from_str(&fs::read_to_string(staging.path().join("vectrune.toml")).unwrap()).unwrap();
    let url = manifest["dependencies"]["sender"]["git"].as_str().unwrap();
    let run = |args: &[&str]| {
        Command::new(assert_cmd::cargo::cargo_bin!("vectrune"))
            .args(args)
            .env("HOME", home.path())
            .current_dir(project.path())
            .output()
            .unwrap()
    };
    let success = |args: &[&str]| {
        let output = run(args);
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    let added = success(&["deps", "add", url, "--tag", "v1", "--global"]);
    assert!(added.contains("`sender`"));
    success(&["deps", "install", "--global"]);
    assert!(home
        .path()
        .join(".vectrune/global/.vectrune/packages")
        .is_dir());
    assert!(!project.path().join("vectrune.toml").exists());
    assert!(success(&["sender", "--help"]).contains("--subject"));

    let library = staging.path().join("test-library");
    fs::write(&library, b"approval must not load this fixture").unwrap();
    let (_, digest) = rune_runtime::native::approval::inspect(&library).unwrap();
    let library = library.to_str().unwrap();
    let output = run(&["native", "approve", "sender", library, "--global"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Pass --sha256"));
    success(&[
        "native", "approve", "sender", library, "--sha256", &digest, "--global",
    ]);
    success(&["native", "status", "sender", "--global"]);
    assert!(!run(&["native", "status", "--package", "sender"])
        .status
        .success());
    fs::write(
        project.path().join("app.rune"),
        "import \"pkg:sender\"\n@App\ntype = REST\n",
    )
    .unwrap();
    assert!(!run(&["check", "app.rune"]).status.success());

    let _local = native_package::install(project.path(), "sender", native_package::KAFKA);
    assert!(!String::from_utf8_lossy(&run(&["sender", "--help"]).stdout).contains("--subject"));
    success(&["native", "revoke", "sender", "--global"]);
    assert!(!run(&["native", "status", "sender", "--global"])
        .status
        .success());
    let listing = success(&["deps", "global", "list"]);
    assert!(
        listing.contains("sender") && listing.contains("approval required"),
        "{listing}"
    );
    success(&["deps", "global", "remove", "sender"]);
    assert!(success(&["deps", "global", "list"]).contains("No global dependencies"));
}

#[tokio::test]
async fn locked_package_tool_uses_generic_cli_and_binds_to_loopback() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let library = fixture_with_options(temp.path(), &["--cfg", "sample_package"]);
    let _package = native_package::install_with_files(
        project.path(),
        "sender",
        r#"
[native]
owner = "sample"
actions = ["sample.publish"]
[native.sections]
Sender = "settings"
[native.tool]
entrypoint = "tool.rune"
description = "Local sender fixture"
section = "Sender/browser"
[native.tool.options]
subject = "subject"
"#,
        &[(
            "tool.rune",
            r#"
@App
type = REST
@Sender/browser
@Route/GET /result
run:
    input = { message: "hello" }
    output = sample.publish browser input
    respond 200 output
"#,
        )],
    );
    let (_, digest) = rune_runtime::native::approval::inspect(&library).unwrap();
    rune_runtime::native::approval::approve(
        home.path(),
        project.path(),
        "sample",
        &library,
        &digest,
    )
    .unwrap();
    let exe = assert_cmd::cargo::cargo_bin!("vectrune");
    let help = Command::new(exe)
        .args(["sender", "--help"])
        .env("HOME", home.path())
        .current_dir(project.path())
        .output()
        .unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("--subject"));
    let log_path = project.path().join("tool.log");
    let log = fs::File::create(&log_path).unwrap();
    let mut child = Running(
        Command::new(exe)
            .args(["sender", "--subject", "hello", "--no-browser"])
            .env("HOME", home.path())
            .current_dir(project.path())
            .stdout(Stdio::from(log.try_clone().unwrap()))
            .stderr(Stdio::from(log))
            .spawn()
            .unwrap(),
    );
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    let url = loop {
        let log = fs::read_to_string(&log_path).unwrap();
        if let Some(url) = log
            .lines()
            .find_map(|line| line.strip_prefix("Open http://127.0.0.1:"))
        {
            break format!("http://127.0.0.1:{url}/result");
        }
        assert!(
            child.0.try_wait().unwrap().is_none() && std::time::Instant::now() < deadline,
            "{log}"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    };
    let client = reqwest::Client::new();
    let response = client.get(&url).send().await.unwrap();
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"accepted": true})
    );
    let cross_site = client
        .get(&url)
        .header("sec-fetch-site", "cross-site")
        .send()
        .await
        .unwrap();
    assert_eq!(cross_site.status(), 403);
    let foreign_origin = client
        .get(&url)
        .header("origin", "http://other.test")
        .send()
        .await
        .unwrap();
    assert_eq!(foreign_origin.status(), 403);

    assert!(Command::new("kill")
        .args(["-INT", &child.0.id().to_string()])
        .status()
        .unwrap()
        .success());
    let status = child.0.wait().unwrap();
    assert!(
        status.success(),
        "{}",
        fs::read_to_string(&log_path).unwrap()
    );
}

#[tokio::test]
async fn local_native_library_installs_globally_and_requires_fresh_approval_after_rebuild() {
    use assert_cmd::prelude::*;

    let project = tempfile::tempdir().unwrap();
    let checkout = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let library = fixture_with_options(checkout.path(), &["--cfg", "sample_package"]);
    let manifest = checkout.path().join("addon.toml");
    fs::write(
        &manifest,
        r#"
[native]
owner = "sample"
actions = ["sample.publish"]
[native.sections]
Sender = "settings"
[native.tool]
entrypoint = "tool.rune"
description = "Locally built fixture"
section = "Sender/browser"
[native.tool.options]
subject = "subject"
"#,
    )
    .unwrap();
    fs::write(
        checkout.path().join("tool.rune"),
        r#"
@App
type = REST
@Sender/browser
@Route/GET /result
run:
    input = { message: "hello" }
    output = sample.publish browser input
    respond 200 output
"#,
    )
    .unwrap();

    let cli = || {
        let mut command = Command::new(assert_cmd::cargo::cargo_bin!("vectrune"));
        command.env("HOME", home.path()).current_dir(project.path());
        command
    };
    let direct_install = || {
        let mut command = cli();
        command
            .args(["deps", "install"])
            .arg(&library)
            .arg("--manifest")
            .arg(&manifest)
            .arg("--global");
        command
    };
    let result = direct_install().assert().failure();
    assert!(String::from_utf8_lossy(&result.get_output().stderr).contains("Pass --sha256"));
    assert!(String::from_utf8_lossy(
        &direct_install()
            .args(["--sha256", &"0".repeat(64)])
            .assert()
            .failure()
            .get_output()
            .stderr
    )
    .contains("does not match"));
    assert!(String::from_utf8_lossy(
        &cli()
            .args(["deps", "global", "list"])
            .assert()
            .success()
            .get_output()
            .stdout
    )
    .contains("No global dependencies"));

    let (_, digest) = rune_runtime::native::approval::inspect(&library).unwrap();
    direct_install()
        .args(["--sha256", &digest])
        .assert()
        .success();
    let result = cli().args(["deps", "global", "list"]).assert().success();
    assert!(String::from_utf8_lossy(&result.get_output().stdout).contains("sample"));
    assert!(String::from_utf8_lossy(&result.get_output().stdout).contains("approved"));
    assert!(String::from_utf8_lossy(
        &cli()
            .args(["sample", "--help"])
            .assert()
            .success()
            .get_output()
            .stdout
    )
    .contains("--subject"));
    cli()
        .args(["native", "status", "sample", "--global"])
        .assert()
        .success();

    let log_path = project.path().join("local-tool.log");
    let log = fs::File::create(&log_path).unwrap();
    let mut child = Running(
        cli()
            .args(["sample", "--subject", "hello", "--no-browser"])
            .stdout(Stdio::from(log.try_clone().unwrap()))
            .stderr(Stdio::from(log))
            .spawn()
            .unwrap(),
    );
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    let url = loop {
        let log = fs::read_to_string(&log_path).unwrap();
        if let Some(url) = log.lines().find_map(|line| line.strip_prefix("Open ")) {
            break format!("{url}/result");
        }
        assert!(
            child.0.try_wait().unwrap().is_none() && std::time::Instant::now() < deadline,
            "{log}"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    };
    let response = reqwest::get(url).await.unwrap();
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"accepted": true})
    );
    drop(child);

    // Produce a different binary at the same path and require a renewed approval.
    fixture_with_options(checkout.path(), &["--cfg", "no_execution_protocol"]);
    assert!(String::from_utf8_lossy(
        &cli()
            .args(["native", "status", "sample", "--global"])
            .assert()
            .failure()
            .get_output()
            .stderr
    )
    .contains("approved library changed"));
    let (_, digest) = rune_runtime::native::approval::inspect(&library).unwrap();
    direct_install()
        .args(["--sha256", &digest])
        .assert()
        .success();
    cli()
        .args(["native", "status", "sample", "--global"])
        .assert()
        .success();
    cli()
        .args(["deps", "global", "remove", "sample"])
        .assert()
        .success();
    assert!(String::from_utf8_lossy(
        &cli()
            .args(["deps", "global", "list"])
            .assert()
            .success()
            .get_output()
            .stdout
    )
    .contains("No global dependencies"));
    assert!(library.is_file());
    let global = home.path().join(".vectrune/global");
    assert!(!global.join("vectrune.toml").exists());
    assert!(!global.join("vectrune.lock").exists());

    // A directory plus --library can also supply a project's native import.
    fs::rename(&manifest, checkout.path().join("vectrune.toml")).unwrap();
    cli()
        .args(["deps", "install"])
        .arg(checkout.path())
        .arg("--library")
        .arg(&library)
        .args(["--sha256", &digest])
        .assert()
        .success();
    fs::write(
        project.path().join("app.rune"),
        "import \"pkg:sample\"\n@App\ntype = REST\n@Sender/orders\n",
    )
    .unwrap();
    cli().args(["check", "app.rune"]).assert().success();
    cli()
        .args(["native", "revoke", "sample"])
        .assert()
        .success();
    cli()
        .args(["native", "status", "sample"])
        .assert()
        .failure();
}
