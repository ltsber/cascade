//! Gameplay simulation layer for the Minecraft 1.8.9 reimplementation.
//!
//! Modules:
//! - [`collision`] — axis-separated AABB entity movement against
//!   [`player::BlockWorld`] (`move_entity` / `move_entity_sneak`).
//! - [`anvil`] — anvil repair/rename/combine container model.
//! - [`inventory`] — inventory and item-stack handling.
//! - [`entities`] — entity core types and AI goals.
//! - [`redstone`] — redstone power model.
//! - [`survival`] — hunger, damage and food mechanics.
//! - [`player`] — [`player::PlayerBody`] tick physics.
//! - [`tile_entities`] — typed block-entity states (chest,
//!   furnace, dispenser/dropper, hopper, brewing stand, beacon,
//!   jukebox) with their NBT conversion.

pub mod animal_cow_chicken;
pub mod animal_goals;
pub mod animal_horse_wolf_ocelot;
pub mod animal_pig_sheep;
pub mod animal_rabbit_squid_bat;
pub mod animal_sounds;
pub mod animal_spawn;
pub mod animals;
pub mod anvil;
pub mod breaking;
pub mod collision;
pub mod combat;
pub mod crafting;
pub mod drop_store;
pub mod entities;
pub mod fluids;
pub mod gamemode;
pub mod inventory;
pub mod player;
pub mod redstone;
pub mod survival;
pub mod tile_entities;
