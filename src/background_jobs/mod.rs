//! Experimental background jobs for supervised native HTTP applications.

pub mod action_queue;
pub mod queue;
pub mod receivers;
pub mod runtime;

use crate::{
    builtins::Context as RuneContext,
    core::{get_app_type, strict_steps::StrictSteps, AppState},
    rune_ast::Value,
    service_supervisor::{run_interval, FailurePolicy, Supervisor, TaskEvent, TaskOutcome},
};
use anyhow::{bail, ensure, Context, Result};
use std::{collections::HashSet, sync::mpsc::Receiver, time::Duration};
use tokio::{net::TcpListener, task::JoinSet};

enum Mode {
    Once,
    Interval(Duration),
}

pub struct Job {
    name: String,
    mode: Mode,
    failure: FailurePolicy,
    steps: StrictSteps,
}

pub fn compile(state: &AppState) -> Result<Vec<Job>> {
    compile_inner(state, false)
}

/// Receiver declarations must already be validated by background_jobs::receivers::compile.
fn compile_with_receivers(state: &AppState) -> Result<Vec<Job>> {
    compile_inner(state, true)
}

fn compile_inner(state: &AppState, allow_receivers: bool) -> Result<Vec<Job>> {
    let mut jobs = Vec::new();
    let mut names = HashSet::new();
    for section in state
        .doc
        .sections
        .iter()
        .filter(|s| s.path.first().is_some_and(|p| p == "BackgroundJob"))
    {
        ensure!(
            section.path.len() == 2 && !section.path[1].trim().is_empty(),
            "@BackgroundJob requires exactly one name"
        );
        let name = &section.path[1];
        ensure!(
            names.insert(name.clone()),
            "duplicate @BackgroundJob/{name}"
        );
        let kind = get_app_type(&state.doc).unwrap_or_default();
        ensure!(
            kind.eq_ignore_ascii_case("REST") || kind.eq_ignore_ascii_case("GRAPHQL"),
            "@BackgroundJob/{name} requires a REST or GraphQL app"
        );
        if allow_receivers && section.kv.get("mode").and_then(Value::as_str) == Some("receiver") {
            continue;
        }
        ensure!(
            section
                .kv
                .keys()
                .all(|key| matches!(key.as_str(), "mode" | "interval_ms" | "on_failure")),
            "@BackgroundJob/{name} has an unknown setting"
        );
        ensure!(
            section.series.keys().all(|key| key == "run") && section.records.is_empty(),
            "@BackgroundJob/{name} only supports a run block"
        );
        let mode = match section.kv.get("mode").and_then(Value::as_str) {
            Some("once") => {
                ensure!(
                    !section.kv.contains_key("interval_ms"),
                    "@BackgroundJob/{name}: once mode cannot specify interval_ms"
                );
                Mode::Once
            }
            Some("interval") => {
                let millis = match section.kv.get("interval_ms") {
                    Some(Value::Number(n))
                        if n.is_finite() && *n >= 1.0 && *n <= 86_400_000.0 && n.fract() == 0.0 =>
                    {
                        *n as u64
                    }
                    _ => bail!(
                        "@BackgroundJob/{name}: interval_ms must be an integer from 1 to 86400000"
                    ),
                };
                Mode::Interval(Duration::from_millis(millis))
            }
            _ => bail!("@BackgroundJob/{name}: mode must be once or interval"),
        };
        let failure = match section.kv.get("on_failure") {
            None => FailurePolicy::StopService,
            Some(Value::String(value)) if value == "stop" => FailurePolicy::StopService,
            Some(Value::String(value)) if value == "continue" => FailurePolicy::ReportAndContinue,
            _ => bail!("@BackgroundJob/{name}: on_failure must be stop or continue"),
        };
        let steps = section
            .series
            .get("run")
            .context(format!("@BackgroundJob/{name} requires a run block"))?;
        let steps =
            StrictSteps::compile(steps).with_context(|| format!("@BackgroundJob/{name}"))?;
        steps
            .validate_state(state)
            .with_context(|| format!("@BackgroundJob/{name}"))?;
        jobs.push(Job {
            name: name.clone(),
            mode,
            failure,
            steps,
        });
    }
    Ok(jobs)
}

pub struct Prepared {
    pub label: String,
    pub listener: TcpListener,
    pub state: AppState,
    pub jobs: Vec<Job>,
    pub runtime: runtime::Runtime,
}

fn report(event: TaskEvent) -> Result<()> {
    let detail = match event.outcome {
        TaskOutcome::Completed => return Ok(()),
        TaskOutcome::Failed(error) => format!("{error:#}"),
        TaskOutcome::Panicked => "task panicked".into(),
        TaskOutcome::Aborted => "task aborted during shutdown".into(),
    };
    if event.policy == FailurePolicy::StopService {
        bail!("background job {} failed: {detail}", event.name);
    }
    eprintln!(
        "background job {} failed and was stopped: {detail}",
        event.name
    );
    Ok(())
}

/// Supervise jobs and servers until failure, Ctrl-C or a watch event.
pub async fn run(prepared: Vec<Prepared>, watcher: Option<&Receiver<()>>) -> Result<bool> {
    run_with_router(prepared, watcher, |_, router| Ok(router)).await
}

pub async fn run_with_router(
    prepared: Vec<Prepared>,
    watcher: Option<&Receiver<()>>,
    configure: impl Fn(&TcpListener, axum::Router) -> Result<axum::Router>,
) -> Result<bool> {
    use crate::native::runtime::cleanup_failure;

    let mut active = Vec::new();
    let result = async {
        let mut running = Vec::new();
        for app in prepared {
            let Prepared {
                label,
                listener,
                state,
                jobs,
                runtime,
            } = app;
            let mut sources = Vec::new();
            let bindings = if runtime.is_empty() {
                None
            } else {
                let mut runtime = runtime
                    .start(state.clone())
                    .await
                    .with_context(|| format!("cannot start {label}"))?;
                let bindings = runtime.route_bindings();
                sources = std::mem::take(&mut runtime.sources);
                active.push(runtime);
                Some(bindings)
            };
            running.push((label, listener, state, jobs, bindings, sources));
        }
        run_started(running, watcher, configure).await
    }
    .await;
    let mut cleanup = Ok(());
    for runtime in active {
        if let Err(error) = runtime.shutdown().await {
            cleanup = Err(cleanup_failure(error, cleanup));
        }
    }
    match result {
        Ok(restart) => cleanup.map(|()| restart),
        Err(error) => Err(cleanup_failure(error, cleanup)),
    }
}

type RunningApp = (
    String,
    TcpListener,
    AppState,
    Vec<Job>,
    Option<std::sync::Arc<crate::native::dispatch::RouteBindings>>,
    Vec<runtime::SourceJob>,
);

async fn run_started(
    prepared: Vec<RunningApp>,
    watcher: Option<&Receiver<()>>,
    configure: impl Fn(&TcpListener, axum::Router) -> Result<axum::Router>,
) -> Result<bool> {
    let (shutdown, _) = tokio::sync::broadcast::channel::<()>(1);
    let mut servers = JoinSet::new();
    let mut supervisor = Supervisor::new();
    // Build all routers before spawning any job; REST/GraphQL initialization
    // populates shared app state during router construction.
    let mut ready = Vec::new();
    for (label, listener, state, jobs, bindings, sources) in prepared {
        let router = if let Some(bindings) = &bindings {
            crate::apps::rest::build_rest_router_with_extension_bindings(
                state.clone(),
                bindings.clone(),
            )
            .await
            .with_context(|| format!("cannot start {}", label))?
        } else if jobs.is_empty() {
            crate::apps::build_app_router(state.clone()).await
        } else if get_app_type(&state.doc).is_some_and(|kind| kind.eq_ignore_ascii_case("REST")) {
            crate::apps::rest::build_rest_router_for_jobs(state.clone())
                .await
                .with_context(|| format!("cannot start {}", label))?
        } else {
            crate::apps::build_app_router(state.clone()).await
        };
        let router = configure(&listener, router)?;
        ready.push((label, listener, state, jobs, router, bindings, sources));
    }
    for (label, listener, state, jobs, router, bindings, sources) in ready {
        crate::util::log(
            crate::util::LogLevel::Info,
            &format!("{} listening on http://{}", label, listener.local_addr()?),
        );
        let mut stop = shutdown.subscribe();
        servers.spawn(async move {
            axum::serve(listener, router)
                .with_graceful_shutdown(async move {
                    let _ = stop.recv().await;
                })
                .await
        });
        for source in sources {
            source.spawn(
                &label,
                &mut supervisor,
                state.clone(),
                bindings.clone().expect("native source bindings"),
            )?;
        }
        for job in jobs {
            let name = format!("{}/{}", label, job.name);
            let state = state.clone();
            supervisor.spawn(&name, job.failure, move |stop| async move {
                let execute = || async {
                    let mut context = RuneContext::new();
                    job.steps.execute_async(&state, &mut context).await?;
                    Ok(())
                };
                match job.mode {
                    Mode::Once => {
                        if stop.is_requested() {
                            Ok(())
                        } else {
                            execute().await
                        }
                    }
                    Mode::Interval(delay) => run_interval(stop, delay, |_| execute()).await,
                }
            })?;
        }
    }
    let (restart, mut result) = loop {
        tokio::select! {
            event = supervisor.next_event() => {
                if let Err(error) = report(event) { break (false, Err(error)); }
            }
            server = servers.join_next() => break (false, match server {
                Some(Ok(Err(error))) => Err(error.into()),
                Some(Err(error)) => Err(error.into()),
                _ => Err(anyhow::anyhow!("an application server stopped unexpectedly")),
            }),
            signal = tokio::signal::ctrl_c() => break (false, signal.context("cannot listen for Ctrl-C")),
            _ = async {
                let rx = watcher.expect("watcher exists");
                loop {
                    if rx.try_recv().is_ok() { break; }
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            }, if watcher.is_some() => break (true, Ok(())),
        }
    };
    let _ = shutdown.send(());
    let drain_servers = async {
        if tokio::time::timeout(Duration::from_secs(2), async {
            while servers.join_next().await.is_some() {}
        })
        .await
        .is_err()
        {
            servers.abort_all();
            while servers.join_next().await.is_some() {}
        }
    };
    let (events, ()) = tokio::join!(supervisor.shutdown(Duration::from_secs(2)), drain_servers);
    for event in events {
        if let Err(error) = report(event) {
            if result.is_ok() {
                result = Err(error);
            } else {
                eprintln!("{error:#}");
            }
        }
    }
    result?;
    Ok(restart)
}
