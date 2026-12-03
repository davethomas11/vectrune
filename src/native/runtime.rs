//! Startup and shutdown of the native packages imported by a Rune application.

use super::{
    actions::{ActionDeclaration, ActionPlan, ActionRegistry},
    approval,
    contributions::{reserved_sections, Contributions},
    worker::NativeExtensionWorker,
};
use crate::{
    core::{get_app_type, is_identifier, AppState},
    packages::{self, NativeImport, NativePackage},
    rune_ast::RuneDocument,
};
use anyhow::{anyhow, ensure, Context, Result};
use serde_json::{Map, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

pub fn reject_unavailable(doc: &RuneDocument) -> Result<()> {
    ensure!(
        doc.native_imports.is_empty(),
        "Native packages are not available in this runtime"
    );
    Ok(())
}

struct Instance {
    owner: String,
    config: Value,
    receiver: Option<String>,
}

pub(crate) fn validate_document(doc: &RuneDocument) -> Result<()> {
    validate_app_type(doc)?;
    let instances = compile_instances(doc)?;
    super::source::validate_receivers(
        instances
            .values()
            .filter_map(|instance| instance.receiver.as_deref()),
        doc,
    )
}

fn validate_app_type(doc: &RuneDocument) -> Result<()> {
    ensure!(
        doc.native_imports.is_empty()
            || get_app_type(doc).is_some_and(|kind| kind.eq_ignore_ascii_case("REST")),
        "Native packages require a REST application"
    );
    Ok(())
}

fn config_value(value: &crate::rune_ast::Value) -> Result<Value> {
    use crate::rune_ast::Value as RuneValue;
    match value {
        RuneValue::Number(n)
            if n.fract() == 0.0 && *n >= i64::MIN as f64 && *n < -(i64::MIN as f64) =>
        {
            Ok(Value::from(*n as i64))
        }
        RuneValue::Number(n) => serde_json::Number::from_f64(*n)
            .map(Value::Number)
            .context("Native configuration numbers must be finite"),
        RuneValue::List(items) => Ok(Value::Array(
            items.iter().map(config_value).collect::<Result<_>>()?,
        )),
        RuneValue::Map(items) => Ok(Value::Object(
            items
                .iter()
                .map(|(key, value)| Ok((key.clone(), config_value(value)?)))
                .collect::<Result<_>>()?,
        )),
        _ => Ok(value.to_json()),
    }
}

fn compile_instances(doc: &RuneDocument) -> Result<BTreeMap<String, Instance>> {
    ActionPlan::compile_with_sources(
        &doc.native_imports
            .iter()
            .map(|import| ActionDeclaration {
                owner: import.syntax.owner.clone(),
                actions: import.syntax.actions.clone(),
            })
            .collect::<Vec<_>>(),
    )?;
    let mut sections = BTreeMap::new();
    for import in &doc.native_imports {
        for (kind, key) in &import.syntax.sections {
            let source = import.syntax.sources.contains(kind);
            ensure!(
                sections
                    .insert(kind, (&import.syntax.owner, key, source))
                    .is_none(),
                "Multiple native packages declare @{kind}"
            );
        }
    }
    let mut instances = BTreeMap::new();
    for section in &doc.sections {
        let Some((owner, key, source)) = section.path.first().and_then(|kind| sections.get(kind))
        else {
            continue;
        };
        let kind = &section.path[0];
        ensure!(
            section.path.len() == 2 && is_identifier(&section.path[1]),
            "@{kind} requires exactly one identifier as its instance name"
        );
        let name = &section.path[1];
        ensure!(
            section.series.is_empty() && section.records.is_empty(),
            "@{kind}/{name} accepts only key-value settings"
        );
        let receiver = if *source {
            Some(
                section
                    .kv
                    .get("receiver")
                    .and_then(crate::rune_ast::Value::as_str)
                    .filter(|name| is_identifier(name))
                    .with_context(|| format!("@{kind}/{name} requires a receiver job name"))?
                    .to_owned(),
            )
        } else {
            None
        };
        let settings = section
            .kv
            .iter()
            .filter(|(key, _)| !*source || key.as_str() != "receiver")
            .map(|(key, value)| Ok((key.clone(), config_value(value)?)))
            .collect::<Result<Map<_, _>>>()
            .with_context(|| format!("Invalid configuration in @{kind}/{name}"))?;
        let config = Value::Object(Map::from_iter([((*key).clone(), Value::Object(settings))]));
        ensure!(
            instances
                .insert(
                    name.clone(),
                    Instance {
                        owner: (*owner).clone(),
                        config,
                        receiver,
                    }
                )
                .is_none(),
            "Duplicate native extension instance `{name}`"
        );
    }
    Ok(instances)
}

pub(crate) struct Plan {
    project: Option<PathBuf>,
    imports: Vec<NativeImport>,
    instances: BTreeMap<String, Instance>,
}

impl Plan {
    /// Compile native declarations without loading libraries.
    pub(crate) fn compile(state: &AppState) -> Result<Self> {
        let imports = &state.doc.native_imports;
        validate_app_type(&state.doc)?;
        let project = if imports.is_empty() {
            None
        } else {
            let project = packages::project_root(&state.path)
                .context("Native package requires a project directory")?;
            ensure!(
                imports.iter().all(|import| import.project == project),
                "Native package imports must resolve within the application's project"
            );
            Some(project)
        };
        let instances = compile_instances(&state.doc)?;
        super::source::validate_receivers(
            instances
                .values()
                .filter_map(|instance| instance.receiver.as_deref()),
            &state.doc,
        )?;
        Ok(Self {
            project,
            imports: imports.clone(),
            instances,
        })
    }

    pub(crate) fn sources(&self) -> impl Iterator<Item = (&str, &str)> {
        self.instances.iter().filter_map(|(instance, config)| {
            config
                .receiver
                .as_deref()
                .map(|job| (instance.as_str(), job))
        })
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.imports.is_empty()
    }

    pub(crate) async fn start(self) -> Result<BTreeMap<String, Arc<ActionRegistry>>> {
        let mut instances = BTreeMap::new();
        if let Err(error) = self.start_instances(&mut instances).await {
            return Err(cleanup_failure(error, shutdown_instances(instances).await));
        }
        Ok(instances)
    }

    async fn start_instances(
        &self,
        instances: &mut BTreeMap<String, Arc<ActionRegistry>>,
    ) -> Result<()> {
        let Some(project) = &self.project else {
            return Ok(());
        };
        let home = packages::user_home().context("A home directory is required for native approvals")?;
        let approved = self
            .imports
            .iter()
            .map(|import| {
                let owner = &import.syntax.owner;
                let record = approval::resolve(&home, project, owner).with_context(|| {
                    format!("Native package `{owner}` requires project approval")
                })?;
                Ok((owner.as_str(), (import, record.library)))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;

        // Discover every approved provider before passing instance settings to any library.
        for (import, library) in approved.values() {
            verify_descriptor(library, &import.syntax)
                .await
                .with_context(|| {
                    format!("Cannot discover native package `{}`", import.syntax.owner)
                })?;
        }

        for (name, instance) in &self.instances {
            let (import, library) = &approved[instance.owner.as_str()];
            let mut registry = ActionPlan::compile_with_sources(&[ActionDeclaration {
                owner: instance.owner.clone(),
                actions: import.syntax.actions.clone(),
            }])?
            .into_registry();
            let (worker, _) = unsafe {
                NativeExtensionWorker::start_bounded(library.clone(), instance.config.clone(), 64)
                    .await
            }
            .with_context(|| {
                format!(
                    "Cannot initialize native instance `{name}` ({})",
                    instance.owner
                )
            })?;
            if let Err((error, mut worker)) = registry.attach(&instance.owner, worker) {
                return Err(cleanup_failure(error, worker.shutdown().await));
            }
            instances.insert(name.clone(), Arc::new(registry));
        }
        Ok(())
    }
}

async fn verify_descriptor(library: &Path, syntax: &NativePackage) -> Result<()> {
    // The caller has rechecked the operator's approval for this artifact.
    let (mut worker, _) = unsafe {
        NativeExtensionWorker::start(library.to_path_buf(), serde_json::json!({})).await
    }?;
    let discovery = Contributions::discover(&worker, reserved_sections(), &[]).await;
    let cleanup = worker.shutdown().await;
    let descriptor = match discovery {
        Ok(descriptor) => {
            cleanup?;
            descriptor
        }
        Err(error) => return Err(cleanup_failure(error, cleanup)),
    };
    ensure!(
        descriptor.execution == Some(1)
            && descriptor.owner == syntax.owner
            && descriptor.sections.len() == syntax.sections.len()
            && descriptor
                .sections
                .iter()
                .all(|section| syntax.sections.contains_key(section))
            && descriptor.sources.len() == syntax.sources.len()
            && descriptor
                .sources
                .iter()
                .all(|name| syntax.sources.contains(name))
            && descriptor.actions.len() == syntax.actions.len()
            && descriptor
                .actions
                .iter()
                .all(|action| syntax.actions.contains(action)),
        "Approved library does not match its native package manifest or execution protocol"
    );
    Ok(())
}

const SHUTDOWN_UNWRAP_TIMEOUT: Duration = Duration::from_secs(2);

pub(crate) async fn wait_for_exclusive<T>(
    mut shared: Arc<T>,
    timeout: Duration,
) -> std::result::Result<T, Arc<T>> {
    match Arc::try_unwrap(shared) {
        Ok(value) => return Ok(value),
        Err(still_shared) => shared = still_shared,
    }
    let deadline = Instant::now() + timeout;
    let mut attempts = 0u32;
    loop {
        if attempts < 4 {
            tokio::task::yield_now().await;
        } else {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(shared);
            }
            tokio::time::sleep(remaining.min(Duration::from_millis(5))).await;
        }
        attempts = attempts.saturating_add(1);
        match Arc::try_unwrap(shared) {
            Ok(value) => return Ok(value),
            Err(still_shared) => {
                if Instant::now() >= deadline {
                    return Err(still_shared);
                }
                shared = still_shared;
            }
        }
    }
}

pub(crate) async fn shutdown_instances(
    instances: BTreeMap<String, Arc<ActionRegistry>>,
) -> Result<()> {
    let mut failures = Vec::new();
    for (name, registry) in instances {
        let result = match wait_for_exclusive(registry, SHUTDOWN_UNWRAP_TIMEOUT).await {
            Ok(mut registry) => registry.shutdown().await,
            Err(_) => Err(anyhow!("Native instance still in use during shutdown")),
        };
        if let Err(error) = result {
            failures.push(format!("{name}: {error:#}"));
        }
    }
    ensure!(
        failures.is_empty(),
        "Native cleanup failed: {}",
        failures.join("; ")
    );
    Ok(())
}

pub(crate) fn cleanup_failure(error: anyhow::Error, cleanup: Result<()>) -> anyhow::Error {
    match cleanup {
        Ok(()) => error,
        Err(cleanup) => anyhow!("{error:#}; cleanup failed: {cleanup:#}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn wait_for_exclusive_waits_for_concurrent_drop() {
        let shared = Arc::new(42u32);
        let holder = Arc::clone(&shared);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            drop(holder);
        });
        let value = wait_for_exclusive(shared, Duration::from_millis(500))
            .await
            .expect("expected exclusive ownership after holder drops");
        assert_eq!(value, 42);
    }

    #[tokio::test]
    async fn wait_for_exclusive_times_out_when_still_held() {
        let shared = Arc::new(42u32);
        let _holder = Arc::clone(&shared);
        assert!(wait_for_exclusive(shared, Duration::from_millis(25))
            .await
            .is_err());
    }
}
