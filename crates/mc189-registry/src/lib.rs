//! Vanilla Minecraft 1.8.9 static registries (pure const tables, no I/O).
//!
//! Frozen API: [`VanillaRegistry`] lookups over the block table in
//! [`blocks`]. Unknown/modded IDs always return `None` — raw IDs are
//! preserved by `mc189-core` types, never substituted here.
//!
//! Ownership note: `src/items.rs` holds the full 1.8.9 item table
//! (see that file's header for provenance); `src/block_properties.rs`
//! is still a minimal placeholder stub.
//!
//! Naming scheme: `BlockDef::name` is the 1.8.9 (pre-1.13-flattening)
//! registry short name, e.g. `planks`, `log`, `wooden_door`, `dark_oak_door`.
//! Blockstate-file names for meta variants (e.g. `oak_planks`,
//! `white_wool`) appear as variant names and are also resolvable by
//! [`VanillaRegistry::by_name`].

pub mod block_properties;
pub mod blocks;
pub mod items;

use mc189_core::{BlockId, BlockState, ItemId};

/// One vanilla block definition (IDs 0..=197).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockDef {
    /// Numeric block ID (index into [`blocks::BLOCKS`]).
    pub id: BlockId,
    /// 1.8.9 registry short name, e.g. `"stone"`, `"dark_oak_door"`.
    pub name: &'static str,
    /// `en_US.lang` key for the default (meta 0) content, e.g.
    /// `"tile.stone.stone.name"`, `"tile.wood.oak.name"` (planks).
    /// Empty string when vanilla has no such key (air, piston_extension,
    /// end_portal — see `blocks.rs` header). A few blocks use their
    /// `item.*` key because no `tile.*` key exists in `en_US.lang`
    /// (doors, skull, banner, repeater, comparator).
    pub lang_key: &'static str,
    /// Item ID that places this block, if any. See `blocks.rs` header for
    /// the exact definition (ItemBlock id, or special placing item).
    pub item_form: Option<ItemId>,
    /// Content (subtype) variants by metadata code. Orientation/state
    /// metas are not listed; see `VanillaRegistry::block_state_def` for
    /// the subtype-code fallbacks (slab half bit, log axis, ...).
    pub variants: &'static [VariantEntry],
}

/// One metadata subtype of a block, e.g. stone meta 1 = `granite`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VariantEntry {
    /// Metadata code for this subtype (may be a subtype code rather than
    /// a full meta for axis/half-bit blocks; see `block_state_def`).
    pub meta: u8,
    /// Content name of the variant, e.g. `"granite"`, `"white_wool"`.
    pub name: &'static str,
}

/// A registry entry resolved by name: a block or an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryId {
    Block(BlockId),
    Item(ItemId),
}

/// Stateless lookup facade over the const vanilla tables.
pub struct VanillaRegistry;

impl VanillaRegistry {
    /// Block definition by numeric ID. `None` for IDs > 197
    /// (unknown/modded IDs are preserved raw by callers, never matched).
    #[inline]
    pub const fn block(id: BlockId) -> Option<&'static BlockDef> {
        if (id.get() as usize) < blocks::BLOCKS.len() {
            Some(&blocks::BLOCKS[id.get() as usize])
        } else {
            None
        }
    }

    /// Resolve a block+meta state to its definition and, when the meta
    /// matches a known content variant, that variant.
    ///
    /// Variant lookup is exact-meta first. If there is no exact match,
    /// subtype-code fallbacks mask off state bits that co-exist with the
    /// subtype in the 4-bit meta:
    /// - slabs (44, 126, 182 and doubles 43, 125, 181): `meta & 7`
    ///   (bit 3 is the slab half);
    /// - logs/leaves (17, 162, 18, 161): `meta & 3` (axis / decay bits);
    /// - double plant (175): `meta & 7` (bit 3 is upper/lower half);
    /// - cobblestone wall (139): `meta & 2` (bit 1 is mossy, bit 0 facing).
    ///
    /// `meta > 15` is impossible by construction: `BlockState` stores
    /// meta in the low 4 bits, so `BlockState::meta()` is always
    /// `<= 15` for any representable state (`BlockState::new`
    /// debug-asserts/masks oversize metas in `mc189-core`).
    pub const fn block_state_def(
        state: BlockState,
    ) -> Option<(&'static BlockDef, Option<&'static VariantEntry>)> {
        let def = match Self::block(state.id()) {
            Some(d) => d,
            None => return None,
        };
        let meta = state.meta();
        let mut variant = Self::variant_for(def, meta);
        if variant.is_none() {
            let masked = match def.id.get() {
                17 | 18 | 161 | 162 => meta & 3,
                43 | 44 | 125 | 126 | 175 | 181 | 182 => meta & 7,
                139 => meta & 2,
                _ => meta,
            };
            if masked != meta {
                variant = Self::variant_for(def, masked);
            }
        }
        Some((def, variant))
    }

    const fn variant_for(def: &BlockDef, meta: u8) -> Option<&'static VariantEntry> {
        let mut i = 0;
        while i < def.variants.len() {
            let v = &def.variants[i];
            if v.meta == meta {
                return Some(v);
            }
            i += 1;
        }
        None
    }

    /// Item definition by numeric ID (linear search over
    /// `items::ITEMS`); `None` for ids with no vanilla item row
    /// (198..=255, 420, 426, and anything above 431 except discs).
    #[inline]
    pub const fn item(id: ItemId) -> Option<&'static items::ItemDef> {
        let mut i = 0;
        while i < items::ITEMS.len() {
            let d = &items::ITEMS[i];
            if d.id.get() == id.get() {
                return Some(d);
            }
            i += 1;
        }
        None
    }

    /// Vanilla stack limit for `id` (1/16/64 from `items::ITEMS`);
    /// 64 for ids with no row (unknown ids stack like ordinary items
    /// for merge purposes — callers that must reject unknown ids
    /// check [`VanillaRegistry::item`] first).
    #[inline]
    pub const fn max_stack(id: ItemId) -> u8 {
        match Self::item(id) {
            Some(def) => def.max_stack,
            None => 64,
        }
    }

    /// True when `id`'s damage value is durability (tools, armor,
    /// bows, ...); false for damage-as-subtype items and unknown ids.
    #[inline]
    pub const fn has_damage(id: ItemId) -> bool {
        match Self::item(id) {
            Some(def) => def.has_damage,
            None => false,
        }
    }

    /// The item whose placement creates this block (its "item form"),
    /// or `None` if the block has no item form (technical/state blocks,
    /// fluids, double slabs, ...). See `blocks.rs` header.
    #[inline]
    pub const fn item_form_of_block(id: BlockId) -> Option<ItemId> {
        match Self::block(id) {
            Some(def) => def.item_form,
            None => None,
        }
    }

    /// Resolve a registry name to a block or item.
    ///
    /// Accepts `"minecraft:stone"` (canonical) and bare `"stone"`.
    /// Any other namespace returns `None`. Lookup order: block primary
    /// names, then block variant content names (e.g. `"white_wool"` ->
    /// block 35, `"granite"` -> block 1), then item names from
    /// `items::ITEMS`. Names shared by a block
    /// and its item (e.g. `"wooden_door"`) resolve to the block.
    /// Matching is exact and case-sensitive (vanilla names are lowercase).
    pub fn by_name(name: &str) -> Option<RegistryId> {
        let short = match name.strip_prefix("minecraft:") {
            Some(s) => s,
            None => {
                if name.contains(':') {
                    return None;
                }
                name
            }
        };
        if short.is_empty() {
            return None;
        }
        for def in blocks::BLOCKS.iter() {
            if def.name == short {
                return Some(RegistryId::Block(def.id));
            }
        }
        for def in blocks::BLOCKS.iter() {
            for v in def.variants {
                if v.name == short {
                    return Some(RegistryId::Block(def.id));
                }
            }
        }
        for it in items::ITEMS.iter() {
            if it.name == short {
                return Some(RegistryId::Item(it.id));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn blocks_table_len_198_and_indexed_by_id() {
        assert_eq!(blocks::BLOCKS.len(), 198);
        assert_eq!(blocks::BLOCK_COUNT, 198);
        for (i, def) in blocks::BLOCKS.iter().enumerate() {
            assert_eq!(def.id, BlockId::new(i as u8), "index {i}");
            assert_eq!(
                VanillaRegistry::block(def.id),
                Some(def),
                "lookup by id {}",
                def.id.get()
            );
        }
        let air = VanillaRegistry::block(BlockId::AIR).expect("air exists");
        assert_eq!(air.name, "air");
        // Air has no tile.* lang key in vanilla; documented as "".
        assert_eq!(air.lang_key, "");
        assert_eq!(air.item_form, None);
    }

    #[test]
    fn block_names_unique() {
        let mut seen = HashSet::new();
        for def in blocks::BLOCKS.iter() {
            assert!(seen.insert(def.name), "duplicate name {}", def.name);
            assert!(!def.name.is_empty());
        }
    }

    #[test]
    fn item_form_disjointness() {
        let mut seen = HashSet::new();
        for def in blocks::BLOCKS.iter() {
            if let Some(item) = def.item_form {
                assert!(
                    seen.insert(item),
                    "item {} claimed by two blocks ({} and {})",
                    item.get(),
                    def.name,
                    blocks::BLOCKS
                        .iter()
                        .find(|d| d.item_form == Some(item))
                        .map(|d| d.name)
                        .unwrap_or("?")
                );
                assert_eq!(VanillaRegistry::item_form_of_block(def.id), Some(item));
            } else {
                assert_eq!(VanillaRegistry::item_form_of_block(def.id), None);
            }
        }
        // Dual-registration anchors.
        assert_eq!(
            VanillaRegistry::item_form_of_block(BlockId::new(64)),
            Some(ItemId::new(324)),
            "wooden_door block 64 -> item 324"
        );
        assert_eq!(
            VanillaRegistry::item_form_of_block(BlockId::new(197)),
            Some(ItemId::new(431)),
            "dark_oak_door block 197 -> item 431"
        );
        assert_eq!(
            VanillaRegistry::item_form_of_block(BlockId::new(1)),
            Some(ItemId::new(1))
        );
        // Technical blocks have no item form.
        for id in [0u8, 8, 9, 10, 11, 34, 36, 43, 51, 55, 90, 119, 132] {
            assert_eq!(
                VanillaRegistry::item_form_of_block(BlockId::new(id)),
                None,
                "block {id} must have no item form"
            );
        }
    }

    #[test]
    fn by_name_roundtrip() {
        assert_eq!(
            VanillaRegistry::by_name("minecraft:stone"),
            Some(RegistryId::Block(BlockId::new(1)))
        );
        assert_eq!(
            VanillaRegistry::by_name("minecraft:dark_oak_door"),
            Some(RegistryId::Block(BlockId::new(197)))
        );
        // Bare names (no namespace) also resolve.
        assert_eq!(
            VanillaRegistry::by_name("stone"),
            Some(RegistryId::Block(BlockId::new(1)))
        );
        // Variant content names resolve to their block.
        assert_eq!(
            VanillaRegistry::by_name("minecraft:white_wool"),
            Some(RegistryId::Block(BlockId::new(35)))
        );
        assert_eq!(
            VanillaRegistry::by_name("minecraft:granite"),
            Some(RegistryId::Block(BlockId::new(1)))
        );
        // Full roundtrip over every primary block name.
        for def in blocks::BLOCKS.iter() {
            let qualified = format!("minecraft:{}", def.name);
            assert_eq!(
                VanillaRegistry::by_name(&qualified),
                Some(RegistryId::Block(def.id)),
                "roundtrip {qualified}"
            );
        }
        // Unknown / foreign names.
        assert_eq!(VanillaRegistry::by_name("minecraft:no_such_block"), None);
        assert_eq!(VanillaRegistry::by_name("other:stone"), None);
        assert_eq!(VanillaRegistry::by_name(""), None);
        assert_eq!(VanillaRegistry::by_name("minecraft:"), None);
        assert_eq!(VanillaRegistry::by_name("Minecraft:stone"), None);
    }

    #[test]
    fn max_stack_and_has_damage_anchors() {
        // 16-stack family.
        for id in [323u16, 332, 333, 344, 368, 425] {
            assert_eq!(VanillaRegistry::max_stack(ItemId::new(id)), 16, "id {id}");
        }
        // 1-stack: tools/armor/buckets/discs/potions/beds/books.
        for id in [256u16, 276, 310, 325, 326, 335, 355, 373, 386, 2256, 2267] {
            assert_eq!(VanillaRegistry::max_stack(ItemId::new(id)), 1, "id {id}");
        }
        // Ordinary 64-stack items and block items.
        for id in [1u16, 260, 262, 297, 383] {
            assert_eq!(VanillaRegistry::max_stack(ItemId::new(id)), 64, "id {id}");
        }
        // Unknown ids default to 64 and carry no durability flag.
        assert_eq!(VanillaRegistry::max_stack(ItemId::new(9999)), 64);
        assert!(!VanillaRegistry::has_damage(ItemId::new(9999)));
        // Durability flags: tools/armor/bow true; subtype items false.
        assert!(VanillaRegistry::has_damage(ItemId::new(276)));
        assert!(VanillaRegistry::has_damage(ItemId::new(310)));
        assert!(VanillaRegistry::has_damage(ItemId::new(261)));
        assert!(!VanillaRegistry::has_damage(ItemId::new(263)));
        assert!(!VanillaRegistry::has_damage(ItemId::new(344)));
        assert!(!VanillaRegistry::has_damage(ItemId::new(325)));
    }

    #[test]
    fn unknown_ids_return_none() {
        for id in [198u8, 255] {
            assert_eq!(VanillaRegistry::block(BlockId::new(id)), None);
            assert_eq!(VanillaRegistry::item_form_of_block(BlockId::new(id)), None);
            assert_eq!(
                VanillaRegistry::block_state_def(BlockState::new(BlockId::new(id), 0)),
                None
            );
        }
        // Far-out item IDs (no item table entry can exist here yet).
        assert_eq!(VanillaRegistry::item(ItemId::new(9999)), None);
    }

    #[test]
    fn block_state_def_variants() {
        // Exact subtype meta.
        let (def, var) =
            VanillaRegistry::block_state_def(BlockState::new(BlockId::new(1), 1)).expect("stone");
        assert_eq!(def.name, "stone");
        assert_eq!(var.map(|v| v.name), Some("granite"));

        let (_, var) =
            VanillaRegistry::block_state_def(BlockState::new(BlockId::new(35), 14)).expect("wool");
        assert_eq!(var.map(|v| v.name), Some("red_wool"));

        let (_, var) =
            VanillaRegistry::block_state_def(BlockState::new(BlockId::new(5), 5)).expect("planks");
        assert_eq!(var.map(|v| v.name), Some("dark_oak_planks"));

        // Unknown subtype meta -> definition with no variant (never a
        // substituted variant).
        let (def, var) =
            VanillaRegistry::block_state_def(BlockState::new(BlockId::new(1), 7)).expect("stone");
        assert_eq!(def.id, BlockId::new(1));
        assert_eq!(var, None);

        // Slab half bit (meta 8|type) still resolves the type variant.
        let (_, var) = VanillaRegistry::block_state_def(BlockState::new(BlockId::new(44), 8 | 3))
            .expect("stone slab top half cobble");
        assert_eq!(var.map(|v| v.name), Some("cobblestone_slab"));

        // Log axis bits (meta type|axis<<2) still resolve the species.
        let (_, var) =
            VanillaRegistry::block_state_def(BlockState::new(BlockId::new(17), 1 | (2 << 2)))
                .expect("spruce log on side");
        assert_eq!(var.map(|v| v.name), Some("spruce_log"));
    }

    #[test]
    fn lang_key_anchors() {
        let stone = VanillaRegistry::block(BlockId::new(1)).unwrap();
        assert_eq!(stone.lang_key, "tile.stone.stone.name");
        let planks = VanillaRegistry::block(BlockId::new(5)).unwrap();
        assert_eq!(planks.lang_key, "tile.wood.oak.name");
        // Every non-empty lang key is a well-formed en_US key shape.
        for def in blocks::BLOCKS.iter() {
            assert!(
                def.lang_key.is_empty()
                    || def.lang_key.starts_with("tile.")
                    || def.lang_key.starts_with("item."),
                "bad lang key {:?} for {}",
                def.lang_key,
                def.name
            );
        }
    }

    #[test]
    fn meta_above_15_impossible_by_construction() {
        // BlockState::new masks meta to 4 bits in mc189-core, and
        // from_raw keeps meta in the low nibble: meta() can never
        // exceed 15 for any input, so block_state_def cannot be
        // asked for meta > 15.
        assert_eq!(BlockState::new(BlockId::new(1), 15).meta(), 15);
        // Note: BlockState::new with meta > 15 is a programmer error
        // (debug-asserted in mc189-core, masked in release); the
        // from_raw sweep below covers every representable value.
        for raw in 0u16..=0xFFFF {
            let s = BlockState::from_raw(raw);
            assert!(s.meta() <= 15, "raw {raw:#x} meta {}", s.meta());
            // Must never panic for any raw bit pattern.
            let _ = VanillaRegistry::block_state_def(s);
        }
        // Every declared variant meta fits in 4 bits.
        for def in blocks::BLOCKS.iter() {
            for v in def.variants {
                assert!(
                    v.meta <= 15,
                    "variant meta {} for {} exceeds 4 bits",
                    v.meta,
                    def.name
                );
            }
        }
    }
}
