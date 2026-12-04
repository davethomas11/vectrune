use super::{
    lock_mutations, manifest, persist, project_manifest, read_manifest_file, user_home, Manifest,
    MANIFEST,
};
use crate::native::approval::Approval;
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LocalSource {
    pub project: PathBuf,
    pub alias: String,
    pub manifest: PathBuf,
}

impl LocalSource {
    pub fn root(&self) -> &Path {
        self.manifest.parent().expect("local manifest has a parent")
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LocalRecord {
    pub manifest: PathBuf,
    pub overrides_pinned: bool,
    pub approval: Option<Approval>,
}

fn record_path(home: &Path, project: &Path) -> PathBuf {
    let hash = Sha256::digest(project.as_os_str().as_encoded_bytes());
    home.join(".vectrune/local-dependencies")
        .join(format!("{hash:x}.json"))
}

pub(super) fn has_project(project: &Path) -> bool {
    user_home()
        .and_then(|home| home.canonicalize().ok())
        .is_some_and(|home| record_path(&home, project).is_file())
}

fn path(project: &Path, create: bool) -> Result<Option<PathBuf>> {
    let Some(home) = user_home() else {
        ensure!(
            !create,
            "A home directory is required for local dependencies"
        );
        return Ok(None);
    };
    let home = match home.canonicalize() {
        Ok(home) => home,
        Err(error) if !create && error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).context("Cannot resolve user home"),
    };
    let path = record_path(&home, project);
    if !create {
        match fs::symlink_metadata(&path) {
            Ok(metadata) => ensure!(metadata.is_file(), "Invalid local dependency record"),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        }
    }
    let base = home.join(".vectrune");
    for directory in [&base, &base.join("local-dependencies")] {
        #[cfg(unix)]
        crate::native::approval::private_dir(directory, create)?;
        #[cfg(not(unix))]
        {
            if create {
                fs::create_dir_all(directory)?;
            }
            ensure!(
                fs::symlink_metadata(directory)?.is_dir(),
                "Invalid local dependency store"
            );
        }
    }
    Ok(Some(path))
}

pub(super) fn records(project: &Path) -> Result<BTreeMap<String, LocalRecord>> {
    let Some(path) = path(project, false)? else {
        return Ok(BTreeMap::new());
    };
    match fs::read(&path) {
        Ok(data) => serde_json::from_slice(&data)
            .with_context(|| format!("Invalid local dependency records in {}", path.display())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(error) => Err(error).with_context(|| format!("Cannot read {}", path.display())),
    }
}

fn save(project: &Path, records: &BTreeMap<String, LocalRecord>) -> Result<()> {
    let path = path(project, !records.is_empty())?.context("Local dependency store is missing")?;
    if records.is_empty() {
        fs::remove_file(path)?;
        return Ok(());
    }
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    file.write_all(&serde_json::to_vec(records)?)?;
    file.as_file().sync_all()?;
    persist(file, &path)
}

pub(crate) struct LocalInstall {
    source: LocalSource,
    pub owner: Option<String>,
    pub library: Option<PathBuf>,
}

impl LocalInstall {
    pub(crate) fn prepare(
        project: &Path,
        input: &Path,
        manifest: Option<&Path>,
        library: Option<&Path>,
        alias: Option<&str>,
    ) -> Result<Self> {
        let input = input
            .canonicalize()
            .with_context(|| format!("Cannot find {}", input.display()))?;
        let (manifest, library) = if input.is_dir() {
            ensure!(
                manifest.is_none(),
                "--manifest is for a shared library passed as PATH"
            );
            (input.join(MANIFEST), library.map(Path::to_path_buf))
        } else {
            ensure!(
                input.is_file(),
                "Use a package directory or shared library as PATH"
            );
            ensure!(
                library.is_none(),
                "Pass the library as PATH or with --library"
            );
            let manifest =
                manifest.context("Pass --manifest for a direct shared library install")?;
            (manifest.to_path_buf(), Some(input))
        };
        let manifest = manifest
            .canonicalize()
            .context("Cannot resolve package manifest")?;
        let metadata = read_manifest_file(&manifest)?;
        let owner = metadata.native.map(|native| native.owner);
        match (&owner, &library) {
            (Some(_), None) => bail!("This package declares [native]; pass --library PATH"),
            (None, Some(_)) => {
                bail!("A shared library requires a package manifest declaring [native]")
            }
            _ => {}
        }
        let alias = alias
            .map(str::to_owned)
            .or_else(|| owner.clone())
            .or_else(|| metadata.package.map(|package| package.name))
            .or_else(|| {
                manifest
                    .parent()?
                    .file_name()?
                    .to_str()
                    .map(str::to_ascii_lowercase)
            })
            .context("Pass --name to set the dependency alias")?;
        manifest::validate_name(&alias)?;
        Ok(Self {
            source: LocalSource {
                project: project.canonicalize()?,
                alias,
                manifest,
            },
            owner,
            library,
        })
    }

    pub(crate) fn save(self, digest: Option<&str>, override_existing: bool) -> Result<String> {
        let LocalSource {
            project,
            alias,
            manifest,
        } = self.source;
        let _guard = lock_mutations(&project)?;
        let mut records = records(&project)?;
        let previous = records.get(&alias);
        let overrides_pinned =
            override_existing || previous.is_some_and(|record| record.overrides_pinned);
        ensure!(
            overrides_pinned
                || !project_manifest(&project)?
                    .dependencies
                    .contains_key(&alias),
            "Dependency `{alias}` is already declared; pass --override to test this checkout"
        );
        ensure!(
            override_existing || previous.is_none_or(|record| record.manifest == manifest),
            "Local dependency `{alias}` already points to another checkout; pass --override to replace it"
        );
        let approval = match (self.owner, self.library, digest) {
            (Some(owner), Some(library), Some(expected)) => {
                Some(Approval::prepare(&project, &owner, &library, expected)?)
            }
            (None, None, None) => None,
            _ => bail!("Native installs require library approval"),
        };
        records.insert(
            alias.clone(),
            LocalRecord {
                manifest,
                overrides_pinned,
                approval,
            },
        );
        save(&project, &records)?;
        Ok(alias)
    }
}

pub(super) fn find(project: &Path, alias: &str) -> Result<Option<LocalSource>> {
    let Some(record) = records(project)?.remove(alias) else {
        return Ok(None);
    };
    ensure!(
        record.manifest.is_absolute() && record.manifest.parent().is_some(),
        "Invalid local dependency manifest path for `{alias}`"
    );
    ensure!(
        record.overrides_pinned || !project_manifest(project)?.dependencies.contains_key(alias),
        "Local dependency `{alias}` conflicts with the project manifest; reinstall with --override or remove the local record"
    );
    Ok(Some(LocalSource {
        project: project.to_path_buf(),
        alias: alias.to_owned(),
        manifest: record.manifest,
    }))
}

pub(super) fn manifest(source: &LocalSource) -> Result<Manifest> {
    read_manifest_file(&source.manifest)
        .with_context(|| format!("Cannot read local dependency `{}`", source.alias))
}

pub(super) fn remove(project: &Path, alias: &str) -> Result<bool> {
    let mut records = records(project)?;
    if records.remove(alias).is_none() {
        return Ok(false);
    }
    save(project, &records)?;
    Ok(true)
}

fn record_for<'a>(
    source: &LocalSource,
    records: &'a mut BTreeMap<String, LocalRecord>,
) -> Result<&'a mut LocalRecord> {
    records
        .get_mut(&source.alias)
        .filter(|record| record.manifest == source.manifest)
        .context("The local dependency changed; resolve it again")
}

pub(super) fn approved_library(source: &LocalSource, owner: &str) -> Result<Approval> {
    let mut records = records(&source.project)?;
    let approval = record_for(source, &mut records)?.approval.take().context(
        "Local library approval is missing; rerun `vectrune deps install PATH` with the library",
    )?;
    approval.verify(&source.project, owner)?;
    Ok(approval)
}

pub(super) fn set_approval(source: &LocalSource, approval: Option<Approval>) -> Result<()> {
    let _guard = lock_mutations(&source.project)?;
    let mut records = records(&source.project)?;
    let record = record_for(source, &mut records)?;
    ensure!(
        approval.is_some() || record.approval.is_some(),
        "Local library approval is missing"
    );
    record.approval = approval;
    save(&source.project, &records)
}
