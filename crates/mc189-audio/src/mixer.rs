//! Pure gain/pitch math and voice bookkeeping (no audio output yet).
//!
//! Vanilla 1.8.9 attenuation has two layers, reproduced here from the
//! audio spec:
//! * Minecraft layer: `maxDist = volume <= 1 ? 16 : 16 * volume`
//!   (a floor of 16 blocks — *not* modern `16 * volume` for quiet
//!   sounds, which would shrink quiet sounds' range).
//! * Paulscode layer: LINEAR gain falloff `1 - dist / maxDist`,
//!   reaching 0 at `maxDist`.
//!
//! Pitch is clamped to `[0.5, 2.0]`.
//!
//! [`VoiceManager`] is pure state: it tracks up to 64 voices, steals
//! the quietest voice when full, and recomputes gains as voices move.
//! Decoding (`symphonia`) and device output (`cpal`) will consume
//! these voices later behind the `playback` feature; nothing in this
//! module performs I/O.

use std::cmp::Ordering;

/// Hard cap on simultaneous voices (vanilla sound manager pool).
pub const MAX_VOICES: usize = 64;

/// Distance attenuation mode for a voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Attenuation {
    /// Vanilla world sounds: LINEAR falloff to 0 at `maxDist`.
    #[default]
    Linear,
    /// No distance falloff (UI sounds, music ticker): gain is
    /// distance-independent.
    None,
}

/// Maximum audible distance for an entry `volume`, Minecraft layer:
/// `volume <= 1 ? 16 : 16 * volume`. NaN and non-positive volumes
/// fall back to the 16-block floor.
pub fn max_dist_for_volume(vol: f32) -> f32 {
    if vol.is_nan() || vol <= 1.0 {
        16.0
    } else {
        16.0 * vol
    }
}

/// Clamp a pitch multiplier to vanilla's `[0.5, 2.0]` range.
/// NaN (a caller bug) maps to the neutral pitch 1.0.
pub fn clamp_pitch(p: f32) -> f32 {
    if p.is_nan() {
        1.0
    } else {
        p.clamp(0.5, 2.0)
    }
}

/// Sanitize a gain component: NaN becomes 0 (silence rather than
/// poisoned state), negatives clamp to 0, positives pass through
/// unclamped above (entry volumes > 1 intentionally exceed 1).
fn gain_component(v: f32) -> f32 {
    if v.is_nan() || v < 0.0 {
        0.0
    } else {
        v
    }
}

/// Effective gain of a sound at distance `dist`:
///
/// ```text
/// gain = caller_vol * entry_vol * category_level * master_gain * factor
/// factor = 1                                 (attenuation == None)
/// factor = 0            if dist >= maxDist   (attenuation == Linear)
/// factor = 1            if dist <= 0
/// factor = 1 - dist/maxDist   otherwise     (LINEAR falloff)
/// ```
///
/// `max_dist` is the caller-computed Minecraft-layer maximum (see
/// [`max_dist_for_volume`]); when it is `None` (or not a positive
/// finite number) the 16-block default applies. A negative or NaN
/// distance is treated as 0 (at the listener).
pub fn effective_gain(
    caller_vol: f32,
    entry_vol: f32,
    category_level: f32,
    master_gain: f32,
    dist: f32,
    max_dist: Option<f32>,
    attenuation: Attenuation,
) -> f32 {
    let factor = match attenuation {
        Attenuation::None => 1.0,
        Attenuation::Linear => {
            let max = match max_dist {
                Some(m) if m > 0.0 && m.is_finite() => m,
                _ => 16.0,
            };
            let d = if dist.is_nan() { 0.0 } else { dist };
            if d <= 0.0 {
                1.0
            } else if d >= max {
                0.0
            } else {
                1.0 - d / max
            }
        }
    };
    gain_component(caller_vol)
        * gain_component(entry_vol)
        * gain_component(category_level)
        * gain_component(master_gain)
        * factor
}

/// Parameters needed to spawn a [`Voice`] and to recompute its gain
/// as it moves. Build one from a resolved play (see
/// `crate::ResolvedPlay::to_spawn`) or fill it in directly.
///
/// Consistency contract: `gain` is the effective gain at spawn time
/// and the `*_vol`/`*_gain` components are the very inputs that
/// produced it via [`effective_gain`] at the spawn distance.
/// [`VoiceManager::update_position`] recomputes purely from the
/// components, so inconsistent components silently override `gain`
/// on the first position update.
#[derive(Debug, Clone, PartialEq)]
pub struct VoiceSpawn {
    /// Sound event name (e.g. `"dig.stone"`), for logging/lookup.
    pub event: String,
    /// Initial effective gain, already resolved by the caller.
    pub gain: f32,
    /// Pitch multiplier (clamped to `[0.5, 2.0]` on spawn).
    pub pitch: f32,
    /// Whether the voice loops (records, music beds).
    pub loops: bool,
    /// Whether the voice streams (`stream: true` entries) instead of
    /// being fully decoded.
    pub streaming: bool,
    /// World position of the voice at spawn.
    pub position: [f32; 3],
    /// Caller-side volume (e.g. `StepSound` dig/step quirks already
    /// folded in by the caller at the call site).
    pub caller_vol: f32,
    /// Entry volume from `sounds.json` (default 1.0).
    pub entry_vol: f32,
    /// Category volume level (0..1) captured at spawn.
    pub category_level: f32,
    /// Master gain captured at spawn.
    pub master_gain: f32,
    /// Minecraft-layer max distance; `None` means the 16 default.
    pub max_dist: Option<f32>,
    /// Attenuation mode for recomputation.
    pub attenuation: Attenuation,
}

impl VoiceSpawn {
    /// Minimal spawn: unity volumes, no attenuation, at the origin.
    /// Adjust the public fields afterwards for world sounds.
    pub fn new(event: impl Into<String>, gain: f32, pitch: f32) -> Self {
        VoiceSpawn {
            event: event.into(),
            gain,
            pitch,
            loops: false,
            streaming: false,
            position: [0.0, 0.0, 0.0],
            caller_vol: 1.0,
            entry_vol: 1.0,
            category_level: 1.0,
            master_gain: 1.0,
            max_dist: None,
            attenuation: Attenuation::None,
        }
    }
}

/// One tracked voice: identity, current effective gain/pitch, and
/// every input needed to recompute the gain when it moves.
#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    /// Monotonically increasing voice id, unique per manager.
    pub id: u64,
    /// Sound event name this voice plays.
    pub event: String,
    /// Current effective gain (recomputed by
    /// [`VoiceManager::update_position`]).
    pub gain: f32,
    /// Clamped pitch multiplier.
    pub pitch: f32,
    pub loops: bool,
    pub streaming: bool,
    /// Current world position.
    pub position: [f32; 3],
    /// Distance to the listener at the last position update.
    pub distance: f32,
    pub caller_vol: f32,
    pub entry_vol: f32,
    pub category_level: f32,
    pub master_gain: f32,
    pub max_dist: Option<f32>,
    pub attenuation: Attenuation,
}

impl Voice {
    fn from_spawn(id: u64, spawn: VoiceSpawn) -> Voice {
        Voice {
            id,
            event: spawn.event,
            gain: gain_component(spawn.gain),
            pitch: clamp_pitch(spawn.pitch),
            loops: spawn.loops,
            streaming: spawn.streaming,
            position: spawn.position,
            distance: 0.0,
            caller_vol: spawn.caller_vol,
            entry_vol: spawn.entry_vol,
            category_level: spawn.category_level,
            master_gain: spawn.master_gain,
            max_dist: spawn.max_dist,
            attenuation: spawn.attenuation,
        }
    }

    /// Recompute the effective gain for a listener at `listener`.
    fn update_gain(&mut self, listener: [f32; 3]) {
        let dx = self.position[0] - listener[0];
        let dy = self.position[1] - listener[1];
        let dz = self.position[2] - listener[2];
        self.distance = (dx * dx + dy * dy + dz * dz).sqrt();
        self.gain = effective_gain(
            self.caller_vol,
            self.entry_vol,
            self.category_level,
            self.master_gain,
            self.distance,
            self.max_dist,
            self.attenuation,
        );
    }
}

/// Pure voice pool: at most [`MAX_VOICES`] voices, stealing the
/// quietest when full. No audio output happens here; a future
/// `playback` backend will drain these voices into a mixer.
#[derive(Debug, Clone)]
pub struct VoiceManager {
    pub voices: Vec<Voice>,
    cap: usize,
    next_id: u64,
}

impl Default for VoiceManager {
    fn default() -> Self {
        Self::new()
    }
}

impl VoiceManager {
    /// Empty manager with the vanilla 64-voice cap.
    pub fn new() -> VoiceManager {
        VoiceManager {
            voices: Vec::new(),
            cap: MAX_VOICES,
            next_id: 1,
        }
    }

    /// Empty manager with a smaller cap (clamped to `1..=MAX_VOICES`).
    /// The hard ceiling stays 64: larger pools are not vanilla.
    pub fn with_cap(cap: usize) -> VoiceManager {
        let mut manager = VoiceManager::new();
        manager.cap = cap.clamp(1, MAX_VOICES);
        manager
    }

    /// Voice cap in effect (never above [`MAX_VOICES`]).
    pub fn cap(&self) -> usize {
        self.cap
    }

    pub fn len(&self) -> usize {
        self.voices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.voices.is_empty()
    }

    /// Look up a voice by id.
    pub fn get(&self, id: u64) -> Option<&Voice> {
        self.voices.iter().find(|v| v.id == id)
    }

    /// Id of the quietest voice (lowest current gain; oldest on ties),
    /// i.e. the next voice a spawn would steal.
    pub fn quietest_id(&self) -> Option<u64> {
        self.quietest_index().map(|idx| self.voices[idx].id)
    }

    fn quietest_index(&self) -> Option<usize> {
        let mut best: Option<usize> = None;
        for (idx, voice) in self.voices.iter().enumerate() {
            match best {
                None => best = Some(idx),
                Some(b) => {
                    // Gains are sanitized non-NaN at spawn/update, so
                    // partial_cmp cannot fail; fall back to keeping
                    // the incumbent defensively.
                    if voice.gain.partial_cmp(&self.voices[b].gain) == Some(Ordering::Less) {
                        best = Some(idx);
                    }
                }
            }
        }
        best
    }

    /// Spawn a voice, stealing the quietest existing voice when the
    /// pool is at capacity. Returns the new voice id.
    pub fn spawn(&mut self, spawn: VoiceSpawn) -> u64 {
        if self.voices.len() >= self.cap {
            if let Some(idx) = self.quietest_index() {
                self.voices.remove(idx);
            }
        }
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1).max(1);
        self.voices.push(Voice::from_spawn(id, spawn));
        id
    }

    /// Move voice `id` to `position` relative to a listener at
    /// `listener`, recomputing its gain (the per-tick update for
    /// moving voices/sources). Returns `false` for an unknown id.
    pub fn update_position(&mut self, id: u64, position: [f32; 3], listener: [f32; 3]) -> bool {
        match self.voices.iter_mut().find(|v| v.id == id) {
            Some(voice) => {
                voice.position = position;
                voice.update_gain(listener);
                true
            }
            None => false,
        }
    }

    /// Remove voice `id`. Returns `false` for an unknown id.
    pub fn stop(&mut self, id: u64) -> bool {
        match self.voices.iter().position(|v| v.id == id) {
            Some(idx) => {
                self.voices.remove(idx);
                true
            }
            None => false,
        }
    }

    /// Remove all voices.
    pub fn clear(&mut self) {
        self.voices.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_near(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn gain_table_reference_values() {
        // dig.stone: caller vol 1, entry vol 1, at 8 blocks, maxDist 16
        // -> LINEAR factor 0.5.
        assert_near(
            effective_gain(1.0, 1.0, 1.0, 1.0, 8.0, Some(16.0), Attenuation::Linear),
            0.5,
        );
        // step: StepSound volume 1.0 * 0.15 = 0.15 caller vol, same
        // distance/maxDist -> 0.15 * 0.5.
        assert_near(
            effective_gain(0.15, 1.0, 1.0, 1.0, 8.0, Some(16.0), Attenuation::Linear),
            0.075,
        );
        // Same product when the 0.15 rides on the entry volume instead.
        assert_near(
            effective_gain(1.0, 0.15, 1.0, 1.0, 8.0, Some(16.0), Attenuation::Linear),
            0.075,
        );
        // thunder: entry volume 2.5 -> maxDist 40; at 20 blocks the
        // factor is 0.5, so gain = 2.5 * 0.5 = 1.25.
        assert_near(max_dist_for_volume(2.5), 40.0);
        assert_near(
            effective_gain(1.0, 2.5, 1.0, 1.0, 20.0, Some(40.0), Attenuation::Linear),
            1.25,
        );
    }

    #[test]
    fn gain_boundaries_and_none_attenuation() {
        // At the listener and beyond maxDist.
        assert_near(
            effective_gain(1.0, 1.0, 1.0, 1.0, 0.0, Some(16.0), Attenuation::Linear),
            1.0,
        );
        assert_near(
            effective_gain(1.0, 1.0, 1.0, 1.0, 16.0, Some(16.0), Attenuation::Linear),
            0.0,
        );
        assert_near(
            effective_gain(1.0, 1.0, 1.0, 1.0, 100.0, Some(16.0), Attenuation::Linear),
            0.0,
        );
        // None attenuation ignores distance entirely, even far away.
        assert_near(
            effective_gain(1.0, 1.0, 1.0, 1.0, 1000.0, None, Attenuation::None),
            1.0,
        );
        // Linear with no explicit max falls back to Minecraft's 16.
        assert_near(
            effective_gain(1.0, 1.0, 1.0, 1.0, 8.0, None, Attenuation::Linear),
            0.5,
        );
        // Category and master levels multiply in.
        assert_near(
            effective_gain(1.0, 1.0, 0.5, 0.5, 0.0, None, Attenuation::None),
            0.25,
        );
        // Zero master silences (the upstream AudioSystem turns this
        // into a None resolution; the mixer itself just zeroes).
        assert_near(
            effective_gain(1.0, 1.0, 1.0, 0.0, 0.0, None, Attenuation::None),
            0.0,
        );
    }

    #[test]
    fn max_dist_floor_and_scaling() {
        assert_near(max_dist_for_volume(0.1), 16.0); // guardian-quiet: still 16
        assert_near(max_dist_for_volume(1.0), 16.0);
        assert_near(max_dist_for_volume(1.5), 24.0);
        assert_near(max_dist_for_volume(2.5), 40.0);
        assert_near(max_dist_for_volume(0.0), 16.0);
        assert_near(max_dist_for_volume(-3.0), 16.0);
        assert_near(max_dist_for_volume(f32::NAN), 16.0);
    }

    #[test]
    fn pitch_clamp_range() {
        assert_near(clamp_pitch(1.0), 1.0);
        assert_near(clamp_pitch(0.1), 0.5);
        assert_near(clamp_pitch(0.5), 0.5);
        assert_near(clamp_pitch(2.0), 2.0);
        assert_near(clamp_pitch(3.7), 2.0);
        assert_near(clamp_pitch(f32::NAN), 1.0);
        assert_near(clamp_pitch(f32::INFINITY), 2.0);
        assert_near(clamp_pitch(f32::NEG_INFINITY), 0.5);
    }

    fn world_spawn(event: &str, gain: f32) -> VoiceSpawn {
        VoiceSpawn {
            // Components consistent with `gain` at distance 0
            // (see the VoiceSpawn consistency contract).
            caller_vol: gain,
            entry_vol: 1.0,
            category_level: 1.0,
            master_gain: 1.0,
            max_dist: Some(16.0),
            attenuation: Attenuation::Linear,
            ..VoiceSpawn::new(event, gain, 1.0)
        }
    }

    #[test]
    fn spawn_steals_quietest_at_cap() {
        let mut manager = VoiceManager::with_cap(64);
        // 64 voices with strictly increasing gains 0.01, 0.02, ...
        for i in 0..64 {
            manager.spawn(world_spawn("dig.stone", 0.01 * (i as f32 + 1.0)));
        }
        assert_eq!(manager.len(), 64);
        let quietest_before = manager.quietest_id().expect("pool full");
        assert_eq!(quietest_before, 1); // gain 0.01, the first spawn

        let new_id = manager.spawn(world_spawn("dig.stone", 5.0));
        assert_eq!(manager.len(), 64);
        assert!(manager.get(quietest_before).is_none(), "quietest stolen");
        assert!(manager.get(new_id).is_some());
        // The next quietest is now the 0.02 voice.
        assert_eq!(manager.quietest_id(), Some(2));
    }

    #[test]
    fn update_position_recomputes_gain() {
        let mut manager = VoiceManager::new();
        let id = manager.spawn(world_spawn("dig.stone", 1.0));
        let origin = [0.0, 0.0, 0.0];

        assert!(manager.update_position(id, [8.0, 0.0, 0.0], origin));
        assert_near(manager.get(id).unwrap().gain, 0.5);

        // 3D distance: (3,4,0) is 5 blocks from the origin
        // -> factor 1 - 5/16 = 0.6875.
        assert!(manager.update_position(id, [3.0, 4.0, 0.0], origin));
        assert_near(manager.get(id).unwrap().distance, 5.0);
        assert_near(manager.get(id).unwrap().gain, 0.6875);

        // Moving the listener onto the voice restores full gain;
        // moving beyond maxDist silences it.
        assert!(manager.update_position(id, [3.0, 4.0, 0.0], [3.0, 4.0, 0.0]));
        assert_near(manager.get(id).unwrap().gain, 1.0);
        assert!(manager.update_position(id, [100.0, 0.0, 0.0], origin));
        assert_near(manager.get(id).unwrap().gain, 0.0);

        assert!(!manager.update_position(9999, origin, origin));
    }

    #[test]
    fn update_position_keeps_gain_without_attenuation() {
        let mut manager = VoiceManager::new();
        let mut spawn = VoiceSpawn::new("gui.button.press", 0.8, 1.0);
        spawn.caller_vol = 0.8; // component that produced gain 0.8
        spawn.attenuation = Attenuation::None;
        let id = manager.spawn(spawn);
        assert!(manager.update_position(id, [500.0, 0.0, 0.0], [0.0, 0.0, 0.0]));
        assert_near(manager.get(id).unwrap().gain, 0.8);
    }

    #[test]
    fn spawn_clamps_pitch_and_stop_removes() {
        let mut manager = VoiceManager::new();
        let id = manager.spawn(VoiceSpawn::new("mob.pig.say", 1.0, 9.0));
        assert_near(manager.get(id).unwrap().pitch, 2.0);
        assert!(manager.stop(id));
        assert!(!manager.stop(id));
        assert!(manager.is_empty());
    }
}
