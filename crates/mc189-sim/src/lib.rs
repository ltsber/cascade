//! Gameplay simulation layer for the Minecraft 1.8.9 reimplementation.
//!
//! Module ownership (parallel agents; this file is the player agent's):
//! - [`collision`] — axis-separated AABB entity movement against
//!   [`player::BlockWorld`] (`move_entity` / `move_entity_sneak`).
//! - [`inventory`] — inventory agent's module.
//! - [`entities`] — entities agent's module.
//! - [`redstone`] — redstone agent's module.
//! - [`survival`] — survival agent's module.
//! - [`player`] — [`player::PlayerBody`] tick physics (this agent).

pub mod animal_cow_chicken;
pub mod animal_goals;
pub mod animal_horse_wolf_ocelot;
pub mod animal_pig_sheep;
pub mod animal_rabbit_squid_bat;
pub mod animal_sounds;
pub mod animal_spawn;
pub mod animals;
pub mod breaking;
pub mod collision;
pub mod entities;
pub mod fluids;
pub mod gamemode;
pub mod inventory;
pub mod player;
pub mod redstone;
pub mod survival;
