//! Singleplayer save directory management and v1 persistence glue.
//!
//! Save layout (our own saves, one directory per world under the
//! saves root — see [`saves_root`]):
//!
//! ```text
//! <saves>/<folder>/
//!   level.dat            gzip NBT (mc189-anvil writer/reader)
//!   region/r.<x>.<z>.mca Anvil regions (mc189-anvil writer/reader)
//!   cascade-player.json  sidecar (format 1, below)
//! ```
//!
//! All three files are replaced via a same-directory staging file,
//! fsynced and atomically renamed over the previous file, so a crash
//! mid-write never truncates an existing save. A corrupt chunk record
//! inside a region file is skipped on load (logged once per chunk) and
//! regenerated; a corrupt `level.dat` marks the world unreadable and
//! `SaveSession::open` refuses it.
//!
//! `level.dat` carries the vanilla `Data` fields (`RandomSeed`,
//! `SpawnX/Y/Z`, `GameType`, `LevelName`, `LastPlayed`, ...). The
//! chunk tile-entity store rides inside each chunk `Level` compound
//! (`TileEntities`), so chest/furnace contents placed as blocks
//! persist through the region writer without extra files.
//!
//! Player sidecar (`cascade-player.json`, format 1): a JSON object
//! with `format`, `pos` ([x, y, z] feet-centre doubles), `yaw` /
//! `pitch` (radians), `game_type` (0 survival, 1 creative,
//! 2 adventure, 3 spectator), `health`, `world_time` (unbounded
//! world tick; old sidecars without it default to 1000), `selected`
//! (hotbar index), `slots` (36 entries), `armor` (4), `crafting` (4)
//! and `cursor`. `level.dat` `Time`/`DayTime` are synced to the same
//! `world_time` on save.
//! A stack entry is `null` or
//! `{"id":u16,"count":u8,"damage":u16,"tag_hex":string|null}` where
//! `tag_hex` is the lowercase hex of the stack's NBT tag written by
//! `mc189_nbt::write_root("", tag)` (empty/absent tag -> `null`).
//! Food/saturation, entity and animal state are intentionally not
//! persisted in v1; `level.dat` also gets an informational vanilla
//! shaped `Data.Player` compound mirror, but the sidecar is
//! authoritative for restoring the player.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mc189_anvil::{
    read_level_dat, read_region_file_recovering, write_file_atomic, write_level_dat,
    write_region_file, LevelData,
};
use mc189_core::ChunkPos;
use mc189_nbt::Tag;
use mc189_sim::inventory::{Inventory, ItemStack};
use mc189_sim::player::PlayerBody;
use mc189_world::Chunk;
use serde::{Deserialize, Serialize};

/// Sidecar filename inside each world directory.
pub const SIDECAR_NAME: &str = "cascade-player.json";
/// Interval between dirty autosaves in a live session.
pub const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(300);

/// Current time in milliseconds since the Unix epoch.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Saves root resolution (pure): `$CASCADE_SAVES_DIR` (any non-empty
/// value wins) > `$XDG_DATA_HOME/cascade/saves` (absolute only) >
/// `$HOME/.local/share/cascade/saves` > `./.local/share/cascade/saves`.
/// Mirrors the launcher's assets-destination convention.
pub fn saves_root_from(
    override_env: Option<&str>,
    xdg_data_home: Option<&Path>,
    home: Option<&Path>,
) -> PathBuf {
    if let Some(v) = override_env.filter(|s| !s.is_empty()) {
        return PathBuf::from(v);
    }
    if let Some(x) = xdg_data_home.filter(|p| p.is_absolute()) {
        return x.join("cascade/saves");
    }
    if let Some(h) = home.filter(|p| !p.as_os_str().is_empty()) {
        return h.join(".local/share/cascade/saves");
    }
    PathBuf::from(".local/share/cascade/saves")
}

/// Saves root for this process (see [`saves_root_from`]).
pub fn saves_root() -> PathBuf {
    let xdg = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let home = std::env::var_os("HOME").map(PathBuf::from);
    saves_root_from(
        std::env::var("CASCADE_SAVES_DIR").ok().as_deref(),
        xdg.as_deref(),
        home.as_deref(),
    )
}

/// Java `String.hashCode` over UTF-16 code units.
pub fn java_string_hash(text: &str) -> i32 {
    let mut h: i32 = 0;
    for unit in text.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(i32::from(unit));
    }
    h
}

/// Parse a create-world seed field (vanilla 1.8.9 rule): trimmed
/// empty -> `now_ms` (random/time seed); a valid `i64` literal ->
/// that value; anything else -> the Java string hash of the trimmed
/// text (overflow and non-numeric text both land here).
pub fn parse_seed_text(text: &str, now_ms: i64) -> i64 {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return now_ms;
    }
    match trimmed.parse::<i64>() {
        Ok(v) => v,
        Err(_) => i64::from(java_string_hash(trimmed)),
    }
}

/// Filesystem-safe world display name: path separators and other
/// filename-hostile/control characters become `_`, leading dots and
/// trailing dots/spaces are stripped, result capped at 48 chars;
/// empty -> `"New World"`.
pub fn sanitize_world_name(raw: &str) -> String {
    let mut s: String = raw
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    s = s.trim().to_string();
    while let Some(rest) = s.strip_prefix('.') {
        s = rest.to_string();
    }
    while s.ends_with('.') || s.ends_with(' ') {
        s.pop();
    }
    if s.is_empty() {
        return "New World".to_string();
    }
    let capped: String = s.chars().take(48).collect();
    let capped = capped.trim_end_matches(['.', ' ']).to_string();
    if capped.is_empty() {
        "New World".to_string()
    } else {
        capped
    }
}

/// First free save directory for `name` under `root`: the sanitized
/// name, then `" (1)"`, `" (2)"`, ... (vanilla collision style).
pub fn unique_save_dir(root: &Path, name: &str) -> PathBuf {
    let base = sanitize_world_name(name);
    let first = root.join(&base);
    if !first.exists() {
        return first;
    }
    for i in 1.. {
        let cand = root.join(format!("{base} ({i})"));
        if !cand.exists() {
            return cand;
        }
    }
    first // unreachable in practice (i32 overflow of the loop counter)
}

/// Display label for a `level.dat` `GameType` id.
pub fn game_type_label(game_type: i32) -> &'static str {
    match game_type {
        0 => "Survival Mode",
        1 => "Creative Mode",
        2 => "Adventure Mode",
        3 => "Spectator Mode",
        _ => "Unknown Mode",
    }
}

/// `YYYY-MM-DD HH:MM` (UTC) for epoch milliseconds; negative values
/// clamp to the epoch.
pub fn format_date_ms(ms: i64) -> String {
    let ms = ms.max(0);
    let days = ms.div_euclid(86_400_000);
    let day_ms = ms.rem_euclid(86_400_000);
    let (hour, minute) = (day_ms / 3_600_000, (day_ms % 3_600_000) / 60_000);
    // Civil-from-days (proleptic Gregorian, after Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02} {hour:02}:{minute:02}")
}

/// One entry in the world-select list.
#[derive(Debug, Clone, PartialEq)]
pub struct SaveEntry {
    /// World directory (`<saves>/<folder>`).
    pub dir: PathBuf,
    /// Folder name (last path component).
    pub folder: String,
    /// Display name (`LevelName` from level.dat, else folder name).
    pub name: String,
    pub seed: i64,
    pub game_type: i32,
    pub spawn: (i32, i32, i32),
    /// `LastPlayed` ms when parseable, else level.dat/dir mtime.
    pub last_played_ms: i64,
    /// Whether `level.dat` parsed cleanly.
    pub parseable: bool,
}

fn mtime_ms(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl SaveEntry {
    /// Read one world directory (level.dat when present).
    pub fn from_dir(dir: &Path) -> SaveEntry {
        let folder = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let level_path = dir.join("level.dat");
        match read_level_dat(&level_path) {
            Ok(ld) => {
                let name = if ld.level_name.trim().is_empty() {
                    folder.clone()
                } else {
                    ld.level_name.clone()
                };
                let last_played_ms = if ld.last_played > 0 {
                    ld.last_played
                } else {
                    mtime_ms(&level_path).max(mtime_ms(dir))
                };
                SaveEntry {
                    dir: dir.to_path_buf(),
                    folder,
                    name,
                    seed: ld.seed,
                    game_type: ld.game_type,
                    spawn: ld.spawn,
                    last_played_ms,
                    parseable: true,
                }
            }
            Err(_) => {
                let last_played_ms = mtime_ms(&level_path).max(mtime_ms(dir));
                SaveEntry {
                    dir: dir.to_path_buf(),
                    folder: folder.clone(),
                    name: folder,
                    seed: 0,
                    game_type: 0,
                    spawn: (8, 72, 8),
                    last_played_ms,
                    parseable: false,
                }
            }
        }
    }

    /// Secondary list line: `<mode> · <last played date>` (UTC).
    pub fn info_line(&self) -> String {
        format!(
            "{} · {}",
            game_type_label(self.game_type),
            format_date_ms(self.last_played_ms)
        )
    }
}

/// Every world under `root` (subdirectories holding a `level.dat`),
/// most recently played first (ties broken by display name).
pub fn list_saves(root: &Path) -> Vec<SaveEntry> {
    let Ok(read) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut entries: Vec<SaveEntry> = read
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join("level.dat").is_file())
        .map(|p| SaveEntry::from_dir(&p))
        .collect();
    entries.sort_by(|a, b| {
        b.last_played_ms
            .cmp(&a.last_played_ms)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.folder.cmp(&b.folder))
    });
    entries
}

/// Create a new world directory under `root` with a fresh
/// `level.dat`; returns the opened session. `creative` selects
/// `GameType` 1 (creative) vs 0 (survival).
pub fn create_save(
    root: &Path,
    name: &str,
    seed_text: &str,
    creative: bool,
    now_ms: i64,
) -> Result<SaveSession, String> {
    let display = sanitize_world_name(name);
    let dir = unique_save_dir(root, &display);
    std::fs::create_dir_all(dir.join("region"))
        .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let level = LevelData::fresh(
        parse_seed_text(seed_text, now_ms),
        if creative { 1 } else { 0 },
        display,
        now_ms,
        (8, 72, 8),
    );
    write_level_dat(&dir.join("level.dat"), &level)
        .map_err(|e| format!("cannot write level.dat in {}: {e}", dir.display()))?;
    SaveSession::open(&dir)
}

/// Rename a world: updates `LevelName` in its `level.dat` (the folder
/// name stays, as in vanilla). Returns the refreshed list entry.
pub fn rename_save(dir: &Path, new_name: &str) -> Result<SaveEntry, String> {
    let path = dir.join("level.dat");
    let mut level =
        read_level_dat(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    level.level_name = sanitize_world_name(new_name);
    write_level_dat(&path, &level).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(SaveEntry::from_dir(dir))
}

/// Delete a world directory. Refuses anything that is not a direct
/// child of the saves root (the list only ever yields such dirs).
pub fn delete_save(root: &Path, dir: &Path) -> Result<(), String> {
    if dir == root || dir.parent() != Some(root) {
        return Err(format!(
            "refusing to delete {}: not a world under {}",
            dir.display(),
            root.display()
        ));
    }
    std::fs::remove_dir_all(dir).map_err(|e| format!("cannot delete {}: {e}", dir.display()))
}

/// Should an autosave run: the world is dirty and the interval has
/// elapsed since the last one.
pub fn autosave_due(last: Instant, now: Instant, dirty: bool, interval: Duration) -> bool {
    dirty && now >= last && now.duration_since(last) >= interval
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    let bytes = text.as_bytes();
    for pair in bytes.chunks(2) {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        out.push((hi * 16 + lo) as u8);
    }
    Some(out)
}

/// One sidecar stack (see module docs for the JSON shape).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StackSnap {
    pub id: u16,
    pub count: u8,
    pub damage: u16,
    #[serde(default)]
    pub tag_hex: Option<String>,
}

impl StackSnap {
    pub fn from_stack(stack: &ItemStack) -> StackSnap {
        let tag_hex = stack.nbt.as_ref().and_then(|tag| {
            mc189_nbt::write_root("", tag)
                .ok()
                .map(|bytes| hex_encode(&bytes))
        });
        StackSnap {
            id: stack.id,
            count: stack.count,
            damage: stack.damage,
            tag_hex,
        }
    }

    pub fn to_stack(&self) -> Option<ItemStack> {
        if self.id == 0 || self.count == 0 {
            return None;
        }
        let nbt = match &self.tag_hex {
            None => None,
            Some(hex) => {
                let bytes = hex_decode(hex)?;
                let (_name, tag, _consumed) = mc189_nbt::parse_root(&bytes).ok()?;
                Some(tag)
            }
        };
        Some(ItemStack::with_nbt(self.id, self.count, self.damage, nbt))
    }
}

fn snap_slots(slots: &[Option<ItemStack>]) -> Vec<Option<StackSnap>> {
    slots
        .iter()
        .map(|s| {
            s.as_ref()
                .filter(|st| !st.is_empty())
                .map(StackSnap::from_stack)
        })
        .collect()
}

fn unsnap_slots(snaps: &[Option<StackSnap>], len: usize) -> Vec<Option<ItemStack>> {
    (0..len)
        .map(|i| {
            snaps
                .get(i)
                .and_then(|s| s.as_ref())
                .and_then(StackSnap::to_stack)
        })
        .collect()
}

/// Player state persisted in the sidecar (see module docs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerSnapshot {
    #[serde(default = "default_format")]
    pub format: u32,
    #[serde(default)]
    pub pos: [f64; 3],
    #[serde(default)]
    pub yaw: f32,
    #[serde(default)]
    pub pitch: f32,
    #[serde(default)]
    pub game_type: i32,
    #[serde(default = "default_health")]
    pub health: f32,
    #[serde(default = "default_world_time")]
    pub world_time: u64,
    #[serde(default)]
    pub selected: usize,
    #[serde(default)]
    pub slots: Vec<Option<StackSnap>>,
    #[serde(default)]
    pub armor: Vec<Option<StackSnap>>,
    #[serde(default)]
    pub crafting: Vec<Option<StackSnap>>,
    #[serde(default)]
    pub cursor: Option<StackSnap>,
}

fn default_format() -> u32 {
    1
}

fn default_health() -> f32 {
    20.0
}

fn default_world_time() -> u64 {
    1000
}

impl PlayerSnapshot {
    /// Snapshot the live player body + inventory.
    pub fn from_player(
        body: &PlayerBody,
        inventory: &Inventory,
        game_type: i32,
        health: f32,
        world_time: u64,
    ) -> PlayerSnapshot {
        PlayerSnapshot {
            format: 1,
            pos: body.pos,
            yaw: body.yaw,
            pitch: body.pitch,
            game_type,
            health,
            world_time,
            selected: inventory.selected,
            slots: snap_slots(&inventory.slots),
            armor: snap_slots(&inventory.armor),
            crafting: snap_slots(&inventory.crafting),
            cursor: inventory
                .cursor
                .as_ref()
                .filter(|s| !s.is_empty())
                .map(StackSnap::from_stack),
        }
    }

    /// Restore body transform and inventory from this snapshot.
    pub fn apply_to(&self, body: &mut PlayerBody, inventory: &mut Inventory) {
        body.pos = self.pos;
        body.yaw = self.yaw;
        body.pitch = self.pitch;
        body.vel = [0.0, 0.0, 0.0];
        for (dst, src) in inventory
            .slots
            .iter_mut()
            .zip(unsnap_slots(&self.slots, 36))
        {
            *dst = src;
        }
        for (dst, src) in inventory.armor.iter_mut().zip(unsnap_slots(&self.armor, 4)) {
            *dst = src;
        }
        for (dst, src) in inventory
            .crafting
            .iter_mut()
            .zip(unsnap_slots(&self.crafting, 4))
        {
            *dst = src;
        }
        inventory.selected = self.selected.min(8);
        inventory.cursor = self.cursor.as_ref().and_then(StackSnap::to_stack);
    }

    /// Inventory-only restore (body handled by the caller).
    pub fn inventory(&self) -> Inventory {
        let mut inv = Inventory::new();
        let mut body = PlayerBody::new(self.pos);
        self.apply_to(&mut body, &mut inv);
        inv
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Option<PlayerSnapshot> {
        let snap: PlayerSnapshot = serde_json::from_str(text).ok()?;
        if snap.format != 1 {
            return None;
        }
        if snap.pos.iter().any(|v| !v.is_finite())
            || !snap.yaw.is_finite()
            || !snap.pitch.is_finite()
        {
            return None;
        }
        Some(snap)
    }
}

/// Informational vanilla-shaped `Data.Player` compound mirror of a
/// snapshot (Pos/Rotation/Health/Inventory/selectedItem). The JSON
/// sidecar remains authoritative; this keeps `level.dat` readable
/// by vanilla-shaped tooling.
pub fn player_nbt(snap: &PlayerSnapshot) -> Tag {
    let mut inv_items = Vec::new();
    for (slot, entry) in snap.slots.iter().enumerate() {
        if let Some(stack) = entry {
            inv_items.push(Tag::Compound(vec![
                ("Slot".into(), Tag::Byte(slot as i8)),
                ("id".into(), Tag::Short(stack.id as i16)),
                ("Count".into(), Tag::Byte(stack.count as i8)),
                ("Damage".into(), Tag::Short(stack.damage as i16)),
            ]));
        }
    }
    for (slot, entry) in snap.armor.iter().enumerate() {
        if let Some(stack) = entry {
            inv_items.push(Tag::Compound(vec![
                ("Slot".into(), Tag::Byte((100 + slot) as i8)),
                ("id".into(), Tag::Short(stack.id as i16)),
                ("Count".into(), Tag::Byte(stack.count as i8)),
                ("Damage".into(), Tag::Short(stack.damage as i16)),
            ]));
        }
    }
    Tag::Compound(vec![
        (
            "Pos".into(),
            Tag::List {
                elem_type: 6,
                items: snap.pos.iter().map(|v| Tag::Double(*v)).collect(),
            },
        ),
        (
            "Rotation".into(),
            Tag::List {
                elem_type: 5,
                items: vec![
                    Tag::Float(snap.yaw.to_degrees()),
                    Tag::Float(snap.pitch.to_degrees()),
                ],
            },
        ),
        (
            "Health".into(),
            Tag::Short(snap.health.round().clamp(0.0, 32767.0) as i16),
        ),
        ("SelectedItem".into(), Tag::Int(snap.selected.min(8) as i32)),
        (
            "Inventory".into(),
            Tag::List {
                elem_type: 10,
                items: inv_items,
            },
        ),
    ])
}

/// Chunk position for `slot` inside region `(rx, rz)`.
fn chunk_pos_for_region_slot((rx, rz): (i32, i32), slot: usize) -> ChunkPos {
    ChunkPos::new(
        rx.wrapping_mul(32).wrapping_add((slot % 32) as i32),
        rz.wrapping_mul(32).wrapping_add((slot / 32) as i32),
    )
}

/// An opened world save: parsed `level.dat` plus a per-region chunk
/// cache so repeated `load_chunk` calls in one region read the
/// `.mca` file once. Corrupt per-chunk records and unreadable region
/// files are logged once each so fallback generation stays quiet.
#[derive(Debug)]
pub struct SaveSession {
    dir: PathBuf,
    level: LevelData,
    region_cache: HashMap<(i32, i32), BTreeMap<ChunkPos, Chunk>>,
    failed_regions: HashSet<(i32, i32)>,
    corrupt_chunks: HashSet<ChunkPos>,
}

impl SaveSession {
    /// Open the world at `dir` (reads its `level.dat`). A missing or
    /// corrupt `level.dat` is refused with a clear log, never a panic.
    pub fn open(dir: &Path) -> Result<SaveSession, String> {
        let path = dir.join("level.dat");
        let level = read_level_dat(&path).map_err(|e| {
            let msg = format!("cannot read {}: {e}", path.display());
            eprintln!(
                "cascade-save: refusing to open world {}: {msg}",
                dir.display()
            );
            msg
        })?;
        Ok(SaveSession {
            dir: dir.to_path_buf(),
            level,
            region_cache: HashMap::new(),
            failed_regions: HashSet::new(),
            corrupt_chunks: HashSet::new(),
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    #[allow(dead_code)] // consumed by title/select wiring (pending)
    pub fn level(&self) -> &LevelData {
        &self.level
    }

    pub fn seed(&self) -> i64 {
        self.level.seed
    }

    pub fn game_type(&self) -> i32 {
        self.level.game_type
    }

    pub fn spawn(&self) -> (i32, i32, i32) {
        self.level.spawn
    }

    /// Display name (`LevelName`, else the folder name).
    #[allow(dead_code)] // consumed by title/select wiring (pending)
    pub fn name(&self) -> String {
        if self.level.level_name.trim().is_empty() {
            self.dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            self.level.level_name.clone()
        }
    }

    /// `region/r.<rx>.<rz>.mca` path for a chunk position.
    pub fn region_path_for(&self, pos: ChunkPos) -> PathBuf {
        let (rx, rz) = pos.region_pos();
        self.dir.join(format!("region/r.{rx}.{rz}.mca"))
    }

    /// Saved chunk at `pos`, if its region file holds one. A
    /// corrupt/truncated chunk record is logged once (per chunk) and
    /// omitted from the cache, so the caller falls back to generated
    /// terrain while valid chunks in the same region still load. A
    /// region file that fails to parse as a whole is logged once (per
    /// region) and treated as absent; it is only overwritten when
    /// that region is next saved.
    pub fn load_chunk(&mut self, pos: ChunkPos) -> Option<Chunk> {
        let key = pos.region_pos();
        if !self.region_cache.contains_key(&key) {
            let path = self.region_path_for(pos);
            let map = if path.is_file() {
                match read_region_file_recovering(&path) {
                    Ok((map, errors)) => {
                        for (slot, e) in errors {
                            let cpos = chunk_pos_for_region_slot(key, slot as usize);
                            if self.corrupt_chunks.insert(cpos) {
                                eprintln!(
                                    "cascade-save: corrupt chunk {cpos:?} in {}: {e} (regenerating)",
                                    path.display()
                                );
                            }
                        }
                        map
                    }
                    Err(e) => {
                        if self.failed_regions.insert(key) {
                            eprintln!(
                                "cascade-save: cannot read region {}: {e} (chunks will regenerate on load)",
                                path.display()
                            );
                        }
                        BTreeMap::new()
                    }
                }
            } else {
                BTreeMap::new()
            };
            self.region_cache.insert(key, map);
        }
        self.region_cache
            .get(&key)
            .and_then(|m| m.get(&pos).cloned())
    }

    /// Write `chunks` into their region files (grouped by region)
    /// and refresh the cache so later loads this session see the
    /// saved state. Returns the number of chunks written.
    pub fn write_chunks(&mut self, chunks: &BTreeMap<ChunkPos, &Chunk>) -> Result<usize, String> {
        let mut by_region: BTreeMap<(i32, i32), BTreeMap<ChunkPos, &Chunk>> = BTreeMap::new();
        for (pos, chunk) in chunks {
            by_region
                .entry(pos.region_pos())
                .or_default()
                .insert(*pos, chunk);
        }
        let mut written = 0;
        for (key, group) in &by_region {
            let any_pos = *group.keys().next().expect("non-empty group");
            let path = self.region_path_for(any_pos);
            write_region_file(&path, group)
                .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            let entry = self.region_cache.entry(*key).or_default();
            for (pos, chunk) in group {
                entry.insert(*pos, (*chunk).clone());
                written += 1;
            }
        }
        Ok(written)
    }

    /// Persist `level.dat` with `LastPlayed = now_ms`.
    pub fn save_level(&mut self, now_ms: i64) -> Result<(), String> {
        self.level.last_played = now_ms;
        let path = self.dir.join("level.dat");
        write_level_dat(&path, &self.level)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))
    }

    /// Sidecar path for this world.
    pub fn sidecar_path(&self) -> PathBuf {
        self.dir.join(SIDECAR_NAME)
    }

    /// Persisted player snapshot, if the sidecar exists and parses.
    pub fn player_snapshot(&self) -> Option<PlayerSnapshot> {
        let text = std::fs::read_to_string(self.sidecar_path()).ok()?;
        PlayerSnapshot::from_json(&text)
    }

    /// Atomically replace the sidecar via a same-directory staging
    /// file, so a crash mid-write leaves the prior player state intact.
    pub fn save_player_sidecar(&self, snap: &PlayerSnapshot) -> Result<(), String> {
        let path = self.sidecar_path();
        write_file_atomic(&path, snap.to_json().as_bytes())
            .map_err(|e| format!("cannot write {}: {e}", path.display()))
    }
}

/// Persist every loaded chunk in `store`, the player sidecar, and
/// `level.dat` (game type + Player mirror + LastPlayed) for
/// `session`. Returns the chunk count written.
pub fn save_world_with(
    session: &mut SaveSession,
    store: &mc189_world::ChunkStore,
    player: &PlayerSnapshot,
    now_ms: i64,
) -> Result<usize, String> {
    use mc189_world::WorldAccess;
    let refs: BTreeMap<ChunkPos, &Chunk> = store
        .loaded_positions()
        .into_iter()
        .filter_map(|p| store.chunk_if_loaded(p).map(|c| (p, c)))
        .collect();
    let written = session.write_chunks(&refs)?;
    session.level.game_type = player.game_type;
    session.level.player = Some(player_nbt(player));
    let saved_time = i64::try_from(player.world_time).unwrap_or(i64::MAX);
    session.level.time = saved_time;
    session.level.day_time = (player.world_time % 24_000) as i64;
    session.save_level(now_ms)?;
    session.save_player_sidecar(player)?;
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc189_core::{BlockId, BlockPos, BlockState};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    fn temp_saves(label: &str) -> PathBuf {
        let n = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!(
            "mc189-worlds-{label}-{}-{nanos}-{n}",
            std::process::id()
        ));
        root.join("saves")
    }

    fn fnv1a(bytes: &[u8], mut h: u64) -> u64 {
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        h
    }

    /// FNV-1a over every block state plus every tile-entity compound
    /// in a chunk, used to detect silent drift across save/reload.
    fn chunk_fingerprint(chunk: &Chunk) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for y in 0..256u16 {
            for z in 0..16u8 {
                for x in 0..16u8 {
                    h = fnv1a(&chunk.get(x, y, z).raw().to_le_bytes(), h);
                }
            }
        }
        for (pos, tag) in chunk.tile_entities() {
            h = fnv1a(&pos.x.to_le_bytes(), h);
            h = fnv1a(&pos.y.to_le_bytes(), h);
            h = fnv1a(&pos.z.to_le_bytes(), h);
            if let Ok(bytes) = mc189_nbt::write_root("", tag) {
                h = fnv1a(&bytes, h);
            }
        }
        h
    }

    fn staging_leftovers(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".cascade-tmp-"))
            .collect()
    }

    #[test]
    fn seed_parse_table() {
        // Empty/blank -> time seed.
        assert_eq!(parse_seed_text("", 123_456), 123_456);
        assert_eq!(parse_seed_text("   ", 123_456), 123_456);
        // Numeric literals (trimmed, sign allowed).
        assert_eq!(parse_seed_text("42", 0), 42);
        assert_eq!(parse_seed_text("  -7  ", 0), -7);
        assert_eq!(parse_seed_text("+12", 0), 12);
        assert_eq!(
            parse_seed_text("3364116392406593341", 0),
            3_364_116_392_406_593_341
        );
        assert_eq!(
            parse_seed_text("-4731273322343239275", 0),
            -4_731_273_322_343_239_275
        );
        // Java hashCode fallback: "abc" -> 96354 (97*31+98)*31+99.
        assert_eq!(java_string_hash("abc"), 96_354);
        assert_eq!(parse_seed_text("abc", 0), 96_354);
        assert_eq!(parse_seed_text("  abc  ", 0), 96_354);
        // Overflow of i64 also falls back to the hash.
        let big = "99999999999999999999999";
        assert_eq!(parse_seed_text(big, 0), i64::from(java_string_hash(big)));
        assert_eq!(
            parse_seed_text("12x", 0),
            i64::from(java_string_hash("12x"))
        );
    }

    #[test]
    fn sanitize_and_unique_names() {
        assert_eq!(sanitize_world_name("New World"), "New World");
        assert_eq!(sanitize_world_name("  padded  "), "padded");
        assert_eq!(sanitize_world_name(""), "New World");
        assert_eq!(sanitize_world_name("   "), "New World");
        assert_eq!(sanitize_world_name("../evil/path"), "_evil_path");
        assert_eq!(sanitize_world_name("a/b\\c:d*e"), "a_b_c_d_e");
        assert_eq!(sanitize_world_name("trailing..."), "trailing");
        assert_eq!(sanitize_world_name("...hidden"), "hidden");
        let long = "x".repeat(60);
        assert_eq!(sanitize_world_name(&long).chars().count(), 48);

        let root = temp_saves("unique");
        std::fs::create_dir_all(root.join("New World")).unwrap();
        std::fs::create_dir_all(root.join("New World (1)")).unwrap();
        assert_eq!(
            unique_save_dir(&root, "New World"),
            root.join("New World (2)")
        );
        assert_eq!(unique_save_dir(&root, "Other"), root.join("Other"));
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn saves_root_precedence() {
        let xdg = Path::new("/xdg");
        let home = Path::new("/home/tester");
        assert_eq!(
            saves_root_from(Some("/tmp/saves"), Some(xdg), Some(home)),
            PathBuf::from("/tmp/saves")
        );
        assert_eq!(
            saves_root_from(None, Some(xdg), Some(home)),
            PathBuf::from("/xdg/cascade/saves")
        );
        assert_eq!(
            saves_root_from(None, Some(Path::new("relative/xdg")), Some(home)),
            PathBuf::from("/home/tester/.local/share/cascade/saves")
        );
        assert_eq!(
            saves_root_from(None, None, None),
            PathBuf::from(".local/share/cascade/saves")
        );
        assert_eq!(
            saves_root_from(Some(""), Some(xdg), None),
            PathBuf::from("/xdg/cascade/saves")
        );
    }

    #[test]
    fn date_and_info_line() {
        assert_eq!(format_date_ms(0), "1970-01-01 00:00");
        assert_eq!(format_date_ms(1_700_000_000_000), "2023-11-14 22:13");
        assert_eq!(format_date_ms(-5), "1970-01-01 00:00");
        let mut e = SaveEntry {
            dir: PathBuf::from("/saves/x"),
            folder: "x".into(),
            name: "x".into(),
            seed: 1,
            game_type: 1,
            spawn: (8, 72, 8),
            last_played_ms: 1_700_000_000_000,
            parseable: true,
        };
        assert_eq!(e.info_line(), "Creative Mode · 2023-11-14 22:13");
        e.game_type = 7;
        assert!(e.info_line().starts_with("Unknown Mode"));
    }

    #[test]
    fn autosave_due_table() {
        let t0 = Instant::now();
        let interval = Duration::from_secs(300);
        assert!(!autosave_due(t0, t0, true, interval));
        assert!(!autosave_due(
            t0,
            t0 + Duration::from_secs(299),
            true,
            interval
        ));
        assert!(autosave_due(
            t0,
            t0 + Duration::from_secs(300),
            true,
            interval
        ));
        assert!(autosave_due(
            t0,
            t0 + Duration::from_secs(600),
            true,
            interval
        ));
        assert!(!autosave_due(
            t0,
            t0 + Duration::from_secs(600),
            false,
            interval
        ));
    }

    #[test]
    fn create_list_rename_delete() {
        let root = temp_saves("crud");
        let a = create_save(&root, "Alpha", "42", false, 1_700_000_000_000).unwrap();
        assert_eq!(a.seed(), 42);
        assert_eq!(a.game_type(), 0);
        assert_eq!(a.name(), "Alpha");
        let b = create_save(&root, "Beta", "", true, 1_800_000_000_000).unwrap();
        assert_eq!(b.seed(), 1_800_000_000_000); // empty seed -> time
        assert_eq!(b.game_type(), 1);
        // Duplicate display name lands in a suffixed folder.
        let a2 = create_save(&root, "Alpha", "7", true, 1_750_000_000_000).unwrap();
        assert_eq!(a2.dir(), root.join("Alpha (1)").as_path());

        // Corrupt world: listed with folder-name fallback.
        let corrupt = root.join("Broken");
        std::fs::create_dir_all(&corrupt).unwrap();
        std::fs::write(corrupt.join("level.dat"), b"not nbt").unwrap();

        let mut entries = list_saves(&root);
        assert_eq!(entries.len(), 4);
        // Most-recent first among the parseable worlds (by folder:
        // both Alpha saves share the display name "Alpha").
        let folders: Vec<&str> = entries.iter().map(|e| e.folder.as_str()).collect();
        assert!(
            folders.iter().position(|n| *n == "Beta").unwrap()
                < folders.iter().position(|n| *n == "Alpha (1)").unwrap()
        );
        assert!(
            folders.iter().position(|n| *n == "Alpha (1)").unwrap()
                < folders.iter().position(|n| *n == "Alpha").unwrap()
        );
        // Sorted by last_played desc overall.
        assert!(entries
            .windows(2)
            .all(|w| w[0].last_played_ms >= w[1].last_played_ms));
        let broken = entries.iter().find(|e| e.folder == "Broken").unwrap();
        assert!(!broken.parseable);
        assert_eq!(broken.name, "Broken");

        // Rename updates LevelName, folder stays.
        let renamed = rename_save(a.dir(), "Alpha Prime").unwrap();
        assert_eq!(renamed.name, "Alpha Prime");
        assert_eq!(renamed.dir, a.dir());
        assert_eq!(SaveEntry::from_dir(a.dir()).name, "Alpha Prime");

        // Delete guards: root itself and outsiders refused.
        assert!(delete_save(&root, &root).is_err());
        let outside = root.parent().unwrap().join("outside");
        assert!(delete_save(&root, &outside).is_err());
        delete_save(&root, b.dir()).unwrap();
        assert!(!b.dir().exists());
        entries = list_saves(&root);
        assert!(!entries.iter().any(|e| e.folder == "Beta"));

        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn sidecar_roundtrip_with_tags() {
        let mut inv = Inventory::new();
        inv.slots[0] = Some(ItemStack::new(1, 1, 0));
        inv.slots[10] = Some(ItemStack::with_nbt(
            260,
            3,
            0,
            Some(Tag::Compound(vec![(
                "display".into(),
                Tag::Str("Apple".into()),
            )])),
        ));
        inv.armor[0] = Some(ItemStack::new(301, 1, 5));
        inv.selected = 0;
        let body = PlayerBody::new([8.5, 72.5, -3.25]);
        let snap = PlayerSnapshot::from_player(&body, &inv, 1, 18.0, 43210);
        let text = snap.to_json();
        let back = PlayerSnapshot::from_json(&text).expect("sidecar parses");
        assert_eq!(back, snap);
        assert_eq!(back.format, 1);
        assert_eq!(back.world_time, 43210);
        // Old sidecars without `world_time` restore the tick-1000 morning.
        let legacy = PlayerSnapshot::from_json(
            "{\"format\":1,\"pos\":[1.0,2.0,3.0],\"yaw\":0.0,\"pitch\":0.0}",
        )
        .expect("legacy sidecar parses");
        assert_eq!(legacy.world_time, 1000);
        let inv2 = back.inventory();
        assert_eq!(inv2.slots, inv.slots);
        assert_eq!(inv2.armor, inv.armor);
        // Bogus inputs rejected.
        assert!(PlayerSnapshot::from_json("nope").is_none());
        assert!(PlayerSnapshot::from_json("{\"format\":99}").is_none());
        assert!(PlayerSnapshot::from_json("{\"format\":1,\"pos\":[null,0,0]}").is_none());
        // Vanilla-shaped Player mirror.
        let nbt = player_nbt(&snap);
        assert_eq!(nbt.get("Health").and_then(|t| t.as_i32()), Some(18));
        assert!(
            matches!(nbt.get("Pos"), Some(Tag::List { elem_type: 6, items }) if items.len() == 3)
        );
        assert!(matches!(nbt.get("Inventory"), Some(Tag::List { items, .. }) if items.len() == 3));
    }

    #[test]
    fn placed_block_and_te_survive_save_reload() {
        let root = temp_saves("persist");
        let session = create_save(&root, "Persist Test", "42", true, 1_700_000_000_000).unwrap();
        assert_eq!(session.seed(), 42);
        let gen = mc189_worldgen::terrain::TerrainGenerator::new(session.seed(), false);

        let mut world = crate::voxel::VoxelWorld::new();
        world.bind_save(session);
        assert!(world.load_chunk(&gen, ChunkPos::new(0, 0)));
        let placed = BlockState::new(BlockId(1), 3);
        // y=200 is safely above any generated terrain at this seed.
        world.set_block(BlockPos::new(8, 200, 8), placed).unwrap();
        assert!(world.is_dirty());
        let chest_pos = BlockPos::new(9, 200, 8);
        world
            .set_block(chest_pos, BlockState::new(BlockId(54), 0))
            .unwrap();
        let chest = Tag::Compound(vec![
            ("x".into(), Tag::Int(9)),
            ("y".into(), Tag::Int(200)),
            ("z".into(), Tag::Int(8)),
            ("id".into(), Tag::Str("Chest".into())),
            (
                "Items".into(),
                Tag::List {
                    elem_type: 10,
                    items: vec![Tag::Compound(vec![
                        ("Slot".into(), Tag::Byte(0)),
                        ("id".into(), Tag::Short(260)),
                        ("Count".into(), Tag::Byte(3)),
                        ("Damage".into(), Tag::Short(0)),
                    ])],
                },
            ),
        ]);
        world
            .store
            .chunk_mut(ChunkPos::new(0, 0))
            .unwrap()
            .set_tile_entity(chest_pos, chest.clone());

        let mut inv = Inventory::new();
        inv.slots[0] = Some(ItemStack::new(1, 1, 0));
        let snap =
            PlayerSnapshot::from_player(&PlayerBody::new([8.5, 72.5, 8.5]), &inv, 1, 20.0, 18000);
        let before = chunk_fingerprint(
            world
                .store
                .chunk_if_loaded(ChunkPos::new(0, 0))
                .expect("loaded chunk"),
        );
        let written = world.save_to_session(&snap).unwrap();
        assert_eq!(written, 1);
        assert!(!world.is_dirty());
        let world_dir = root.join("Persist Test");
        assert!(staging_leftovers(&world_dir).is_empty());
        assert!(staging_leftovers(&world_dir.join("region")).is_empty());

        // Fresh session + world: load_chunk must serve the saved
        // region before generating.
        let session2 = SaveSession::open(&root.join("Persist Test")).unwrap();
        assert!(session2.level().last_played > 1_700_000_000_000);
        assert_eq!(session2.level().time, 18000);
        assert_eq!(session2.level().day_time, 18000);
        let restored = session2.player_snapshot().expect("sidecar written");
        assert_eq!(restored.pos, [8.5, 72.5, 8.5]);
        assert_eq!(restored.game_type, 1);
        assert_eq!(restored.world_time, 18000);

        let mut world2 = crate::voxel::VoxelWorld::new();
        world2.bind_save(session2);
        assert!(world2.load_chunk(&gen, ChunkPos::new(0, 0)));
        assert_eq!(world2.block(BlockPos::new(8, 200, 8)), placed);
        assert_eq!(world2.block(chest_pos), BlockState::new(BlockId(54), 0));
        use mc189_world::WorldAccess;
        let chunk2 = world2.store.chunk_if_loaded(ChunkPos::new(0, 0)).unwrap();
        assert_eq!(chunk2.tile_entity(chest_pos), Some(&chest));
        assert_eq!(chunk_fingerprint(chunk2), before);
        // The saved-first load is clean (no phantom dirty chunk).
        assert!(!world2.is_dirty());

        // Autosave-under-edit: a second edit is committed, a third is not.
        let p2 = BlockPos::new(10, 200, 8);
        world2
            .set_block(p2, BlockState::new(BlockId(3), 0))
            .unwrap();
        assert!(world2.is_dirty());
        let snap2 =
            PlayerSnapshot::from_player(&PlayerBody::new([9.0, 72.5, 8.5]), &inv, 1, 19.0, 24_000);
        world2.save_to_session(&snap2).unwrap();
        assert!(!world2.is_dirty());
        let unsaved = BlockPos::new(11, 200, 8);
        world2
            .set_block(unsaved, BlockState::new(BlockId(5), 0))
            .unwrap();
        assert!(world2.is_dirty());

        let session3 = SaveSession::open(&root.join("Persist Test")).unwrap();
        assert_eq!(session3.level().time, 24_000);
        assert_eq!(session3.player_snapshot().unwrap().world_time, 24_000);
        let mut world3 = crate::voxel::VoxelWorld::new();
        world3.bind_save(session3);
        assert!(world3.load_chunk(&gen, ChunkPos::new(0, 0)));
        assert_eq!(world3.block(BlockPos::new(8, 200, 8)), placed);
        assert_eq!(world3.block(chest_pos), BlockState::new(BlockId(54), 0));
        assert_eq!(world3.block(p2), BlockState::new(BlockId(3), 0));
        assert_eq!(world3.block(unsaved), BlockState::AIR);
        let chunk3 = world3.store.chunk_if_loaded(ChunkPos::new(0, 0)).unwrap();
        assert_eq!(chunk3.tile_entity(chest_pos), Some(&chest));
        assert!(!world3.is_dirty());

        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn autosave_under_edit_preserves_committed_state() {
        let root = temp_saves("autosave");
        let session = create_save(&root, "Autosave Test", "42", true, 1_700_000_000_000).unwrap();
        let world_dir = session.dir().to_path_buf();
        let gen = mc189_worldgen::terrain::TerrainGenerator::new(session.seed(), false);
        let mut world = crate::voxel::VoxelWorld::new();
        world.bind_save(session);
        assert!(world.load_chunk(&gen, ChunkPos::new(0, 0)));

        let body = PlayerBody::new([8.5, 72.5, 8.5]);
        let inv = Inventory::new();
        let mut snap = PlayerSnapshot::from_player(&body, &inv, 1, 20.0, 1000);

        // First autosave: placed block + chest TE.
        let p1 = BlockPos::new(2, 200, 2);
        world.set_block(p1, BlockState::new(BlockId(1), 1)).unwrap();
        assert!(autosave_due(
            Instant::now() - AUTOSAVE_INTERVAL,
            Instant::now(),
            world.is_dirty(),
            AUTOSAVE_INTERVAL
        ));
        let chest_pos = BlockPos::new(3, 200, 2);
        let chest = Tag::Compound(vec![
            ("x".into(), Tag::Int(chest_pos.x)),
            ("y".into(), Tag::Int(chest_pos.y)),
            ("z".into(), Tag::Int(chest_pos.z)),
            ("id".into(), Tag::Str("Chest".into())),
        ]);
        world
            .store
            .chunk_mut(ChunkPos::new(0, 0))
            .unwrap()
            .set_tile_entity(chest_pos, chest.clone());
        world.mark_chunk_dirty(ChunkPos::new(0, 0));
        snap.world_time = 6000;
        assert_eq!(world.save_to_session(&snap).unwrap(), 1);
        assert!(!world.is_dirty());
        assert!(!autosave_due(
            Instant::now() - AUTOSAVE_INTERVAL,
            Instant::now(),
            world.is_dirty(),
            AUTOSAVE_INTERVAL
        ));
        let hash1 = chunk_fingerprint(
            world
                .store
                .chunk_if_loaded(ChunkPos::new(0, 0))
                .expect("loaded chunk"),
        );

        // Second autosave while the player keeps editing: two more
        // chunks in the same region are touched before the save runs.
        let p2 = BlockPos::new(12, 200, 2); // still chunk (0, 0)
        world.set_block(p2, BlockState::new(BlockId(4), 2)).unwrap();
        assert!(world.load_chunk(&gen, ChunkPos::new(1, 0)));
        let p3 = BlockPos::new(17, 200, 2); // chunk (1, 0)
        world.set_block(p3, BlockState::new(BlockId(7), 3)).unwrap();
        assert_eq!(world.dirty_chunks().len(), 2);
        snap.world_time = 12000;
        assert_eq!(world.save_to_session(&snap).unwrap(), 2);
        assert!(!world.is_dirty());
        let hash2 = chunk_fingerprint(
            world
                .store
                .chunk_if_loaded(ChunkPos::new(0, 0))
                .expect("loaded chunk"),
        );
        assert_ne!(hash1, hash2);

        // An edit made after the last autosave has not been committed.
        let unsaved = BlockPos::new(4, 200, 4);
        world
            .set_block(unsaved, BlockState::new(BlockId(35), 5))
            .unwrap();
        assert!(world.is_dirty());

        // Reload from disk: the committed state of both autosaves
        // survives byte-for-byte (block states + tile entities), while
        // the post-autosave edit is absent.
        let session2 = SaveSession::open(&world_dir).unwrap();
        assert_eq!(session2.level().time, 12000);
        assert_eq!(session2.player_snapshot().unwrap().world_time, 12000);
        let mut world2 = crate::voxel::VoxelWorld::new();
        world2.bind_save(session2);
        assert!(world2.load_chunk(&gen, ChunkPos::new(0, 0)));
        assert!(world2.load_chunk(&gen, ChunkPos::new(1, 0)));
        use mc189_world::WorldAccess;
        let c0 = world2.store.chunk_if_loaded(ChunkPos::new(0, 0)).unwrap();
        assert_eq!(chunk_fingerprint(c0), hash2);
        assert_eq!(c0.get(2, 200, 2), BlockState::new(BlockId(1), 1));
        assert_eq!(c0.get(12, 200, 2), BlockState::new(BlockId(4), 2));
        assert_eq!(c0.tile_entity(chest_pos), Some(&chest));
        assert_eq!(c0.get(4, 200, 4), BlockState::AIR);
        let c1 = world2.store.chunk_if_loaded(ChunkPos::new(1, 0)).unwrap();
        assert_eq!(c1.get(17, 200, 2), BlockState::new(BlockId(7), 3));
        assert!(!world2.is_dirty());
        assert!(staging_leftovers(&world_dir).is_empty());
        assert!(staging_leftovers(&world_dir.join("region")).is_empty());

        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn corrupt_chunk_in_region_falls_back_to_generated_terrain() {
        let root = temp_saves("corrupt-chunk");
        let session = create_save(&root, "Corrupt Chunk", "42", true, 1_700_000_000_000).unwrap();
        let world_dir = session.dir().to_path_buf();
        let gen = mc189_worldgen::terrain::TerrainGenerator::new(session.seed(), false);
        let mut world = crate::voxel::VoxelWorld::new();
        world.bind_save(session);
        assert!(world.load_chunk(&gen, ChunkPos::new(0, 0)));
        assert!(world.load_chunk(&gen, ChunkPos::new(1, 0)));
        let good = BlockState::new(BlockId(1), 3);
        world.set_block(BlockPos::new(8, 200, 8), good).unwrap();
        let survivor = BlockState::new(BlockId(4), 1);
        world
            .set_block(BlockPos::new(20, 200, 8), survivor)
            .unwrap();
        let snap = PlayerSnapshot::from_player(
            &PlayerBody::new([8.5, 72.5, 8.5]),
            &Inventory::new(),
            1,
            20.0,
            1000,
        );
        assert_eq!(world.save_to_session(&snap).unwrap(), 2);

        // Truncate the zlib payload of chunk (0, 0) inside r.0.0.mca,
        // leaving chunk (1, 0) intact.
        let region_path = world_dir.join("region/r.0.0.mca");
        let mut bytes = std::fs::read(&region_path).unwrap();
        let slot = ChunkPos::new(0, 0).region_slot();
        let raw = u32::from_be_bytes([
            bytes[slot * 4],
            bytes[slot * 4 + 1],
            bytes[slot * 4 + 2],
            bytes[slot * 4 + 3],
        ]);
        let offset = (raw >> 8) as usize * 4096;
        let length = u32::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        let comp_byte = bytes[offset + 4];
        assert_eq!(comp_byte, 2); // zlib
                                  // Flip the compression byte to an unsupported value: a corrupt
                                  // chunk record, with valid framing for the rest of the region.
        bytes[offset + 4] = 99;
        assert!(length > 1);
        std::fs::write(&region_path, &bytes).unwrap();

        let mut session2 = SaveSession::open(&world_dir).unwrap();
        assert!(session2.corrupt_chunks.is_empty());
        assert_eq!(session2.load_chunk(ChunkPos::new(0, 0)), None);
        assert!(session2.corrupt_chunks.contains(&ChunkPos::new(0, 0)));
        // Loading the same corrupt chunk again does not add another log entry.
        assert_eq!(session2.load_chunk(ChunkPos::new(0, 0)), None);
        assert_eq!(session2.corrupt_chunks.len(), 1);
        // The untouched chunk in the same region still loads from disk.
        assert_eq!(
            session2
                .load_chunk(ChunkPos::new(1, 0))
                .unwrap()
                .get(20, 200, 8),
            survivor
        );

        let mut world2 = crate::voxel::VoxelWorld::new();
        world2.bind_save(session2);
        assert!(world2.load_chunk(&gen, ChunkPos::new(0, 0)));
        assert_eq!(world2.block(BlockPos::new(8, 200, 8)), BlockState::AIR);
        assert!(world2.load_chunk(&gen, ChunkPos::new(1, 0)));
        assert_eq!(world2.block(BlockPos::new(20, 200, 8)), survivor);

        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn truncated_chunk_payload_falls_back_to_generated_terrain() {
        let root = temp_saves("trunc-payload");
        let session = create_save(&root, "Trunc Payload", "42", true, 1_700_000_000_000).unwrap();
        let world_dir = session.dir().to_path_buf();
        let gen = mc189_worldgen::terrain::TerrainGenerator::new(session.seed(), false);
        let mut world = crate::voxel::VoxelWorld::new();
        world.bind_save(session);
        assert!(world.load_chunk(&gen, ChunkPos::new(0, 0)));
        world
            .set_block(BlockPos::new(8, 200, 8), BlockState::new(BlockId(1), 0))
            .unwrap();
        let snap = PlayerSnapshot::from_player(
            &PlayerBody::new([8.5, 72.5, 8.5]),
            &Inventory::new(),
            1,
            20.0,
            1000,
        );
        world.save_to_session(&snap).unwrap();

        // Truncate the compressed payload by shrinking the record length
        // (compression byte + 1 byte) so zlib decode fails.
        let region_path = world_dir.join("region/r.0.0.mca");
        let mut bytes = std::fs::read(&region_path).unwrap();
        let slot = ChunkPos::new(0, 0).region_slot();
        let raw = u32::from_be_bytes([
            bytes[slot * 4],
            bytes[slot * 4 + 1],
            bytes[slot * 4 + 2],
            bytes[slot * 4 + 3],
        ]);
        let offset = (raw >> 8) as usize * 4096;
        bytes[offset..offset + 4].copy_from_slice(&2u32.to_be_bytes());
        std::fs::write(&region_path, &bytes).unwrap();

        let mut session2 = SaveSession::open(&world_dir).unwrap();
        assert_eq!(session2.load_chunk(ChunkPos::new(0, 0)), None);
        assert!(session2.corrupt_chunks.contains(&ChunkPos::new(0, 0)));

        let mut world2 = crate::voxel::VoxelWorld::new();
        world2.bind_save(session2);
        assert!(world2.load_chunk(&gen, ChunkPos::new(0, 0)));
        assert_eq!(world2.block(BlockPos::new(8, 200, 8)), BlockState::AIR);

        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn truncated_region_and_level_dat_are_handled_without_panic() {
        let root = temp_saves("trunc");
        let session = create_save(&root, "Truncated", "42", false, 1_700_000_000_000).unwrap();
        let world_dir = session.dir().to_path_buf();
        let gen = mc189_worldgen::terrain::TerrainGenerator::new(session.seed(), false);

        // Truncated .mca: whole-region read fails once, generation
        // proceeds without panic.
        std::fs::write(world_dir.join("region/r.0.0.mca"), vec![0u8; 100]).unwrap();
        let mut session2 = SaveSession::open(&world_dir).unwrap();
        assert_eq!(session2.load_chunk(ChunkPos::new(0, 0)), None);
        assert!(session2.failed_regions.contains(&(0, 0)));
        assert_eq!(session2.load_chunk(ChunkPos::new(1, 0)), None);
        assert_eq!(session2.failed_regions.len(), 1);
        let mut world2 = crate::voxel::VoxelWorld::new();
        world2.bind_save(session2);
        assert!(world2.load_chunk(&gen, ChunkPos::new(0, 0)));

        // Corrupt level.dat: world select marks it unreadable and the
        // play launch path refuses to open a session.
        for bad in [&b"not nbt"[..], &[0x1f, 0x8b, 0x08, 0x00][..]] {
            std::fs::write(world_dir.join("level.dat"), bad).unwrap();
            let entry = SaveEntry::from_dir(&world_dir);
            assert!(!entry.parseable);
            assert_eq!(entry.folder, "Truncated");
            assert!(list_saves(&root)
                .iter()
                .any(|e| e.folder == "Truncated" && !e.parseable));
            let err = SaveSession::open(&world_dir).unwrap_err();
            assert!(err.contains("level.dat"), "error: {err}");
            let launch = crate::title::SingleplayerLaunch {
                dir: world_dir.clone(),
                seed: 42,
                game_type: 0,
            };
            assert!(launch.open_session().is_err());
            assert!(rename_save(&world_dir, "New Name").is_err());
        }
        assert!(staging_leftovers(&world_dir).is_empty());

        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }
}
