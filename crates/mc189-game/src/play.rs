//! Playable-slice client: eframe/glow first-person app over the
//! mc189-render / mc189-world / mc189-worldgen / mc189-sim crates.
//!
//! The integrator declares `mod play;` in `main.rs` and calls
//! [`run`]. The voxel world (chunk store owner, sky-light fill,
//! raycast) lives in the sibling `voxel` module (`VoxelWorld`);
//! this file owns only the client shell and streaming pump.

use crate::voxel::VoxelWorld;
use eframe::egui::{
    vec2, Align2, Area, Color32, Context, CursorGrab, CursorIcon, Frame, Id, Key, LayerId, Margin,
    Order, PointerButton, RichText, Stroke, Vec2, ViewportBuilder, ViewportCommand,
};
use mc189_core::{BlockId, BlockPos, BlockState, ChunkPos};
use mc189_render::atlas::{AtlasBuilder, AtlasIndex, TooLargePolicy};
use mc189_render::{
    AtlasImage, Camera, Environment, GlowRenderer, Lightmap16, RenderOpts, Renderer,
};
use mc189_sim::collision::move_entity;
use mc189_sim::player::{Input, PlayerBody};
use mc189_world::WorldAccess;
use mc189_worldgen::terrain::TerrainGenerator;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

const TITLE: &str = "Cascade (1.8.9 playable slice)";
const LOAD_RADIUS: i32 = 3;
const TICK_SECS: f64 = 0.05;
const REACH: f64 = 6.0;
/// Scripted-walk teleport targets (`CASCADE_STREAM_WALK=1`, PERF2 §5.6.2):
/// straight, straight, diagonal-ish, multi-chunk jump.
const STREAM_WALK_TARGETS: [ChunkPos; 4] = [
    ChunkPos::new(1, 0),
    ChunkPos::new(2, 0),
    ChunkPos::new(3, 3),
    ChunkPos::new(6, 3),
];
/// (display name, block id) for slots 1..=10 (digits 1-9 + scroll).
const HOTBAR: [(&str, u8); 10] = [
    ("Stone", 1),
    ("Cobblestone", 4),
    ("Oak Planks", 5),
    ("Dirt", 3),
    ("Grass Block", 2),
    ("Sand", 12),
    ("Oak Log", 17),
    ("Oak Leaves", 18),
    ("Glass", 20),
    ("Bricks", 45),
];
const DIGIT_KEYS: [Key; 9] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
];

fn block_intersects_player(player: &PlayerBody, pos: BlockPos) -> bool {
    let (min, max) = player.bounding_box();
    let bmin = [pos.x as f64, pos.y as f64, pos.z as f64];
    (0..3).all(|i| bmin[i] < max[i] && min[i] < bmin[i] + 1.0)
}

// ---------------------------------------------------------------------------
// Atlas loading (real assets, with procedural fallback)
// ---------------------------------------------------------------------------

/// Solid-colour 16x16 tiles on a 256x256 canvas, named to match
/// `mc189_render::mesher::texture_name_for`. A few tiles get cheap
/// patterns (grass side band, log/plank striping, glass border,
/// leaf holes, missingno checker).
fn procedural_atlas() -> (AtlasImage, AtlasIndex) {
    const TILES: &[(&str, [u8; 4])] = &[
        ("blocks/stone", [125, 125, 125, 255]),
        ("blocks/dirt", [134, 96, 67, 255]),
        ("blocks/grass_top", [140, 190, 110, 255]),
        ("blocks/grass_side", [134, 96, 67, 255]),
        ("blocks/grass_side_overlay", [190, 230, 170, 255]),
        ("blocks/cobblestone", [120, 120, 120, 255]),
        ("blocks/planks_oak", [168, 136, 82, 255]),
        ("blocks/planks_spruce", [110, 88, 55, 255]),
        ("blocks/planks_birch", [200, 180, 130, 255]),
        ("blocks/planks_jungle", [155, 110, 70, 255]),
        ("blocks/sand", [219, 207, 163, 255]),
        ("blocks/gravel", [130, 126, 124, 255]),
        ("blocks/bedrock", [85, 85, 85, 255]),
        ("blocks/log_oak", [104, 82, 50, 255]),
        ("blocks/log_oak_top", [177, 144, 90, 255]),
        ("blocks/log_spruce", [85, 66, 42, 255]),
        ("blocks/log_spruce_top", [110, 88, 55, 255]),
        ("blocks/log_birch", [210, 200, 180, 255]),
        ("blocks/log_birch_top", [177, 160, 120, 255]),
        ("blocks/log_jungle", [110, 85, 45, 255]),
        ("blocks/log_jungle_top", [155, 120, 70, 255]),
        ("blocks/leaves_oak", [60, 140, 40, 255]),
        ("blocks/leaves_spruce", [45, 110, 50, 255]),
        ("blocks/leaves_birch", [80, 150, 70, 255]),
        ("blocks/leaves_jungle", [70, 140, 55, 255]),
        ("blocks/glass", [200, 230, 255, 255]),
        ("blocks/stonebrick", [110, 110, 110, 255]),
        ("blocks/brick", [150, 80, 70, 255]),
        ("blocks/water_still", [52, 95, 220, 190]),
        ("blocks/water_flow", [60, 105, 225, 190]),
        ("blocks/lava_still", [230, 110, 30, 255]),
        ("blocks/lava_flow", [235, 120, 35, 255]),
        ("blocks/sandstone", [220, 208, 165, 255]),
        ("blocks/mossy_cobblestone", [100, 115, 95, 255]),
        ("blocks/netherrack", [110, 65, 60, 255]),
        ("blocks/end_stone", [220, 230, 180, 255]),
        ("blocks/hardened_clay", [160, 120, 95, 255]),
        ("blocks/mycelium_side", [120, 95, 120, 255]),
        ("missingno", [255, 0, 255, 255]),
    ];
    let mut pixels = vec![0u8; 256 * 256 * 4];
    let mut rects: BTreeMap<String, [u16; 4]> = BTreeMap::new();
    for (i, (name, base)) in TILES.iter().enumerate() {
        let ox = ((i % 16) * 16) as u32;
        let oy = ((i / 16) * 16) as u32;
        rects.insert(name.to_string(), [ox as u16, oy as u16, 16, 16]);
        for ty in 0..16u32 {
            for tx in 0..16u32 {
                let border = tx == 0 || ty == 0 || tx == 15 || ty == 15;
                let mut px = *base;
                if *name == "blocks/grass_side" && ty < 4 {
                    px = [95, 159, 53, 255];
                } else if *name == "blocks/grass_side_overlay" {
                    px = if ty < 4 {
                        [190, 230, 170, 255]
                    } else {
                        [0, 0, 0, 0]
                    };
                } else if *name == "blocks/glass" && !border {
                    px = [190, 220, 245, 16]; // cutout-discarded interior
                } else if name.starts_with("blocks/leaves_") && (tx * 7 + ty * 13) % 7 < 2 {
                    px = [0, 0, 0, 0];
                } else if (name.starts_with("blocks/log_")
                    && !name.ends_with("_top")
                    && tx % 4 == 0)
                    || (name.starts_with("blocks/planks_") && ty % 4 == 0)
                {
                    for channel in px.iter_mut().take(3) {
                        *channel /= 2;
                    }
                } else if *name == "missingno" {
                    px = if ((tx / 8) + (ty / 8)) % 2 == 0 {
                        [255, 0, 255, 255]
                    } else {
                        [0, 0, 0, 255]
                    };
                }
                if px[3] > 0 && *name != "missingno" {
                    let v = ((tx * 31 + ty * 17 + i as u32 * 13) % 17) as i32 - 8;
                    for channel in px.iter_mut().take(3) {
                        *channel = (*channel as i32 + v).clamp(0, 255) as u8;
                    }
                }
                let at = (((oy + ty) * 256 + (ox + tx)) * 4) as usize;
                pixels[at..at + 4].copy_from_slice(&px);
            }
        }
    }
    // Alias matching the intuitive name; mesher uses "blocks/stonebrick".
    if let Some(r) = rects.get("blocks/stonebrick").copied() {
        rects.insert("blocks/stone_brick".to_string(), r);
    }
    (
        AtlasImage {
            width: 256,
            height: 256,
            pixels,
        },
        AtlasIndex {
            rects,
            width: 256,
            height: 256,
            skipped: Vec::new(),
        },
    )
}

fn load_atlas() -> (AtlasImage, AtlasIndex) {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(dir) = std::env::var("CASCADE_ASSETS") {
        if !dir.is_empty() {
            candidates.push(PathBuf::from(dir));
        }
    }
    candidates.extend(
        [
            "local-assets/vanilla-1.8.9",
            "../local-assets/vanilla-1.8.9",
            "crates/../local-assets/vanilla-1.8.9",
        ]
        .into_iter()
        .map(PathBuf::from),
    );
    for dir in candidates.iter().filter(|p| p.exists()) {
        let builder = AtlasBuilder::new(16, 4).with_too_large_policy(TooLargePolicy::Skip);
        match builder.build(dir) {
            Ok(pair) => {
                eprintln!("cascade play: atlas built from {}", dir.display());
                return pair;
            }
            Err(e) => eprintln!(
                "cascade play: atlas build from {} failed ({e}); trying next",
                dir.display()
            ),
        }
    }
    eprintln!("cascade play: no usable asset tree; using procedural tiles");
    procedural_atlas()
}

// ---------------------------------------------------------------------------
// Chunk streaming: generate + prepare (sky-light fill lives in
// `VoxelWorld::load_chunk`, voxel module — Wave 2 dedupe)
// ---------------------------------------------------------------------------

/// The `LOAD_RADIUS` square (7x7) of chunk positions around `center`.
fn desired_chunks(center: ChunkPos) -> Vec<ChunkPos> {
    let mut desired = Vec::new();
    for dz in -LOAD_RADIUS..=LOAD_RADIUS {
        for dx in -LOAD_RADIUS..=LOAD_RADIUS {
            desired.push(ChunkPos::new(center.x + dx, center.z + dz));
        }
    }
    desired
}

/// The 8 neighbouring chunk positions around `pos` (no self), in
/// dz/dx scan order.
fn neighbours8(pos: ChunkPos) -> [ChunkPos; 8] {
    let mut neighbours = [ChunkPos::new(0, 0); 8];
    let mut i = 0;
    for dz in -1..=1 {
        for dx in -1..=1 {
            if dx == 0 && dz == 0 {
                continue;
            }
            neighbours[i] = ChunkPos::new(pos.x + dx, pos.z + dz);
            i += 1;
        }
    }
    neighbours
}

/// Nearest-first sort key: squared distance to `center` (widened to
/// i64 so teleport-scale deltas cannot overflow i32), ties by (dz, dx).
fn nearest_key(pos: ChunkPos, center: ChunkPos) -> (i64, i64, i64) {
    let dx = i64::from(pos.x) - i64::from(center.x);
    let dz = i64::from(pos.z) - i64::from(center.z);
    (dx * dx + dz * dz, dz, dx)
}

fn sort_nearest(queue: &mut [ChunkPos], center: ChunkPos) {
    queue.sort_by_key(|p| nearest_key(*p, center));
}

/// Push `pos` unless already present. Returns whether it was added.
fn push_unique(queue: &mut Vec<ChunkPos>, pos: ChunkPos) -> bool {
    if queue.contains(&pos) {
        return false;
    }
    queue.push(pos);
    true
}

/// Push `pos` unless already present, inserting at the position that
/// keeps `queue` nearest-first around `center`.
fn push_unique_sorted(queue: &mut Vec<ChunkPos>, pos: ChunkPos, center: ChunkPos) -> bool {
    if queue.contains(&pos) {
        return false;
    }
    let key = nearest_key(pos, center);
    let idx = queue
        .iter()
        .position(|p| nearest_key(*p, center) > key)
        .unwrap_or(queue.len());
    queue.insert(idx, pos);
    true
}

/// True when any streaming queue holds work.
fn queues_pending(gen: &[ChunkPos], prep: &[ChunkPos], reprep: &[ChunkPos]) -> bool {
    !gen.is_empty() || !prep.is_empty() || !reprep.is_empty()
}

/// Retain pending reprepares across a streaming-centre change,
/// re-sorted nearest-first around the new centre (R1 fix,
/// superseding Wave-2 C5).
///
/// C5 cleared this queue when Chebyshev(old, new) > 1 on the
/// theory that a later generation scan would re-enqueue anything
/// that matters. That scan only queues *unmeshed* chunks
/// (`pending_prepare`), so a cleared entry for an already-meshed
/// chunk whose border changed (a neighbour was generated after it
/// was meshed) was lost permanently: on revisit the chunk still
/// has a mesh, so nothing re-enqueues it, and it stays
/// stale-meshed forever while `vertices_desired` can still look
/// settled.
///
/// Retaining is bounded, not a leak: entries are added only by
/// the generate path for loaded, already-meshed neighbours, via
/// `push_unique_sorted` (deduped), and removed when pumped (or by
/// `prepare_chunk_now` on an edit/prepare of the same chunk). So
/// `pending_reprepare` is always a subset of the loaded-meshed
/// set — far-off entries merely sit past nearer work (re-sorted
/// here) until the priority pump reaches them; their count
/// cannot exceed the loaded set, which the chunk store grows
/// monotonically anyway (no eviction in this client). Settle
/// detection is unaffected in kind: retained entries keep
/// `queues_pending` true until they drain, and the pump drains
/// reprepares whenever prepare/generate are empty, so the
/// settled line still emits exactly when all queues empty —
/// just later, with the formerly-dropped reprepares now actually
/// executed (hence a higher `jobs_total`).
fn retain_pending_reprepare(pending_reprepare: &mut [ChunkPos], pc: ChunkPos) {
    sort_nearest(pending_reprepare, pc);
}

/// Parse `CASCADE_STREAM_JOBS` (Wave 2 clarification C2): None / empty /
/// non-numeric -> 1 (default budgeted mode), `"0"` -> 0 (legacy
/// unlimited synchronous drain), `1..=8` as-is, larger -> 8.
fn parse_stream_jobs(value: Option<String>) -> usize {
    match value {
        None => 1,
        Some(v) => match v.parse::<usize>() {
            Ok(0) => 0,
            Ok(n) => n.min(8),
            Err(_) => 1,
        },
    }
}

/// Scripted-walk teleport height (clarification C4): target chunk's
/// `height_at`; >0 -> h+2.0, ==0 (ungenerated) -> 74.0 (the spawn
/// fallback height plus the same +2.0).
fn walk_target_y(height: u16) -> f64 {
    if height == 0 {
        74.0
    } else {
        f64::from(height) + 2.0
    }
}

fn walk_teleport_pos(target: ChunkPos, height: u16) -> [f64; 3] {
    [
        f64::from(target.x) * 16.0 + 8.5,
        walk_target_y(height),
        f64::from(target.z) * 16.0 + 8.5,
    ]
}

/// Walk-script target for a monotonic frame number (PERF2 §5.6.2:
/// frames 180/420/660/900 -> (1,0)/(2,0)/(3,3)/(6,3)).
fn walk_target_for_frame(frame_count: u64) -> Option<ChunkPos> {
    match frame_count {
        180 => Some(STREAM_WALK_TARGETS[0]),
        420 => Some(STREAM_WALK_TARGETS[1]),
        660 => Some(STREAM_WALK_TARGETS[2]),
        900 => Some(STREAM_WALK_TARGETS[3]),
        _ => None,
    }
}

/// One dark-backed HUD text box at an anchored position.
#[allow(clippy::too_many_arguments)]
fn hud_box(
    ctx: &Context,
    id: &str,
    anchor: Align2,
    offset: Vec2,
    text: &str,
    size: f32,
    alpha: u8,
    margin: f32,
    monospace: bool,
) {
    Area::new(Id::new(id))
        .anchor(anchor, offset)
        .interactable(false)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::none()
                .fill(Color32::from_black_alpha(alpha))
                .inner_margin(Margin::same(margin))
                .show(ui, |ui| {
                    let mut label = RichText::new(text).size(size).color(Color32::WHITE);
                    if monospace {
                        label = label.monospace();
                    }
                    ui.label(label);
                });
        });
}

// ---------------------------------------------------------------------------
// Cursor capture
// ---------------------------------------------------------------------------

/// True when winit will use its Wayland backend (non-empty
/// `WAYLAND_DISPLAY` or `WAYLAND_SOCKET` set - either env var makes
/// winit 0.30 pick Wayland, see its linux backend selection). On native
/// X11 winit's `CursorGrabMode::Locked` is unimplemented and always
/// errors `NotSupported`; there is no true relative-motion lock, so
/// capture falls back to `Confined` plus per-frame recentring to the
/// window centre.
fn wayland_backend() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        || std::env::var_os("WAYLAND_SOCKET").is_some_and(|v| !v.is_empty())
}

/// Assert mouse capture with viewport commands. Neither grab mode hides
/// the cursor (winit: "hide it by yourself"), so also send
/// `CursorVisible(false)`; the per-frame hide that actually sticks is
/// `ctx.set_cursor_icon(CursorIcon::None)` at the end of `update` (see
/// there). Grab commands are only sent on capture/focus-regain, not per
/// frame: a repeated X11 `Locked` would just error-log every frame.
fn grab_cursor(ctx: &Context) {
    ctx.send_viewport_cmd(ViewportCommand::CursorGrab(CursorGrab::Locked));
    if !wayland_backend() {
        // X11 fallback: `Locked` above is a no-op there (`NotSupported`,
        // only `log::warn`ed by egui-winit); `Confined` does an
        // XGrabPointer confined to this window, so the pointer cannot
        // escape to other windows while captured.
        ctx.send_viewport_cmd(ViewportCommand::CursorGrab(CursorGrab::Confined));
    }
    ctx.send_viewport_cmd(ViewportCommand::CursorVisible(false));
}

/// Pointer motion (egui `pointer.motion()`, in raw device counts) to
/// yaw/pitch radians. Nominal sensitivity is 0.0023 rad per raw count
/// on both backends. On X11, winit selects `XI_RawMotion` on the root
/// window for `ALL_MASTER_DEVICES`, and this host's X server delivers
/// the slave-device RawMotion copy AND its master-device copy (same
/// raw valuators, same timestamp) to that selection, so egui sums each
/// physical motion twice: measured delivered motion was exactly
/// 2.000x the sent counts for both XTest-injected and evdev (uinput)
/// relative moves, warp on or off (Wave 3 I3, `/tmp/opencode/w3mouse/`
/// logs summarised in the wave report). Halve on X11 so one raw count
/// turns 0.0023 rad net. Wayland has no such pair: unchanged.
fn look_delta(motion_x: f32, motion_y: f32, wayland: bool) -> (f32, f32) {
    let scale = if wayland { 0.0023 } else { 0.0023 * 0.5 };
    (motion_x * scale, motion_y * scale)
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

struct PlayApp {
    renderer: GlowRenderer,
    /// Voxel world / chunk-store owner (sibling `voxel` module).
    /// Store-level API needed by the mesher/probe paths is reached
    /// via `.store` (`&world.store`); gameplay routes via
    /// `VoxelWorld` (`load_chunk`/`is_loaded`/`block`/`set_block`).
    world: VoxelWorld,
    prepared: Vec<ChunkPos>,
    /// Budgeted streaming queues (PERF2 §5.4), all nearest-first
    /// around `stream_center` and deduped via `contains`: chunks
    /// desired but not yet generated / generated but not yet meshed /
    /// meshed neighbours whose border changed (lowest priority).
    pending_gen: Vec<ChunkPos>,
    pending_prepare: Vec<ChunkPos>,
    pending_reprepare: Vec<ChunkPos>,
    stream_center: ChunkPos,
    /// Per-update streaming job budget (`CASCADE_STREAM_JOBS`, C2);
    /// 0 = legacy unlimited drain in a single update.
    stream_jobs: usize,
    /// `CASCADE_STREAM_BUDGET=1` probe enable.
    stream_log: bool,
    /// `CASCADE_STREAM_WALK=1` scripted teleports enable.
    stream_walk: bool,
    /// Whether the queues were non-empty at the previous frame end
    /// (settled-transition detection; starts true: startup queues
    /// are non-empty by construction).
    stream_was_pending: bool,
    // Stream probe counters: per-window (reset every 120 frames)
    // plus cumulative totals since start (C3) and the monotonic
    // frame counter (`probe_frames` resets, so it cannot drive the
    // walk script or `at_frame=`).
    probe_max_ms: f64,
    probe_hitches: u32,
    probe_jobs: u64,
    probe_stream_ms: f64,
    probe_jobs_total: u64,
    probe_stream_ms_total: f64,
    frame_count: u64,
    generator: TerrainGenerator,
    player: PlayerBody,
    captured: bool,
    was_focused: bool,
    /// Cached [`wayland_backend`] (env is fixed for the process; avoids
    /// an env lookup on every captured frame).
    wayland: bool,
    fly: bool,
    f_down_prev: bool,
    selected: usize,
    accumulator: f64,
    last_instant: Instant,
    fps: f32,
    // Env-gated FPS probe (`CASCADE_FPS_LOG=1`): frames + summed raw
    // frame seconds since the last report. Inert when unset.
    fps_log: bool,
    probe_frames: u32,
    probe_secs: f64,
}

impl PlayApp {
    fn new(cc: &eframe::CreationContext<'_>, seed: i64) -> Result<Self, mc189_render::RenderError> {
        // Pre-frame wake kick (Wave 2 I5): schedule a repaint
        // before any frame exists. `update` already calls
        // `request_repaint` every frame, but that cannot fire
        // until a first `RedrawRequested` arrives; PERF2 §1.2
        // observed bare launches sitting frameless (asleep in
        // `poll_schedule_timeout`) until a click. Requesting here
        // goes through egui's repaint callback -> eframe's
        // event-loop proxy -> `request_redraw`, independent of
        // window expose/focus state. Deliberately no
        // `ViewportCommand::Focus` (processed only after the
        // first paint, races X11 visibility, steals focus; PERF2's
        // stall persisted with the window already active) and no
        // cursor grab (capture still happens only on click).
        cc.egui_ctx.request_repaint();
        let mut renderer = GlowRenderer::new_from_eframe(cc)?;
        let (atlas_image, atlas_index) = load_atlas();
        renderer.set_atlas(&atlas_image);
        renderer.set_atlas_index(atlas_index);
        renderer.set_lightmap(&Lightmap16::generate(1.0, 1.0));

        let generator = TerrainGenerator::new(seed, false);
        let mut world = VoxelWorld::new();
        // Progressive startup (PERF2 §5.4.4): synchronously generate +
        // light ONLY the centre chunk (spawn `height_at(8, 8)` needs
        // exactly it); the other 48 desired chunks stream in through
        // the per-frame budget. With `CASCADE_STREAM_JOBS=0` the
        // first update drains the queues synchronously (the old
        // freeze shifts into that frame; settled state identical).
        // `load_chunk` performs generate + sky-light fill (voxel
        // module; Wave 2 dedupe — former local light fill deleted).
        let center = ChunkPos::new(0, 0);
        world.load_chunk(&generator, center);
        let mut pending_gen: Vec<ChunkPos> = Vec::new();
        for &p in &desired_chunks(center) {
            if p != center && !world.is_loaded(p) {
                push_unique(&mut pending_gen, p);
            }
        }
        sort_nearest(&mut pending_gen, center);

        let height = world.store.height_at(8, 8);
        let spawn_y = if height == 0 {
            72.0
        } else {
            height as f64 + 1.0
        };
        Ok(Self {
            renderer,
            world,
            prepared: Vec::new(),
            pending_gen,
            pending_prepare: vec![center],
            pending_reprepare: Vec::new(),
            stream_center: center,
            stream_jobs: parse_stream_jobs(std::env::var("CASCADE_STREAM_JOBS").ok()),
            stream_log: std::env::var("CASCADE_STREAM_BUDGET").is_ok_and(|v| v == "1"),
            stream_walk: std::env::var("CASCADE_STREAM_WALK").is_ok_and(|v| v == "1"),
            stream_was_pending: true,
            probe_max_ms: 0.0,
            probe_hitches: 0,
            probe_jobs: 0,
            probe_stream_ms: 0.0,
            probe_jobs_total: 0,
            probe_stream_ms_total: 0.0,
            frame_count: 0,
            generator,
            player: PlayerBody::new([8.5, spawn_y, 8.5]),
            captured: false,
            was_focused: false,
            wayland: wayland_backend(),
            fly: false,
            f_down_prev: false,
            selected: 0,
            accumulator: 0.0,
            last_instant: Instant::now(),
            fps: 0.0,
            fps_log: std::env::var("CASCADE_FPS_LOG").is_ok_and(|v| v == "1"),
            probe_frames: 0,
            probe_secs: 0.0,
        })
    }

    fn prepare_chunk(&mut self, pos: ChunkPos) {
        let Some(chunk) = self.world.store.chunk_if_loaded(pos) else {
            return;
        };
        if let Err(e) = self
            .renderer
            .prepare_chunk(chunk, &self.world.store, RenderOpts::default())
        {
            eprintln!("cascade play: prepare chunk {pos:?} failed: {e}");
        }
    }

    /// Mesh `pos` right now (PERF2 §5.4.6): the shared path for pump
    /// prepare jobs and for break/place edits. Removes `pos` from
    /// both pending mesh queues (its mesh is fresh; a queued job
    /// would be pure waste) and pushes it into `prepared` iff this
    /// was its first successful mesh (`prepared` = drawable now).
    fn prepare_chunk_now(&mut self, pos: ChunkPos) {
        self.pending_prepare.retain(|p| *p != pos);
        self.pending_reprepare.retain(|p| *p != pos);
        let was_prepared = self.prepared.contains(&pos);
        self.prepare_chunk(pos);
        if !was_prepared && self.renderer.chunk_meshes(pos).is_some() {
            self.prepared.push(pos);
        }
    }

    /// Rebuild the streaming queues for a new player chunk (PERF2
    /// §5.4.2 + clarification C1; C5 superseded by R1 — see
    /// `retain_pending_reprepare`). Only runs when `pc` changed;
    /// pumping itself runs every frame.
    fn rebuild_stream_queues(&mut self, pc: ChunkPos) {
        if pc == self.stream_center {
            return;
        }
        let desired = desired_chunks(pc);
        // Generation queue: drop no-longer-desired, add missing, sort.
        self.pending_gen.retain(|p| desired.contains(p));
        for &p in &desired {
            if !self.world.is_loaded(p) {
                push_unique(&mut self.pending_gen, p);
            }
        }
        // R1 (supersedes C5): retain pending reprepares across the
        // jump — clearing them strands already-meshed chunks whose
        // borders changed (see `retain_pending_reprepare`).
        retain_pending_reprepare(&mut self.pending_reprepare, pc);
        self.stream_center = pc;
        // C1 ("symmetric prepare-retain"): also drop unmeshed chunks
        // that fell out of the desired square; they re-queue on
        // revisit via the loaded-unmeshed scan below.
        self.pending_prepare.retain(|p| desired.contains(p));
        for &p in &desired {
            if self.world.is_loaded(p)
                && self.renderer.chunk_meshes(p).is_none()
                && !self.pending_prepare.contains(&p)
            {
                push_unique(&mut self.pending_prepare, p);
            }
        }
        sort_nearest(&mut self.pending_gen, pc);
        sort_nearest(&mut self.pending_prepare, pc);
    }

    /// Run up to the per-frame job budget (PERF2 §5.4.3): priority
    /// prepare > generate > reprepare, one job each, nearest-first.
    /// `stream_jobs == 0` drains all queues in the calling update
    /// (legacy synchronous behaviour). Returns jobs executed. There
    /// is deliberately no neighbours-loaded gate: a chunk meshed
    /// before a neighbour exists is re-enqueued for reprepare when
    /// that neighbour is generated, so the settled mesh converges
    /// to the synchronous result (§5.1c).
    fn pump_streaming(&mut self, pc: ChunkPos) -> u64 {
        self.rebuild_stream_queues(pc);
        // A rebuild can make the queues non-empty and this same call
        // can drain them again (legacy unlimited budget): record the
        // pending sighting now so the end-of-frame settled check
        // observes the whole non-empty -> empty transition instead
        // of only frame-boundary samples.
        if queues_pending(
            &self.pending_gen,
            &self.pending_prepare,
            &self.pending_reprepare,
        ) {
            self.stream_was_pending = true;
        }
        let mut budget = if self.stream_jobs == 0 {
            usize::MAX
        } else {
            self.stream_jobs
        };
        let mut jobs_done: u64 = 0;
        while budget > 0 {
            if let Some(&pos) = self.pending_prepare.first() {
                self.pending_prepare.remove(0);
                self.prepare_chunk_now(pos);
            } else if let Some(&pos) = self.pending_gen.first() {
                self.pending_gen.remove(0);
                // Generate + sky-light fill + insert in one call
                // (voxel module; Wave 2 dedupe).
                self.world.load_chunk(&self.generator, pos);
                let center = self.stream_center;
                push_unique_sorted(&mut self.pending_prepare, pos, center);
                for n in neighbours8(pos) {
                    if self.world.is_loaded(n)
                        && self.renderer.chunk_meshes(n).is_some()
                        && !self.pending_prepare.contains(&n)
                    {
                        push_unique_sorted(&mut self.pending_reprepare, n, center);
                    }
                }
            } else if let Some(&pos) = self.pending_reprepare.first() {
                self.pending_reprepare.remove(0);
                if self.world.is_loaded(pos) {
                    self.prepare_chunk_now(pos);
                }
            } else {
                break;
            }
            budget -= 1;
            jobs_done += 1;
        }
        jobs_done
    }

    /// Vertex sum over the current desired 7x7 square only (the
    /// settled-probe metric; unlike `cascade-fps` `vertices~`, which
    /// sums every prepared chunk ever meshed).
    fn desired_vertices(&self) -> usize {
        desired_chunks(self.stream_center)
            .iter()
            .filter_map(|&pos| self.renderer.chunk_meshes(pos))
            .map(|m| {
                m.solid.vertices.len()
                    + m.cutout_mipped.vertices.len()
                    + m.cutout.vertices.len()
                    + m.translucent.vertices.len()
            })
            .sum()
    }

    /// Re-prepare the chunk holding `pos` plus adjacent chunks when
    /// the block sits on a chunk border.
    fn reprepare_block(&mut self, pos: BlockPos) {
        let cp = pos.chunk_pos();
        let mut targets = vec![cp];
        for (on_border, n) in [
            ((pos.x & 15) == 0, ChunkPos::new(cp.x - 1, cp.z)),
            ((pos.x & 15) == 15, ChunkPos::new(cp.x + 1, cp.z)),
            ((pos.z & 15) == 0, ChunkPos::new(cp.x, cp.z - 1)),
            ((pos.z & 15) == 15, ChunkPos::new(cp.x, cp.z + 1)),
        ] {
            if on_border {
                targets.push(n);
            }
        }
        for t in targets {
            if self.world.is_loaded(t) {
                // Immediate and unbudgeted (PERF2 §5.4.6): edits show
                // the same frame; also dequeues the edited chunk.
                self.prepare_chunk_now(t);
            }
        }
    }

    fn step_player(&mut self, forward: f32, strafe: f32, jump: bool, sneak: bool) {
        if self.fly {
            // Wish direction: full look vector for forward/back,
            // horizontal left vector for strafe, jump/sneak as direct
            // vertical input; normalised to 0.55 blocks/tick, then
            // swept through collision (no gravity in fly mode).
            let look = self.player.look_dir();
            let (sin_yaw, cos_yaw) = f64::from(self.player.yaw).sin_cos();
            let left = [cos_yaw, 0.0, sin_yaw]; // +strafe = left (MC)
            let f = f64::from(forward);
            let s = f64::from(strafe);
            let mut wish = [
                look[0] * f + left[0] * s,
                look[1] * f,
                look[2] * f + left[2] * s,
            ];
            if jump {
                wish[1] += 1.0;
            }
            if sneak {
                wish[1] -= 1.0;
            }
            let len = (wish[0] * wish[0] + wish[1] * wish[1] + wish[2] * wish[2]).sqrt();
            let scale = if len > 1e-6 { 0.55 / len } else { 0.0 };
            self.player.vel = [wish[0] * scale, wish[1] * scale, wish[2] * scale];
            // VoxelWorld itself impls BlockWorld (voxel module;
            // Wave 2 dedupe — former local adapter deleted).
            move_entity(&mut self.player, &self.world);
        } else {
            let input = Input {
                forward,
                strafe,
                jump,
                sprint: false,
                sneak,
            };
            self.player.tick(&input, &self.world);
        }
    }
}

impl eframe::App for PlayApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint();
        self.frame_count += 1;

        let now = Instant::now();
        let raw_secs = now.duration_since(self.last_instant).as_secs_f64();
        let dt = raw_secs.min(0.25) as f32;
        self.last_instant = now;
        if dt > 0.0 {
            self.fps += ((1.0 / dt) - self.fps) * 0.05;
        }
        if self.stream_log {
            // Per-frame hitch accounting over raw frame intervals
            // (PERF2 §5.6.1); the interval ending now contains the
            // previous frame's pump work.
            let raw_ms = raw_secs * 1000.0;
            if raw_ms > self.probe_max_ms {
                self.probe_max_ms = raw_ms;
            }
            if raw_ms > 50.0 {
                self.probe_hitches += 1;
            }
        }
        if self.fps_log || self.stream_log {
            self.probe_frames += 1;
            self.probe_secs += raw_secs;
            if self.probe_frames >= 120 {
                // Vertices stored for the prepared meshes (state as of
                // the previous frame end) - what `draw_chunk` submits
                // per frame, with no culling in this client.
                let vertices: usize = self
                    .prepared
                    .iter()
                    .filter_map(|&pos| self.renderer.chunk_meshes(pos))
                    .map(|m| {
                        m.solid.vertices.len()
                            + m.cutout_mipped.vertices.len()
                            + m.cutout.vertices.len()
                            + m.translucent.vertices.len()
                    })
                    .sum();
                if self.fps_log {
                    eprintln!(
                        "cascade-fps: frames={} avg_ms={:.2} fps={:.1} loaded_chunks={} prepared_chunks={} vertices~{}",
                        self.probe_frames,
                        self.probe_secs * 1000.0 / f64::from(self.probe_frames),
                        f64::from(self.probe_frames) / self.probe_secs.max(f64::EPSILON),
                        self.world.store.len(),
                        self.prepared.len(),
                        vertices,
                    );
                }
                if self.stream_log {
                    eprintln!(
                        "cascade-stream: frames={} max_ms={:.1} hitches>50ms={} jobs={} stream_ms={:.1} pending_gen={} pending_prep={} pending_reprep={} loaded={} prepared={}",
                        self.probe_frames,
                        self.probe_max_ms,
                        self.probe_hitches,
                        self.probe_jobs,
                        self.probe_stream_ms,
                        self.pending_gen.len(),
                        self.pending_prepare.len(),
                        self.pending_reprepare.len(),
                        self.world.store.len(),
                        self.prepared.len(),
                    );
                }
                self.probe_frames = 0;
                self.probe_secs = 0.0;
                self.probe_max_ms = 0.0;
                self.probe_hitches = 0;
                self.probe_jobs = 0;
                self.probe_stream_ms = 0.0;
            }
        }

        let rect = ctx.screen_rect();
        let ppp = ctx.pixels_per_point();
        self.renderer.resize(
            (rect.width() * ppp).max(1.0) as u32,
            (rect.height() * ppp).max(1.0) as u32,
        );

        let was_captured = self.captured;
        let motion = ctx.input(|i| i.pointer.motion());
        let scroll_y = ctx.input(|i| i.raw_scroll_delta.y);
        let primary = ctx.input(|i| i.pointer.button_pressed(PointerButton::Primary));
        let secondary = ctx.input(|i| i.pointer.button_pressed(PointerButton::Secondary));
        let w_down = ctx.input(|i| i.key_down(Key::W));
        let s_down = ctx.input(|i| i.key_down(Key::S));
        let a_down = ctx.input(|i| i.key_down(Key::A));
        let d_down = ctx.input(|i| i.key_down(Key::D));
        let jump = ctx.input(|i| i.key_down(Key::Space));
        let sneak = ctx.input(|i| i.modifiers.shift);
        let escape = ctx.input(|i| i.key_pressed(Key::Escape));
        let focused = ctx.input(|i| i.focused);
        let f_down = ctx.input(|i| i.key_down(Key::F));
        let digit = ctx.input(|i| DIGIT_KEYS.iter().position(|key| i.key_pressed(*key)));

        let focus_regained = focused && !self.was_focused;
        self.was_focused = focused;
        if escape && self.captured {
            self.captured = false;
            ctx.send_viewport_cmd(ViewportCommand::CursorGrab(CursorGrab::None));
            ctx.send_viewport_cmd(ViewportCommand::CursorVisible(true));
        } else if primary && !was_captured {
            self.captured = true;
            grab_cursor(ctx);
        } else if self.captured && focus_regained {
            // Focus regain (alt-tab back): the server may have dropped
            // the X11 grab while unfocused; re-assert capture.
            grab_cursor(ctx);
        }
        if self.captured && !self.wayland {
            // X11 has no true lock (see `wayland_backend`), so warp back
            // to the centre every captured frame. Safe: mouselook below
            // uses `pointer.motion()`, fed by `DeviceEvent::MouseMotion`
            // (XInput2 raw relative deltas), while a warp only yields
            // absolute `CursorMoved` - it cannot inject spurious look.
            ctx.send_viewport_cmd(ViewportCommand::CursorPosition(rect.center()));
        }
        if was_captured && self.captured {
            if let Some(m) = motion {
                let (dyaw, dpitch) = look_delta(m.x, m.y, self.wayland);
                self.player.yaw += dyaw;
                self.player.pitch = (self.player.pitch + dpitch).clamp(-1.55, 1.55);
            }
        }

        if f_down && !self.f_down_prev {
            self.fly = !self.fly;
            self.player.vel = [0.0, 0.0, 0.0];
        }
        self.f_down_prev = f_down;

        if let Some(idx) = digit {
            if idx < HOTBAR.len() {
                self.selected = idx;
            }
        }
        if scroll_y > 0.0 {
            self.selected = (self.selected + 1) % HOTBAR.len();
        } else if scroll_y < 0.0 {
            self.selected = (self.selected + HOTBAR.len() - 1) % HOTBAR.len();
        }

        if self.stream_walk {
            // Scripted teleports (PERF2 §5.6.2 + C4), before the
            // player tick: frames 180/420/660/900 jump to
            // (1,0)/(2,0)/(3,3)/(6,3) in fly mode with zero velocity.
            // The target chunk may be ungenerated (intended stress
            // case; height falls back per C4). Never exits.
            if let Some(target) = walk_target_for_frame(self.frame_count) {
                let height = self
                    .world
                    .store
                    .height_at(target.x * 16 + 8, target.z * 16 + 8);
                self.player.pos = walk_teleport_pos(target, height);
                self.player.vel = [0.0, 0.0, 0.0];
                self.fly = true;
            }
        }

        let forward = (w_down as i32 - s_down as i32) as f32;
        let strafe = (a_down as i32 - d_down as i32) as f32;
        self.accumulator += f64::from(dt);
        let mut ticks = 0;
        while self.accumulator >= TICK_SECS && ticks < 8 {
            self.step_player(forward, strafe, jump, sneak);
            self.accumulator -= TICK_SECS;
            ticks += 1;
        }
        if ticks == 8 {
            self.accumulator = 0.0;
        }

        let pc = BlockPos::new(
            self.player.pos[0].floor() as i32,
            self.player.pos[1].floor() as i32,
            self.player.pos[2].floor() as i32,
        )
        .chunk_pos();
        // Budgeted streaming pump at the old `ensure_chunks` site:
        // after player ticks, before break/place (PERF2 §5.4.3).
        let stream_t0 = self.stream_log.then_some(Instant::now());
        let jobs_done = self.pump_streaming(pc);
        if let Some(t0) = stream_t0 {
            let stream_ms = t0.elapsed().as_secs_f64() * 1000.0;
            self.probe_jobs += jobs_done;
            self.probe_stream_ms += stream_ms;
            self.probe_jobs_total += jobs_done;
            self.probe_stream_ms_total += stream_ms;
        }

        // Break / place, only if the pointer was already captured
        // before this frame (the capturing click must not edit).
        let can_act = was_captured && !escape;
        // Voxel raycast (voxel module; Wave 2 dedupe). `RayHit`
        // carries `dist`, which the edit path ignores; call-site
        // guards below are unchanged. Degenerate start-inside
        // normal differs deliberately (see voxel parity tests).
        let hit = if can_act && (primary || secondary) {
            crate::voxel::raycast(
                &self.world,
                self.player.eye_pos(),
                self.player.look_dir(),
                REACH,
            )
        } else {
            None
        };
        if primary {
            if let Some(hit) = hit {
                if self.world.set_block(hit.pos, BlockState::AIR).is_ok() {
                    self.reprepare_block(hit.pos);
                }
            }
        } else if secondary {
            if let Some(hit) = hit {
                let target = BlockPos::new(
                    hit.pos.x + hit.normal[0],
                    hit.pos.y + hit.normal[1],
                    hit.pos.z + hit.normal[2],
                );
                let id = HOTBAR[self.selected].1;
                if (0..256).contains(&target.y)
                    && self.world.is_loaded(target.chunk_pos())
                    && self.world.block(target).is_air()
                    && !block_intersects_player(&self.player, target)
                    && self
                        .world
                        .set_block(target, BlockState::new(BlockId(id), 0))
                        .is_ok()
                {
                    self.reprepare_block(target);
                }
            }
        }

        // Settled edge (PERF2 §5.6.1 + C3 cumulative totals): emit
        // once when the queues transition non-empty -> empty. Checked
        // after edits too, since `prepare_chunk_now` can dequeue the
        // last pending chunk outside the pump.
        let pending_now = queues_pending(
            &self.pending_gen,
            &self.pending_prepare,
            &self.pending_reprepare,
        );
        if self.stream_log && self.stream_was_pending && !pending_now {
            eprintln!(
                "cascade-stream-settled: at_frame={} loaded={} prepared={} vertices_desired={} jobs_total={} stream_ms_total={:.1}",
                self.frame_count,
                self.world.store.len(),
                self.prepared.len(),
                self.desired_vertices(),
                self.probe_jobs_total,
                self.probe_stream_ms_total,
            );
            // Wave 3 I5 per-chunk vertex dump (env-gated, default off;
            // inert when unset): one additive line per desired chunk
            // at settle so a legacy-vs-budgeted diff names the culprit
            // chunk/layer. Unmeshed desired chunks emit zero counts.
            if std::env::var("CASCADE_STREAM_DEBUG_VERTS").is_ok_and(|v| v == "1") {
                for pos in desired_chunks(self.stream_center) {
                    let (solid, cutout_mipped, cutout, translucent) =
                        match self.renderer.chunk_meshes(pos) {
                            Some(m) => (
                                m.solid.vertices.len(),
                                m.cutout_mipped.vertices.len(),
                                m.cutout.vertices.len(),
                                m.translucent.vertices.len(),
                            ),
                            None => (0, 0, 0, 0),
                        };
                    eprintln!(
                        "cascade-stream-verts: center=({},{}) at_frame={} chunk=({},{}) solid={} cutout_mipped={} cutout={} translucent={} total={}",
                        self.stream_center.x,
                        self.stream_center.z,
                        self.frame_count,
                        pos.x,
                        pos.z,
                        solid,
                        cutout_mipped,
                        cutout,
                        translucent,
                        solid + cutout_mipped + cutout + translucent,
                    );
                }
            }
        }
        self.stream_was_pending = pending_now;

        let cam = Camera {
            pos: self.player.eye_pos(),
            yaw: self.player.yaw_degrees(),
            pitch: self.player.pitch.to_degrees(),
            fov: 75.0,
        };
        let env = Environment {
            fog_color: [0.47, 0.65, 1.0],
            fog_start: 40.0,
            fog_end: 90.0,
            sky_brightness: 1.0,
        };
        self.renderer.begin_frame(&cam, &env);
        for i in 0..self.prepared.len() {
            let pos = self.prepared[i];
            self.renderer.draw_chunk(pos);
        }
        self.renderer.present();

        // --- HUD (egui paints after our GL draws) ---------------------
        if self.captured {
            let center = rect.center();
            let painter = ctx.layer_painter(LayerId::new(
                Order::Foreground,
                Id::new("cascade-crosshair"),
            ));
            let stroke = Stroke::new(1.5_f32, Color32::WHITE);
            painter.line_segment([center + vec2(-7.0, 0.0), center + vec2(7.0, 0.0)], stroke);
            painter.line_segment([center + vec2(0.0, -7.0), center + vec2(0.0, 7.0)], stroke);
        }

        let yaw_deg = ((self.player.yaw_degrees() % 360.0) + 360.0) % 360.0;
        let (sel_name, sel_id) = HOTBAR[self.selected];
        let status = format!(
            "Cascade (1.8.9 playable slice)\npos: {:.1} {:.1} {:.1}\nyaw {:.1} pitch {:.1} | fly: {}\nblock: {} (id {}, slot {})\nchunks: {} | fps: {:.0}",
            self.player.pos[0],
            self.player.pos[1],
            self.player.pos[2],
            yaw_deg,
            self.player.pitch.to_degrees(),
            if self.fly { "ON" } else { "OFF" },
            sel_name,
            sel_id,
            self.selected + 1,
            self.world.store.len(),
            self.fps,
        );
        hud_box(
            ctx,
            "cascade-hud-status",
            Align2::LEFT_TOP,
            vec2(8.0, 8.0),
            &status,
            14.0,
            150,
            6.0,
            true,
        );

        hud_box(
            ctx,
            "cascade-hud-help",
            Align2::CENTER_BOTTOM,
            vec2(0.0, -8.0),
            "WASD move | Space jump/fly-up | Shift sneak/fly-down | F fly | LMB break | RMB place | 1-9/scroll block | Esc release mouse",
            14.0,
            150,
            6.0,
            true,
        );

        if !self.captured {
            hud_box(
                ctx,
                "cascade-hud-overlay",
                Align2::CENTER_CENTER,
                vec2(0.0, 0.0),
                "CLICK TO CAPTURE MOUSE\nLeft-click locks the pointer. Esc releases it.",
                18.0,
                190,
                12.0,
                false,
            );
        }

        if self.captured {
            // Hide the OS cursor every captured frame, as the LAST word
            // of the pass: egui-winit applies `PlatformOutput.cursor_icon`
            // via `set_cursor_visible` before painting each frame, and
            // re-shows the cursor for any icon other than `None`. A lone
            // `CursorVisible(false)` viewport command is applied only
            // after painting, so it flickered back on every frame (this
            // was the visible-but-"locked" cursor). Running after the
            // HUD widgets also wins over any icon they set on hover.
            ctx.set_cursor_icon(CursorIcon::None);
        }
    }
}

/// Run the playable slice. Returns a process exit code: 0 on clean
/// shutdown, 1 if renderer/window creation fails.
pub fn run(seed: i64) -> i32 {
    // Initially active/visible, best-effort (Wave 2 I5): on X11
    // winit documents `active` as Unsupported (egui-winit already
    // defaults it to true) and eframe's glow integration forces
    // the root window hidden until after the first paint, so
    // these flags are inert on this stack — the pre-frame
    // `request_repaint` kick in `PlayApp::new` is the load-bearing
    // wake lever. Kept so supported platforms get the intent.
    let viewport = ViewportBuilder::default()
        .with_title(TITLE)
        .with_app_id("cascade")
        .with_inner_size(vec2(1280.0, 720.0))
        .with_active(true)
        .with_visible(true);
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        depth_buffer: 24,
        ..Default::default()
    };
    let result = eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| match PlayApp::new(cc, seed) {
            Ok(app) => Ok(Box::new(app) as Box<dyn eframe::App>),
            Err(e) => {
                eprintln!("cascade play: renderer creation failed: {e}");
                Err(Box::new(e) as Box<dyn std::error::Error + Send + Sync>)
            }
        }),
    );
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("cascade play: failed to run: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cp(x: i32, z: i32) -> ChunkPos {
        ChunkPos::new(x, z)
    }

    #[test]
    fn parse_stream_jobs_table() {
        // Wave 2 clarification C2 / spec §I1 table.
        assert_eq!(parse_stream_jobs(None), 1);
        assert_eq!(parse_stream_jobs(Some(String::new())), 1);
        assert_eq!(parse_stream_jobs(Some("abc".to_string())), 1);
        assert_eq!(parse_stream_jobs(Some("-1".to_string())), 1);
        assert_eq!(parse_stream_jobs(Some("0".to_string())), 0);
        assert_eq!(parse_stream_jobs(Some("1".to_string())), 1);
        assert_eq!(parse_stream_jobs(Some("2".to_string())), 2);
        assert_eq!(parse_stream_jobs(Some("8".to_string())), 8);
        assert_eq!(parse_stream_jobs(Some("9".to_string())), 8);
        assert_eq!(parse_stream_jobs(Some("999".to_string())), 8);
    }

    #[test]
    fn sort_nearest_orders_by_distance_then_dz_dx() {
        // Equal-distance ties break by (dz, dx) ascending.
        let mut q = vec![cp(1, 0), cp(0, 1), cp(-1, 0), cp(0, -1), cp(2, 0)];
        sort_nearest(&mut q, cp(0, 0));
        assert_eq!(q, vec![cp(0, -1), cp(-1, 0), cp(1, 0), cp(0, 1), cp(2, 0)]);
    }

    #[test]
    fn sort_nearest_teleport_coords() {
        // Teleport-scale centres (incl. the walk target (6,3) and a
        // far-away centre) still order purely by the i64 key.
        let mut q = vec![cp(9, 6), cp(6, 3), cp(5, 3), cp(6, 4), cp(3, 3)];
        sort_nearest(&mut q, cp(6, 3));
        assert_eq!(q, vec![cp(6, 3), cp(5, 3), cp(6, 4), cp(3, 3), cp(9, 6)]);

        let mut far = vec![cp(1005, -1020), cp(1000, -1000), cp(999, -1000)];
        sort_nearest(&mut far, cp(1000, -1000));
        assert_eq!(far, vec![cp(1000, -1000), cp(999, -1000), cp(1005, -1020)]);
    }

    #[test]
    fn push_unique_dedups() {
        let mut q = Vec::new();
        assert!(push_unique(&mut q, cp(1, 2)));
        assert!(push_unique(&mut q, cp(3, 4)));
        assert!(!push_unique(&mut q, cp(1, 2)));
        assert_eq!(q, vec![cp(1, 2), cp(3, 4)]);
    }

    #[test]
    fn push_unique_sorted_keeps_nearest_first_and_dedups() {
        let mut q = Vec::new();
        assert!(push_unique_sorted(&mut q, cp(3, 0), cp(0, 0)));
        assert!(push_unique_sorted(&mut q, cp(0, 0), cp(0, 0)));
        assert!(push_unique_sorted(&mut q, cp(1, 0), cp(0, 0)));
        assert!(push_unique_sorted(&mut q, cp(0, -1), cp(0, 0)));
        assert!(!push_unique_sorted(&mut q, cp(1, 0), cp(0, 0)));
        assert_eq!(q, vec![cp(0, 0), cp(0, -1), cp(1, 0), cp(3, 0)]);
    }

    #[test]
    fn desired_chunks_is_7x7_square_around_centre() {
        let desired = desired_chunks(cp(2, -1));
        assert_eq!(desired.len(), 49);
        assert!(desired.contains(&cp(2, -1)));
        assert!(desired.contains(&cp(-1, -4)));
        assert!(desired.contains(&cp(5, 2)));
        assert!(!desired.contains(&cp(6, -1)));
        let mut sorted = desired.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 49);
    }

    #[test]
    fn neighbours8_excludes_self_covers_all_adjacent() {
        let n = neighbours8(cp(4, -2));
        assert_eq!(n.len(), 8);
        assert!(!n.contains(&cp(4, -2)));
        for expected in [
            cp(3, -3),
            cp(4, -3),
            cp(5, -3),
            cp(3, -2),
            cp(5, -2),
            cp(3, -1),
            cp(4, -1),
            cp(5, -1),
        ] {
            assert!(n.contains(&expected), "missing {expected:?}");
        }
        assert!(n
            .iter()
            .all(|&p| (p.x - 4).abs() <= 1 && (p.z + 2).abs() <= 1));
    }

    #[test]
    fn queues_pending_any_nonempty() {
        assert!(!queues_pending(&[], &[], &[]));
        assert!(queues_pending(&[cp(0, 0)], &[], &[]));
        assert!(queues_pending(&[], &[cp(0, 0)], &[]));
        assert!(queues_pending(&[], &[], &[cp(0, 0)]));
    }

    #[test]
    fn pending_reprepare_retained_across_multi_chunk_teleport() {
        // R1 regression: a centre jump of Chebyshev > 1 (here
        // (0,0) -> (6,3), distance 6) must not drop pending
        // reprepares. The old C5 clear dropped them, and the
        // rebuild prepare-scan only re-queues *unmeshed* chunks,
        // so an already-meshed stale chunk was stranded forever.
        let mut reprepare = Vec::new();
        for pos in [cp(0, 0), cp(1, 0), cp(-1, 1)] {
            assert!(push_unique_sorted(&mut reprepare, pos, cp(0, 0)));
        }
        retain_pending_reprepare(&mut reprepare, cp(6, 3));
        // Nothing dropped; re-sorted nearest-first to the new centre.
        assert_eq!(reprepare, vec![cp(1, 0), cp(0, 0), cp(-1, 1)]);
        // Pump-style drain (pop front, as the reprepare branch
        // does) empties it eventually — settle still certifies.
        let mut drained = Vec::new();
        while !reprepare.is_empty() {
            drained.push(reprepare.remove(0));
        }
        assert_eq!(drained, vec![cp(1, 0), cp(0, 0), cp(-1, 1)]);
        assert!(!queues_pending(&[], &[], &reprepare));
    }

    #[test]
    fn pending_reprepare_retain_is_bounded_and_deduped() {
        // Bounded growth: re-running the retain step for successive
        // centres never duplicates or drops entries — the queue
        // stays a deduped subset of the enqueued (loaded-meshed)
        // set, so its length is bounded by that set.
        let mut reprepare = Vec::new();
        assert!(push_unique_sorted(&mut reprepare, cp(3, 3), cp(0, 0)));
        assert!(push_unique_sorted(&mut reprepare, cp(0, 0), cp(0, 0)));
        assert!(!push_unique_sorted(&mut reprepare, cp(3, 3), cp(0, 0)));
        assert!(push_unique_sorted(&mut reprepare, cp(2, 0), cp(0, 0)));
        assert_eq!(reprepare.len(), 3);
        for center in [cp(1, 0), cp(2, 0), cp(3, 3), cp(6, 3), cp(0, 0)] {
            retain_pending_reprepare(&mut reprepare, center);
            assert_eq!(reprepare.len(), 3, "retain at {center:?} changed size");
            let mut deduped = reprepare.clone();
            deduped.sort();
            deduped.dedup();
            assert_eq!(deduped.len(), 3);
        }
        // Back at the origin centre the nearest entry drains first.
        retain_pending_reprepare(&mut reprepare, cp(0, 0));
        assert_eq!(reprepare.first(), Some(&cp(0, 0)));
    }

    #[test]
    fn walk_script_frames_and_targets() {
        assert_eq!(walk_target_for_frame(180), Some(cp(1, 0)));
        assert_eq!(walk_target_for_frame(420), Some(cp(2, 0)));
        assert_eq!(walk_target_for_frame(660), Some(cp(3, 3)));
        assert_eq!(walk_target_for_frame(900), Some(cp(6, 3)));
        assert_eq!(walk_target_for_frame(0), None);
        assert_eq!(walk_target_for_frame(179), None);
        assert_eq!(walk_target_for_frame(901), None);
    }

    #[test]
    fn walk_height_and_teleport_pos_follow_c4() {
        // Ungenerated target: height 0 -> spawn-fallback height + 2.
        assert_eq!(walk_target_y(0), 74.0);
        assert_eq!(walk_target_y(63), 65.0);
        assert_eq!(walk_target_y(255), 257.0);
        assert_eq!(walk_teleport_pos(cp(6, 3), 0), [104.5, 74.0, 56.5]);
        assert_eq!(walk_teleport_pos(cp(1, 0), 63), [24.5, 65.0, 8.5]);
    }

    #[test]
    fn look_delta_x11_halves_duplicated_motion() {
        // Wave 3 I3: X11 delivered motion is 2.000x the raw counts
        // (slave+master RawMotion copies), so 200 delivered units
        // (100 raw counts) must turn the nominal 100 * 0.0023 rad.
        let (dx, dy) = look_delta(200.0, -200.0, false);
        assert!((dx - 0.23).abs() < 1e-6);
        assert!((dy + 0.23).abs() < 1e-6);
        let (dx, dy) = look_delta(2.0, 0.0, false);
        assert!((dx - 0.0023).abs() < 1e-9);
        assert_eq!(dy, 0.0);
    }

    #[test]
    fn look_delta_wayland_unchanged() {
        let (dx, dy) = look_delta(200.0, -200.0, true);
        assert!((dx - 0.46).abs() < 1e-6);
        assert!((dy + 0.46).abs() < 1e-6);
        let (dx, dy) = look_delta(1.0, 1.0, true);
        assert!((dx - 0.0023).abs() < 1e-9);
        assert!((dy - 0.0023).abs() < 1e-9);
    }

    #[test]
    fn look_delta_zero_and_unclamped() {
        // Zero motion stays zero on both backends; the helper does not
        // clamp (pitch clamp ±1.55 lives at the call site, unchanged).
        assert_eq!(look_delta(0.0, 0.0, false), (0.0, 0.0));
        assert_eq!(look_delta(0.0, 0.0, true), (0.0, 0.0));
        let (dx, dy) = look_delta(0.0, 100_000.0, false);
        assert_eq!(dx, 0.0);
        assert!((dy - 115.0).abs() < 1e-3);
    }
}
