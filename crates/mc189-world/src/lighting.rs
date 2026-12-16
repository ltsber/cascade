//! 1.8.9 light propagation (v1): sky + block channels, 0..=15.
//!
//! Model (core, modern rows filtered out — no tinted glass /
//! copper / shroomlights / 1.18+ heights, and no modern face-join
//! occlusion: 1.8.9 has none, so none is implemented here):
//!
//! * Seeds. Sky: per column a direct-sun pass at level 15 descending
//!   until an opaque (`sky_opacity >= 15`) block; passing a
//!   filter/partial cell reduces the column level by that cell's
//!   opacity and the reduced level continues below it. Block: each
//!   emitting block seeds its own cell at [`emission_table`].
//! * Propagation. 6-neighbour fixpoint, bucket queue ordered by
//!   decreasing light level (15..=1) over `VecDeque` positions, fixed
//!   neighbour order. A neighbour candidate is
//!   `src - 1 - penalty(target, channel)` (saturating), applied only
//!   when greater than the target's current value. The fixpoint is the
//!   max over all seed paths, hence independent of visit order.
//! * Recompute-from-scratch (the removal path): [`compute_light_for_chunk`]
//!   ignores any stored light and derives everything from blocks, so
//!   removing a torch/glass block and recomputing drops stale light.
//!
//! UNVERIFIED — filter decrement: leaves/water/ice/slime/web (the
//! SKY_FILTER class) attenuate by [`SKY_FILTER_PENALTY`] extra beyond
//! the base step of 1. The *total*
//! sky decrement through such blocks as disputed (candidates 1/2/3,
//! i.e. extra penalty 0/1/2 under the formula above) pending
//! stored-array scans. v1 uses extra penalty 1 (total 2 per step);
//! change the one const when scans settle it.
//!
//! Storage nibble order here is the Anvil/section order of
//! `crate::Section` (even idx = LOW nibble). Protocol-47 wire packing
//! may differ — do not unify the two contexts.
//!
//! Scope limits of v1: `compute_light_for_chunk` snapshots blocks over
//! the centre chunk plus its 3x3 neighbours (unloaded neighbours read
//! as air via `WorldAccess::block`, so callers should load neighbours
//! for correct borders) and installs only the centre chunk. Opacity
//! tables are v1 approximations for unnamed IDs: unknown/modded IDs
//! default to opaque (15) and emission 0, conservatively.

use crate::{ChunkStore, WorldAccess, WorldAccessMut};
use mc189_core::{BlockPos, BlockState, ChunkPos};
use std::collections::VecDeque;

/// Highest light value in either channel.
pub const MAX_LIGHT: u8 = 15;

/// Extra attenuation (beyond the base step of 1) when light enters a
/// SKY_FILTER cell (leaves, water, ice, slime block, cobweb).
/// UNVERIFIED: see module docs — candidates for the total decrement
/// are 1/2/3, so this extra penalty may settle at 0/1/2.
pub const SKY_FILTER_PENALTY: u8 = 1;

const OPAQUE_OPACITY: u8 = 15;
const PARTIAL_OPACITY: u8 = 1;

/// Coarse opacity class of a block state for light propagation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpacityClass {
    /// No extra attenuation: air, glass, plants, rails, signs, ...
    Transparent,
    /// SKY_FILTER class: leaves, water, ice, slime block, cobweb.
    /// Attenuates by [`SKY_FILTER_PENALTY`] (UNVERIFIED, see docs).
    SkyFilter,
    /// Partial blocks (slabs, stairs, fences, panes, ...): opacity 1.
    /// (1.8.9 has no modern face-join occlusion — not modelled.)
    Partial,
    /// Full opaque cube (and the conservative default for unknown IDs).
    Opaque,
}

/// Classify a block state's light opacity (1.8.9 IDs, meta-insensitive
/// except where the ID itself encodes lit/unlit state).
pub fn opacity_class(state: BlockState) -> OpacityClass {
    match state.id().get() {
        // Air, glass + stained glass, beacon, portal/end portal,
        // plants/crops/flowers/small mushrooms, rails, wires,
        // signs, ladder, lever/buttons/pressure plates, repeater/
        // comparator, fire, torch, redstone torch, stems, vine,
        // lily pad, sugar cane, tripwire, chests (non-cube), spawner
        // cage, skull, flower pot, carpet, banners, daylight
        // detector, barrier, dragon egg, cocoa.
        0 | 6 | 20 | 27 | 28 | 31 | 37 | 38 | 39 | 40 | 50 | 51 | 52 | 54 | 55 | 59 | 63 | 65
        | 66 | 68 | 69 | 70 | 72 | 75 | 76 | 77 | 83 | 90 | 93 | 94 | 95 | 104 | 105 | 106
        | 111 | 119 | 122 | 127 | 130 | 131 | 132 | 138 | 140 | 141 | 142 | 143 | 144 | 146
        | 149 | 150 | 155 | 166 | 171 | 175 | 176 | 177 | 178 | 179 => OpacityClass::Transparent,
        // SKY_FILTER: flowing/still water, leaves (both woods),
        // cobweb, ice, slime block. Packed ice (174) is deliberately
        // not here: v1 treats it as an opaque cube (default arm).
        8 | 9 | 18 | 30 | 79 | 161 | 165 => OpacityClass::SkyFilter,
        // Partial (opacity 1): bed, piston extension/head, slabs,
        // stairs, doors, snow layer, cactus, fences, cake, trapdoors,
        // iron bars, fence gates, panes, nether-brick fence,
        // cauldron, end portal frame, cobblestone wall, anvil,
        // hopper, red-sandstone stairs, and the 1.8 wood
        // door/gate/slab/trapdoor variants (183..=197, v1 range).
        26
        | 32
        | 33
        | 44
        | 53
        | 64
        | 67
        | 71
        | 78
        | 81
        | 85
        | 92
        | 96
        | 100
        | 101
        | 102
        | 113
        | 118
        | 120
        | 126
        | 128
        | 134
        | 135
        | 136
        | 139
        | 145
        | 152
        | 154
        | 160
        | 163
        | 164
        | 167
        | 181
        | 183..=197 => OpacityClass::Partial,
        // Everything else — full opaque cubes (stone, logs, planks,
        // ores, glowstone, lava, ...) and unknown/modded IDs — is
        // opaque. Double slabs are full cubes and land here too.
        _ => OpacityClass::Opaque,
    }
}

fn class_opacity(class: OpacityClass) -> u8 {
    match class {
        OpacityClass::Transparent => 0,
        OpacityClass::SkyFilter => SKY_FILTER_PENALTY,
        OpacityClass::Partial => PARTIAL_OPACITY,
        OpacityClass::Opaque => OPAQUE_OPACITY,
    }
}

/// Extra attenuation when *sky* light enters this cell, beyond the
/// base step of 1: opaque 15, partial 1, SKY_FILTER
/// [`SKY_FILTER_PENALTY`], transparent 0.
pub fn sky_opacity(state: BlockState) -> u8 {
    class_opacity(opacity_class(state))
}

/// Extra attenuation when *block* light enters this cell. v1 shares
/// the sky table; the separate function keeps the channel explicit
/// (candidate = src - 1 - penalty(target, channel)) so the tables can
/// diverge if stored-array scans show channel-specific values.
pub fn block_opacity(state: BlockState) -> u8 {
    class_opacity(opacity_class(state))
}

fn channel_opacity(state: BlockState, sky_channel: bool) -> u8 {
    if sky_channel {
        sky_opacity(state)
    } else {
        block_opacity(state)
    }
}

/// Light emitted by a block state (1.8.9 classic table,
/// filtered to 1.8.9 IDs — modern emitters are absent, hence 0).
///
/// Note on 75: vanilla ID 75 is the *inactive* redstone torch and
/// emits 0; only the lit torch (76) emits 7. The task table's
/// "75/76=7" is implemented as 76=7, 75=0 accordingly.
pub fn emission_table(state: BlockState) -> u8 {
    match state.id().get() {
        // 15: lava (flowing/still), fire, glowstone, nether portal,
        // lit pumpkin, lit redstone lamp, sea lantern, beacon,
        // end portal.
        10 | 11 | 51 | 89 | 90 | 91 | 119 | 124 | 138 | 169 => 15,
        50 => 14, // torch
        62 => 13, // lit furnace (61 = unlit furnace, emits 0; RN21 swap fix)
        76 => 7,  // lit redstone torch (75 = inactive, emits 0)
        116 => 7, // enchanting table
        120 => 2, // end portal frame
        122 => 2, // dragon egg
        39 => 1,  // brown mushroom
        117 => 1, // brewing stand
        _ => 0,
    }
}

const VOLUME: usize = 48; // 3 chunks per horizontal axis
const HEIGHT: usize = 256;

#[inline(always)]
fn vol_idx(lx: usize, y: usize, lz: usize) -> usize {
    (y * VOLUME + lz) * VOLUME + lx
}

#[inline(always)]
fn section_idx(x: usize, y: usize, z: usize) -> usize {
    // Same layout as `crate::Section` (private helpers there stay
    // private to the root; the formula is duplicated deliberately).
    (y & 15) * 256 + (z & 15) * 16 + (x & 15)
}

#[inline(always)]
fn pack_nibble(arr: &mut [u8; 2048], i: usize, v: u8) {
    debug_assert!(v <= 15);
    let byte = &mut arr[i >> 1];
    if i & 1 == 0 {
        *byte = (*byte & 0xF0) | v;
    } else {
        *byte = (*byte & 0x0F) | (v << 4);
    }
}

#[inline(always)]
fn unpack_nibble(arr: &[u8; 2048], i: usize) -> u8 {
    let b = arr[i >> 1];
    if i & 1 == 0 {
        b & 0xF
    } else {
        b >> 4
    }
}

fn snapshot_block(store: &ChunkStore, x: i64, y: i32, z: i64) -> BlockState {
    if x < i32::MIN as i64 || x > i32::MAX as i64 || z < i32::MIN as i64 || z > i32::MAX as i64 {
        return BlockState::AIR;
    }
    store.block(BlockPos::new(x as i32, y, z as i32))
}

/// Snapshot blocks over the 3x3 chunk neighbourhood centred on `pos`.
/// Reads go through `WorldAccess::block` only (blocks, never stored
/// light), which is what makes recomputation from scratch possible.
fn snapshot_volume(store: &ChunkStore, pos: ChunkPos) -> Vec<BlockState> {
    let origin_x = pos.x as i64 * 16 - 16;
    let origin_z = pos.z as i64 * 16 - 16;
    let mut blocks = vec![BlockState::AIR; VOLUME * VOLUME * HEIGHT];
    for y in 0..HEIGHT {
        for lz in 0..VOLUME {
            for lx in 0..VOLUME {
                blocks[vol_idx(lx, y, lz)] =
                    snapshot_block(store, origin_x + lx as i64, y as i32, origin_z + lz as i64);
            }
        }
    }
    blocks
}

/// Direct-sun column seeds: level 15 descending per column until an
/// opaque cell (`sky_opacity >= 15`, not seeded); entering a
/// filter/partial cell reduces the level by `1 + opacity` — the same
/// total BFS charges for entering that cell (`src - 1 - penalty`), so
/// column-seeded and laterally-lit cells agree (RN21 fix; the absolute
/// total per filter layer remains UNVERIFIED). Transparent cells
/// (opacity 0) do not reduce the column.
fn seed_sky_columns(blocks: &[BlockState], sky: &mut [u8]) {
    for lz in 0..VOLUME {
        for lx in 0..VOLUME {
            let mut level: u8 = MAX_LIGHT;
            for y in (0..HEIGHT).rev() {
                let i = vol_idx(lx, y, lz);
                let opacity = sky_opacity(blocks[i]);
                if opacity >= OPAQUE_OPACITY {
                    break;
                }
                if opacity > 0 {
                    level = level.saturating_sub(1 + opacity);
                    sky[i] = level;
                    if level == 0 {
                        break;
                    }
                } else {
                    sky[i] = level;
                }
            }
        }
    }
}

fn seed_block_emitters(blocks: &[BlockState], block_light: &mut [u8]) {
    for (i, state) in blocks.iter().enumerate() {
        let emission = emission_table(*state);
        if emission > block_light[i] {
            block_light[i] = emission;
        }
    }
}

/// Bucket-queue fixpoint for one channel. Buckets are processed by
/// decreasing light level; candidates (`src - 1 - penalty(target)`)
/// are strictly below their source, so a cell's final value is the
/// maximum over all seed paths regardless of visit order.
fn propagate_channel(light: &mut [u8], blocks: &[BlockState], sky_channel: bool) {
    type Pos = (usize, usize, usize); // (lx, y, lz) in the volume
    let mut buckets: [VecDeque<Pos>; 16] = std::array::from_fn(|_| VecDeque::new());
    for y in 0..HEIGHT {
        for lz in 0..VOLUME {
            for lx in 0..VOLUME {
                let v = light[vol_idx(lx, y, lz)];
                if v > 0 {
                    buckets[v as usize].push_back((lx, y, lz));
                }
            }
        }
    }
    // Fixed neighbour order: +x, -x, +y, -y, +z, -z.
    const DIRS: [(i32, i32, i32); 6] = [
        (1, 0, 0),
        (-1, 0, 0),
        (0, 1, 0),
        (0, -1, 0),
        (0, 0, 1),
        (0, 0, -1),
    ];
    for level in (1..=MAX_LIGHT as usize).rev() {
        while let Some((lx, y, lz)) = buckets[level].pop_front() {
            // Use the *current* value: the cell queued here may have
            // been raised since (duplicate entries are harmless).
            let src = light[vol_idx(lx, y, lz)];
            if src == 0 {
                continue;
            }
            for (dx, dy, dz) in DIRS {
                let nx = lx as i32 + dx;
                let ny = y as i32 + dy;
                let nz = lz as i32 + dz;
                if nx < 0
                    || ny < 0
                    || nz < 0
                    || nx >= VOLUME as i32
                    || ny >= HEIGHT as i32
                    || nz >= VOLUME as i32
                {
                    continue;
                }
                let (nx, ny, nz) = (nx as usize, ny as usize, nz as usize);
                let ni = vol_idx(nx, ny, nz);
                let penalty = channel_opacity(blocks[ni], sky_channel);
                let candidate = src.saturating_sub(1).saturating_sub(penalty);
                if candidate > light[ni] {
                    light[ni] = candidate;
                    buckets[candidate as usize].push_back((nx, ny, nz));
                }
            }
        }
    }
}

/// Pure v1 recomputation for one chunk: fixpoint over the 3x3 chunk
/// neighbourhood (blocks only, stored light ignored), returning
/// `(sky, block_light)` per-section nibble arrays indexed by section
/// Y (0..16), packed in `crate::Section` storage order (even idx =
/// LOW nibble). Install with `set_sky_light`/`set_block_light`, or
/// use [`relight_chunk`] / [`propagate_light`] to install directly.
pub fn compute_light_for_chunk(
    store: &ChunkStore,
    pos: ChunkPos,
) -> ([[u8; 2048]; 16], [[u8; 2048]; 16]) {
    let blocks = snapshot_volume(store, pos);
    let mut sky = vec![0u8; VOLUME * VOLUME * HEIGHT];
    let mut block_light = vec![0u8; VOLUME * VOLUME * HEIGHT];
    seed_sky_columns(&blocks, &mut sky);
    seed_block_emitters(&blocks, &mut block_light);
    propagate_channel(&mut sky, &blocks, true);
    propagate_channel(&mut block_light, &blocks, false);

    let mut sky_sections = [[0u8; 2048]; 16];
    let mut block_sections = [[0u8; 2048]; 16];
    for section_y in 0..16usize {
        for ly in 0..16usize {
            for lz in 0..16usize {
                for lx in 0..16usize {
                    let vi = vol_idx(lx + 16, section_y * 16 + ly, lz + 16);
                    let si = section_idx(lx, ly, lz);
                    pack_nibble(&mut sky_sections[section_y], si, sky[vi]);
                    pack_nibble(&mut block_sections[section_y], si, block_light[vi]);
                }
            }
        }
    }
    (sky_sections, block_sections)
}

/// Fast snapshot over the 3x3 neighbourhood via chunk-local reads
/// (no per-cell store hash lookup). Unloaded chunks read as AIR,
/// matching `snapshot_block` semantics.
fn snapshot_volume_fast(store: &ChunkStore, pos: ChunkPos) -> Vec<BlockState> {
    let mut blocks = vec![BlockState::AIR; VOLUME * VOLUME * HEIGHT];
    for dz in -1..=1i32 {
        for dx in -1..=1i32 {
            let cp = ChunkPos::new(pos.x.wrapping_add(dx), pos.z.wrapping_add(dz));
            let Some(chunk) = store.chunk_if_loaded(cp) else {
                continue;
            };
            let ox = ((dx + 1) * 16) as usize;
            let oz = ((dz + 1) * 16) as usize;
            for y in 0..HEIGHT {
                for lz in 0..16usize {
                    for lx in 0..16usize {
                        let state = chunk.get(lx as u8, y as u16, lz as u8);
                        blocks[vol_idx(ox + lx, y, oz + lz)] = state;
                    }
                }
            }
        }
    }
    blocks
}

/// Block-channel-only recomputation for one chunk (the voxel load
/// path installs only this channel; sky comes from the heightmap
/// fill). Identical block-light result to the block half of
/// [`compute_light_for_chunk`]: fast snapshot, emitters seeded only
/// from sections with a nonzero emitter count, same bucket
/// propagation. Returns per-section packed nibble arrays.
pub fn compute_block_light_for_chunk(store: &ChunkStore, pos: ChunkPos) -> [[u8; 2048]; 16] {
    let blocks = snapshot_volume_fast(store, pos);
    let mut light = vec![0u8; VOLUME * VOLUME * HEIGHT];
    // Seed emitters section-wise where the maintained count says
    // any exist (skips the full-volume emission scan).
    for dz in -1..=1i32 {
        for dx in -1..=1i32 {
            let cp = ChunkPos::new(pos.x.wrapping_add(dx), pos.z.wrapping_add(dz));
            let Some(chunk) = store.chunk_if_loaded(cp) else {
                continue;
            };
            let ox = ((dx + 1) * 16) as usize;
            let oz = ((dz + 1) * 16) as usize;
            for sy in 0..16u8 {
                let Some(section) = chunk.section(sy) else {
                    continue;
                };
                if section.emitter_count() == 0 {
                    continue;
                }
                for ly in 0..16usize {
                    for lz in 0..16usize {
                        for lx in 0..16usize {
                            let state = chunk.get(lx as u8, sy as u16 * 16 + ly as u16, lz as u8);
                            let emission = emission_table(state);
                            if emission > 0 {
                                let vi = vol_idx(ox + lx, sy as usize * 16 + ly, oz + lz);
                                if emission > light[vi] {
                                    light[vi] = emission;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    propagate_channel(&mut light, &blocks, false);
    let mut block_sections = [[0u8; 2048]; 16];
    for (section_y, out) in block_sections.iter_mut().enumerate() {
        for ly in 0..16usize {
            for lz in 0..16usize {
                for lx in 0..16usize {
                    let vi = vol_idx(lx + 16, section_y * 16 + ly, lz + 16);
                    let si = section_idx(lx, ly, lz);
                    pack_nibble(out, si, light[vi]);
                }
            }
        }
    }
    block_sections
}

fn install_light(
    store: &mut ChunkStore,
    pos: ChunkPos,
    sky_sections: &[[u8; 2048]; 16],
    block_sections: &[[u8; 2048]; 16],
) {
    if !store.is_chunk_loaded(pos) {
        return;
    }
    let (Some(origin_x), Some(origin_z)) = (pos.x.checked_mul(16), pos.z.checked_mul(16)) else {
        return;
    };
    for (section_y, (sky_arr, block_arr)) in
        sky_sections.iter().zip(block_sections.iter()).enumerate()
    {
        for ly in 0..16i32 {
            for lz in 0..16i32 {
                for lx in 0..16i32 {
                    let p = BlockPos::new(origin_x + lx, section_y as i32 * 16 + ly, origin_z + lz);
                    let si = section_idx(lx as usize, ly as usize, lz as usize);
                    // Chunk is loaded and coordinates are in range by
                    // construction, so these cannot fail; errors are
                    // deliberately dropped rather than aborting a
                    // world-wide relight halfway through a chunk.
                    let _ = store.set_sky_light(p, unpack_nibble(sky_arr, si));
                    let _ = store.set_block_light(p, unpack_nibble(block_arr, si));
                }
            }
        }
    }
}

/// Full from-scratch relight of one loaded chunk (the removal path:
/// stored light is ignored, so deleted emitters/occluders lose their
/// effect). Neighbouring chunks are read as a snapshot but not
/// modified — relight them separately, or use [`propagate_light`].
/// No-op if the chunk is not loaded.
pub fn relight_chunk(store: &mut ChunkStore, pos: ChunkPos) {
    if !store.is_chunk_loaded(pos) {
        return;
    }
    let (sky, block_light) = compute_light_for_chunk(store, pos);
    install_light(store, pos, &sky, &block_light);
}

/// Relight every loaded chunk from scratch (saturated fixpoint per
/// chunk over its 3x3 neighbourhood). Chunk order is sorted for
/// determinism; each chunk's result depends only on blocks, so the
/// order does not affect the outcome.
pub fn propagate_light(world: &mut ChunkStore) {
    // `chunks` is private to the crate root; this submodule (a child
    // of the root) may read it. There is deliberately no public
    // iteration API to add here.
    let mut positions: Vec<ChunkPos> = world.chunks.keys().copied().collect();
    positions.sort_unstable();
    for pos in positions {
        relight_chunk(world, pos);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Chunk, ChunkStorage};
    use mc189_core::BlockId;

    fn state(id: u8) -> BlockState {
        BlockState::new(BlockId(id), 0)
    }

    fn store_with_chunks(positions: &[ChunkPos]) -> ChunkStore {
        let mut store = ChunkStore::new();
        for &pos in positions {
            assert!(store.insert_chunk(Chunk::new(pos)).is_none());
        }
        store
    }

    fn set(store: &mut ChunkStore, x: i32, y: i32, z: i32, id: u8) {
        store.set_block(BlockPos::new(x, y, z), state(id)).unwrap();
    }

    fn sky_at(store: &ChunkStore, x: i32, y: i32, z: i32) -> u8 {
        store.sky_light(BlockPos::new(x, y, z))
    }

    fn block_at(store: &ChunkStore, x: i32, y: i32, z: i32) -> u8 {
        store.block_light(BlockPos::new(x, y, z))
    }

    fn nibble(arr: &[u8; 2048], x: usize, y_local: usize, z: usize) -> u8 {
        unpack_nibble(arr, section_idx(x, y_local, z))
    }

    #[test]
    fn block_only_compute_matches_full_compute_block_half() {
        let centre = ChunkPos::new(0, 0);
        let mut store = store_with_chunks(&[
            centre,
            ChunkPos::new(1, 0),
            ChunkPos::new(-1, 0),
            ChunkPos::new(0, 1),
            ChunkPos::new(0, -1),
        ]);
        // Stone floor + walls, a torch (14) and lava (15) in the
        // centre chunk, a neighbour-chunk glowstone bleeding in.
        for x in 0..16 {
            for z in 0..16 {
                set(&mut store, x, 40, z, 1);
            }
        }
        set(&mut store, 8, 41, 8, 50);
        set(&mut store, 3, 41, 3, 10);
        set(&mut store, 20, 41, 8, 89);
        set(&mut store, 5, 41, 5, 39);
        let (_sky, full_block) = compute_light_for_chunk(&store, centre);
        let block_only = compute_block_light_for_chunk(&store, centre);
        assert_eq!(block_only, full_block);
        // Torch cell itself is lit in the packed result.
        assert_eq!(nibble(&block_only[2], 8, 9, 8), 14);
    }

    #[test]
    fn emission_table_classic_ids() {
        assert_eq!(emission_table(state(50)), 14); // torch
        assert_eq!(emission_table(state(89)), 15); // glowstone
        assert_eq!(emission_table(state(10)), 15); // flowing lava
        assert_eq!(emission_table(state(11)), 15); // still lava
        assert_eq!(emission_table(state(51)), 15); // fire
        assert_eq!(emission_table(state(76)), 7); // lit redstone torch
        assert_eq!(emission_table(state(75)), 0); // inactive redstone torch
        assert_eq!(emission_table(state(116)), 7); // enchanting table
        assert_eq!(emission_table(state(117)), 1); // brewing stand
        assert_eq!(emission_table(state(62)), 13); // lit furnace
        assert_eq!(emission_table(state(61)), 0); // furnace (unlit)
        assert_eq!(emission_table(state(91)), 15); // lit pumpkin
        assert_eq!(emission_table(state(86)), 0); // pumpkin (unlit)
        assert_eq!(emission_table(state(169)), 15); // sea lantern
        assert_eq!(emission_table(state(124)), 15); // lit redstone lamp
        assert_eq!(emission_table(state(123)), 0); // redstone lamp (unlit)
        assert_eq!(emission_table(state(90)), 15); // nether portal
        assert_eq!(emission_table(state(119)), 15); // end portal
        assert_eq!(emission_table(state(138)), 15); // beacon
        assert_eq!(emission_table(state(120)), 2); // end portal frame
        assert_eq!(emission_table(state(122)), 2); // dragon egg
        assert_eq!(emission_table(state(39)), 1); // brown mushroom
        assert_eq!(emission_table(state(40)), 0); // red mushroom
        assert_eq!(emission_table(state(1)), 0); // stone
        assert_eq!(emission_table(state(0)), 0); // air
    }

    #[test]
    fn opacity_table_classes() {
        // Opaque full cubes (and unknown IDs, conservatively).
        assert_eq!(sky_opacity(state(1)), 15);
        assert_eq!(sky_opacity(state(10)), 15); // lava is opaque
        assert_eq!(sky_opacity(state(89)), 15); // glowstone cube
        assert_eq!(sky_opacity(state(174)), 15); // packed ice: v1 opaque
        assert_eq!(sky_opacity(state(222)), 15); // unknown/modded default
                                                 // Transparent.
        assert_eq!(sky_opacity(state(0)), 0); // air
        assert_eq!(sky_opacity(state(20)), 0); // glass
        assert_eq!(sky_opacity(state(95)), 0); // stained glass
        assert_eq!(sky_opacity(state(171)), 0); // carpet
        assert_eq!(sky_opacity(state(6)), 0); // sapling
        assert_eq!(sky_opacity(state(31)), 0); // tall grass
        assert_eq!(sky_opacity(state(59)), 0); // crops
                                               // SKY_FILTER class.
        for id in [8u8, 9, 18, 30, 79, 161, 165] {
            assert_eq!(sky_opacity(state(id)), SKY_FILTER_PENALTY, "id {id}");
            assert_eq!(opacity_class(state(id)), OpacityClass::SkyFilter);
        }
        // Partial (opacity 1): slab, stairs, fence, pane + kin.
        for id in [44u8, 53, 85, 102, 96, 160, 113, 139] {
            assert_eq!(sky_opacity(state(id)), 1, "id {id}");
        }
        // v1 shares the table across channels.
        assert_eq!(block_opacity(state(18)), sky_opacity(state(18)));
        assert_eq!(block_opacity(state(44)), sky_opacity(state(44)));
        assert_eq!(block_opacity(state(1)), sky_opacity(state(1)));
    }

    #[test]
    fn torch_manhattan_falloff() {
        let mut store = store_with_chunks(&[ChunkPos::new(0, 0)]);
        set(&mut store, 8, 64, 8, 50); // torch, emission 14
        propagate_light(&mut store);
        assert_eq!(block_at(&store, 8, 64, 8), 14);
        assert_eq!(block_at(&store, 9, 64, 8), 13); // distance 1
        assert_eq!(block_at(&store, 10, 64, 8), 12); // distance 2
        assert_eq!(block_at(&store, 8, 65, 8), 13);
        assert_eq!(block_at(&store, 8, 64, 9), 13);
        assert_eq!(block_at(&store, 8, 64, 10), 12);
        assert_eq!(block_at(&store, 9, 64, 9), 12); // Manhattan distance 2
        assert_eq!(block_at(&store, 8, 64, 7), 13);
    }

    #[test]
    fn relight_chunk_installs_without_full_propagate() {
        let mut store = store_with_chunks(&[ChunkPos::new(0, 0)]);
        set(&mut store, 8, 64, 8, 50);
        relight_chunk(&mut store, ChunkPos::new(0, 0));
        assert_eq!(block_at(&store, 9, 64, 8), 13);
        assert_eq!(sky_at(&store, 8, 64, 8), 15);
    }

    #[test]
    fn opaque_box_interior_is_dark() {
        let mut store = store_with_chunks(&[ChunkPos::new(0, 0)]);
        // 3x3x3 stone shell around interior air cell (8,64,8).
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    set(&mut store, 8 + dx, 64 + dy, 8 + dz, 1);
                }
            }
        }
        set(&mut store, 8, 64, 12, 50); // torch outside the box
        propagate_light(&mut store);
        assert_eq!(block_at(&store, 8, 64, 12), 14);
        assert_eq!(block_at(&store, 8, 64, 9), 0); // stone face toward torch
        assert_eq!(block_at(&store, 8, 64, 8), 0); // interior block light
        assert_eq!(sky_at(&store, 8, 64, 8), 0); // interior sky light
        assert_eq!(sky_at(&store, 8, 64, 9), 0); // stone cell itself
    }

    #[test]
    fn sky_column_under_glass_stays_15() {
        let mut store = store_with_chunks(&[ChunkPos::new(0, 0)]);
        set(&mut store, 8, 100, 8, 20); // glass
        propagate_light(&mut store);
        assert_eq!(sky_at(&store, 8, 100, 8), 15);
        assert_eq!(sky_at(&store, 8, 99, 8), 15);
        assert_eq!(sky_at(&store, 8, 0, 8), 15);
    }

    #[test]
    fn sky_column_under_slab_reduced_by_partial_opacity() {
        let mut store = store_with_chunks(&[ChunkPos::new(0, 0)]);
        set(&mut store, 8, 100, 8, 44); // slab, opacity 1
        propagate_light(&mut store);
        // Total per-layer cost = 1 (base step) + partial opacity 1 = 2,
        // identical for the column seed and BFS entry (RN21 consistency):
        // the slab cell itself is 13 either way; the air below it is lit
        // laterally around the slab at 14 (fixpoint = max over paths).
        assert_eq!(sky_at(&store, 8, 100, 8), 15 - 2);
        assert_eq!(sky_at(&store, 8, 99, 8), 15 - 1);
    }

    #[test]
    fn sky_under_leaves_reduced_by_filter_penalty() {
        let mut store = store_with_chunks(&[ChunkPos::new(0, 0)]);
        // Leaves plane across the whole centre chunk at y=65, so the
        // centre column can only be lit through the leaves (side
        // paths from the unloaded/air neighbours are far weaker).
        for x in 0..16 {
            for z in 0..16 {
                set(&mut store, x, 65, z, 18);
            }
        }
        propagate_light(&mut store);
        let expected = 15 - (1 + SKY_FILTER_PENALTY);
        assert_eq!(sky_at(&store, 8, 65, 8), expected);
        assert_eq!(sky_at(&store, 8, 64, 8), expected);
        assert_eq!(sky_at(&store, 8, 63, 8), expected);
    }

    #[test]
    fn water_column_decrements_per_layer() {
        let mut store = store_with_chunks(&[ChunkPos::new(0, 0)]);
        // Three water layers spanning the centre chunk.
        for y in 64..=66 {
            for x in 0..16 {
                for z in 0..16 {
                    set(&mut store, x, y, z, 9);
                }
            }
        }
        propagate_light(&mut store);
        assert_eq!(sky_at(&store, 8, 66, 8), 15 - (1 + SKY_FILTER_PENALTY));
        assert_eq!(sky_at(&store, 8, 65, 8), 15 - 2 * (1 + SKY_FILTER_PENALTY));
        assert_eq!(sky_at(&store, 8, 64, 8), 15 - 3 * (1 + SKY_FILTER_PENALTY));
        assert_eq!(sky_at(&store, 8, 63, 8), 15 - 3 * (1 + SKY_FILTER_PENALTY));
    }

    #[test]
    fn empty_chunk_sky_is_15_everywhere() {
        let mut store = store_with_chunks(&[ChunkPos::new(0, 0)]);
        propagate_light(&mut store);
        assert_eq!(sky_at(&store, 0, 0, 0), 15);
        assert_eq!(sky_at(&store, 15, 255, 15), 15);
        assert_eq!(sky_at(&store, 8, 128, 8), 15);
        assert_eq!(block_at(&store, 8, 128, 8), 0);
    }

    #[test]
    fn torch_light_crosses_into_neighbour_chunk() {
        let mut store = store_with_chunks(&[ChunkPos::new(0, 0), ChunkPos::new(1, 0)]);
        set(&mut store, 15, 64, 8, 50); // torch at the chunk border
        propagate_light(&mut store);
        assert_eq!(block_at(&store, 16, 64, 8), 13);
        assert_eq!(block_at(&store, 17, 64, 8), 12);
    }

    #[test]
    fn removing_torch_relights_from_scratch() {
        let mut store = store_with_chunks(&[ChunkPos::new(0, 0)]);
        set(&mut store, 8, 64, 8, 50);
        propagate_light(&mut store);
        assert_eq!(block_at(&store, 9, 64, 8), 13);
        set(&mut store, 8, 64, 8, 0); // remove the torch
        propagate_light(&mut store);
        assert_eq!(block_at(&store, 8, 64, 8), 0);
        assert_eq!(block_at(&store, 9, 64, 8), 0);
    }

    #[test]
    fn compute_is_pure_and_deterministic() {
        let mut store = store_with_chunks(&[ChunkPos::new(0, 0)]);
        set(&mut store, 8, 64, 8, 50);
        let (sky1, block1) = compute_light_for_chunk(&store, ChunkPos::new(0, 0));
        // Pure: nothing installed into the store.
        assert_eq!(block_at(&store, 9, 64, 8), 0);
        assert_eq!(sky_at(&store, 8, 64, 8), 0);
        // Deterministic: recomputation yields identical arrays.
        let (sky2, block2) = compute_light_for_chunk(&store, ChunkPos::new(0, 0));
        assert_eq!(sky1, sky2);
        assert_eq!(block1, block2);
        // y=64 is section 4, local y=0.
        assert_eq!(nibble(&block1[4], 8, 0, 8), 14);
        assert_eq!(nibble(&block1[4], 9, 0, 8), 13);
        assert_eq!(nibble(&sky1[4], 8, 0, 8), 15);
    }
}
