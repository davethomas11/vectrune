//! Experimental contribution discovery for an already authorized extension.

use crate::{
    native::actions::{ActionDeclaration, ActionPlan},
    native::worker::NativeExtensionWorker,
};
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub(crate) fn reserved_sections() -> &'static [String] {
    use std::sync::LazyLock;
    static SECTIONS: LazyLock<Vec<String>> = LazyLock::new(|| {
        [
            "Animation",
            "App",
            "Ascii3D",
            "AsciiMusic",
            "AsciiSprite",
            "AsciiTone",
            "Asset",
            "Authentication",
            "BackgroundJob",
            "Collection",
            "Component",
            "Content",
            "Controls",
            "Data",
            "DataSource",
            "Event",
            "Frontend",
            "GraphQL",
            "Hook",
            "Hooks",
            "I18N",
            "Intent",
            "Language",
            "Logic",
            "Map",
            "Memory",
            "MidiController",
            "Model",
            "Module",
            "Music",
            "Navigator",
            "NotFound",
            "Optimizer",
            "Page",
            "Palette",
            "Route",
            "Scene",
            "Schema",
            "SEO",
            "Setup",
            "SideMap",
            "Site",
            "Sound",
            "Sprite",
            "Style",
            "Test",
            "TestFixture",
            "TestSuite",
            "Texture",
            "Type",
            "Values",
            "View",
            "WebLLM",
            "WebSocket",
            "World",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect()
    });
    &SECTIONS
}

const MAX_CONTRIBUTIONS: usize = 64;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contributions {
    pub version: u32,
    pub owner: String,
    pub sections: Vec<String>,
    pub actions: Vec<String>,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub execution: Option<u32>,
}

fn section_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.as_bytes()[0].is_ascii_alphabetic()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

impl Contributions {
    /// Validate names against host-owned sections and actions. This does not
    /// authorize, load, or register an extension.
    pub fn parse(
        value: Value,
        reserved_sections: &[String],
        reserved_actions: &[String],
    ) -> Result<Self> {
        let contributions: Self =
            serde_json::from_value(value).context("invalid extension contributions")?;
        ensure!(
            contributions.version == 1,
            "unsupported contribution version"
        );
        ensure!(
            contributions.execution.is_none() || contributions.execution == Some(1),
            "unsupported extension execution protocol"
        );
        ensure!(
            contributions.sections.len() <= MAX_CONTRIBUTIONS
                && contributions.actions.len() <= MAX_CONTRIBUTIONS,
            "too many extension contributions"
        );
        ensure!(
            !contributions.sections.is_empty() || !contributions.actions.is_empty(),
            "extension has no contributions"
        );
        ensure!(
            crate::native::actions::component(&contributions.owner),
            "invalid extension owner"
        );
        let mut sections = BTreeSet::new();
        for section in &contributions.sections {
            ensure!(
                section_name(section),
                "invalid extension section `{section}`"
            );
            ensure!(
                !reserved_sections
                    .iter()
                    .any(|reserved| reserved.eq_ignore_ascii_case(section))
                    && sections.insert(section),
                "duplicate or reserved extension section `{section}`"
            );
        }
        let mut sources = BTreeSet::new();
        for source in &contributions.sources {
            ensure!(
                sections.contains(source) && sources.insert(source),
                "Unknown or duplicate native source section `{source}`"
            );
        }
        if !contributions.actions.is_empty() {
            ensure!(
                !contributions
                    .actions
                    .iter()
                    .any(|action| action.starts_with("extension.")
                        || action.starts_with("background.")),
                "extension and background namespaces are reserved by the host"
            );
            ActionPlan::compile(
                &[ActionDeclaration {
                    owner: contributions.owner.clone(),
                    actions: contributions.actions.clone(),
                }],
                reserved_actions,
            )?;
        }
        Ok(contributions)
    }

    /// The caller must independently authorize the library before creating
    /// the worker. Discovery itself executes unsandboxed extension code.
    pub async fn discover(
        worker: &NativeExtensionWorker,
        reserved_sections: &[String],
        reserved_actions: &[String],
    ) -> Result<Self> {
        let response = worker
            .invoke(json!({"version": 1, "action": "extension.describe", "input": null}))
            .await
            .context("extension contribution discovery failed")?;
        Self::parse(response.body, reserved_sections, reserved_actions)
    }
}
