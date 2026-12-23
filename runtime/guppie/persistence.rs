//! Native JSON persistence for an explicitly selected game state.
use anyhow::{bail, ensure, Context, Result};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAX_SAVE_BYTES: u64 = 65_536;

pub struct Store {
    path: PathBuf,
    previous: Option<String>,
}

impl Store {
    pub fn open(folder: &str, key: &str) -> Result<Self> {
        let home = if cfg!(windows) {
            std::env::var_os("USERPROFILE")
        } else {
            std::env::var_os("HOME")
        }
        .filter(|value| !value.is_empty())
        .context("cannot determine user folder for Guppie persistence")?;
        Self::under(Path::new(&home), folder, key)
    }

    pub(super) fn under(home: &Path, folder: &str, key: &str) -> Result<Self> {
        ensure!(
            home.is_absolute(),
            "user folder for persistence must be absolute"
        );
        let suffix = folder
            .strip_prefix("%user_folder%/")
            .context("persistence folder must start with %user_folder%/")?;
        ensure!(
            !suffix.is_empty()
                && suffix.split('/').all(|part| !part.is_empty()
                    && part != "."
                    && part != ".."
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))),
            "invalid persistence folder"
        );
        ensure!(
            !key.is_empty()
                && key.len() <= 64
                && key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
            "invalid persistence key"
        );
        let mut path = home.to_path_buf();
        for component in suffix.split('/') {
            path.push(component);
        }
        path.push(format!("{key}.json"));
        Ok(Self {
            path,
            previous: None,
        })
    }

    pub fn load(&mut self) -> Result<Option<String>> {
        let file = match File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(error).with_context(|| format!("opening save {}", self.path.display()))
            }
        };
        let mut data = Vec::new();
        file.take(MAX_SAVE_BYTES + 1)
            .read_to_end(&mut data)
            .with_context(|| format!("reading save {}", self.path.display()))?;
        ensure!(
            data.len() as u64 <= MAX_SAVE_BYTES,
            "save {} is too large",
            self.path.display()
        );
        let value: serde_json::Value = serde_json::from_slice(&data)
            .with_context(|| format!("invalid JSON in save {}", self.path.display()))?;
        ensure!(
            value.get("version").and_then(|v| v.as_u64()) == Some(1),
            "unsupported save version in {}",
            self.path.display()
        );
        let saved = value
            .get("data")
            .filter(|v| v.is_object())
            .with_context(|| format!("invalid saved state in {}", self.path.display()))?;
        Ok(Some(serde_json::to_string(saved)?))
    }

    pub fn save(&mut self, data: &str) -> Result<()> {
        let state: serde_json::Value =
            serde_json::from_str(data).context("invalid persistence snapshot")?;
        if !state.is_object() {
            bail!("persistence snapshot must be a record");
        }
        let json = serde_json::to_string(&serde_json::json!({"version": 1, "data": state}))?;
        ensure!(
            json.len() as u64 <= MAX_SAVE_BYTES,
            "persistence snapshot is too large"
        );
        if self.previous.as_ref() == Some(&json) {
            return Ok(());
        }
        let dir = self.path.parent().context("save has no parent folder")?;
        fs::create_dir_all(dir)
            .with_context(|| format!("creating save folder {}", dir.display()))?;
        let mut file = tempfile::NamedTempFile::new_in(dir).context("creating temporary save")?;
        file.write_all(json.as_bytes())
            .context("writing temporary save")?;
        file.as_file()
            .sync_all()
            .context("synchronizing temporary save")?;
        file.persist(&self.path)
            .with_context(|| format!("replacing save {}", self.path.display()))?;
        self.previous = Some(json);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_save_restarts_and_rejects_bad_paths_and_saves() {
        let home = tempfile::tempdir().unwrap();
        let mut store = Store::under(home.path(), "%user_folder%/.game", "progress").unwrap();
        assert!(store.load().unwrap().is_none());
        store.save(r#"{"stage":1}"#).unwrap();
        store.save(r#"{"stage":2}"#).unwrap();
        let mut reopened = Store::under(home.path(), "%user_folder%/.game", "progress").unwrap();
        assert_eq!(reopened.load().unwrap().unwrap(), r#"{"stage":2}"#);
        assert!(Store::under(home.path(), "%user_folder%/../escape", "game").is_err());
        assert!(Store::under(Path::new("relative"), "%user_folder%/.game", "game").is_err());
        assert!(Store::under(home.path(), "%user_folder%/.game", "../escape").is_err());
        fs::write(&reopened.path, b"{broken").unwrap();
        assert!(reopened.load().is_err());
        assert_eq!(fs::read(&reopened.path).unwrap(), b"{broken");
        fs::write(&reopened.path, br#"{"version":2,"data":{}}"#).unwrap();
        assert!(reopened.load().is_err());
        fs::write(&reopened.path, vec![b' '; (MAX_SAVE_BYTES + 1) as usize]).unwrap();
        assert!(reopened.load().is_err());
        fs::write(home.path().join("not-a-directory"), b"x").unwrap();
        let mut unwritable =
            Store::under(home.path(), "%user_folder%/not-a-directory", "game").unwrap();
        assert!(unwritable.save("{}").is_err());
    }
}
