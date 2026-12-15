//! Wave 4 (I8, spec §10): pure [`AnimalEvent`] → 1.8.9 sound-event-name
//! mapper. **No audio playback** — Wave 72 consumes this; I7 only logs the
//! names. Spec §10 froze exactly one function for this unit
//! ([`sound_name`]); there is deliberately **no ambient scheduler here** —
//! ambient triggering is I3's `AnimalWorld::tick` (it emits
//! [`AnimalEvent::Ambient`]), this module only names the sound for an
//! event that already happened.
//!
//! # Evidence (read from the prepared tree, 2026-12-15)
//!
//! `local-assets/vanilla-1.8.9/assets/minecraft/sounds.json` (246 keys)
//! carries exactly these 13 keys for the four Wave-4 species, and every
//! `.ogg` they reference exists under `sounds/mob/<species>/`:
//!
//! | Key | Files |
//! |---|---|
//! | `mob.pig.say` / `mob.pig.death` / `mob.pig.step` | say1–3, death, step1–5 |
//! | `mob.sheep.say` / `mob.sheep.shear` / `mob.sheep.step` | say1–3, shear, step1–5 |
//! | `mob.cow.say` / `mob.cow.hurt` / `mob.cow.step` | say1–4, hurt1–3, step1–4 |
//! | `mob.chicken.say` / `mob.chicken.hurt` / `mob.chicken.plop` / `mob.chicken.step` | say1–3, hurt1–2, plop, step1–2 |
//!
//! Absent on disk (verified by key lookup): `mob.pig.hurt`,
//! `mob.sheep.hurt`, `mob.sheep.death`, `mob.cow.death`,
//! `mob.chicken.death`, and any per-species `*.eat` (only the player-wide
//! `random.eat` exists). [`AnimalEvent`] has no Step/Eat variants, so the
//! four `mob.*.step` keys and `random.eat` have no row below — they become
//! mappable only if a future wave adds such events.
//!
//! # Mapping table (confidence per row)
//!
//! `DIRECT` = the key exists in sounds.json and its name matches the
//! event. `FALLBACK` = no dedicated key exists for this species; the row
//! maps to the existing key vanilla 1.8.9 plays for that situation
//! (recalled entity sound-method behaviour — the key itself is
//! disk-verified HIGH, the assignment is the recall).
//!
//! | Species | Event | Sound | Basis | Conf. |
//! |---|---|---|---|---|
//! | Pig | Ambient | `mob.pig.say` | DIRECT | HIGH |
//! | Pig | Hurt | `mob.pig.say` | FALLBACK (no `mob.pig.hurt`) | MED |
//! | Pig | Died | `mob.pig.death` | DIRECT | HIGH |
//! | Pig | LayEgg | — | only chickens lay eggs | HIGH |
//! | Pig | Shear | — | only sheep are sheared (Wave 4) | HIGH |
//! | Sheep | Ambient | `mob.sheep.say` | DIRECT | HIGH |
//! | Sheep | Hurt | `mob.sheep.say` | FALLBACK (no `mob.sheep.hurt`) | MED |
//! | Sheep | Died | `mob.sheep.say` | FALLBACK (no `mob.sheep.death`) | MED |
//! | Sheep | LayEgg | — | only chickens lay eggs | HIGH |
//! | Sheep | Shear | `mob.sheep.shear` | DIRECT | HIGH |
//! | Cow | Ambient | `mob.cow.say` | DIRECT | HIGH |
//! | Cow | Hurt | `mob.cow.hurt` | DIRECT | HIGH |
//! | Cow | Died | `mob.cow.hurt` | FALLBACK (no `mob.cow.death`) | MED |
//! | Cow | LayEgg | — | only chickens lay eggs | HIGH |
//! | Cow | Shear | — | only sheep are sheared (Wave 4) | HIGH |
//! | Chicken | Ambient | `mob.chicken.say` | DIRECT | HIGH |
//! | Chicken | Hurt | `mob.chicken.hurt` | DIRECT | HIGH |
//! | Chicken | Died | `mob.chicken.say` | FALLBACK (no `mob.chicken.death`) | LOW |
//! | Chicken | LayEgg | `mob.chicken.plop` | DIRECT key; plop is the egg-lay sound | MED |
//! | Chicken | Shear | — | only sheep are sheared (Wave 4) | HIGH |

use crate::animals::{AnimalEvent, AnimalKind};

/// The 1.8.9 sound-event name for `ev` on an animal of species `kind`, or
/// `None` when that species/event combination is silent (see the module
/// table). Pure: no audio, no I/O, no state.
///
/// For [`AnimalEvent::Died`] the kind embedded in the event is
/// authoritative (the dead animal is already removed from the world when
/// its event is drained, so the embedded kind is the only species source);
/// `kind` is ignored for that variant. For every other variant `kind`
/// selects the species (those variants carry only the animal id).
pub fn sound_name(kind: AnimalKind, ev: &AnimalEvent) -> Option<&'static str> {
    match ev {
        AnimalEvent::Ambient { .. } => Some(match kind {
            AnimalKind::Pig => "mob.pig.say",
            AnimalKind::Sheep => "mob.sheep.say",
            AnimalKind::Cow => "mob.cow.say",
            AnimalKind::Chicken => "mob.chicken.say",
        }),
        AnimalEvent::Hurt { .. } => Some(match kind {
            // No mob.pig.hurt / mob.sheep.hurt key in 1.8.9 sounds.json;
            // vanilla plays the ambient "say" sound on hurt (FALLBACK).
            AnimalKind::Pig => "mob.pig.say",
            AnimalKind::Sheep => "mob.sheep.say",
            AnimalKind::Cow => "mob.cow.hurt",
            AnimalKind::Chicken => "mob.chicken.hurt",
        }),
        AnimalEvent::Died {
            kind: died_kind, ..
        } => Some(match died_kind {
            AnimalKind::Pig => "mob.pig.death",
            // No dedicated death key for these species in 1.8.9 (FALLBACK
            // to the sound vanilla plays on death; see module table).
            AnimalKind::Sheep => "mob.sheep.say",
            AnimalKind::Cow => "mob.cow.hurt",
            AnimalKind::Chicken => "mob.chicken.say",
        }),
        AnimalEvent::LayEgg { .. } => match kind {
            // Egg laying is not silent in 1.8.9: mob.chicken.plop.
            AnimalKind::Chicken => Some("mob.chicken.plop"),
            _ => None,
        },
        AnimalEvent::Shear { .. } => match kind {
            AnimalKind::Sheep => Some("mob.sheep.shear"),
            _ => None,
        },
    }
}

/// Alias of [`sound_name`] under the name used by the I8 brief
/// (`sound_for_event`). Identical pure mapping.
pub fn sound_for_event(kind: AnimalKind, ev: &AnimalEvent) -> Option<&'static str> {
    sound_name(kind, ev)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animals::AnimalKind as K;
    use std::path::{Path, PathBuf};

    fn ev(kind: K, variant: u8) -> AnimalEvent {
        match variant {
            0 => AnimalEvent::Hurt { id: 7, amount: 2.0 },
            1 => AnimalEvent::Died { id: 7, kind },
            2 => AnimalEvent::Ambient { id: 7 },
            3 => AnimalEvent::LayEgg {
                id: 7,
                pos: [1.0, 64.0, 2.0],
            },
            _ => AnimalEvent::Shear { id: 7 },
        }
    }

    /// Full kind × event table from the module doc (spec §10: every
    /// combination either maps or explicitly returns None).
    #[test]
    fn full_mapping_table() {
        //            Hurt               Died               Ambient            LayEgg               Shear
        let expected: [(K, [Option<&str>; 5]); 4] = [
            (
                K::Pig,
                [
                    Some("mob.pig.say"),   // Hurt (fallback, no pig.hurt key)
                    Some("mob.pig.death"), // Died
                    Some("mob.pig.say"),   // Ambient
                    None,                  // LayEgg: chickens only
                    None,                  // Shear: sheep only
                ],
            ),
            (
                K::Sheep,
                [
                    Some("mob.sheep.say"),   // Hurt (fallback, no sheep.hurt key)
                    Some("mob.sheep.say"),   // Died (fallback, no sheep.death key)
                    Some("mob.sheep.say"),   // Ambient
                    None,                    // LayEgg
                    Some("mob.sheep.shear"), // Shear
                ],
            ),
            (
                K::Cow,
                [
                    Some("mob.cow.hurt"), // Hurt
                    Some("mob.cow.hurt"), // Died (fallback, no cow.death key)
                    Some("mob.cow.say"),  // Ambient
                    None,                 // LayEgg
                    None,                 // Shear
                ],
            ),
            (
                K::Chicken,
                [
                    Some("mob.chicken.hurt"), // Hurt
                    Some("mob.chicken.say"),  // Died (fallback, no chicken.death key)
                    Some("mob.chicken.say"),  // Ambient
                    Some("mob.chicken.plop"), // LayEgg
                    None,                     // Shear
                ],
            ),
        ];
        for (kind, row) in expected {
            for (variant, want) in row.iter().enumerate() {
                let event = ev(kind, variant as u8);
                assert_eq!(
                    sound_name(kind, &event),
                    *want,
                    "{kind:?} variant {variant}"
                );
                // The brief's alias must agree everywhere.
                assert_eq!(sound_for_event(kind, &event), *want);
            }
        }
    }

    #[test]
    fn died_uses_embedded_kind_over_passed_kind() {
        // The dead animal is gone when its event is drained; the embedded
        // kind is the only species source for Died.
        let event = AnimalEvent::Died {
            id: 3,
            kind: K::Cow,
        };
        assert_eq!(sound_name(K::Pig, &event), Some("mob.cow.hurt"));
        let event = AnimalEvent::Died {
            id: 3,
            kind: K::Pig,
        };
        assert_eq!(sound_name(K::Sheep, &event), Some("mob.pig.death"));
    }

    #[test]
    fn silent_combinations_return_none() {
        for kind in [K::Pig, K::Sheep, K::Cow] {
            assert_eq!(
                sound_name(kind, &ev(kind, 3)),
                None,
                "{kind:?} must not lay eggs"
            );
        }
        for kind in [K::Pig, K::Cow, K::Chicken] {
            assert_eq!(
                sound_name(kind, &ev(kind, 4)),
                None,
                "{kind:?} must have no shear sound"
            );
        }
    }

    /// Every non-None mapped name must be a real top-level key in the
    /// prepared 1.8.9 `sounds.json`. Soft-skips when the prepared tree is
    /// absent (CASCADE_ASSETS override, same convention as the render
    /// crate's real-tree tests). Key presence is checked textually
    /// (`"<name>":`) — mc189-sim has no JSON dependency and F4 forbids
    /// adding one for a test.
    #[test]
    fn mapped_names_exist_in_sounds_json_when_assets_present() {
        let root: PathBuf = match std::env::var_os("CASCADE_ASSETS") {
            Some(v) if !v.is_empty() => PathBuf::from(v),
            _ => Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-assets/vanilla-1.8.9"),
        };
        let json_path = root.join("assets/minecraft/sounds.json");
        let Ok(content) = std::fs::read_to_string(&json_path) else {
            return; // soft-skip: no prepared tree on this machine
        };
        let mut checked = 0usize;
        for kind in K::all() {
            for variant in 0..5u8 {
                if let Some(name) = sound_name(kind, &ev(kind, variant)) {
                    // Quoted dotted names occur only as keys in
                    // sounds.json (values use "mob/pig/say1" slashes).
                    let key = format!("\"{name}\"");
                    assert!(
                        content.contains(&key),
                        "mapped sound {name} is not a sounds.json key"
                    );
                    checked += 1;
                }
            }
        }
        assert!(checked > 0, "table must map at least one sound");
    }
}
