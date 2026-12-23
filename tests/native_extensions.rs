#![cfg(not(target_arch = "wasm32"))]

use rune_runtime::builtins::Context;
use rune_runtime::core::{
    extract_data_sources, extract_schemas,
    strict_steps::{NativeActionDeclaration, StrictSteps},
    AppState,
};
use rune_runtime::native::abi::{InitializationError, InvocationError, NativeExtension};
use rune_runtime::native::actions::{ActionDeclaration, ActionPlan};
use rune_runtime::native::worker::{NativeExtensionWorker, NativeWorkerBusy};
use rune_runtime::rune_ast::Value;
use rune_runtime::rune_parser::parse_rune;
use rune_runtime::service_supervisor::{FailurePolicy, Supervisor, TaskOutcome};
use serde_json::json;
use std::time::Duration;
use std::{collections::BTreeMap, sync::Arc};
use std::{path::PathBuf, process::Command};

fn library(dir: &tempfile::TempDir, config: Option<&str>) -> PathBuf {
    let path = dir.path().join(format!(
        "{}fixture{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    ));
    let mut command = Command::new("rustc");
    command.args(["--crate-type", "cdylib", "--edition", "2021"]);
    if let Some(config) = config {
        command.args(["--cfg", config]);
    }
    let output = command
        .arg("tests/fixtures/native_extension.rs")
        .arg("-o")
        .arg(&path)
        .output()
        .expect("run rustc");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    path
}

fn declaration(owner: &str, actions: &[&str]) -> ActionDeclaration {
    ActionDeclaration {
        owner: owner.into(),
        actions: actions.iter().map(|name| (*name).into()).collect(),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn strict_native_actions_require_explicit_approval_and_bindings() {
    let doc = parse_rune("@App\ntype = REST\n").unwrap();
    let state = AppState {
        schemas: Arc::new(extract_schemas(&doc)),
        data_sources: Arc::new(extract_data_sources(&doc)),
        doc: Arc::new(doc),
        path: PathBuf::new(),
    };
    let lines = [
        "early = 1",
        "receipt = sample.publish orders event",
        "after = 2",
    ]
    .map(|line| Value::String(line.into()));
    assert!(StrictSteps::compile(&lines).is_err());
    let allowed = [NativeActionDeclaration {
        instance: "orders".into(),
        action: "sample.publish".into(),
    }];
    let steps = StrictSteps::compile_with_native_actions(&lines, &allowed).unwrap();
    let mut ctx = Context::new();
    ctx.insert("event".into(), json!({"message":"hello"}));
    ctx.insert("receipt".into(), json!("preserved"));
    let before = ctx.clone();
    assert!(steps.execute_async(&state, &mut ctx).await.is_err());
    assert_eq!(ctx, before);
    assert!(steps
        .execute_with_native_actions(&state, &mut ctx, &BTreeMap::new())
        .await
        .is_err());
    assert_eq!(ctx, before);

    let dir = tempfile::tempdir().unwrap();
    let path = library(&dir, None);
    let mut registry = ActionPlan::compile(
        &[declaration("sample", &["sample.publish", "sample.fail"])],
        &[],
    )
    .unwrap()
    .into_registry();
    let unready = BTreeMap::from([("orders".to_string(), &registry)]);
    assert!(steps
        .execute_with_native_actions(&state, &mut ctx, &unready)
        .await
        .is_err());
    assert_eq!(ctx, before);
    let (worker, _) = unsafe {
        NativeExtensionWorker::start_bounded(path, json!({}), 2)
            .await
            .unwrap()
    };
    if let Err((error, mut worker)) = registry.attach("sample", worker) {
        worker.shutdown().await.unwrap();
        panic!("attach failed: {error}");
    }
    let bindings = BTreeMap::from([("orders".to_string(), &registry)]);
    let read_only_doc = parse_rune("@App\ntype = REST\n@Values\nreceipt = fixed\n").unwrap();
    let read_only_state = AppState {
        schemas: Arc::new(extract_schemas(&read_only_doc)),
        data_sources: Arc::new(extract_data_sources(&read_only_doc)),
        doc: Arc::new(read_only_doc),
        path: PathBuf::new(),
    };
    assert!(steps
        .execute_with_native_actions(&read_only_state, &mut ctx, &bindings)
        .await
        .is_err());
    assert_eq!(ctx, before);
    steps
        .execute_with_native_actions(&state, &mut ctx, &bindings)
        .await
        .unwrap();
    assert_eq!(ctx["receipt"], json!({"accepted":true}));
    assert_eq!(ctx["early"], 1);
    assert_eq!(ctx["after"], 2);

    let failing = [
        Value::String("receipt = sample.fail orders event".into()),
        Value::String("after = 9".into()),
    ];
    let fail_allowed = [NativeActionDeclaration {
        instance: "orders".into(),
        action: "sample.fail".into(),
    }];
    let fail_steps = StrictSteps::compile_with_native_actions(&failing, &fail_allowed).unwrap();
    let error = fail_steps
        .execute_with_native_actions(&state, &mut ctx, &bindings)
        .await
        .unwrap_err();
    assert_eq!(
        error.downcast_ref::<InvocationError>().unwrap().0.status,
        17
    );
    assert!(!format!("{error:?}").contains("private invocation detail"));
    assert_eq!(ctx["receipt"], json!({"accepted":true}));
    assert_eq!(ctx["after"], 2);

    let mut missing = Context::new();
    assert!(steps
        .execute_with_native_actions(&state, &mut missing, &bindings)
        .await
        .is_err());
    assert_eq!(missing["early"], 1);
    assert!(!missing.contains_key("receipt"));
    assert!(!missing.contains_key("after"));
    registry.shutdown().await.unwrap();
}

#[test]
fn strict_native_action_declarations_and_arguments_fail_closed() {
    let allowed = [NativeActionDeclaration {
        instance: "orders".into(),
        action: "sample.publish".into(),
    }];
    for line in [
        "receipt = sample.publish orders",
        "receipt = sample.publish orders event extra",
        "receipt = sample.publish other event",
        "receipt = sample.publish orders null",
        "receipt = sample.publish orders \"value\"",
        "sample.publish orders event",
    ] {
        assert!(
            StrictSteps::compile_with_native_actions(&[Value::String(line.into())], &allowed)
                .is_err(),
            "{line}"
        );
    }
    for (instance, action) in [
        ("bad-name", "sample.publish"),
        ("orders", "sample.publish.extra"),
        ("orders", "Sample.publish"),
        ("orders", "memory.set"),
    ] {
        let declared = [NativeActionDeclaration {
            instance: instance.into(),
            action: action.into(),
        }];
        assert!(StrictSteps::compile_with_native_actions(
            &[Value::String("x = 1".into())],
            &declared,
        )
        .is_err());
    }
    let duplicate = [
        NativeActionDeclaration {
            instance: "orders".into(),
            action: "sample.publish".into(),
        },
        NativeActionDeclaration {
            instance: "orders".into(),
            action: "sample.publish".into(),
        },
    ];
    assert!(
        StrictSteps::compile_with_native_actions(&[Value::String("x = 1".into())], &duplicate,)
            .is_err()
    );
}

#[test]
fn action_plan_rejects_conflicts_before_loading_libraries() {
    for declarations in [
        vec![declaration("one", &["sample.publish", "sample.publish"])],
        vec![
            declaration("one", &["sample.publish"]),
            declaration("two", &["sample.publish"]),
        ],
        vec![
            declaration("one", &["sample.publish"]),
            declaration("one", &["other.publish"]),
        ],
        vec![declaration("one", &["memory.set"])],
        vec![declaration("one", &["invalid"])],
        vec![declaration("one", &["sample.invalid.extra"])],
        vec![declaration("one", &[])],
        vec![declaration("../owner", &["sample.publish"])],
    ] {
        assert!(ActionPlan::compile(&declarations, &[]).is_err());
    }
    assert!(ActionPlan::compile(
        &[declaration("one", &["sample.publish"])],
        &["sample.publish".into()]
    )
    .is_err());
}

#[tokio::test(flavor = "current_thread")]
async fn action_registry_routes_calls_and_propagates_failures() {
    let dir = tempfile::tempdir().unwrap();
    let path = library(&dir, None);
    let plan = ActionPlan::compile(
        &[declaration("sample", &["sample.publish", "sample.fail"])],
        &[],
    )
    .unwrap();
    let mut registry = plan.into_registry();
    assert!(registry
        .invoke("sample.publish", json!({}))
        .await
        .unwrap_err()
        .to_string()
        .contains("not all"));
    let (worker, _) = unsafe { NativeExtensionWorker::start(path, json!({})).await.unwrap() };
    if let Err((error, mut worker)) = registry.attach("sample", worker) {
        worker.shutdown().await.unwrap();
        panic!("attach failed: {error}");
    }
    assert_eq!(
        registry
            .invoke("sample.publish", json!({"message":"hello"}))
            .await
            .unwrap(),
        json!({"accepted":true})
    );
    let error = registry
        .invoke("sample.fail", json!(null))
        .await
        .unwrap_err();
    assert_eq!(
        error.downcast_ref::<InvocationError>().unwrap().0.status,
        17
    );
    assert!(!format!("{error:?}").contains("private invocation detail"));
    assert!(registry
        .invoke("sample.unknown", json!(null))
        .await
        .is_err());
    registry.shutdown().await.unwrap();
    registry.shutdown().await.unwrap();
    assert!(registry.invoke("sample.publish", json!({})).await.is_err());
}

#[tokio::test]
async fn rejected_worker_remains_available_for_explicit_cleanup() {
    let dir = tempfile::tempdir().unwrap();
    let path = library(&dir, None);
    let plan = ActionPlan::compile(&[declaration("sample", &["sample.publish"])], &[]).unwrap();
    let mut registry = plan.into_registry();
    let (worker, _) = unsafe { NativeExtensionWorker::start(path, json!({})).await.unwrap() };
    let (error, mut worker) = match registry.attach("wrong", worker) {
        Err(pair) => pair,
        Ok(()) => panic!("unexpected attachment"),
    };
    assert!(error.to_string().contains("unknown extension owner"));
    worker.shutdown().await.unwrap();
    registry.shutdown().await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn action_registry_allows_concurrent_owners_but_serializes_each_worker() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let first_path = library(&first, None);
    let second_path = library(&second, None);
    unsafe {
        let observer = libloading::Library::new(&first_path).unwrap();
        let started: libloading::Symbol<unsafe extern "C" fn() -> usize> =
            observer.get(b"fixture_started\0").unwrap();
        let release: libloading::Symbol<unsafe extern "C" fn()> =
            observer.get(b"fixture_release\0").unwrap();
        let plan = ActionPlan::compile(
            &[
                declaration("first", &["sample.gated", "sample.fast"]),
                declaration("second", &["other.work"]),
            ],
            &[],
        )
        .unwrap();
        let mut registry = plan.into_registry();
        for (owner, path) in [("first", first_path), ("second", second_path)] {
            let (worker, _) = NativeExtensionWorker::start(path, json!({})).await.unwrap();
            if let Err((error, mut worker)) = registry.attach(owner, worker) {
                worker.shutdown().await.unwrap();
                panic!("attach failed: {error}");
            }
        }

        {
            let gated = registry.invoke("sample.gated", json!(null));
            tokio::pin!(gated);
            let began = tokio::time::timeout(Duration::from_secs(3), async {
                loop {
                    if started() == 1 {
                        break;
                    }
                    tokio::select! {
                        result = &mut gated => panic!("gated call finished early: {result:?}"),
                        _ = tokio::time::sleep(Duration::from_millis(5)) => {}
                    }
                }
            })
            .await;
            if began.is_err() {
                release();
                panic!("gated call did not start");
            }
            let (same_owner, other_owner) = tokio::join!(
                tokio::time::timeout(
                    Duration::from_millis(100),
                    registry.invoke("sample.fast", json!(null))
                ),
                tokio::time::timeout(
                    Duration::from_secs(3),
                    registry.invoke("other.work", json!(null))
                ),
            );
            release();
            let gated_result = tokio::time::timeout(Duration::from_secs(3), &mut gated).await;
            assert!(same_owner.is_err(), "same worker ran calls concurrently");
            assert_eq!(other_owner.unwrap().unwrap(), json!({"ok": true}));
            assert_eq!(gated_result.unwrap().unwrap(), json!(null));
            assert_eq!(started(), 1, "cancelled queued call should not run");
        }
        assert_eq!(
            registry.invoke("sample.fast", json!(null)).await.unwrap(),
            json!({"ok": true})
        );
        registry.shutdown().await.unwrap();
    }
}

#[tokio::test(flavor = "current_thread")]
async fn bounded_worker_rejects_excess_calls_and_retains_slots_until_safe() {
    let dir = tempfile::tempdir().unwrap();
    let path = library(&dir, None);
    unsafe {
        for limit in [0, usize::MAX] {
            let invalid = NativeExtensionWorker::start_bounded(path.clone(), json!({}), limit)
                .await
                .err()
                .expect("invalid limit must fail");
            assert!(invalid.to_string().contains("admission limit"));
        }
        let observer = libloading::Library::new(&path).unwrap();
        let created: libloading::Symbol<unsafe extern "C" fn() -> usize> =
            observer.get(b"fixture_created\0").unwrap();
        let started: libloading::Symbol<unsafe extern "C" fn() -> usize> =
            observer.get(b"fixture_started\0").unwrap();
        let release: libloading::Symbol<unsafe extern "C" fn()> =
            observer.get(b"fixture_release\0").unwrap();
        assert_eq!(created(), 0);
        let plan = ActionPlan::compile(
            &[declaration(
                "sample",
                &["sample.gated", "sample.fast", "sample.fail"],
            )],
            &[],
        )
        .unwrap();
        let mut registry = plan.into_registry();
        let (worker, _) = NativeExtensionWorker::start_bounded(path, json!({}), 2)
            .await
            .unwrap();
        if let Err((error, mut worker)) = registry.attach("sample", worker) {
            worker.shutdown().await.unwrap();
            panic!("attach failed: {error}");
        }

        let mut gated = Box::pin(registry.invoke("sample.gated", json!(null)));
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if started() == 1 {
                    break;
                }
                tokio::select! {
                    result = &mut gated => panic!("gated call finished early: {result:?}"),
                    _ = tokio::time::sleep(Duration::from_millis(5)) => {}
                }
            }
        })
        .await
        .expect("gated call did not start");
        let mut queued = Box::pin(registry.invoke("sample.fast", json!(null)));
        assert!(
            tokio::time::timeout(Duration::from_millis(100), &mut queued)
                .await
                .is_err()
        );
        let error = registry
            .invoke("sample.fast", json!(null))
            .await
            .unwrap_err();
        assert!(error.downcast_ref::<NativeWorkerBusy>().is_some());
        assert_eq!(started(), 1);
        drop(queued);
        drop(gated);
        let error = registry
            .invoke("sample.fast", json!(null))
            .await
            .unwrap_err();
        assert!(error.downcast_ref::<NativeWorkerBusy>().is_some());
        release();
        let response = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                match registry.invoke("sample.fast", json!(null)).await {
                    Ok(value) => break value,
                    Err(error) if error.downcast_ref::<NativeWorkerBusy>().is_some() => {
                        tokio::time::sleep(Duration::from_millis(5)).await;
                    }
                    Err(error) => panic!("unexpected error: {error}"),
                }
            }
        })
        .await
        .expect("admission did not recover");
        assert_eq!(response, json!({"ok":true}));
        assert_eq!(started(), 2, "cancelled queued call must not start");
        let error = registry
            .invoke("sample.fail", json!(null))
            .await
            .unwrap_err();
        assert_eq!(
            error.downcast_ref::<InvocationError>().unwrap().0.status,
            17
        );
        assert_eq!(
            registry.invoke("sample.fast", json!(null)).await.unwrap(),
            json!({"ok":true})
        );
        registry.shutdown().await.unwrap();
    }
}

#[tokio::test(flavor = "current_thread")]
async fn bounded_worker_releases_queue_waiter_on_cancellation() {
    let dir = tempfile::tempdir().unwrap();
    let path = library(&dir, None);
    unsafe {
        let observer = libloading::Library::new(&path).unwrap();
        let started: libloading::Symbol<unsafe extern "C" fn() -> usize> =
            observer.get(b"fixture_started\0").unwrap();
        let release: libloading::Symbol<unsafe extern "C" fn()> =
            observer.get(b"fixture_release\0").unwrap();
        let (mut worker, _) = NativeExtensionWorker::start_bounded(path, json!({}), 3)
            .await
            .unwrap();
        let gated_request = json!({"version":1,"action":"sample.gated","input":null});
        let fast_request = json!({"version":1,"action":"sample.fast","input":null});
        let mut gated = Box::pin(worker.invoke(gated_request));
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if started() == 1 {
                    break;
                }
                tokio::select! {
                    result = &mut gated => panic!("gated call finished early: {result:?}"),
                    _ = tokio::time::sleep(Duration::from_millis(5)) => {}
                }
            }
        })
        .await
        .expect("gated call did not start");
        let mut queued = Box::pin(worker.invoke(fast_request.clone()));
        assert!(tokio::time::timeout(Duration::from_millis(50), &mut queued)
            .await
            .is_err());
        let mut waiting = Box::pin(worker.invoke(fast_request.clone()));
        assert!(
            tokio::time::timeout(Duration::from_millis(50), &mut waiting)
                .await
                .is_err()
        );
        assert!(worker
            .invoke(fast_request.clone())
            .await
            .unwrap_err()
            .downcast_ref::<NativeWorkerBusy>()
            .is_some());
        drop(waiting);
        let mut replacement = Box::pin(worker.invoke(fast_request.clone()));
        assert!(
            tokio::time::timeout(Duration::from_millis(50), &mut replacement)
                .await
                .is_err()
        );
        assert!(worker
            .invoke(fast_request)
            .await
            .unwrap_err()
            .downcast_ref::<NativeWorkerBusy>()
            .is_some());
        drop(replacement);
        release();
        assert_eq!(gated.await.unwrap().body, json!(null));
        assert_eq!(queued.await.unwrap().body, json!({"ok":true}));
        assert_eq!(started(), 2);
        worker.shutdown().await.unwrap();
    }
}

#[tokio::test(flavor = "current_thread")]
async fn action_shutdown_closes_all_workers_and_can_be_retried() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let first_path = library(&first, None);
    let second_path = library(&second, None);
    unsafe {
        let observer = libloading::Library::new(&second_path).unwrap();
        let destroyed: libloading::Symbol<unsafe extern "C" fn() -> usize> =
            observer.get(b"fixture_destroyed\0").unwrap();
        let plan = ActionPlan::compile(
            &[
                declaration("first", &["sample.slow"]),
                declaration("second", &["other.work"]),
            ],
            &[],
        )
        .unwrap();
        let mut registry = plan.into_registry();
        for (owner, path) in [("first", first_path), ("second", second_path)] {
            let (worker, _) = NativeExtensionWorker::start(path, json!({})).await.unwrap();
            if let Err((error, mut worker)) = registry.attach(owner, worker) {
                worker.shutdown().await.unwrap();
                panic!("attach failed: {error}");
            }
        }
        assert!(tokio::time::timeout(
            Duration::from_millis(100),
            registry.invoke("sample.slow", json!(null))
        )
        .await
        .is_err());
        assert!(
            tokio::time::timeout(Duration::from_millis(100), registry.shutdown())
                .await
                .is_err()
        );
        assert_eq!(
            destroyed(),
            1,
            "idle worker must close while another is busy"
        );
        assert!(registry.invoke("other.work", json!(null)).await.is_err());
        tokio::time::timeout(Duration::from_secs(3), registry.shutdown())
            .await
            .unwrap()
            .unwrap();
    }
}

#[test]
fn calls_are_stateful_and_failures_are_explicit() {
    let dir = tempfile::tempdir().unwrap();
    let path = library(&dir, None);
    let (mut extension, init) = unsafe { NativeExtension::load(&path, &json!({})).unwrap() };
    assert_eq!(init.status, 0);
    assert_eq!(init.body, json!({}));
    assert_eq!(
        extension.invoke(&json!("increment")).unwrap().body,
        json!(1)
    );
    assert_eq!(
        extension.invoke(&json!("increment")).unwrap().body,
        json!(2)
    );
    let failure = extension.invoke(&json!("fail")).unwrap_err();
    assert!(failure.to_string().contains("status 17"));
    assert!(!failure.to_string().contains("private invocation detail"));
    assert!(!format!("{failure:?}").contains("private invocation detail"));
    let response = &failure.downcast_ref::<InvocationError>().unwrap().0;
    assert_eq!(response.status, 17);
    assert_eq!(
        response.body,
        json!({"message": "private invocation detail"})
    );
    let negative = extension.invoke(&json!("negative-error")).unwrap_err();
    assert_eq!(
        negative.downcast_ref::<InvocationError>().unwrap().0.status,
        -1
    );
    assert!(extension
        .invoke(&json!("invalid-error"))
        .unwrap_err()
        .to_string()
        .contains("JSON"));
    assert!(extension
        .invoke(&json!("invalid"))
        .unwrap_err()
        .to_string()
        .contains("JSON"));
    assert!(extension
        .invoke(&json!("null"))
        .unwrap_err()
        .to_string()
        .contains("null"));
    assert!(extension
        .invoke(&json!("oversized"))
        .unwrap_err()
        .to_string()
        .contains("exceeds"));
    assert_eq!(
        extension.invoke(&json!("increment")).unwrap().body,
        json!(3)
    );
}

#[test]
fn serialized_input_limits_apply_before_loading_or_invoking() {
    const LIMIT: usize = 8 * 1024 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let path = library(&dir, None);
    unsafe {
        let observer = libloading::Library::new(&path).unwrap();
        let created: libloading::Symbol<unsafe extern "C" fn() -> usize> =
            observer.get(b"fixture_created\0").unwrap();
        let started: libloading::Symbol<unsafe extern "C" fn() -> usize> =
            observer.get(b"fixture_started\0").unwrap();
        let exact = json!("x".repeat(LIMIT - 2));
        let too_large = json!("x".repeat(LIMIT - 1));
        let (mut extension, _) = NativeExtension::load(&path, &exact).unwrap();
        assert_eq!(created(), 1);
        let error = match NativeExtension::load(&path, &too_large) {
            Ok(_) => panic!("oversized configuration accepted"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("configuration exceeds"));
        assert_eq!(created(), 1);
        let missing = dir.path().join("nonexistent-library");
        let error = match NativeExtension::load(&missing, &too_large) {
            Ok(_) => panic!("oversized configuration accepted"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("configuration exceeds"));

        let error = extension.invoke(&exact).unwrap_err();
        assert_eq!(
            error.downcast_ref::<InvocationError>().unwrap().0.status,
            17
        );
        assert_eq!(started(), 1);
        let error = extension.invoke(&too_large).unwrap_err();
        assert!(error.to_string().contains("request exceeds"));
        assert_eq!(started(), 1);
        let escaped = json!("\n".repeat(LIMIT / 2));
        assert!(extension
            .invoke(&escaped)
            .unwrap_err()
            .to_string()
            .contains("request exceeds"));
        let multibyte = json!("é".repeat(LIMIT / 2));
        assert!(extension
            .invoke(&multibyte)
            .unwrap_err()
            .to_string()
            .contains("request exceeds"));
        assert_eq!(started(), 1);
        assert_eq!(
            extension.invoke(&json!("increment")).unwrap().body,
            json!(1)
        );
    }
}

#[tokio::test]
async fn worker_and_registry_report_oversized_input_without_stopping_worker() {
    const LIMIT: usize = 8 * 1024 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let path = library(&dir, None);
    let oversized = json!("secret".repeat(LIMIT / 6 + 1));
    let error = match unsafe { NativeExtensionWorker::start(path.clone(), oversized.clone()).await }
    {
        Ok(_) => panic!("oversized configuration accepted"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("configuration exceeds"));
    assert!(!format!("{error:?}").contains("secret"));
    let observer = unsafe { libloading::Library::new(&path).unwrap() };
    let started: libloading::Symbol<unsafe extern "C" fn() -> usize> =
        unsafe { observer.get(b"fixture_started\0").unwrap() };
    let (worker, _) = unsafe { NativeExtensionWorker::start(path, json!({})).await.unwrap() };
    let mut registry = ActionPlan::compile(&[declaration("sample", &["sample.publish"])], &[])
        .unwrap()
        .into_registry();
    if let Err((error, mut worker)) = registry.attach("sample", worker) {
        worker.shutdown().await.unwrap();
        panic!("attach failed: {error}");
    }
    let error = registry
        .invoke("sample.publish", oversized)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("request exceeds"));
    assert!(!format!("{error:?}").contains("secret"));
    assert_eq!(unsafe { started() }, 0);
    let envelope = json!({"version": 1, "action": "sample.publish", "input": ""});
    let overhead = serde_json::to_vec(&envelope).unwrap().len();
    let exact = json!("x".repeat(LIMIT - overhead));
    let error = registry.invoke("sample.publish", exact).await.unwrap_err();
    assert_eq!(
        error.downcast_ref::<InvocationError>().unwrap().0.status,
        17
    );
    assert_eq!(unsafe { started() }, 1);
    assert_eq!(
        registry
            .invoke("sample.publish", json!({"message":"hello"}))
            .await
            .unwrap(),
        json!({"accepted":true})
    );
    assert_eq!(unsafe { started() }, 2);
    registry.shutdown().await.unwrap();
}

#[tokio::test]
async fn invocation_failure_is_reported_by_supervisor() {
    let dir = tempfile::tempdir().unwrap();
    let path = library(&dir, None);
    let mut supervisor = Supervisor::new();
    supervisor
        .spawn("extension", FailurePolicy::default(), move |_| async move {
            let (mut extension, _) = unsafe { NativeExtension::load(&path, &json!({}))? };
            extension.invoke(&json!("fail"))?;
            Ok(())
        })
        .unwrap();
    let event = supervisor.next_event().await;
    assert_eq!(event.policy, FailurePolicy::StopService);
    match event.outcome {
        TaskOutcome::Failed(error) => {
            assert_eq!(
                error.downcast_ref::<InvocationError>().unwrap().0.status,
                17
            );
            assert!(!format!("{error:?}").contains("private invocation detail"));
        }
        other => panic!("expected failure, got {other:?}"),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn worker_serializes_calls_and_cleans_up_on_its_owner_thread() {
    let dir = tempfile::tempdir().unwrap();
    let path = library(&dir, None);
    unsafe {
        let observer = libloading::Library::new(&path).unwrap();
        let destroyed: libloading::Symbol<unsafe extern "C" fn() -> usize> =
            observer.get(b"fixture_destroyed\0").unwrap();
        let wrong_thread: libloading::Symbol<unsafe extern "C" fn() -> usize> =
            observer.get(b"fixture_wrong_thread\0").unwrap();
        let (mut worker, init) = NativeExtensionWorker::start(path, json!({})).await.unwrap();
        assert_eq!(init.status, 0);
        assert_eq!(
            worker.invoke(json!("increment")).await.unwrap().body,
            json!(1)
        );
        let failure = worker.invoke(json!("fail")).await.unwrap_err();
        assert_eq!(
            failure.downcast_ref::<InvocationError>().unwrap().0.status,
            17
        );
        assert_eq!(
            worker.invoke(json!("increment")).await.unwrap().body,
            json!(2)
        );
        worker.shutdown().await.unwrap();
        worker.shutdown().await.unwrap();
        assert_eq!(destroyed(), 1);
        assert_eq!(wrong_thread(), 0);
        assert!(worker.invoke(json!("increment")).await.is_err());
    }
}

#[tokio::test(flavor = "current_thread")]
async fn worker_cancellation_does_not_stop_a_native_call_or_block_runtime() {
    let dir = tempfile::tempdir().unwrap();
    let path = library(&dir, None);
    unsafe {
        let observer = libloading::Library::new(&path).unwrap();
        let started: libloading::Symbol<unsafe extern "C" fn() -> usize> =
            observer.get(b"fixture_started\0").unwrap();
        let destroyed: libloading::Symbol<unsafe extern "C" fn() -> usize> =
            observer.get(b"fixture_destroyed\0").unwrap();
        let wrong_thread: libloading::Symbol<unsafe extern "C" fn() -> usize> =
            observer.get(b"fixture_wrong_thread\0").unwrap();
        let (mut worker, _) = NativeExtensionWorker::start(path, json!({})).await.unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(100), worker.invoke(json!("slow")))
                .await
                .is_err()
        );
        assert_eq!(started(), 1);
        assert!(
            tokio::time::timeout(Duration::from_millis(30), worker.invoke(json!("increment")))
                .await
                .is_err()
        );
        assert!(
            tokio::time::timeout(Duration::from_millis(30), worker.shutdown())
                .await
                .is_err()
        );
        assert_eq!(destroyed(), 0);
        tokio::time::timeout(Duration::from_secs(3), worker.shutdown())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(started(), 1, "cancelled queued request must not execute");
        assert_eq!(destroyed(), 1);
        assert_eq!(wrong_thread(), 0);
    }
}

#[tokio::test]
async fn worker_reports_initialization_failure() {
    let dir = tempfile::tempdir().unwrap();
    let path = library(&dir, None);
    let error = match unsafe { NativeExtensionWorker::start(path, json!("fail")).await } {
        Ok(_) => panic!("expected initialization failure"),
        Err(error) => error,
    };
    assert_eq!(
        error
            .downcast_ref::<InitializationError>()
            .unwrap()
            .0
            .status,
        12
    );
    assert!(!format!("{error:?}").contains("private error"));
}

#[tokio::test(flavor = "current_thread")]
async fn cancelled_start_and_dropped_worker_release_instances() {
    let dir = tempfile::tempdir().unwrap();
    let path = library(&dir, None);
    unsafe {
        let observer = libloading::Library::new(&path).unwrap();
        let destroyed: libloading::Symbol<unsafe extern "C" fn() -> usize> =
            observer.get(b"fixture_destroyed\0").unwrap();
        let wrong_thread: libloading::Symbol<unsafe extern "C" fn() -> usize> =
            observer.get(b"fixture_wrong_thread\0").unwrap();

        assert!(tokio::time::timeout(
            Duration::from_millis(50),
            NativeExtensionWorker::start(path.clone(), json!("slow-init"))
        )
        .await
        .is_err());
        tokio::time::timeout(Duration::from_secs(3), async {
            while destroyed() != 1 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();

        let (worker, _) = NativeExtensionWorker::start(path, json!({})).await.unwrap();
        drop(worker);
        tokio::time::timeout(Duration::from_secs(3), async {
            while destroyed() != 2 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(wrong_thread(), 0);
    }
}

#[test]
fn initialization_failure_does_not_display_response_implicitly() {
    let dir = tempfile::tempdir().unwrap();
    let path = library(&dir, None);
    let error = match unsafe { NativeExtension::load(&path, &json!("fail")) } {
        Ok(_) => panic!("expected initialization failure"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("status 12"));
    assert!(!error.to_string().contains("private error"));
    assert!(!format!("{error:?}").contains("private error"));
    assert_eq!(
        error.downcast_ref::<InitializationError>().unwrap().0.body,
        json!({"message": "private error"})
    );
}

#[test]
fn releases_buffers_and_instances_even_on_invalid_responses() {
    let dir = tempfile::tempdir().unwrap();
    let path = library(&dir, None);
    // Keep an independent handle open to inspect fixture counters after drops.
    unsafe {
        let observer = libloading::Library::new(&path).unwrap();
        let freed: libloading::Symbol<unsafe extern "C" fn() -> usize> =
            observer.get(b"fixture_freed\0").unwrap();
        let destroyed: libloading::Symbol<unsafe extern "C" fn() -> usize> =
            observer.get(b"fixture_destroyed\0").unwrap();

        assert!(NativeExtension::load(&path, &json!("invalid-init")).is_err());
        assert_eq!(freed(), 1);
        assert_eq!(destroyed(), 1);
        assert!(NativeExtension::load(&path, &json!("null-instance")).is_err());
        assert_eq!(freed(), 2);
        assert_eq!(destroyed(), 1);
        let (mut instance, _) = NativeExtension::load(&path, &json!({})).unwrap();
        assert!(instance.invoke(&json!("invalid")).is_err());
        assert!(instance.invoke(&json!("oversized")).is_err());
        assert!(instance.invoke(&json!("null")).is_err());
        drop(instance);
        assert_eq!(freed(), 5);
        assert_eq!(destroyed(), 2);
    }
}

#[test]
fn rejects_unknown_abi_and_missing_symbols() {
    let dir = tempfile::tempdir().unwrap();
    let path = library(&dir, Some("wrong_version"));
    let error = match unsafe { NativeExtension::load(&path, &json!({})) } {
        Ok(_) => panic!("expected ABI mismatch"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("ABI version 2"));

    let other = tempfile::tempdir().unwrap();
    let path = library(&other, Some("missing_invoke"));
    let error = match unsafe { NativeExtension::load(&path, &json!({})) } {
        Ok(_) => panic!("expected missing symbol"),
        Err(error) => error,
    };
    assert!(error.to_string().contains("missing invoke symbol"));
}

#[cfg(unix)]
#[test]
fn c_library_uses_the_header() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!(
        "{}fixture{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    ));
    let shared_flag = if cfg!(target_os = "macos") {
        "-dynamiclib"
    } else {
        "-shared"
    };
    let output = Command::new("cc")
        .args([
            "-std=c11",
            shared_flag,
            "-fPIC",
            "tests/fixtures/native_extension.c",
            "-o",
        ])
        .arg(&path)
        .output()
        .expect("run C compiler");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let (mut extension, _) = unsafe { NativeExtension::load(&path, &json!({})).unwrap() };
    let result = extension.invoke(&json!({"action": "test"})).unwrap();
    assert_eq!(result.status, 0);
    assert_eq!(result.body, json!({"from": "C"}));
}
