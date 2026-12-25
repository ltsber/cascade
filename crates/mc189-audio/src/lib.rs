//! Audio registry and mixing math for Minecraft 1.8.9.
//!
//! This crate is the pure-logic core of 1.8.9 audio:
//!
//! * [`registry`] parses the asset-index `sounds.json` (246 vanilla
//!   events, 578 ogg files), expands `type: "event"` references, and
//!   performs weighted picks with the exact [`JavaRandom`] stream.
//! * [`mixer`] holds the vanilla gain/pitch math — LINEAR distance
//!   falloff on top of the `maxDist` floor-of-16 rule, pitch clamped
//!   to `[0.5, 2.0]` — plus a 64-voice pool that steals the quietest
//!   voice and recomputes gains for moving voices.
//! * [`AudioSystem`] ties them together: category volumes, the
//!   master gain, and [`AudioSystem::resolve`], which prepares a
//!   play (logical path, gain, pitch, stream flag) without producing
//!   any audio output yet.
//!
//! Nothing here decodes or plays sound, and no Mojang assets are
//! shipped: logical names like `dig/stone1` are resolved to prepared
//! asset files (`<assets>/minecraft/sounds/dig/stone1.ogg`) by the
//! caller via `mc189-assets`.
//!
//! # Playback feature gate (planned, not yet implemented)
//!
//! The `playback` Cargo feature exists today but is intentionally
//! dependency-free (enabling it is a no-op) so the core compiles and
//! tests offline with `serde`/`serde_json` only. The later plan:
//!
//! 1. Add optional `symphonia` (ogg/vorbis only) and `cpal` 0.16
//!    dependencies gated behind `playback = ["dep:symphonia",
//!    "dep:cpal"]`. Both were noted as locally cached;
//!    the first fetch still triggers the deliberate MSRV/lockfile
//!    decision before anything is added.
//! 2. Add `#[cfg(feature = "playback")]` decode/output modules:
//!    `stream: true` voices are chunk-decoded and never whole-file
//!    decoded; other voices decode to memory on spawn. The output
//!    mixer sums [`VoiceManager`] voices into a ring buffer for cpal.
//! 3. Core registry/mixer/resolve logic stays feature-independent
//!    and must keep passing its tests with the feature off.

pub mod mixer;
pub mod registry;

/// Stub playback backend (decode/output design placeholder).
///
/// Only compiled when the `playback` feature is on. It is a deliberate
/// no-op today because `symphonia`/`cpal` are not available offline;
/// see [`crate::playback`] for the blocker details and unblock steps.
#[cfg(feature = "playback")]
pub mod playback;

pub use mc189_java_math::JavaRandom;

pub use mixer::{
    clamp_pitch, effective_gain, max_dist_for_volume, Attenuation, Voice, VoiceManager, VoiceSpawn,
    MAX_VOICES,
};
pub use registry::{
    from_prepared_assets_dir, parse_sounds_json, parse_sounds_json_file, RegistryError, SoundEntry,
    SoundEventDef, SoundsRegistry,
};

/// The 9 vanilla sound categories, in `sounds.json`/options order.
/// There is no `gui` category in 1.8.9 (that arrives later);
/// `gui.button.press` lives under `master`.
pub const CATEGORIES: [&str; 9] = [
    "master", "music", "record", "weather", "block", "hostile", "neutral", "player", "ambient",
];

/// Index of a category name in [`CATEGORIES`]/[`AudioSystem::volumes`].
/// Exact match first, then ASCII case-insensitive; `None` for names
/// outside the vanilla nine (possible in resource packs).
pub fn category_index(name: &str) -> Option<usize> {
    CATEGORIES
        .iter()
        .position(|c| *c == name)
        .or_else(|| CATEGORIES.iter().position(|c| c.eq_ignore_ascii_case(name)))
}

/// Clamp a volume to `0.0..=1.0`; NaN becomes 0.0 (silenced, not poisoned).
fn clamp_volume(v: f32) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(0.0, 1.0)
    }
}

/// A fully prepared play: everything a future playback backend needs,
/// frozen at resolve time. Build a voice from it with
/// [`ResolvedPlay::to_spawn`] (or `AudioSystem::spawn_voice`) so the
/// gain can be recomputed as the voice moves.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedPlay {
    /// Event that was resolved (e.g. `"dig.stone"`).
    pub event: String,
    /// Logical sound name (e.g. `"dig/stone1"`): no domain, no `.ogg`.
    pub logical_path: String,
    /// Effective gain incl. caller/entry/category/master/distance.
    pub gain: f32,
    /// Effective pitch, already multiplied by the entry pitch and
    /// clamped to `[0.5, 2.0]`.
    pub pitch: f32,
    /// `stream: true` entry: stream-decode, never whole-file decode.
    pub stream: bool,
    /// Category of the event, straight from the registry data.
    pub category: String,
    /// Entry volume from `sounds.json` (1.0 when undeclared).
    pub entry_vol: f32,
    /// Caller volume passed to resolve, kept for gain recomputation.
    pub caller_vol: f32,
    /// Category level applied at resolve time (1.0 for the `master`
    /// category, whose slider is the master gain itself).
    pub category_level: f32,
    /// Master gain applied at resolve time.
    pub master_gain: f32,
    /// Minecraft-layer max distance used for `gain` (see
    /// [`max_dist_for_volume`]); `None` under [`Attenuation::None`].
    pub max_dist: Option<f32>,
    /// Attenuation mode used for `gain` and future recomputation.
    pub attenuation: Attenuation,
}

impl ResolvedPlay {
    /// The logical sound name (alias getter for [`ResolvedPlay::logical_path`]).
    pub fn logical_name(&self) -> &str {
        &self.logical_path
    }

    /// Voice-spawn parameters carrying every input needed to
    /// recompute this voice's gain as it moves.
    pub fn to_spawn(&self, position: [f32; 3], loops: bool) -> VoiceSpawn {
        VoiceSpawn {
            event: self.event.clone(),
            gain: self.gain,
            pitch: self.pitch,
            loops,
            streaming: self.stream,
            position,
            caller_vol: self.caller_vol,
            entry_vol: self.entry_vol,
            category_level: self.category_level,
            master_gain: self.master_gain,
            max_dist: self.max_dist,
            attenuation: self.attenuation,
        }
    }
}

/// Category volumes plus a parsed [`SoundsRegistry`].
///
/// `volumes` is indexed by [`category_index`] (`master` at 0,
/// `music` at 1, ...). The separate `master` field is the master
/// gain: vanilla applies it to *every* sound (master 0 skips every
/// play) and it is also the volume of the `master` category, so
/// [`AudioSystem::set_category_volume`] with `"master"` and
/// [`AudioSystem::set_master_volume`] keep the two in sync. For
/// `master`-category events the category level is therefore applied
/// once (through `master`), never squared.
///
/// Prefer the setters over poking `volumes` directly so the master
/// sync and clamping apply.
#[derive(Debug, Clone)]
pub struct AudioSystem {
    pub registry: SoundsRegistry,
    pub volumes: [f32; 9],
    pub master: f32,
}

impl Default for AudioSystem {
    fn default() -> Self {
        AudioSystem::new(SoundsRegistry::default())
    }
}

impl AudioSystem {
    /// System over `registry` with every category and the master
    /// gain at 1.0 (vanilla defaults).
    pub fn new(registry: SoundsRegistry) -> AudioSystem {
        AudioSystem {
            registry,
            volumes: [1.0; 9],
            master: 1.0,
        }
    }

    /// Volume level for a category name. Unknown (non-vanilla-nine)
    /// categories fall back to 1.0: category handling is data-driven,
    /// never a hard-coded event table.
    pub fn category_volume(&self, name: &str) -> f32 {
        match category_index(name) {
            Some(idx) => self.volumes[idx],
            None => 1.0,
        }
    }

    /// Set a category volume, clamped to `0.0..=1.0` (NaN becomes 0).
    /// `"master"` additionally sets the master gain. Returns `false`
    /// (and changes nothing) for a name outside the vanilla nine.
    pub fn set_category_volume(&mut self, name: &str, val: f32) -> bool {
        match category_index(name) {
            Some(idx) => {
                let clamped = clamp_volume(val);
                self.volumes[idx] = clamped;
                if idx == 0 {
                    self.master = clamped;
                }
                true
            }
            None => false,
        }
    }

    /// Set the master gain, clamped to `0.0..=1.0` (NaN becomes 0),
    /// mirroring it into the `master` category volume.
    pub fn set_master_volume(&mut self, val: f32) {
        let clamped = clamp_volume(val);
        self.master = clamped;
        self.volumes[0] = clamped;
    }

    /// Current master gain (see the `master` field).
    pub fn master_volume(&self) -> f32 {
        self.master
    }

    /// Prepare a play of `event`: weighted-pick an entry and fold in
    /// caller volume/pitch, entry volume/pitch, the event's
    /// category level (looked up from registry data, so vanilla
    /// quirks like `step.*` = neutral need no special cases), the
    /// master gain, and distance attenuation `1 - dist/maxDist`
    /// (LINEAR) or none.
    ///
    /// Returns `None` when the master gain is 0 (vanilla skips every
    /// play then — and does not consume an RNG draw), when the event
    /// is missing, or when it has no sounds. A fully attenuated
    /// (gain 0) play still resolves; callers/backends decide whether
    /// to spawn an inaudible voice.
    pub fn resolve(
        &self,
        event: &str,
        rng: &mut JavaRandom,
        caller_vol: f32,
        pitch: f32,
        dist: f32,
        attenuation: Attenuation,
    ) -> Option<ResolvedPlay> {
        if clamp_volume(self.master) <= 0.0 {
            return None;
        }
        let entry = self.registry.pick_entry(event, rng)?;
        let category = self
            .registry
            .category_of(event)
            .unwrap_or_default()
            .to_string();
        let entry_vol = entry.entry_volume();
        let entry_pitch = entry.entry_pitch();
        // The master slider IS the master category volume; applying
        // both volumes[0] and master would square it for sounds like
        // gui.button.press. Other categories use their own level.
        let category_level = if category == "master" {
            1.0
        } else {
            self.category_volume(&category)
        };
        let max_dist = match attenuation {
            Attenuation::Linear => Some(max_dist_for_volume(entry_vol)),
            Attenuation::None => None,
        };
        let gain = effective_gain(
            caller_vol,
            entry_vol,
            category_level,
            self.master,
            dist,
            max_dist,
            attenuation,
        );
        Some(ResolvedPlay {
            event: event.to_string(),
            logical_path: entry.logical_name().to_string(),
            gain,
            pitch: clamp_pitch(pitch * entry_pitch),
            stream: entry.is_streaming(),
            category,
            entry_vol,
            caller_vol,
            category_level,
            master_gain: self.master,
            max_dist,
            attenuation,
        })
    }

    /// Alias for [`AudioSystem::resolve`]: "play preparation" only —
    /// still no audio output in this crate version.
    pub fn play_event(
        &self,
        event: &str,
        rng: &mut JavaRandom,
        caller_vol: f32,
        pitch: f32,
        dist: f32,
        attenuation: Attenuation,
    ) -> Option<ResolvedPlay> {
        self.resolve(event, rng, caller_vol, pitch, dist, attenuation)
    }

    /// Spawn a voice for a resolved play into `manager` at
    /// `position`. Convenience wrapper around
    /// [`ResolvedPlay::to_spawn`] + [`VoiceManager::spawn`].
    pub fn spawn_voice(
        &self,
        manager: &mut VoiceManager,
        resolved: &ResolvedPlay,
        position: [f32; 3],
        loops: bool,
    ) -> u64 {
        manager.spawn(resolved.to_spawn(position, loops))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYNTHETIC: &str = r#"{
        "dig.stone": {
            "category": "block",
            "sounds": ["dig/stone1", "dig/stone2"]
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
        "ambient.weather.thunder": {
            "category": "weather",
            "sounds": [
                {"name": "ambient/weather/thunder1", "volume": 2.5},
                {"name": "ambient/weather/thunder2", "volume": 2.5}
            ]
        },
        "gui.button.press": {
            "category": "master",
            "sounds": ["gui/button"]
        },
        "music.stream": {
            "category": "music",
            "sounds": [{"name": "music/stream/only", "stream": true}]
        },
        "music.streamtest": {
            "category": "music",
            "sounds": [{"name": "music.stream", "type": "event"}]
        },
        "pitch.high": {
            "category": "player",
            "sounds": [{"name": "pitch/high", "pitch": 1.5}]
        },
        "pitch.plain": {
            "category": "player",
            "sounds": ["pitch/plain"]
        }
    }"#;

    fn system() -> AudioSystem {
        AudioSystem::new(parse_sounds_json(SYNTHETIC.as_bytes()).expect("synthetic parses"))
    }

    fn assert_near(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn defaults_are_unity_and_master_category_exists() {
        let sys = system();
        assert_eq!(sys.volumes, [1.0; 9]);
        assert_near(sys.master, 1.0);
        assert_eq!(CATEGORIES.len(), 9);
        assert_eq!(category_index("master"), Some(0));
        assert_eq!(category_index("neutral"), Some(6));
        assert_eq!(category_index("gui"), None); // no gui category in 1.8.9
    }

    #[test]
    fn gain_table_through_resolve() {
        let sys = system();
        let mut rng = JavaRandom::new(42);

        // dig.stone vol 1 at 8 blocks, maxDist 16 -> factor 0.5.
        let dig = sys
            .resolve("dig.stone", &mut rng, 1.0, 1.0, 8.0, Attenuation::Linear)
            .expect("dig resolves");
        assert_near(dig.gain, 0.5);
        assert_eq!(dig.category, "block");
        assert!(dig.logical_path.starts_with("dig/stone"));

        // step: caller vol 0.15 (= StepSound vol 1.0 * 0.15) at 8 -> 0.075.
        let step = sys
            .resolve("step.stone", &mut rng, 0.15, 1.0, 8.0, Attenuation::Linear)
            .expect("step resolves");
        assert_near(step.gain, 0.075);

        // thunder: entry vol 2.5 -> maxDist 40; at 20 -> 2.5 * 0.5.
        let thunder = sys
            .resolve(
                "ambient.weather.thunder",
                &mut rng,
                1.0,
                1.0,
                20.0,
                Attenuation::Linear,
            )
            .expect("thunder resolves");
        assert_near(thunder.gain, 1.25);
        assert_near(thunder.entry_vol, 2.5);
        assert_eq!(thunder.max_dist, Some(40.0));

        // guardian entries declare volume 0.1 in sounds.json.
        let guardian = sys
            .resolve(
                "entity.guardian.curse",
                &mut rng,
                1.0,
                1.0,
                0.0,
                Attenuation::Linear,
            )
            .expect("guardian resolves");
        assert_near(guardian.gain, 0.1);
        assert_near(guardian.entry_vol, 0.1);
    }

    #[test]
    fn master_zero_resolves_none_without_consuming_rng() {
        let mut sys = system();
        sys.set_master_volume(0.0);
        let mut rng = JavaRandom::new(42);
        let mut fresh = JavaRandom::new(42);
        assert!(sys
            .resolve("dig.stone", &mut rng, 1.0, 1.0, 0.0, Attenuation::Linear)
            .is_none());
        // Vanilla skips the play entirely: the RNG stream is untouched.
        assert_eq!(rng.next_int(), fresh.next_int());

        // The "master" category slider is the same master gain.
        let mut sys = system();
        assert!(sys.set_category_volume("master", 0.0));
        assert_near(sys.master, 0.0);
        let mut rng = JavaRandom::new(42);
        assert!(sys
            .play_event("dig.stone", &mut rng, 1.0, 1.0, 0.0, Attenuation::Linear)
            .is_none());
    }

    #[test]
    fn step_category_quirk_is_data_driven_neutral() {
        // step.* is NEUTRAL in vanilla data. The system must follow
        // the registry category, not a hard-coded step->block rule:
        // silencing "block" must not touch step, silencing "neutral"
        // must.
        let mut sys = system();
        let mut rng = JavaRandom::new(42);

        assert!(sys.set_category_volume("block", 0.0));
        let step = sys
            .resolve("step.stone", &mut rng, 1.0, 1.0, 0.0, Attenuation::Linear)
            .unwrap();
        assert_eq!(step.category, "neutral");
        assert_near(step.gain, 1.0);
        let dig = sys
            .resolve("dig.stone", &mut rng, 1.0, 1.0, 0.0, Attenuation::Linear)
            .unwrap();
        assert_near(dig.gain, 0.0);

        assert!(sys.set_category_volume("block", 1.0));
        assert!(sys.set_category_volume("neutral", 0.5));
        let step = sys
            .resolve("step.stone", &mut rng, 1.0, 1.0, 0.0, Attenuation::Linear)
            .unwrap();
        assert_near(step.gain, 0.5);
    }

    #[test]
    fn category_volumes_clamp_and_master_not_doubled() {
        let mut sys = system();
        assert!(sys.set_category_volume("block", 2.0));
        assert_near(sys.category_volume("block"), 1.0);
        assert!(sys.set_category_volume("BLOCK", -1.0)); // case-insensitive
        assert_near(sys.category_volume("block"), 0.0);
        assert!(!sys.set_category_volume("no.such.category", 0.5));
        assert_near(sys.category_volume("no.such.category"), 1.0);

        // gui.button.press is category MASTER: master 0.5 applies once.
        assert!(sys.set_category_volume("block", 1.0));
        sys.set_master_volume(0.5);
        let mut rng = JavaRandom::new(42);
        let click = sys
            .resolve(
                "gui.button.press",
                &mut rng,
                1.0,
                1.0,
                100.0,
                Attenuation::None,
            )
            .unwrap();
        assert_near(click.gain, 0.5);
    }

    #[test]
    fn pitch_multiplies_entry_then_clamps() {
        let sys = system();
        let mut rng = JavaRandom::new(42);
        // Entry pitch 1.5 * caller 2.0 = 3.0 -> clamped to 2.0.
        let high = sys
            .resolve("pitch.high", &mut rng, 1.0, 2.0, 0.0, Attenuation::Linear)
            .unwrap();
        assert_near(high.pitch, 2.0);
        // Caller pitch 0.1 with no entry pitch -> clamped up to 0.5.
        let low = sys
            .resolve("pitch.plain", &mut rng, 1.0, 0.1, 0.0, Attenuation::Linear)
            .unwrap();
        assert_near(low.pitch, 0.5);
    }

    #[test]
    fn stream_flag_and_none_attenuation_survive_expansion() {
        let sys = system();
        let mut rng = JavaRandom::new(42);
        let play = sys
            .resolve(
                "music.streamtest", // -> event -> music.stream (stream:true)
                &mut rng,
                1.0,
                1.0,
                999.0,
                Attenuation::None,
            )
            .unwrap();
        assert_eq!(play.logical_path, "music/stream/only");
        assert!(play.stream);
        assert_near(play.gain, 1.0); // None attenuation ignores distance
        assert_eq!(play.max_dist, None);
    }

    #[test]
    fn resolve_missing_event_is_none() {
        let sys = system();
        let mut rng = JavaRandom::new(42);
        assert!(sys
            .resolve(
                "no.such.event",
                &mut rng,
                1.0,
                1.0,
                0.0,
                Attenuation::Linear
            )
            .is_none());
    }

    #[test]
    fn resolved_play_spawns_moving_voice() {
        let sys = system();
        let mut rng = JavaRandom::new(42);
        let resolved = sys
            .resolve("dig.stone", &mut rng, 1.0, 1.0, 0.0, Attenuation::Linear)
            .unwrap();
        let mut manager = VoiceManager::new();
        let id = sys.spawn_voice(&mut manager, &resolved, [0.0, 0.0, 0.0], false);
        let voice = manager.get(id).expect("voice spawned");
        assert_eq!(voice.event, "dig.stone");
        assert!(!voice.streaming);
        assert!(!voice.loops);

        assert!(manager.update_position(id, [8.0, 0.0, 0.0], [0.0, 0.0, 0.0]));
        assert_near(manager.get(id).unwrap().gain, 0.5);
    }
}
