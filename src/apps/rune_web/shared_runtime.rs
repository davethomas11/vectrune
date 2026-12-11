use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};

use super::html_escape;

pub(crate) struct RuntimeBundle {
    name: &'static str,
    pub(crate) source: &'static str,
}

impl RuntimeBundle {
    pub(crate) const fn new(name: &'static str, source: &'static str) -> Self {
        Self { name, source }
    }

    pub(crate) fn publish(&self, directory: &Path, url_prefix: &str) -> Result<String> {
        SharedRuntime::new(self, directory, url_prefix)?.export()
    }

    pub(crate) fn game_script_tag(
        &self,
        runtime: Option<(&Path, &str)>,
        script: &str,
    ) -> Result<String> {
        let mut html = String::new();
        if let Some((directory, url_prefix)) = runtime {
            let url = html_escape(&self.publish(directory, url_prefix)?);
            html.push_str(&format!("<script src=\"{url}\"></script>\n"));
        }
        html.push_str(&format!("<script>{script}</script>"));
        Ok(html)
    }
}

pub(super) struct SharedRuntime<'a> {
    pub(super) url: String,
    path: PathBuf,
    bytes: &'a [u8],
}

impl<'a> SharedRuntime<'a> {
    pub(super) fn new(
        bundle: &'a RuntimeBundle,
        directory: &Path,
        url_prefix: &str,
    ) -> Result<Self> {
        ensure!(
            !url_prefix.is_empty()
                && !url_prefix.starts_with("//")
                && !url_prefix.contains(['\\', ':', '?', '#'])
                && !url_prefix
                    .chars()
                    .any(|c| c.is_control() || c.is_whitespace()),
            "--runtime-url requires a root-relative or page-relative URL directory"
        );
        let bytes = bundle.source.as_bytes();
        let digest = Sha256::digest(bytes);
        let filename = format!("{}.{digest:x}.js", bundle.name);
        Ok(Self {
            url: format!("{}/{filename}", url_prefix.trim_end_matches('/')),
            path: directory.join(filename),
            bytes,
        })
    }

    pub(super) fn export(self) -> Result<String> {
        self.write_asset()
            .with_context(|| format!("Cannot export browser runtime to {}", self.path.display()))?;
        Ok(self.url)
    }

    fn write_asset(&self) -> Result<()> {
        let bytes = self.bytes;
        match fs::read(&self.path) {
            Ok(existing) => {
                ensure!(
                    existing == bytes,
                    "Existing runtime asset has different contents"
                );
                return Ok(());
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }

        let directory = self
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(directory)?;
        #[cfg(unix)]
        let mut file = {
            use std::os::unix::fs::PermissionsExt;
            tempfile::Builder::new()
                .permissions(fs::Permissions::from_mode(0o666))
                .tempfile_in(directory)?
        };
        #[cfg(not(unix))]
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        file.write_all(bytes)?;
        match file.persist_noclobber(&self.path) {
            Ok(_) => Ok(()),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                ensure!(
                    fs::read(&self.path)? == bytes,
                    "Existing runtime asset has different contents"
                );
                Ok(())
            }
            Err(error) => Err(error.error.into()),
        }
    }
}
