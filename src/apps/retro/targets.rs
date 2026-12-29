//! `@Target/<chipset>` (and family groups `@Target/8bit`, `@Target/16bit`,
//! `@Target/handheld`) plus scoped override resolution (`@Palette/<name>/<chipset>`,
//! `@Hud/<name>/<chipset>`).

use crate::apps::retro::chipset::Chipset;
use crate::rune_ast::{RuneDocument, Value};
use anyhow::{bail, ensure, Result};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetFamily {
    Bit8,
    Bit16,
    Handheld,
}

impl TargetFamily {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "8bit" | "8-bit" => Some(Self::Bit8),
            "16bit" | "16-bit" => Some(Self::Bit16),
            "handheld" | "portable" => Some(Self::Handheld),
            _ => None,
        }
    }

    pub fn matches(self, chipset: Chipset) -> bool {
        match self {
            Self::Bit8 => matches!(
                chipset,
                Chipset::Nes
                    | Chipset::Atari2600
                    | Chipset::C64
                    | Chipset::ZxSpectrum
                    | Chipset::Pce
                    | Chipset::Atari7800
                    | Chipset::Atari800
                    | Chipset::Gb
                    | Chipset::Gbc
                    | Chipset::Sms
                    | Chipset::Gg
            ),
            Self::Bit16 => matches!(
                chipset,
                Chipset::Genesis
                    | Chipset::Snes
                    | Chipset::Gba
                    | Chipset::Neogeo
                    | Chipset::Amiga
            ),
            Self::Handheld => matches!(
                chipset,
                Chipset::Gb | Chipset::Gbc | Chipset::Gg | Chipset::Gba
            ),
        }
    }
}

/// Effective launch & hardware configuration resolved for a single chipset.
/// Precedence: exact `@Target/<chipset>` > `@Target/<family>` > `@App` defaults.
#[derive(Debug, Clone, Default)]
pub struct ResolvedTargetConfig {
    pub settings: BTreeMap<String, String>,
    pub sources: Vec<String>,
}

impl ResolvedTargetConfig {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.settings.get(key).map(String::as_str)
    }
}

fn value_to_display(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => {
            if n.fract() == 0.0 {
                (*n as i64).to_string()
            } else {
                n.to_string()
            }
        }
        other => other.to_json().to_string(),
    }
}

/// Parse and validate all `@Target/<chipset-or-family>` sections and compute the
/// resolved config for every chipset listed in `supported`.
pub fn resolve_targets(
    doc: &RuneDocument,
    supported: &[Chipset],
) -> Result<BTreeMap<Chipset, ResolvedTargetConfig>> {
    let mut family_sections: Vec<(TargetFamily, String, BTreeMap<String, String>)> = Vec::new();
    let mut exact_sections: BTreeMap<Chipset, BTreeMap<String, String>> = BTreeMap::new();

    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Target") {
            continue;
        }
        ensure!(
            section.path.len() == 2,
            "Expected @Target/<chipset|8bit|16bit|handheld>, got @{}",
            section.path.join("/")
        );
        let key = &section.path[1];
        let mut kv = BTreeMap::new();
        for (k, v) in &section.kv {
            kv.insert(k.clone(), value_to_display(v));
        }

        if let Some(fam) = TargetFamily::parse(key) {
            family_sections.push((fam, key.clone(), kv));
        } else if let Ok(chipset) = Chipset::parse(key) {
            exact_sections.entry(chipset).or_default().extend(kv);
        } else {
            bail!(
                "Unknown @Target/{key}. Use a supported chipset ({}) or family (8bit, 16bit, handheld).",
                Chipset::ALL_IDS.join(", ")
            );
        }
    }

    let mut resolved = BTreeMap::new();
    for &chipset in supported {
        let mut cfg = ResolvedTargetConfig::default();

        // 1. Apply matching family groups (8bit / 16bit / handheld)
        for (fam, fam_name, kv) in &family_sections {
            if fam.matches(chipset) {
                cfg.sources.push(format!("@Target/{fam_name}"));
                for (k, v) in kv {
                    cfg.settings.insert(k.clone(), v.clone());
                }
            }
        }

        // 2. Apply exact `@Target/<chipset>` (highest precedence)
        if let Some(kv) = exact_sections.get(&chipset) {
            cfg.sources.push(format!("@Target/{}", chipset.id()));
            for (k, v) in kv {
                cfg.settings.insert(k.clone(), v.clone());
            }
        }

        resolved.insert(chipset, cfg);
    }

    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rune_parser::parse_rune;

    #[test]
    fn target_resolution_prefers_exact_over_family() {
        let doc = parse_rune(
            r#"
@Target/handheld
camera = follow_player
hud_mode = window

@Target/gb
camera = lock_room
cartridge = mbc5
"#,
        )
        .unwrap();

        let map = resolve_targets(&doc, &[Chipset::Gb, Chipset::Gbc]).unwrap();
        assert_eq!(map[&Chipset::Gb].get("camera"), Some("lock_room"));
        assert_eq!(map[&Chipset::Gb].get("hud_mode"), Some("window"));
        assert_eq!(map[&Chipset::Gb].get("cartridge"), Some("mbc5"));
        assert_eq!(map[&Chipset::Gbc].get("camera"), Some("follow_player"));
    }
}
