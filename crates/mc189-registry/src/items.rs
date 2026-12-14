//! Item registry table — **owned by Agent N5** (placeholder stub).
//!
//! This file is intentionally near-empty: Agent N5 replaces its contents
//! with the real vanilla item table (IDs 256..=431 plus music discs
//! 2256..=2267). The stub exists only so `crate::VanillaRegistry::item`
//! and `by_name` compile and are already wired to search [`ITEMS`]
//! before N5 lands.
//!
//! Contract for N5: keep the public names `ItemDef` and `ITEMS` (fields
//! `id`, `name`, `lang_key`) or update `lib.rs` accordingly. `name`
//! should be the 1.8.9 registry short name (e.g. `"wooden_door"`).

use mc189_core::ItemId;

/// One vanilla item definition. Placeholder shape owned by N5;
/// extend fields freely in `items.rs` when landing the real table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemDef {
    /// Numeric item ID.
    pub id: ItemId,
    /// 1.8.9 registry short name, e.g. `"iron_shovel"`.
    pub name: &'static str,
    /// `en_US.lang` key, e.g. `"item.shovelIron.name"` — or `""` if none.
    pub lang_key: &'static str,
}

/// All vanilla items, indexed by nothing in particular (linear search).
/// EMPTY placeholder until N5 lands the real table.
pub const ITEMS: &[ItemDef] = &[];
