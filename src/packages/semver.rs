use std::cmp::Ordering;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: String,
    pub build: String,
}

impl Version {
    pub fn parse(input: &str) -> Result<Self, String> {
        let (without_build, build) = match input.split_once('+') {
            Some((left, right)) => {
                if right.is_empty()
                    || !right
                        .split('.')
                        .all(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
                {
                    return Err(format!("invalid build metadata in version `{input}`"));
                }
                (left, right.to_string())
            }
            None => (input, String::new()),
        };

        let (core, pre) = match without_build.split_once('-') {
            Some((left, right)) => {
                if right.is_empty()
                    || !right
                        .split('.')
                        .all(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
                {
                    return Err(format!("invalid pre-release identifier in version `{input}`"));
                }
                (left, right.to_string())
            }
            None => (without_build, String::new()),
        };

        let mut parts = core.split('.');
        let major = parse_numeric_part(parts.next(), input)?;
        let minor = parse_numeric_part(parts.next(), input)?;
        let patch = parse_numeric_part(parts.next(), input)?;
        if parts.next().is_some() {
            return Err(format!("too many numeric components in version `{input}`"));
        }

        Ok(Self {
            major,
            minor,
            patch,
            pre,
            build,
        })
    }
}

fn parse_numeric_part(part: Option<&str>, full: &str) -> Result<u64, String> {
    let part = part.ok_or_else(|| format!("incomplete version `{full}`"))?;
    if part.is_empty() || (part.len() > 1 && part.starts_with('0')) || !part.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid numeric component `{part}` in version `{full}`"));
    }
    part.parse::<u64>()
        .map_err(|_| format!("numeric overflow in version `{full}`"))
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            write!(f, "-{}", self.pre)?;
        }
        if !self.build.is_empty() {
            write!(f, "+{}", self.build)?;
        }
        Ok(())
    }
}

pub struct VersionReq;

impl VersionReq {
    pub fn parse(input: &str) -> Result<Self, String> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err("empty version requirement".to_string());
        }
        if trimmed == "*" {
            return Ok(Self);
        }
        for raw_part in trimmed.split(',') {
            let part = raw_part.trim();
            if part.is_empty() {
                return Err(format!("empty comparator in `{input}`"));
            }
            let rest = part
                .strip_prefix(">=")
                .or_else(|| part.strip_prefix("<="))
                .or_else(|| part.strip_prefix('>'))
                .or_else(|| part.strip_prefix('<'))
                .or_else(|| part.strip_prefix('='))
                .or_else(|| part.strip_prefix('^'))
                .or_else(|| part.strip_prefix('~'))
                .unwrap_or(part)
                .trim_start();
            if rest == "*" {
                continue;
            }
            // Support partial comparators like `1`, `1.2`, `1.2.*`, or full `1.2.3-rc.1`.
            let (core, pre) = match rest.split_once('-') {
                Some((l, r)) => (l, Some(r)),
                None => (rest, None),
            };
            let comps: Vec<&str> = core.split('.').collect();
            if comps.is_empty() || comps.len() > 3 {
                return Err(format!("invalid comparator `{part}` in `{input}`"));
            }
            for (i, comp) in comps.iter().enumerate() {
                if (*comp == "*" || *comp == "x" || *comp == "X") && i > 0 && i == comps.len() - 1 {
                    continue;
                }
                parse_numeric_part(Some(comp), input)?;
            }
            if let Some(pre) = pre {
                if pre.is_empty()
                    || !pre
                        .split('.')
                        .all(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
                {
                    return Err(format!("invalid pre-release in `{input}`"));
                }
            }
        }
        Ok(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_orders_semver_versions() {
        let v1 = Version::parse("0.4.2").unwrap();
        let v2 = Version::parse("0.4.10").unwrap();
        let pre = Version::parse("0.4.2-alpha.1+build.7").unwrap();
        assert!(pre < v1);
        assert!(v1 < v2);
        assert_eq!(pre.to_string(), "0.4.2-alpha.1+build.7");
        assert!(Version::parse("01.2.3").is_err());
        assert!(Version::parse("1.2").is_err());
        assert!(Version::parse("1.2.3-").is_err());
    }

    #[test]
    fn validates_version_requirements() {
        for valid in [
            "*",
            ">=0.3.14",
            "^1.2.3",
            "~0.4",
            ">=0.4.0, <1.0.0",
            "=1.0.0-rc.1",
            "1.2.*",
        ] {
            assert!(VersionReq::parse(valid).is_ok(), "expected valid: {valid}");
        }
        for invalid in ["", ">=abc", "1.2.3.4", "^", ">=1.0.0, "] {
            assert!(
                VersionReq::parse(invalid).is_err(),
                "expected invalid: {invalid}"
            );
        }
    }
}
