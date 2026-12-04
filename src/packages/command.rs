//! Operator approval for an installed package's command declaration.

pub(crate) use super::manifest::PackageCommand as CommandSpec;
use super::{manifest, persist, user_home};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub(crate) struct InstalledCommand {
    pub project: PathBuf,
    pub package: PathBuf,
    pub alias: String,
    pub spec: CommandSpec,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ApprovedCommand {
    package: PathBuf,
    spec: manifest::PackageCommand,
    pub executable: PathBuf,
    pub sha256: String,
}

pub(crate) fn inspect(executable: &Path) -> Result<(PathBuf, String)> {
    ensure!(executable.is_absolute(), "Pass an absolute executable path");
    let path = executable
        .canonicalize()
        .context("Cannot resolve executable")?;
    let metadata = fs::metadata(&path)?;
    ensure!(metadata.is_file(), "Executable must be a regular file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        ensure!(
            metadata.permissions().mode() & 0o111 != 0,
            "File is not executable"
        );
    }
    let mut file = fs::File::open(&path).context("Cannot open executable")?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 65_536];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    Ok((path, format!("{:x}", digest.finalize())))
}

fn approval_path(project: &Path, alias: &str, create: bool) -> Result<PathBuf> {
    ensure!(
        cfg!(any(target_os = "macos", target_os = "linux")),
        "Package commands currently run on macOS and Linux"
    );
    manifest::validate_name(alias)?;
    let home = user_home()
        .context("A home directory is required for command approvals")?
        .canonicalize()?;
    let base = home.join(".vectrune");
    let directory = base.join("command-approvals");
    crate::native::approval::private_dir(&base, create)?;
    crate::native::approval::private_dir(&directory, create)?;
    let project = project.canonicalize()?;
    let key = Sha256::digest(project.as_os_str().as_encoded_bytes());
    Ok(directory.join(format!("{key:x}-{alias}.json")))
}

impl InstalledCommand {
    pub fn approve(&self, executable: &Path, expected: &str) -> Result<ApprovedCommand> {
        let (executable, sha256) = inspect(executable)?;
        ensure!(
            sha256.eq_ignore_ascii_case(expected),
            "Executable SHA-256 does not match the approved digest"
        );
        let path = approval_path(&self.project, &self.alias, true)?;
        let record = ApprovedCommand {
            package: self.package.clone(),
            spec: self.spec.clone(),
            executable,
            sha256,
        };
        let mut file = tempfile::NamedTempFile::new_in(path.parent().expect("approval directory"))?;
        file.write_all(&serde_json::to_vec(&record)?)?;
        file.as_file().sync_all()?;
        persist(file, &path)?;
        Ok(record)
    }

    pub fn approval(&self) -> Result<ApprovedCommand> {
        let record = || -> Result<ApprovedCommand> {
            let path = approval_path(&self.project, &self.alias, false)?;
            let metadata = fs::symlink_metadata(&path)?;
            ensure!(metadata.is_file(), "Invalid executable approval record");
            Ok(serde_json::from_slice(&fs::read(path)?)?)
        };
        let record = record().with_context(|| {
            format!(
                "Run `vectrune command approve {} /absolute/executable` in this installation scope",
                self.alias
            )
        })?;
        ensure!(
            record.package == self.package && record.spec == self.spec,
            "Package command changed; approve it again"
        );
        let (path, digest) = inspect(&record.executable)?;
        ensure!(
            record.executable == path && record.sha256 == digest,
            "Approved executable changed; approve it again"
        );
        Ok(record)
    }
}

pub(crate) fn revoke(project: &Path, alias: &str) -> Result<()> {
    fs::remove_file(approval_path(project, alias, false)?).context("Cannot revoke command approval")
}
