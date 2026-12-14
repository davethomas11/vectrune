//! CLI environment configuration, applied before the async runtime starts.
use crate::rune_ast::Value;
use anyhow::{anyhow, bail, Context, Result};
use clap::ArgMatches;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub fn configure(matches: &ArgMatches) -> Result<()> {
    let file = matches.get_one::<String>("env-file");
    let selected = matches.get_one::<String>("env");
    if let Some(file) = file {
        return apply(load_file(Path::new(file))?);
    }

    let Some(path) = entry_path(matches)? else {
        if selected.is_some() {
            bail!("--env requires a single Rune entry file or directory");
        }
        return Ok(());
    };
    let doc = match crate::rune_parser::load_rune_test_document_from_path(&path) {
        Ok(doc) => doc,
        Err(_) if selected.is_none() => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let roots: Vec<_> = doc
        .sections
        .iter()
        .filter(|section| section.path == ["Environment"])
        .collect();
    if roots.is_empty() {
        if selected.is_some() {
            bail!("--env requires an @Environment section");
        }
        return Ok(());
    }
    if roots.len() != 1 {
        bail!("Expected exactly one @Environment section");
    }
    let root = roots[0];
    let profile = match selected
        .map(String::as_str)
        .or_else(|| root.kv.get("default").and_then(Value::as_str))
    {
        Some(profile) if !profile.is_empty() => profile,
        _ => bail!("@Environment requires a default profile or --env"),
    };
    let filename = root
        .kv
        .get(profile)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| anyhow!("Unknown or invalid @Environment profile: {profile}"))?;
    let base = root
        .source_file
        .as_deref()
        .map(Path::new)
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new("."));
    let profiles: Vec<_> = doc
        .sections
        .iter()
        .filter(|section| section.path == ["Environment", profile])
        .collect();
    if profiles.len() > 1 {
        bail!("Duplicate @Environment/{profile} sections");
    }
    let mut variables = BTreeMap::new();
    if let Some(section) = profiles.first() {
        for (key, value) in &section.kv {
            let value = match value {
                Value::String(value) => value.clone(),
                Value::Number(value) => value.to_string(),
                Value::Bool(value) => value.to_string(),
                _ => bail!("@Environment/{profile} values must be strings, numbers, or booleans"),
            };
            valid_variable(key, &value)?;
            variables.insert(key.clone(), value);
        }
    }
    variables.extend(load_file(&base.join(filename))?);
    apply(variables)
}

fn entry_path(matches: &ArgMatches) -> Result<Option<PathBuf>> {
    let paths: Vec<PathBuf> = match matches.subcommand() {
        Some((name @ ("check" | "test" | "doctor"), args)) => {
            if name == "test" {
                if let Some(apps) = args.get_many::<PathBuf>("app") {
                    apps.cloned().collect()
                } else {
                    vec![crate::cli::developer::project_path(args)]
                }
            } else {
                vec![crate::cli::developer::project_path(args)]
            }
        }
        Some(_) => return Ok(None),
        None => matches
            .get_many::<String>("SCRIPT")
            .map(|paths| paths.map(PathBuf::from).collect())
            .unwrap_or_default(),
    };
    if paths.len() != 1 || matches.get_many::<String>("secondary-app").is_some() {
        if matches.get_one::<String>("env").is_some() {
            bail!("--env supports exactly one Rune application");
        }
        return Ok(None);
    }
    let path = &paths[0];
    if path == Path::new("-")
        || (!path.is_dir() && path.extension().and_then(|v| v.to_str()) != Some("rune"))
    {
        if matches.get_one::<String>("env").is_some() {
            bail!("--env requires a Rune entry file or directory");
        }
        return Ok(None);
    }
    Ok(Some(path.clone()))
}

fn valid_variable(key: &str, value: &str) -> Result<()> {
    if key.is_empty() || key.contains(['=', '\0']) || value.contains('\0') {
        bail!("Invalid environment variable");
    }
    Ok(())
}

fn load_file(path: &Path) -> Result<BTreeMap<String, String>> {
    let file = std::fs::File::open(path)
        .with_context(|| format!("Cannot open environment file {}", path.display()))?;
    let mut result = BTreeMap::new();
    for pair in dotenvy::from_read_iter(file) {
        let (key, value) =
            pair.map_err(|_| anyhow!("Invalid environment file {}", path.display()))?;
        valid_variable(&key, &value)?;
        result.insert(key, value);
    }
    Ok(result)
}

fn apply(variables: BTreeMap<String, String>) -> Result<()> {
    for (key, value) in variables {
        valid_variable(&key, &value)?;
        std::env::set_var(key, value);
    }
    Ok(())
}
