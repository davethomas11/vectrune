//! Git and local dependencies. Package installation never executes package code.
pub(crate) mod command;
mod git;
mod local;
mod manifest;
pub(crate) mod registry;
pub(crate) mod scaffold;
pub(crate) mod semver;

use anyhow::{bail, Context, Result};
pub(crate) use local::{LocalInstall, LocalSource};
pub(crate) use manifest::CommandArgument;
pub use manifest::{Dependency, NativePackage};
use manifest::{Lock, LockedPackage, Manifest};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

const MANIFEST: &str = "vectrune.toml";
const LOCKFILE: &str = "vectrune.lock";

pub(crate) fn user_home() -> Option<PathBuf> {
    #[cfg(windows)]
    let key = "USERPROFILE";
    #[cfg(not(windows))]
    let key = "HOME";
    std::env::var_os(key)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

pub(crate) fn global_project(home: &Path, create: bool) -> Result<PathBuf> {
    let base = home.canonicalize()?.join(".vectrune");
    let root = base.join("global");
    for directory in [&base, &root] {
        #[cfg(unix)]
        crate::native::approval::private_dir(directory, create).with_context(|| {
            format!(
                "Cannot use global package directory {}",
                directory.display()
            )
        })?;
        #[cfg(not(unix))]
        {
            if create {
                fs::create_dir_all(directory)?;
            }
            if !fs::symlink_metadata(directory)?.is_dir() {
                bail!(
                    "Global package path is not a directory: {}",
                    directory.display()
                );
            }
        }
    }
    Ok(root)
}

pub fn project_root(start: &Path) -> Option<PathBuf> {
    let start = start.canonicalize().ok()?;
    let start = if start.is_dir() {
        start.as_path()
    } else {
        start.parent()?
    };
    start
        .ancestors()
        .find(|dir| dir.join(MANIFEST).is_file() || local::has_project(dir))
        .map(Path::to_path_buf)
}

fn read_manifest(root: &Path) -> Result<Manifest> {
    read_manifest_file(&root.join(MANIFEST))
}

fn project_manifest(root: &Path) -> Result<Manifest> {
    match fs::symlink_metadata(root.join(MANIFEST)) {
        Ok(_) => read_manifest(root),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Manifest::default()),
        Err(error) => Err(error.into()),
    }
}

fn read_manifest_file(path: &Path) -> Result<Manifest> {
    let root = path
        .parent()
        .context("Package manifest must have a directory")?;
    let manifest: Manifest = toml::from_str(
        &fs::read_to_string(path).with_context(|| format!("Cannot read {}", path.display()))?,
    )
    .with_context(|| format!("Invalid {}", path.display()))?;
    manifest.validate()?;
    if let Some(package) = &manifest.package {
        if let Some(readme) = &package.readme {
            validate_metadata_file(root, readme, false)?;
        }
    }
    for path in manifest.exports.values() {
        validate_metadata_file(root, path, true)?;
    }
    if let Some(tool) = manifest
        .native
        .as_ref()
        .and_then(|native| native.tool.as_ref())
    {
        validate_metadata_file(root, &tool.entrypoint, true)?;
    }
    Ok(manifest)
}

fn validate_metadata_file(root: &Path, path: &str, rune: bool) -> Result<()> {
    let relative = Path::new(path);
    if path.is_empty()
        || path.contains('\\')
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
        || relative
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        bail!("Metadata path `{path}` must be relative and stay within the package");
    }
    if rune && relative.extension().and_then(|ext| ext.to_str()) != Some("rune") {
        bail!("Export `{path}` must be a .rune file");
    }
    let root = root.canonicalize()?;
    let file = root
        .join(relative)
        .canonicalize()
        .with_context(|| format!("Metadata file `{path}` does not exist"))?;
    if !file.starts_with(&root) || !file.is_file() {
        bail!("Metadata file `{path}` must be a file within the package");
    }
    Ok(())
}

fn read_lock(root: &Path) -> Result<Lock> {
    let path = root.join(LOCKFILE);
    let lock: Lock = toml::from_str(&fs::read_to_string(&path).with_context(|| {
        format!(
            "Cannot read {}; run `vectrune deps install`",
            path.display()
        )
    })?)
    .with_context(|| format!("Invalid {}", path.display()))?;
    lock.validate()?;
    Ok(lock)
}

fn require_matching(manifest: &Manifest, lock: &Lock) -> Result<()> {
    let locked: BTreeMap<_, _> = lock
        .packages
        .iter()
        .filter(|(name, _)| !name.contains('/'))
        .map(|(name, package)| (name.clone(), package.source.clone()))
        .collect();
    if manifest.dependencies != locked {
        bail!("Dependency manifest and lockfile differ; run `vectrune deps update`");
    }
    Ok(())
}

fn cache_path(root: &Path, version: u32, name: &str, digest: &str) -> PathBuf {
    let name = if version == 1 {
        name.to_string()
    } else {
        format!("p-{:x}", Sha256::digest(name.as_bytes()))
    };
    root.join(".vectrune")
        .join("packages")
        .join(format!("{name}-{digest}"))
}

/// Hash normalized relative paths and file bytes, rejecting links and special files.
fn tree_hash(root: &Path) -> Result<String> {
    let mut entries = Vec::new();
    for entry in crate::util::walk_dir_filtered(root, 1, |_| true) {
        let entry = entry?;
        let kind = entry.file_type();
        if !kind.is_file() && !kind.is_dir() {
            bail!(
                "Package contains a symlink or special file: {}",
                entry.path().display()
            );
        }
        let relative = entry.path().strip_prefix(root)?;
        let path = relative.to_str().context("Package paths must be UTF-8")?;
        if path.contains('\\') && cfg!(not(windows)) {
            bail!("Package paths cannot contain backslashes");
        }
        let path = path.replace('\\', "/");
        entries.push((path, entry.path().to_path_buf(), kind.is_dir()));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut hash = Sha256::new();
    for (name, path, is_dir) in entries {
        hash.update(if is_dir { b"D" } else { b"F" });
        hash.update((name.len() as u64).to_be_bytes());
        hash.update(name.as_bytes());
        if !is_dir {
            let mut file = fs::File::open(&path)?;
            hash.update(file.metadata()?.len().to_be_bytes());
            let mut buffer = [0; 65536];
            loop {
                let count = file.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                hash.update(&buffer[..count]);
            }
        }
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn check_package(
    root: &Path,
    version: u32,
    name: &str,
    package: &LockedPackage,
) -> Result<PathBuf> {
    let path = cache_path(root, version, name, &package.sha256);
    let metadata = fs::symlink_metadata(&path).with_context(|| {
        format!("Package `{name}` is not installed; run `vectrune deps install`")
    })?;
    if !metadata.file_type().is_dir() {
        bail!("Package `{name}` is not installed; run `vectrune deps install`");
    }
    if tree_hash(&path)? != package.sha256 {
        bail!("Package `{name}` failed integrity verification; remove its cache directory and reinstall");
    }
    Ok(path)
}

fn containing_package(base: &Path) -> Option<PathBuf> {
    base.ancestors()
        .find(|dir| {
            dir.parent().is_some_and(|parent| {
                parent.file_name().is_some_and(|name| name == "packages")
                    && parent
                        .parent()
                        .and_then(Path::file_name)
                        .is_some_and(|name| name == ".vectrune")
            })
        })
        .map(Path::to_path_buf)
}

pub fn is_installed_source(path: &Path) -> bool {
    containing_package(path).is_some()
}

pub fn package_owner(path: &Path) -> Option<PathBuf> {
    containing_package(path)
}

pub fn source_display_path(path: &Path) -> Option<String> {
    let package = containing_package(path)?;
    let name = package.file_name()?.to_str()?;
    let relative = path
        .strip_prefix(&package)
        .ok()?
        .to_str()?
        .replace('\\', "/");
    Some(format!("packages/{name}/{relative}"))
}

fn validate_cache(root: &Path) -> Result<()> {
    for path in [
        root.join(".vectrune"),
        root.join(".vectrune").join("packages"),
    ] {
        match fs::symlink_metadata(&path) {
            Ok(metadata) if !metadata.file_type().is_dir() => {
                bail!("Package cache path is not a directory: {}", path.display())
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeImport {
    pub project: PathBuf,
    pub package: PathBuf,
    pub syntax: NativePackage,
    pub(crate) local: Option<LocalSource>,
}

impl NativeImport {
    pub(crate) fn approved_library(
        &self,
        home: &Path,
    ) -> Result<crate::native::approval::Approval> {
        if let Some(source) = &self.local {
            local::approved_library(source, &self.syntax.owner)
        } else {
            crate::native::approval::resolve(home, &self.project, &self.syntax.owner)
        }
    }

    pub(crate) fn set_local_approval(&self, library: Option<(&Path, &str)>) -> Result<()> {
        let source = self.local.as_ref().expect("selected a local package");
        let approval = library
            .map(|(library, digest)| {
                crate::native::approval::Approval::prepare(
                    &self.project,
                    &self.syntax.owner,
                    library,
                    digest,
                )
            })
            .transpose()?;
        local::set_approval(source, approval)
    }
}

/// Resolve metadata without loading native code.
pub fn resolve_native_import(base: &Path, name: &str) -> Result<NativeImport> {
    resolve_native_import_from(base, name, None)
}

pub(crate) fn resolve_native_import_from(
    base: &Path,
    name: &str,
    context: Option<&LocalSource>,
) -> Result<NativeImport> {
    let package = resolve_package(base, name, context)?;
    let syntax = package.metadata()?.native
        .with_context(|| format!("Package `{name}` does not declare native syntax; use `pkg:{name}/path.rune` for Rune sources"))?;
    Ok(package.native(syntax))
}

/// Discover a tool locally, then in the user's global package project.
pub(crate) enum PackageTool {
    Native(NativeImport),
    Command(command::InstalledCommand),
}

pub(crate) fn find_tool(base: &Path, alias: &str) -> Result<Option<PackageTool>> {
    if manifest::validate_name(alias).is_err() || base.join(alias).exists() {
        return Ok(None);
    }
    if let Some(project) = project_root(base) {
        if local::find(&project, alias)?.is_some()
            || project_manifest(&project)?.dependencies.contains_key(alias)
        {
            return find_project_tool(&project, alias);
        }
    }
    if let Some(home) = user_home() {
        let root = home.join(".vectrune/global");
        if root.join(MANIFEST).is_file()
            || root
                .canonicalize()
                .is_ok_and(|root| local::has_project(&root))
        {
            let project = global_project(&home, false)?;
            if local::find(&project, alias)?.is_some()
                || project_manifest(&project)?.dependencies.contains_key(alias)
            {
                return find_project_tool(&project, alias);
            }
        }
    }
    Ok(None)
}

pub(crate) fn project_command(project: &Path, alias: &str) -> Result<command::InstalledCommand> {
    match find_project_tool(project, alias)? {
        Some(PackageTool::Command(command)) => Ok(command),
        _ => bail!("Dependency `{alias}` does not declare a [command]"),
    }
}

fn find_project_tool(project: &Path, alias: &str) -> Result<Option<PackageTool>> {
    let package = resolve_package(project, alias, None)?;
    let metadata = package.metadata()?;
    if let Some(spec) = metadata.command {
        return Ok(Some(PackageTool::Command(command::InstalledCommand {
            project: package.project,
            package: package.path,
            alias: alias.to_owned(),
            spec,
        })));
    }
    Ok(metadata
        .native
        .filter(|syntax| syntax.tool.is_some())
        .map(|syntax| PackageTool::Native(package.native(syntax))))
}

/// Resolve an explicit package source import without fetching or executing code.
pub fn resolve_import(base: &Path, import: &str) -> Result<PathBuf> {
    resolve_import_from(base, import, None).map(|(path, _)| path)
}

pub(crate) fn resolve_import_from(
    base: &Path,
    import: &str,
    context: Option<&LocalSource>,
) -> Result<(PathBuf, Option<LocalSource>)> {
    let (name, subpath) = import
        .split_once('/')
        .context("Package import must be `pkg:name/path.rune`")?;
    let relative = Path::new(subpath);
    if subpath.is_empty()
        || subpath.contains('\\')
        || relative
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        bail!("Package import path must contain only relative path components");
    }
    let package = resolve_package(base, name, context)?;
    if let Some(source) = &package.local {
        local::manifest(source)?;
    }
    let target = package
        .path
        .join(relative)
        .canonicalize()
        .with_context(|| format!("Package `{name}` does not contain `{subpath}`"))?;
    if !target.starts_with(&package.path) {
        bail!("Package import escapes its package");
    }
    Ok((target, package.local.or_else(|| context.cloned())))
}

struct ResolvedPackage {
    project: PathBuf,
    path: PathBuf,
    local: Option<LocalSource>,
}

impl ResolvedPackage {
    fn metadata(&self) -> Result<Manifest> {
        match &self.local {
            Some(source) => local::manifest(source),
            None => read_manifest(&self.path),
        }
    }

    fn native(self, syntax: NativePackage) -> NativeImport {
        NativeImport {
            project: self.project,
            package: self.path,
            syntax,
            local: self.local,
        }
    }
}

fn resolve_package(
    base: &Path,
    name: &str,
    context: Option<&LocalSource>,
) -> Result<ResolvedPackage> {
    manifest::validate_name(name)?;
    let parent = containing_package(base);
    let (root, manifest) = if let Some(parent) = &parent {
        let root = parent
            .parent()
            .and_then(Path::parent)
            .and_then(Path::parent)
            .context("Invalid package cache path")?
            .to_path_buf();
        let manifest = match context {
            Some(source) if source.root() == root => local::manifest(source)?,
            _ => read_manifest(&root)?,
        };
        (root, manifest)
    } else if let Some(source) = context {
        (source.root().to_path_buf(), local::manifest(source)?)
    } else {
        let project = project_root(base).context(
            "Package import needs a vectrune.toml or a local install in a parent directory",
        )?;
        if let Some(source) = local::find(&project, name)? {
            return Ok(ResolvedPackage {
                project,
                path: source.root().to_path_buf(),
                local: Some(source),
            });
        }
        let manifest = project_manifest(&project)?;
        (project, manifest)
    };
    validate_cache(&root)?;
    let lock = read_lock(&root)?;
    require_matching(&manifest, &lock)?;
    let key = if let Some(parent) = parent {
        let (parent_key, parent_package) = lock
            .packages
            .iter()
            .find(|(key, entry)| cache_path(&root, lock.version, key, &entry.sha256) == parent)
            .context("Importing package is not present in the lockfile")?;
        check_package(&root, lock.version, parent_key, parent_package)?;
        let package_manifest = read_manifest(&parent)?;
        let declared = package_manifest.dependencies.get(name).with_context(|| {
            format!("Package `{parent_key}` does not declare dependency `{name}`")
        })?;
        let key = format!("{parent_key}/{name}");
        let entry = lock.packages.get(&key).with_context(|| {
            format!("Dependency `{key}` is not locked; run `vectrune deps update`")
        })?;
        if &entry.source != declared {
            bail!("Dependency `{key}` differs from its manifest; run `vectrune deps update`");
        }
        key
    } else {
        name.to_string()
    };
    let package = lock
        .packages
        .get(&key)
        .with_context(|| format!("Unknown package `{key}`"))?;
    let package_root = check_package(&root, lock.version, &key, package)?.canonicalize()?;
    Ok(ResolvedPackage {
        project: context.map_or(root, |source| source.project.clone()),
        path: package_root,
        local: None,
    })
}

/// Confine relative imports made by installed packages to their own tree.
pub fn resolve_relative(base: &Path, import: &str) -> Result<PathBuf> {
    resolve_relative_in(base, import, containing_package(base).as_deref())
}

pub(crate) fn resolve_relative_from(
    base: &Path,
    import: &str,
    context: Option<&LocalSource>,
) -> Result<PathBuf> {
    match context {
        Some(source) => {
            let package = containing_package(base);
            resolve_relative_in(
                base,
                import,
                Some(package.as_deref().unwrap_or(source.root())),
            )
        }
        None => resolve_relative(base, import),
    }
}

fn resolve_relative_in(base: &Path, import: &str, package_root: Option<&Path>) -> Result<PathBuf> {
    let target = base.join(import);
    if let Some(package_root) = package_root {
        let package_root = package_root.canonicalize()?;
        let resolved = target
            .canonicalize()
            .with_context(|| format!("Cannot resolve import `{import}`"))?;
        if !resolved.starts_with(package_root) {
            bail!("Package import escapes its package");
        }
        return Ok(resolved);
    }
    Ok(target)
}

struct InspectedPackage {
    package: LockedPackage,
    metadata: Option<Manifest>,
    path: PathBuf,
}

fn inspect_package(root: &Path, name: &str) -> Result<InspectedPackage> {
    let segments: Vec<_> = name.split('/').collect();
    if segments.len() > 32 {
        bail!("Dependency path exceeds maximum depth");
    }
    for segment in &segments {
        manifest::validate_name(segment)?;
    }
    let root = root.canonicalize()?;
    validate_cache(&root)?;
    let mut manifest = read_manifest(&root)?;
    let lock = read_lock(&root)?;
    require_matching(&manifest, &lock)?;
    let mut key = String::new();
    let mut selected = None;
    for segment in segments {
        let declared = manifest
            .dependencies
            .get(segment)
            .with_context(|| format!("Dependency `{segment}` is not declared at `{key}`"))?;
        if !key.is_empty() {
            key.push('/');
        }
        key.push_str(segment);
        let package = lock
            .packages
            .get(&key)
            .with_context(|| format!("Unknown package `{key}`"))?;
        if &package.source != declared {
            bail!("Dependency `{key}` differs from its manifest; run `vectrune deps update`");
        }
        let path = check_package(&root, lock.version, &key, package)?;
        let metadata = if path.join(MANIFEST).exists() {
            Some(read_manifest(&path)?)
        } else {
            None
        };
        manifest = metadata.clone().unwrap_or_default();
        selected = Some(InspectedPackage {
            package: package.clone(),
            metadata,
            path,
        });
    }
    Ok(selected.expect("validated nonempty dependency path"))
}

/// Read declared metadata from an installed dependency after checking every
/// package and declaration along its alias path. This does not verify signatures.
pub fn info(root: &Path, name: &str) -> Result<serde_json::Value> {
    if !name.contains('/') {
        let root = root.canonicalize()?;
        if let Some(source) = local::find(&root, name)? {
            return Ok(serde_json::json!({
                "alias": name,
                "source": "local",
                "path": source.root(),
                "manifest_path": source.manifest,
                "manifest": local::manifest(&source)?,
            }));
        }
    }
    let inspected = inspect_package(root, name)?;
    let package = inspected.package;
    Ok(serde_json::json!({
        "alias": name,
        "commit": package.commit,
        "sha256": package.sha256,
        "signer": package.source.signer,
        "manifest": inspected.metadata
    }))
}

/// Inspect an installed package's artifact without loading or authorizing it.
///
/// The consumer supplies the independent binary pin. Cached-tree and artifact
/// checks are not an atomic filesystem snapshot and signatures are not
/// reverified here. Do not use this as a secure path-based loading grant.
#[allow(dead_code)]
pub fn inspect_native_artifact(
    root: &Path,
    name: &str,
    relative: &str,
    pin: &crate::native::artifact::ArtifactPin,
) -> Result<crate::native::artifact::ArtifactSnapshot> {
    let path = Path::new(relative);
    if relative.is_empty()
        || relative.contains('\\')
        || relative
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
        || path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        bail!("Native artifact path must contain only relative path components");
    }
    let inspected = inspect_package(root, name)?;
    let mut entry = inspected.path.clone();
    for component in path.components() {
        entry.push(component.as_os_str());
        let metadata = fs::symlink_metadata(&entry)
            .with_context(|| format!("Cannot inspect native artifact `{relative}`"))?;
        if metadata.file_type().is_symlink() {
            bail!("Native artifact path cannot contain symlinks");
        }
        if entry == inspected.path.join(path) {
            if !metadata.file_type().is_file() {
                bail!("Native artifact must be a regular file");
            }
        } else if !metadata.file_type().is_dir() {
            bail!("Native artifact parent must be a directory");
        }
    }
    let package_root = inspected.path.canonicalize()?;
    let artifact = package_root
        .join(path)
        .canonicalize()
        .with_context(|| format!("Cannot resolve native artifact `{relative}`"))?;
    if !artifact.starts_with(&package_root) || !artifact.is_file() {
        bail!("Native artifact must be a file within its package");
    }
    let file = fs::File::open(&artifact)
        .with_context(|| format!("Cannot open native artifact `{relative}`"))?;
    crate::native::artifact::verify(file, pin)
}

struct Installer<'a> {
    root: &'a Path,
    cache: PathBuf,
    version: u32,
    previous: Option<&'a Lock>,
    unlocked_root: Option<&'a str>,
    require_signed: bool,
    trusted_signers: &'a BTreeSet<String>,
    packages: BTreeMap<String, LockedPackage>,
    ancestors: Vec<(String, String, String)>,
}

impl Installer<'_> {
    fn resolve(mut self, manifest: &Manifest) -> Result<Lock> {
        for (name, source) in &manifest.dependencies {
            self.install(name, source)?;
        }
        Ok(Lock {
            version: self.version,
            packages: self.packages,
        })
    }

    fn install(&mut self, key: &str, source: &Dependency) -> Result<()> {
        if key.split('/').count() > 32 || self.packages.len() >= 256 {
            bail!("Dependency graph exceeds its depth or package limit at `{key}`");
        }
        if self.require_signed && source.signer.is_none() {
            bail!("Dependency `{key}` must declare a signer under the signature policy");
        }
        if !self.trusted_signers.is_empty() {
            let signer = source
                .signer
                .as_ref()
                .context("Signature policy requires a signer")?;
            if !self.trusted_signers.contains(&signer.to_ascii_uppercase()) {
                bail!("Dependency `{key}` declares a signer outside the consumer allowlist");
            }
        }
        let previous = self
            .previous
            .filter(|_| key.split('/').next() != self.unlocked_root);
        let previous = match previous {
            Some(lock) => {
                let entry = lock.packages.get(key).with_context(|| {
                    format!("Dependency `{key}` is not locked; run `vectrune deps update`")
                })?;
                if &entry.source != source {
                    bail!(
                        "Dependency `{key}` differs from its manifest; run `vectrune deps update`"
                    );
                }
                Some(entry.clone())
            }
            None => None,
        };
        // Signed dependencies are reverified on every install, even when cached.
        let installed = if source.signer.is_some() {
            None
        } else if let Some(entry) = &previous {
            let path = cache_path(self.root, self.version, key, &entry.sha256);
            match fs::symlink_metadata(&path) {
                Ok(_) => Some((
                    entry.clone(),
                    check_package(self.root, self.version, key, entry)?,
                )),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => return Err(error.into()),
            }
        } else {
            None
        };
        let (entry, path) = match installed {
            Some(installed) => installed,
            None => {
                let staged = tempfile::Builder::new()
                    .prefix(".install-")
                    .tempdir_in(&self.cache)?;
                let commit = git::extract(
                    source,
                    previous.as_ref().map(|p| p.commit.as_str()),
                    staged.path(),
                )
                .with_context(|| format!("Cannot install dependency `{key}`"))?;
                let digest = tree_hash(staged.path())?;
                if let Some(expected) = &previous {
                    if expected.commit != commit || expected.sha256 != digest {
                        bail!("Package `{key}` does not match the lockfile");
                    }
                }
                let entry = LockedPackage {
                    source: source.clone(),
                    commit,
                    sha256: digest,
                };
                let target = cache_path(self.root, self.version, key, &entry.sha256);
                match fs::symlink_metadata(&target) {
                    Ok(_) => {
                        check_package(self.root, self.version, key, &entry)?;
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        fs::rename(staged.path(), &target)?
                    }
                    Err(error) => return Err(error.into()),
                }
                (entry, target)
            }
        };
        if self
            .ancestors
            .iter()
            .any(|(url, commit, _)| url == &source.git && commit == &entry.commit)
        {
            let chain = self
                .ancestors
                .iter()
                .map(|(_, _, name)| name.as_str())
                .chain(std::iter::once(key))
                .collect::<Vec<_>>()
                .join(" -> ");
            bail!("Dependency cycle detected: {chain}");
        }
        let dependencies = if path.join(MANIFEST).exists() {
            read_manifest(&path)
                .with_context(|| format!("Invalid manifest in package `{key}`"))?
                .dependencies
        } else {
            BTreeMap::new()
        };
        if self.version == 1 && !dependencies.is_empty() {
            bail!("Version 1 lockfile cannot represent transitive dependencies; run `vectrune deps update`");
        }
        self.ancestors
            .push((source.git.clone(), entry.commit.clone(), key.to_string()));
        self.packages.insert(key.to_string(), entry);
        for (alias, dependency) in dependencies {
            self.install(&format!("{key}/{alias}"), &dependency)?;
        }
        self.ancestors.pop();
        Ok(())
    }
}

/// Install existing locked revisions, or resolve sources when creating/updating a lock.
pub fn install(root: &Path, update: bool, locked: bool) -> Result<()> {
    install_with_policy(root, update, locked, false)
}

/// Require a configured signer on every dependency edge when requested.
/// A transitive signer's identity is still selected by its parent package.
pub fn install_with_policy(
    root: &Path,
    update: bool,
    locked: bool,
    require_signed: bool,
) -> Result<()> {
    install_with_trusted_signers(root, update, locked, require_signed, &[])
}

/// Restrict every dependency to consumer-approved primary fingerprints.
/// A nonempty allowlist also requires signatures on every edge.
pub fn install_with_trusted_signers(
    root: &Path,
    update: bool,
    locked: bool,
    require_signed: bool,
    trusted_signers: &[String],
) -> Result<()> {
    let mut allowed = BTreeSet::new();
    for signer in trusted_signers {
        manifest::validate_fingerprint(signer).context("Invalid trusted signer")?;
        allowed.insert(signer.to_ascii_uppercase());
    }
    let root = root.canonicalize()?;
    let _guard = lock_mutations(&root)?;
    if !local::records(&root)?.is_empty() {
        anyhow::ensure!(
            !locked && !require_signed && allowed.is_empty(),
            "Remove local dependency records before installing with --locked or a signature policy"
        );
        if !root.join(MANIFEST).exists() {
            return Ok(());
        }
    }
    let manifest = read_manifest(&root)?;
    let lock_path = root.join(LOCKFILE);
    let existing = if lock_path.exists() {
        Some(read_lock(&root)?)
    } else {
        None
    };
    if locked && existing.is_none() {
        bail!("--locked requires an existing lockfile");
    }
    if !update {
        if let Some(lock) = &existing {
            require_matching(&manifest, lock)?;
        }
    }
    let cache = root.join(".vectrune").join("packages");
    fs::create_dir_all(&cache)?;
    let version = if update {
        2
    } else {
        existing.as_ref().map_or(2, |lock| lock.version)
    };
    let lock = Installer {
        root: &root,
        cache,
        version,
        previous: if update { None } else { existing.as_ref() },
        unlocked_root: None,
        require_signed: require_signed || !allowed.is_empty(),
        trusted_signers: &allowed,
        packages: BTreeMap::new(),
        ancestors: Vec::new(),
    }
    .resolve(&manifest)?;
    if !update && existing.as_ref().is_some_and(|existing| existing != &lock) {
        bail!(
            "Dependency lockfile graph differs from package manifests; run `vectrune deps update`"
        );
    }
    if existing.as_ref() != Some(&lock) {
        if locked {
            bail!("--locked prohibits lockfile changes");
        }
        persist(stage_toml(&root, &lock)?, &lock_path)?;
    }
    Ok(())
}

pub fn add(root: &Path, name: &str, dependency: Dependency) -> Result<()> {
    let root = root.canonicalize()?;
    let _guard = lock_mutations(&root)?;
    let manifest = with_dependency(&root, name, dependency)?;
    persist(stage_toml(&root, &manifest)?, &root.join(MANIFEST))
}

/// Add and install a catalog dependency, retaining all previously locked revisions.
pub(crate) fn add_installed(root: &Path, name: &str, dependency: Dependency) -> Result<()> {
    let root = root.canonicalize()?;
    let _guard = lock_mutations(&root)?;
    let lock_path = root.join(LOCKFILE);
    let previous = if lock_path.exists() {
        let lock = read_lock(&root)?;
        require_matching(&read_manifest(&root)?, &lock)?;
        Some(lock)
    } else {
        None
    };
    let manifest = with_dependency(&root, name, dependency)?;
    let cache = root.join(".vectrune/packages");
    fs::create_dir_all(&cache)?;
    let lock = Installer {
        root: &root,
        cache,
        version: 2,
        previous: previous.as_ref(),
        unlocked_root: Some(name),
        require_signed: false,
        trusted_signers: &BTreeSet::new(),
        packages: BTreeMap::new(),
        ancestors: Vec::new(),
    }
    .resolve(&manifest)?;
    if let Some(previous) = &previous {
        for (key, entry) in &previous.packages {
            if lock.packages.get(key) != Some(entry) {
                bail!("Previously locked dependency `{key}` changed; run `vectrune deps update`");
            }
        }
    }
    persist_dependency_files(&root, &manifest, &lock)
}

pub(crate) fn remove(root: &Path, alias: &str) -> Result<()> {
    manifest::validate_name(alias)?;
    let root = root.canonicalize()?;
    let _guard = lock_mutations(&root)?;
    if local::remove(&root, alias)? {
        return Ok(());
    }
    let mut manifest = project_manifest(&root)?;
    anyhow::ensure!(
        manifest.dependencies.remove(alias).is_some(),
        "Unknown dependency `{alias}`"
    );
    if root.join(LOCKFILE).exists() {
        let mut lock = read_lock(&root)?;
        let subtree = format!("{alias}/");
        lock.packages
            .retain(|key, _| key != alias && !key.starts_with(&subtree));
        persist_dependency_files(&root, &manifest, &lock)?;
    } else {
        persist(stage_toml(&root, &manifest)?, &root.join(MANIFEST))?;
    }
    Ok(())
}

pub(crate) fn installed(root: &Path) -> Result<Vec<String>> {
    let root = root.canonicalize()?;
    let manifest = project_manifest(&root)?;
    let lock = if root.join(LOCKFILE).exists() {
        Some(read_lock(&root)?)
    } else {
        None
    };
    let home = user_home();
    let mut rows = BTreeMap::new();
    for (alias, dependency) in manifest.dependencies {
        let entry = lock.as_ref().and_then(|lock| {
            let entry = lock
                .packages
                .get(&alias)
                .filter(|entry| entry.source == dependency)?;
            Some((lock.version, entry))
        });
        let mut status = String::from("not installed");
        if let Some((version, entry)) = entry {
            let path = cache_path(&root, version, &alias, &entry.sha256);
            if path.is_dir() {
                status = format!("installed {}", entry.commit);
                if let Ok(metadata) = read_manifest(&path) {
                    if let Some(native) = metadata.native {
                        let approved = home.as_ref().is_some_and(|home| {
                            crate::native::approval::resolve(home, &root, &native.owner).is_ok()
                        });
                        status.push_str(if approved {
                            ", approved"
                        } else {
                            ", approval required"
                        });
                    }
                }
            }
        }
        rows.insert(alias, format!("{} ({status})", dependency.git));
    }
    for (alias, record) in local::records(&root)? {
        let status = match read_manifest_file(&record.manifest) {
            Ok(metadata) => match metadata.native {
                Some(native)
                    if record
                        .approval
                        .as_ref()
                        .is_some_and(|approval| approval.verify(&root, &native.owner).is_ok()) =>
                {
                    "approved"
                }
                Some(_) => "approval required",
                None => "Rune",
            },
            Err(_) => "manifest unavailable",
        };
        let override_status = if rows.contains_key(&alias) {
            ", pinned dependency also declared"
        } else {
            ""
        };
        let details = format!(
            "{} (local, {status}{override_status})",
            record.manifest.display()
        );
        rows.insert(alias, details);
    }
    Ok(rows
        .into_iter()
        .map(|(alias, details)| format!("{alias}\t{details}"))
        .collect())
}

fn persist_dependency_files(root: &Path, manifest: &Manifest, lock: &Lock) -> Result<()> {
    let manifest_path = root.join(MANIFEST);
    let lock_path = root.join(LOCKFILE);
    let next_manifest = stage_toml(root, manifest)?;
    let next_lock = stage_toml(root, lock)?;
    let previous_manifest = if manifest_path.exists() {
        let mut backup = tempfile::NamedTempFile::new_in(root)?;
        std::io::copy(&mut fs::File::open(&manifest_path)?, &mut backup)?;
        Some(backup)
    } else {
        None
    };
    persist(next_manifest, &manifest_path)?;
    if let Err(error) = persist(next_lock, &lock_path) {
        match previous_manifest {
            Some(backup) => persist(backup, &manifest_path),
            None => fs::remove_file(&manifest_path).map_err(Into::into),
        }
        .context("Cannot restore the previous dependency manifest")?;
        return Err(error);
    }
    Ok(())
}

fn lock_mutations(root: &Path) -> Result<fs::File> {
    validate_cache(root)?;
    let directory = root.join(".vectrune");
    fs::create_dir_all(&directory)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(directory.join("dependencies.lock"))?;
    lock.lock()
        .context("Cannot lock project dependency files")?;
    Ok(lock)
}

fn with_dependency(root: &Path, name: &str, dependency: Dependency) -> Result<Manifest> {
    manifest::validate_name(name)?;
    dependency.validate()?;
    let path = root.join(MANIFEST);
    let mut manifest = if path.exists() {
        read_manifest(root)?
    } else {
        Manifest::default()
    };
    if manifest.dependencies.contains_key(name) {
        bail!("Dependency `{name}` already exists");
    }
    if local::records(root)?
        .get(name)
        .is_some_and(|record| !record.overrides_pinned)
    {
        bail!(
            "Local dependency `{name}` already exists; remove it before adding the Git dependency"
        );
    }
    manifest.dependencies.insert(name.to_string(), dependency);
    Ok(manifest)
}

fn stage_toml(root: &Path, value: &impl serde::Serialize) -> Result<tempfile::NamedTempFile> {
    let contents = toml::to_string_pretty(value)?;
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    file.write_all(contents.as_bytes())?;
    Ok(file)
}

fn persist(file: tempfile::NamedTempFile, path: &Path) -> Result<()> {
    file.persist(path)
        .map_err(|error| error.error)
        .with_context(|| format!("Cannot write {}", path.display()))?;
    Ok(())
}

/// Read the selected revision's declared name without running package code.
pub fn dependency_name(source: &Dependency) -> Result<String> {
    let staged = tempfile::tempdir()?;
    git::extract(source, None, staged.path()).context("Cannot discover dependency name")?;
    if staged.path().join(MANIFEST).exists() {
        let manifest = read_manifest(staged.path())?;
        if let Some(native) = manifest.native {
            return Ok(native.owner);
        }
        if let Some(package) = manifest.package {
            return Ok(package.name);
        }
    }
    let repository = source
        .git
        .split_once("://")
        .unwrap()
        .1
        .trim_end_matches('/');
    let (_, name) = repository
        .rsplit_once('/')
        .context("Pass --name to set the dependency alias")?;
    let name = name
        .strip_suffix(".git")
        .unwrap_or(name)
        .to_ascii_lowercase();
    manifest::validate_name(&name).context("Pass --name to set the dependency alias")?;
    Ok(name)
}
