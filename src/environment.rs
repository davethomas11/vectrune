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

fn parse_dotenv(contents: &str) -> Result<BTreeMap<String, String>> {
    let mut result = BTreeMap::new();
    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").map(str::trim_start).unwrap_or(line);
        let Some((raw_key, raw_val)) = line.split_once('=') else {
            bail!("missing '='");
        };
        let key = raw_key.trim();
        if key.is_empty() || key.chars().any(char::is_whitespace) {
            bail!("invalid key");
        }
        let raw_val = raw_val.trim();
        let value = if let Some(rest) = raw_val.strip_prefix('"') {
            let mut out = String::new();
            let mut chars = rest.chars();
            let mut closed = false;
            while let Some(c) = chars.next() {
                if c == '"' {
                    let trailing = chars.as_str().trim();
                    if !trailing.is_empty() && !trailing.starts_with('#') {
                        bail!("unexpected trailing characters");
                    }
                    closed = true;
                    break;
                }
                if c == '\\' {
                    match chars.next() {
                        Some('n') => out.push('\n'),
                        Some('r') => out.push('\r'),
                        Some('t') => out.push('\t'),
                        Some('"') => out.push('"'),
                        Some('\\') => out.push('\\'),
                        Some(other) => {
                            out.push('\\');
                            out.push(other);
                        }
                        None => bail!("unterminated escape"),
                    }
                } else {
                    out.push(c);
                }
            }
            if !closed {
                bail!("unterminated double quote");
            }
            out
        } else if let Some(rest) = raw_val.strip_prefix('\'') {
            let Some((val, trailing)) = rest.split_once('\'') else {
                bail!("unterminated single quote");
            };
            let trailing = trailing.trim();
            if !trailing.is_empty() && !trailing.starts_with('#') {
                bail!("unexpected trailing characters");
            }
            val.to_string()
        } else {
            // Unquoted value: strip inline comment preceded by whitespace.
            let mut end = raw_val.len();
            for (idx, ch) in raw_val.char_indices() {
                if ch == '#' && idx > 0 && raw_val[..idx].ends_with(char::is_whitespace) {
                    end = idx;
                    break;
                }
            }
            raw_val[..end].trim_end().to_string()
        };
        valid_variable(key, &value)?;
        result.insert(key.to_string(), value);
    }
    Ok(result)
}

fn load_file(path: &Path) -> Result<BTreeMap<String, String>> {
    let contents = std::fs::read_to_string(path)
        .with_context(|| format!("Cannot open environment file {}", path.display()))?;
    parse_dotenv(&contents).map_err(|_| anyhow!("Invalid environment file {}", path.display()))
}

fn apply(variables: BTreeMap<String, String>) -> Result<()> {
    for (key, value) in variables {
        valid_variable(&key, &value)?;
        std::env::set_var(key, value);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotenv_parser_handles_quotes_exports_comments_and_rejects_malformed() {
        let parsed = parse_dotenv(
            r#"
            # comment
            PLAIN=hello world # inline comment
            export EXPORTED="line1\nline2"
            SINGLE='keep # literal'
            EMPTY=
            "#,
        )
        .unwrap();
        assert_eq!(parsed.get("PLAIN").map(String::as_str), Some("hello world"));
        assert_eq!(
            parsed.get("EXPORTED").map(String::as_str),
            Some("line1\nline2")
        );
        assert_eq!(
            parsed.get("SINGLE").map(String::as_str),
            Some("keep # literal")
        );
        assert_eq!(parsed.get("EMPTY").map(String::as_str), Some(""));

        assert!(parse_dotenv("NO_EQUALS").is_err());
        assert!(parse_dotenv("UNTERM=\"abc").is_err());
        assert!(parse_dotenv("BAD KEY=1").is_err());
    }
}
