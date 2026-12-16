//! Minecraft Java 1.8.9 title (main menu) screen.
//!
//! Layout geometry comes from `mc189_gui::screens::MainMenu`;
//! text is drawn with the vanilla bitmap font (`mc189_gui::font`)
//! sampled from the runtime `ascii.png` sheet (shadow pass at
//! (+1,+1) GUI px, vanilla `(c & 0xFCFCFC) >> 2` shading, bold
//! double-draw). The background is the rotating panorama cube
//! (`super::panorama` + `super::panorama_gl`, drawn through the
//! shared glow renderer with the atlas swapped to the packed
//! faces), under vanilla's two full-screen gradient rects
//! (white fading down from alpha 128 at the top, black fading
//! up to alpha 128 at the bottom); when the panorama faces are
//! absent the dirt-tile background is used instead. The logo
//! is vanilla's two-half draw of `textures/gui/title/
//! minecraft.png` at dest `(W/2-137, 30)`: left half source
//! `(0,0,155,44)`, right half source `(0,45,155,44)` — the
//! texture's ink bands are exactly those two 155x44 halves
//! (rows 0-43 and 45-88), and `-137` centres the 274 px of ink.
//! Buttons sample `textures/gui/widgets.png` rows
//! disabled/normal/hover at y=46/66/86 in two halves; the
//! language button samples its globe icon at y=106/126.
//!
//! All assets are read at runtime from the user's prepared
//! 1.8.9 tree (`$CASCADE_ASSETS`, else `local-assets/vanilla-1.8.9`
//! relative to the working directory, mirroring `play.rs`); no
//! asset bytes are bundled. Buttons fire on mouse-down, as in
//! vanilla. Click sounds are not played (no audio engine).
//! Escape on the main menu does nothing, as in vanilla.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::epaint::{Mesh as EguiMesh, Shape, Vertex as EguiVertex};
use eframe::egui::{
    pos2, vec2, Color32, ColorImage, Context, CursorGrab, CursorIcon, Id, Key, LayerId, Order,
    Painter, Pos2, Rect, Rounding, TextureHandle, TextureId, TextureOptions, ViewportBuilder,
    ViewportCommand,
};
use mc189_gui::font::{Font, GlyphPage};
use mc189_gui::screens::{gui_scale, scaled_dimensions, GuiAction, GuiWidget, MainMenu};
use mc189_gui::splash::{find_splashes_file, load_splashes, SplashPicker};
use mc189_render::{Camera, Environment, GlowRenderer, Lightmap16, RenderLayer, Renderer};

use crate::panorama::PanoramaFaces;
use crate::panorama_gl::{
    camera_pitch_degrees, camera_yaw_degrees, pack, panorama_fov_degrees, panorama_meshes,
};
use crate::screens_ui::{GameSettings, LangMap, ScreensUi, UiAction, UiScreen};

/// Same window title as the playable window (`play.rs::TITLE`), so
/// both windows carry one consistent name.
const WINDOW_TITLE: &str = "Cascade (1.8.9 playable slice)";

/// widgets.png button rows (texel y): disabled / normal / hover.
const ROW_DISABLED: f32 = 46.0;
const ROW_NORMAL: f32 = 66.0;
const ROW_HOVER: f32 = 86.0;
const SHEET: f32 = 256.0;

/// Bottom-left hard-coded line (not a lang key in 1.8.9).
const VERSION_LINE: &str = "Minecraft 1.8.9";
/// Bottom-right hard-coded line (not a lang key in 1.8.9).
const COPYRIGHT_LINE: &str = "Copyright Mojang AB. Do not distribute!";

/// Outcome handed back to `main` when the title window closes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TitleOutcome {
    /// Quit Game (or the window was closed): exit 0.
    #[default]
    Quit,
    /// Singleplayer loading finished: launch the playable window.
    LaunchSingleplayer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TitleScreen {
    Main,
    Loading,
    Multiplayer,
    Realms,
    Options,
}

/// Loading stage by elapsed seconds (pure; see tests).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoadingStage {
    LoadingWorld,
    BuildingTerrain,
    Finished,
}

const LOADING_WORLD_SECS: f64 = 0.7;
const LOADING_DONE_SECS: f64 = 1.6;

fn loading_stage(elapsed_secs: f64) -> LoadingStage {
    if elapsed_secs < LOADING_WORLD_SECS {
        LoadingStage::LoadingWorld
    } else if elapsed_secs < LOADING_DONE_SECS {
        LoadingStage::BuildingTerrain
    } else {
        LoadingStage::Finished
    }
}

/// One dest/source half of the logo draw (see module docs).
#[derive(Clone, Copy, Debug, PartialEq)]
struct LogoHalf {
    dest_x: f32,
    dest_y: f32,
    dest_w: f32,
    dest_h: f32,
    src_x: f32,
    src_y: f32,
    src_w: f32,
    src_h: f32,
}

/// Vanilla logo draw rects at dest origin `(W/2-137, 30)`.
/// Normal case (99.99%): two halves, `(0,0,155,44)` then
/// `(0,45,155,44)` at `+155`. Rare case (vanilla rolls
/// `updateCounter < 1e-4` once per menu creation): the first
/// half is sliced into four strips that scramble the `C`,
/// reading as the easter-egg misspelling.
fn logo_rects(scaled_w: u32, minceraft: bool) -> Vec<LogoHalf> {
    let x = (scaled_w / 2) as f32 - 137.0;
    let rect = |dest_x: f32, src_x: f32, src_y: f32, w: f32| LogoHalf {
        dest_x,
        dest_y: 30.0,
        dest_w: w,
        dest_h: 44.0,
        src_x,
        src_y,
        src_w: w,
        src_h: 44.0,
    };
    if minceraft {
        vec![
            rect(x, 0.0, 0.0, 99.0),
            rect(x + 99.0, 129.0, 0.0, 27.0),
            rect(x + 99.0 + 26.0, 126.0, 0.0, 3.0),
            rect(x + 99.0 + 26.0 + 3.0, 99.0, 0.0, 26.0),
            rect(x + 155.0, 0.0, 45.0, 155.0),
        ]
    } else {
        vec![rect(x, 0.0, 0.0, 155.0), rect(x + 155.0, 0.0, 45.0, 155.0)]
    }
}

/// Vanilla splash pulse scale: base is
/// `1.8 - |sin(ms/1000 * 2pi)| * 0.1` (1.7..1.8, two pulses per
/// second), then fits the string to ~100 GT nominal width
/// (`100 / (stringWidth + 32)`).
fn splash_scale(now_ms: u64, string_width: f32) -> f32 {
    let frac = (now_ms % 1000) as f32 / 1000.0;
    let pulse = 1.8 - (frac * std::f32::consts::TAU).sin().abs() * 0.1;
    pulse * 100.0 / (string_width + 32.0).max(1.0)
}

/// The panorama is drawn only behind the main menu; the loading,
/// multiplayer, realms and options screens use the dirt (or their
/// own) backgrounds, as in vanilla.
fn panorama_visible(screen: TitleScreen) -> bool {
    screen == TitleScreen::Main
}

/// Logo easter-egg roll (vanilla: once per menu creation,
/// probability 1e-4): drawn from the Java `Random` stream seeded
/// with the menu seed, so the roll follows the documented
/// `nextFloat()` sequence for that seed.
fn minceraft_roll(seed: i64) -> bool {
    mc189_java_math::JavaRandom::new(seed).next_float() < 1.0e-4
}

/// Date-triggered splash overrides (vanilla checks the local
/// calendar in `initGui`): Christmas Eve, New Year, Halloween.
/// The calendar date is taken at `unix_secs + offset_secs`, where
/// the offset is the local UTC offset (see
/// [`local_utc_offset_seconds`]); pass 0 for UTC.
fn date_splash_override_with_offset(unix_secs: i64, offset_secs: i64) -> Option<&'static str> {
    let days = (unix_secs + offset_secs).div_euclid(86_400);
    // Civil-from-days (proleptic Gregorian, after Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    match (month, day) {
        (12, 24) => Some("Merry X-mas!"),
        (1, 1) => Some("Happy new year!"),
        (10, 31) => Some("OOoooOOOoooo! Spooky!"),
        _ => None,
    }
}

/// [`date_splash_override_with_offset`] at the local zone offset.
fn date_splash_override(unix_secs: i64) -> Option<&'static str> {
    date_splash_override_with_offset(unix_secs, local_utc_offset_seconds(unix_secs))
}

/// Local UTC offset (seconds east of UTC) at `unix_secs`.
///
/// No timezone crate is among this game's dependencies, so the
/// offset is read from the zone database directly, in order: the
/// `$TZ` zone file (`/usr/share/zoneinfo/<name>` for a named zone,
/// or the path itself when absolute), a POSIX-style `$TZ` offset
/// (`IST-5:30`), then `/etc/localtime`. Any failure falls back to
/// UTC (offset 0).
fn local_utc_offset_seconds(unix_secs: i64) -> i64 {
    let tz_env = std::env::var("TZ").ok().filter(|v| !v.is_empty());
    let mut files: Vec<PathBuf> = Vec::new();
    if let Some(raw) = tz_env
        .as_deref()
        .and_then(|v| v.strip_prefix(':').or(Some(v)))
    {
        if raw.starts_with('/') {
            files.push(PathBuf::from(raw));
        } else if !raw.is_empty() && !raw.contains('\\') {
            files.push(PathBuf::from("/usr/share/zoneinfo").join(raw));
        }
    }
    files.push(PathBuf::from("/etc/localtime"));
    for path in &files {
        if let Ok(bytes) = std::fs::read(path) {
            if let Some(off) = offset_from_tzif(&bytes, unix_secs) {
                return off;
            }
        }
    }
    if let Some(raw) = tz_env.as_deref() {
        if let Some(off) = parse_posix_tz_offset(raw) {
            return off;
        }
    }
    0
}

/// Offset of a POSIX TZ specification's standard-time part. The
/// POSIX sign is inverted (a positive value is added to local time
/// to get UTC), so `EST5` is UTC-5 and `IST-5:30` is UTC+5:30. A
/// trailing DST rule is ignored. `None` for zone names (`EST` with
/// no digits, `Europe/Paris`, ...).
fn parse_posix_tz_offset(tz: &str) -> Option<i64> {
    let s = tz.strip_prefix(':').unwrap_or(tz);
    let rest = if let Some(after) = s.strip_prefix('<') {
        after.split_once('>')?.1
    } else {
        let name_end = s
            .find(|c: char| !(c.is_ascii_alphabetic()))
            .unwrap_or(s.len());
        if name_end == 0 {
            return None;
        }
        &s[name_end..]
    };
    let (sign, rest) = match rest.strip_prefix('-') {
        Some(r) => (-1i64, r),
        None => (1i64, rest.strip_prefix('+').unwrap_or(rest)),
    };
    // Leading hh[:mm[:ss]] numeric prefix; anything after it (a DST
    // name and rules, say) is not part of the standard offset.
    fn take_num(s: &str) -> Option<(i64, &str)> {
        let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
        if end == 0 {
            return None;
        }
        Some((s[..end].parse().ok()?, &s[end..]))
    }
    let (hours, mut rest) = take_num(rest)?;
    let mut mins = 0i64;
    let mut secs = 0i64;
    if let Some(r) = rest.strip_prefix(':') {
        let (m, r2) = take_num(r)?;
        mins = m;
        rest = r2;
        if let Some(r3) = rest.strip_prefix(':') {
            if let Some((s2, _)) = take_num(r3) {
                secs = s2;
            }
        }
    }
    if !(0..=24).contains(&hours) || !(0..60).contains(&mins) || !(0..60).contains(&secs) {
        return None;
    }
    // POSIX offset >= 0 means west of Greenwich (add it to local to
    // get UTC), hence the negation.
    Some(-sign * (hours * 3600 + mins * 60 + secs))
}

/// UTC offset from TZif file bytes (versions 1-4) at `unix_secs`:
/// the `gmtoff` of the last transition at or before the instant, or
/// of the first standard-time type before the first transition.
/// `None` on malformed input.
fn offset_from_tzif(data: &[u8], unix_secs: i64) -> Option<i64> {
    fn be_u32(data: &[u8], at: usize) -> Option<u32> {
        data.get(at..at + 4)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_be_bytes)
    }
    fn be_i64(data: &[u8], at: usize) -> Option<i64> {
        data.get(at..at + 8)
            .and_then(|b| b.try_into().ok())
            .map(i64::from_be_bytes)
    }
    fn be_i32(data: &[u8], at: usize) -> Option<i32> {
        data.get(at..at + 4)
            .and_then(|b| b.try_into().ok())
            .map(i32::from_be_bytes)
    }
    // (isutcnt, isstdcnt, leapcnt, timecnt, typecnt, charcnt)
    let counts = |at: usize| -> Option<(usize, usize, usize, usize, usize, usize)> {
        if data.get(at..at + 4)? != b"TZif" {
            return None;
        }
        Some((
            be_u32(data, at + 20)? as usize,
            be_u32(data, at + 24)? as usize,
            be_u32(data, at + 28)? as usize,
            be_u32(data, at + 32)? as usize,
            be_u32(data, at + 36)? as usize,
            be_u32(data, at + 40)? as usize,
        ))
    };
    let block_len = |c: &(usize, usize, usize, usize, usize, usize), wide: bool| -> usize {
        let (isut, isstd, leap, time, typ, chr) = *c;
        let tsz = if wide { 8 } else { 4 };
        let lsz = if wide { 12 } else { 8 };
        44 + time * tsz + time + typ * 6 + chr + leap * lsz + isstd + isut
    };
    let version = *data.get(4)?;
    let (header_at, wide) = if version == 0 || version == b'1' {
        (0usize, false)
    } else if (b'2'..=b'4').contains(&version) {
        // Skip the v1 block; the 8-byte-time block follows.
        (block_len(&counts(0)?, false), true)
    } else {
        return None;
    };
    let (isut, isstd, leap, timecnt, typecnt, charcnt) = counts(header_at)?;
    if typecnt == 0 {
        return None;
    }
    let tsz = if wide { 8 } else { 4 };
    let trans_at = header_at + 44;
    let idx_at = trans_at + timecnt * tsz;
    let types_at = idx_at + timecnt;
    let gmtoff = |i: usize| -> Option<i64> {
        if i >= typecnt {
            return None;
        }
        be_i32(data, types_at + i * 6).map(i64::from)
    };
    let is_dst = |i: usize| -> Option<u8> { data.get(types_at + i * 6 + 4).copied() };
    let _ = (isut, isstd, leap, charcnt); // sizes already bounded via block math below
    if types_at + typecnt * 6 > data.len() {
        return None;
    }
    let mut chosen: Option<usize> = None;
    for k in 0..timecnt {
        let t = if wide {
            be_i64(data, trans_at + k * 8)?
        } else {
            be_i32(data, trans_at + k * 4)? as i64
        };
        if t > unix_secs {
            break;
        }
        chosen = Some(*data.get(idx_at + k)? as usize);
    }
    match chosen {
        Some(idx) => gmtoff(idx),
        None => (0..typecnt)
            .find(|&i| is_dst(i) == Some(0))
            .or(Some(0))
            .and_then(gmtoff),
    }
}

/// First enabled widget containing the GUI point, if any.
fn hit_widget(widgets: &[GuiWidget], x: f32, y: f32) -> Option<&GuiWidget> {
    widgets
        .iter()
        .find(|w| w.enabled && x >= w.x && x < w.x + w.w && y >= w.y && y < w.y + w.h)
}

/// Vanilla `§` colour palette (index 0..=15).
const SECTION_COLORS: [(u8, u8, u8); 16] = [
    (0x00, 0x00, 0x00),
    (0x00, 0x00, 0xAA),
    (0x00, 0xAA, 0x00),
    (0x00, 0xAA, 0xAA),
    (0xAA, 0x00, 0x00),
    (0xAA, 0x00, 0xAA),
    (0xFF, 0xAA, 0x00),
    (0xAA, 0xAA, 0xAA),
    (0x55, 0x55, 0x55),
    (0x55, 0x55, 0xFF),
    (0x55, 0xFF, 0x55),
    (0x55, 0xFF, 0xFF),
    (0xFF, 0x55, 0x55),
    (0xFF, 0x55, 0xFF),
    (0xFF, 0xFF, 0x55),
    (0xFF, 0xFF, 0xFF),
];

fn shadow_rgb(rgb: (u8, u8, u8)) -> (u8, u8, u8) {
    (
        (rgb.0 & 0xFC) >> 2,
        (rgb.1 & 0xFC) >> 2,
        (rgb.2 & 0xFC) >> 2,
    )
}

fn rgb32(rgb: (u8, u8, u8)) -> Color32 {
    Color32::from_rgb(rgb.0, rgb.1, rgb.2)
}

/// Built-in English fallbacks for menu keys absent from the
/// `screens_ui` default table (values verified in the local
/// `en_US.lang`).
fn fallback_en(key: &str) -> Option<&'static str> {
    Some(match key {
        "menu.singleplayer" => "Singleplayer",
        "menu.multiplayer" => "Multiplayer",
        "menu.online" => "Minecraft Realms",
        "menu.loadingLevel" => "Loading world",
        "menu.generatingTerrain" => "Building terrain",
        "multiplayer.title" => "Play Multiplayer",
        "gui.back" => "Back",
        _ => return None,
    })
}

/// Prepared-trees root candidates, mirroring `play.rs::load_atlas`.
fn resolve_assets_root() -> Option<PathBuf> {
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
    candidates.into_iter().find(|p| p.is_dir())
}

/// First existing asset path for `rel` (a `textures/...` path)
/// under a prepared root.
fn find_asset(root: &Path, rel: &str) -> Option<PathBuf> {
    [
        format!("assets/minecraft/{rel}"),
        format!("minecraft/{rel}"),
        rel.to_string(),
        format!("textures/{rel}"),
    ]
    .iter()
    .map(|r| root.join(r))
    .find(|p| p.is_file())
}

fn find_lang_dir(root: &Path) -> Option<PathBuf> {
    ["assets/minecraft/lang", "minecraft/lang", "lang"]
        .iter()
        .map(|r| root.join(r))
        .find(|p| p.join("en_US.lang").is_file())
}

/// Decode a PNG (any colour type, incl. the palette logo) into an
/// egui texture. `None` (with a loud log) when absent/undecodable.
fn load_texture(ctx: &Context, name: &str, path: &Path) -> Option<TextureHandle> {
    let dyn_img = match image::ImageReader::open(path)
        .map_err(|e| e.to_string())
        .and_then(|r| r.decode().map_err(|e| e.to_string()))
    {
        Ok(img) => img,
        Err(e) => {
            eprintln!("cascade title: cannot decode {} ({e})", path.display());
            return None;
        }
    };
    let rgba = dyn_img.to_rgba8();
    let (w, h) = (rgba.width(), rgba.height());
    let image = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
    Some(ctx.load_texture(name, image, TextureOptions::NEAREST))
}

/// One glyph prepared for drawing (metrics resolved up front so
/// the draw passes can borrow the texture caches mutably).
#[derive(Clone, Copy)]
struct GlyphItem {
    page: GlyphPage,
    /// Pen x offset within the string (GUI px).
    x_offset: f32,
    /// Ink left trim inside the cell (GUI px, pre-scale).
    left_trim: f32,
    rect: mc189_gui::font::GlyphRect,
    bold: bool,
    color: (u8, u8, u8),
}

struct TitleApp {
    outcome: Arc<Mutex<TitleOutcome>>,
    start: Instant,
    screen: TitleScreen,
    loading_started: Option<Instant>,
    renderer: Option<GlowRenderer>,
    panorama: Option<Vec<mc189_render::Mesh>>,
    assets_root: Option<PathBuf>,
    widgets_tex: Option<TextureHandle>,
    dirt_tex: Option<TextureHandle>,
    logo_tex: Option<TextureHandle>,
    font_tex: Option<TextureHandle>,
    font: Option<Font>,
    unicode_textures: HashMap<u8, Option<(TextureHandle, u32, u32)>>,
    lang: LangMap,
    menu: MainMenu,
    /// Logo easter egg rolled once at creation (vanilla: a
    /// `Random.nextFloat() < 1e-4` check in the constructor).
    minceraft: bool,
    settings: GameSettings,
    screens: ScreensUi,
    last_zoom: f32,
    cursor_sent: bool,
}

impl TitleApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        outcome: Arc<Mutex<TitleOutcome>>,
    ) -> Result<TitleApp, mc189_render::RenderError> {
        let ctx = &cc.egui_ctx;
        // Wake the first frame on X11 (same lever as play.rs).
        ctx.request_repaint();
        ctx.send_viewport_cmd(ViewportCommand::CursorGrab(CursorGrab::None));
        ctx.send_viewport_cmd(ViewportCommand::CursorVisible(true));

        let mut renderer = GlowRenderer::new_from_eframe(cc)?;
        let assets_root = resolve_assets_root();
        if assets_root.is_none() {
            eprintln!(
                "cascade title: no prepared asset tree found (set CASCADE_ASSETS); \
                 panorama/logo/font will be missing"
            );
        }

        // Panorama cube (fallback: dirt tiles in the egui pass).
        let mut panorama = None;
        if let Some(root) = assets_root.as_deref() {
            match PanoramaFaces::load_from_assets(root) {
                Ok(faces) => {
                    let packed = pack(&faces);
                    renderer.set_atlas(&packed.image);
                    renderer.set_lightmap(&Lightmap16::generate(1.0, 1.0));
                    panorama = Some(panorama_meshes(&packed, 10.0).to_vec());
                }
                Err(e) => eprintln!("cascade title: panorama unavailable, dirt fallback ({e})"),
            }
        }

        let load_rel = |name: &str, rel: &str| -> Option<TextureHandle> {
            let root = assets_root.as_deref()?;
            let path = find_asset(root, rel)?;
            load_texture(ctx, name, &path)
        };
        let widgets_tex = load_rel("mc189-title-widgets", "textures/gui/widgets.png");
        let dirt_tex = load_rel("mc189-title-dirt", "textures/blocks/dirt.png");
        let logo_tex = load_rel("mc189-title-logo", "textures/gui/title/minecraft.png");
        let font_tex = load_rel("mc189-title-ascii", "textures/font/ascii.png");
        let font = assets_root
            .as_deref()
            .and_then(|root| match Font::load(root) {
                Ok(f) => Some(f),
                Err(e) => {
                    eprintln!("cascade title: bitmap font unavailable: {e}");
                    None
                }
            });
        let lang = match assets_root.as_deref().and_then(find_lang_dir) {
            Some(dir) => LangMap::load("en_US", Some(&dir)),
            None => LangMap::new("en_US"),
        };

        // Splash: one line per menu visit from the runtime file,
        // with the vanilla date overrides taking precedence.
        let now_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as i64)
            .unwrap_or(0)
            ^ i64::from(std::process::id());
        // 1-in-10000 logo scramble, rolled once per visit.
        let minceraft = minceraft_roll(seed);
        let splash = date_splash_override(now_unix)
            .map(str::to_string)
            .or_else(|| {
                assets_root
                    .as_deref()
                    .and_then(find_splashes_file)
                    .and_then(|p| load_splashes(&p).ok())
                    .and_then(|lines| SplashPicker::pick_seeded(&lines, seed).map(str::to_string))
            })
            .unwrap_or_default();

        Ok(TitleApp {
            outcome,
            start: Instant::now(),
            screen: TitleScreen::Main,
            loading_started: None,
            renderer: Some(renderer),
            panorama,
            assets_root,
            widgets_tex,
            dirt_tex,
            logo_tex,
            font_tex,
            font,
            unicode_textures: HashMap::new(),
            lang,
            menu: MainMenu::new(splash),
            minceraft,
            settings: GameSettings::new(),
            screens: ScreensUi::new(),
            last_zoom: 1.0,
            cursor_sent: true,
        })
    }

    fn lang_text(&self, key: &str) -> String {
        let v = self.lang.get(key);
        if v == key {
            fallback_en(key).unwrap_or(key).to_string()
        } else {
            v.to_string()
        }
    }

    fn finish(&mut self, ctx: &Context, outcome: TitleOutcome) {
        if let Ok(mut slot) = self.outcome.lock() {
            *slot = outcome;
        }
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    /// GUI-scale geometry for this frame: (scale, scaled_w,
    /// scaled_h, points per GUI px, physical w, physical h).
    fn frame_geometry(&self, ctx: &Context) -> (u32, u32, u32, f32, u32, u32) {
        let rect = ctx.screen_rect();
        let ppp = ctx.pixels_per_point().max(0.01);
        let fb_w = ((rect.width() * ppp).max(1.0)) as u32;
        let fb_h = ((rect.height() * ppp).max(1.0)) as u32;
        let scale = gui_scale(fb_w, fb_h, self.settings.gui_scale.raw(), false).max(1);
        let (sw, sh) = scaled_dimensions(fb_w, fb_h, scale);
        (scale, sw, sh, scale as f32 / ppp, fb_w, fb_h)
    }

    fn draw_panorama(&mut self, fb_w: u32, fb_h: u32, sw: u32, sh: u32) {
        let (Some(renderer), Some(meshes)) = (self.renderer.as_mut(), self.panorama.as_ref())
        else {
            return;
        };
        renderer.resize(fb_w, fb_h);
        let elapsed = self.start.elapsed().as_secs_f64();
        let cam = Camera {
            pos: [0.0, 0.0, 0.0],
            yaw: camera_yaw_degrees(elapsed),
            pitch: camera_pitch_degrees(elapsed),
            fov: panorama_fov_degrees(sw, sh),
        };
        let env = Environment {
            fog_color: [0.0, 0.0, 0.0],
            fog_start: 0.0,
            fog_end: f32::INFINITY,
            sky_brightness: 1.0,
        };
        renderer.begin_frame(&cam, &env);
        for mesh in meshes {
            renderer.draw_mesh(mesh, RenderLayer::Solid);
        }
        renderer.present();
    }

    fn gui_rect(x: f32, y: f32, w: f32, h: f32, unit: f32, min: Pos2) -> Rect {
        Rect::from_min_size(
            pos2(min.x + x * unit, min.y + y * unit),
            vec2(w * unit, h * unit),
        )
    }

    fn sheet_uv(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_max(
            pos2(x / SHEET, y / SHEET),
            pos2((x + w) / SHEET, (y + h) / SHEET),
        )
    }

    /// Dirt-tile background (32 GUI px tiles tinted 0x40), or a
    /// flat dark fill when the texture is absent.
    fn draw_dirt(&self, painter: &Painter, sw: u32, sh: u32, unit: f32, min: Pos2) {
        let full = Self::gui_rect(0.0, 0.0, sw as f32, sh as f32, unit, min);
        match &self.dirt_tex {
            Some(tex) => {
                let tint = Color32::from_rgb(64, 64, 64);
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                let mut ty = 0.0f32;
                while ty < sh as f32 {
                    let mut tx = 0.0f32;
                    while tx < sw as f32 {
                        let tile = Self::gui_rect(tx, ty, 32.0, 32.0, unit, min);
                        painter.image(tex.id(), tile, uv, tint);
                        tx += 32.0;
                    }
                    ty += 32.0;
                }
            }
            None => {
                painter.rect_filled(full, Rounding::ZERO, Color32::from_rgb(48, 48, 48));
            }
        }
    }

    /// Vanilla gradients over the panorama: two full-screen
    /// rects — white at alpha 128 at the top fading to 0 at the
    /// bottom, then black at alpha 0 at the top fading to 128
    /// at the bottom (vertex-alpha interpolated in vanilla;
    /// banded per physical row here).
    fn draw_gradients(&self, painter: &Painter, sw: u32, sh: u32, unit: f32, min: Pos2) {
        let bands = ((sh as f32 * unit).ceil() as u32).max(1);
        let band_h = sh as f32 / bands as f32;
        let fade = |painter: &Painter, top: (u8, u8, u8, u8), bot: (u8, u8, u8, u8)| {
            for i in 0..bands {
                // Alpha/colour interpolated at the band centre.
                let t = (i as f32 + 0.5) / bands as f32;
                let lerp = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
                let (r, g, b, a) = (
                    lerp(top.0, bot.0),
                    lerp(top.1, bot.1),
                    lerp(top.2, bot.2),
                    lerp(top.3, bot.3),
                );
                let rect = Self::gui_rect(
                    0.0,
                    band_h * i as f32,
                    sw as f32,
                    band_h * 1.05 + 0.01,
                    unit,
                    min,
                );
                painter.rect_filled(
                    rect,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(r, g, b, a),
                );
            }
        };
        fade(painter, (255, 255, 255, 128), (255, 255, 255, 0));
        fade(painter, (0, 0, 0, 0), (0, 0, 0, 128));
    }

    /// Resolve glyph draw items for `text` with default colour
    /// `base` (section codes override per glyph).
    fn glyph_items(&self, text: &str, base: (u8, u8, u8)) -> Vec<GlyphItem> {
        let Some(font) = &self.font else {
            return Vec::new();
        };
        font.layout(text)
            .into_iter()
            .filter_map(|quad| {
                let rect = font.glyph_rect(quad.codepoint)?;
                let cp = quad.codepoint as u32;
                let left_trim = match rect.page {
                    GlyphPage::Ascii => rect.x as f32 - (cp % 16) as f32 * 8.0,
                    GlyphPage::Unicode(_) => rect.x as f32 - ((cp & 0xFF) % 16) as f32 * 16.0,
                };
                let color = match quad.style.color {
                    Some(c) => SECTION_COLORS[(c & 0xF) as usize],
                    None => base,
                };
                Some(GlyphItem {
                    page: rect.page,
                    x_offset: quad.x_offset,
                    left_trim,
                    rect,
                    bold: quad.bold,
                    color,
                })
            })
            .collect()
    }

    fn string_width(&self, text: &str) -> f32 {
        self.font.as_ref().map_or(0.0, |f| f.string_width(text))
    }

    /// Texture (id, w, h, x/y dest scale) for a glyph item's page.
    fn glyph_texture(
        &mut self,
        ctx: &Context,
        item: &GlyphItem,
    ) -> Option<(TextureId, f32, f32, f32, f32)> {
        match item.page {
            GlyphPage::Ascii => self
                .font_tex
                .as_ref()
                .map(|t| (t.id(), 128.0, 128.0, 1.0, 1.0)),
            GlyphPage::Unicode(page) => {
                let entry = self.unicode_textures.entry(page).or_insert_with(|| {
                    let font = self.font.as_ref()?;
                    let img = font.unicode_page(page)?;
                    let image = ColorImage::from_rgba_unmultiplied(
                        [img.width as usize, img.height as usize],
                        &img.rgba,
                    );
                    let tex = ctx.load_texture(
                        format!("mc189-title-unicode-{page:02x}"),
                        image,
                        TextureOptions::NEAREST,
                    );
                    Some((tex, img.width, img.height))
                });
                entry
                    .as_ref()
                    .map(|(t, w, h)| (t.id(), *w as f32, *h as f32, 0.5, 0.5))
            }
        }
    }

    /// Axis-aligned bitmap text, top-left at GUI (`origin_x`,
    /// `origin_y`), optionally shadowed and bold-doubled.
    #[allow(clippy::too_many_arguments)]
    fn draw_bitmap_text(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        origin_x: f32,
        origin_y: f32,
        unit: f32,
        min: Pos2,
        text: &str,
        color: (u8, u8, u8),
        shadow: bool,
    ) {
        let items = self.glyph_items(text, color);
        if items.is_empty() {
            return;
        }
        // (offset, colour fn, bold only)
        let mut passes: Vec<(f32, f32, bool, bool)> = Vec::new();
        if shadow {
            passes.push((1.0, 1.0, false, true));
        }
        passes.push((1.0, 0.0, true, false));
        passes.push((0.0, 0.0, false, false));
        for &(ox, oy, bold_only, is_shadow) in &passes {
            for item in &items {
                if bold_only && !item.bold {
                    continue;
                }
                let Some((tex_id, tex_w, tex_h, sx, sy)) = self.glyph_texture(ctx, item) else {
                    continue;
                };
                let rgb = if is_shadow {
                    shadow_rgb(item.color)
                } else {
                    item.color
                };
                let uv = Rect::from_min_max(
                    pos2(item.rect.x as f32 / tex_w, item.rect.y as f32 / tex_h),
                    pos2(
                        (item.rect.x + item.rect.width) as f32 / tex_w,
                        (item.rect.y + item.rect.height) as f32 / tex_h,
                    ),
                );
                let dest = Self::gui_rect(
                    origin_x + ox + item.x_offset + item.left_trim * sx,
                    origin_y + oy,
                    item.rect.width as f32 * sx,
                    item.rect.height as f32 * sy,
                    unit,
                    min,
                );
                painter.image(tex_id, dest, uv, rgb32(rgb));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_centered_text(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        center_x: f32,
        y: f32,
        sw: f32,
        unit: f32,
        min: Pos2,
        text: &str,
        color: (u8, u8, u8),
    ) {
        let _ = sw;
        let w = self.string_width(text);
        self.draw_bitmap_text(
            ctx,
            painter,
            center_x - w / 2.0,
            y,
            unit,
            min,
            text,
            color,
            true,
        );
    }

    /// Rotated, pulsing yellow splash (vanilla transform:
    /// anchor `(W/2+90, 70)`, rotate -20°, pulse/fit scale,
    /// centred, shadowed).
    fn draw_splash(&mut self, ctx: &Context, painter: &Painter, sw: u32, unit: f32, min: Pos2) {
        let text = self.menu.splash_text.clone();
        if text.is_empty() || self.font.is_none() {
            return;
        }
        let width = self.string_width(&text);
        let now_ms = self.start.elapsed().as_millis() as u64;
        let f = splash_scale(now_ms, width);
        let items = self.glyph_items(&text, (255, 255, 0));
        if items.is_empty() {
            return;
        }
        let anchor = pos2(min.x + ((sw / 2) as f32 + 90.0) * unit, min.y + 70.0 * unit);
        let (s, c) = (20.0f32.to_radians().sin(), 20.0f32.to_radians().cos());
        let mut meshes: Vec<(TextureId, EguiMesh)> = Vec::new();
        // (local offset, shadow?)
        for &(ox, oy, is_shadow) in &[(1.0f32, 1.0f32, true), (0.0, 0.0, false)] {
            for item in &items {
                let Some((tex_id, tex_w, tex_h, sx, sy)) = self.glyph_texture(ctx, item) else {
                    continue;
                };
                let rgb = if is_shadow {
                    shadow_rgb(item.color)
                } else {
                    item.color
                };
                let lx = ox + item.x_offset + item.left_trim * sx - width / 2.0;
                let ly = oy - 8.0;
                let gw = item.rect.width as f32 * sx;
                let gh = item.rect.height as f32 * sy;
                let corners = [(lx, ly), (lx + gw, ly), (lx + gw, ly + gh), (lx, ly + gh)];
                let uvs = [
                    pos2(item.rect.x as f32 / tex_w, item.rect.y as f32 / tex_h),
                    pos2(
                        (item.rect.x + item.rect.width) as f32 / tex_w,
                        item.rect.y as f32 / tex_h,
                    ),
                    pos2(
                        (item.rect.x + item.rect.width) as f32 / tex_w,
                        (item.rect.y + item.rect.height) as f32 / tex_h,
                    ),
                    pos2(
                        item.rect.x as f32 / tex_w,
                        (item.rect.y + item.rect.height) as f32 / tex_h,
                    ),
                ];
                let slot = match meshes.iter_mut().find(|(id, _)| *id == tex_id) {
                    Some(slot) => slot,
                    None => {
                        meshes.push((tex_id, EguiMesh::with_texture(tex_id)));
                        meshes.last_mut().expect("just pushed")
                    }
                };
                let base = slot.1.vertices.len() as u32;
                for (i, &(cx, cy)) in corners.iter().enumerate() {
                    // Scale, then tilt so the right end rises.
                    let (px, py) = (cx * f, cy * f);
                    let pos = pos2(
                        anchor.x + (c * px + s * py) * unit,
                        anchor.y + (-s * px + c * py) * unit,
                    );
                    slot.1.vertices.push(EguiVertex {
                        pos,
                        uv: uvs[i],
                        color: rgb32(rgb),
                    });
                }
                slot.1.indices.extend_from_slice(&[
                    base,
                    base + 1,
                    base + 2,
                    base,
                    base + 2,
                    base + 3,
                ]);
            }
        }
        for (_, mesh) in meshes {
            painter.add(Shape::mesh(mesh));
        }
    }

    /// One widgets.png button (two-half face sampling); returns
    /// true when clicked (mouse-down edge, enabled, hovered).
    #[allow(clippy::too_many_arguments)]
    fn draw_button(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        rect_gui: (f32, f32, f32, f32),
        unit: f32,
        min: Pos2,
        label: &str,
        enabled: bool,
        hovered: bool,
        primary_pressed: bool,
    ) -> bool {
        let (x, y, w, h) = rect_gui;
        let (row, rgb, fallback) = if !enabled {
            (ROW_DISABLED, (160, 160, 160), Color32::from_rgb(43, 43, 43))
        } else if hovered {
            (ROW_HOVER, (255, 255, 160), Color32::from_rgb(110, 110, 110))
        } else {
            (ROW_NORMAL, (224, 224, 224), Color32::from_rgb(80, 80, 80))
        };
        match &self.widgets_tex {
            Some(tex) => {
                let half = w / 2.0;
                let left = Self::gui_rect(x, y, half, 20.0, unit, min);
                let right = Self::gui_rect(x + half, y, w - half, 20.0, unit, min);
                painter.image(
                    tex.id(),
                    left,
                    Self::sheet_uv(0.0, row, half, 20.0),
                    Color32::WHITE,
                );
                painter.image(
                    tex.id(),
                    right,
                    Self::sheet_uv(200.0 - w + half, row, w - half, 20.0),
                    Color32::WHITE,
                );
            }
            None => {
                let rect = Self::gui_rect(x, y, w, h, unit, min);
                painter.rect_filled(rect, Rounding::ZERO, fallback);
            }
        }
        let tw = self.string_width(label);
        self.draw_bitmap_text(
            ctx,
            painter,
            x + (w - tw) / 2.0,
            y + 6.0,
            unit,
            min,
            label,
            rgb,
            true,
        );
        enabled && hovered && primary_pressed
    }

    /// Language button: globe icon from `widgets.png` at
    /// `(0, 106)` (normal) / `(0, 126)` (hover), 20x20, no label.
    #[allow(clippy::too_many_arguments)]
    fn draw_language_button(
        &self,
        painter: &Painter,
        rect_gui: (f32, f32, f32, f32),
        unit: f32,
        min: Pos2,
        enabled: bool,
        hovered: bool,
        primary_pressed: bool,
    ) -> bool {
        let (x, y, w, h) = rect_gui;
        let row = if hovered { 126.0 } else { 106.0 };
        match &self.widgets_tex {
            Some(tex) => {
                let dest = Self::gui_rect(x, y, w, h, unit, min);
                painter.image(
                    tex.id(),
                    dest,
                    Self::sheet_uv(0.0, row, 20.0, 20.0),
                    Color32::WHITE,
                );
            }
            None => {
                let rect = Self::gui_rect(x, y, w, h, unit, min);
                painter.rect_filled(rect, Rounding::ZERO, Color32::from_rgb(80, 80, 80));
            }
        }
        enabled && hovered && primary_pressed
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_main(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        sw: u32,
        sh: u32,
        unit: f32,
        min: Pos2,
        pointer_gui: Option<Pos2>,
        primary_pressed: bool,
    ) -> Option<GuiAction> {
        if self.panorama.is_none() {
            self.draw_dirt(painter, sw, sh, unit, min);
        } else {
            self.draw_gradients(painter, sw, sh, unit, min);
        }

        // Logo (two halves, or the rare sliced variant).
        if let Some(tex) = self.logo_tex.clone() {
            for half in logo_rects(sw, self.minceraft) {
                let dest = Self::gui_rect(
                    half.dest_x,
                    half.dest_y,
                    half.dest_w,
                    half.dest_h,
                    unit,
                    min,
                );
                let uv = Self::sheet_uv(half.src_x, half.src_y, half.src_w, half.src_h);
                painter.image(tex.id(), dest, uv, Color32::WHITE);
            }
        }

        self.draw_splash(ctx, painter, sw, unit, min);

        // Buttons from the pure layout model.
        let widgets = self.menu.layout(sw as f32, sh as f32);
        let hovered_id = pointer_gui
            .and_then(|p| hit_widget(&widgets, p.x, p.y))
            .map(|w| w.id.to_string());
        let mut action = None;
        for w in &widgets {
            let hovered = hovered_id.as_deref() == Some(w.id);
            if w.id == "language" {
                if self.draw_language_button(
                    painter,
                    (w.x, w.y, w.w, w.h),
                    unit,
                    min,
                    w.enabled,
                    hovered,
                    primary_pressed,
                ) {
                    action = Some(self.menu.activate(w.id));
                }
                continue;
            }
            let label = self.lang_text(&w.label);
            let clicked = self.draw_button(
                ctx,
                painter,
                (w.x, w.y, w.w, w.h),
                unit,
                min,
                &label,
                w.enabled,
                hovered,
                primary_pressed,
            );
            if clicked {
                action = Some(self.menu.activate(w.id));
            }
        }

        // Corner lines (hard-coded in vanilla).
        let y = sh as f32 - 10.0;
        self.draw_bitmap_text(
            ctx,
            painter,
            2.0,
            y,
            unit,
            min,
            VERSION_LINE,
            (255, 255, 255),
            true,
        );
        let cw = self.string_width(COPYRIGHT_LINE);
        self.draw_bitmap_text(
            ctx,
            painter,
            sw as f32 - cw - 2.0,
            y,
            unit,
            min,
            COPYRIGHT_LINE,
            (255, 255, 255),
            true,
        );
        action
    }

    fn draw_loading(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        sw: u32,
        sh: u32,
        unit: f32,
        min: Pos2,
    ) -> LoadingStage {
        self.draw_dirt(painter, sw, sh, unit, min);
        let elapsed = self
            .loading_started
            .map_or(0.0, |t| t.elapsed().as_secs_f64());
        let stage = loading_stage(elapsed);
        let key = match stage {
            LoadingStage::Finished => "menu.generatingTerrain",
            LoadingStage::LoadingWorld => "menu.loadingLevel",
            LoadingStage::BuildingTerrain => "menu.generatingTerrain",
        };
        let label = self.lang_text(key);
        self.draw_centered_text(
            ctx,
            painter,
            sw as f32 / 2.0,
            sh as f32 / 2.0 - 10.0,
            sw as f32,
            unit,
            min,
            &label,
            (255, 255, 255),
        );
        stage
    }

    /// Minimal server-list screen: dirt background, title, and a
    /// working Cancel button (server entries/joining are not
    /// wired in the title flow; the CLI `--status` /
    /// `--offline-login` commands cover connecting).
    #[allow(clippy::too_many_arguments)]
    fn draw_multiplayer(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        sw: u32,
        sh: u32,
        unit: f32,
        min: Pos2,
        pointer_gui: Option<Pos2>,
        primary_pressed: bool,
    ) -> bool {
        self.draw_dirt(painter, sw, sh, unit, min);
        let title = self.lang_text("multiplayer.title");
        self.draw_centered_text(
            ctx,
            painter,
            sw as f32 / 2.0,
            20.0,
            sw as f32,
            unit,
            min,
            &title,
            (255, 255, 255),
        );
        let label = self.lang_text("gui.cancel");
        let (x, y) = (sw as f32 / 2.0 - 100.0, sh as f32 - 29.0);
        let hovered =
            pointer_gui.is_some_and(|p| p.x >= x && p.x < x + 200.0 && p.y >= y && p.y < y + 20.0);
        self.draw_button(
            ctx,
            painter,
            (x, y, 200.0, 20.0),
            unit,
            min,
            &label,
            true,
            hovered,
            primary_pressed,
        )
    }

    /// Minimal Realms message screen: dirt background, title,
    /// explanatory lines, and a working Back button.
    #[allow(clippy::too_many_arguments)]
    fn draw_realms(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        sw: u32,
        sh: u32,
        unit: f32,
        min: Pos2,
        pointer_gui: Option<Pos2>,
        primary_pressed: bool,
    ) -> bool {
        self.draw_dirt(painter, sw, sh, unit, min);
        let title = self.lang_text("menu.online");
        self.draw_centered_text(
            ctx,
            painter,
            sw as f32 / 2.0,
            20.0,
            sw as f32,
            unit,
            min,
            &title,
            (255, 255, 255),
        );
        for (i, line) in [
            "Realms servers are not available in this build.",
            "Singleplayer works from the main menu.",
        ]
        .iter()
        .enumerate()
        {
            self.draw_centered_text(
                ctx,
                painter,
                sw as f32 / 2.0,
                sh as f32 / 2.0 - 20.0 + 14.0 * i as f32,
                sw as f32,
                unit,
                min,
                line,
                (255, 255, 255),
            );
        }
        let label = self.lang_text("gui.back");
        let (x, y) = (sw as f32 / 2.0 - 100.0, sh as f32 - 29.0);
        let hovered =
            pointer_gui.is_some_and(|p| p.x >= x && p.x < x + 200.0 && p.y >= y && p.y < y + 20.0);
        self.draw_button(
            ctx,
            painter,
            (x, y, 200.0, 20.0),
            unit,
            min,
            &label,
            true,
            hovered,
            primary_pressed,
        )
    }
}

impl eframe::App for TitleApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint();
        if !self.cursor_sent {
            ctx.send_viewport_cmd(ViewportCommand::CursorGrab(CursorGrab::None));
            ctx.send_viewport_cmd(ViewportCommand::CursorVisible(true));
            self.cursor_sent = true;
        }
        ctx.set_cursor_icon(CursorIcon::Default);

        let (scale, sw, sh, unit, fb_w, fb_h) = self.frame_geometry(ctx);
        let screen_min = ctx.screen_rect().min;

        // GUI-scale zoom while the options screens are up (they
        // lay out in GUI points, like in play.rs; resetting to
        // 1.0 for the title screens keeps their conversion
        // above exact on the next frame).
        let desired_zoom = if self.screen == TitleScreen::Options {
            scale as f32
        } else {
            1.0
        };
        if (desired_zoom - self.last_zoom).abs() > f32::EPSILON {
            self.last_zoom = desired_zoom;
            ctx.set_zoom_factor(desired_zoom);
        }

        let (pointer_points, primary_pressed, escape) = ctx.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.primary_pressed(),
                i.key_pressed(Key::Escape),
            )
        });
        let pointer_gui = pointer_points.map(|p| {
            pos2(
                (p.x - screen_min.x) / unit.max(0.001),
                (p.y - screen_min.y) / unit.max(0.001),
            )
        });

        if panorama_visible(self.screen) {
            self.draw_panorama(fb_w, fb_h, sw, sh);
        }

        let painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("cascade-title")));

        match self.screen {
            TitleScreen::Main => {
                if let Some(action) = self.draw_main(
                    ctx,
                    &painter,
                    sw,
                    sh,
                    unit,
                    screen_min,
                    pointer_gui,
                    primary_pressed,
                ) {
                    match action {
                        GuiAction::OpenSingleplayer => {
                            self.screen = TitleScreen::Loading;
                            self.loading_started = Some(Instant::now());
                        }
                        GuiAction::OpenMultiplayer => {
                            self.screen = TitleScreen::Multiplayer;
                        }
                        GuiAction::OpenRealms => {
                            self.screen = TitleScreen::Realms;
                        }
                        GuiAction::OpenOptions => {
                            self.screens.open(UiScreen::Options);
                            self.screen = TitleScreen::Options;
                        }
                        GuiAction::OpenLanguage => {
                            self.screens.open(UiScreen::Language);
                            self.screen = TitleScreen::Options;
                        }
                        GuiAction::Quit => self.finish(ctx, TitleOutcome::Quit),
                        GuiAction::Back | GuiAction::None => {}
                        GuiAction::CreateWorld { .. }
                        | GuiAction::SelectWorld { .. }
                        | GuiAction::JoinServer { .. } => {}
                    }
                }
                // Escape on the title screen does nothing (vanilla).
            }
            TitleScreen::Loading => {
                if self.draw_loading(ctx, &painter, sw, sh, unit, screen_min)
                    == LoadingStage::Finished
                {
                    self.finish(ctx, TitleOutcome::LaunchSingleplayer);
                }
            }
            TitleScreen::Multiplayer => {
                let back = self.draw_multiplayer(
                    ctx,
                    &painter,
                    sw,
                    sh,
                    unit,
                    screen_min,
                    pointer_gui,
                    primary_pressed,
                );
                if back || escape {
                    self.screen = TitleScreen::Main;
                }
            }
            TitleScreen::Realms => {
                let back = self.draw_realms(
                    ctx,
                    &painter,
                    sw,
                    sh,
                    unit,
                    screen_min,
                    pointer_gui,
                    primary_pressed,
                );
                if back || escape {
                    self.screen = TitleScreen::Main;
                }
            }
            TitleScreen::Options => {
                let root = self
                    .assets_root
                    .clone()
                    .unwrap_or_else(|| PathBuf::from("local-assets/vanilla-1.8.9"));
                let action = self.screens.draw(ctx, &mut self.settings, &root);
                if let Some(UiAction::ToggleFullscreen(on)) = action {
                    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(on));
                } else if matches!(action, Some(UiAction::Done)) && !self.screens.is_open() {
                    self.screen = TitleScreen::Main;
                }
                if !self.screens.is_open() {
                    self.screen = TitleScreen::Main;
                }
            }
        }
    }
}

/// Run the title window. Returns the outcome chosen in the menu,
/// or `Err(1)` when the window/renderer could not be created.
pub fn run() -> Result<TitleOutcome, i32> {
    let outcome: Arc<Mutex<TitleOutcome>> = Arc::new(Mutex::new(TitleOutcome::Quit));
    let outcome_cb = outcome.clone();
    let viewport = ViewportBuilder::default()
        .with_title(WINDOW_TITLE)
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
        WINDOW_TITLE,
        options,
        Box::new(move |cc| match TitleApp::new(cc, outcome_cb.clone()) {
            Ok(app) => Ok(Box::new(app) as Box<dyn eframe::App>),
            Err(e) => Err(Box::new(e) as Box<dyn std::error::Error + Send + Sync>),
        }),
    );
    match result {
        Ok(()) => Ok(match outcome.lock() {
            Ok(v) => *v,
            Err(poisoned) => *poisoned.into_inner(),
        }),
        Err(e) => {
            eprintln!("cascade title: failed to run: {e}");
            Err(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_assets_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-assets/vanilla-1.8.9")
    }

    #[test]
    fn logo_rects_geometry_320() {
        let rects = logo_rects(320, false);
        // Left edge centred: 160 - 137 = 23; total dest width 310
        // (right half's ink is 119 of its 155 dest px).
        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0].dest_x, 23.0);
        assert_eq!(rects[1].dest_x, 178.0);
        assert_eq!((rects[0].dest_y, rects[0].dest_h), (30.0, 44.0));
        assert_eq!((rects[0].src_x, rects[0].src_y), (0.0, 0.0));
        assert_eq!((rects[1].src_x, rects[1].src_y), (0.0, 45.0));
        assert_eq!((rects[0].src_w, rects[1].src_w), (155.0, 155.0));
        // Ink right edge stays inside the 320-wide minimum screen.
        assert!(rects[1].dest_x + 119.0 <= 320.0);
        // Centring at odd widths uses integer halving (W/2 - 137).
        assert_eq!(logo_rects(427, false)[0].dest_x, 213.0 - 137.0);
    }

    #[test]
    fn logo_rects_minceraft_slices() {
        let rects = logo_rects(320, true);
        assert_eq!(rects.len(), 5);
        let expect: [(f32, f32, f32); 5] = [
            // (dest_x offset from 23, src_x, width)
            (0.0, 0.0, 99.0),
            (99.0, 129.0, 27.0),
            (125.0, 126.0, 3.0),
            (128.0, 99.0, 26.0),
            (155.0, 0.0, 155.0),
        ];
        for (r, (dx, sx, w)) in rects.iter().zip(expect) {
            assert_eq!(r.dest_x, 23.0 + dx);
            assert_eq!(r.src_x, sx);
            assert_eq!(r.dest_w, w);
            assert_eq!(r.src_w, w);
            assert_eq!(r.dest_y, 30.0);
            assert_eq!(r.dest_h, 44.0);
        }
        assert_eq!(rects[4].src_y, 45.0);
        assert!(rects[..4].iter().all(|r| r.src_y == 0.0));
    }

    #[test]
    fn splash_scale_pulse_and_fit() {
        // stringWidth 68 -> denom 100: scale is the raw pulse.
        // Vanilla: 1.8 - |sin(ms/1000 * 2pi)| * 0.1 (1.7..1.8).
        assert!((splash_scale(0, 68.0) - 1.8).abs() < 1e-6);
        assert!((splash_scale(250, 68.0) - 1.7).abs() < 1e-5);
        // |sin(3pi/2)| = 1, so 750 ms is also at the 1.7 trough.
        assert!((splash_scale(750, 68.0) - 1.7).abs() < 1e-5);
        // 500 ms: sin(pi) = 0 -> back to the 1.8 peak.
        assert!((splash_scale(500, 68.0) - 1.8).abs() < 1e-5);
        // Period wraps at 1000 ms.
        assert!((splash_scale(1000, 68.0) - splash_scale(0, 68.0)).abs() < 1e-6);
        // Doubling the fit denominator halves the scale.
        assert!((splash_scale(0, 132.0) - 1.8 * 100.0 / 164.0).abs() < 1e-6);
    }

    #[test]
    fn date_splash_overrides() {
        // Unix timestamps (UTC noon) for the override dates.
        let ts = |y_i64: i64, mo: i64, d: i64| -> i64 {
            // Days-from-civil (Hinnant), then secs +/noon offset.
            let y_adj = if mo <= 2 { y_i64 - 1 } else { y_i64 };
            let era = y_adj.div_euclid(400);
            let yoe = y_adj - era * 400;
            let mp = if mo > 2 { mo - 3 } else { mo + 9 };
            let doy = (153 * mp + 2) / 5 + d - 1;
            let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
            let days = era * 146_097 + doe - 719_468;
            days * 86_400 + 43_200
        };
        let at = |t: i64| date_splash_override_with_offset(t, 0);
        assert_eq!(at(ts(2026, 12, 24)), Some("Merry X-mas!"));
        assert_eq!(at(ts(2026, 1, 1)), Some("Happy new year!"));
        assert_eq!(at(ts(2026, 10, 31)), Some("OOoooOOOoooo! Spooky!"));
        assert_eq!(at(ts(2026, 12, 16)), None);
        assert_eq!(at(ts(2026, 12, 25)), None);
        assert_eq!(at(0), Some("Happy new year!"));
        // A positive offset pulls the local date across midnight:
        // Dec 23 23:00 UTC is already Dec 24 at UTC+2.
        let late = ts(2026, 12, 24) - 13 * 3600;
        assert_eq!(at(late), None);
        assert_eq!(
            date_splash_override_with_offset(late, 2 * 3600),
            Some("Merry X-mas!")
        );
        // And a negative offset pushes it back.
        assert_eq!(
            date_splash_override_with_offset(ts(2026, 12, 24), -13 * 3600),
            None
        );
    }

    #[test]
    fn posix_tz_offset_parsing() {
        assert_eq!(parse_posix_tz_offset("IST-5:30"), Some(19_800));
        assert_eq!(parse_posix_tz_offset("EST5"), Some(-18_000));
        assert_eq!(
            parse_posix_tz_offset("EST5EDT,M3.2.0/2,M11.1.0/2"),
            Some(-18_000)
        );
        assert_eq!(parse_posix_tz_offset("UTC0"), Some(0));
        assert_eq!(parse_posix_tz_offset("<+03>-3"), Some(3 * 3600));
        assert_eq!(parse_posix_tz_offset("Europe/Paris"), None);
        assert_eq!(parse_posix_tz_offset("EST"), None);
        assert_eq!(parse_posix_tz_offset(""), None);
        assert_eq!(parse_posix_tz_offset("X25"), None);
    }

    #[test]
    fn tzif_offset_lookup() {
        // Minimal TZif v1: one transition at t=1000 to type 1
        // (UTC+2, DST); type 0 is UTC+1 standard.
        let mut b: Vec<u8> = Vec::new();
        b.extend_from_slice(b"TZif");
        b.push(0); // version 1
        b.extend_from_slice(&[0u8; 15]); // reserved
        let cnt = |b: &mut Vec<u8>, v: u32| b.extend_from_slice(&v.to_be_bytes());
        cnt(&mut b, 0); // isutcnt
        cnt(&mut b, 0); // isstdcnt
        cnt(&mut b, 0); // leapcnt
        cnt(&mut b, 1); // timecnt
        cnt(&mut b, 2); // typecnt
        cnt(&mut b, 1); // charcnt
        b.extend_from_slice(&1000i32.to_be_bytes()); // transition
        b.push(1); // -> type 1
        b.extend_from_slice(&3600i32.to_be_bytes()); // type 0: gmtoff
        b.push(0); //   isdst
        b.push(0); //   abbrind
        b.extend_from_slice(&7200i32.to_be_bytes()); // type 1: gmtoff
        b.push(1); //   isdst
        b.push(0); //   abbrind
        b.push(0); // abbreviation bytes
        assert_eq!(offset_from_tzif(&b, 999), Some(3600));
        assert_eq!(offset_from_tzif(&b, 1000), Some(7200));
        assert_eq!(offset_from_tzif(&b, 5_000_000), Some(7200));
        assert_eq!(offset_from_tzif(b"TZif", 0), None);
        assert_eq!(offset_from_tzif(b"nope", 0), None);
        assert_eq!(offset_from_tzif(&[], 0), None);
    }

    #[test]
    fn minceraft_roll_uses_java_random_stream() {
        // JavaRandom(5188).next_float() ~= 7.0e-5 < 1e-4 (first
        // stream value); seed 0 starts at ~0.731.
        assert!(minceraft_roll(5188));
        assert!(!minceraft_roll(0));
        // Rate sanity over the seed space the menu draws from.
        let hits = (0..100_000i64).filter(|&s| minceraft_roll(s)).count();
        assert!((1..=30).contains(&hits), "hits {hits}");
    }

    #[test]
    fn panorama_only_on_main_screen() {
        assert!(panorama_visible(TitleScreen::Main));
        for s in [
            TitleScreen::Loading,
            TitleScreen::Multiplayer,
            TitleScreen::Realms,
            TitleScreen::Options,
        ] {
            assert!(!panorama_visible(s), "{s:?}");
        }
    }

    #[test]
    fn window_title_matches_play_window() {
        // One consistent title across the title and play windows
        // (play.rs::TITLE carries the same string).
        assert_eq!(WINDOW_TITLE, "Cascade (1.8.9 playable slice)");
    }

    #[test]
    fn hit_test_main_menu_buttons() {
        let menu = MainMenu::new("splash");
        let widgets = menu.layout(320.0, 240.0);
        // Centres of the six buttons (j = 108, pitch 24; bottom
        // row at j + 84 = 192, language icon at x = 36).
        let cases: [((f32, f32), &str); 6] = [
            ((160.0, 118.0), "singleplayer"),
            ((160.0, 142.0), "multiplayer"),
            ((160.0, 166.0), "online"),
            ((109.0, 202.0), "options"),
            ((211.0, 202.0), "quit"),
            ((46.0, 202.0), "language"),
        ];
        for ((x, y), id) in cases {
            let hit = hit_widget(&widgets, x, y).expect("button hit");
            assert_eq!(hit.id, id);
            let action = menu.activate(hit.id);
            let expected = match id {
                "singleplayer" => GuiAction::OpenSingleplayer,
                "multiplayer" => GuiAction::OpenMultiplayer,
                "online" => GuiAction::OpenRealms,
                "language" => GuiAction::OpenLanguage,
                "options" => GuiAction::OpenOptions,
                _ => GuiAction::Quit,
            };
            assert_eq!(action, expected, "click mapping for {id}");
        }
        // The 4 px gap between rows hits nothing.
        assert!(hit_widget(&widgets, 160.0, 129.0).is_none());
        // The 4 px gap between Options... and Quit Game hits nothing.
        assert!(hit_widget(&widgets, 160.0, 202.0).is_none());
        // The 16 px gap between the Realms row and the bottom row
        // (pitch grid + 12) hits nothing.
        assert!(hit_widget(&widgets, 160.0, 182.0).is_none());
        // Outside every button.
        assert!(hit_widget(&widgets, 10.0, 10.0).is_none());
        // Disabled widgets never hit.
        let disabled = vec![GuiWidget {
            id: "off",
            label: "gui.cancel".to_string(),
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 20.0,
            enabled: false,
        }];
        assert!(hit_widget(&disabled, 50.0, 10.0).is_none());
    }

    #[test]
    fn loading_stage_thresholds() {
        assert_eq!(loading_stage(0.0), LoadingStage::LoadingWorld);
        assert_eq!(loading_stage(0.69), LoadingStage::LoadingWorld);
        assert_eq!(loading_stage(0.7), LoadingStage::BuildingTerrain);
        assert_eq!(loading_stage(1.59), LoadingStage::BuildingTerrain);
        assert_eq!(loading_stage(1.6), LoadingStage::Finished);
        assert_eq!(loading_stage(60.0), LoadingStage::Finished);
    }

    #[test]
    fn panorama_six_faces_soft_skip() {
        let root = repo_assets_root();
        if !root
            .join("assets/minecraft/textures/gui/title/background/panorama_0.png")
            .is_file()
        {
            return; // prepared assets absent on this machine
        }
        let faces = PanoramaFaces::load_from_assets(&root).expect("faces load");
        assert_eq!(faces.textures.len(), 6);
        assert_eq!(faces.size, 256);
    }

    #[test]
    fn splash_pick_real_file_soft_skip() {
        let root = repo_assets_root();
        let Some(path) = find_splashes_file(&root) else {
            return;
        };
        let lines = load_splashes(&path).expect("splashes load");
        assert_eq!(lines.len(), 359);
        let picked = SplashPicker::pick_seeded(&lines, 42).expect("pick");
        assert!(lines.iter().any(|l| l == picked));
    }

    #[test]
    fn lang_strings_soft_skip() {
        let root = repo_assets_root();
        let Some(dir) = find_lang_dir(&root) else {
            return;
        };
        let lang = LangMap::load("en_US", Some(&dir));
        assert_eq!(lang.get("menu.singleplayer"), "Singleplayer");
        assert_eq!(lang.get("menu.multiplayer"), "Multiplayer");
        assert_eq!(lang.get("menu.online"), "Minecraft Realms");
        assert_eq!(lang.get("menu.options"), "Options...");
        assert_eq!(lang.get("menu.quit"), "Quit Game");
        assert_eq!(lang.get("multiplayer.title"), "Play Multiplayer");
        assert_eq!(lang.get("menu.loadingLevel"), "Loading world");
        assert_eq!(lang.get("menu.generatingTerrain"), "Building terrain");
        assert_eq!(lang.get("gui.back"), "Back");
        assert_eq!(lang.get("gui.cancel"), "Cancel");
    }

    #[test]
    fn logo_and_font_assets_soft_skip() {
        let root = repo_assets_root();
        let Some(logo) = find_asset(&root, "textures/gui/title/minecraft.png") else {
            return;
        };
        let img = image::ImageReader::open(&logo)
            .expect("open logo")
            .decode()
            .expect("decode logo");
        assert_eq!((img.width(), img.height()), (256, 256));
        let font = Font::load(&root).expect("font loads");
        assert!(font.string_width("Singleplayer") > 0.0);
        assert!(font.string_width(COPYRIGHT_LINE) > 0.0);
    }
}
