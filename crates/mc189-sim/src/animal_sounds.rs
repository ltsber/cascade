//! Wave 4 + Wave 5 + Wave 6 (I8, specs W4 §10 / W5 §11.1 / W6 §11.1):
//! pure [`AnimalEvent`] →
//! 1.8.9 sound-event-name mapper. **No audio playback** — Wave 72
//! consumes this; I7 only logs the names. Specs froze exactly one
//! function for this unit ([`sound_name`]); there is deliberately
//! **no ambient scheduler here** — ambient triggering is I3's
//! `AnimalWorld::tick` (it emits [`AnimalEvent::Ambient`]), this
//! module only names the sound for an event that already happened.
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
//! Wave-5 additions, same file (246 keys total, verified by key lookup):
//!
//! | Species / family | Keys present in `sounds.json` |
//! |---|---|
//! | Rabbit (4) | `mob.rabbit.{idle,hurt,hop,death}` |
//! | Horse (12) | `mob.horse.{angry,armor,breathe,death,gallop,hit,idle,jump,land,leather,soft,wood}` |
//! | Donkey (4) | `mob.horse.donkey.{angry,death,hit,idle}` |
//! | Skeleton horse (3) | `mob.horse.skeleton.{death,hit,idle}` |
//! | Zombie horse (3) | `mob.horse.zombie.{death,hit,idle}` |
//! | Mule (0) | no `mob.horse.mule.*` and no `mob.mule.*` keys |
//! | Wolf (9) | `mob.wolf.{bark,death,growl,howl,hurt,panting,shake,step,whine}` |
//! | Ocelot via cat (5) | `mob.cat.{meow,hitt,purr,purreow,hiss}` (key really is `hitt`); no `mob.ocelot.*` keys |
//! | Bat (5) | `mob.bat.{idle,hurt,death,loop,takeoff}` |
//! | Squid (0) | no `mob.squid.*` keys at all — silent in 1.8.9 |
//!
//! Wave-6 addition, same file (246 keys total, re-verified 2026-12-15):
//!
//! | Species | Keys present in `sounds.json` |
//! |---|---|
//! | Mooshroom (0) | no `mob.mooshroom.*` and no `mob.mushroom.*` keys at all — shares the cow keys (`mob.cow.{say,hurt,step}`) per spec §11.1 |
//!
//! Absent on disk (verified by key lookup): `mob.pig.hurt`,
//! `mob.sheep.hurt`, `mob.sheep.death`, `mob.cow.death`,
//! `mob.chicken.death`, `mob.cat.death`, any `mob.mule.*` /
//! `mob.horse.mule.*`, `mob.horse.skeleton.angry`,
//! `mob.horse.zombie.angry`, any `mob.squid.*`, any `mob.ocelot.*`,
//! any `mob.mooshroom.*` / `mob.mushroom.*`,
//! any dedicated `*.tame` / `*.born` / `*.grow*` / `*.milk*` key, and
//! any per-species `*.eat` (only the player-wide `random.eat` exists).
//! [`AnimalEvent`] has no Step/Eat/Hop/Takeoff variants, so the
//! `mob.*.step` keys, `mob.rabbit.hop`, `mob.bat.{loop,takeoff}`,
//! `mob.horse.{breathe,gallop,jump,land,leather,armor,soft,wood}`,
//! `mob.wolf.{growl,howl,panting,shake}`, `mob.cat.{purr,purreow}` and
//! `random.eat` have no row below — they become mappable only if a
//! future wave adds such events (rabbit `hop` has no event ⇒ no row
//! maps to it, spec §11.1).
//!
//! # Mapping table (confidence per row)
//!
//! `DIRECT` = the key exists in sounds.json and its name matches the
//! event. `FALLBACK` = no dedicated key exists for this species; the row
//! maps to the existing key vanilla 1.8.9 plays for that situation
//! (recalled entity sound-method behaviour — the key itself is
//! disk-verified HIGH, the assignment is the recall). Confidence is
//! HIGH / MED / LOW; every FALLBACK row is marked as such below and in
//! the code.
//!
//! Core rows (Ambient / Hurt / Died):
//!
//! | Species | Ambient | Hurt | Died (embedded kind) | Basis / Conf. |
//! |---|---|---|---|---|
//! | Pig | `mob.pig.say` | `mob.pig.say` | `mob.pig.death` | Ambient DIRECT/HIGH; Hurt FALLBACK (no `mob.pig.hurt`) MED; Died DIRECT/HIGH |
//! | Sheep | `mob.sheep.say` | `mob.sheep.say` | `mob.sheep.say` | Ambient DIRECT/HIGH; Hurt FALLBACK (no `mob.sheep.hurt`) MED; Died FALLBACK (no `mob.sheep.death`) MED |
//! | Cow | `mob.cow.say` | `mob.cow.hurt` | `mob.cow.hurt` | Ambient DIRECT/HIGH; Hurt DIRECT/HIGH; Died FALLBACK (no `mob.cow.death`) MED |
//! | Chicken | `mob.chicken.say` | `mob.chicken.hurt` | `mob.chicken.say` | Ambient DIRECT/HIGH; Hurt DIRECT/HIGH; Died FALLBACK (no `mob.chicken.death`) LOW |
//! | Rabbit | `mob.rabbit.idle` | `mob.rabbit.hurt` | `mob.rabbit.death` | all DIRECT/HIGH |
//! | Horse | `mob.horse.idle` | `mob.horse.hit` | `mob.horse.death` | all DIRECT/HIGH (`hit` is the hurt key) |
//! | Donkey | `mob.horse.donkey.idle` | `mob.horse.donkey.hit` | `mob.horse.donkey.death` | all DIRECT/HIGH |
//! | Mule | `mob.horse.idle` | `mob.horse.hit` | `mob.horse.death` | all FALLBACK — no mule keys, shares plain horse keys, MED |
//! | SkeletonHorse | `mob.horse.skeleton.idle` | `mob.horse.skeleton.hit` | `mob.horse.skeleton.death` | all DIRECT/HIGH |
//! | ZombieHorse | `mob.horse.zombie.idle` | `mob.horse.zombie.hit` | `mob.horse.zombie.death` | all DIRECT/HIGH |
//! | Wolf | `mob.wolf.bark` | `mob.wolf.hurt` | `mob.wolf.death` | Ambient FALLBACK (no `mob.wolf.idle`/`say`; bark is the living sound) MED per spec §11.1; Hurt/Died DIRECT/HIGH |
//! | Ocelot | `mob.cat.meow` | `mob.cat.hitt` | `mob.cat.hiss` | Ambient/Hurt DIRECT/HIGH via shared cat keys (no `mob.ocelot.*`); Died FALLBACK (no `mob.cat.death`) LOW per spec §11.1 |
//! | Squid | — | — | — | all None HIGH: zero squid keys in 1.8.9 sounds.json |
//! | Bat | `mob.bat.idle` | `mob.bat.hurt` | `mob.bat.death` | all DIRECT/HIGH |
//! | Mooshroom | `mob.cow.say` | `mob.cow.hurt` | `mob.cow.hurt` | Ambient/Hurt: key DIRECT, assignment FALLBACK/MED (no `mob.mooshroom.*` keys; shares cow — spec §11.1); Died FALLBACK/MED (mirrors cow) |
//!
//! Derived rows (same key as a core row, assignment is the fallback):
//!
//! - `Attack` → the **attacker's Hurt key** (the core Hurt cell for the
//!   `kind` argument, inheriting its DIRECT/FALLBACK basis and
//!   confidence; squid attacker ⇒ None HIGH). `target_id` (`None` =
//!   player, killer bunny) does not change the sound. Spec §11.1.
//! - `Born` → the **Ambient key of the kind embedded in the event**
//!   (FALLBACK assignment MED; squid ⇒ None HIGH). There is no
//!   dedicated birth key. The breeding sweep never emits `Born` for
//!   sterile / non-breeding kinds (mule, wolf, skeleton/zombie horse,
//!   squid, bat), but this mapper is pure and event-driven — emitter
//!   gating lives in `animals.rs`, so the generic ambient fallback
//!   applies if such an event is ever constructed.
//! - `GrownUp` → the **Ambient key** for `kind` (FALLBACK assignment
//!   MED; squid ⇒ None HIGH). No dedicated growth key exists.
//!
//! Special-event rows:
//!
//! | Species | Tamed | Bucked | Milked | LayEgg | Shear |
//! |---|---|---|---|---|---|
//! | Pig | — | — | — | — | — |
//! | Sheep | — | — | — | — | `mob.sheep.shear` DIRECT/HIGH |
//! | Cow | — | — | `mob.cow.say` FALLBACK/MED (spec §11.1) | — | — |
//! | Mooshroom | — | — | `mob.cow.say` FALLBACK/MED (stew queues `Milked`, spec §3.2/§6.3) | — | `mob.cow.say` FALLBACK/LOW (shear queues `Shear`; the 5 red-mushroom drops are the item outcome, not a sound) |
//! | Chicken | — | — | — | `mob.chicken.plop` DIRECT key (plop is the egg-lay sound) MED | — |
//! | Rabbit | — | — | — | — | — |
//! | Horse | `mob.horse.idle` FALLBACK/MED (spec §11.1) | `mob.horse.angry` MED | — | — | — |
//! | Donkey | `mob.horse.donkey.idle` FALLBACK/MED | `mob.horse.donkey.angry` MED | — | — | — |
//! | Mule | `mob.horse.idle` FALLBACK/MED (shares horse; no mule keys) | `mob.horse.angry` FALLBACK/MED (shares horse) | — | — | — |
//! | SkeletonHorse | — | — | — | — | — |
//! | ZombieHorse | — | — | — | — | — |
//! | Wolf | `mob.wolf.whine` FALLBACK/LOW (spec §11.1) | — | — | — | — |
//! | Ocelot | `mob.cat.meow` FALLBACK/LOW (ambient fallback, horse-Tamed pattern; no dedicated tame key) | — | — | — | — |
//! | Squid | — | — | — | — | — |
//! | Bat | — | — | — | — | — |
//!
//! Reasons for the deliberate `None` cells above (all HIGH): `Tamed`
//! is emitted only for horse-family (horse/donkey/mule), wolf and
//! ocelot in Wave 5 — skeleton/zombie horse are not tameable
//! (spec §3.5/§9.3) and their subfamilies have no `angry`/tame keys
//! either, so both `Tamed` and `Bucked` are `None` for them; `Bucked`
//! is emitted only by a failed untamed horse-family ride attempt
//! (spec §6.3/§9.3), so it is `None` for every non-horse kind;
//! `Milked` is emitted only for an adult cow (bucket interact)
//! and for the mooshroom bowl→stew interact (spec §3.2/§6.3 — stew
//! queues `Milked{id}`), so it is `None` for every other kind (cow
//! and mooshroom map to `mob.cow.say` above); `LayEgg` only
//! chickens carry an egg timer; `Shear` is emitted only for sheep
//! (shears) and for an adult mooshroom (spec §6.3 — shear queues
//! `Shear{id}` and drops 5 red mushrooms as the item outcome; the
//! animal stays a mooshroom), so mooshroom maps to `mob.cow.say`
//! FALLBACK/LOW and every other kind is `None`. Squid is `None` for **every**
//! event, including the derived Attack/Born/GrownUp rows (HIGH).

use crate::animals::{AnimalEvent, AnimalKind};

/// Ambient ("say"/"idle") key for `kind`, or `None` (squid only).
fn ambient_name(kind: AnimalKind) -> Option<&'static str> {
    Some(match kind {
        AnimalKind::Pig => "mob.pig.say",
        AnimalKind::Sheep => "mob.sheep.say",
        AnimalKind::Cow => "mob.cow.say",
        // FALLBACK/MED assignment (key DIRECT): no mob.mooshroom.*
        // keys exist; mooshroom shares the cow say key (spec §11.1).
        AnimalKind::Mooshroom => "mob.cow.say",
        AnimalKind::Chicken => "mob.chicken.say",
        AnimalKind::Rabbit => "mob.rabbit.idle",
        AnimalKind::Horse => "mob.horse.idle",
        AnimalKind::Donkey => "mob.horse.donkey.idle",
        // FALLBACK/MED: no mule keys exist; mule shares plain horse keys.
        AnimalKind::Mule => "mob.horse.idle",
        AnimalKind::SkeletonHorse => "mob.horse.skeleton.idle",
        AnimalKind::ZombieHorse => "mob.horse.zombie.idle",
        // FALLBACK/MED (spec §11.1): no mob.wolf.idle/say key; bark is
        // the wolf living sound.
        AnimalKind::Wolf => "mob.wolf.bark",
        // Ocelot shares the cat keys; there are no mob.ocelot.* keys.
        AnimalKind::Ocelot => "mob.cat.meow",
        // HIGH: squid has zero keys in 1.8.9 sounds.json — silent.
        AnimalKind::Squid => return None,
        AnimalKind::Bat => "mob.bat.idle",
    })
}

/// Hurt key for `kind`, or `None` (squid only). Also the `Attack`
/// sound: spec §11.1 maps `Attack` to the attacker's Hurt key.
fn hurt_name(kind: AnimalKind) -> Option<&'static str> {
    Some(match kind {
        // FALLBACK/MED: no mob.pig.hurt / mob.sheep.hurt key in 1.8.9
        // sounds.json; vanilla plays the ambient "say" sound on hurt.
        AnimalKind::Pig => "mob.pig.say",
        AnimalKind::Sheep => "mob.sheep.say",
        AnimalKind::Cow => "mob.cow.hurt",
        // FALLBACK/MED assignment (key DIRECT): shares mob.cow.hurt
        // (spec §11.1; no mob.mooshroom.* keys exist).
        AnimalKind::Mooshroom => "mob.cow.hurt",
        AnimalKind::Chicken => "mob.chicken.hurt",
        AnimalKind::Rabbit => "mob.rabbit.hurt",
        AnimalKind::Horse => "mob.horse.hit",
        AnimalKind::Donkey => "mob.horse.donkey.hit",
        // FALLBACK/MED: no mule keys; shares the plain horse hit key.
        AnimalKind::Mule => "mob.horse.hit",
        AnimalKind::SkeletonHorse => "mob.horse.skeleton.hit",
        AnimalKind::ZombieHorse => "mob.horse.zombie.hit",
        AnimalKind::Wolf => "mob.wolf.hurt",
        // Key really is spelled "hitt" in 1.8.9 sounds.json.
        AnimalKind::Ocelot => "mob.cat.hitt",
        // HIGH: squid has zero keys in 1.8.9 sounds.json — silent.
        AnimalKind::Squid => return None,
        AnimalKind::Bat => "mob.bat.hurt",
    })
}

/// Death key for the (embedded) kind of a [`AnimalEvent::Died`], or
/// `None` (squid only).
fn death_name(kind: AnimalKind) -> Option<&'static str> {
    Some(match kind {
        AnimalKind::Pig => "mob.pig.death",
        // FALLBACK/MED: no dedicated death key for these species in
        // 1.8.9 (FALLBACK to the sound vanilla plays on death; see
        // module table). Chicken death fallback is LOW (Wave-4 row).
        AnimalKind::Sheep => "mob.sheep.say",
        AnimalKind::Cow => "mob.cow.hurt",
        // FALLBACK/MED (spec §11.1): mirrors cow Died → mob.cow.hurt.
        AnimalKind::Mooshroom => "mob.cow.hurt",
        AnimalKind::Chicken => "mob.chicken.say",
        AnimalKind::Rabbit => "mob.rabbit.death",
        AnimalKind::Horse => "mob.horse.death",
        AnimalKind::Donkey => "mob.horse.donkey.death",
        // FALLBACK/MED: no mule keys; shares the plain horse death key.
        AnimalKind::Mule => "mob.horse.death",
        AnimalKind::SkeletonHorse => "mob.horse.skeleton.death",
        AnimalKind::ZombieHorse => "mob.horse.zombie.death",
        AnimalKind::Wolf => "mob.wolf.death",
        // FALLBACK/LOW (spec §11.1): no mob.cat.death key exists.
        AnimalKind::Ocelot => "mob.cat.hiss",
        // HIGH: squid has zero keys in 1.8.9 sounds.json — silent.
        AnimalKind::Squid => return None,
        AnimalKind::Bat => "mob.bat.death",
    })
}

/// The 1.8.9 sound-event name for `ev` on an animal of species `kind`, or
/// `None` when that species/event combination is silent (see the module
/// table). Pure: no audio, no I/O, no state.
///
/// For [`AnimalEvent::Died`] and [`AnimalEvent::Born`] the kind
/// embedded in the event is authoritative and `kind` is ignored (the
/// dead animal is already removed from the world when its `Died`
/// event is drained, so the embedded kind is the only species source;
/// `Born` likewise carries the baby's kind in the event, mirroring
/// `Died` — in real emission the baby and both parents share a kind,
/// so a caller passing the looked-up kind gets the same answer). For
/// every other variant `kind` selects the species (those variants
/// carry only the animal id; for `Attack` that id is the attacker, so
/// `kind` is the attacker's kind).
pub fn sound_name(kind: AnimalKind, ev: &AnimalEvent) -> Option<&'static str> {
    match ev {
        AnimalEvent::Ambient { .. } => ambient_name(kind),
        AnimalEvent::Hurt { .. } => hurt_name(kind),
        AnimalEvent::Died {
            kind: died_kind, ..
        } => death_name(*died_kind),
        AnimalEvent::LayEgg { .. } => match kind {
            // Egg laying is not silent in 1.8.9: mob.chicken.plop.
            // Only chickens lay eggs (egg timer) — None elsewhere.
            AnimalKind::Chicken => Some("mob.chicken.plop"),
            _ => None,
        },
        AnimalEvent::Shear { .. } => match kind {
            // Sheep shearing (Wave-4+5 interact table).
            AnimalKind::Sheep => Some("mob.sheep.shear"),
            // FALLBACK/LOW (spec §11.1): shearing an adult mooshroom
            // queues Shear (spec §3.2/§6.3); the 5 red mushrooms are
            // the item outcome, not a sound — cow say is the feedback.
            AnimalKind::Mooshroom => Some("mob.cow.say"),
            _ => None,
        },
        // Spec §11.1: Attack → attacker's Hurt key (target_id,
        // including None = player / killer bunny, does not matter).
        AnimalEvent::Attack { .. } => hurt_name(kind),
        AnimalEvent::Bucked { .. } => match kind {
            // Failed ride attempt on an untamed horse (spec §9.3).
            AnimalKind::Horse => Some("mob.horse.angry"),
            AnimalKind::Donkey => Some("mob.horse.donkey.angry"),
            // FALLBACK/MED: no mule angry key; shares plain horse.
            AnimalKind::Mule => Some("mob.horse.angry"),
            // Skeleton/zombie horse have no angry key in their
            // subfamilies and are never bucked (ride attempts are
            // NotApplicable, spec §9.3); all other kinds never emit
            // Bucked either.
            _ => None,
        },
        AnimalEvent::Tamed { .. } => match kind {
            // FALLBACK/MED (spec §11.1): no dedicated tame key; the
            // idle key is the feedback sound.
            AnimalKind::Horse => Some("mob.horse.idle"),
            AnimalKind::Donkey => Some("mob.horse.donkey.idle"),
            // FALLBACK/MED: no mule keys; shares plain horse idle.
            AnimalKind::Mule => Some("mob.horse.idle"),
            // FALLBACK/LOW (spec §11.1).
            AnimalKind::Wolf => Some("mob.wolf.whine"),
            // FALLBACK/LOW: no dedicated tame key for cat/ocelot;
            // ambient meow, same pattern as horse Tamed → idle.
            AnimalKind::Ocelot => Some("mob.cat.meow"),
            // Not tameable / never tamed in Wave 5 (incl. skeleton
            // and zombie horse): deliberate None.
            _ => None,
        },
        // FALLBACK/MED (spec §11.1): Ambient key of the embedded
        // (baby's) kind; squid ⇒ None via ambient_name.
        AnimalEvent::Born {
            kind: born_kind, ..
        } => ambient_name(*born_kind),
        AnimalEvent::Milked { .. } => match kind {
            // FALLBACK/MED (spec §11.1): only cows are milked (bucket)
            // and mooshrooms stewed (bowl queues Milked, spec §6.3);
            // cow say is the feedback. None elsewhere.
            AnimalKind::Cow | AnimalKind::Mooshroom => Some("mob.cow.say"),
            _ => None,
        },
        // FALLBACK/MED (spec §11.1): Ambient key; squid ⇒ None.
        AnimalEvent::GrownUp { .. } => ambient_name(kind),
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

    /// Event-variant indices used by [`ev`] and the full-table test:
    /// 0 Hurt, 1 Died, 2 Ambient, 3 LayEgg, 4 Shear, 5 Attack,
    /// 6 Bucked, 7 Tamed, 8 Born, 9 Milked, 10 GrownUp.
    fn ev(kind: K, variant: u8) -> AnimalEvent {
        match variant {
            0 => AnimalEvent::Hurt { id: 7, amount: 2.0 },
            1 => AnimalEvent::Died { id: 7, kind },
            2 => AnimalEvent::Ambient { id: 7 },
            3 => AnimalEvent::LayEgg {
                id: 7,
                pos: [1.0, 64.0, 2.0],
            },
            4 => AnimalEvent::Shear { id: 7 },
            5 => AnimalEvent::Attack {
                id: 7,
                target_id: Some(99),
                amount: 1.0,
            },
            6 => AnimalEvent::Bucked { id: 7 },
            7 => AnimalEvent::Tamed { id: 7 },
            8 => AnimalEvent::Born { id: 7, kind },
            9 => AnimalEvent::Milked { id: 7 },
            _ => AnimalEvent::GrownUp { id: 7 },
        }
    }

    /// Full kind × event table from the module doc (spec §11.1: every
    /// combination of the 15 kinds × 11 events either maps or
    /// explicitly returns None). Column order matches [`ev`]:
    /// Hurt, Died, Ambient, LayEgg, Shear, Attack, Bucked, Tamed,
    /// Born, Milked, GrownUp.
    #[test]
    fn full_mapping_table() {
        let expected: [(K, [Option<&str>; 11]); 15] = [
            (
                K::Pig,
                [
                    Some("mob.pig.say"),   // Hurt (fallback, no pig.hurt key)
                    Some("mob.pig.death"), // Died
                    Some("mob.pig.say"),   // Ambient
                    None,                  // LayEgg: chickens only
                    None,                  // Shear: sheep only
                    Some("mob.pig.say"),   // Attack = attacker Hurt key
                    None,                  // Bucked: horse-family only
                    None,                  // Tamed: never tamed
                    Some("mob.pig.say"),   // Born = Ambient fallback
                    None,                  // Milked: cows only
                    Some("mob.pig.say"),   // GrownUp = Ambient fallback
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
                    Some("mob.sheep.say"),   // Attack
                    None,                    // Bucked
                    None,                    // Tamed
                    Some("mob.sheep.say"),   // Born
                    None,                    // Milked
                    Some("mob.sheep.say"),   // GrownUp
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
                    Some("mob.cow.hurt"), // Attack
                    None,                 // Bucked
                    None,                 // Tamed
                    Some("mob.cow.say"),  // Born
                    Some("mob.cow.say"),  // Milked (spec MED fallback)
                    Some("mob.cow.say"),  // GrownUp
                ],
            ),
            (
                K::Mooshroom,
                [
                    Some("mob.cow.hurt"), // Hurt (key DIRECT, assign FALLBACK/MED)
                    Some("mob.cow.hurt"), // Died (FALLBACK/MED, mirrors cow)
                    Some("mob.cow.say"),  // Ambient (key DIRECT, assign FALLBACK/MED)
                    None,                 // LayEgg: chickens only
                    Some("mob.cow.say"),  // Shear (FALLBACK/LOW, spec §11.1)
                    Some("mob.cow.hurt"), // Attack = attacker Hurt key
                    None,                 // Bucked: horse-family only
                    None,                 // Tamed: never tamed
                    Some("mob.cow.say"),  // Born = Ambient fallback
                    Some("mob.cow.say"),  // Milked/stew (spec MED fallback)
                    Some("mob.cow.say"),  // GrownUp = Ambient fallback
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
                    Some("mob.chicken.hurt"), // Attack
                    None,                     // Bucked
                    None,                     // Tamed
                    Some("mob.chicken.say"),  // Born
                    None,                     // Milked
                    Some("mob.chicken.say"),  // GrownUp
                ],
            ),
            (
                K::Rabbit,
                [
                    Some("mob.rabbit.hurt"),  // Hurt
                    Some("mob.rabbit.death"), // Died
                    Some("mob.rabbit.idle"),  // Ambient (hop has no event)
                    None,                     // LayEgg
                    None,                     // Shear
                    Some("mob.rabbit.hurt"),  // Attack (killer bunny)
                    None,                     // Bucked
                    None,                     // Tamed
                    Some("mob.rabbit.idle"),  // Born
                    None,                     // Milked
                    Some("mob.rabbit.idle"),  // GrownUp
                ],
            ),
            (
                K::Horse,
                [
                    Some("mob.horse.hit"),   // Hurt
                    Some("mob.horse.death"), // Died
                    Some("mob.horse.idle"),  // Ambient
                    None,                    // LayEgg
                    None,                    // Shear
                    Some("mob.horse.hit"),   // Attack
                    Some("mob.horse.angry"), // Bucked
                    Some("mob.horse.idle"),  // Tamed (fallback MED)
                    Some("mob.horse.idle"),  // Born
                    None,                    // Milked
                    Some("mob.horse.idle"),  // GrownUp
                ],
            ),
            (
                K::Donkey,
                [
                    Some("mob.horse.donkey.hit"),   // Hurt
                    Some("mob.horse.donkey.death"), // Died
                    Some("mob.horse.donkey.idle"),  // Ambient
                    None,                           // LayEgg
                    None,                           // Shear
                    Some("mob.horse.donkey.hit"),   // Attack
                    Some("mob.horse.donkey.angry"), // Bucked
                    Some("mob.horse.donkey.idle"),  // Tamed (fallback MED)
                    Some("mob.horse.donkey.idle"),  // Born
                    None,                           // Milked
                    Some("mob.horse.donkey.idle"),  // GrownUp
                ],
            ),
            (
                K::Mule,
                [
                    Some("mob.horse.hit"),   // Hurt (fallback: shares horse)
                    Some("mob.horse.death"), // Died (fallback: shares horse)
                    Some("mob.horse.idle"),  // Ambient (fallback: shares horse)
                    None,                    // LayEgg
                    None,                    // Shear
                    Some("mob.horse.hit"),   // Attack (fallback: shares horse)
                    Some("mob.horse.angry"), // Bucked (fallback: shares horse)
                    Some("mob.horse.idle"),  // Tamed (fallback: shares horse)
                    Some("mob.horse.idle"),  // Born (fallback: shares horse)
                    None,                    // Milked
                    Some("mob.horse.idle"),  // GrownUp (fallback: shares horse)
                ],
            ),
            (
                K::SkeletonHorse,
                [
                    Some("mob.horse.skeleton.hit"),   // Hurt
                    Some("mob.horse.skeleton.death"), // Died
                    Some("mob.horse.skeleton.idle"),  // Ambient
                    None,                             // LayEgg
                    None,                             // Shear
                    Some("mob.horse.skeleton.hit"),   // Attack
                    None,                             // Bucked: no skeleton.angry key, never bucked
                    None,                             // Tamed: not tameable
                    Some("mob.horse.skeleton.idle"),  // Born (Ambient fallback)
                    None,                             // Milked
                    Some("mob.horse.skeleton.idle"),  // GrownUp
                ],
            ),
            (
                K::ZombieHorse,
                [
                    Some("mob.horse.zombie.hit"),   // Hurt
                    Some("mob.horse.zombie.death"), // Died
                    Some("mob.horse.zombie.idle"),  // Ambient
                    None,                           // LayEgg
                    None,                           // Shear
                    Some("mob.horse.zombie.hit"),   // Attack
                    None,                           // Bucked: no zombie.angry key, never bucked
                    None,                           // Tamed: not tameable
                    Some("mob.horse.zombie.idle"),  // Born (Ambient fallback)
                    None,                           // Milked
                    Some("mob.horse.zombie.idle"),  // GrownUp
                ],
            ),
            (
                K::Wolf,
                [
                    Some("mob.wolf.hurt"),  // Hurt
                    Some("mob.wolf.death"), // Died
                    Some("mob.wolf.bark"),  // Ambient (MED fallback)
                    None,                   // LayEgg
                    None,                   // Shear
                    Some("mob.wolf.hurt"),  // Attack
                    None,                   // Bucked
                    Some("mob.wolf.whine"), // Tamed (LOW fallback)
                    Some("mob.wolf.bark"),  // Born (Ambient fallback)
                    None,                   // Milked
                    Some("mob.wolf.bark"),  // GrownUp (Ambient fallback)
                ],
            ),
            (
                K::Ocelot,
                [
                    Some("mob.cat.hitt"), // Hurt (key really is "hitt")
                    Some("mob.cat.hiss"), // Died (fallback LOW, no cat.death)
                    Some("mob.cat.meow"), // Ambient
                    None,                 // LayEgg
                    None,                 // Shear
                    Some("mob.cat.hitt"), // Attack
                    None,                 // Bucked
                    Some("mob.cat.meow"), // Tamed (ambient fallback LOW)
                    Some("mob.cat.meow"), // Born
                    None,                 // Milked
                    Some("mob.cat.meow"), // GrownUp
                ],
            ),
            (
                K::Squid,
                [None; 11], // zero squid keys in 1.8.9: all silent HIGH
            ),
            (
                K::Bat,
                [
                    Some("mob.bat.hurt"),  // Hurt
                    Some("mob.bat.death"), // Died
                    Some("mob.bat.idle"),  // Ambient
                    None,                  // LayEgg
                    None,                  // Shear
                    Some("mob.bat.hurt"),  // Attack = attacker Hurt key
                    None,                  // Bucked
                    None,                  // Tamed
                    Some("mob.bat.idle"),  // Born (Ambient fallback)
                    None,                  // Milked
                    Some("mob.bat.idle"),  // GrownUp (Ambient fallback)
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
        // kind is the only species source for Died. Wave-4 rows first:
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
        // Wave-5 kinds: embedded kind wins in both directions,
        // including a silent squid embedded behind a sounding kind.
        for (passed, embedded, want) in [
            (K::Pig, K::Rabbit, Some("mob.rabbit.death")),
            (K::Squid, K::Bat, Some("mob.bat.death")),
            (K::Wolf, K::Squid, None),
            (K::Horse, K::SkeletonHorse, Some("mob.horse.skeleton.death")),
            (K::ZombieHorse, K::Horse, Some("mob.horse.death")),
            (K::Mule, K::Donkey, Some("mob.horse.donkey.death")),
            (K::Donkey, K::Mule, Some("mob.horse.death")),
            (K::Rabbit, K::Ocelot, Some("mob.cat.hiss")),
            (K::Ocelot, K::Wolf, Some("mob.wolf.death")),
            (K::Bat, K::ZombieHorse, Some("mob.horse.zombie.death")),
            (K::Pig, K::Mooshroom, Some("mob.cow.hurt")),
            (K::Mooshroom, K::Pig, Some("mob.pig.death")),
        ] {
            let event = AnimalEvent::Died {
                id: 3,
                kind: embedded,
            };
            assert_eq!(
                sound_name(passed, &event),
                want,
                "Died embedded {embedded:?} passed {passed:?}"
            );
        }
    }

    #[test]
    fn born_uses_embedded_kind_over_passed_kind() {
        // Born carries the baby kind in the event (mirrors Died).
        for (passed, embedded, want) in [
            (K::Pig, K::Wolf, Some("mob.wolf.bark")),
            (K::Wolf, K::Squid, None),
            (K::Squid, K::Bat, Some("mob.bat.idle")),
            (K::Horse, K::Donkey, Some("mob.horse.donkey.idle")),
            (K::Donkey, K::Mule, Some("mob.horse.idle")),
            (K::Rabbit, K::Ocelot, Some("mob.cat.meow")),
            (K::Pig, K::Mooshroom, Some("mob.cow.say")),
            (K::Mooshroom, K::Sheep, Some("mob.sheep.say")),
        ] {
            let event = AnimalEvent::Born {
                id: 3,
                kind: embedded,
            };
            assert_eq!(
                sound_name(passed, &event),
                want,
                "Born embedded {embedded:?} passed {passed:?}"
            );
        }
    }

    #[test]
    fn attack_is_attacker_hurt_key_for_every_kind() {
        // Spec §11.1: Attack → attacker's Hurt key, for every kind
        // (squid attacker ⇒ None, matching its silent Hurt row).
        for kind in K::all() {
            assert_eq!(
                sound_name(kind, &ev(kind, 5)),
                sound_name(kind, &ev(kind, 0)),
                "{kind:?} Attack must equal its Hurt key"
            );
        }
        // target_id: None = player (killer bunny) — same sound.
        let player_attack = AnimalEvent::Attack {
            id: 9,
            target_id: None,
            amount: 2.0,
        };
        assert_eq!(
            sound_name(K::Rabbit, &player_attack),
            Some("mob.rabbit.hurt")
        );
        assert_eq!(
            sound_name(K::Wolf, &player_attack),
            sound_name(K::Wolf, &ev(K::Wolf, 0))
        );
    }

    #[test]
    fn horse_family_variant_sharing() {
        // Mule has no keys of its own: every mule cell that maps at
        // all is exactly the plain-horse key (fallback sharing).
        for variant in 0..11u8 {
            assert_eq!(
                sound_name(K::Mule, &ev(K::Mule, variant)),
                sound_name(K::Horse, &ev(K::Horse, variant)),
                "mule variant {variant} must share the horse key"
            );
        }
        // Donkey / skeleton / zombie use their own subfamily keys
        // (enumerated from sounds.json, not assumed): every mapped
        // donkey cell is a mob.horse.donkey.* key, etc.
        for (kind, prefix) in [
            (K::Donkey, "mob.horse.donkey."),
            (K::SkeletonHorse, "mob.horse.skeleton."),
            (K::ZombieHorse, "mob.horse.zombie."),
        ] {
            for variant in 0..11u8 {
                if let Some(name) = sound_name(kind, &ev(kind, variant)) {
                    assert!(
                        name.starts_with(prefix),
                        "{kind:?} variant {variant} sound {name} must start with {prefix}"
                    );
                }
            }
        }
        // Horse-family differences that follow from the actual keys:
        // donkey dies/hits on donkey keys, not shared horse keys;
        // skeleton/zombie have no angry key ⇒ Bucked is None while
        // horse/donkey/mule buck loudly; undead are never tamed.
        assert_ne!(
            sound_name(K::Donkey, &ev(K::Donkey, 1)),
            sound_name(K::Horse, &ev(K::Horse, 1))
        );
        for kind in [K::SkeletonHorse, K::ZombieHorse] {
            assert_eq!(sound_name(kind, &ev(kind, 6)), None, "{kind:?} Bucked");
            assert_eq!(sound_name(kind, &ev(kind, 7)), None, "{kind:?} Tamed");
        }
        for kind in [K::Horse, K::Donkey, K::Mule] {
            assert!(sound_name(kind, &ev(kind, 6)).is_some(), "{kind:?} Bucked");
            assert!(sound_name(kind, &ev(kind, 7)).is_some(), "{kind:?} Tamed");
        }
    }

    #[test]
    fn mooshroom_shares_cow_keys_except_shear() {
        // Spec §11.1: no mob.mooshroom.* keys exist (sounds.json has
        // zero mooshroom/mushroom keys), so every mooshroom cell
        // equals the cow cell — except Shear, where cow is None
        // (cows are not sheared) and mooshroom maps to mob.cow.say
        // FALLBACK/LOW (shear queues Shear, spec §6.3; the red
        // mushroom drops are the item outcome, not a sound).
        for variant in 0..11u8 {
            if variant == 4 {
                continue; // Shear: pinned separately below
            }
            assert_eq!(
                sound_name(K::Mooshroom, &ev(K::Mooshroom, variant)),
                sound_name(K::Cow, &ev(K::Cow, variant)),
                "mooshroom variant {variant} must share the cow key"
            );
        }
        assert_eq!(sound_name(K::Cow, &ev(K::Cow, 4)), None);
        assert_eq!(
            sound_name(K::Mooshroom, &ev(K::Mooshroom, 4)),
            Some("mob.cow.say")
        );
        // Every mapped mooshroom name is a cow key (never mob.mooshroom.*).
        for variant in 0..11u8 {
            if let Some(name) = sound_name(K::Mooshroom, &ev(K::Mooshroom, variant)) {
                assert!(
                    name.starts_with("mob.cow."),
                    "mooshroom variant {variant} sound {name} must be a cow key"
                );
            }
        }
        // Stew: the bowl interact queues Milked, mapped like cow Milked.
        assert_eq!(
            sound_name(K::Mooshroom, &AnimalEvent::Milked { id: 3 }),
            Some("mob.cow.say")
        );
        // LayEgg / Bucked / Tamed stay silent, like cow.
        for variant in [3u8, 6, 7] {
            assert_eq!(
                sound_name(K::Mooshroom, &ev(K::Mooshroom, variant)),
                None,
                "mooshroom variant {variant} must be silent"
            );
        }
    }

    #[test]
    fn squid_is_silent_for_every_event() {
        // Zero mob.squid.* keys in 1.8.9 sounds.json: every variant
        // is a deliberate None, however the event is constructed.
        for variant in 0..11u8 {
            assert_eq!(
                sound_name(K::Squid, &ev(K::Squid, variant)),
                None,
                "squid variant {variant} must be silent"
            );
        }
        // Embedded-kind events with a sounding passed kind stay silent.
        assert_eq!(
            sound_name(
                K::Wolf,
                &AnimalEvent::Died {
                    id: 1,
                    kind: K::Squid
                }
            ),
            None
        );
        assert_eq!(
            sound_name(
                K::Wolf,
                &AnimalEvent::Born {
                    id: 1,
                    kind: K::Squid
                }
            ),
            None
        );
    }

    #[test]
    fn silent_combinations_return_none() {
        // LayEgg: chickens only.
        for kind in K::all() {
            if kind != K::Chicken {
                assert_eq!(
                    sound_name(kind, &ev(kind, 3)),
                    None,
                    "{kind:?} must not lay eggs"
                );
            }
        }
        // Shear: sheep and mooshroom only (spec §11.1 mooshroom row).
        for kind in K::all() {
            if !matches!(kind, K::Sheep | K::Mooshroom) {
                assert_eq!(
                    sound_name(kind, &ev(kind, 4)),
                    None,
                    "{kind:?} must have no shear sound"
                );
            }
        }
        // Milked: cows (bucket) and mooshrooms (bowl→stew) only.
        for kind in K::all() {
            if !matches!(kind, K::Cow | K::Mooshroom) {
                assert_eq!(
                    sound_name(kind, &ev(kind, 9)),
                    None,
                    "{kind:?} must have no milk sound"
                );
            }
        }
        // Bucked: horse/donkey/mule only (skeleton/zombie included in
        // the None set: no angry key, ride attempt NotApplicable).
        for kind in K::all() {
            if !matches!(kind, K::Horse | K::Donkey | K::Mule) {
                assert_eq!(
                    sound_name(kind, &ev(kind, 6)),
                    None,
                    "{kind:?} must have no buck sound"
                );
            }
        }
        // Tamed: horse-family living kinds + wolf + ocelot only.
        for kind in K::all() {
            if !matches!(kind, K::Horse | K::Donkey | K::Mule | K::Wolf | K::Ocelot) {
                assert_eq!(
                    sound_name(kind, &ev(kind, 7)),
                    None,
                    "{kind:?} must have no tame sound"
                );
            }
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
        // Inventory pins behind the None rows: these prefixes really
        // are absent from the 246-key file (squid silence, ocelot
        // sharing cat keys, mule sharing horse keys, no cat death).
        for absent in [
            "\"mob.squid.",
            "\"mob.ocelot.",
            "\"mob.mooshroom.",
            "\"mob.mushroom.",
            "\"mob.mule.",
            "\"mob.horse.mule.",
            "\"mob.cat.death\"",
            "\"mob.horse.skeleton.angry\"",
            "\"mob.horse.zombie.angry\"",
        ] {
            assert!(
                !content.contains(absent),
                "expected {absent} to be absent from sounds.json"
            );
        }
        let mut checked = 0usize;
        for kind in K::all() {
            for variant in 0..11u8 {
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
        // 97 non-None cells in the 15×11 table (squid contributes 0;
        // mooshroom contributes 8, all cow keys, so the distinct-key
        // count is unchanged); 36 distinct keys. If this count
        // changes, the table above and the module doc must change
        // with it.
        assert_eq!(checked, 97, "non-None cell count of the full table");
    }
}
