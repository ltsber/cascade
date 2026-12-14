//! `sounds.json` registry for Minecraft 1.8.9.
//!
//! Vanilla 1.8.9 ships `minecraft/sounds.json` in the asset index
//! (246 events mapping to 578 ogg files). Each event is
//! `{category, sounds[]}` where an entry is a plain string, a named
//! object `{name, volume?, pitch?, weight?, stream?}`, or a recursive
//! event reference `{name, type: "event"}` (e.g. `music.creative`
//! expands `music.game`). Vanilla entries carry no `pitch`/`weight`
//! keys in 1.8.9 and no `subtitle` (that is 1.9+); unknown keys are
//! ignored so resource-pack entries using them still parse.
//!
//! This module is pure data: it maps events to *logical* sound names
//! such as `dig/stone1` (no domain, no `.ogg` suffix). Resolving a
//! logical name to a prepared asset file is the caller's job.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use mc189_java_math::JavaRandom;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Errors produced while parsing or expanding a `sounds.json`.
#[derive(Debug)]
pub enum RegistryError {
    /// Malformed JSON.
    Json(serde_json::Error),
    /// Reading a `sounds.json` file failed.
    Io(std::io::Error),
    /// A `type: "event"` reference cycle was detected; the payload is
    /// the visiting path, ending with the repeated event name.
    Cycle(Vec<String>),
    /// A `type: "event"` entry references an event that does not exist.
    UnknownEventReference {
        referenced_by: String,
        referenced: String,
    },
    /// No `sounds.json` was found under a prepared-assets directory.
    PreparedSoundsNotFound { tried: Vec<PathBuf> },
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RegistryError::Json(e) => write!(f, "sounds.json is not valid JSON: {e}"),
            RegistryError::Io(e) => write!(f, "failed to read sounds.json: {e}"),
            RegistryError::Cycle(path) => {
                write!(
                    f,
                    "sounds.json event reference cycle: {}",
                    path.join(" -> ")
                )
            }
            RegistryError::UnknownEventReference {
                referenced_by,
                referenced,
            } => write!(
                f,
                "sounds.json event {referenced_by:?} references unknown event {referenced:?}"
            ),
            RegistryError::PreparedSoundsNotFound { tried } => {
                let tried: Vec<String> = tried.iter().map(|p| p.display().to_string()).collect();
                write!(
                    f,
                    "no sounds.json found under prepared assets dir (tried: {})",
                    tried.join(", ")
                )
            }
        }
    }
}

impl std::error::Error for RegistryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            RegistryError::Json(e) => Some(e),
            RegistryError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<serde_json::Error> for RegistryError {
    fn from(e: serde_json::Error) -> Self {
        RegistryError::Json(e)
    }
}

impl From<std::io::Error> for RegistryError {
    fn from(e: std::io::Error) -> Self {
        RegistryError::Io(e)
    }
}

/// Result type for registry parsing.
pub type Result<T> = std::result::Result<T, RegistryError>;

/// One entry in an event's `sounds` array.
///
/// The wire format is untagged: a bare string (`"dig/stone1"`), a
/// named object, or an event reference object. After
/// [`parse_sounds_json`] expands references, a [`SoundsRegistry`]
/// contains only [`SoundEntry::Name`] / [`SoundEntry::Named`] entries,
/// but the `Event` variant is kept for parsing and for registries
/// built by hand.
#[derive(Debug, Clone, PartialEq)]
pub enum SoundEntry {
    /// Plain logical name, e.g. `"dig/stone1"`.
    Name(String),
    /// Named entry with optional vanilla modifiers.
    Named {
        name: String,
        volume: Option<f32>,
        pitch: Option<f32>,
        weight: Option<u32>,
        /// `stream: true` entries (music/weather) must never be
        /// whole-file decoded later; they are streamed instead.
        stream: bool,
    },
    /// Reference to another event (`{"name": ..., "type": "event"}`).
    Event(String),
}

/// Wire-shape helper for the untagged entry format. Variant order is
/// significant: the event object must be tried before the generic
/// named object, which would otherwise swallow it (all of its other
/// fields are optional/defaulted).
#[derive(Deserialize)]
#[serde(untagged)]
enum RawSoundEntry {
    Event {
        #[serde(rename = "type")]
        type_: String,
        name: String,
    },
    Named {
        name: String,
        #[serde(default)]
        volume: Option<f32>,
        #[serde(default)]
        pitch: Option<f32>,
        #[serde(default)]
        weight: Option<u32>,
        #[serde(default)]
        stream: bool,
    },
    Name(String),
}

impl<'de> Deserialize<'de> for SoundEntry {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(match RawSoundEntry::deserialize(deserializer)? {
            RawSoundEntry::Event { type_, name } => {
                if type_ == "event" {
                    SoundEntry::Event(name)
                } else {
                    // Vanilla named entries omit `type` entirely; a
                    // non-"event" type does not occur in 1.8.9 data.
                    // Treat it as a plain named file entry.
                    SoundEntry::Named {
                        name,
                        volume: None,
                        pitch: None,
                        weight: None,
                        stream: false,
                    }
                }
            }
            RawSoundEntry::Named {
                name,
                volume,
                pitch,
                weight,
                stream,
            } => SoundEntry::Named {
                name,
                volume,
                pitch,
                weight,
                stream,
            },
            RawSoundEntry::Name(name) => SoundEntry::Name(name),
        })
    }
}

impl Serialize for SoundEntry {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        use serde::ser::SerializeMap;
        match self {
            SoundEntry::Name(name) => serializer.serialize_str(name),
            SoundEntry::Named {
                name,
                volume,
                pitch,
                weight,
                stream,
            } => {
                let mut map = serializer.serialize_map(None)?;
                map.serialize_entry("name", name)?;
                if let Some(volume) = volume {
                    map.serialize_entry("volume", volume)?;
                }
                if let Some(pitch) = pitch {
                    map.serialize_entry("pitch", pitch)?;
                }
                if let Some(weight) = weight {
                    map.serialize_entry("weight", weight)?;
                }
                if *stream {
                    map.serialize_entry("stream", stream)?;
                }
                map.end()
            }
            SoundEntry::Event(target) => {
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("name", target)?;
                map.serialize_entry("type", "event")?;
                map.end()
            }
        }
    }
}

impl SoundEntry {
    /// Logical sound name of this entry. For [`SoundEntry::Event`]
    /// this is the *referenced event's* name, not a sound file name.
    pub fn logical_name(&self) -> &str {
        match self {
            SoundEntry::Name(name) => name,
            SoundEntry::Named { name, .. } => name,
            SoundEntry::Event(target) => target,
        }
    }

    /// Declared entry volume, if any (`None` means vanilla default 1.0).
    pub fn volume(&self) -> Option<f32> {
        match self {
            SoundEntry::Named { volume, .. } => *volume,
            _ => None,
        }
    }

    /// Entry volume with the vanilla default of 1.0 applied.
    pub fn entry_volume(&self) -> f32 {
        self.volume().unwrap_or(1.0)
    }

    /// Declared entry pitch multiplier, if any (`None` means 1.0).
    pub fn pitch(&self) -> Option<f32> {
        match self {
            SoundEntry::Named { pitch, .. } => *pitch,
            _ => None,
        }
    }

    /// Entry pitch multiplier with the vanilla default of 1.0 applied.
    pub fn entry_pitch(&self) -> f32 {
        self.pitch().unwrap_or(1.0)
    }

    /// Selection weight: the declared weight when positive, else 1.
    /// `Name` entries and absent/`0` weights are uniform weight 1.
    pub fn weight(&self) -> u32 {
        match self {
            SoundEntry::Named {
                weight: Some(w), ..
            } if *w > 0 => *w,
            _ => 1,
        }
    }

    /// Whether this entry is flagged `stream: true`.
    pub fn is_streaming(&self) -> bool {
        matches!(self, SoundEntry::Named { stream: true, .. })
    }
}

/// Definition of one sound event in `sounds.json`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SoundEventDef {
    /// Category string (`master`, `music`, `record`, `weather`,
    /// `block`, `hostile`, `neutral`, `player`, `ambient` in vanilla;
    /// empty when a pack omits it). This is data-driven: callers must
    /// not hard-code event-to-category quirks (e.g. `step.*` being
    /// `neutral` in vanilla comes out of this field).
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub sounds: Vec<SoundEntry>,
}

/// An expanded `sounds.json`: every `type: "event"` reference has been
/// recursively flattened into the referencing event, so lookups never
/// chase references. Iteration order is sorted by event name.
#[derive(Debug, Clone, Default)]
pub struct SoundsRegistry {
    events: BTreeMap<String, SoundEventDef>,
}

impl SoundsRegistry {
    /// Look up an (expanded) event definition.
    pub fn get(&self, event: &str) -> Option<&SoundEventDef> {
        self.events.get(event)
    }

    /// Whether `event` exists in the registry.
    pub fn contains_event(&self, event: &str) -> bool {
        self.events.contains_key(event)
    }

    /// Number of events. Vanilla 1.8.9 `sounds.json` has 246.
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Whether the registry has no events.
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// All event names, sorted. Vanilla 1.8.9: 246 events.
    pub fn events(&self) -> Vec<&str> {
        self.events.keys().map(String::as_str).collect()
    }

    /// Category of `event`, exactly as declared in the data.
    pub fn category_of(&self, event: &str) -> Option<&str> {
        self.events.get(event).map(|def| def.category.as_str())
    }

    /// Weighted-random entry selection for `event`.
    ///
    /// Weights default to 1 per entry (absent or `0` weight means 1),
    /// so an event whose entries carry no positive weights at all is
    /// selected uniformly. Returns `None` for a missing event or an
    /// event with no sounds. Consumes exactly one bounded random
    /// draw (via [`JavaRandom::next_int_bound`]) on success.
    pub fn pick_entry<'a>(&'a self, event: &str, rng: &mut JavaRandom) -> Option<&'a SoundEntry> {
        let def = self.events.get(event)?;
        let idx = weighted_index(&def.sounds, rng)?;
        def.sounds.get(idx)
    }

    /// Weighted-random logical sound name for `event`; see
    /// [`SoundsRegistry::pick_entry`].
    pub fn pick<'a>(&'a self, event: &str, rng: &mut JavaRandom) -> Option<&'a str> {
        self.pick_entry(event, rng).map(SoundEntry::logical_name)
    }
}

/// Index of a weighted pick over `entries`, or `None` when empty.
fn weighted_index(entries: &[SoundEntry], rng: &mut JavaRandom) -> Option<usize> {
    if entries.is_empty() {
        return None;
    }
    let total: u64 = entries.iter().map(|e| u64::from(e.weight())).sum();
    // total >= 1 here because every entry weighs at least 1.
    let roll = if total <= i32::MAX as u64 {
        rng.next_int_bound(total as i32) as u64
    } else {
        // Absurd pack weights beyond i32 range: scale a float roll
        // instead of overflowing Java's bound. Never occurs in vanilla.
        ((rng.next_float() as f64 * total as f64) as u64).min(total - 1)
    };
    let mut cumulative: u64 = 0;
    for (idx, entry) in entries.iter().enumerate() {
        cumulative += u64::from(entry.weight());
        if roll < cumulative {
            return Some(idx);
        }
    }
    // Unreachable: roll < total == final cumulative.
    Some(entries.len() - 1)
}

/// Parse `sounds.json` bytes (e.g. resolved from the asset index key
/// `minecraft/sounds.json`, or read from a prepared assets tree) and
/// expand all `type: "event"` references recursively.
///
/// # Errors
/// * malformed JSON ([`RegistryError::Json`])
/// * an event reference cycle ([`RegistryError::Cycle`])
/// * an event reference to a missing event
///   ([`RegistryError::UnknownEventReference`])
pub fn parse_sounds_json(bytes: &[u8]) -> Result<SoundsRegistry> {
    let raw: BTreeMap<String, SoundEventDef> = serde_json::from_slice(bytes)?;
    Ok(SoundsRegistry {
        events: expand_events(&raw)?,
    })
}

/// Parse a `sounds.json` file at an explicit filesystem path.
pub fn parse_sounds_json_file(path: impl AsRef<Path>) -> Result<SoundsRegistry> {
    let bytes = std::fs::read(path.as_ref())?;
    parse_sounds_json(&bytes)
}

/// Locate and parse `sounds.json` under a prepared assets directory.
///
/// Accepts any of the layouts used around this project: the prepared
/// root (`<root>/assets/minecraft/sounds.json`), the assets dir
/// (`<dir>/minecraft/sounds.json`), or the `minecraft` dir itself
/// (`<dir>/sounds.json`). The first existing candidate wins.
pub fn from_prepared_assets_dir(dir: impl AsRef<Path>) -> Result<SoundsRegistry> {
    let dir = dir.as_ref();
    let tried = [
        dir.join("sounds.json"),
        dir.join("minecraft").join("sounds.json"),
        dir.join("assets").join("minecraft").join("sounds.json"),
    ];
    for candidate in &tried {
        if candidate.is_file() {
            return parse_sounds_json_file(candidate);
        }
    }
    Err(RegistryError::PreparedSoundsNotFound {
        tried: tried.to_vec(),
    })
}

/// Recursively flatten event references, memoizing per event.
fn expand_events(raw: &BTreeMap<String, SoundEventDef>) -> Result<BTreeMap<String, SoundEventDef>> {
    let mut memo: BTreeMap<String, Vec<SoundEntry>> = BTreeMap::new();
    let mut expanded = BTreeMap::new();
    for (name, def) in raw {
        let mut stack = Vec::new();
        let sounds = expand_event(name, raw, &mut memo, &mut stack)?;
        expanded.insert(
            name.clone(),
            SoundEventDef {
                category: def.category.clone(),
                sounds,
            },
        );
    }
    Ok(expanded)
}

fn expand_event(
    name: &str,
    raw: &BTreeMap<String, SoundEventDef>,
    memo: &mut BTreeMap<String, Vec<SoundEntry>>,
    stack: &mut Vec<String>,
) -> Result<Vec<SoundEntry>> {
    if let Some(hit) = memo.get(name) {
        return Ok(hit.clone());
    }
    if stack.iter().any(|seen| seen == name) {
        let mut cycle = stack.clone();
        cycle.push(name.to_string());
        return Err(RegistryError::Cycle(cycle));
    }
    let def = raw
        .get(name)
        .ok_or_else(|| RegistryError::UnknownEventReference {
            referenced_by: stack.last().cloned().unwrap_or_default(),
            referenced: name.to_string(),
        })?;
    stack.push(name.to_string());
    let mut out = Vec::new();
    for entry in &def.sounds {
        match entry {
            SoundEntry::Event(target) => {
                let inner = expand_event(target, raw, memo, stack)?;
                out.extend(inner);
            }
            other => out.push(other.clone()),
        }
    }
    stack.pop();
    memo.insert(name.to_string(), out.clone());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::JavaRandom;

    const SYNTHETIC: &str = r#"{
        "dig.stone": {
            "category": "block",
            "sounds": ["dig/stone1", {"name": "dig/stone2", "subtitle": "ignored-in-1.8.9"}]
        },
        "step.stone": {
            "category": "neutral",
            "sounds": ["step/stone1", "step/stone2"]
        },
        "entity.guardian.curse": {
            "category": "hostile",
            "sounds": [
                {"name": "mob/guardian/curse", "volume": 0.1},
                {"name": "mob/guardian/curse2", "volume": 0.1}
            ]
        },
        "music.game": {
            "category": "music",
            "sounds": [
                {"name": "music/game/menu1", "stream": true},
                "music/game/calm1"
            ]
        },
        "music.creative": {
            "category": "music",
            "sounds": [{"name": "music.game", "type": "event"}]
        },
        "weather.thunder": {
            "category": "weather",
            "sounds": [
                {"name": "ambient/weather/thunder1", "volume": 2.5, "stream": true},
                {"name": "ambient/weather/thunder2", "volume": 2.5}
            ]
        },
        "weighted.test": {
            "category": "ambient",
            "sounds": [
                {"name": "weighted/a", "weight": 1},
                {"name": "weighted/b", "weight": 3}
            ]
        },
        "uniform.test": {
            "category": "ambient",
            "sounds": ["uniform/first", "uniform/second"]
        },
        "empty.test": {"category": "block", "sounds": []}
    }"#;

    fn synthetic_registry() -> SoundsRegistry {
        parse_sounds_json(SYNTHETIC.as_bytes()).expect("synthetic sounds.json parses")
    }

    #[test]
    fn parses_categories_and_entries() {
        let reg = synthetic_registry();
        assert_eq!(reg.category_of("dig.stone"), Some("block"));
        // Data-driven quirk: vanilla step.* is NEUTRAL, straight from the JSON.
        assert_eq!(reg.category_of("step.stone"), Some("neutral"));
        assert_eq!(reg.category_of("entity.guardian.curse"), Some("hostile"));
        assert_eq!(reg.category_of("does.not.exist"), None);

        let guardian = reg.get("entity.guardian.curse").expect("guardian event");
        assert_eq!(guardian.sounds.len(), 2);
        for entry in &guardian.sounds {
            assert_eq!(entry.volume(), Some(0.1));
            assert_eq!(entry.entry_volume(), 0.1);
        }
        // stream flags survive parsing.
        let thunder = reg.get("weather.thunder").expect("thunder event");
        assert!(thunder.sounds[0].is_streaming());
        assert!(!thunder.sounds[1].is_streaming());
        // Unknown keys (subtitle is 1.9+) are ignored, entry still parses.
        let dig = reg.get("dig.stone").expect("dig event");
        assert_eq!(dig.sounds[1].logical_name(), "dig/stone2");
        assert_eq!(dig.sounds[1].entry_volume(), 1.0);
    }

    #[test]
    fn expands_event_references_recursively() {
        let reg = synthetic_registry();
        let creative = reg.get("music.creative").expect("creative event");
        // The referencing event keeps its own category...
        assert_eq!(creative.category, "music");
        // ...but its sounds are the flattened target entries, no Event left.
        assert_eq!(creative.sounds.len(), 2);
        assert!(creative
            .sounds
            .iter()
            .all(|e| !matches!(e, SoundEntry::Event(_))));
        assert_eq!(creative.sounds[0].logical_name(), "music/game/menu1");
        assert!(creative.sounds[0].is_streaming());
        assert_eq!(creative.sounds[1].logical_name(), "music/game/calm1");

        let mut rng = JavaRandom::new(7);
        let picked = reg.pick("music.creative", &mut rng).expect("pick expands");
        assert!(picked.starts_with("music/game/"), "picked {picked}");
    }

    #[test]
    fn detects_event_cycles() {
        let cyclic = r#"{
            "a": {"category": "music", "sounds": [{"name": "b", "type": "event"}]},
            "b": {"category": "music", "sounds": [{"name": "a", "type": "event"}]}
        }"#;
        match parse_sounds_json(cyclic.as_bytes()) {
            Err(RegistryError::Cycle(path)) => {
                assert_eq!(
                    path,
                    vec!["a".to_string(), "b".to_string(), "a".to_string()]
                );
            }
            other => panic!("expected Cycle error, got {other:?}"),
        }

        let self_ref = r#"{
            "a": {"category": "music", "sounds": [{"name": "a", "type": "event"}]}
        }"#;
        match parse_sounds_json(self_ref.as_bytes()) {
            Err(RegistryError::Cycle(_)) => {}
            other => panic!("expected Cycle error, got {other:?}"),
        }
    }

    #[test]
    fn rejects_unknown_event_reference() {
        let json = r#"{
            "a": {"category": "music", "sounds": [{"name": "missing.event", "type": "event"}]}
        }"#;
        match parse_sounds_json(json.as_bytes()) {
            Err(RegistryError::UnknownEventReference {
                referenced_by,
                referenced,
            }) => {
                assert_eq!(referenced_by, "a");
                assert_eq!(referenced, "missing.event");
            }
            other => panic!("expected UnknownEventReference, got {other:?}"),
        }
    }

    #[test]
    fn pick_weighted_is_deterministic_with_seed() {
        let reg = synthetic_registry();
        // Weights a=1, b=3 (total 4). JavaRandom seed 42 rolls
        // nextIntBound(4) = [2, 0, 2, 0, ...]; roll 0 -> a, else b.
        let mut rng = JavaRandom::new(42);
        let picks: Vec<&str> = (0..4)
            .map(|_| reg.pick("weighted.test", &mut rng).unwrap())
            .collect();
        assert_eq!(
            picks,
            vec!["weighted/b", "weighted/a", "weighted/b", "weighted/a"]
        );
    }

    #[test]
    fn pick_uniform_when_no_weights() {
        let reg = synthetic_registry();
        // No weights anywhere -> uniform weight 1 each (total 2).
        // JavaRandom seed 42 rolls nextIntBound(2) = [1, 0, 1, 0, ...].
        let mut rng = JavaRandom::new(42);
        let picks: Vec<&str> = (0..4)
            .map(|_| reg.pick("uniform.test", &mut rng).unwrap())
            .collect();
        assert_eq!(
            picks,
            vec![
                "uniform/second",
                "uniform/first",
                "uniform/second",
                "uniform/first"
            ]
        );
    }

    #[test]
    fn pick_missing_or_empty_event_is_none() {
        let reg = synthetic_registry();
        let mut rng = JavaRandom::new(1);
        assert_eq!(reg.pick("no.such.event", &mut rng), None);
        assert_eq!(reg.pick("empty.test", &mut rng), None);
        assert_eq!(reg.pick_entry("no.such.event", &mut rng), None);
    }

    #[test]
    fn vanilla_event_count_sanity_246_synthetic() {
        // Vanilla 1.8.9 sounds.json carries exactly 246 events; drive
        // the same count synthetically so no Mojang data is needed.
        let mut json = String::from("{");
        for i in 0..246 {
            if i > 0 {
                json.push(',');
            }
            json.push_str(&format!(
                "\"event.{i}\":{{\"category\":\"neutral\",\"sounds\":[\"s/{i}\"]}}"
            ));
        }
        json.push('}');
        let reg = parse_sounds_json(json.as_bytes()).expect("246-event JSON parses");
        assert_eq!(reg.len(), 246);
        assert_eq!(reg.events().len(), 246);
        assert_eq!(reg.events()[0], "event.0");
        assert!(reg.contains_event("event.245"));
        assert_eq!(reg.category_of("event.245"), Some("neutral"));
        let mut rng = JavaRandom::new(3);
        assert_eq!(reg.pick("event.245", &mut rng), Some("s/245"));
    }

    #[test]
    fn parses_from_file_and_prepared_assets_dir() {
        let root =
            std::env::temp_dir().join(format!("mc189-audio-registry-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let minecraft_dir = root.join("assets").join("minecraft");
        std::fs::create_dir_all(&minecraft_dir).expect("create temp assets dir");
        let sounds_path = minecraft_dir.join("sounds.json");
        std::fs::write(&sounds_path, SYNTHETIC).expect("write sounds.json");

        let by_file = parse_sounds_json_file(&sounds_path).expect("parse by file path");
        assert_eq!(by_file.category_of("step.stone"), Some("neutral"));

        let by_root = from_prepared_assets_dir(&root).expect("parse from prepared root");
        assert_eq!(by_root.len(), by_file.len());
        let by_assets =
            from_prepared_assets_dir(root.join("assets")).expect("parse from assets dir");
        assert_eq!(by_assets.len(), by_file.len());

        let missing = from_prepared_assets_dir(root.join("nope"));
        assert!(matches!(
            missing,
            Err(RegistryError::PreparedSoundsNotFound { .. })
        ));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn entry_serialization_round_trips_wire_shape() {
        let entries = [
            SoundEntry::Name("dig/stone1".to_string()),
            SoundEntry::Named {
                name: "ambient/weather/thunder1".to_string(),
                volume: Some(2.5),
                pitch: None,
                weight: None,
                stream: true,
            },
            SoundEntry::Event("music.game".to_string()),
        ];
        for entry in &entries {
            let json = serde_json::to_string(entry).expect("serialize entry");
            let back: SoundEntry = serde_json::from_str(&json).expect("deserialize entry");
            assert_eq!(&back, entry, "round-trip via {json}");
        }
        let event_json = serde_json::to_string(&entries[2]).expect("serialize event entry");
        assert_eq!(event_json, r#"{"name":"music.game","type":"event"}"#);
    }
}
