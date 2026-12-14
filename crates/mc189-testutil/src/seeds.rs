//! `tests/golden/seeds.txt` registry parser (Agent 32 / TESTING.md).
//!
//! One seed per line:
//!
//! ```text
//! seed slug=new-world value=-4731273322343239275 kind=user
//! seed slug=fps-test-cr value=3364116392406593341 kind=user
//! seed slug=fps-test-world value=-3369461037977538742 kind=user
//! seed slug=i64-min value=-9223372036854775808 kind=synthetic
//! ```
//!
//! - `slug`: unique registry key, `[A-Za-z0-9._-]` (safe as a filename).
//! - `value`: the seed as a signed decimal `i64` (full range, incl.
//!   `i64::MIN`/`i64::MAX` and values past 2^53 that lose precision as
//!   `f64` — always parse as integer, never float).
//! - `kind`: free-form class token (`user`, `synthetic`, `canonical`,
//!   `edge`, ...). Kept as a string so new kinds need no code change.
//! - Unknown extra `key=value` tokens are preserved in
//!   [`SeedEntry::extra`] (sorted) so the registry can grow fields
//!   without breaking this parser; required keys must still be present
//!   and keys may not repeat on a line.
//! - Blank lines and `#` comments are ignored. Duplicate slugs are an
//!   error. Duplicate *values* under different slugs are allowed
//!   (aliases), matching how the same seed appears in several saves.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::io;
use std::path::Path;
use std::str::FromStr;

/// Parse error with a 1-based line number (`0` = whole-file problem).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedsParseError {
    line: usize,
    message: String,
}

impl SeedsParseError {
    pub fn line(&self) -> usize {
        self.line
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    fn new(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }
}

impl fmt::Display for SeedsParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            write!(f, "seeds parse error: {}", self.message)
        } else {
            write!(
                f,
                "seeds parse error at line {}: {}",
                self.line, self.message
            )
        }
    }
}

impl std::error::Error for SeedsParseError {}

/// Error for file-level seeds operations (parse or I/O).
#[derive(Debug)]
pub enum SeedsError {
    Parse(SeedsParseError),
    Io(io::Error),
}

impl fmt::Display for SeedsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SeedsError::Parse(e) => write!(f, "{e}"),
            SeedsError::Io(e) => write!(f, "seeds io error: {e}"),
        }
    }
}

impl std::error::Error for SeedsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SeedsError::Parse(e) => Some(e),
            SeedsError::Io(e) => Some(e),
        }
    }
}

impl From<SeedsParseError> for SeedsError {
    fn from(e: SeedsParseError) -> Self {
        SeedsError::Parse(e)
    }
}

impl From<io::Error> for SeedsError {
    fn from(e: io::Error) -> Self {
        SeedsError::Io(e)
    }
}

/// One registry entry (`seed slug=.. value=.. kind=..`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedEntry {
    pub slug: String,
    pub value: i64,
    pub kind: String,
    /// Unknown extra `key=value` tokens, preserved sorted by key.
    pub extra: BTreeMap<String, String>,
}

impl SeedEntry {
    pub fn new(slug: impl Into<String>, value: i64, kind: impl Into<String>) -> Self {
        Self {
            slug: slug.into(),
            value,
            kind: kind.into(),
            extra: BTreeMap::new(),
        }
    }

    /// Parse one registry line. `line_no` is only used for error reports.
    pub fn parse_line(line: &str, line_no: usize) -> Result<Self, SeedsParseError> {
        parse_seed_line(line, line_no)
    }

    /// Whether this is one of the user's real-save seeds.
    pub fn is_user(&self) -> bool {
        self.kind == "user"
    }
}

impl fmt::Display for SeedEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "seed slug={} value={} kind={}",
            self.slug, self.value, self.kind
        )?;
        for (k, v) in &self.extra {
            write!(f, " {k}={v}")?;
        }
        Ok(())
    }
}

/// Parsed `seeds.txt` registry, in file order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeedRegistry {
    pub seeds: Vec<SeedEntry>,
}

impl SeedRegistry {
    pub fn parse(text: &str) -> Result<Self, SeedsParseError> {
        Ok(Self {
            seeds: parse_seeds(text)?,
        })
    }

    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self, SeedsError> {
        let text = std::fs::read_to_string(path)?;
        Ok(Self::parse(&text)?)
    }

    /// Canonical registry text (one `seed ...` line per entry, each
    /// terminated by `\n`; extras sorted by key).
    pub fn write_to<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
        write!(writer, "{self}")
    }

    pub fn get_by_slug(&self, slug: &str) -> Option<&SeedEntry> {
        self.seeds.iter().find(|s| s.slug == slug)
    }

    /// Alias for [`SeedRegistry::get_by_slug`].
    pub fn get(&self, slug: &str) -> Option<&SeedEntry> {
        self.get_by_slug(slug)
    }

    pub fn len(&self) -> usize {
        self.seeds.len()
    }

    pub fn is_empty(&self) -> bool {
        self.seeds.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, SeedEntry> {
        self.seeds.iter()
    }
}

impl fmt::Display for SeedRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for s in &self.seeds {
            writeln!(f, "{s}")?;
        }
        Ok(())
    }
}

impl FromStr for SeedRegistry {
    type Err = SeedsParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

/// Parse registry text into entries (file order).
pub fn parse_seeds(text: &str) -> Result<Vec<SeedEntry>, SeedsParseError> {
    let mut out: Vec<SeedEntry> = Vec::new();
    let mut seen_slugs: HashSet<String> = HashSet::new();
    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let entry = parse_seed_line(line, line_no)?;
        if !seen_slugs.insert(entry.slug.clone()) {
            return Err(SeedsParseError::new(
                line_no,
                format!("duplicate slug `{}`", entry.slug),
            ));
        }
        out.push(entry);
    }
    Ok(out)
}

fn parse_seed_line(line: &str, line_no: usize) -> Result<SeedEntry, SeedsParseError> {
    let err = |msg: String| SeedsParseError::new(line_no, msg);
    let mut tokens = line.split_whitespace();
    let head = tokens.next().unwrap_or("");
    if head != "seed" {
        return Err(err(format!("expected `seed` record, got `{head}`")));
    }
    let mut slug: Option<String> = None;
    let mut value: Option<i64> = None;
    let mut kind: Option<String> = None;
    let mut extra: BTreeMap<String, String> = BTreeMap::new();

    for tok in tokens {
        let (k, v) = tok
            .split_once('=')
            .ok_or_else(|| err(format!("token `{tok}` is not key=value")))?;
        if k.is_empty() || v.is_empty() {
            return Err(err(format!("token `{tok}` has an empty key or value")));
        }
        match k {
            "slug" => {
                if slug.is_some() {
                    return Err(err("duplicate `slug` key".to_string()));
                }
                validate_slug(line_no, v)?;
                slug = Some(v.to_string());
            }
            "value" => {
                if value.is_some() {
                    return Err(err("duplicate `value` key".to_string()));
                }
                value = Some(
                    v.parse::<i64>()
                        .map_err(|e| err(format!("invalid `value` `{v}`: {e}")))?,
                );
            }
            "kind" => {
                if kind.is_some() {
                    return Err(err("duplicate `kind` key".to_string()));
                }
                kind = Some(v.to_string());
            }
            other => {
                if extra.contains_key(other) {
                    return Err(err(format!("duplicate key `{other}`")));
                }
                extra.insert(other.to_string(), v.to_string());
            }
        }
    }

    Ok(SeedEntry {
        slug: slug.ok_or_else(|| err("missing required `slug` key".to_string()))?,
        value: value.ok_or_else(|| err("missing required `value` key".to_string()))?,
        kind: kind.ok_or_else(|| err("missing required `kind` key".to_string()))?,
        extra,
    })
}

fn validate_slug(line_no: usize, slug: &str) -> Result<(), SeedsParseError> {
    let ok = !slug.is_empty()
        && slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok {
        Ok(())
    } else {
        Err(SeedsParseError::new(
            line_no,
            format!("invalid slug `{slug}` (expected [A-Za-z0-9._-]+)"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // User goldens (TESTING.md / Agent 31) + synthetic edges (Agent 32/37:
    // 48-bit edges, i64 edges, 2^53+1 precision edge).
    const REGISTRY: &str = "\
# mc189 golden seeds
seed slug=new-world value=-4731273322343239275 kind=user
seed slug=fps-test-cr value=3364116392406593341 kind=user
seed slug=fps-test-world value=-3369461037977538742 kind=user

seed slug=zero value=0 kind=synthetic
seed slug=neg-one value=-1 kind=synthetic
seed slug=one value=1 kind=synthetic
seed slug=i64-min value=-9223372036854775808 kind=synthetic
seed slug=i64-max value=9223372036854775807 kind=synthetic
seed slug=pow53-plus-1 value=9007199254740993 kind=synthetic
seed slug=pow48-minus-1 value=281474976710655 kind=edge
seed slug=neg-pow48 value=-281474976710656 kind=edge
";

    #[test]
    fn parses_user_and_synthetic_seeds_exactly() {
        let reg = SeedRegistry::parse(REGISTRY).unwrap();
        assert_eq!(reg.len(), 11);

        let new_world = reg.get_by_slug("new-world").unwrap();
        assert_eq!(new_world.value, -4731273322343239275i64);
        assert_eq!(new_world.kind, "user");
        assert!(new_world.is_user());

        assert_eq!(
            reg.get_by_slug("fps-test-cr").unwrap().value,
            3364116392406593341i64
        );
        assert_eq!(
            reg.get_by_slug("fps-test-world").unwrap().value,
            -3369461037977538742i64
        );

        // Synthetic edges, as exact i64 (no f64 rounding).
        assert_eq!(reg.get_by_slug("zero").unwrap().value, 0);
        assert_eq!(reg.get_by_slug("neg-one").unwrap().value, -1);
        assert_eq!(reg.get_by_slug("one").unwrap().value, 1);
        assert_eq!(reg.get_by_slug("i64-min").unwrap().value, i64::MIN);
        assert_eq!(reg.get_by_slug("i64-max").unwrap().value, i64::MAX);
        assert_eq!(
            reg.get_by_slug("pow53-plus-1").unwrap().value,
            9007199254740993i64
        );
        assert_eq!(
            reg.get_by_slug("pow48-minus-1").unwrap().value,
            (1i64 << 48) - 1
        );
        assert_eq!(reg.get_by_slug("neg-pow48").unwrap().value, -(1i64 << 48));

        assert!(reg.get_by_slug("missing").is_none());
        assert_eq!(reg.get("new-world"), Some(new_world));
    }

    #[test]
    fn roundtrip_and_extra_keys() {
        let text = "seed slug=a value=42 kind=synthetic note=hello zeta=last\n\
                    seed kind=user value=-5 slug=b\n";
        let reg = SeedRegistry::parse(text).unwrap();
        // Key order on a line does not matter; extras are preserved sorted.
        assert_eq!(reg.seeds[0].extra.get("note").unwrap(), "hello");
        assert_eq!(reg.seeds[1].slug, "b");
        let written = reg.to_string();
        assert_eq!(
            written,
            "seed slug=a value=42 kind=synthetic note=hello zeta=last\nseed slug=b value=-5 kind=user\n"
        );
        assert_eq!(SeedRegistry::parse(&written).unwrap(), reg);
    }

    #[test]
    fn parse_rejects_bad_lines_with_line_numbers() {
        // Overflow past i64::MAX (would silently wrap via float parsing).
        let e = SeedRegistry::parse("seed slug=x value=9223372036854775808 kind=synthetic\n")
            .unwrap_err();
        assert_eq!(e.line(), 1);
        // Missing required keys.
        assert!(SeedRegistry::parse("seed slug=x kind=user\n").is_err());
        assert!(SeedRegistry::parse("seed value=1 kind=user\n").is_err());
        assert!(SeedRegistry::parse("seed slug=x value=1\n").is_err());
        // Duplicate keys / duplicate slugs.
        assert!(SeedRegistry::parse("seed slug=x slug=y value=1 kind=user\n").is_err());
        let dup = "seed slug=x value=1 kind=user\nseed slug=x value=2 kind=user\n";
        assert_eq!(SeedRegistry::parse(dup).unwrap_err().line(), 2);
        // Wrong record head, token without '=', empty value, bad slug.
        assert!(SeedRegistry::parse("plant slug=x value=1 kind=user\n").is_err());
        assert!(SeedRegistry::parse("seed slug=x value kind=user\n").is_err());
        assert!(SeedRegistry::parse("seed slug=x value= kind=user\n").is_err());
        assert!(SeedRegistry::parse("seed slug=a/b value=1 kind=user\n").is_err());
        assert!(SeedRegistry::parse("seed slug=a value=1.0 kind=user\n").is_err());
        // Comments/blank-only input is an empty registry, not an error.
        let empty = SeedRegistry::parse("# nothing here\n\n").unwrap();
        assert!(empty.is_empty());
        assert_eq!(empty.len(), 0);
    }

    #[test]
    fn duplicate_values_allowed_as_aliases() {
        let reg = SeedRegistry::parse(
            "seed slug=a value=7 kind=synthetic\nseed slug=b value=7 kind=synthetic\n",
        )
        .unwrap();
        assert_eq!(reg.len(), 2);
    }

    #[test]
    fn file_roundtrip_via_tempdir() {
        let dir = crate::temp::TempDirGuard::new().unwrap();
        let path = dir.path().join("seeds.txt");
        let reg = SeedRegistry::parse(REGISTRY).unwrap();
        let mut f = std::fs::File::create(&path).unwrap();
        reg.write_to(&mut f).unwrap();
        assert_eq!(SeedRegistry::from_file(&path).unwrap(), reg);
    }
}
