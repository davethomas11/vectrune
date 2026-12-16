//! Combine core receiver jobs with the native package workers for an HTTP app.

use super::{queue::ExecutionOutcome, receivers, Job};
use crate::{
    core::{get_app_type, AppState},
    native::{
        dispatch::RouteBindings,
        runtime::{cleanup_failure, shutdown_instances, wait_for_exclusive, Plan},
        source,
    },
    service_supervisor::{FailurePolicy, Supervisor},
};
use anyhow::{anyhow, ensure, Context, Result};
use std::{collections::BTreeMap, sync::Arc, time::Duration};

pub struct Runtime {
    native: Plan,
    receivers: Vec<receivers::Receiver>,
    sources: Vec<SourceJob>,
}

impl Runtime {
    /// Preflight app declarations before binding any listeners.
    pub fn compile(state: &AppState) -> Result<(Self, Vec<Job>)> {
        crate::apps::rune_web::compile_vectormetal_modules(&state.doc)
            .context("invalid VectorMetal modules")?;
        let native = Plan::compile(state)?;
        let mut receivers = receivers::compile(&state.doc).context("invalid jobs")?;
        ensure!(
            receivers.is_empty()
                || get_app_type(&state.doc).is_some_and(|kind| kind.eq_ignore_ascii_case("REST")),
            "Receiver jobs require a REST application"
        );
        let jobs = if receivers.is_empty() {
            super::compile(state)
        } else {
            super::compile_with_receivers(state)
        }
        .context("invalid jobs")?;
        let sources = native
            .sources()
            .map(|(instance, name)| {
                let index = receivers
                    .iter()
                    .position(|job| job.name == name)
                    .expect("native source receiver was validated");
                SourceJob {
                    instance: instance.to_owned(),
                    receiver: receivers.remove(index),
                }
            })
            .collect();
        Ok((
            Self {
                native,
                receivers,
                sources,
            },
            jobs,
        ))
    }

    pub fn is_empty(&self) -> bool {
        self.native.is_empty() && self.receivers.is_empty()
    }

    pub(super) async fn start(self, state: AppState) -> Result<Active> {
        let bindings = Arc::new(RouteBindings {
            instances: self.native.start().await?,
            receivers: BTreeMap::new(),
        });
        match receivers::start(self.receivers, state, &bindings).await {
            Ok(receivers) => Ok(Active {
                bindings,
                receivers,
                sources: self.sources,
            }),
            Err(error) => Err(cleanup_failure(error, shutdown_bindings(bindings).await)),
        }
    }
}

pub(super) struct Active {
    bindings: Arc<RouteBindings>,
    receivers: receivers::StartedReceivers,
    pub(super) sources: Vec<SourceJob>,
}

impl Active {
    pub(super) fn route_bindings(&self) -> Arc<RouteBindings> {
        Arc::new(RouteBindings {
            instances: self.bindings.instances.clone(),
            receivers: self.receivers.queues.clone(),
        })
    }

    pub(super) async fn shutdown(self) -> Result<()> {
        let receiver_result = self.receivers.shutdown().await;
        let native_result = shutdown_bindings(self.bindings).await;
        match receiver_result {
            Ok(()) => native_result,
            Err(error) => Err(cleanup_failure(error, native_result)),
        }
    }
}

pub(super) struct SourceJob {
    instance: String,
    receiver: receivers::Receiver,
}

impl SourceJob {
    pub(super) fn spawn(
        self,
        label: &str,
        supervisor: &mut Supervisor,
        state: AppState,
        bindings: Arc<RouteBindings>,
    ) -> Result<()> {
        let name = format!("{label}/{}", self.receiver.name);
        let registry = Arc::clone(&bindings.instances[&self.instance]);
        supervisor.spawn(
            &name,
            FailurePolicy::StopService,
            move |mut stop| async move {
                while !stop.is_requested() {
                    let event = source::poll(&registry)
                        .await
                        .context("native source poll failed")?;
                    if stop.is_requested() {
                        break;
                    }
                    let Some(event) = event else {
                        tokio::select! {
                            _ = stop.requested() => break,
                            _ = tokio::time::sleep(Duration::from_millis(25)) => {}
                        }
                        continue;
                    };
                    let outcome = tokio::time::timeout(
                        Duration::from_secs(60),
                        self.receiver
                            .execute(state.clone(), Arc::clone(&bindings), event),
                    )
                    .await
                    .context("native source handler timed out")?;
                    ensure!(
                        matches!(outcome, ExecutionOutcome::Acknowledged(_)),
                        "native source handler did not acknowledge the event"
                    );
                    source::acknowledge(&registry)
                        .await
                        .context("native source acknowledgement failed")?;
                }
                Ok(())
            },
        )
    }
}

async fn shutdown_bindings(bindings: Arc<RouteBindings>) -> Result<()> {
    let bindings = wait_for_exclusive(bindings, Duration::from_secs(2))
        .await
        .map_err(|_| anyhow!("Native bindings still in use during shutdown"))?;
    shutdown_instances(bindings.instances).await
}
