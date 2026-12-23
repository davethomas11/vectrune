#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::io::{self, Write};
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

#[cfg(not(target_arch = "wasm32"))]
use anyhow::Context;
use anyhow::{ensure, Result};
#[cfg(not(target_arch = "wasm32"))]
use sha2::{Digest, Sha256};

use super::html_escape;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) const VECTORMETAL_RUNTIME: RuntimeBundle = RuntimeBundle::new(
    "vectormetal-runtime",
    include_str!("../../../runtime/vectormetal-graphics/web.js"),
);

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn publish_module(directory: &Path, url_prefix: &str, source: &str) -> Result<String> {
    publish_resource(directory, url_prefix, "vectormetal", source)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn publish_resource(
    directory: &Path,
    url_prefix: &str,
    kind: &str,
    source: &str,
) -> Result<String> {
    validate_url_prefix(url_prefix)?;
    let digest = format!("{:x}", Sha256::digest(source.as_bytes()));
    let filename = format!("{kind}.{digest}.js");
    write_asset(&directory.join(&filename), source.as_bytes())?;
    Ok(format!("{}/{filename}", url_prefix.trim_end_matches('/')))
}

fn validate_url_prefix(url_prefix: &str) -> Result<()> {
    ensure!(
        !url_prefix.is_empty()
            && !url_prefix.starts_with("//")
            && !url_prefix.contains(['\\', ':', '?', '#'])
            && !url_prefix
                .chars()
                .any(|c| c.is_control() || c.is_whitespace()),
        "--runtime-url requires a root-relative or page-relative URL directory"
    );
    Ok(())
}

pub(crate) struct RuntimeBundle {
    name: &'static str,
    pub(crate) source: &'static str,
}

impl RuntimeBundle {
    pub(crate) const fn new(name: &'static str, source: &'static str) -> Self {
        #[cfg(target_arch = "wasm32")]
        let source = {
            let _ = source;
            ""
        };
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

pub(super) struct SharedRuntime {
    pub(super) url: String,
    #[cfg(not(target_arch = "wasm32"))]
    path: PathBuf,
    #[cfg(not(target_arch = "wasm32"))]
    bytes: &'static [u8],
}

impl SharedRuntime {
    pub(super) fn new(bundle: &RuntimeBundle, _directory: &Path, url_prefix: &str) -> Result<Self> {
        validate_url_prefix(url_prefix)?;
        #[cfg(not(target_arch = "wasm32"))]
        let (bytes, digest) = {
            let bytes = bundle.source.as_bytes();
            (bytes, format!("{:x}", Sha256::digest(bytes)))
        };
        #[cfg(target_arch = "wasm32")]
        let digest = match bundle.name {
            "rune-web" => env!("RUNE_WEB_HASH"),
            "rune-pixel" => env!("RUNE_PIXEL_HASH"),
            "rune-sprite2d" => env!("RUNE_SPRITE2D_HASH"),
            "rune-pixel-3d" => env!("RUNE_PIXEL3D_HASH"),
            "rune-ascii-browser" => env!("RUNE_ASCII_HASH"),
            name => anyhow::bail!("No published browser runtime for {name}"),
        };
        let filename = format!("{}.{digest}.js", bundle.name);
        Ok(Self {
            url: format!("{}/{filename}", url_prefix.trim_end_matches('/')),
            #[cfg(not(target_arch = "wasm32"))]
            path: _directory.join(filename),
            #[cfg(not(target_arch = "wasm32"))]
            bytes,
        })
    }

    pub(super) fn export(self) -> Result<String> {
        #[cfg(not(target_arch = "wasm32"))]
        write_asset(&self.path, self.bytes)
            .with_context(|| format!("Cannot export browser runtime to {}", self.path.display()))?;
        Ok(self.url)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn write_asset(path: &Path, bytes: &[u8]) -> Result<()> {
    match fs::read(path) {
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

    let directory = path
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
    match file.persist_noclobber(path) {
        Ok(_) => Ok(()),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
            ensure!(
                fs::read(path)? == bytes,
                "Existing runtime asset has different contents"
            );
            Ok(())
        }
        Err(error) => Err(error.error.into()),
    }
}
