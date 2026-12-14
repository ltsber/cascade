//! Playable-slice client: eframe/glow first-person app over the
//! mc189-render / mc189-world / mc189-worldgen / mc189-sim crates.
//!
//! The integrator declares `mod play;` in `main.rs` and calls
//! [`run`]. Self-contained: all adapters (BlockWorld, voxel raycast,
//! procedural fallback atlas) live in this file.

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
use mc189_sim::player::{BlockWorld, Input, PlayerBody};
use mc189_world::{Chunk, ChunkStorage, ChunkStore, WorldAccess, WorldAccessMut};
use mc189_worldgen::terrain::TerrainGenerator;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

const TITLE: &str = "Cascade (1.8.9 playable slice)";
const LOAD_RADIUS: i32 = 3;
const TICK_SECS: f64 = 0.05;
const REACH: f64 = 6.0;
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

/// Local `BlockWorld` adapter over the chunk store (mc189-sim).
struct WorldAdapter<'a>(&'a ChunkStore);

impl BlockWorld for WorldAdapter<'_> {
    fn block_at(&self, x: i32, y: i32, z: i32) -> BlockState {
        self.0.block(BlockPos::new(x, y, z))
    }
}

// ---------------------------------------------------------------------------
// Voxel raycast (Amanatides & Woo DDA)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct BlockHit {
    pos: BlockPos,
    normal: [i32; 3],
}

fn raycast_voxel(
    store: &ChunkStore,
    origin: [f64; 3],
    dir: [f64; 3],
    max_dist: f64,
) -> Option<BlockHit> {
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
    if !store.block(here).is_air() {
        return Some(BlockHit {
            pos: here,
            normal: [0, 1, 0],
        });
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
        if !store.block(pos).is_air() {
            let mut normal = [0, 0, 0];
            normal[axis] = -step[axis];
            return Some(BlockHit { pos, normal });
        }
    }
}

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
// Chunk streaming: generate + sky-light + prepare
// ---------------------------------------------------------------------------

/// Sky light 15 at/above each column's heightmap (heightmap stores
/// top-solid + 1, so that cell is the first cell above the surface).
/// Block light stays 0. Allocates the sections it touches: the
/// mesher reads absent sections as light 0, which would black out
/// surface faces.
fn light_chunk(chunk: &mut Chunk) {
    for lz in 0..16u8 {
        for lx in 0..16u8 {
            let h = chunk.heightmap[lz as usize * 16 + lx as usize] as i32;
            for y in h.clamp(0, 256)..256 {
                let section = chunk.ensure_section((y >> 4) as u8);
                let _ = section.set_sky_light(lx, (y & 15) as u8, lz, 15);
            }
        }
    }
}

fn prepare_chunk_at(renderer: &mut GlowRenderer, store: &ChunkStore, pos: ChunkPos) {
    let Some(chunk) = store.chunk_if_loaded(pos) else {
        return;
    };
    if let Err(e) = renderer.prepare_chunk(chunk, store, RenderOpts::default()) {
        eprintln!("cascade play: prepare chunk {pos:?} failed: {e}");
    }
}

/// Generate + prepare every chunk in the radius-`LOAD_RADIUS` square
/// around `center` that is not loaded yet, then re-prepare already
/// loaded neighbours of newly appeared chunks (their border faces
/// were meshed against air).
fn ensure_chunks(
    store: &mut ChunkStore,
    renderer: &mut GlowRenderer,
    prepared: &mut Vec<ChunkPos>,
    gen: &TerrainGenerator,
    center: ChunkPos,
) {
    let mut missing: Vec<ChunkPos> = Vec::new();
    for dz in -LOAD_RADIUS..=LOAD_RADIUS {
        for dx in -LOAD_RADIUS..=LOAD_RADIUS {
            let pos = ChunkPos::new(center.x + dx, center.z + dz);
            if !store.is_chunk_loaded(pos) {
                missing.push(pos);
            }
        }
    }
    if missing.is_empty() {
        return;
    }
    for &pos in &missing {
        let mut chunk = gen.generate_chunk(pos);
        light_chunk(&mut chunk);
        store.insert_chunk(chunk);
        if !prepared.contains(&pos) {
            prepared.push(pos);
        }
    }
    for &pos in &missing {
        prepare_chunk_at(renderer, store, pos);
    }
    let mut affected: Vec<ChunkPos> = Vec::new();
    for &pos in &missing {
        for dz in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let n = ChunkPos::new(pos.x + dx, pos.z + dz);
                if store.is_chunk_loaded(n) && !missing.contains(&n) && !affected.contains(&n) {
                    affected.push(n);
                }
            }
        }
    }
    for pos in affected {
        prepare_chunk_at(renderer, store, pos);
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

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

struct PlayApp {
    renderer: GlowRenderer,
    store: ChunkStore,
    prepared: Vec<ChunkPos>,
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
        let mut renderer = GlowRenderer::new_from_eframe(cc)?;
        let (atlas_image, atlas_index) = load_atlas();
        renderer.set_atlas(&atlas_image);
        renderer.set_atlas_index(atlas_index);
        renderer.set_lightmap(&Lightmap16::generate(1.0, 1.0));

        let generator = TerrainGenerator::new(seed, false);
        let mut store = ChunkStore::new();
        let mut prepared: Vec<ChunkPos> = Vec::new();
        ensure_chunks(
            &mut store,
            &mut renderer,
            &mut prepared,
            &generator,
            ChunkPos::new(0, 0),
        );

        let height = store.height_at(8, 8);
        let spawn_y = if height == 0 {
            72.0
        } else {
            height as f64 + 1.0
        };
        Ok(Self {
            renderer,
            store,
            prepared,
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
        let Some(chunk) = self.store.chunk_if_loaded(pos) else {
            return;
        };
        if let Err(e) = self
            .renderer
            .prepare_chunk(chunk, &self.store, RenderOpts::default())
        {
            eprintln!("cascade play: prepare chunk {pos:?} failed: {e}");
        }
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
            if self.store.is_chunk_loaded(t) {
                self.prepare_chunk(t);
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
            let adapter = WorldAdapter(&self.store);
            move_entity(&mut self.player, &adapter);
        } else {
            let input = Input {
                forward,
                strafe,
                jump,
                sprint: false,
                sneak,
            };
            let adapter = WorldAdapter(&self.store);
            self.player.tick(&input, &adapter);
        }
    }
}

impl eframe::App for PlayApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint();

        let now = Instant::now();
        let raw_secs = now.duration_since(self.last_instant).as_secs_f64();
        let dt = raw_secs.min(0.25) as f32;
        self.last_instant = now;
        if dt > 0.0 {
            self.fps += ((1.0 / dt) - self.fps) * 0.05;
        }
        if self.fps_log {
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
                eprintln!(
                    "cascade-fps: frames={} avg_ms={:.2} fps={:.1} loaded_chunks={} prepared_chunks={} vertices~{}",
                    self.probe_frames,
                    self.probe_secs * 1000.0 / f64::from(self.probe_frames),
                    f64::from(self.probe_frames) / self.probe_secs.max(f64::EPSILON),
                    self.store.len(),
                    self.prepared.len(),
                    vertices,
                );
                self.probe_frames = 0;
                self.probe_secs = 0.0;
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
                self.player.yaw += m.x * 0.0023;
                self.player.pitch = (self.player.pitch + m.y * 0.0023).clamp(-1.55, 1.55);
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
        ensure_chunks(
            &mut self.store,
            &mut self.renderer,
            &mut self.prepared,
            &self.generator,
            pc,
        );

        // Break / place, only if the pointer was already captured
        // before this frame (the capturing click must not edit).
        let can_act = was_captured && !escape;
        let hit = if can_act && (primary || secondary) {
            raycast_voxel(
                &self.store,
                self.player.eye_pos(),
                self.player.look_dir(),
                REACH,
            )
        } else {
            None
        };
        if primary {
            if let Some(hit) = hit {
                if self.store.set_block(hit.pos, BlockState::AIR).is_ok() {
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
                    && self.store.is_chunk_loaded(target.chunk_pos())
                    && self.store.block(target).is_air()
                    && !block_intersects_player(&self.player, target)
                    && self
                        .store
                        .set_block(target, BlockState::new(BlockId(id), 0))
                        .is_ok()
                {
                    self.reprepare_block(target);
                }
            }
        }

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
            self.store.len(),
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
    let viewport = ViewportBuilder::default()
        .with_title(TITLE)
        .with_app_id("cascade")
        .with_inner_size(vec2(1280.0, 720.0));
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
