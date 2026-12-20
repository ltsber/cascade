//! Playable-slice voxel world: chunk store + terrain loading + raycast.
//!
//! [`VoxelWorld`] wraps the HashMap-backed
//! [`mc189_world::ChunkStore`](mc189_world::ChunkStore). On
//! [`VoxelWorld::load_chunk`] the chunk passes through the full
//! generation pipeline in order: base terrain, carving (with a 3x3
//! neighbourhood of base chunks generated as supply and dropped, never
//! inserted), populate decoration, structure blocks clipped to the
//! chunk, a heightmap sky-light fill (full brightness above the
//! surface, attenuated by 2 per water cell), and finally the block
//! light channel installed from a `mc189_world::lighting` recompute
//! (the sky channel from that recompute is discarded, so the fill's
//! values - including the underwater floor mirror - are preserved).
//! Contents rolled for structure chests are recorded in the pending
//! structure-loot store (see [`PendingChestLoot`]) for later GUI and
//! persistence use; there is no chest tile-entity model yet.
//!
//! After a block edit, [`VoxelWorld::recompute_sky_light`] rebuilds the
//! edited chunk's sky light from its current blocks, and
//! [`VoxelWorld::set_block_and_relight`] additionally recomputes the
//! block light channel for that chunk.

use mc189_core::{BiomeId, BlockPos, BlockState, ChunkPos};
use mc189_world::{ChunkStorage, WorldAccess, WorldAccessMut};

/// Contents rolled for one structure chest block at load time.
///
/// Recorded on [`VoxelWorld`] by the structure stage of `load_chunk`
/// (see [`VoxelWorld::pending_structure_loot`]). Rolls are
/// `(slot, stack)` placements in slot order of generation, exactly as
/// returned by `mc189_worldgen::loot::roll_chest_counted`; applying
/// them to a chest inventory (overwrite per slot) is left to the
/// future chest GUI/persistence layer. Entries belong to the chunk
/// containing `pos` and are dropped when that chunk is unloaded;
/// reloading the chunk re-rolls deterministically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingChestLoot {
    pub pos: BlockPos,
    pub kind: mc189_worldgen::structures::ChestLootKind,
    pub rolls: Vec<(usize, mc189_worldgen::loot::StackOut)>,
}

/// Gameplay voxel world backed by a [`mc189_world::ChunkStore`].
pub struct VoxelWorld {
    pub store: mc189_world::ChunkStore,
    /// Fluid-cell cache: every loaded fluid cell
    /// (ids 8..=11) as world `(x, y, z)`, rebuilt lazily by
    /// [`VoxelWorld::fluid_cells`] when `fluid_dirty`. The play fluid
    /// hook clones this snapshot each tick as `tick_fluids`'
    /// `cells` argument.
    fluid_cache: Vec<(i32, i32, i32)>,
    /// Set on chunk load/unload and on every successful block edit
    /// (any edit can create/destroy a fluid cell or open a path for
    /// one); cleared only by a `fluid_cells` rebuild.
    fluid_dirty: bool,
    /// Rolled contents of structure chests placed by `load_chunk`,
    /// pending a chest GUI/persistence layer. Entries are dropped
    /// when their chunk is unloaded.
    structure_loot: Vec<PendingChestLoot>,
    /// Pristine base-terrain chunks (generate_chunk output) kept for
    /// carve supply: neighbouring bases are reused across loads
    /// instead of regenerating all eight per chunk. Bounded by a
    /// clear-all at 384 entries; regeneration is deterministic, so
    /// clearing never changes results, only cost.
    base_cache: std::collections::HashMap<ChunkPos, mc189_world::Chunk>,
    /// Bound save session (singleplayer v1): `load_chunk` serves the
    /// saved region first, edits mark chunks dirty, and a dirty
    /// chunk is written back before eviction. `None` on the legacy
    /// `--play` path (generate-only, nothing persisted).
    save: Option<crate::worlds::SaveSession>,
    /// Chunks edited since the last successful save.
    dirty_chunks: std::collections::BTreeSet<ChunkPos>,
}

impl VoxelWorld {
    pub fn new() -> Self {
        Self {
            store: mc189_world::ChunkStore::new(),
            fluid_cache: Vec::new(),
            // Starts dirty: hand-built stores insert chunks directly
            // via `store.insert_chunk`, bypassing `load_chunk`.
            fluid_dirty: true,
            structure_loot: Vec::new(),
            base_cache: std::collections::HashMap::new(),
            save: None,
            dirty_chunks: std::collections::BTreeSet::new(),
        }
    }

    /// Bind a save session: subsequent `load_chunk` calls serve the
    /// saved region first and edits become savable/dirty.
    pub fn bind_save(&mut self, session: crate::worlds::SaveSession) {
        self.save = Some(session);
    }

    pub fn save_session(&self) -> Option<&crate::worlds::SaveSession> {
        self.save.as_ref()
    }

    #[allow(dead_code)] // autosave wiring pending
    pub fn save_session_mut(&mut self) -> Option<&mut crate::worlds::SaveSession> {
        self.save.as_mut()
    }

    /// Whether any loaded chunk has unsaved edits.
    pub fn is_dirty(&self) -> bool {
        !self.dirty_chunks.is_empty()
    }

    /// Chunks edited since the last successful save.
    pub fn dirty_chunks(&self) -> &std::collections::BTreeSet<ChunkPos> {
        &self.dirty_chunks
    }

    /// Mark one chunk dirty (edit funnels call this on success).
    pub fn mark_chunk_dirty(&mut self, pos: ChunkPos) {
        self.dirty_chunks.insert(pos);
    }

    /// Write a typed tile-entity state and mark its chunk dirty.
    pub fn store_te_state(
        &mut self,
        pos: BlockPos,
        state: &mc189_sim::tile_entities::TileEntityState,
    ) {
        crate::play::store_te_state(&mut self.store, pos, state);
        self.mark_chunk_dirty(pos.chunk_pos());
    }

    /// Write only the given loaded chunks to the bound save
    /// (eviction flush): region files updated, dirty bits cleared
    /// for those chunks; `level.dat`/sidecar untouched (the next
    /// full save covers them).
    pub fn save_chunks_only(&mut self, positions: &[ChunkPos]) -> Result<usize, String> {
        let Some(session) = self.save.as_mut() else {
            return Err("no save session bound".to_string());
        };
        let refs: std::collections::BTreeMap<ChunkPos, &mc189_world::Chunk> = positions
            .iter()
            .filter_map(|p| self.store.chunk_if_loaded(*p).map(|c| (*p, c)))
            .collect();
        let written = session.write_chunks(&refs)?;
        for p in positions {
            self.dirty_chunks.remove(p);
        }
        Ok(written)
    }

    /// Save every loaded chunk + the player sidecar + `level.dat`
    /// to the bound session; clears the dirty set on success.
    pub fn save_to_session(
        &mut self,
        player: &crate::worlds::PlayerSnapshot,
    ) -> Result<usize, String> {
        let now = crate::worlds::now_ms();
        let Some(session) = self.save.as_mut() else {
            return Err("no save session bound".to_string());
        };
        let written = crate::worlds::save_world_with(session, &self.store, player, now)?;
        self.dirty_chunks.clear();
        Ok(written)
    }

    /// Generate chunk `pos` with `gen`, run the full generation
    /// pipeline over it, and insert it. Returns `false` without
    /// generating if the chunk is already loaded.
    ///
    /// Stage order:
    ///
    /// 1. Base terrain for `pos`, plus the eight neighbouring base
    ///    chunks generated (undecorated, uncarved) purely as carve
    ///    supply and structure ground-query source. The supply chunks
    ///    are dropped at the end of this call and are never inserted
    ///    into the store, so loading a chunk never loads its
    ///    neighbours. (The cost is real: nine terrain generations per
    ///    load. Supply caching across loads is future work.)
    /// 2. Carve ([`mc189_worldgen::carve::carve_chunk`]) with all
    ///    eight neighbour slots supplied; the centre slot stays
    ///    `None` and is ignored by the carve contract. Carving runs
    ///    on base terrain, before any populate stage, so decoration
    ///    sees the carved surface.
    /// 3. Populate decoration ([`mc189_worldgen::decorate`]: lakes,
    ///    ores, trees, flora) on the chunk's populate stream, owned
    ///    here so later stages draw from the same stream after it.
    /// 4. Structures (see `apply_structure_stage`): grid candidates at
    ///    this chunk via `structure_at_chunk` plus the mineshaft roll,
    ///    blocks clipped to this chunk, chest contents rolled and
    ///    recorded in the pending-loot store.
    /// 5. Heightmap refresh (opacity rule, as in decorate) so the
    ///    sky fill sees structure tops, then the heightmap sky fill.
    /// 6. Block light: after insertion, the block channel of a
    ///    `mc189_world::lighting` recompute over the chunk and its
    ///    loaded neighbourhood is installed. Only the block channel
    ///    is installed; the fill's sky values are preserved.
    ///
    /// The result depends only on `gen` and `pos`: carve supply,
    /// ground snapshot, biome sampling (chunk-centre block of the
    /// biome grid), populate draws, and structure generation are all
    /// pure functions of those inputs, never of load order or of
    /// which neighbours happen to be loaded. Structure blocks that
    /// would spill into neighbour chunks are dropped (clipping), and
    /// a neighbour loaded later does not re-apply them: only a start
    /// chunk applies its own structure, to itself.
    pub fn load_chunk(
        &mut self,
        gen: &mc189_worldgen::terrain::TerrainGenerator,
        pos: ChunkPos,
    ) -> bool {
        if self.is_loaded(pos) {
            return false;
        }
        // Save-first (v1 persistence): a chunk present in the bound
        // save's region file wins over regeneration, light arrays
        // and tile entities included. The block-light recompute
        // below replaces the block channel exactly as on the
        // generate path; the stored sky channel is preserved.
        let saved = self.save.as_mut().and_then(|s| s.load_chunk(pos));
        if let Some(chunk) = saved {
            let _ = self.store.insert_chunk(chunk);
            self.structure_loot.retain(|e| e.pos.chunk_pos() != pos);
            self.recompute_block_light(pos);
            self.fluid_dirty = true;
            return true;
        }
        let timing = std::env::var("CASCADE_TIMING").is_ok_and(|v| v == "1");
        let t_gen = std::time::Instant::now();
        let mut chunk = gen.generate_chunk(pos);

        // Carve supply from the pristine-base cache (see field doc):
        // neighbours are generated once and reused across loads.
        if self.base_cache.len() > 384 {
            self.base_cache.clear();
        }
        for dz in -1..=1i32 {
            for dx in -1..=1i32 {
                if dx != 0 || dz != 0 {
                    let npos = ChunkPos::new(pos.x.wrapping_add(dx), pos.z.wrapping_add(dz));
                    self.base_cache
                        .entry(npos)
                        .or_insert_with(|| gen.generate_chunk(npos));
                }
            }
        }
        let mut supply: [Option<&mc189_world::Chunk>; 9] = [None; 9];
        for dz in -1..=1i32 {
            for dx in -1..=1i32 {
                let idx = mc189_worldgen::carve::neighbor_index(dx, dz);
                if idx != mc189_worldgen::carve::NEIGHBOR_CENTER_INDEX {
                    let npos = ChunkPos::new(pos.x.wrapping_add(dx), pos.z.wrapping_add(dz));
                    supply[idx] = self.base_cache.get(&npos);
                }
            }
        }
        // Ground snapshot from base terrain, taken before carving or
        // decoration can change any column tops.
        let surface = SurfaceSnapshot::from_base_3x3(pos, &chunk, &supply);

        let t_carve = std::time::Instant::now();
        mc189_worldgen::carve::carve_chunk(&mut chunk, gen.seed(), &supply);

        let mut rand = mc189_worldgen::decorate::populate_random(gen.seed(), pos.x, pos.z);
        mc189_worldgen::decorate::decorate_chunk(&mut chunk, &mut rand);
        let t_decorate = std::time::Instant::now();

        let biome_at = |cx: i32, cz: i32| {
            gen.biome_grid().biome_at(
                cx.wrapping_mul(16).wrapping_add(8),
                cz.wrapping_mul(16).wrapping_add(8),
            )
        };
        let loot = apply_structure_stage(
            &mut chunk,
            gen.seed(),
            &biome_at,
            &|x, z| surface.surface_y(x, z),
            &mut rand,
        );

        refresh_heightmap_opacity(&mut chunk);
        fill_sky_light_from_heightmap(&mut chunk);
        let t_fill = std::time::Instant::now();
        // Not previously loaded (checked above), so no chunk is replaced.
        let _ = self.store.insert_chunk(chunk);
        self.structure_loot.retain(|e| e.pos.chunk_pos() != pos);
        self.structure_loot.extend(loot);
        self.recompute_block_light(pos);
        if timing {
            eprintln!(
                "cascade-timing: load {:?} supply+gen={}ms carve+decorate={}ms struct+fill={}ms blocklight={}ms",
                pos,
                t_carve.duration_since(t_gen).as_millis(),
                t_decorate.duration_since(t_carve).as_millis(),
                t_fill.duration_since(t_decorate).as_millis(),
                t_fill.elapsed().as_millis(),
            );
        }
        self.fluid_dirty = true;
        true
    }

    /// Rolled structure-chest contents awaiting a chest
    /// GUI/persistence layer, in the order their chests were rolled
    /// during `load_chunk`. Entries for an unloaded chunk are
    /// dropped by [`VoxelWorld::unload_chunk`].
    #[allow(dead_code)] // consumed by the chest GUI layer (pending)
    pub fn pending_structure_loot(&self) -> &[PendingChestLoot] {
        &self.structure_loot
    }

    /// Evict one loaded chunk from the store:
    /// the voxel half of stream eviction (play also drops the
    /// renderer mesh + prepared/queue entries). Returns `false`
    /// (no-op) when the chunk was not loaded. With a bound save
    /// session a dirty chunk is written to its region file first,
    /// so edits survive eviction; without one, re-loading
    /// regenerates pristine terrain and EDITS ARE LOST.
    pub fn unload_chunk(&mut self, pos: ChunkPos) -> bool {
        if self.dirty_chunks.contains(&pos) && self.save.is_some() {
            // Clone out so the store borrow ends before the session
            // borrow; eviction-time saves are rare and bounded.
            let cloned = self.store.chunk_if_loaded(pos).cloned();
            if let (Some(chunk), Some(session)) = (cloned, self.save.as_mut()) {
                let mut map = std::collections::BTreeMap::new();
                map.insert(pos, &chunk);
                match session.write_chunks(&map) {
                    Ok(_) => {
                        self.dirty_chunks.remove(&pos);
                    }
                    Err(e) => eprintln!("cascade-save: eviction save for {pos:?} failed: {e}"),
                }
            }
        }
        let removed = self.store.remove_chunk(pos).is_some();
        if removed {
            self.structure_loot.retain(|e| e.pos.chunk_pos() != pos);
            self.fluid_dirty = true;
        } else {
            self.dirty_chunks.remove(&pos);
        }
        removed
    }

    /// Every fluid cell (block ids 8..=11: flowing/still water and
    /// lava) in every loaded chunk, as world `(x, y, z)`. Rebuilds from a full scan only
    /// when dirty (load/unload/edit — see `fluid_dirty`); cached otherwise, so
    /// a clean call is a slice return. Scan order is deterministic:
    /// chunks in `loaded_positions` order (x,z asc), then y, z, x
    /// asc within the chunk. Cost when dirty: one pass over every
    /// loaded chunk (bounded by the eviction cap).
    pub fn fluid_cells(&mut self) -> &[(i32, i32, i32)] {
        if self.fluid_dirty {
            self.fluid_cache.clear();
            for pos in self.store.loaded_positions() {
                let Some(chunk) = self.store.chunk_if_loaded(pos) else {
                    continue;
                };
                let base_x = pos.x * 16;
                let base_z = pos.z * 16;
                // Skip sections with no fluid cells (maintained count in
                // the world set_block funnel): dry land chunks cost one
                // count check per section instead of a 65536-cell scan.
                // Section-ascending iteration preserves the y,z,x order.
                for section_y in 0..16u8 {
                    let Some(section) = chunk.section(section_y) else {
                        continue;
                    };
                    if section.fluid_count() == 0 {
                        continue;
                    }
                    let y0 = u16::from(section_y) * 16;
                    for y in y0..y0 + 16 {
                        for z in 0..16u8 {
                            for x in 0..16u8 {
                                if matches!(chunk.get(x, y, z).id().get(), 8..=11) {
                                    self.fluid_cache.push((
                                        base_x + i32::from(x),
                                        i32::from(y),
                                        base_z + i32::from(z),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            self.fluid_dirty = false;
        }
        &self.fluid_cache
    }

    pub fn is_loaded(&self, pos: ChunkPos) -> bool {
        self.store.is_chunk_loaded(pos)
    }

    /// Set a block in a loaded chunk; see
    /// [`WorldAccessMut::set_block`] for the failure modes.
    /// Marks the fluid cache dirty on success.
    pub fn set_block(
        &mut self,
        pos: BlockPos,
        s: BlockState,
    ) -> Result<(), mc189_world::WorldError> {
        let result = self.store.set_block(pos, s);
        if result.is_ok() {
            self.fluid_dirty = true;
            self.dirty_chunks.insert(pos.chunk_pos());
        }
        result
    }

    /// Set a block, then recompute sky and block light for its chunk.
    ///
    /// Both channels are bounded to the edited chunk: neighbours are
    /// read (stored sky seeds for the sky pass, blocks for the block
    /// pass snapshot) but never rewritten, so placing or removing a
    /// torch/lava updates light inside this chunk only. On the
    /// [`WorldAccessMut::set_block`] error path nothing was modified
    /// and no relight runs.
    #[allow(dead_code)] // exercised by voxel tests; play.rs edits relight via reprepare
    pub fn set_block_and_relight(
        &mut self,
        pos: BlockPos,
        s: BlockState,
    ) -> Result<(), mc189_world::WorldError> {
        self.store.set_block(pos, s)?;
        // Same fluid-dirty marking as `set_block`.
        self.fluid_dirty = true;
        self.mark_chunk_dirty(pos.chunk_pos());
        self.recompute_sky_light(pos.chunk_pos());
        self.recompute_block_light(pos.chunk_pos());
        Ok(())
    }

    /// Recompute the block light channel for one loaded chunk from
    /// its current blocks; no-op if `center` is not loaded.
    ///
    /// Derives the channel with
    /// [`mc189_world::lighting::compute_light_for_chunk`] (emitter
    /// seeds plus a 6-neighbour fixpoint over the chunk and its 3x3
    /// neighbourhood of blocks; unloaded neighbours read as air) and
    /// installs only the block channel. The recompute's sky channel
    /// is deliberately discarded: callers maintain sky light through
    /// the heightmap fill / [`VoxelWorld::recompute_sky_light`], whose
    /// semantics (including the underwater floor mirror, absent from
    /// the lighting recompute) must not be overwritten here.
    /// Neighbour chunks are read as a snapshot, never rewritten.
    pub fn recompute_block_light(&mut self, center: ChunkPos) {
        if !self.store.is_chunk_loaded(center) {
            return;
        }
        // Fast path (full flood avoided): with no emitter in the
        // centre or neighbouring chunks (per-section maintained
        // counts) and no residual light in the centre, the block
        // channel is already all-zero.
        {
            let mut needs_compute = false;
            let mut positions = vec![center];
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let p = ChunkPos::new(center.x + dx, center.z + dz);
                if self.store.is_chunk_loaded(p) {
                    positions.push(p);
                }
            }
            for pos in &positions {
                let Some(chunk) = self.store.chunk_if_loaded(*pos) else {
                    continue;
                };
                for sy in 0..16u8 {
                    if let Some(section) = chunk.section(sy) {
                        if section.emitter_count() > 0 {
                            needs_compute = true;
                            break;
                        }
                    }
                }
                if needs_compute {
                    break;
                }
            }
            if !needs_compute {
                if let Some(chunk) = self.store.chunk_if_loaded(center) {
                    for sy in 0..16u8 {
                        if let Some(section) = chunk.section(sy) {
                            if !section.block_light_is_zero() {
                                needs_compute = true;
                                break;
                            }
                        }
                    }
                }
            }
            if std::env::var("CASCADE_TIMING").is_ok_and(|v| v == "1") {
                eprintln!(
                    "cascade-timing: blocklight-gate {:?} needs_compute={needs_compute}",
                    center
                );
            }
            if !needs_compute {
                return;
            }
        }
        let block_sections =
            mc189_world::lighting::compute_block_light_for_chunk(&self.store, center);
        let Some(chunk) = self.store.chunk_mut(center) else {
            return;
        };
        for sy in 0..16u8 {
            let section = chunk.ensure_section(sy);
            let arr = &block_sections[sy as usize];
            for ly in 0..16u8 {
                for z in 0..16u8 {
                    for x in 0..16u8 {
                        // Section nibble order: even index = low nibble.
                        let idx = ((ly as usize) << 8) + ((z as usize) << 4) + x as usize;
                        let byte = arr[idx >> 1];
                        let v = if idx & 1 == 0 { byte & 0x0F } else { byte >> 4 };
                        let _ = section.set_block_light(x, ly, z, v);
                    }
                }
            }
        }
    }

    /// Recompute sky light for one loaded chunk from its current
    /// blocks; no-op if `center` is not loaded.
    ///
    /// Why this exists: the load-time fill (15 at/above the generation
    /// heightmap, 0 below) is stale the moment a block is dug or
    /// placed — a cell opened by digging keeps stored sky light 0 and
    /// its faces mesh pitch black. This rebuild derives light from the
    /// blocks as they are now, ignoring both the stored light and the
    /// (equally stale) stored heightmap.
    ///
    /// Model (one chunk, 16x256x16 cells, bounded per edit):
    ///
    /// * Direct-sun columns: level 15 descending per column through
    ///   transparent cells (no attenuation straight down through air
    ///   or glass), reduced by `1 + opacity` entering a filter/partial
    ///   cell, stopping at the first opaque cell.
    /// * Lateral flood: bucket-queue fixpoint over the 6 neighbours;
    ///   entering a cell costs `1 + sky_opacity(cell)` (see
    ///   [`mc189_world::lighting::sky_opacity`]). Water/leaves/ice etc.
    ///   (SKY_FILTER, extra penalty 1) therefore cost 2 per step —
    ///   the documented simplification chosen for water — partial
    ///   blocks also cost 2, transparent cells 1.
    /// * Borders: cells one step outside the chunk contribute their
    ///   CURRENT stored sky light as fixed seeds (entering cost as
    ///   above). Neighbour chunks are read, never rewritten, by this
    ///   call; a neighbour that has itself been edited carries fresh
    ///   values. Unloaded neighbours read as air/light 0 via the store.
    ///
    /// Stored-solid semantics (matching `mc189_world::lighting` and the
    /// mesher's zero-sample substitution): opaque cells store 0 —
    /// light never propagates through them, and a solid cell's own
    /// stored value is never sampled for a visible face. One exception: the opaque cell directly below a
    /// water cell mirrors that water cell's light in a post-fixpoint pass
    /// (mirroring the load-time fill, so freshly loaded and relit
    /// chunks agree underwater, and the water column's bottom face —
    /// which the mesher lights from the cell below — is not black).
    /// The mirrored value is installed after the fixpoint, so light
    /// still never propagates through opaque cells.
    ///
    /// Limits vs vanilla: this pass writes the sky channel only;
    /// block light is recomputed separately by
    /// [`VoxelWorld::recompute_block_light`] (which
    /// [`VoxelWorld::set_block_and_relight`] runs right after this).
    /// Opacity table is the `mc189-world` v1 table (unknown IDs
    /// opaque), not vanilla per-block light-opacity values; no
    /// face-join occlusion.
    pub fn recompute_sky_light(&mut self, center: ChunkPos) {
        // Flat index over the chunk column: y * 256 + z * 16 + x.
        let idx = |x: usize, y: usize, z: usize| (y * 16 + z) * 16 + x;

        let Some(chunk) = self.store.chunk_if_loaded(center) else {
            return;
        };
        let mut opacity = vec![0u8; 16 * 256 * 16];
        let mut is_water = vec![false; 16 * 256 * 16];
        for y in 0..256u16 {
            for z in 0..16u8 {
                for x in 0..16u8 {
                    let i = idx(x as usize, y as usize, z as usize);
                    let state = chunk.get(x, y, z);
                    opacity[i] = mc189_world::lighting::sky_opacity(state);
                    is_water[i] = matches!(state.id().get(), 8 | 9);
                }
            }
        }
        // `chunk` (a shared borrow of the store) is dead after the
        // snapshot above; the border reads and the install below take
        // the store mutably again.

        // One-cell border seeds from neighbouring chunks' stored sky
        // light, snapshotted before anything is overwritten. Skipped
        // only at i32-overflow chunk coordinates, which no loaded
        // chunk can approach in play.
        let mut border_seeds: Vec<(usize, u8)> = Vec::new();
        if let (Some(bx), Some(bz)) = (center.x.checked_mul(16), center.z.checked_mul(16)) {
            let borders_ok = bx.checked_sub(1).is_some()
                && bx.checked_add(16).is_some()
                && bz.checked_sub(1).is_some()
                && bz.checked_add(16).is_some();
            if borders_ok {
                for y in 0..256i32 {
                    for c in 0..16i32 {
                        let (yu, cu) = (y as usize, c as usize);
                        for (outside, inside) in [
                            (BlockPos::new(bx - 1, y, bz + c), idx(0, yu, cu)),
                            (BlockPos::new(bx + 16, y, bz + c), idx(15, yu, cu)),
                            (BlockPos::new(bx + c, y, bz - 1), idx(cu, yu, 0)),
                            (BlockPos::new(bx + c, y, bz + 16), idx(cu, yu, 15)),
                        ] {
                            let outside_light = self.store.sky_light(outside);
                            if outside_light > 0 {
                                let cand = outside_light
                                    .saturating_sub(1)
                                    .saturating_sub(opacity[inside]);
                                if cand > 0 {
                                    border_seeds.push((inside, cand));
                                }
                            }
                        }
                    }
                }
            }
        }

        let mut light = vec![0u8; 16 * 256 * 16];

        // Direct-sun column seeds (same cost accounting as the flood
        // below, so column-lit and laterally-lit cells agree).
        for z in 0..16usize {
            for x in 0..16usize {
                let mut level: u8 = 15;
                for y in (0..256usize).rev() {
                    let i = idx(x, y, z);
                    let op = opacity[i];
                    if op >= 15 {
                        break;
                    }
                    if op > 0 {
                        level = level.saturating_sub(1 + op);
                        light[i] = level;
                        if level == 0 {
                            break;
                        }
                    } else {
                        light[i] = level;
                    }
                }
            }
        }

        for (i, v) in border_seeds {
            if v > light[i] {
                light[i] = v;
            }
        }

        // Bucket-queue flood, levels 15..=1. Candidates are strictly
        // below their source, so the fixpoint is the max over all seed
        // paths regardless of visit order; duplicate queue entries are
        // harmless (the current value is re-read on pop). Opaque
        // targets: candidate saturates to 0 and never raises them.
        let mut buckets: [std::collections::VecDeque<u32>; 16] =
            std::array::from_fn(|_| std::collections::VecDeque::new());
        for (i, &v) in light.iter().enumerate() {
            if v > 0 {
                buckets[v as usize].push_back(i as u32);
            }
        }
        const DIRS: [(i32, i32, i32); 6] = [
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ];
        for level in (1..=15usize).rev() {
            while let Some(cur) = buckets[level].pop_front() {
                let src = light[cur as usize];
                if src == 0 {
                    continue;
                }
                let (cx, cz, cy) = (
                    (cur & 15) as i32,
                    ((cur >> 4) & 15) as i32,
                    (cur >> 8) as i32,
                );
                for (dx, dy, dz) in DIRS {
                    let (nx, ny, nz) = (cx + dx, cy + dy, cz + dz);
                    if !(0..16).contains(&nx) || !(0..256).contains(&ny) || !(0..16).contains(&nz) {
                        continue;
                    }
                    let ni = idx(nx as usize, ny as usize, nz as usize);
                    let cand = src.saturating_sub(1).saturating_sub(opacity[ni]);
                    if cand > light[ni] {
                        light[ni] = cand;
                        buckets[cand as usize].push_back(ni as u32);
                    }
                }
            }
        }

        // Underwater floor mirror (see the stored-solid note in
        // the method doc): an opaque cell directly below a water cell
        // copies the water cell's flooded light. Post-fixpoint only —
        // the copied value never spreads into neighbours this pass.
        for y in 0..255usize {
            for z in 0..16usize {
                for x in 0..16usize {
                    let above = idx(x, y + 1, z);
                    if opacity[idx(x, y, z)] >= 15 && is_water[above] {
                        light[idx(x, y, z)] = light[above];
                    }
                }
            }
        }

        // Install every section (allocating absent ones) so stale light
        // in existing sections is cleared — e.g. filling a dug hole
        // must take its cells back to 0.
        let Some(chunk) = self.store.chunk_mut(center) else {
            return;
        };
        for sy in 0..16u8 {
            let section = chunk.ensure_section(sy);
            for ly in 0..16u8 {
                for z in 0..16u8 {
                    for x in 0..16u8 {
                        let v = light[idx(x as usize, sy as usize * 16 + ly as usize, z as usize)];
                        // v <= 15 by construction, so this cannot fail.
                        let _ = section.set_sky_light(x, ly, z, v);
                    }
                }
            }
        }
    }

    /// Block at `pos`; air if out of range or the chunk is not loaded.
    pub fn block(&self, pos: BlockPos) -> BlockState {
        self.store.block(pos)
    }
}

impl Default for VoxelWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl mc189_sim::player::BlockWorld for VoxelWorld {
    fn block_at(&self, x: i32, y: i32, z: i32) -> BlockState {
        self.block(BlockPos::new(x, y, z))
    }
}

/// Topmost solid (non-air, non-liquid) Y in one column of `chunk`,
/// or -1 for an all-air/liquid column.
fn top_solid_y(chunk: &mc189_world::Chunk, lx: u8, lz: u8) -> i32 {
    for y in (0..256u16).rev() {
        let s = chunk.get(lx, y, lz);
        if !s.is_air() && !matches!(s.id().get(), 8..=11) {
            return i32::from(y);
        }
    }
    -1
}

/// Per-column top-solid Y over the 3x3 chunk neighbourhood of a
/// centre chunk, snapshotted from base terrain before carving or
/// decoration. Answers structure ground queries (`surface_y`
/// closures): builders ask for the Y of the topmost solid block in a
/// column, which is exactly this snapshot inside the neighbourhood.
/// Queries outside the 48x48 area fall back to the centre chunk's
/// centre-column value, so the answer stays a pure function of seed
/// and centre chunk position (never of load order or store state).
struct SurfaceSnapshot {
    origin_x: i32,
    origin_z: i32,
    tops: Vec<i32>,
    fallback: i32,
}

impl SurfaceSnapshot {
    fn from_base_3x3(
        center_pos: ChunkPos,
        center: &mc189_world::Chunk,
        supply: &[Option<&mc189_world::Chunk>; 9],
    ) -> Self {
        let origin_x = center_pos.x.wrapping_mul(16).wrapping_sub(16);
        let origin_z = center_pos.z.wrapping_mul(16).wrapping_sub(16);
        let mut tops = vec![0i32; 48 * 48];
        for dz in -1..=1i32 {
            for dx in -1..=1i32 {
                let c = if dx == 0 && dz == 0 {
                    center
                } else {
                    supply[mc189_worldgen::carve::neighbor_index(dx, dz)]
                        .expect("carve supply filled for all neighbour slots")
                };
                for lz in 0..16u8 {
                    for lx in 0..16u8 {
                        let gx = ((dx + 1) * 16 + i32::from(lx)) as usize;
                        let gz = ((dz + 1) * 16 + i32::from(lz)) as usize;
                        tops[gz * 48 + gx] = top_solid_y(c, lx, lz);
                    }
                }
            }
        }
        Self {
            origin_x,
            origin_z,
            tops,
            fallback: top_solid_y(center, 8, 8),
        }
    }

    fn surface_y(&self, x: i32, z: i32) -> i32 {
        let lx = x.wrapping_sub(self.origin_x);
        let lz = z.wrapping_sub(self.origin_z);
        if (0..48).contains(&lx) && (0..48).contains(&lz) {
            self.tops[lz as usize * 48 + lx as usize]
        } else {
            self.fallback
        }
    }
}

/// Recompute `chunk.heightmap` as topmost non-air cell with sky
/// opacity > 0, plus one - the same rule the decorate pass uses, so
/// zero-opacity detail (tall grass, flowers, torches) placed by
/// decorate/structures does not raise the stored heightmap, while
/// opaque structure tops do.
fn refresh_heightmap_opacity(chunk: &mut mc189_world::Chunk) {
    for z in 0..16u8 {
        for x in 0..16u8 {
            let mut h: u16 = 0;
            for y in (0..256u16).rev() {
                let s = chunk.get(x, y, z);
                if !s.is_air() && mc189_world::lighting::sky_opacity(s) > 0 {
                    h = y + 1;
                    break;
                }
            }
            chunk.heightmap[(z as usize) * 16 + x as usize] = h;
        }
    }
}

/// Structure stage of chunk loading: grid candidates at this chunk
/// plus the per-chunk mineshaft roll, generated and applied to
/// `chunk` clipped to its bounds, with chest contents rolled.
///
/// Draw order on the caller's populate stream (`rand`, owned by
/// `load_chunk` and shared with the decorate pass before this):
/// the mineshaft gate roll first (`nextInt(80)`, plus `nextDouble`
/// only on gate pass), then one counted loot roll per in-chunk
/// chest in generation build order. Structure block generation
/// itself draws from its own seeded stream inside
/// `generate_structure_start` and consumes nothing here, so block
/// layout is independent of populate-stream position.
///
/// `biome_at` is sampled at chunk-centre blocks (block `cx*16+8`,
/// `cz*16+8`); `surface_y` must return the topmost solid Y per
/// column and should be a pure function of base terrain (see
/// [`SurfaceSnapshot`]). Blocks outside this chunk are dropped:
/// only the start chunk applies its structure, and only to itself,
/// so a later-loaded neighbour never re-applies spill. Monument
/// starts have no generation (`generate_structure_start` returns
/// `None`) and strongholds are placement-only; both are skipped.
/// Chest rolls are returned for the pending-loot store; no chest
/// block-entity exists to apply them to yet.
fn apply_structure_stage(
    chunk: &mut mc189_world::Chunk,
    seed: i64,
    biome_at: &dyn Fn(i32, i32) -> BiomeId,
    surface_y: &dyn Fn(i32, i32) -> i32,
    rand: &mut mc189_java_math::JavaRandom,
) -> Vec<PendingChestLoot> {
    use mc189_worldgen::structures::{ChestLootKind, StructureKind};

    let (cx, cz) = (chunk.pos.x, chunk.pos.z);
    let mut kinds = mc189_worldgen::structures::structure_at_chunk(seed, cx, cz, biome_at);
    if mc189_worldgen::structures::mineshaft_chance(cx, cz, rand) {
        kinds.push(StructureKind::Mineshaft);
    }
    let biome = biome_at(cx, cz);
    let base_x = cx.wrapping_mul(16);
    let base_z = cz.wrapping_mul(16);
    let in_chunk = |x: i32, y: i32, z: i32| {
        let lx = x.wrapping_sub(base_x);
        let lz = z.wrapping_sub(base_z);
        (0..16).contains(&lx) && (0..256).contains(&y) && (0..16).contains(&lz)
    };

    let mut loot = Vec::new();
    for kind in kinds {
        let Some(generated) = mc189_worldgen::structures::generate_structure_start(
            kind, seed, cx, cz, biome, surface_y,
        ) else {
            continue;
        };
        for b in &generated.blocks {
            if in_chunk(b.x, b.y, b.z) {
                let lx = b.x.wrapping_sub(base_x) as u8;
                let lz = b.z.wrapping_sub(base_z) as u8;
                let _ = chunk.set(lx, b.y as u16, lz, b.state);
            }
        }
        for chest in &generated.chests {
            if in_chunk(chest.x, chest.y, chest.z) {
                let rolls = match chest.loot {
                    ChestLootKind::Temple => mc189_worldgen::loot::roll_chest_counted(
                        rand,
                        mc189_worldgen::loot::TEMPLE,
                        mc189_worldgen::loot::ChestRolls::Temple,
                        27,
                    ),
                };
                loot.push(PendingChestLoot {
                    pos: BlockPos::new(chest.x, chest.y, chest.z),
                    kind: chest.loot,
                    rolls,
                });
            }
        }
    }
    loot
}

/// Set sky light 15 for every cell at or above the column heightmap value
/// (`heightmap[z*16+x]`, top-solid + 1).
///
/// Play-parity semantics (dedupe, parity trap a): `start` is
/// `raw.min(256)` with NO special 63-case, so a stored raw heightmap 0
/// lights `0..256` — exactly the former `play.rs::light_chunk`
/// (`h.clamp(0, 256)..256`). This agrees with the former voxel fill on
/// raw `1..=256`; it differs only for raw 0, which the terrain
/// generator never yields (generated chunks store `effective_top + 1`,
/// bedrock at y=0) but hand-made/synthetic chunks can. Aligning voxel
/// to play preserves the game's settled behaviour bit-for-bit.
/// Block light is untouched (zero for a freshly generated chunk, and
/// `ensure_section` allocates zeroed light arrays).
///
/// Sections above the terrain are allocated via `ensure_section` so the
/// fill is visible through `WorldAccess::sky_light`, which returns 0 for
/// absent sections in v1.
///
/// Underwater fix: the column is walked top-down carrying the
/// density level, and entering a water cell (8/9) costs
/// `1 + SKY_FILTER_PENALTY` = 2 — the same total cost
/// [`VoxelWorld::recompute_sky_light`]'s column seeds and flood charge
/// (that penalty's absolute vanilla value remains UNVERIFIED in
/// `mc189_world::lighting`; 2 is the value this codebase already
/// committed to, and matching it here removes the load-vs-relight
/// seam). The top solid cell directly below a water column mirrors
/// the bottom water cell's level (`15 - 2 * depth`, saturating),
/// exactly like the recompute post-pass; previously the fill set
/// every cell at/above the heightmap to flat 15 (water included) and
/// left the floor cell 0, so underwater floors rendered full-bright
/// on load and dropped abruptly dark the moment any edit relit the
/// chunk. Dry columns (no water at the heightmap) are unchanged:
/// 15 at/above, 0 below, floor cell untouched.
fn fill_sky_light_from_heightmap(chunk: &mut mc189_world::Chunk) {
    let water_cost = 1 + mc189_world::lighting::SKY_FILTER_PENALTY;
    for z in 0..16usize {
        for x in 0..16usize {
            let raw = chunk.heightmap[z * 16 + x];
            let start: u16 = raw.min(256);
            let mut level: u8 = 15;
            for y in (start..256u16).rev() {
                if matches!(chunk.get(x as u8, y, z as u8).id().get(), 8 | 9) {
                    level = level.saturating_sub(water_cost);
                }
                let section = chunk.ensure_section((y >> 4) as u8);
                // `level` is always a valid light value, so this
                // cannot fail.
                let _ = section.set_sky_light(x as u8, (y & 15) as u8, z as u8, level);
            }
            // Floor cell under a water column (see doc): consecutive
            // water cells from `start` upward fix the depth; the cell
            // below mirrors the bottom water cell's level.
            if (1..256).contains(&start) {
                let mut depth: u16 = 0;
                while start + depth < 256
                    && matches!(chunk.get(x as u8, start + depth, z as u8).id().get(), 8 | 9)
                {
                    depth += 1;
                }
                if depth > 0 {
                    let floor_y = start - 1;
                    let floor_level = 15u16.saturating_sub(depth * u16::from(water_cost)) as u8;
                    let section = chunk.ensure_section((floor_y >> 4) as u8);
                    let _ =
                        section.set_sky_light(x as u8, (floor_y & 15) as u8, z as u8, floor_level);
                }
            }
        }
    }
}

/// First solid voxel hit by a ray (see [`raycast`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayHit {
    /// Block coordinates of the hit voxel.
    pub pos: BlockPos,
    /// Face normal of the entered face: unit axis opposite the step
    /// direction. For a hit in the starting voxel (distance 0) it is the
    /// dominant-axis component of the direction, negated.
    pub normal: [i32; 3],
    /// Euclidean distance from the origin to the entered face.
    pub dist: f64,
}

/// Amanatides & Woo voxel traversal (DDA).
///
/// `dir` need not be normalized. A voxel counts as a hit iff its block
/// is neither air nor a liquid (water 8/9, lava 10/11 —
/// fluid-targeting fix: vanilla block targeting ignores liquids, so
/// the crosshair selects the block behind the fluid and break/place
/// act through it; this was previously predicate `!is_air`, which let
/// players break water by hand). `y` outside `0..256` is air. Returns
/// `None` if `dir` is zero/non-finite, `origin` is non-finite,
/// `max_dist` is negative/non-finite, or no hittable voxel is entered
/// within `max_dist`. The starting voxel is checked first (hit at
/// distance 0) — unless it is a liquid, which is passed through.
pub fn raycast(
    world: &VoxelWorld,
    origin: [f64; 3],
    dir: [f64; 3],
    max_dist: f64,
) -> Option<RayHit> {
    if !max_dist.is_finite() || max_dist < 0.0 {
        return None;
    }
    if origin.iter().any(|v| !v.is_finite()) || dir.iter().any(|v| !v.is_finite()) {
        return None;
    }
    // Normalize via max-abs scaling first, so huge (but finite) components
    // cannot overflow the length computation.
    let scale = dir.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    if scale == 0.0 {
        return None;
    }
    let scaled = [dir[0] / scale, dir[1] / scale, dir[2] / scale];
    let len = scaled[0]
        .mul_add(scaled[0], scaled[1] * scaled[1] + scaled[2] * scaled[2])
        .sqrt();
    let d = [scaled[0] / len, scaled[1] / len, scaled[2] / len];

    let is_targetable = |x: i32, y: i32, z: i32| {
        let block = world.block(BlockPos::new(x, y, z));
        !block.is_air() && !matches!(block.id().get(), 8..=11)
    };

    let mut voxel = [
        origin[0].floor() as i32,
        origin[1].floor() as i32,
        origin[2].floor() as i32,
    ];

    // Starting voxel: hit at distance 0, normal along the dominant axis.
    if is_targetable(voxel[0], voxel[1], voxel[2]) {
        let mut dom = 0usize;
        if d[1].abs() > d[dom].abs() {
            dom = 1;
        }
        if d[2].abs() > d[dom].abs() {
            dom = 2;
        }
        let mut normal = [0i32; 3];
        normal[dom] = if d[dom] > 0.0 { -1 } else { 1 };
        return Some(RayHit {
            pos: BlockPos::new(voxel[0], voxel[1], voxel[2]),
            normal,
            dist: 0.0,
        });
    }

    let mut step = [0i32; 3];
    let mut t_delta = [f64::INFINITY; 3];
    let mut t_max = [f64::INFINITY; 3];
    for i in 0..3 {
        if d[i] > 0.0 {
            step[i] = 1;
        } else if d[i] < 0.0 {
            step[i] = -1;
        }
        if step[i] != 0 {
            t_delta[i] = d[i].abs().recip();
            let boundary = if step[i] > 0 {
                voxel[i] as f64 + 1.0
            } else {
                voxel[i] as f64
            };
            t_max[i] = (boundary - origin[i]) / d[i];
        }
    }

    loop {
        // Smallest tMax wins; strict `<` keeps the lowest axis on ties.
        let mut axis = 0usize;
        if t_max[1] < t_max[axis] {
            axis = 1;
        }
        if t_max[2] < t_max[axis] {
            axis = 2;
        }
        let t = t_max[axis];
        if !t.is_finite() || t > max_dist {
            return None;
        }
        voxel[axis] += step[axis];
        t_max[axis] += t_delta[axis];
        if is_targetable(voxel[0], voxel[1], voxel[2]) {
            let mut normal = [0i32; 3];
            normal[axis] = -step[axis];
            return Some(RayHit {
                pos: BlockPos::new(voxel[0], voxel[1], voxel[2]),
                normal,
                dist: t,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc189_core::BlockId;
    use mc189_world::Chunk;

    const STONE: BlockState = BlockState::new(BlockId(1), 0);

    /// Hand-made world: chunk (0,0) with stone for y < 64, air above.
    fn stone_floor_world() -> VoxelWorld {
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        for z in 0..16u8 {
            for x in 0..16u8 {
                for y in 0..64u16 {
                    chunk.set(x, y, z, STONE).unwrap();
                }
                for i in 0..16 {
                    chunk.heightmap[(z as usize) * 16 + i] = 64;
                }
            }
        }
        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(chunk);
        world
    }

    /// Test-only differential oracle: the former `play.rs` raycast
    /// (pre-dedupe), transcribed verbatim except that blocks
    /// are read via `VoxelWorld::block` (the deleted code read its
    /// `ChunkStore` directly; `VoxelWorld::block` forwards to that
    /// same store). Returns `(pos, normal)` like the old hit type.
    /// Kept ONLY as a test oracle so the dedupe parity claims below
    /// are proven against the actual former algorithm, not memory.
    ///
    /// Fluid-targeting fix: this oracle INTENTIONALLY retains
    /// the former predicate (`!is_air`, fluids hittable). The new
    /// deliberate fluid diffs are pinned against it in
    /// `raycast_passes_through_fluids_deliberate_diff_from_former_play`
    /// (same deliberate-diff pattern as the starting-voxel-normal and
    /// degenerate-guard tests); normal air-ray agreement above is
    /// unaffected because those worlds contain no fluids.
    fn former_play_raycast(
        world: &VoxelWorld,
        origin: [f64; 3],
        dir: [f64; 3],
        max_dist: f64,
    ) -> Option<(BlockPos, [i32; 3])> {
        let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        if len <= f64::EPSILON || !len.is_finite() {
            return None;
        }
        let d = [dir[0] / len, dir[1] / len, dir[2] / len];
        let mut voxel = [
            origin[0].floor() as i32,
            origin[1].floor() as i32,
            origin[2].floor() as i32,
        ];
        let mut step = [0; 3];
        let mut t_max = [f64::INFINITY; 3];
        let mut t_delta = [f64::INFINITY; 3];
        for i in 0..3 {
            step[i] = if d[i] > 0.0 {
                1
            } else if d[i] < 0.0 {
                -1
            } else {
                0
            };
            if step[i] > 0 {
                t_delta[i] = 1.0 / d[i];
                t_max[i] = (voxel[i] as f64 + 1.0 - origin[i]) / d[i];
            } else if step[i] < 0 {
                t_delta[i] = -1.0 / d[i];
                t_max[i] = (origin[i] - voxel[i] as f64) / -d[i];
            }
        }
        let here = BlockPos::new(voxel[0], voxel[1], voxel[2]);
        if !world.block(here).is_air() {
            return Some((here, [0, 1, 0]));
        }
        loop {
            let axis = if t_max[0] <= t_max[1] && t_max[0] <= t_max[2] {
                0
            } else if t_max[1] <= t_max[2] {
                1
            } else {
                2
            };
            let t = t_max[axis];
            if t > max_dist {
                return None;
            }
            voxel[axis] += step[axis];
            t_max[axis] += t_delta[axis];
            let pos = BlockPos::new(voxel[0], voxel[1], voxel[2]);
            if !world.block(pos).is_air() {
                let mut normal = [0, 0, 0];
                normal[axis] = -step[axis];
                return Some((pos, normal));
            }
        }
    }

    /// Hand-made world whose only solid block is (9, 63, 8).
    fn single_stone_world() -> VoxelWorld {
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        chunk.set(9, 63, 8, STONE).unwrap();
        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(chunk);
        world
    }

    /// Hand-made chunk with every heightmap column set to `raw`,
    /// sky-filled by the (play-parity) fill, in a fresh world.
    fn sky_filled_world(raw_heightmap: u16) -> VoxelWorld {
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        chunk.heightmap = [raw_heightmap; 256];
        fill_sky_light_from_heightmap(&mut chunk);
        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(chunk);
        world
    }

    #[test]
    fn downward_ray_hits_top_stone_with_up_normal() {
        let world = stone_floor_world();
        let hit = raycast(&world, [8.5, 70.0, 8.5], [0.0, -1.0, 0.0], 100.0)
            .expect("ray from above must hit the stone floor");
        assert_eq!(hit.pos, BlockPos::new(8, 63, 8));
        assert_eq!(hit.normal, [0, 1, 0]);
        assert!((hit.dist - 6.0).abs() < 1e-9, "dist {}", hit.dist);
    }

    #[test]
    fn horizontal_ray_hits_side_face() {
        let world = stone_floor_world();
        // From west of the loaded chunk, travelling +x into its side.
        let hit = raycast(&world, [-5.5, 32.5, 8.5], [1.0, 0.0, 0.0], 100.0)
            .expect("ray from the west must hit the chunk side");
        assert_eq!(hit.pos, BlockPos::new(0, 32, 8));
        assert_eq!(hit.normal, [-1, 0, 0]);
        assert!((hit.dist - 5.5).abs() < 1e-9, "dist {}", hit.dist);

        // Unnormalized direction: distance is along the normalized ray.
        let hit = raycast(&world, [-5.5, 32.5, 8.5], [3.0, 0.0, 0.0], 100.0).unwrap();
        assert_eq!(hit.pos, BlockPos::new(0, 32, 8));
        assert!((hit.dist - 5.5).abs() < 1e-9, "dist {}", hit.dist);
    }

    #[test]
    fn ray_into_air_returns_none() {
        let world = stone_floor_world();
        assert_eq!(
            raycast(&world, [8.5, 70.0, 8.5], [0.0, 1.0, 0.0], 20.0),
            None
        );
        assert_eq!(
            raycast(&world, [8.5, 65.5, 8.5], [1.0, 0.0, 0.0], 5.0),
            None
        );
    }

    #[test]
    fn starting_voxel_and_degenerate_inputs() {
        let world = stone_floor_world();
        // Origin inside stone: hit at distance 0 in the starting voxel.
        let hit = raycast(&world, [8.5, 32.5, 8.5], [0.0, -1.0, 0.0], 10.0)
            .expect("origin inside stone must hit the starting voxel");
        assert_eq!(hit.pos, BlockPos::new(8, 32, 8));
        assert_eq!(hit.normal, [0, 1, 0]);
        assert_eq!(hit.dist, 0.0);

        assert_eq!(
            raycast(&world, [8.5, 70.0, 8.5], [0.0, 0.0, 0.0], 10.0),
            None
        );
        assert_eq!(
            raycast(&world, [8.5, 70.0, 8.5], [f64::NAN, 0.0, 0.0], 10.0),
            None
        );
    }

    #[test]
    fn block_access_and_blockworld_impl() {
        let mut world = stone_floor_world();
        assert_eq!(world.block(BlockPos::new(8, 63, 8)), STONE);
        assert_eq!(world.block(BlockPos::new(8, 64, 8)), BlockState::AIR);
        assert_eq!(world.block(BlockPos::new(100, 0, 100)), BlockState::AIR);
        assert_eq!(world.block(BlockPos::new(8, 300, 8)), BlockState::AIR);

        use mc189_sim::player::BlockWorld;
        assert_eq!(BlockWorld::block_at(&world, 8, 63, 8), STONE);
        assert!(BlockWorld::is_solid(&world, 8, 63, 8));
        assert!(!BlockWorld::is_solid(&world, 8, 64, 8));

        world.set_block(BlockPos::new(8, 64, 8), STONE).unwrap();
        assert_eq!(world.block(BlockPos::new(8, 64, 8)), STONE);
        assert_eq!(
            world.set_block(BlockPos::new(100, 64, 100), STONE),
            Err(mc189_world::WorldError::ChunkNotLoaded(ChunkPos::new(6, 6)))
        );
    }

    #[test]
    fn load_chunk_generates_once_and_is_idempotent() {
        let gen = mc189_worldgen::terrain::TerrainGenerator::new(42, false);

        // Already-loaded (hand-made) chunk: load_chunk refuses and the
        // existing blocks are left untouched.
        let mut world = stone_floor_world();
        assert!(world.is_loaded(ChunkPos::new(0, 0)));
        assert!(!world.load_chunk(&gen, ChunkPos::new(0, 0)));
        assert_eq!(world.block(BlockPos::new(0, 0, 0)), STONE);

        // Fresh chunk: first load generates, second is a no-op.
        let mut world = VoxelWorld::new();
        assert!(!world.is_loaded(ChunkPos::new(0, 0)));
        assert!(world.load_chunk(&gen, ChunkPos::new(0, 0)));
        assert!(world.is_loaded(ChunkPos::new(0, 0)));
        assert!(!world.load_chunk(&gen, ChunkPos::new(0, 0)));

        // Sky-light fill: full brightness at the top, block light
        // still zero. Expectations are derived from the generated
        // column itself (not pinned constants): seed-42 terrain
        // premises moved with worldgen fitting (deep water column
        // originally, shallow later, beach land currently), and
        // density fitting will move them again. Hand-derived
        // underwater tables are pinned in the light tests below.
        let height = world.store.height_at(0, 0);
        assert!((1..256).contains(&height), "height {height}");
        assert_eq!(world.store.sky_light(BlockPos::new(0, 255, 0)), 15);
        assert_eq!(world.store.sky_light(BlockPos::new(15, 255, 15)), 15);
        assert_eq!(world.store.block_light(BlockPos::new(0, 255, 0)), 0);
        // Column-derived fill expectation: the seed-42 (0,0) premise
        // moved with terrain fitting (currently a beach-land column:
        // heightmap = top sand + 1, the cell above it air). Derive
        // the expectation from the column itself so either terrain
        // convention keeps this smoke honest: a water heightmap cell
        // attenuates 15 - 2*depth with the floor mirrored (the
        // hand-made pins below cover that path exactly); an air
        // heightmap cell is lit full from the heightmap up.
        let cell = world.store.block(BlockPos::new(0, height as i32, 0));
        if cell == WATER {
            let mut depth: i32 = 0;
            while world
                .store
                .block(BlockPos::new(0, height as i32 + depth, 0))
                == WATER
            {
                depth += 1;
            }
            assert!(
                depth >= 1,
                "water column at seed-42 (0,0) has depth {depth}"
            );
            let expected = 15u8.saturating_sub(2 * depth as u8);
            assert_eq!(
                world.store.sky_light(BlockPos::new(0, height as i32, 0)),
                expected,
                "bottom water cell: 15 - 2*depth (depth={depth})"
            );
            assert_eq!(
                world
                    .store
                    .sky_light(BlockPos::new(0, height as i32 - 1, 0)),
                expected
            );
        } else {
            assert!(
                cell.is_air(),
                "land heightmap cell must be air, got {cell:?}"
            );
            assert_eq!(
                world.store.sky_light(BlockPos::new(0, height as i32, 0)),
                15
            );
        }
    }

    #[test]
    #[ignore = "perf measurement: run explicitly with --ignored --nocapture"]
    fn load_chunk_perf_batch_of_9() {
        let gen = mc189_worldgen::terrain::TerrainGenerator::new(42, false);
        let mut world = VoxelWorld::new();
        let start = std::time::Instant::now();
        let mut n = 0;
        for cz in 0..3 {
            for cx in 0..3 {
                assert!(world.load_chunk(&gen, ChunkPos::new(cx, cz)));
                n += 1;
            }
        }
        let elapsed = start.elapsed();
        println!(
            "load_chunk perf: {n} chunks in {elapsed:?} ({:.2} ms/chunk)",
            elapsed.as_secs_f64() * 1000.0 / n as f64
        );
    }

    #[test]
    fn load_chunk_carves_cave_pockets_below_surface() {
        // Bounded deterministic search: a cell solid in base terrain
        // and air in the loaded chunk, strictly below that column's
        // base top-solid cell, is a carved pocket (decorate adds
        // blocks, structures sit at/above the surface, so neither
        // explains below-surface solid->air flips). Also pins that
        // carve supply chunks are never inserted into the store.
        let mut found: Option<(i64, i32, i32, usize, VoxelWorld, Option<BlockPos>)> = None;
        'search: for seed in [42i64, 1, 7, 12345] {
            let gen = mc189_worldgen::terrain::TerrainGenerator::new(seed, false);
            for (cx, cz) in [(0, 0), (1, 0), (0, 1), (-1, 0), (0, -1), (2, 2), (-2, -1)] {
                let pos = ChunkPos::new(cx, cz);
                let base = gen.generate_chunk(pos);
                let mut world = VoxelWorld::new();
                assert!(world.load_chunk(&gen, pos));
                assert_eq!(world.store.len(), 1, "carve supply must not be inserted");
                let (bx, bz) = (cx * 16, cz * 16);
                let mut carved = 0usize;
                for lz in 0..16u8 {
                    for lx in 0..16u8 {
                        let top = top_solid_y(&base, lx, lz);
                        for y in 1..top {
                            let p = BlockPos::new(bx + i32::from(lx), y, bz + i32::from(lz));
                            if !base.get(lx, y as u16, lz).is_air() && world.block(p).is_air() {
                                carved += 1;
                            }
                        }
                    }
                }
                let mut lava = None;
                'lava: for y in 0..256i32 {
                    for z in 0..16i32 {
                        for x in 0..16i32 {
                            let p = BlockPos::new(bx + x, y, bz + z);
                            if matches!(world.block(p).id().get(), 10 | 11) {
                                lava = Some(p);
                                break 'lava;
                            }
                        }
                    }
                }
                if carved >= 20 {
                    found = Some((seed, cx, cz, carved, world, lava));
                    break 'search;
                }
            }
        }
        let (seed, cx, cz, carved, world, lava) =
            found.expect("a carved chunk in the search window");
        assert!(
            carved >= 20,
            "seed {seed} chunk ({cx},{cz}) carved {carved} below-surface cells"
        );
        if let Some(p) = lava {
            assert_eq!(world.store.block_light(p), 15, "lava pool cell emits 15");
        }
    }

    #[test]
    fn load_chunk_applies_structure_for_grid_candidate() {
        use mc189_worldgen::structures::{
            cell_candidate_chunk, generate_structure_start, structure_at_chunk, StructureKind,
        };
        // Cheap candidate search (no loads until a start is found):
        // one candidate per grid kind per cell, gated by the same
        // chunk-centre biome sample the pipeline uses.
        let mut found: Option<(i64, i32, i32, StructureKind)> = None;
        'search: for seed in [42i64, 1, 7, 12345, 2024, -3369461037977538742] {
            let gen = mc189_worldgen::terrain::TerrainGenerator::new(seed, false);
            for cell in [
                (0, 0),
                (0, -1),
                (-1, 0),
                (1, 0),
                (0, 1),
                (-1, -1),
                (1, 1),
                (-1, 1),
                (1, -1),
                (0, -2),
                (-2, 0),
            ] {
                for kind in [StructureKind::Village, StructureKind::Scattered] {
                    let Some((cand_x, cand_z)) = cell_candidate_chunk(seed, kind, cell.0, cell.1)
                    else {
                        continue;
                    };
                    let kinds = structure_at_chunk(seed, cand_x, cand_z, &|cx, cz| {
                        gen.biome_grid().biome_at(cx * 16 + 8, cz * 16 + 8)
                    });
                    if kinds.contains(&kind) {
                        found = Some((seed, cand_x, cand_z, kind));
                        break 'search;
                    }
                }
            }
        }
        let (seed, cx, cz, kind) =
            found.expect("a village/scattered grid candidate in the search window");
        let gen = mc189_worldgen::terrain::TerrainGenerator::new(seed, false);
        let pos = ChunkPos::new(cx, cz);

        // Expected block list from the same pure inputs the pipeline
        // uses: base-terrain 3x3 surface snapshot + centre biome.
        let centre_base = gen.generate_chunk(pos);
        let mut neighbours: Vec<Chunk> = Vec::new();
        for dz in -1..=1i32 {
            for dx in -1..=1i32 {
                if dx != 0 || dz != 0 {
                    neighbours.push(gen.generate_chunk(ChunkPos::new(cx + dx, cz + dz)));
                }
            }
        }
        let mut supply: [Option<&Chunk>; 9] = [None; 9];
        {
            let mut iter = neighbours.iter();
            for dz in -1..=1i32 {
                for dx in -1..=1i32 {
                    let idx = mc189_worldgen::carve::neighbor_index(dx, dz);
                    if idx != mc189_worldgen::carve::NEIGHBOR_CENTER_INDEX {
                        supply[idx] = iter.next();
                    }
                }
            }
        }
        let surface = SurfaceSnapshot::from_base_3x3(pos, &centre_base, &supply);
        let biome = gen.biome_grid().biome_at(cx * 16 + 8, cz * 16 + 8);
        let generated =
            generate_structure_start(kind, seed, cx, cz, biome, &|x, z| surface.surface_y(x, z))
                .expect("grid candidate must generate");
        let pending_before_unload;
        {
            let mut world = VoxelWorld::new();
            assert!(world.load_chunk(&gen, pos));
            assert_eq!(world.store.len(), 1, "only the target chunk is inserted");
            let (bx, bz) = (cx * 16, cz * 16);
            let mut matches = 0usize;
            for b in &generated.blocks {
                if b.x >= bx
                    && b.x < bx + 16
                    && b.z >= bz
                    && b.z < bz + 16
                    && (0..256).contains(&b.y)
                    && world.block(BlockPos::new(b.x, b.y, b.z)) == b.state
                {
                    matches += 1;
                }
            }
            assert!(
                matches >= 5,
                "kind {kind:?} seed {seed} chunk ({cx},{cz}): {matches} generated blocks present in loaded chunk"
            );
            for chest in &generated.chests {
                if chest.x >= bx && chest.x < bx + 16 && chest.z >= bz && chest.z < bz + 16 {
                    let p = BlockPos::new(chest.x, chest.y, chest.z);
                    assert!(
                        world
                            .pending_structure_loot()
                            .iter()
                            .any(|e| e.pos == p && e.kind == chest.loot),
                        "pending loot recorded for in-chunk chest at {p:?}"
                    );
                }
            }
            pending_before_unload = world.pending_structure_loot().len();
            assert!(world.unload_chunk(pos));
            assert!(
                world
                    .pending_structure_loot()
                    .iter()
                    .all(|e| e.pos.chunk_pos() != pos),
                "unload drops this chunk's pending loot (was {pending_before_unload})"
            );
        }
    }

    #[test]
    fn structure_stage_places_village_blocks_from_golden_candidate() {
        use mc189_worldgen::structures::BIOME_PLAINS;
        // Empirical village start (seed -3369461037977538742, chunk
        // (17,-19)): with a plains biome closure the stage must place
        // the village (well, roads, houses) deterministically.
        let seed = -3369461037977538742i64;
        let pos = ChunkPos::new(17, -19);
        let build = || {
            let mut chunk = flat_chunk_at(pos, BIOME_PLAINS);
            let mut rand = mc189_worldgen::decorate::populate_random(seed, pos.x, pos.z);
            let loot = apply_structure_stage(
                &mut chunk,
                seed,
                &|_, _| BIOME_PLAINS,
                &|_, _| 63,
                &mut rand,
            );
            (chunk, loot)
        };
        let (chunk, loot) = build();
        assert!(loot.is_empty(), "village builder emits no chests");
        let mut path = 0usize;
        let mut cobble = 0usize;
        let mut above_ground = 0usize;
        for y in 0..256u16 {
            for z in 0..16u8 {
                for x in 0..16u8 {
                    let id = chunk.get(x, y, z).id().get();
                    if id == 208 {
                        path += 1; // grass-path roads
                    }
                    if id == 4 {
                        cobble += 1; // well trim
                    }
                    if y >= 66 && !chunk.get(x, y, z).is_air() {
                        above_ground += 1;
                    }
                }
            }
        }
        assert!(path > 0, "village roads (grass path) placed");
        assert!(cobble > 0, "village well trim (cobblestone) placed");
        assert!(above_ground > 0, "village well roof/houses above ground");
        let (again, again_loot) = build();
        assert_eq!(chunk, again, "structure stage is deterministic");
        assert_eq!(loot, again_loot);
    }

    #[test]
    fn structure_stage_desert_temple_rolls_pending_loot() {
        use mc189_worldgen::structures::{
            cell_candidate_chunk, structure_at_chunk, ChestLootKind, StructureKind, BIOME_DESERT,
        };
        let mut found: Option<(i64, i32, i32)> = None;
        'search: for seed in [42i64, 1, 7, 0, 12345, 2024] {
            for cell in [
                (0, 0),
                (0, -1),
                (-1, 0),
                (1, 0),
                (0, 1),
                (-1, -1),
                (1, -1),
                (-1, 1),
                (2, 0),
                (0, 2),
                (-2, -2),
                (3, 1),
            ] {
                if let Some((cx, cz)) =
                    cell_candidate_chunk(seed, StructureKind::Scattered, cell.0, cell.1)
                {
                    if structure_at_chunk(seed, cx, cz, &|_, _| BIOME_DESERT)
                        .contains(&StructureKind::Scattered)
                    {
                        found = Some((seed, cx, cz));
                        break 'search;
                    }
                }
            }
        }
        let (seed, cx, cz) = found.expect("a desert scattered candidate");
        let build = || {
            let mut chunk = flat_chunk_at(ChunkPos::new(cx, cz), BIOME_DESERT);
            let mut rand = mc189_worldgen::decorate::populate_random(seed, cx, cz);
            let loot = apply_structure_stage(
                &mut chunk,
                seed,
                &|_, _| BIOME_DESERT,
                &|_, _| 63,
                &mut rand,
            );
            (chunk, loot)
        };
        let (chunk, loot) = build();
        let mut chests = 0usize;
        for y in 0..256u16 {
            for z in 0..16u8 {
                for x in 0..16u8 {
                    if chunk.get(x, y, z).id().get() == 54 {
                        chests += 1;
                    }
                }
            }
        }
        assert!(chests >= 1, "temple chest blocks placed in chunk");
        assert!(
            !loot.is_empty(),
            "temple chest loot rolled to pending store"
        );
        for e in &loot {
            assert_eq!(e.kind, ChestLootKind::Temple);
            assert_eq!(e.pos.chunk_pos(), ChunkPos::new(cx, cz));
            assert!(e.rolls.len() >= 2, "temple roll count is 2+nextInt(5)");
            assert!(e.rolls.iter().all(|(slot, _)| *slot < 27));
            assert_eq!(
                chunk
                    .get((e.pos.x & 15) as u8, e.pos.y as u16, (e.pos.z & 15) as u8)
                    .id()
                    .get(),
                54,
                "pending loot pos holds a chest block"
            );
        }
        let (again, again_loot) = build();
        assert_eq!(chunk, again, "temple stage is deterministic");
        assert_eq!(loot, again_loot, "loot rolls are deterministic");
    }

    #[test]
    fn torch_lava_and_removal_relight_block_channel() {
        let mut world = lit_flat_world();
        // Torch (emission 14) on the flat surface: self 14, axial
        // neighbours 13, distance-2 cells 12; opaque stone below
        // stores 0; sky channel untouched by the block install.
        world
            .set_block_and_relight(BlockPos::new(8, 64, 8), TORCH)
            .unwrap();
        assert_eq!(bl(&world, 8, 64, 8), 14);
        assert_eq!(bl(&world, 9, 64, 8), 13);
        assert_eq!(bl(&world, 8, 64, 9), 13);
        assert_eq!(bl(&world, 8, 65, 8), 13);
        assert_eq!(bl(&world, 10, 64, 8), 12);
        assert_eq!(bl(&world, 8, 63, 8), 0, "opaque stone stores 0");
        assert_eq!(sky(&world, 8, 64, 8), 15, "sky fill preserved");
        // Removal relights from scratch: no stale torch light.
        world
            .set_block_and_relight(BlockPos::new(8, 64, 8), BlockState::AIR)
            .unwrap();
        assert_eq!(bl(&world, 8, 64, 8), 0);
        assert_eq!(bl(&world, 9, 64, 8), 0);
        assert_eq!(bl(&world, 8, 65, 8), 0);
        // Lava (emission 15): self 15, neighbours 14; removal clears.
        world
            .set_block_and_relight(BlockPos::new(8, 64, 8), LAVA)
            .unwrap();
        assert_eq!(bl(&world, 8, 64, 8), 15);
        assert_eq!(bl(&world, 9, 64, 8), 14);
        assert_eq!(bl(&world, 8, 65, 8), 14);
        world
            .set_block_and_relight(BlockPos::new(8, 64, 8), BlockState::AIR)
            .unwrap();
        assert_eq!(bl(&world, 8, 64, 8), 0);
        assert_eq!(bl(&world, 9, 64, 8), 0);
    }

    /// `load_chunk` wiring: a generated+decorated chunk carries tree
    /// logs/leaves and underground ores. Deterministic bounded search
    /// over (seed, chunk) candidates (centre-biome filtered); the
    /// first match is asserted on directly, so the case is pinned by
    /// the search order, not chosen by hand.
    #[test]
    fn load_chunk_decorates_trees_and_underground_ores() {
        const LOGS: [u8; 3] = [17, 162, 163];
        const LEAVES: [u8; 2] = [18, 161];
        const ORES: [u8; 7] = [16, 15, 14, 73, 56, 21, 129];
        let mut found: Option<(i64, i32, i32, VoxelWorld)> = None;
        'search: for seed in [42i64, 1, 7, 12345, 2024, 555, 999, 31337] {
            let gen = mc189_worldgen::terrain::TerrainGenerator::new(seed, false);
            for cz in -6i32..6 {
                for cx in -6i32..6 {
                    let raw = gen
                        .biome_grid()
                        .biome_at(cx * 16 + 8, cz * 16 + 8)
                        .to_raw_u8();
                    if !matches!(raw, 1 | 4 | 5 | 18 | 21 | 27 | 29 | 32 | 35) {
                        continue;
                    }
                    let mut world = VoxelWorld::new();
                    assert!(world.load_chunk(&gen, ChunkPos::new(cx, cz)));
                    let (bx, bz) = (cx * 16, cz * 16);
                    let count = |world: &VoxelWorld, ids: &[u8], y_max: i32| {
                        let mut n = 0usize;
                        for y in 0..y_max {
                            for z in 0..16 {
                                for x in 0..16 {
                                    if ids.contains(
                                        &world.block(BlockPos::new(bx + x, y, bz + z)).id().get(),
                                    ) {
                                        n += 1;
                                    }
                                }
                            }
                        }
                        n
                    };
                    if count(&world, &LOGS, 256) > 0 && count(&world, &LEAVES, 256) > 0 {
                        found = Some((seed, cx, cz, world));
                        break 'search;
                    }
                }
            }
        }
        let (seed, cx, cz, mut world) = found.expect("a tree-bearing chunk in the search window");
        let (bx, bz) = (cx * 16, cz * 16);
        let count = |world: &VoxelWorld, ids: &[u8], y_max: i32| {
            let mut n = 0usize;
            for y in 0..y_max {
                for z in 0..16 {
                    for x in 0..16 {
                        if ids.contains(&world.block(BlockPos::new(bx + x, y, bz + z)).id().get()) {
                            n += 1;
                        }
                    }
                }
            }
            n
        };
        assert!(
            count(&world, &LOGS, 256) > 0,
            "seed {seed} chunk ({cx},{cz}) logs"
        );
        assert!(
            count(&world, &LEAVES, 256) > 0,
            "seed {seed} chunk ({cx},{cz}) leaves"
        );
        assert!(
            count(&world, &ORES, 64) > 0,
            "seed {seed} chunk ({cx},{cz}) must carry underground ores (y<64)"
        );
        // Idempotence with decoration live: second load is a no-op and
        // the tree blocks are untouched.
        let gen = mc189_worldgen::terrain::TerrainGenerator::new(seed, false);
        assert!(!world.load_chunk(&gen, ChunkPos::new(cx, cz)));
        assert!(count(&world, &LOGS, 256) > 0);
    }

    #[test]
    fn raycast_matches_former_play_on_normal_air_rays() {
        // Dedupe parity trap b, normal cases: eye-in-air rays
        // with finite origin/dir/max_dist must agree EXACTLY with the
        // former play raycast (pos + face normal). Any diff here is a
        // parity break (STOP + report).
        let world = stone_floor_world();
        let cases = [
            // Downward onto the floor top.
            (
                [8.5, 70.0, 8.5],
                [0.0, -1.0, 0.0],
                100.0,
                Some((BlockPos::new(8, 63, 8), [0, 1, 0])),
            ),
            // Level +x into the chunk side.
            (
                [-5.5, 32.5, 8.5],
                [1.0, 0.0, 0.0],
                100.0,
                Some((BlockPos::new(0, 32, 8), [-1, 0, 0])),
            ),
            // Level -x into the chunk side.
            (
                [20.5, 32.5, 8.5],
                [-1.0, 0.0, 0.0],
                100.0,
                Some((BlockPos::new(15, 32, 8), [1, 0, 0])),
            ),
            // Level +z into the chunk side.
            (
                [8.5, 32.5, -5.5],
                [0.0, 0.0, 1.0],
                100.0,
                Some((BlockPos::new(8, 32, 0), [0, 0, -1])),
            ),
            // Level -z into the chunk side.
            (
                [8.5, 32.5, 20.5],
                [0.0, 0.0, -1.0],
                100.0,
                Some((BlockPos::new(8, 32, 15), [0, 0, 1])),
            ),
            // Diagonal down-east onto the floor top (x=11.5 at the
            // y=64 boundary, so the top face of voxel (11, 63, 8)).
            (
                [8.5, 70.0, 8.5],
                [1.0, -2.0, 0.0],
                100.0,
                Some((BlockPos::new(11, 63, 8), [0, 1, 0])),
            ),
            // Up into air: no hit.
            ([8.5, 70.0, 8.5], [0.0, 1.0, 0.0], 100.0, None),
            // Downward but max_dist short of the face.
            ([8.5, 70.0, 8.5], [0.0, -1.0, 0.0], 5.0, None),
            // max_dist exactly at the face distance (6.0): hit in both.
            (
                [8.5, 70.0, 8.5],
                [0.0, -1.0, 0.0],
                6.0,
                Some((BlockPos::new(8, 63, 8), [0, 1, 0])),
            ),
            // Zero direction: None in both.
            ([8.5, 70.0, 8.5], [0.0, 0.0, 0.0], 100.0, None),
            // NaN direction component: None in both.
            ([8.5, 70.0, 8.5], [f64::NAN, -1.0, 0.0], 100.0, None),
        ];
        for (origin, dir, max_dist, expected) in cases {
            assert_eq!(
                former_play_raycast(&world, origin, dir, max_dist),
                expected,
                "oracle origin={origin:?} dir={dir:?} max={max_dist}"
            );
            let got = raycast(&world, origin, dir, max_dist).map(|h| (h.pos, h.normal));
            assert_eq!(
                got, expected,
                "voxel origin={origin:?} dir={dir:?} max={max_dist}"
            );
        }
    }

    #[test]
    fn raycast_tie_uses_lowest_axis_like_former_play() {
        // Perfect 45-degree ray: tMax ties between x and y at the
        // corner. Both algorithms pick the lowest axis (x) first, so
        // the stone at (9, 63, 8) is entered via its TOP face
        // (normal [0,1,0] after the y-step at the same t). A y-first
        // tie-break would report normal [-1,0,0] instead.
        let world = single_stone_world();
        let origin = [8.5, 64.5, 8.5];
        let dir = [1.0, -1.0, 0.0];
        let expected = (BlockPos::new(9, 63, 8), [0, 1, 0]);
        assert_eq!(
            former_play_raycast(&world, origin, dir, 10.0),
            Some(expected)
        );
        let hit = raycast(&world, origin, dir, 10.0).expect("tie ray must hit");
        assert_eq!((hit.pos, hit.normal), expected);
        assert!((hit.dist - 0.5f64.sqrt()).abs() < 1e-9, "dist {}", hit.dist);
    }

    #[test]
    fn raycast_start_inside_normal_is_deliberate_diff_from_former_play() {
        // Parity trap b, the ONE allowed normal-case diff — adopting `voxel::raycast`
        // wholesale: starting-voxel normal.
        // Former play always reported [0,1,0]; voxel reports the
        // dominant-axis component of dir, negated. Pinned here as a
        // DELIBERATE difference; only gameplay-adjacent case is a
        // downward ray from inside a block, where both coincide.
        let world = stone_floor_world();
        let origin = [8.5, 32.5, 8.5]; // inside stone
        let pos = BlockPos::new(8, 32, 8);

        // Downward dominant: coincide at [0,1,0].
        let dir = [0.0, -1.0, 0.0];
        assert_eq!(
            former_play_raycast(&world, origin, dir, 10.0),
            Some((pos, [0, 1, 0]))
        );
        let hit = raycast(&world, origin, dir, 10.0).unwrap();
        assert_eq!((hit.pos, hit.normal, hit.dist), (pos, [0, 1, 0], 0.0));

        for (dir, voxel_normal) in [
            ([1.0, 0.0, 0.0], [-1, 0, 0]),
            ([-1.0, 0.0, 0.0], [1, 0, 0]),
            ([0.0, 0.0, 1.0], [0, 0, -1]),
            ([0.25, 1.0, 0.1], [0, -1, 0]),
        ] {
            // Former play: fixed up, whatever the direction.
            assert_eq!(
                former_play_raycast(&world, origin, dir, 10.0),
                Some((pos, [0, 1, 0])),
                "oracle dir={dir:?}"
            );
            // Voxel (kept, deliberate): dominant axis negated.
            let hit = raycast(&world, origin, dir, 10.0).unwrap();
            assert_eq!(
                (hit.pos, hit.normal, hit.dist),
                (pos, voxel_normal, 0.0),
                "dir={dir:?}"
            );
        }
    }

    #[test]
    fn raycast_degenerate_guards_are_deliberate_diffs_from_former_play() {
        // Parity trap b, finiteness/normalization guards (the other
        // allowed diff class): voxel rejects or rescales
        // inputs the former play code mishandled. Each diff below is
        // pinned DELIBERATE against the oracle; gameplay rays (eye in
        // air, finite unit-ish look dir, REACH=6) never reach these.
        let world = stone_floor_world();

        // Huge finite dir: former len overflows to inf -> None.
        // Voxel max-abs scaling normalizes safely and hits the floor.
        let origin = [8.5, 70.0, 8.5];
        let huge = [1e308, -1e308, 0.0];
        assert_eq!(former_play_raycast(&world, origin, huge, 100.0), None);
        let hit = raycast(&world, origin, huge, 100.0).expect("huge dir must hit");
        assert_eq!((hit.pos, hit.normal), (BlockPos::new(14, 63, 8), [0, 1, 0]));
        assert!(
            (hit.dist - 6.0 * 2.0f64.sqrt()).abs() < 1e-9,
            "dist {}",
            hit.dist
        );

        // Tiny dir: former rejects len <= EPSILON; voxel scaling
        // normalizes any non-zero finite dir and hits.
        let west = [-5.5, 32.5, 8.5];
        let tiny = [1e-20, 0.0, 0.0];
        assert_eq!(former_play_raycast(&world, west, tiny, 100.0), None);
        let hit = raycast(&world, west, tiny, 100.0).expect("tiny dir must hit");
        assert_eq!((hit.pos, hit.normal), (BlockPos::new(0, 32, 8), [-1, 0, 0]));

        // NaN origin: voxel None. Former play cast floor(NaN) to 0
        // and spuriously hit column x=0.
        let nan_origin = [f64::NAN, 70.0, 8.5];
        let down = [0.0, -1.0, 0.0];
        assert_eq!(
            former_play_raycast(&world, nan_origin, down, 100.0),
            Some((BlockPos::new(0, 63, 8), [0, 1, 0]))
        );
        assert_eq!(raycast(&world, nan_origin, down, 100.0), None);

        // Non-finite max_dist: voxel None. Former play compared
        // `t > max_dist` (false for NaN, false forever for inf) and
        // hit the floor.
        let floor_hit = Some((BlockPos::new(8, 63, 8), [0, 1, 0]));
        assert_eq!(
            former_play_raycast(&world, origin, down, f64::NAN),
            floor_hit
        );
        assert_eq!(raycast(&world, origin, down, f64::NAN), None);
        assert_eq!(
            former_play_raycast(&world, origin, down, f64::INFINITY),
            floor_hit
        );
        assert_eq!(raycast(&world, origin, down, f64::INFINITY), None);

        // Negative max_dist with origin inside stone: voxel guard
        // fires before the starting-voxel check (None); former play
        // returned the starting hit without ever checking max_dist.
        let inside = [8.5, 32.5, 8.5];
        assert_eq!(
            former_play_raycast(&world, inside, down, -1.0),
            Some((BlockPos::new(8, 32, 8), [0, 1, 0]))
        );
        assert_eq!(raycast(&world, inside, down, -1.0), None);
    }

    /// Stone y<60 (top y=59), `fluid` y60..=62 (3 cells) in every
    /// column, heightmap 60. Fluid-targeting test world.
    fn fluid_over_stone_world(fluid: BlockState) -> VoxelWorld {
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        for z in 0..16u8 {
            for x in 0..16u8 {
                for y in 0..60u16 {
                    chunk.set(x, y, z, STONE).unwrap();
                }
                for y in 60..63u16 {
                    chunk.set(x, y, z, fluid).unwrap();
                }
                chunk.heightmap[(z as usize) * 16 + x as usize] = 60;
            }
        }
        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(chunk);
        world
    }

    #[test]
    fn raycast_passes_through_fluids_deliberate_diff_from_former_play() {
        // Fluid-targeting fix ("able to break the water by
        // hand"): liquids are pass-through, so a downward ray crosses
        // all 3 fluid cells and hits the stone top (y=59, its top face
        // at y=60, dist 70-60=10). The former-play oracle (old
        // `!is_air` predicate) stops on the top fluid cell (8,62,8) —
        // pinned here as a DELIBERATE diff, same pattern as the
        // starting-voxel-normal test. Water 9, flowing water 8, lava
        // 10 and flowing lava 11 all pass through.
        for fluid in [
            WATER,
            BlockState::new(BlockId(8), 0),
            LAVA,
            BlockState::new(BlockId(11), 0),
        ] {
            let world = fluid_over_stone_world(fluid);
            let origin = [8.5, 70.0, 8.5];
            let down = [0.0, -1.0, 0.0];
            assert_eq!(
                former_play_raycast(&world, origin, down, 100.0),
                Some((BlockPos::new(8, 62, 8), [0, 1, 0])),
                "oracle fluid id={}",
                fluid.id().get()
            );
            let hit = raycast(&world, origin, down, 100.0)
                .expect("ray through fluid must reach the stone below");
            assert_eq!(
                hit.pos,
                BlockPos::new(8, 59, 8),
                "fluid id={}",
                fluid.id().get()
            );
            assert_eq!(hit.normal, [0, 1, 0]);
            assert!((hit.dist - 10.0).abs() < 1e-9, "dist {}", hit.dist);
        }
    }

    #[test]
    fn raycast_starting_inside_fluid_hits_bottom_deliberate_diff() {
        // Eye underwater (inside water y=61): the starting voxel is a
        // liquid, so it is NOT a hit at dist 0; the ray continues to
        // the stone top (face at y=60, dist 61.5-60=1.5). Former play
        // returned the starting water cell immediately.
        let world = fluid_over_stone_world(WATER);
        let origin = [8.5, 61.5, 8.5];
        let down = [0.0, -1.0, 0.0];
        assert_eq!(
            former_play_raycast(&world, origin, down, 100.0),
            Some((BlockPos::new(8, 61, 8), [0, 1, 0]))
        );
        let hit = raycast(&world, origin, down, 100.0)
            .expect("ray from inside water must hit the bottom");
        assert_eq!(hit.pos, BlockPos::new(8, 59, 8));
        assert_eq!(hit.normal, [0, 1, 0]);
        assert!((hit.dist - 1.5).abs() < 1e-9, "dist {}", hit.dist);

        // Max-dist that ends inside the fluid column: no hit (the
        // stone face is at dist 10 > 8), where former play hit water.
        assert_eq!(raycast(&world, [8.5, 70.0, 8.5], down, 8.0), None);
    }

    #[test]
    fn raycast_fluid_row_and_fluid_only_column() {
        // Horizontal: a water row at y=61 with a stone wall at x=12.
        // From inside the row the ray passes the water cells and hits
        // the wall's west face (dist 12-5.5=6.5); former play stopped
        // on the starting water cell (5,61,8).
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        for x in 0..12u8 {
            chunk.set(x, 61, 8, WATER).unwrap();
        }
        chunk.set(12, 61, 8, STONE).unwrap();
        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(chunk);
        let origin = [5.5, 61.5, 8.5];
        let east = [1.0, 0.0, 0.0];
        // Former play: the origin voxel (5,61,8) is itself water, so
        // the old starting-voxel check fires immediately (fixed up
        // normal) and never steps east at all.
        assert_eq!(
            former_play_raycast(&world, origin, east, 20.0),
            Some((BlockPos::new(5, 61, 8), [0, 1, 0]))
        );
        let hit = raycast(&world, origin, east, 20.0)
            .expect("ray through water row must hit the stone wall");
        assert_eq!(hit.pos, BlockPos::new(12, 61, 8));
        assert_eq!(hit.normal, [-1, 0, 0]);
        assert!((hit.dist - 6.5).abs() < 1e-9, "dist {}", hit.dist);

        // Fluid-only column (no solid below within reach): passes
        // through every water cell and returns None; former play hit
        // the top water cell.
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        for y in 60..63u16 {
            chunk.set(8, y, 8, WATER).unwrap();
        }
        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(chunk);
        let origin = [8.5, 70.0, 8.5];
        let down = [0.0, -1.0, 0.0];
        assert_eq!(
            former_play_raycast(&world, origin, down, 100.0),
            Some((BlockPos::new(8, 62, 8), [0, 1, 0]))
        );
        assert_eq!(raycast(&world, origin, down, 100.0), None);
    }

    #[test]
    fn swim_liquid_detection_unaffected_by_raycast_predicate() {
        // Swim uses the sim `BlockWorld::is_liquid` path (default:
        // ids 8..=11), NOT the raycast predicate — verify it still
        // reports fluids as liquid (and stone/air as not), so the
        // targeting fix cannot break swimming.
        use mc189_sim::player::BlockWorld;
        let world = fluid_over_stone_world(WATER);
        assert!(BlockWorld::is_liquid(&world, 8, 61, 8));
        assert!(!BlockWorld::is_liquid(&world, 8, 59, 8));
        assert!(!BlockWorld::is_liquid(&world, 8, 64, 8));
        let lava_world = fluid_over_stone_world(LAVA);
        assert!(BlockWorld::is_liquid(&lava_world, 8, 61, 8));
    }

    #[test]
    fn sky_fill_matches_former_play_light_chunk_semantics() {
        // Dedupe parity trap a: voxel fill aligned
        // to former play semantics `start = raw.min(256)`, lying
        // exactly where the dedupe decision says. Raw 0 now lights
        // 0..256 (the former voxel 63-fallback expectation is GONE:
        // sky at y=0 is 15, pinned below); raw 1..=256 unchanged.
        // Generated chunks never store raw 0, so real terrain is
        // unaffected; only hand-made/synthetic chunks differ.
        let world = sky_filled_world(0);
        assert_eq!(world.store.sky_light(BlockPos::new(0, 0, 0)), 15);
        assert_eq!(world.store.sky_light(BlockPos::new(8, 0, 8)), 15);
        assert_eq!(world.store.sky_light(BlockPos::new(15, 255, 15)), 15);
        assert_eq!(world.store.block_light(BlockPos::new(0, 0, 0)), 0);

        let world = sky_filled_world(64);
        assert_eq!(world.store.sky_light(BlockPos::new(0, 63, 0)), 0);
        assert_eq!(world.store.sky_light(BlockPos::new(0, 64, 0)), 15);
        assert_eq!(world.store.sky_light(BlockPos::new(15, 255, 15)), 15);

        let world = sky_filled_world(1);
        assert_eq!(world.store.sky_light(BlockPos::new(0, 0, 0)), 0);
        assert_eq!(world.store.sky_light(BlockPos::new(0, 1, 0)), 15);

        // Above 256 both semantics agree on an empty fill
        // (play: clamp(h,0,256)..256; voxel: raw.min(256)..256).
        for raw in [256u16, 300] {
            let world = sky_filled_world(raw);
            assert_eq!(
                world.store.sky_light(BlockPos::new(0, 255, 0)),
                0,
                "raw {raw}"
            );
            assert_eq!(
                world.store.sky_light(BlockPos::new(0, 0, 0)),
                0,
                "raw {raw}"
            );
        }
    }

    // --- Sky-light recompute on edit ---------------
    //
    // Hand-computed expectations for the model documented on
    // `recompute_sky_light`: direct-sun columns keep 15 down through
    // transparent cells; lateral steps cost 1 (+ opacity penalty);
    // opaque cells store 0; water (SKY_FILTER) costs 2 per step total.

    const GLASS: BlockState = BlockState::new(BlockId(20), 0);
    const WATER: BlockState = BlockState::new(BlockId(9), 0);
    const LAVA: BlockState = BlockState::new(BlockId(10), 0);
    const TORCH: BlockState = BlockState::new(BlockId(50), 0);
    const GRAVEL: BlockState = BlockState::new(BlockId(13), 0);

    /// Flat chunk (stone y < 64, heightmap 64) with the load-time
    /// sky fill applied, exactly as `load_chunk` leaves a generated
    /// chunk of this shape.
    fn lit_flat_chunk(pos: ChunkPos) -> Chunk {
        let mut chunk = Chunk::new(pos);
        for z in 0..16u8 {
            for x in 0..16u8 {
                for y in 0..64u16 {
                    chunk.set(x, y, z, STONE).unwrap();
                }
                chunk.heightmap[(z as usize) * 16 + x as usize] = 64;
            }
        }
        fill_sky_light_from_heightmap(&mut chunk);
        chunk
    }

    fn lit_flat_world() -> VoxelWorld {
        let mut world = VoxelWorld::new();
        let _ = world
            .store
            .insert_chunk(lit_flat_chunk(ChunkPos::new(0, 0)));
        world
    }

    fn sky(world: &VoxelWorld, x: i32, y: i32, z: i32) -> u8 {
        world.store.sky_light(BlockPos::new(x, y, z))
    }

    fn bl(world: &VoxelWorld, x: i32, y: i32, z: i32) -> u8 {
        world.store.block_light(BlockPos::new(x, y, z))
    }

    /// Flat stone chunk (stone y<64, heightmap 64) at `pos` with every
    /// column biome set to `biome`, for direct structure-stage tests.
    fn flat_chunk_at(pos: ChunkPos, biome: BiomeId) -> Chunk {
        let mut chunk = Chunk::new(pos);
        for z in 0..16u8 {
            for x in 0..16u8 {
                for y in 0..64u16 {
                    chunk.set(x, y, z, STONE).unwrap();
                }
                chunk.heightmap[(z as usize) * 16 + x as usize] = 64;
                chunk.set_biome(x, z, biome);
            }
        }
        chunk
    }

    #[test]
    fn digging_hole_relight_lights_shaft_and_attenuates_tunnel() {
        let mut world = lit_flat_world();
        // Generation-time fill only: below the heightmap is 0, above 15.
        assert_eq!(sky(&world, 8, 64, 8), 15);
        assert_eq!(sky(&world, 8, 63, 8), 0);

        // Open a 2-deep shaft at (8, *, 8) plus an enclosed side tunnel
        // at y=62 heading +x ((9,63,8) above the tunnel stays stone).
        // Plain `set_block` is the old edit path: no relight.
        for pos in [
            BlockPos::new(8, 63, 8),
            BlockPos::new(8, 62, 8),
            BlockPos::new(9, 62, 8),
            BlockPos::new(10, 62, 8),
            BlockPos::new(11, 62, 8),
        ] {
            world.set_block(pos, BlockState::AIR).unwrap();
        }
        // The bug, reproduced: dug cells keep generation-time light 0
        // even though the stored heightmap (still 64) is never consulted.
        assert_eq!(sky(&world, 8, 63, 8), 0);
        assert_eq!(sky(&world, 8, 62, 8), 0);
        assert_eq!(sky(&world, 11, 62, 8), 0);

        world.recompute_sky_light(ChunkPos::new(0, 0));

        // Directly under the opening: the sun column loses nothing
        // passing straight down through air.
        assert_eq!(sky(&world, 8, 64, 8), 15);
        assert_eq!(sky(&world, 8, 63, 8), 15);
        assert_eq!(sky(&world, 8, 62, 8), 15);
        // Enclosed tunnel: -1 per lateral step from the shaft.
        assert_eq!(sky(&world, 9, 62, 8), 14);
        assert_eq!(sky(&world, 10, 62, 8), 13);
        assert_eq!(sky(&world, 11, 62, 8), 12);
        // Stored-solid semantics: opaque cells store 0 (light does not
        // propagate through them; the mesher substitutes 0 samples).
        assert_eq!(sky(&world, 9, 63, 8), 0);
        assert_eq!(sky(&world, 8, 61, 8), 0);
        // Untouched regions keep their values; block light untouched.
        assert_eq!(sky(&world, 0, 255, 0), 15);
        assert_eq!(sky(&world, 0, 0, 0), 0);
        assert_eq!(world.store.block_light(BlockPos::new(8, 62, 8)), 0);
    }

    #[test]
    fn filling_hole_back_restores_darkness() {
        let mut world = lit_flat_world();
        // Dig two deep via the combined API: lit immediately.
        world
            .set_block_and_relight(BlockPos::new(8, 63, 8), BlockState::AIR)
            .unwrap();
        assert_eq!(sky(&world, 8, 63, 8), 15);
        world
            .set_block_and_relight(BlockPos::new(8, 62, 8), BlockState::AIR)
            .unwrap();
        assert_eq!(sky(&world, 8, 62, 8), 15);

        // Fill the bottom back: the stone cell stores 0 (opaque
        // semantics) while the air cell above it stays sun-lit.
        world
            .set_block_and_relight(BlockPos::new(8, 62, 8), STONE)
            .unwrap();
        assert_eq!(sky(&world, 8, 62, 8), 0);
        assert_eq!(sky(&world, 8, 63, 8), 15);

        // Fill to the surface: interior dark again, surface above lit.
        world
            .set_block_and_relight(BlockPos::new(8, 63, 8), STONE)
            .unwrap();
        assert_eq!(sky(&world, 8, 63, 8), 0);
        assert_eq!(sky(&world, 8, 64, 8), 15);
    }

    #[test]
    fn covering_hole_darkens_cavity_glass_cover_does_not() {
        let mut world = lit_flat_world();
        world
            .set_block_and_relight(BlockPos::new(8, 63, 8), BlockState::AIR)
            .unwrap();
        world
            .set_block_and_relight(BlockPos::new(8, 62, 8), BlockState::AIR)
            .unwrap();
        assert_eq!(sky(&world, 8, 62, 8), 15);

        // Opaque cover one block above the surface seals the cavity:
        // every neighbour of the cavity cells is opaque (cost saturates
        // to 0), so both cells drop to exactly 0.
        world
            .set_block_and_relight(BlockPos::new(8, 64, 8), STONE)
            .unwrap();
        assert_eq!(sky(&world, 8, 64, 8), 0);
        assert_eq!(sky(&world, 8, 63, 8), 0);
        assert_eq!(sky(&world, 8, 62, 8), 0);

        // A glass cover is transparent: the sun column passes at 15.
        world
            .set_block_and_relight(BlockPos::new(8, 64, 8), GLASS)
            .unwrap();
        assert_eq!(sky(&world, 8, 64, 8), 15);
        assert_eq!(sky(&world, 8, 63, 8), 15);
        assert_eq!(sky(&world, 8, 62, 8), 15);
    }

    #[test]
    fn sky_through_water_costs_two_per_layer() {
        let mut world = lit_flat_world();
        world
            .set_block_and_relight(BlockPos::new(8, 63, 8), BlockState::AIR)
            .unwrap();
        world
            .set_block_and_relight(BlockPos::new(8, 62, 8), BlockState::AIR)
            .unwrap();
        assert_eq!(sky(&world, 8, 62, 8), 15);

        // Water cover: entering the water layer costs 1 (step) + 1
        // (SKY_FILTER penalty) = 2, in the column and laterally alike;
        // the reduced level then shines straight down the air shaft.
        world
            .set_block_and_relight(BlockPos::new(8, 64, 8), WATER)
            .unwrap();
        assert_eq!(sky(&world, 8, 64, 8), 13);
        assert_eq!(sky(&world, 8, 63, 8), 13);
        assert_eq!(sky(&world, 8, 62, 8), 13);
    }

    /// Hand-made underwater chunk: stone y<59, gravel top at y=59,
    /// `water_depth` water cells at y=60..60+depth in every column,
    /// heightmap 60 (top-solid + 1). Underwater-light tests.
    fn underwater_chunk(water_depth: u16) -> Chunk {
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        for z in 0..16u8 {
            for x in 0..16u8 {
                for y in 0..59u16 {
                    chunk.set(x, y, z, STONE).unwrap();
                }
                chunk.set(x, 59, z, GRAVEL).unwrap();
                for y in 60..60 + water_depth {
                    chunk.set(x, y, z, WATER).unwrap();
                }
                chunk.heightmap[(z as usize) * 16 + x as usize] = 60;
            }
        }
        chunk
    }

    #[test]
    fn load_fill_underwater_column_attenuates_and_mirrors_floor() {
        // Model (cost 2 entering each water cell, straight down):
        // air 15; surface water (top, y=64) 13; then 11/9/7; bottom
        // water (y=60) 5; gravel floor top cell (y=59) mirrors the
        // bottom water cell: 15 - 2*5 = 5; stone below stays 0.
        let mut chunk = underwater_chunk(5);
        fill_sky_light_from_heightmap(&mut chunk);
        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(chunk);
        for (y, want) in [
            (255, 15),
            (65, 15),
            (64, 13),
            (63, 11),
            (62, 9),
            (61, 7),
            (60, 5),
            (59, 5),
            (58, 0),
        ] {
            assert_eq!(sky(&world, 8, y, 8), want, "fill y={y}");
        }
    }

    #[test]
    fn recompute_mirrors_load_fill_underwater_column() {
        // Seam coherence, the actual glitch: a freshly loaded
        // underwater column must keep the SAME stored light after a
        // relight (any edit in the chunk) instead of dropping from
        // flat 15 to the flood's attenuated values. Same table as
        // the fill test, through the flood + floor-mirror post-pass.
        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(underwater_chunk(5));
        world.recompute_sky_light(ChunkPos::new(0, 0));
        for (y, want) in [
            (255, 15),
            (65, 15),
            (64, 13),
            (63, 11),
            (62, 9),
            (61, 7),
            (60, 5),
            (59, 5),
            (58, 0),
        ] {
            assert_eq!(sky(&world, 8, y, 8), want, "recompute y={y}");
        }
    }

    #[test]
    fn underwater_light_saturates_at_zero_for_deep_water() {
        // Depth 10: bottom water saturates at 15-2*10 -> 0 (no
        // underflow), and the floor cell mirrors 0. Both paths.
        let mut chunk = underwater_chunk(10);
        fill_sky_light_from_heightmap(&mut chunk);
        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(chunk);
        assert_eq!(sky(&world, 8, 69, 8), 13); // surface water
        assert_eq!(sky(&world, 8, 60, 8), 0); // bottom water
        assert_eq!(sky(&world, 8, 59, 8), 0); // floor mirror

        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(underwater_chunk(10));
        world.recompute_sky_light(ChunkPos::new(0, 0));
        assert_eq!(sky(&world, 8, 60, 8), 0);
        assert_eq!(sky(&world, 8, 59, 8), 0);
    }

    #[test]
    fn dry_column_unchanged_by_underwater_fix() {
        // No water at the heightmap: fill keeps 15 at/above and 0 in
        // the top solid cell; the recompute floor mirror must NOT
        // fire (cell above the top solid is air, not water).
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        for z in 0..16u8 {
            for x in 0..16u8 {
                for y in 0..60u16 {
                    chunk.set(x, y, z, STONE).unwrap();
                }
                chunk.heightmap[(z as usize) * 16 + x as usize] = 60;
            }
        }
        fill_sky_light_from_heightmap(&mut chunk);
        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(chunk);
        assert_eq!(sky(&world, 8, 60, 8), 15);
        assert_eq!(sky(&world, 8, 59, 8), 0);
        world.recompute_sky_light(ChunkPos::new(0, 0));
        assert_eq!(sky(&world, 8, 60, 8), 15);
        assert_eq!(sky(&world, 8, 59, 8), 0);
    }

    #[test]
    fn digging_underwater_floor_relights_through_water() {
        // LIGHTFIX path through water: removing the gravel floor
        // cell at (8,59,8) under 5 water opens the column; the air
        // cell inherits the bottom water level (5, straight down
        // through transparent air) and the stone below stays dark.
        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(underwater_chunk(5));
        world.recompute_sky_light(ChunkPos::new(0, 0));
        assert_eq!(sky(&world, 8, 59, 8), 5);
        world
            .set_block_and_relight(BlockPos::new(8, 59, 8), BlockState::AIR)
            .unwrap();
        assert_eq!(sky(&world, 8, 60, 8), 5);
        assert_eq!(sky(&world, 8, 59, 8), 5);
        assert_eq!(sky(&world, 8, 58, 8), 0);
    }

    #[test]
    fn recompute_seeds_from_neighbour_border_stored_light() {
        let mut world = VoxelWorld::new();
        let _ = world
            .store
            .insert_chunk(lit_flat_chunk(ChunkPos::new(0, 0)));
        let _ = world
            .store
            .insert_chunk(lit_flat_chunk(ChunkPos::new(1, 0)));

        // Shaft bottom in chunk (0,0) at its east edge, tunnel running
        // east into chunk (1,0) at y=62 (stone at y=63 above it keeps
        // the tunnel column-dark inside chunk (1,0)).
        for pos in [
            BlockPos::new(15, 63, 8),
            BlockPos::new(15, 62, 8),
            BlockPos::new(16, 62, 8),
            BlockPos::new(17, 62, 8),
            BlockPos::new(18, 62, 8),
        ] {
            world.set_block(pos, BlockState::AIR).unwrap();
        }

        // Relighting chunk (0,0) does not rewrite chunk (1,0).
        world.recompute_sky_light(ChunkPos::new(0, 0));
        assert_eq!(sky(&world, 15, 62, 8), 15);
        assert_eq!(sky(&world, 16, 62, 8), 0);

        // Relighting chunk (1,0) alone seeds its west border from the
        // shaft cell's stored 15: 14 at the border cell, -1 per step on.
        world.recompute_sky_light(ChunkPos::new(1, 0));
        assert_eq!(sky(&world, 16, 62, 8), 14);
        assert_eq!(sky(&world, 17, 62, 8), 13);
        assert_eq!(sky(&world, 18, 62, 8), 12);
        assert_eq!(sky(&world, 16, 63, 8), 0);
    }

    #[test]
    fn recompute_skips_unloaded_chunks() {
        let mut world = lit_flat_world();
        world.recompute_sky_light(ChunkPos::new(9, 9));
        assert!(!world.is_loaded(ChunkPos::new(9, 9)));
        assert_eq!(sky(&world, 8, 64, 8), 15);
    }

    // --- fluid cache + unload -------------------

    const FLOWING_WATER: BlockState = BlockState::new(BlockId(8), 8);
    const FLOWING_LAVA: BlockState = BlockState::new(BlockId(11), 3);

    /// Hand-made chunk: stone floor, one cell of each fluid id
    /// (8 falling water, 9 still water, 10 still lava, 11 flowing
    /// lava) at distinct columns, heightmap 64.
    fn fluid_test_world() -> VoxelWorld {
        let mut chunk = Chunk::new(ChunkPos::new(0, 0));
        for z in 0..16u8 {
            for x in 0..16u8 {
                for y in 0..64u16 {
                    chunk.set(x, y, z, STONE).unwrap();
                }
                chunk.heightmap[(z as usize) * 16 + x as usize] = 64;
            }
        }
        chunk.set(1, 64, 1, FLOWING_WATER).unwrap();
        chunk.set(2, 64, 2, WATER).unwrap();
        chunk.set(3, 64, 3, LAVA).unwrap();
        chunk.set(4, 64, 4, FLOWING_LAVA).unwrap();
        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(chunk);
        world
    }

    #[test]
    fn fluid_cells_scans_fluid_ids_only() {
        let mut world = fluid_test_world();
        let cells: Vec<(i32, i32, i32)> = world.fluid_cells().to_vec();
        // Exactly the four fluid cells (y-asc scan order puts them in
        // x order here since all share y=64 and x==z per column).
        assert_eq!(cells, vec![(1, 64, 1), (2, 64, 2), (3, 64, 3), (4, 64, 4)]);
        // Clean cache: a second call returns the same snapshot
        // without rebuilding (identical contents).
        assert_eq!(world.fluid_cells(), cells.as_slice());
    }

    #[test]
    fn fluid_cells_rebuild_after_set_block_and_relight_edits() {
        let mut world = fluid_test_world();
        assert_eq!(world.fluid_cells().len(), 4);
        // Placing water via the plain edit path marks dirty.
        world.set_block(BlockPos::new(5, 64, 5), WATER).unwrap();
        assert!(world.fluid_cells().contains(&(5, 64, 5)));
        assert_eq!(world.fluid_cells().len(), 5);
        // Removing it via the relight path marks dirty again.
        world
            .set_block_and_relight(BlockPos::new(5, 64, 5), BlockState::AIR)
            .unwrap();
        assert!(!world.fluid_cells().contains(&(5, 64, 5)));
        assert_eq!(world.fluid_cells().len(), 4);
        // A failed edit (unloaded chunk) must not spuriously rebuild
        // away from the cached snapshot: contents unchanged.
        let before: Vec<(i32, i32, i32)> = world.fluid_cells().to_vec();
        assert!(world.set_block(BlockPos::new(100, 64, 100), WATER).is_err());
        assert_eq!(world.fluid_cells(), before.as_slice());
    }

    #[test]
    fn unload_chunk_evicts_and_remarks_fluid_dirty() {
        let mut world = fluid_test_world();
        let _ = world
            .store
            .insert_chunk(lit_flat_chunk(ChunkPos::new(1, 0)));
        // Chunk (1,0) has no fluids; cache holds the 4 from (0,0).
        assert_eq!(world.fluid_cells().len(), 4);
        // Unloading an unloaded chunk is a no-op false.
        assert!(!world.unload_chunk(ChunkPos::new(7, 7)));
        assert_eq!(world.fluid_cells().len(), 4);
        // Evicting (0,0) drops its cells from the rebuilt cache.
        assert!(world.unload_chunk(ChunkPos::new(0, 0)));
        assert!(!world.is_loaded(ChunkPos::new(0, 0)));
        assert!(world.fluid_cells().is_empty());
        // Second unload of the same chunk: still false.
        assert!(!world.unload_chunk(ChunkPos::new(0, 0)));
    }

    #[test]
    fn fluid_cells_negative_chunks_use_floor_coordinates() {
        // Chunk (-1,-1): local (15, y, 15) is world (-1, y, -1) —
        // base is cx*16 (floor), never a truncating offset.
        let mut chunk = Chunk::new(ChunkPos::new(-1, -1));
        chunk.set(15, 64, 15, WATER).unwrap();
        chunk.set(0, 65, 0, FLOWING_WATER).unwrap();
        let mut world = VoxelWorld::new();
        let _ = world.store.insert_chunk(chunk);
        let cells: Vec<(i32, i32, i32)> = world.fluid_cells().to_vec();
        assert_eq!(cells, vec![(-1, 64, -1), (-16, 65, -16)]);
    }
}
