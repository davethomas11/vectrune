//! Project-scoped, operator-controlled native artifact approval.

use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAX_BYTES: usize = 128 * 1024 * 1024;
const MAX_RECORD: u64 = 16 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    version: u8,
    project: PathBuf,
    owner: String,
    pub library: PathBuf,
    pub sha256: String,
    os: String,
    arch: String,
}

fn project_path(project: &Path) -> Result<PathBuf> {
    let path = project
        .canonicalize()
        .context("cannot resolve project directory")?;
    ensure!(path.is_dir(), "project must be a directory");
    Ok(path)
}

/// Inspect bytes without loading native code.
pub fn inspect(library: &Path) -> Result<(PathBuf, String)> {
    let path = library
        .canonicalize()
        .context("cannot resolve native library")?;
    let mut file = fs::File::open(&path).context("cannot open native library")?;
    ensure!(
        file.metadata()?.is_file(),
        "native library must be a regular file"
    );
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    let mut length = 0usize;
    loop {
        let n = file.read(&mut buf).context("cannot read native library")?;
        if n == 0 {
            break;
        }
        length = length
            .checked_add(n)
            .context("native artifact size overflow")?;
        ensure!(length <= MAX_BYTES, "native artifact exceeds size limit");
        hash.update(&buf[..n]);
    }
    ensure!(length > 0, "native artifact is empty");
    Ok((path, format!("{:x}", hash.finalize())))
}

#[cfg(unix)]
pub(crate) fn private_dir(path: &Path, create: bool) -> Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    unsafe extern "C" {
        fn geteuid() -> u32;
    }
    if create && !path.exists() {
        let mut builder = fs::DirBuilder::new();
        builder.mode(0o700);
        match builder.create(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error).context("cannot create approval directory"),
        }
    }
    let metadata = fs::symlink_metadata(path).context("cannot inspect approval directory")?;
    ensure!(
        metadata.is_dir() && !metadata.file_type().is_symlink(),
        "approval directory must not be a symlink"
    );
    ensure!(
        metadata.uid() == unsafe { geteuid() } && metadata.mode() & 0o077 == 0,
        "approval directory must be owned by the current user and private"
    );
    Ok(())
}

#[cfg(not(unix))]
pub(crate) fn private_dir(_path: &Path, _create: bool) -> Result<()> {
    anyhow::bail!("native approval is not yet supported on this platform")
}

fn store(home: &Path, project: &Path, create: bool) -> Result<PathBuf> {
    let home = home.canonicalize().context("cannot resolve user home")?;
    let base = home.join(".vectrune");
    let directory = base.join("native-approvals");
    ensure!(
        !directory.starts_with(project),
        "approval store must be outside the project"
    );
    private_dir(&base, create)?;
    private_dir(&directory, create)?;
    Ok(directory)
}

fn record_path(directory: &Path, project: &Path, owner: &str) -> Result<PathBuf> {
    ensure!(
        super::actions::component(owner),
        "invalid native package owner"
    );
    let text = project.to_str().context("project path must be UTF-8")?;
    let hash = Sha256::digest(text.as_bytes());
    Ok(directory.join(format!("{hash:x}-{owner}.json")))
}

/// Approve one library for the project and native package owner.
pub fn approve(
    home: &Path,
    project: &Path,
    owner: &str,
    library: &Path,
    expected: &str,
) -> Result<Approval> {
    let approval = Approval::prepare(project, owner, library, expected)?;
    let directory = store(home, &approval.project, true)?;
    let path = record_path(&directory, &approval.project, owner)?;
    let data = serde_json::to_vec(&approval)?;
    ensure!(data.len() as u64 <= MAX_RECORD, "approval record too large");
    let mut temp =
        tempfile::NamedTempFile::new_in(&directory).context("cannot create approval record")?;
    temp.write_all(&data)?;
    temp.as_file().sync_all()?;
    temp.persist(&path)
        .map_err(|error| error.error)
        .context("cannot save approval record")?;
    Ok(approval)
}

impl Approval {
    pub(crate) fn prepare(
        project: &Path,
        owner: &str,
        library: &Path,
        expected: &str,
    ) -> Result<Self> {
        ensure!(
            cfg!(unix),
            "native approval is not yet supported on this platform"
        );
        ensure!(
            super::actions::component(owner),
            "invalid native package owner"
        );
        ensure!(
            expected.len() == 64 && expected.bytes().all(|c| c.is_ascii_hexdigit()),
            "expected SHA-256 must contain 64 hexadecimal characters"
        );
        let project = project_path(project)?;
        let (library, sha256) = inspect(library)?;
        ensure!(
            sha256.eq_ignore_ascii_case(expected),
            "native library SHA-256 does not match the operator's digest"
        );
        Ok(Self {
            version: 1,
            project,
            owner: owner.to_owned(),
            library,
            sha256,
            os: std::env::consts::OS.into(),
            arch: std::env::consts::ARCH.into(),
        })
    }

    pub(crate) fn verify(&self, project: &Path, owner: &str) -> Result<()> {
        ensure!(
            self.version == 1
                && self.project == project
                && self.owner == owner
                && self.os == std::env::consts::OS
                && self.arch == std::env::consts::ARCH,
            "approval does not match this project or platform"
        );
        let (library, digest) = inspect(&self.library)?;
        ensure!(
            library == self.library && digest == self.sha256,
            "approved library changed; new operator approval required"
        );
        Ok(())
    }
}

/// Read and recheck an approval. This does not close the later loader path race.
pub fn resolve(home: &Path, project: &Path, owner: &str) -> Result<Approval> {
    let project = project_path(project)?;
    let directory = store(home, &project, false)?;
    let path = record_path(&directory, &project, owner)?;
    let metadata =
        fs::symlink_metadata(&path).context("no native library approval for this project")?;
    ensure!(
        metadata.is_file() && !metadata.file_type().is_symlink() && metadata.len() <= MAX_RECORD,
        "invalid approval record"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        unsafe extern "C" {
            fn geteuid() -> u32;
        }
        ensure!(
            metadata.uid() == unsafe { geteuid() } && metadata.mode() & 0o077 == 0,
            "approval record must be owned by the current user and private"
        );
    }
    let file = fs::File::open(&path).context("cannot open approval record")?;
    let mut data = Vec::new();
    file.take(MAX_RECORD + 1)
        .read_to_end(&mut data)
        .context("cannot read approval record")?;
    ensure!(data.len() as u64 <= MAX_RECORD, "approval record too large");
    let approval: Approval = serde_json::from_slice(&data).context("invalid approval record")?;
    approval.verify(&project, owner)?;
    Ok(approval)
}

pub fn revoke(home: &Path, project: &Path, owner: &str) -> Result<()> {
    let project = project_path(project)?;
    let directory = store(home, &project, false)?;
    fs::remove_file(record_path(&directory, &project, owner)?)
        .context("cannot revoke project approval")?;
    Ok(())
}
