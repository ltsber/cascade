//! Render-agnostic GUI screen model: state machines and pure layout
//! geometry, with no egui / windowing dependency.
//!
//! A renderer (egui or otherwise) reads a screen's [`layout`] output,
//! draws each [`GuiWidget`], and feeds user interaction back through
//! the `activate_*` / setter methods. Every widget `label` is a
//! language key (see [`lang`]); resolving keys to text is the
//! renderer's job, so no display text is embedded here.
//!
//! [`layout`]: MainMenu::layout

/// Language keys (1.8.9 `en_US` keys). Keys only — never display text.
pub mod lang {
    pub const MENU_SINGLEPLAYER: &str = "menu.singleplayer";
    pub const MENU_MULTIPLAYER: &str = "menu.multiplayer";
    pub const MENU_ONLINE: &str = "menu.online";
    pub const MENU_OPTIONS: &str = "menu.options";
    pub const MENU_QUIT: &str = "menu.quit";
    pub const MENU_RETURN_TO_GAME: &str = "menu.returnToGame";
    pub const MENU_DISCONNECT: &str = "menu.disconnect";
    pub const MENU_SHARE_TO_LAN: &str = "menu.shareToLan";

    pub const SELECT_WORLD_TITLE: &str = "selectWorld.title";
    pub const SELECT_WORLD_SELECT: &str = "selectWorld.select";
    pub const SELECT_WORLD_CREATE: &str = "selectWorld.create";
    pub const SELECT_WORLD_DELETE: &str = "selectWorld.delete";
    pub const SELECT_WORLD_RENAME: &str = "selectWorld.rename";
    pub const SELECT_WORLD_CANCEL: &str = "selectWorld.cancel";
    pub const SELECT_WORLD_NEW_WORLD: &str = "selectWorld.newWorld";
    pub const SELECT_WORLD_ENTER_NAME: &str = "selectWorld.enterName";
    pub const SELECT_WORLD_ENTER_SEED: &str = "selectWorld.enterSeed";
    pub const SELECT_WORLD_GAME_MODE: &str = "selectWorld.gameMode";
    pub const SELECT_WORLD_WORLD_TYPE: &str = "selectWorld.worldType";
    pub const SELECT_WORLD_ALLOW_COMMANDS: &str = "selectWorld.allowCommands";
    pub const SELECT_WORLD_BONUS_ITEMS: &str = "selectWorld.bonusItems";
    pub const SELECT_WORLD_CREATE_TITLE: &str = "selectWorld.createWorld";

    pub const GAME_MODE_SURVIVAL: &str = "selectWorld.gameMode.survival";
    pub const GAME_MODE_CREATIVE: &str = "selectWorld.gameMode.creative";
    pub const GAME_MODE_ADVENTURE: &str = "selectWorld.gameMode.adventure";
    pub const GAME_MODE_HARDCORE: &str = "selectWorld.gameMode.hardcore";

    pub const WORLD_TYPE_DEFAULT: &str = "selectWorld.worldType.default";
    pub const WORLD_TYPE_FLAT: &str = "selectWorld.worldType.flat";
    pub const WORLD_TYPE_LARGE_BIOMES: &str = "selectWorld.worldType.largeBiomes";
    pub const WORLD_TYPE_AMPLIFIED: &str = "selectWorld.worldType.amplified";
    pub const WORLD_TYPE_CUSTOMIZED: &str = "selectWorld.worldType.customized";

    pub const MULTIPLAYER_TITLE: &str = "multiplayer.title";
    pub const MULTIPLAYER_JOIN: &str = "multiplayer.join";
    pub const MULTIPLAYER_DIRECT_CONNECT: &str = "multiplayer.directconnect";
    pub const MULTIPLAYER_ADD_SERVER: &str = "multiplayer.add";
    pub const MULTIPLAYER_CONNECT: &str = "multiplayer.connect";
    pub const ADD_SERVER_TITLE: &str = "addServer.title";
    pub const ADD_SERVER_ADD: &str = "addServer.add";
    pub const ADD_SERVER_ENTER_NAME: &str = "addServer.enterName";
    pub const ADD_SERVER_ENTER_IP: &str = "addServer.enterIp";

    pub const GUI_DONE: &str = "gui.done";
    pub const GUI_CANCEL: &str = "gui.cancel";

    pub const OPTIONS_TITLE: &str = "options.title";
    pub const OPTIONS_FOV: &str = "options.fov";
    pub const OPTIONS_RENDER_DISTANCE: &str = "options.renderDistance";
    pub const OPTIONS_GRAPHICS: &str = "options.graphics";
    pub const OPTIONS_GRAPHICS_FAST: &str = "options.graphics.fast";
    pub const OPTIONS_GRAPHICS_FANCY: &str = "options.graphics.fancy";
    pub const OPTIONS_SMOOTH_LIGHTING: &str = "options.smoothLighting";
    pub const OPTIONS_SMOOTH_LIGHTING_OFF: &str = "options.smoothLighting.off";
    pub const OPTIONS_SMOOTH_LIGHTING_MINIMUM: &str = "options.smoothLighting.minimum";
    pub const OPTIONS_SMOOTH_LIGHTING_MAXIMUM: &str = "options.smoothLighting.maximum";
    pub const OPTIONS_CLOUDS: &str = "options.clouds";
    pub const OPTIONS_CLOUDS_OFF: &str = "options.clouds.off";
    pub const OPTIONS_CLOUDS_FAST: &str = "options.clouds.fast";
    pub const OPTIONS_CLOUDS_FANCY: &str = "options.clouds.fancy";
    pub const OPTIONS_PARTICLES: &str = "options.particles";
    pub const OPTIONS_PARTICLES_ALL: &str = "options.particles.all";
    pub const OPTIONS_PARTICLES_DECREASED: &str = "options.particles.decreased";
    pub const OPTIONS_PARTICLES_MINIMAL: &str = "options.particles.minimal";
    pub const OPTIONS_MIPMAP: &str = "options.mipmap";
    pub const OPTIONS_GUI_SCALE: &str = "options.guiScale";
    pub const OPTIONS_GUI_SCALE_AUTO: &str = "options.guiScale.auto";
    pub const OPTIONS_GUI_SCALE_SMALL: &str = "options.guiScale.small";
    pub const OPTIONS_GUI_SCALE_NORMAL: &str = "options.guiScale.normal";
    pub const OPTIONS_GUI_SCALE_LARGE: &str = "options.guiScale.large";
}

/// Intent produced by activating a widget, consumed by the navigator.
#[derive(Clone, Debug, PartialEq)]
pub enum GuiAction {
    OpenSingleplayer,
    OpenMultiplayer,
    OpenRealms,
    OpenLanguage,
    OpenOptions,
    Quit,
    Back,
    CreateWorld {
        seed: Option<String>,
        gamemode: GameMode,
        world_name: String,
    },
    SelectWorld {
        name: String,
    },
    JoinServer {
        address: String,
    },
    None,
}

/// One world-creation game mode, in cycle order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameMode {
    #[default]
    Survival,
    Creative,
    Adventure,
    Hardcore,
}

impl GameMode {
    /// Modes in cycle order.
    pub const ALL: [GameMode; 4] = [
        GameMode::Survival,
        GameMode::Creative,
        GameMode::Adventure,
        GameMode::Hardcore,
    ];

    /// Next mode in [`GameMode::ALL`] order (wraps).
    pub fn next(self) -> GameMode {
        let i = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    /// Previous mode in [`GameMode::ALL`] order (wraps).
    pub fn prev(self) -> GameMode {
        let i = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Self::ALL[(i + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    pub fn label_key(self) -> &'static str {
        match self {
            GameMode::Survival => lang::GAME_MODE_SURVIVAL,
            GameMode::Creative => lang::GAME_MODE_CREATIVE,
            GameMode::Adventure => lang::GAME_MODE_ADVENTURE,
            GameMode::Hardcore => lang::GAME_MODE_HARDCORE,
        }
    }
}

/// One world type, in cycle order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorldType {
    #[default]
    Default,
    Flat,
    LargeBiomes,
    Amplified,
    Customized,
}

impl WorldType {
    /// World types in cycle order.
    pub const ALL: [WorldType; 5] = [
        WorldType::Default,
        WorldType::Flat,
        WorldType::LargeBiomes,
        WorldType::Amplified,
        WorldType::Customized,
    ];

    /// Next world type in [`WorldType::ALL`] order (wraps).
    pub fn next(self) -> WorldType {
        let i = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    /// Previous world type in [`WorldType::ALL`] order (wraps).
    pub fn prev(self) -> WorldType {
        let i = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Self::ALL[(i + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    pub fn label_key(self) -> &'static str {
        match self {
            WorldType::Default => lang::WORLD_TYPE_DEFAULT,
            WorldType::Flat => lang::WORLD_TYPE_FLAT,
            WorldType::LargeBiomes => lang::WORLD_TYPE_LARGE_BIOMES,
            WorldType::Amplified => lang::WORLD_TYPE_AMPLIFIED,
            WorldType::Customized => lang::WORLD_TYPE_CUSTOMIZED,
        }
    }
}

/// A single widget in *scaled* (GUI) coordinates, as produced by a
/// screen's `layout`. `label` is a language key (except splash text).
#[derive(Clone, Debug, PartialEq)]
pub struct GuiWidget {
    pub id: &'static str,
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub enabled: bool,
}

fn widget(
    id: &'static str,
    label: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    enabled: bool,
) -> GuiWidget {
    GuiWidget {
        id,
        label: label.to_owned(),
        x,
        y,
        w,
        h,
        enabled,
    }
}

/// Standard button size / row pitch in scaled coordinates.
pub const BUTTON_W: f32 = 200.0;
pub const BUTTON_H: f32 = 20.0;
const BUTTON_GAP: f32 = 4.0;

fn centered_x(width: f32, w: f32) -> f32 {
    ((width - w) / 2.0).max(0.0)
}

/// A vertically centred column of `BUTTON_W x BUTTON_H` widgets.
/// `items` are `(id, label key, enabled)`.
fn centered_column(
    width: f32,
    height: f32,
    items: &[(&'static str, &str, bool)],
) -> Vec<GuiWidget> {
    if items.is_empty() {
        return Vec::new();
    }
    let pitch = BUTTON_H + BUTTON_GAP;
    let total = pitch * items.len() as f32 - BUTTON_GAP;
    let start_y = ((height - total) / 2.0).max(0.0);
    let x = centered_x(width, BUTTON_W);
    items
        .iter()
        .enumerate()
        .map(|(i, &(id, label, enabled))| {
            widget(
                id,
                label,
                x,
                start_y + pitch * i as f32,
                BUTTON_W,
                BUTTON_H,
                enabled,
            )
        })
        .collect()
}

// ---------------------------------------------------------------------
// GUI scaling
// ---------------------------------------------------------------------

fn ceil_div(value: u32, scale: u32) -> u32 {
    let scale = scale.max(1);
    value / scale + u32::from(value % scale != 0)
}

/// Scaled (GUI) width for a framebuffer width: ceiling division.
pub fn scaled_width(framebuffer_w: u32, scale: u32) -> u32 {
    ceil_div(framebuffer_w, scale)
}

/// Scaled (GUI) height for a framebuffer height: ceiling division.
pub fn scaled_height(framebuffer_h: u32, scale: u32) -> u32 {
    ceil_div(framebuffer_h, scale)
}

/// `(scaled_width, scaled_height)` for a framebuffer size and scale.
pub fn scaled_dimensions(framebuffer_w: u32, framebuffer_h: u32, scale: u32) -> (u32, u32) {
    (
        scaled_width(framebuffer_w, scale),
        scaled_height(framebuffer_h, scale),
    )
}

/// Effective GUI scale factor.
///
/// `setting == 0` is Auto: the largest scale whose scaled size stays
/// at least 320x240. `setting >= 1` is taken as the literal scale.
///
/// Unicode odd++ `[M] verify`: when `unicode` is set, an odd scale is
/// incremented (odd -> even). This is the behaviour this module was
/// specified with; central should re-verify against ScaledResolution.
pub fn gui_scale(framebuffer_w: u32, framebuffer_h: u32, setting: u8, unicode: bool) -> u32 {
    if framebuffer_w == 0 || framebuffer_h == 0 {
        return 1;
    }
    let mut scale = if setting == 0 {
        let mut s: u32 = 1;
        loop {
            let next = s + 1;
            if scaled_width(framebuffer_w, next) >= 320 && scaled_height(framebuffer_h, next) >= 240
            {
                s = next;
            } else {
                break;
            }
        }
        s
    } else {
        u32::from(setting)
    };
    if unicode && scale % 2 == 1 {
        scale += 1;
    }
    scale
}

// ---------------------------------------------------------------------
// Main menu
// ---------------------------------------------------------------------

/// Title screen state. Geometry (vanilla 1.8.9):
/// column anchored at `j = height / 4 + 48` — three 200x20 rows
/// at pitch 24, then Options... / Quit Game (98-wide pair) and
/// the 20x20 language button 12 px lower still, at `j + 84`.
#[derive(Clone, Debug, Default)]
pub struct MainMenu {
    /// Splash text shown by the renderer (may be empty).
    pub splash_text: String,
}

impl MainMenu {
    pub fn new(splash_text: impl Into<String>) -> MainMenu {
        MainMenu {
            splash_text: splash_text.into(),
        }
    }

    /// Widgets in scaled coordinates for a screen of `width` x
    /// `height` (already divided by the GUI scale).
    ///
    /// Vanilla uses integer scaled coordinates: column top
    /// `j = height / 4 + 48`, pitch `BUTTON_H + BUTTON_GAP` (24)
    /// for the three full rows at `x = width / 2 - 100` (200 wide).
    /// The bottom row sits 12 px below the pitch grid
    /// (`j + 72 + 12` in vanilla `initGui`): Options... at
    /// `width / 2 - 100` and Quit Game at `width / 2 + 2`, each
    /// 98 wide (98 + 4 gap + 98 = 200), plus the language button
    /// at `width / 2 - 124` (20x20, empty label). The divisions
    /// below truncate like Java `int` division on the
    /// non-negative scaled sizes this API receives.
    pub fn layout(&self, width: f32, height: f32) -> Vec<GuiWidget> {
        let half_w = 98.0;
        let x = ((width as i32) / 2 - 100) as f32;
        let quit_x = ((width as i32) / 2 + 2) as f32;
        let lang_x = ((width as i32) / 2 - 124) as f32;
        let j = ((height as i32) / 4 + 48) as f32;
        let pitch = BUTTON_H + BUTTON_GAP;
        let bottom_y = j + 3.0 * pitch + 12.0;
        vec![
            widget(
                "singleplayer",
                lang::MENU_SINGLEPLAYER,
                x,
                j,
                BUTTON_W,
                BUTTON_H,
                true,
            ),
            widget(
                "multiplayer",
                lang::MENU_MULTIPLAYER,
                x,
                j + pitch,
                BUTTON_W,
                BUTTON_H,
                true,
            ),
            widget(
                "online",
                lang::MENU_ONLINE,
                x,
                j + 2.0 * pitch,
                BUTTON_W,
                BUTTON_H,
                true,
            ),
            widget(
                "options",
                lang::MENU_OPTIONS,
                x,
                bottom_y,
                half_w,
                BUTTON_H,
                true,
            ),
            widget(
                "quit",
                lang::MENU_QUIT,
                quit_x,
                bottom_y,
                half_w,
                BUTTON_H,
                true,
            ),
            widget("language", "", lang_x, bottom_y, BUTTON_H, BUTTON_H, true),
        ]
    }

    pub fn activate(&self, id: &str) -> GuiAction {
        match id {
            "singleplayer" => GuiAction::OpenSingleplayer,
            "multiplayer" => GuiAction::OpenMultiplayer,
            "online" => GuiAction::OpenRealms,
            "language" => GuiAction::OpenLanguage,
            "options" => GuiAction::OpenOptions,
            "quit" => GuiAction::Quit,
            _ => GuiAction::None,
        }
    }
}

// ---------------------------------------------------------------------
// World selection
// ---------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct WorldEntry {
    pub name: String,
    /// Secondary line (mode / last played); stub data leaves it empty.
    pub info: String,
}

impl WorldEntry {
    pub fn new(name: impl Into<String>) -> WorldEntry {
        WorldEntry {
            name: name.into(),
            info: String::new(),
        }
    }
}

/// World-selection screen state (stub list data).
#[derive(Clone, Debug, Default)]
pub struct SelectWorld {
    pub entries: Vec<WorldEntry>,
    pub selected: Option<usize>,
    /// First entry index shown by the renderer.
    pub scroll_offset: usize,
}

impl SelectWorld {
    pub fn new(entries: Vec<WorldEntry>) -> SelectWorld {
        SelectWorld {
            entries,
            selected: None,
            scroll_offset: 0,
        }
    }

    /// Stub-data constructor: one entry per text line.
    pub fn from_texts(texts: &[&str]) -> SelectWorld {
        SelectWorld::new(texts.iter().map(|t| WorldEntry::new(*t)).collect())
    }

    pub fn select(&mut self, index: usize) {
        if index < self.entries.len() {
            self.selected = Some(index);
        }
    }

    pub fn selected_entry(&self) -> Option<&WorldEntry> {
        self.selected.and_then(|i| self.entries.get(i))
    }

    pub fn layout(&self, width: f32, height: f32) -> Vec<GuiWidget> {
        let mut out = Vec::new();
        let list_w = (width - 32.0).max(0.0);
        let x = centered_x(width, list_w);
        let top = 56.0;
        // Vanilla 1.8.9 button block (three rows above the bottom
        // edge): Play Selected World centred, then Create/Delete
        // and Rename/Cancel as 98-wide pairs.
        let select_y = height - 76.0;
        let buttons_y = select_y + 24.0;
        let row_pitch = 40.0;
        let visible = if select_y > top {
            ((select_y - top) / row_pitch) as usize
        } else {
            0
        };
        let start = self.scroll_offset.min(self.entries.len());
        for (row, entry) in self.entries.iter().skip(start).take(visible).enumerate() {
            // Row id is the widget kind; the renderer distinguishes
            // rows by order within the returned vector. The label is
            // entry data (the world name), not a lang key.
            out.push(widget(
                "world_entry",
                &entry.name,
                x,
                top + row_pitch * row as f32,
                list_w,
                36.0,
                true,
            ));
        }
        let has_selection = self.selected_entry().is_some();
        let cx = centered_x(width, BUTTON_W);
        let half_w = 98.0;
        let right_x = centered_x(width, BUTTON_W) + BUTTON_W - half_w;
        out.push(widget(
            "select",
            lang::SELECT_WORLD_SELECT,
            cx,
            select_y,
            BUTTON_W,
            BUTTON_H,
            has_selection,
        ));
        out.push(widget(
            "create",
            lang::SELECT_WORLD_CREATE,
            cx,
            buttons_y,
            half_w,
            BUTTON_H,
            true,
        ));
        out.push(widget(
            "delete",
            lang::SELECT_WORLD_DELETE,
            right_x,
            buttons_y,
            half_w,
            BUTTON_H,
            has_selection,
        ));
        out.push(widget(
            "rename",
            lang::SELECT_WORLD_RENAME,
            cx,
            buttons_y + 24.0,
            half_w,
            BUTTON_H,
            has_selection,
        ));
        out.push(widget(
            "cancel",
            lang::SELECT_WORLD_CANCEL,
            right_x,
            buttons_y + 24.0,
            half_w,
            BUTTON_H,
            true,
        ));
        out
    }

    pub fn activate(&self, id: &str) -> GuiAction {
        match id {
            "select" => match self.selected_entry() {
                Some(entry) => GuiAction::SelectWorld {
                    name: entry.name.clone(),
                },
                None => GuiAction::None,
            },
            // No GuiAction variants open the create/rename/delete
            // flows; the navigator keys off the widget id directly.
            "create" | "rename" | "delete" => GuiAction::None,
            "cancel" => GuiAction::Back,
            _ => GuiAction::None,
        }
    }
}

// ---------------------------------------------------------------------
// World creation
// ---------------------------------------------------------------------

/// Create-world screen state (text fields + cycling options).
#[derive(Clone, Debug, Default)]
pub struct CreateWorld {
    /// Name field text. Empty means "unnamed" (see `create_action`).
    pub world_name: String,
    /// Seed field text. Empty/blank means no seed.
    pub seed_text: String,
    pub gamemode: GameMode,
    pub world_type: WorldType,
    pub allow_cheats: bool,
    pub bonus_items: bool,
}

impl CreateWorld {
    pub fn new() -> CreateWorld {
        CreateWorld::default()
    }

    pub fn set_world_name(&mut self, text: impl Into<String>) {
        self.world_name = text.into();
    }

    pub fn set_seed_text(&mut self, text: impl Into<String>) {
        self.seed_text = text.into();
    }

    pub fn type_seed_char(&mut self, ch: char) {
        self.seed_text.push(ch);
    }

    pub fn backspace_seed_char(&mut self) {
        self.seed_text.pop();
    }

    pub fn type_name_char(&mut self, ch: char) {
        self.world_name.push(ch);
    }

    pub fn backspace_name_char(&mut self) {
        self.world_name.pop();
    }

    pub fn set_gamemode(&mut self, mode: GameMode) {
        self.gamemode = mode;
        if mode == GameMode::Hardcore {
            // Hardcore worlds cannot allow cheats.
            self.allow_cheats = false;
        }
    }

    pub fn cycle_gamemode(&mut self) {
        self.set_gamemode(self.gamemode.next());
    }

    pub fn cycle_gamemode_back(&mut self) {
        self.set_gamemode(self.gamemode.prev());
    }

    pub fn cycle_world_type(&mut self) {
        self.world_type = self.world_type.next();
    }

    pub fn cycle_world_type_back(&mut self) {
        self.world_type = self.world_type.prev();
    }

    pub fn toggle_allow_cheats(&mut self) {
        if self.gamemode != GameMode::Hardcore {
            self.allow_cheats = !self.allow_cheats;
        }
    }

    pub fn toggle_bonus_items(&mut self) {
        self.bonus_items = !self.bonus_items;
    }

    /// Parsed seed: `None` when the field is blank.
    pub fn seed_value(&self) -> Option<String> {
        let trimmed = self.seed_text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        }
    }

    /// Commit action. A blank name falls back to the
    /// `selectWorld.newWorld` lang key; the lang layer resolves it
    /// to the default display name (no display text embedded here).
    pub fn create_action(&self) -> GuiAction {
        let name = self.world_name.trim();
        GuiAction::CreateWorld {
            seed: self.seed_value(),
            gamemode: self.gamemode,
            world_name: if name.is_empty() {
                lang::SELECT_WORLD_NEW_WORLD.to_owned()
            } else {
                name.to_owned()
            },
        }
    }

    pub fn layout(&self, width: f32, height: f32) -> Vec<GuiWidget> {
        centered_column(
            width,
            height,
            &[
                ("world_name", lang::SELECT_WORLD_ENTER_NAME, true),
                ("seed", lang::SELECT_WORLD_ENTER_SEED, true),
                ("gamemode", lang::SELECT_WORLD_GAME_MODE, true),
                ("world_type", lang::SELECT_WORLD_WORLD_TYPE, true),
                (
                    "allow_cheats",
                    lang::SELECT_WORLD_ALLOW_COMMANDS,
                    self.gamemode != GameMode::Hardcore,
                ),
                ("bonus_items", lang::SELECT_WORLD_BONUS_ITEMS, true),
                ("create", lang::SELECT_WORLD_CREATE_TITLE, true),
                ("cancel", lang::SELECT_WORLD_CANCEL, true),
            ],
        )
    }

    pub fn activate(&self, id: &str) -> GuiAction {
        match id {
            "create" => self.create_action(),
            "cancel" => GuiAction::Back,
            _ => GuiAction::None,
        }
    }
}

// ---------------------------------------------------------------------
// Multiplayer
// ---------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MultiplayerMode {
    #[default]
    List,
    DirectConnect,
    AddServer,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ServerEntry {
    pub name: String,
    pub address: String,
}

impl ServerEntry {
    pub fn new(name: impl Into<String>, address: impl Into<String>) -> ServerEntry {
        ServerEntry {
            name: name.into(),
            address: address.into(),
        }
    }
}

/// Multiplayer screen state: server list plus the text fields for
/// Direct Connect and Add Server.
#[derive(Clone, Debug, Default)]
pub struct Multiplayer {
    pub servers: Vec<ServerEntry>,
    pub selected: Option<usize>,
    pub scroll_offset: usize,
    pub mode: MultiplayerMode,
    /// Direct Connect address field.
    pub address_text: String,
    /// Add Server name field.
    pub add_name_text: String,
    /// Add Server address field.
    pub add_address_text: String,
}

impl Multiplayer {
    pub fn new(servers: Vec<ServerEntry>) -> Multiplayer {
        Multiplayer {
            servers,
            selected: None,
            scroll_offset: 0,
            mode: MultiplayerMode::List,
            address_text: String::new(),
            add_name_text: String::new(),
            add_address_text: String::new(),
        }
    }

    /// Stub-data constructor: one entry per text line (name = address).
    pub fn from_texts(texts: &[&str]) -> Multiplayer {
        Multiplayer::new(texts.iter().map(|t| ServerEntry::new(*t, *t)).collect())
    }

    pub fn select(&mut self, index: usize) {
        if index < self.servers.len() {
            self.selected = Some(index);
        }
    }

    pub fn selected_server(&self) -> Option<&ServerEntry> {
        self.selected.and_then(|i| self.servers.get(i))
    }

    pub fn open_direct_connect(&mut self) {
        self.mode = MultiplayerMode::DirectConnect;
    }

    pub fn open_add_server(&mut self) {
        self.mode = MultiplayerMode::AddServer;
    }

    pub fn cancel_edit(&mut self) {
        self.mode = MultiplayerMode::List;
    }

    pub fn set_address_text(&mut self, text: impl Into<String>) {
        self.address_text = text.into();
    }

    pub fn type_address_char(&mut self, ch: char) {
        self.address_text.push(ch);
    }

    pub fn backspace_address_char(&mut self) {
        self.address_text.pop();
    }

    pub fn set_add_name_text(&mut self, text: impl Into<String>) {
        self.add_name_text = text.into();
    }

    pub fn set_add_address_text(&mut self, text: impl Into<String>) {
        self.add_address_text = text.into();
    }

    /// Join by the Direct Connect field (trimmed); blank -> `None`.
    pub fn direct_connect_action(&self) -> GuiAction {
        let address = self.address_text.trim();
        if address.is_empty() {
            GuiAction::None
        } else {
            GuiAction::JoinServer {
                address: address.to_owned(),
            }
        }
    }

    /// Append the Add Server fields as an entry and return to the
    /// list. Returns `false` (staying in AddServer mode) when the
    /// address field is blank.
    pub fn commit_add_server(&mut self) -> bool {
        let address = self.add_address_text.trim().to_owned();
        if address.is_empty() {
            return false;
        }
        let name = self.add_name_text.trim();
        let name = if name.is_empty() {
            address.clone()
        } else {
            name.to_owned()
        };
        self.servers.push(ServerEntry::new(name, address));
        self.mode = MultiplayerMode::List;
        true
    }

    pub fn layout(&self, width: f32, height: f32) -> Vec<GuiWidget> {
        match self.mode {
            MultiplayerMode::DirectConnect => centered_column(
                width,
                height,
                &[
                    ("address", lang::MULTIPLAYER_DIRECT_CONNECT, true),
                    (
                        "connect",
                        lang::MULTIPLAYER_CONNECT,
                        !self.address_text.trim().is_empty(),
                    ),
                    ("cancel", lang::GUI_CANCEL, true),
                ],
            ),
            MultiplayerMode::AddServer => centered_column(
                width,
                height,
                &[
                    ("add_name", lang::ADD_SERVER_ENTER_NAME, true),
                    ("add_address", lang::ADD_SERVER_ENTER_IP, true),
                    (
                        "done",
                        lang::ADD_SERVER_ADD,
                        !self.add_address_text.trim().is_empty(),
                    ),
                    ("cancel", lang::GUI_CANCEL, true),
                ],
            ),
            MultiplayerMode::List => {
                let mut out = Vec::new();
                let list_w = (width - 32.0).max(0.0);
                let x = centered_x(width, list_w);
                let top = 56.0;
                let pitch = 24.0;
                let button_count = 4.0;
                let buttons_total = pitch * button_count - BUTTON_GAP;
                let buttons_y = height - 8.0 - buttons_total;
                let row_pitch = 40.0;
                let visible = if buttons_y > top {
                    ((buttons_y - top) / row_pitch) as usize
                } else {
                    0
                };
                let start = self.scroll_offset.min(self.servers.len());
                for row in 0..visible.min(self.servers.len().saturating_sub(start)) {
                    // Label is entry data (the server name).
                    let server = &self.servers[start + row];
                    out.push(widget(
                        "server_entry",
                        &server.name,
                        x,
                        top + row_pitch * row as f32,
                        list_w,
                        36.0,
                        true,
                    ));
                }
                let has_selection = self.selected_server().is_some();
                let bx = centered_x(width, BUTTON_W);
                for (i, (id, label, enabled)) in [
                    ("join", lang::MULTIPLAYER_JOIN, has_selection),
                    ("direct_connect", lang::MULTIPLAYER_DIRECT_CONNECT, true),
                    ("add", lang::MULTIPLAYER_ADD_SERVER, true),
                    ("cancel", lang::GUI_CANCEL, true),
                ]
                .into_iter()
                .enumerate()
                {
                    out.push(widget(
                        id,
                        label,
                        bx,
                        buttons_y + pitch * i as f32,
                        BUTTON_W,
                        BUTTON_H,
                        enabled,
                    ));
                }
                out
            }
        }
    }

    pub fn activate(&self, id: &str) -> GuiAction {
        match self.mode {
            MultiplayerMode::List => match id {
                "join" => match self.selected_server() {
                    Some(server) => GuiAction::JoinServer {
                        address: server.address.clone(),
                    },
                    None => GuiAction::None,
                },
                "cancel" => GuiAction::Back,
                // "direct_connect" / "add" switch `self.mode`; the
                // caller applies them via open_direct_connect /
                // open_add_server (activation takes &self here).
                _ => GuiAction::None,
            },
            MultiplayerMode::DirectConnect => match id {
                "connect" => self.direct_connect_action(),
                "cancel" => GuiAction::Back,
                _ => GuiAction::None,
            },
            MultiplayerMode::AddServer => match id {
                "cancel" => GuiAction::Back,
                _ => GuiAction::None,
            },
        }
    }
}

// ---------------------------------------------------------------------
// Pause menu
// ---------------------------------------------------------------------

/// In-game pause menu state.
#[derive(Clone, Debug, Default)]
pub struct PauseMenu;

impl PauseMenu {
    pub fn new() -> PauseMenu {
        PauseMenu
    }

    pub fn layout(&self, width: f32, height: f32) -> Vec<GuiWidget> {
        centered_column(
            width,
            height,
            &[
                ("back_to_game", lang::MENU_RETURN_TO_GAME, true),
                ("options", lang::MENU_OPTIONS, true),
                ("share_to_lan", lang::MENU_SHARE_TO_LAN, true),
                ("save_and_quit", lang::MENU_DISCONNECT, true),
            ],
        )
    }

    pub fn activate(&self, id: &str) -> GuiAction {
        match id {
            "back_to_game" => GuiAction::Back,
            "options" => GuiAction::OpenOptions,
            "save_and_quit" => GuiAction::Quit,
            // No GuiAction variant opens the LAN screen.
            _ => GuiAction::None,
        }
    }
}

// ---------------------------------------------------------------------
// Options / video options data model
// ---------------------------------------------------------------------

/// FOV (internal degrees) range and its file normalisation:
/// `file = (internal - 70) / 40`, so 70 -> 0.0 and 110 -> 1.0.
pub const FOV_MIN: f32 = 30.0;
pub const FOV_MAX: f32 = 110.0;
pub const FOV_DEFAULT: f32 = 70.0;

pub fn fov_file_to_internal(file: f32) -> f32 {
    (file * 40.0 + 70.0).clamp(FOV_MIN, FOV_MAX)
}

pub fn fov_internal_to_file(internal: f32) -> f32 {
    (internal.clamp(FOV_MIN, FOV_MAX) - 70.0) / 40.0
}

/// `options.txt` render distance range.
pub const MIN_RENDER_DISTANCE: u8 = 2;
pub const MAX_RENDER_DISTANCE: u8 = 32;

pub fn clamp_render_distance(value: u8) -> u8 {
    value.clamp(MIN_RENDER_DISTANCE, MAX_RENDER_DISTANCE)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphicsMode {
    Fast,
    Fancy,
}

impl GraphicsMode {
    pub fn from_raw(raw: u8) -> GraphicsMode {
        match raw {
            0 => GraphicsMode::Fast,
            _ => GraphicsMode::Fancy,
        }
    }

    pub fn raw(self) -> u8 {
        match self {
            GraphicsMode::Fast => 0,
            GraphicsMode::Fancy => 1,
        }
    }

    pub fn cycle(self) -> GraphicsMode {
        match self {
            GraphicsMode::Fast => GraphicsMode::Fancy,
            GraphicsMode::Fancy => GraphicsMode::Fast,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            GraphicsMode::Fast => lang::OPTIONS_GRAPHICS_FAST,
            GraphicsMode::Fancy => lang::OPTIONS_GRAPHICS_FANCY,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmoothLighting {
    Off,
    Minimum,
    Maximum,
}

impl SmoothLighting {
    pub const ALL: [SmoothLighting; 3] = [
        SmoothLighting::Off,
        SmoothLighting::Minimum,
        SmoothLighting::Maximum,
    ];

    pub fn from_raw(raw: u8) -> SmoothLighting {
        match raw {
            0 => SmoothLighting::Off,
            1 => SmoothLighting::Minimum,
            _ => SmoothLighting::Maximum,
        }
    }

    pub fn raw(self) -> u8 {
        self as u8
    }

    pub fn cycle(self) -> SmoothLighting {
        let i = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    pub fn label_key(self) -> &'static str {
        match self {
            SmoothLighting::Off => lang::OPTIONS_SMOOTH_LIGHTING_OFF,
            SmoothLighting::Minimum => lang::OPTIONS_SMOOTH_LIGHTING_MINIMUM,
            SmoothLighting::Maximum => lang::OPTIONS_SMOOTH_LIGHTING_MAXIMUM,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloudsMode {
    Off,
    Fast,
    Fancy,
}

impl CloudsMode {
    pub const ALL: [CloudsMode; 3] = [CloudsMode::Off, CloudsMode::Fast, CloudsMode::Fancy];

    pub fn from_raw(raw: u8) -> CloudsMode {
        match raw {
            0 => CloudsMode::Off,
            1 => CloudsMode::Fast,
            _ => CloudsMode::Fancy,
        }
    }

    pub fn raw(self) -> u8 {
        self as u8
    }

    pub fn cycle(self) -> CloudsMode {
        let i = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    pub fn label_key(self) -> &'static str {
        match self {
            CloudsMode::Off => lang::OPTIONS_CLOUDS_OFF,
            CloudsMode::Fast => lang::OPTIONS_CLOUDS_FAST,
            CloudsMode::Fancy => lang::OPTIONS_CLOUDS_FANCY,
        }
    }
}

/// Particles setting, raw values 0..=2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticlesMode {
    All,
    Decreased,
    Minimal,
}

impl ParticlesMode {
    pub const ALL: [ParticlesMode; 3] = [
        ParticlesMode::All,
        ParticlesMode::Decreased,
        ParticlesMode::Minimal,
    ];

    pub fn from_raw(raw: u8) -> ParticlesMode {
        match raw {
            0 => ParticlesMode::All,
            1 => ParticlesMode::Decreased,
            _ => ParticlesMode::Minimal,
        }
    }

    pub fn raw(self) -> u8 {
        self as u8
    }

    pub fn cycle(self) -> ParticlesMode {
        let i = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    pub fn label_key(self) -> &'static str {
        match self {
            ParticlesMode::All => lang::OPTIONS_PARTICLES_ALL,
            ParticlesMode::Decreased => lang::OPTIONS_PARTICLES_DECREASED,
            ParticlesMode::Minimal => lang::OPTIONS_PARTICLES_MINIMAL,
        }
    }
}

/// GUI scale setting, raw values 0..=3 (0 = Auto).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GuiScaleSetting {
    #[default]
    Auto,
    Small,
    Normal,
    Large,
}

impl GuiScaleSetting {
    pub const ALL: [GuiScaleSetting; 4] = [
        GuiScaleSetting::Auto,
        GuiScaleSetting::Small,
        GuiScaleSetting::Normal,
        GuiScaleSetting::Large,
    ];

    pub fn from_raw(raw: u8) -> GuiScaleSetting {
        match raw.min(3) {
            0 => GuiScaleSetting::Auto,
            1 => GuiScaleSetting::Small,
            2 => GuiScaleSetting::Normal,
            _ => GuiScaleSetting::Large,
        }
    }

    pub fn raw(self) -> u8 {
        self as u8
    }

    pub fn cycle(self) -> GuiScaleSetting {
        let i = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    pub fn label_key(self) -> &'static str {
        match self {
            GuiScaleSetting::Auto => lang::OPTIONS_GUI_SCALE_AUTO,
            GuiScaleSetting::Small => lang::OPTIONS_GUI_SCALE_SMALL,
            GuiScaleSetting::Normal => lang::OPTIONS_GUI_SCALE_NORMAL,
            GuiScaleSetting::Large => lang::OPTIONS_GUI_SCALE_LARGE,
        }
    }

    /// Effective scale for a framebuffer (see [`gui_scale`]).
    pub fn scale_for(self, framebuffer_w: u32, framebuffer_h: u32, unicode: bool) -> u32 {
        gui_scale(framebuffer_w, framebuffer_h, self.raw(), unicode)
    }
}

/// Maximum mipmap level setting (`options.txt` `mipmapLevels` 0..=4).
pub const MAX_MIPMAP_LEVELS: u8 = 4;

/// Video-related options. Defaults are the Normal-preset values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoOptions {
    pub render_distance: u8,
    pub graphics: GraphicsMode,
    pub smooth_lighting: SmoothLighting,
    pub clouds: CloudsMode,
    pub particles: ParticlesMode,
    pub mipmap_levels: u8,
    pub gui_scale: GuiScaleSetting,
}

impl Default for VideoOptions {
    fn default() -> VideoOptions {
        VideoOptions {
            render_distance: 12,
            graphics: GraphicsMode::Fancy,
            smooth_lighting: SmoothLighting::Maximum,
            clouds: CloudsMode::Fancy,
            particles: ParticlesMode::All,
            mipmap_levels: MAX_MIPMAP_LEVELS,
            gui_scale: GuiScaleSetting::Auto,
        }
    }
}

impl VideoOptions {
    pub fn set_render_distance(&mut self, value: u8) {
        self.render_distance = clamp_render_distance(value);
    }

    pub fn adjust_render_distance(&mut self, delta: i32) {
        let next = i32::from(self.render_distance) + delta;
        self.render_distance = clamp_render_distance(next.clamp(0, 255) as u8);
    }

    pub fn set_mipmap_levels(&mut self, value: u8) {
        self.mipmap_levels = value.min(MAX_MIPMAP_LEVELS);
    }

    pub fn cycle_graphics(&mut self) {
        self.graphics = self.graphics.cycle();
    }

    pub fn cycle_smooth_lighting(&mut self) {
        self.smooth_lighting = self.smooth_lighting.cycle();
    }

    pub fn cycle_clouds(&mut self) {
        self.clouds = self.clouds.cycle();
    }

    pub fn cycle_particles(&mut self) {
        self.particles = self.particles.cycle();
    }

    /// Mipmap cycle 0 -> 1 -> ... -> 4 -> 0.
    pub fn cycle_mipmap(&mut self) {
        self.mipmap_levels = if self.mipmap_levels >= MAX_MIPMAP_LEVELS {
            0
        } else {
            self.mipmap_levels + 1
        };
    }

    pub fn cycle_gui_scale(&mut self) {
        self.gui_scale = self.gui_scale.cycle();
    }

    pub fn layout(&self, width: f32, height: f32) -> Vec<GuiWidget> {
        centered_column(
            width,
            height,
            &[
                ("render_distance", lang::OPTIONS_RENDER_DISTANCE, true),
                ("graphics", lang::OPTIONS_GRAPHICS, true),
                ("smooth_lighting", lang::OPTIONS_SMOOTH_LIGHTING, true),
                ("clouds", lang::OPTIONS_CLOUDS, true),
                ("particles", lang::OPTIONS_PARTICLES, true),
                ("mipmap", lang::OPTIONS_MIPMAP, true),
                ("gui_scale", lang::OPTIONS_GUI_SCALE, true),
                ("done", lang::GUI_DONE, true),
            ],
        )
    }
}

/// Full options model: FOV plus the video options.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// Internal FOV in degrees, `FOV_MIN..=FOV_MAX`.
    pub fov_internal: f32,
    pub video: VideoOptions,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            fov_internal: FOV_DEFAULT,
            video: VideoOptions::default(),
        }
    }
}

impl Options {
    pub fn new() -> Options {
        Options::default()
    }

    pub fn set_fov_internal(&mut self, internal: f32) {
        self.fov_internal = internal.clamp(FOV_MIN, FOV_MAX);
    }

    pub fn set_fov_file(&mut self, file: f32) {
        self.fov_internal = fov_file_to_internal(file);
    }

    /// Normalised FOV as stored in `options.txt`.
    pub fn fov_file(&self) -> f32 {
        fov_internal_to_file(self.fov_internal)
    }

    pub fn layout(&self, width: f32, height: f32) -> Vec<GuiWidget> {
        centered_column(
            width,
            height,
            &[
                ("fov", lang::OPTIONS_FOV, true),
                ("render_distance", lang::OPTIONS_RENDER_DISTANCE, true),
                ("graphics", lang::OPTIONS_GRAPHICS, true),
                ("smooth_lighting", lang::OPTIONS_SMOOTH_LIGHTING, true),
                ("clouds", lang::OPTIONS_CLOUDS, true),
                ("particles", lang::OPTIONS_PARTICLES, true),
                ("mipmap", lang::OPTIONS_MIPMAP, true),
                ("gui_scale", lang::OPTIONS_GUI_SCALE, true),
                ("done", lang::GUI_DONE, true),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "expected {a} ~= {b}");
    }

    #[test]
    fn gui_scale_auto_examples() {
        assert_eq!(gui_scale(1920, 1080, 0, false), 4);
        assert_eq!(scaled_dimensions(1920, 1080, 4), (480, 270));

        assert_eq!(gui_scale(1280, 720, 0, false), 3);
        assert_eq!(scaled_dimensions(1280, 720, 3), (427, 240));

        assert_eq!(gui_scale(427, 240, 0, false), 1);
        assert_eq!(scaled_dimensions(427, 240, 1), (427, 240));
    }

    #[test]
    fn gui_scale_explicit_and_unicode_odd_increment() {
        assert_eq!(gui_scale(1920, 1080, 1, false), 1);
        assert_eq!(gui_scale(1920, 1080, 2, false), 2);
        assert_eq!(gui_scale(1920, 1080, 3, false), 3);
        // Unicode odd++: odd scales increment, even scales unchanged.
        assert_eq!(gui_scale(1280, 720, 0, true), 4);
        assert_eq!(gui_scale(1920, 1080, 1, true), 2);
        assert_eq!(gui_scale(1920, 1080, 2, true), 2);
    }

    #[test]
    fn scaled_dimensions_use_ceiling_division() {
        assert_eq!(scaled_width(1280, 3), 427);
        assert_eq!(scaled_height(721, 3), 241);
        assert_eq!(scaled_dimensions(0, 0, 4), (0, 0));
    }

    #[test]
    fn fov_conversions() {
        approx(fov_file_to_internal(0.0), 70.0);
        approx(fov_file_to_internal(0.575), 93.0);
        approx(fov_internal_to_file(70.0), 0.0);
        approx(fov_internal_to_file(93.0), 0.575);
        for file in [-1.0f32, -0.5, 0.0, 0.25, 0.575, 1.0] {
            approx(fov_internal_to_file(fov_file_to_internal(file)), file);
        }
        // Out-of-range inputs clamp to the internal range.
        approx(fov_file_to_internal(5.0), FOV_MAX);
        approx(fov_internal_to_file(1000.0), 1.0);
    }

    #[test]
    fn main_menu_layout_within_320x240() {
        let menu = MainMenu::new("splash-stub");
        let widgets = menu.layout(320.0, 240.0);
        assert_eq!(widgets.len(), 6);
        let ids: Vec<&str> = widgets.iter().map(|w| w.id).collect();
        assert_eq!(
            ids,
            [
                "singleplayer",
                "multiplayer",
                "online",
                "options",
                "quit",
                "language"
            ]
        );
        let labels: Vec<&str> = widgets.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                lang::MENU_SINGLEPLAYER,
                lang::MENU_MULTIPLAYER,
                lang::MENU_ONLINE,
                lang::MENU_OPTIONS,
                lang::MENU_QUIT,
                "",
            ]
        );
        // Vanilla origin j = 240 / 4 + 48 = 108, pitch 24; the
        // bottom row is 12 px below the pitch grid (j + 84 = 192).
        let ys: Vec<f32> = widgets.iter().map(|w| w.y).collect();
        assert_eq!(ys, [108.0, 132.0, 156.0, 192.0, 192.0, 192.0]);
        // Full rows are 200x20 at x = 320 / 2 - 100 = 60.
        for w in &widgets[..3] {
            assert_eq!(w.x, 60.0);
            assert_eq!(w.w, 200.0);
        }
        // Bottom row: 98-wide pair at x = 60 and x = 320 / 2 + 2 = 162,
        // spanning 60..260 (200 wide, centred), gap of 4 between them.
        assert_eq!(widgets[3].x, 60.0);
        assert_eq!(widgets[3].w, 98.0);
        assert_eq!(widgets[4].x, 162.0);
        assert_eq!(widgets[4].w, 98.0);
        assert_eq!(widgets[4].x - (widgets[3].x + widgets[3].w), 4.0);
        // Language button: 20x20 icon at x = 320 / 2 - 124 = 36.
        assert_eq!(widgets[5].x, 36.0);
        assert_eq!(widgets[5].w, 20.0);
        for w in &widgets {
            assert_eq!(w.h, 20.0);
            assert!(w.enabled);
            assert!(w.x >= 0.0 && w.y >= 0.0, "negative origin: {w:?}");
            assert!(w.x + w.w <= 320.0, "overflows width: {w:?}");
            assert!(w.y + w.h <= 240.0, "overflows height: {w:?}");
            // Labels are lang keys, not display text (the language
            // button's label is empty: it draws an icon).
            assert!(
                w.label.contains('.') || w.label.is_empty(),
                "label is not a key: {w:?}"
            );
        }
        assert_eq!(menu.splash_text, "splash-stub");
    }

    #[test]
    fn main_menu_layout_854x480() {
        let widgets = MainMenu::default().layout(854.0, 480.0);
        assert_eq!(widgets.len(), 6);
        // Vanilla origin j = 480 / 4 + 48 = 168, pitch 24; the
        // bottom row is at j + 84 = 252.
        let ys: Vec<f32> = widgets.iter().map(|w| w.y).collect();
        assert_eq!(ys, [168.0, 192.0, 216.0, 252.0, 252.0, 252.0]);
        // Full rows are 200x20 at x = 854 / 2 - 100 = 327.
        for w in &widgets[..3] {
            assert_eq!(w.x, 327.0);
            assert_eq!(w.w, 200.0);
            assert_eq!(w.h, 20.0);
        }
        // Bottom row: 98-wide pair at x = 327 and x = 854 / 2 + 2 = 429,
        // spanning 327..527 (200 wide, centred on 427), gap of 4.
        assert_eq!(widgets[3].x, 327.0);
        assert_eq!(widgets[3].w, 98.0);
        assert_eq!(widgets[3].h, 20.0);
        assert_eq!(widgets[4].x, 429.0);
        assert_eq!(widgets[4].w, 98.0);
        assert_eq!(widgets[4].x + widgets[4].w, 527.0);
        assert_eq!(widgets[4].x - (widgets[3].x + widgets[3].w), 4.0);
        // Language button at x = 854 / 2 - 124 = 303.
        assert_eq!(widgets[5].x, 303.0);
        assert_eq!(widgets[5].w, 20.0);
        for w in &widgets {
            assert!(w.enabled);
            assert!(w.x + w.w <= 854.0, "overflows width: {w:?}");
            assert!(w.y + w.h <= 480.0, "overflows height: {w:?}");
        }
    }

    #[test]
    fn main_menu_actions() {
        let menu = MainMenu::default();
        assert_eq!(menu.activate("singleplayer"), GuiAction::OpenSingleplayer);
        assert_eq!(menu.activate("multiplayer"), GuiAction::OpenMultiplayer);
        assert_eq!(menu.activate("online"), GuiAction::OpenRealms);
        assert_eq!(menu.activate("language"), GuiAction::OpenLanguage);
        assert_eq!(menu.activate("options"), GuiAction::OpenOptions);
        assert_eq!(menu.activate("quit"), GuiAction::Quit);
        assert_eq!(menu.activate("bogus"), GuiAction::None);
    }

    #[test]
    fn gamemode_cycle_order() {
        let mut world = CreateWorld::default();
        assert_eq!(world.gamemode, GameMode::Survival);
        world.cycle_gamemode();
        assert_eq!(world.gamemode, GameMode::Creative);
        world.cycle_gamemode();
        assert_eq!(world.gamemode, GameMode::Adventure);
        world.cycle_gamemode();
        assert_eq!(world.gamemode, GameMode::Hardcore);
        world.cycle_gamemode();
        assert_eq!(world.gamemode, GameMode::Survival);
        // Backwards cycle wraps the same order.
        assert_eq!(GameMode::Survival.prev(), GameMode::Hardcore);
    }

    #[test]
    fn world_type_cycle_order() {
        let mut world = CreateWorld::default();
        for expected in [
            WorldType::Flat,
            WorldType::LargeBiomes,
            WorldType::Amplified,
            WorldType::Customized,
            WorldType::Default,
        ] {
            world.cycle_world_type();
            assert_eq!(world.world_type, expected);
        }
    }

    #[test]
    fn create_world_hardcore_and_action() {
        let mut world = CreateWorld::default();
        world.set_world_name("  My World  ");
        world.set_seed_text("   ");
        assert_eq!(world.seed_value(), None);
        world.allow_cheats = true;
        world.set_gamemode(GameMode::Hardcore);
        assert!(!world.allow_cheats);
        world.toggle_allow_cheats();
        assert!(!world.allow_cheats);

        world.set_seed_text(" 42 ");
        assert_eq!(
            world.create_action(),
            GuiAction::CreateWorld {
                seed: Some("42".to_owned()),
                gamemode: GameMode::Hardcore,
                world_name: "My World".to_owned(),
            }
        );
    }

    #[test]
    fn select_world_from_texts_and_selection() {
        let mut screen = SelectWorld::from_texts(&["alpha", "beta"]);
        assert_eq!(screen.entries.len(), 2);
        assert_eq!(screen.activate("select"), GuiAction::None);
        screen.select(1);
        assert_eq!(
            screen.activate("select"),
            GuiAction::SelectWorld {
                name: "beta".to_owned()
            }
        );
        assert_eq!(screen.activate("cancel"), GuiAction::Back);
    }

    #[test]
    fn select_world_layout_button_rows() {
        let mut screen = SelectWorld::from_texts(&["alpha"]);
        let widgets = screen.layout(320.0, 240.0);
        let buttons: Vec<&GuiWidget> = widgets.iter().filter(|w| w.id != "world_entry").collect();
        let ids: Vec<&str> = buttons.iter().map(|w| w.id).collect();
        assert_eq!(ids, ["select", "create", "delete", "rename", "cancel"]);
        // Rows at height-76, height-52, height-28; pairs are 98 wide
        // with a 4 px gap (60..158 and 162..260 at width 320).
        assert_eq!(buttons[0].y, 240.0 - 76.0);
        assert_eq!(buttons[0].w, 200.0);
        assert_eq!(
            (buttons[1].x, buttons[1].y, buttons[1].w),
            (60.0, 188.0, 98.0)
        );
        assert_eq!(
            (buttons[2].x, buttons[2].y, buttons[2].w),
            (162.0, 188.0, 98.0)
        );
        assert_eq!((buttons[3].x, buttons[3].y), (60.0, 212.0));
        assert_eq!((buttons[4].x, buttons[4].y), (162.0, 212.0));
        // Nothing selected: Play/Delete/Rename disabled, Create/Cancel live.
        let enabled: Vec<bool> = buttons.iter().map(|w| w.enabled).collect();
        assert_eq!(enabled, [false, true, false, false, true]);
        screen.select(0);
        let widgets = screen.layout(320.0, 240.0);
        assert!(widgets
            .iter()
            .filter(|w| w.id != "world_entry")
            .all(|w| w.enabled));
        assert_eq!(screen.activate("rename"), GuiAction::None);
        assert_eq!(screen.activate("delete"), GuiAction::None);
    }

    #[test]
    fn multiplayer_direct_connect_and_add_server() {
        let mut screen = Multiplayer::from_texts(&["example.invalid"]);
        screen.open_direct_connect();
        assert_eq!(screen.activate("connect"), GuiAction::None);
        screen.set_address_text("  mc.example.invalid:25565  ");
        assert_eq!(
            screen.activate("connect"),
            GuiAction::JoinServer {
                address: "mc.example.invalid:25565".to_owned()
            }
        );

        screen.open_add_server();
        assert!(!screen.commit_add_server());
        screen.set_add_address_text("play.example.invalid");
        assert!(screen.commit_add_server());
        assert_eq!(screen.mode, MultiplayerMode::List);
        assert_eq!(screen.servers.len(), 2);
        assert_eq!(screen.servers[1].address, "play.example.invalid");
        assert_eq!(screen.servers[1].name, "play.example.invalid");
    }

    #[test]
    fn pause_menu_layout_bounds() {
        let widgets = PauseMenu::new().layout(320.0, 240.0);
        assert_eq!(widgets.len(), 4);
        for w in &widgets {
            assert!(w.x + w.w <= 320.0 && w.y + w.h <= 240.0, "{w:?}");
        }
        assert_eq!(PauseMenu::new().activate("back_to_game"), GuiAction::Back);
        assert_eq!(PauseMenu::new().activate("save_and_quit"), GuiAction::Quit);
    }

    #[test]
    fn video_options_clamps_and_cycles() {
        let mut video = VideoOptions::default();
        video.set_render_distance(1);
        assert_eq!(video.render_distance, MIN_RENDER_DISTANCE);
        video.set_render_distance(99);
        assert_eq!(video.render_distance, MAX_RENDER_DISTANCE);
        video.adjust_render_distance(-100);
        assert_eq!(video.render_distance, MIN_RENDER_DISTANCE);

        video.set_mipmap_levels(99);
        assert_eq!(video.mipmap_levels, MAX_MIPMAP_LEVELS);
        video.cycle_mipmap();
        assert_eq!(video.mipmap_levels, 0);

        assert_eq!(video.gui_scale, GuiScaleSetting::Auto);
        video.cycle_gui_scale();
        assert_eq!(video.gui_scale, GuiScaleSetting::Small);
        video.cycle_gui_scale();
        assert_eq!(video.gui_scale, GuiScaleSetting::Normal);
        video.cycle_gui_scale();
        assert_eq!(video.gui_scale, GuiScaleSetting::Large);
        video.cycle_gui_scale();
        assert_eq!(video.gui_scale, GuiScaleSetting::Auto);

        video.cycle_graphics();
        assert_eq!(video.graphics, GraphicsMode::Fast);
        video.cycle_particles();
        assert_eq!(video.particles, ParticlesMode::Decreased);
        assert_eq!(ParticlesMode::from_raw(2), ParticlesMode::Minimal);
        assert_eq!(ParticlesMode::Minimal.raw(), 2);
    }

    #[test]
    fn options_fov_state_and_layout_bounds() {
        let mut options = Options::default();
        approx(options.fov_internal, 70.0);
        approx(options.fov_file(), 0.0);
        options.set_fov_file(0.575);
        approx(options.fov_internal, 93.0);
        options.set_fov_internal(1000.0);
        approx(options.fov_internal, FOV_MAX);

        let widgets = options.layout(320.0, 240.0);
        assert_eq!(widgets[0].id, "fov");
        for w in &widgets {
            assert!(w.x + w.w <= 320.0 && w.y + w.h <= 240.0, "{w:?}");
            assert!(w.label.contains('.'), "label is not a key: {w:?}");
        }
    }
}
