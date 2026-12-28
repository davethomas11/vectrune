use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[serde(default = "manifest_version")]
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<Package>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compatibility: Option<Compatibility>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub exports: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native: Option<NativePackage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<PackageCommand>,
    #[serde(default)]
    pub dependencies: BTreeMap<String, Dependency>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PackageCommand {
    pub program: String,
    pub description: String,
    pub args: Vec<CommandArgument>,
    pub timeout_ms: u64,
    pub max_output_bytes: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum CommandArgument {
    Literal(String),
    Option(CommandOption),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CommandOption {
    pub option: String,
}

impl PackageCommand {
    fn validate(&self) -> Result<()> {
        use anyhow::ensure;
        validate_name(&self.program)?;
        ensure!(
            !self.description.trim().is_empty(),
            "Package command requires a description"
        );
        ensure!(
            (1..=300_000).contains(&self.timeout_ms),
            "Command timeout_ms must be 1–300000"
        );
        ensure!(
            (1..=8 * 1024 * 1024).contains(&self.max_output_bytes),
            "Command max_output_bytes must be 1–8388608"
        );
        ensure!(
            self.args.len() <= 128,
            "A package command supports at most 128 arguments"
        );
        for argument in &self.args {
            match argument {
                CommandArgument::Literal(text) => {
                    ensure!(
                        !text.contains('\0') && text.len() <= 16_384,
                        "Invalid literal command argument"
                    );
                }
                CommandArgument::Option(option) => {
                    validate_name(&option.option)?;
                    ensure!(
                        !matches!(option.option.as_str(), "help" | "version"),
                        "Reserved command option"
                    );
                    ensure!(
                        option.option.as_bytes()[0].is_ascii_lowercase(),
                        "Command options must start with a lowercase letter"
                    );
                }
            }
        }
        Ok(())
    }
}

/// Inert syntax advertised by a native package. The approved library must
/// report the same sections and actions before any instances are initialized.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativePackage {
    pub owner: String,
    pub actions: Vec<String>,
    /// Maps each section kind to the ABI configuration field for its settings.
    pub sections: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<PackageTool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageTool {
    pub entrypoint: String,
    pub description: String,
    pub section: String,
    pub options: BTreeMap<String, String>,
}

impl NativePackage {
    fn validate(&self) -> Result<()> {
        anyhow::ensure!(
            !self.sections.is_empty(),
            "Native package needs at least one section"
        );
        crate::native::contributions::Contributions::parse(
            serde_json::json!({
                "version": 1,
                "owner": self.owner,
                "sections": self.sections.keys().collect::<Vec<_>>(),
                "actions": self.actions,
                "sources": self.sources,
                "execution": 1,
            }),
            crate::native::contributions::reserved_sections(),
            &[],
        )?;
        anyhow::ensure!(
            !self.actions.is_empty() || !self.sources.is_empty(),
            "Native package needs an action or a source"
        );
        for key in self.sections.values() {
            anyhow::ensure!(
                crate::native::actions::component(key),
                "Invalid native configuration key `{key}`"
            );
        }
        if let Some(tool) = &self.tool {
            let (section, instance) = tool.section.split_once('/').ok_or_else(|| {
                anyhow::anyhow!("Native tool requires a contributed section instance")
            })?;
            anyhow::ensure!(
                self.sections.contains_key(section) && crate::core::is_identifier(instance),
                "Native tool requires a contributed section instance"
            );
            anyhow::ensure!(
                !tool.description.trim().is_empty() && !tool.options.is_empty(),
                "Native tool requires a description and options"
            );
            let mut settings = std::collections::BTreeSet::new();
            for (option, setting) in &tool.options {
                anyhow::ensure!(
                    crate::native::actions::component(option)
                        && !matches!(option.as_str(), "help" | "no-browser"),
                    "Invalid or reserved tool option `{option}`"
                );
                anyhow::ensure!(
                    crate::core::is_identifier(setting) && settings.insert(setting),
                    "Invalid or duplicate tool setting `{setting}`"
                );
            }
        }
        Ok(())
    }
}

fn manifest_version() -> u32 {
    1
}

impl Default for Manifest {
    fn default() -> Self {
        Self {
            version: manifest_version(),
            package: None,
            compatibility: None,
            exports: BTreeMap::new(),
            native: None,
            command: None,
            dependencies: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub name: String,
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub readme: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Compatibility {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vectrune: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub app_types: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dependency {
    pub git: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rev: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signer: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lock {
    pub version: u32,
    pub packages: BTreeMap<String, LockedPackage>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockedPackage {
    #[serde(flatten)]
    pub source: Dependency,
    pub commit: String,
    pub sha256: String,
}

pub fn validate_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.len() > 64
        || !name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_')
    {
        bail!("Package names must contain only lowercase letters, digits, `-`, or `_`");
    }
    Ok(())
}

fn hex(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

pub fn validate_fingerprint(fingerprint: &str) -> Result<()> {
    if !(fingerprint.len() == 40 || fingerprint.len() == 64)
        || !fingerprint.bytes().all(|c| c.is_ascii_hexdigit())
    {
        bail!("Signer must be a full 40- or 64-character OpenPGP primary key fingerprint");
    }
    Ok(())
}

impl Dependency {
    pub fn validate(&self) -> Result<()> {
        if let Some(fingerprint) = &self.signer {
            validate_fingerprint(fingerprint)?;
        }
        let url = &self.git;
        if !(url.starts_with("https://") || url.starts_with("ssh://") || url.starts_with("file://"))
            || url
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || c == '?' || c == '#')
        {
            bail!("Git URL must use https://, ssh://, or file:// and contain no whitespace, query, or fragment");
        }
        let authority = url
            .split_once("://")
            .unwrap()
            .1
            .split('/')
            .next()
            .unwrap_or("");
        if url.starts_with("https://") && (authority.is_empty() || authority.contains('@')) {
            bail!("HTTPS Git URLs must have a host and must not contain credentials");
        }
        if url.starts_with("file://") && !(authority.is_empty() || authority == "localhost") {
            bail!("File Git URLs must refer to a local absolute path without credentials");
        }
        if url.starts_with("ssh://")
            && (authority.is_empty()
                || authority.split('@').next().unwrap_or("").contains(':')
                    && authority.contains('@'))
        {
            bail!("SSH Git URLs must have a host and must not contain passwords");
        }
        if url.starts_with("ssh://") {
            let host = authority.rsplit('@').next().unwrap_or("");
            if host.is_empty() || authority.matches('@').count() > 1 {
                bail!("SSH Git URLs must include a host");
            }
        }
        match (&self.tag, &self.rev) {
            (Some(tag), None)
                if !tag.is_empty()
                    && !tag.starts_with('-')
                    && !tag.starts_with('/')
                    && !tag.ends_with('/')
                    && !tag.ends_with('.')
                    && !tag.contains("..")
                    && !tag.contains("//")
                    && tag
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c)) =>
            {
                Ok(())
            }
            (None, Some(rev)) if hex(rev, 40) || hex(rev, 64) => Ok(()),
            _ => bail!("Specify exactly one valid tag or full lowercase Git commit revision"),
        }
    }
}

impl Manifest {
    pub fn validate(&self) -> Result<()> {
        if self.version != 1 {
            bail!("Unsupported dependency manifest version {}", self.version);
        }
        if let Some(package) = &self.package {
            validate_name(&package.name)?;
            super::semver::Version::parse(&package.version)
                .map_err(|error| anyhow::anyhow!("Invalid package version: {error}"))?;
            for (name, value) in [
                ("description", &package.description),
                ("license", &package.license),
                ("repository", &package.repository),
                ("readme", &package.readme),
            ] {
                if value.as_ref().is_some_and(|value| value.trim().is_empty()) {
                    bail!("Package {name} must not be empty");
                }
            }
            if package
                .authors
                .iter()
                .chain(&package.keywords)
                .any(|s| s.trim().is_empty())
            {
                bail!("Package authors and keywords must not contain empty values");
            }
        }
        if let Some(compatibility) = &self.compatibility {
            if let Some(version) = &compatibility.vectrune {
                super::semver::VersionReq::parse(version).map_err(|error| {
                    anyhow::anyhow!("Invalid Vectrune compatibility requirement: {error}")
                })?;
            }
            if compatibility
                .hosts
                .iter()
                .chain(&compatibility.app_types)
                .any(|s| s.trim().is_empty())
            {
                bail!("Compatibility hosts and app_types must not contain empty values");
            }
        }
        if let Some(native) = &self.native {
            native.validate()?;
        }
        if let Some(command) = &self.command {
            anyhow::ensure!(
                self.native
                    .as_ref()
                    .is_none_or(|native| native.tool.is_none()),
                "[command] and [native.tool] both claim the package alias"
            );
            command.validate()?;
        }
        for name in self.exports.keys() {
            validate_name(name)?;
        }
        for (name, source) in &self.dependencies {
            validate_name(name)?;
            source.validate()?;
        }
        Ok(())
    }
}

impl Lock {
    pub fn validate(&self) -> Result<()> {
        if self.version != 1 && self.version != 2 {
            bail!("Unsupported dependency lockfile version {}", self.version);
        }
        for (name, package) in &self.packages {
            if self.version == 1 {
                validate_name(name)?;
            } else {
                for part in name.split('/') {
                    validate_name(part)?;
                }
                if name.split('/').count() > 32 {
                    bail!("Dependency path exceeds maximum depth");
                }
            }
            package.source.validate()?;
            if !(hex(&package.commit, 40) || hex(&package.commit, 64)) || !hex(&package.sha256, 64)
            {
                bail!("Invalid lockfile hashes for package `{name}`");
            }
        }
        Ok(())
    }
}
