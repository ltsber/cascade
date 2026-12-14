# Home Screen (Main Menu) — Exact Specification for Minecraft Java 1.8.9

Status: **specification only (Wave 1 Agent P4). No code changed, nothing committed.**
Goal: recreate the 1.8.9 main menu (“home screen”) pixel/layout-for-pixel/layout
in this repo, using only the user’s own legally obtained assets, loaded at runtime.

Every claim below is tagged with its evidence class:

| Tag | Meaning |
|---|---|
| `VERIFIED-IN-TREE` | Listed / grepped / PNG-header-read by the author in `local-assets/vanilla-1.8.9/` for this spec. Reproduce with the commands in §8. |
| `KNOWN-VANILLA · conf HIGH/MED/LOW` | Behaviour of `GuiMainMenu`/`GuiButton`/`FontRenderer` in vanilla 1.8.9 from the well-known decompiled source behaviour, **not** present as code in the asset tree. MED/LOW items must be confirmed by the screenshot-diff in §7 before being treated as exact. |
| `NOT FOUND IN TREE` | Searched for in the prepared tree and absent. Do not invent a substitute location. |
| `REPO-CURRENT` | State of this Rust repo as inspected for this spec (file paths given). |

Nothing in this document embeds image data. It contains only file names,
paths, dimensions, sizes, and short UI strings (menu labels) needed to
reimplement the screen.

---

## 1. Provenance and legal model

`VERIFIED-IN-TREE` — the prepared tree root is `local-assets/vanilla-1.8.9/`:

```
1.8.json                 asset-index object list (734 logical objects)
MANIFEST.txt             provenance record (see below)
assets/minecraft/…       merged jar + index objects
```

`MANIFEST.txt` (head, paraphrased paths): “Minecraft 1.8.9 local asset copy
(USER OWNED INSTALL, local-only, do not redistribute)”; source is the user’s
ElyPrismLauncher `minecraft-1.8.9-client.jar` (1.8.9 client jar,
SHA-256 `14f0d96d…9595d298` recorded in the manifest) plus the 1.8 asset
index (`1.8.json`, 734 logical objects, 0 missing, 5,134,145 extracted bytes).
Counts recorded in the manifest: `jar:textures=1058`, `jar:lang=1`,
`index:lang=74`, `jar:texts=3`, `index:icons/…` etc.

Legal/runtime rules for the implementation (see also §9):

1. Assets are **loaded at runtime from the user’s own install / prepared
   tree only**. This repo must never copy, bundle, or redistribute Mojang
   asset files. `/local-assets/` and `assets/` are git-ignored
   (`REPO-CURRENT`: `.gitignore` lines 2, 7–10 — “NEVER commit Mojang
   assets…”, `/local-assets/`).
2. `mc189-assets` (`crates/mc189-assets/src/lib.rs`, `REPO-CURRENT`) already
   encodes this model: it detects a Flatpak/native/custom user install and
   copies into a local git-ignored destination; it never bundles Mojang
   assets and never executes Java/Mojang code (`prepare_assets`,
   `PrepareOptions { dest, dry_run, verify_hashes }`).
3. This spec therefore names paths/dimensions/strings only. An implementer
   must not copy PNG bytes from `local-assets/` into the repo, tests, or
   fixtures. Differential tests may *read* the prepared tree at runtime
   (the existing ignored test in `crates/mc189-gui/src/font.rs`:
   `MC189_FONT_ASSETS_DIR=<prepared>/assets/minecraft cargo test -- --ignored`
   is the established pattern).

---

## 2. Panorama background

### 2.1 Files (`VERIFIED-IN-TREE`)

Directory: `assets/minecraft/textures/gui/title/background/`

| File | PNG size (IHDR) | File size |
|---|---|---|
| `panorama_0.png` | 256 × 256 | 64,706 B |
| `panorama_1.png` | 256 × 256 | 67,021 B |
| `panorama_2.png` | 256 × 256 | 49,292 B |
| `panorama_3.png` | 256 × 256 | 71,279 B |
| `panorama_4.png` | 256 × 256 | 2,514 B |
| `panorama_5.png` | 256 × 256 | 52,916 B |

- `.mcmeta` beside the panorama faces: **NOT FOUND IN TREE**
  (`ls …/title/background/` returns exactly the six PNGs; no
  `panorama_*.png.mcmeta` anywhere under `title/`). The only `.mcmeta`
  files in the whole prepared tree are unrelated (`pack.mcmeta`,
  animated blocks/items such as `lava_flow`, `water_flow`, `portal`,
  `compass`, `clock`, misc overlays). So: no animation metadata, no
  per-face blur metadata — each face is a static 256×256 texture.
- Content identification (author pixel-sampled the tree, 16×16 downscale
  mean): `panorama_4` mean ≈ `(142,162,254)` with all four corners
  ≈ sky blue `(141–144,162–164,255)` and the smallest file (2.5 KB) →
  this is the **near-solid sky face**. `panorama_5` mean ≈ `(76,91,61)`,
  centre `(105,127,51)` → **ground face**. `panorama_0…3` are the four
  side faces (means ≈ `(103–123,119–134,125–179)`, sky at top rows
  `(142,162,255)`, terrain at bottom rows). Face assignment of 0–3 to
  cardinal directions is `KNOWN-VANILLA` only (see §2.2); the asset files
  themselves carry no direction metadata.

### 2.2 Vanilla rendering behaviour

`KNOWN-VANILLA · conf HIGH` for the overall method, MED for exact angles:

- 1.8.9 does **not blur** the panorama. There is no blur shader/pass in
  1.8.9’s `GuiMainMenu` (background blurring was added to the title
  screen in much later versions). The menu background is the live
  rotating cube plus the darkening gradients of §5.4. (`RESEARCH.md` /
  `WORLDGEN.md` in this repo contain **no** panorama/title specification —
  checked: the only “splash/title” grep hits in `RESEARCH.md` are potion
  splashes and audio; `WORLDGEN.md` is terrain-only. Hence this section
  rests on known vanilla behaviour + §7 verification, not on repo docs.)
- The six faces are drawn as the six sides of a cube centred on the
  camera, viewed from inside. Vanilla draws each face as a single quad
  in the `z = +100` (in its internal units; equivalently any uniform
  cube radius) plane after rotating the model matrix per face:
  - face 0 (`panorama_0`): no rotation;
  - face 1 (`panorama_1`): rotate about Z by `+90°`;
  - face 2 (`panorama_2`): rotate about Z by `−90°`;
  - face 3 (`panorama_3`): rotate about Z by `180°`;
  - face 4 (`panorama_4`, sky): rotate about X by `+90°`;
  - face 5 (`panorama_5`, ground): rotate about X by `−90°`.
  (Rotation *signs* are MEDIUM confidence as written here — the sign
  convention flips with the outer flip below; §7’s fixed-angle diff
  against a reference screenshot is the arbiter. The *pairing*
  sky↔`_4` / ground↔`_5` under X-rotations is HIGH, per §2.1 content.)
- Per-face vertex shading (`KNOWN-VANILLA · MED`): the bottom two
  vertices of each quad are coloured `(64,64,64,255)` and the top two
  `(255,255,255,255)`, producing a vertical dark-to-light gradient on
  every face. Texture coordinates run `(0,0)` bottom-left →
  `(1,1)` top-right with the usual GL flip (v=1 is the image top row).
- Slow horizontal rotation (`KNOWN-VANILLA · MED-HIGH`): the whole cube
  is yaw-rotated by `−360° × ((milliTime mod 120000) / 120000)` about Y —
  i.e. one revolution per **120 s**, driven by wall-clock milliseconds,
  not by ticks or frames. Direction (sign) is MEDIUM; rate/period HIGH.
  An outer flip (`rotate(180°, X)`) is applied before the yaw so the
  cube is viewed from inside with correct handedness.
- Filtering (`KNOWN-VANILLA · MED`): panorama textures are sampled
  **linear** (vanilla sets `GL_LINEAR` for mag/min on these textures),
  unlike the nearest-neighbour GUI atlas. This matters: at most window
  sizes the 256×256 faces are magnified and linear filtering is visibly
  smoother. The repo’s glow backend uploads its single atlas with
  `NEAREST` magnification (`REPO-CURRENT`, §6.2) — panorama faces must
  not reuse that sampler setting blindly.
- Perspective (`KNOWN-VANILLA · MED`): the panorama is drawn with a
  wide perspective projection (≈120° FOV, near 0.05, far 10 in vanilla
  units with a unit cube) rather than the GUI orthographic projection.
  For this repo the exact FOV/cube-radius pair only matters as the
  *angular* coverage ratio; §6.2 gives the equivalent formulation and
  §7 verifies it numerically.

---

## 3. Logo and splash

### 3.1 Logo texture (`VERIFIED-IN-TREE`)

`assets/minecraft/textures/gui/title/minecraft.png` — **256 × 256**, 5,987 B.
Alpha content is not a single clean strip: the author’s pixel scan found
three stacked art bands (alpha ink bounding boxes, y from image top):

| Band | y range | ink x range | notes |
|---|---|---|---|
| 1 | 0–43 | 0–154 | stone-fill lettering, bright rows y1–32, dark extrusion rows to y43 |
| 2 | 45–88 | 0–118 | second lettering variant, bright rows y46–77 |
| 3 | 94–141 | 0–198 | upright “MINECRAFT”-width lettering (bright y96–117) plus a smaller sub-line at y124–135, x≈41–156 (six ≈15 px glyph groups; text not identified — do not guess it into the spec) |
| — | 142–255 | transparent | |

Full-image alpha bbox: `(0,0,199,142)`; transparent pixels are the
single most common value `(0,0,0,0)`. The neighbouring
`assets/minecraft/textures/gui/title/mojang.png` (256×256, 8,448 B,
alpha bbox full-frame) is the separate Mojang splash-screen logo —
**not** part of the home screen; listed here only to prevent confusion.

### 3.2 Logo draw (two halves) — `KNOWN-VANILLA · MED` + tree anomaly

Vanilla `GuiMainMenu.drawScreen` draws the logo as **two textured rects**
(the reason this texture is drawn in two calls at all is historical:
the left call takes the first 99 px, the right call overlaps/skips a
middle slice so the splash can overlap the seam):

```
k = scaledWidth/2 − 137
bind TITLE (minecraft.png), colour (1,1,1,1)
drawTexturedModalRect(k,     30,   0, 0,  99, 20)     // left half
drawTexturedModalRect(k+99,  30, 156, 0, 157, 20)     // right half (KNOWN-VANILLA · MED)
```

Confidence: the `w/2−137`, `y=30`, `99×20` left half and the `+99`
destination offset are MEDIUM-HIGH (this snippet is stable across
1.7–1.12 decompilations). The right-half source `(156, 157)` is MEDIUM.

⚠️ **Tree anomaly the implementer must resolve (§7 P0):** the two-half
calls above sample only the top 20 px strip of the texture. In *this*
tree’s file the top strip (y0–19) is the top slice of band 1’s
32 px-tall lettering (bright rows continue to y32), and a complete
upright logo appears in band 3 (y94–141). Blindly shipping the
`99×20` snippet against this file may therefore produce a
mid-letter-clipped logo. Hypotheses to test by screenshot-diff, in
order: (a) the snippet as-is (vanilla 1.8.9 may indeed draw the
clipped/extruded strip and the “logo” on screen is exactly that);
(b) full-band draw of band 1 or band 3 as a single 256-wide rect;
(c) two-half draw using band-3 source rows. **Do not pick by taste;
pick by diff.** Everything else in this spec (x-centring arithmetic
adapted to the chosen width, y=30, splash overlap) is independent of
that choice. Mark the chosen rect set in code/tests with the diff
evidence.

### 3.3 Splash text (`VERIFIED-IN-TREE` — location corrected)

The prompt’s candidate locations are **wrong for this tree**:

- `assets/minecraft/textures/gui/title/splashes/*.txt` — **NOT FOUND IN TREE**
  (no `splashes/` directory under `title/`; `title/` contains only
  `background/`, `minecraft.png`, `mojang.png`).
- `splash.*` keys in `assets/minecraft/lang/en_US.lang` — **NOT FOUND IN TREE**
  (`grep -c "^splash\."` = 0; the only “splash” hit in `en_US.lang` is
  `potion.prefix.grenade=Splash`, line 1323).

Actual source (`VERIFIED-IN-TREE`):

```
assets/minecraft/texts/splashes.txt   7,353 B, CRLF, no trailing newline
  359 lines by splitlines() (358 by wc -l), 0 empty lines, 358 unique lines
  first: "As seen on TV!" / "Awesome!" / "100% pure!"
  last:  "GNU Terry Pratchett"
```

(`assets/minecraft/texts/` contains exactly `credits.txt`, `end.txt`,
`splashes.txt`.) Vanilla loads this file line-by-line at startup and
picks one line uniformly at random for `splashText`
(`KNOWN-VANILLA · HIGH`); date-triggered override splashes exist in
vanilla code but are **NOT FOUND IN TREE** as data — treat them as
optional/MEDIUM and do not gate the home screen on them.

Splash rendering (`KNOWN-VANILLA · MED-HIGH`, stable 1.7–1.12):

```
pushMatrix
translate(scaledWidth/2 + 90, 70)          // absolute Y (see §5.2 note)
rotate(−20°, about Z)
f = 1.8 − cos(((milliTime mod 1000)/1000)·π)·0.1     // pulse 1.7..1.8, 1 s period
f = f · 100 /stringWidth(splashText)       // fit to ≈100 px nominal width
scale(f, f, f)
drawStringWithShadow(splashText, −stringWidth/2, −4, 0xFFFF00)  // yellow
popMatrix
```

Colour `16776960` decimal = `0xFFFF00`. The text is **shadowed**,
centred on the translate point, tilted −20°, and continuously pulsing.
`REPO-CURRENT`: `crates/mc189-gui/src/screens.rs` already models this
correctly at the data level — `MainMenu { splash_text: String }`,
`MainMenu::new(splash_text)`, and the module doc note “except splash
text” labels are not lang keys. There is **no loader** for
`splashes.txt` in the repo yet (see §6.1) — implement one that reads
the prepared tree’s `assets/minecraft/texts/splashes.txt` at runtime,
or accepts an injected string (tests must inject a fixed splash, §7).

---

## 4. Buttons and widgets texture

### 4.1 Texture (`VERIFIED-IN-TREE`)

`assets/minecraft/textures/gui/widgets.png` — **256 × 256**, 20,666 B.
The button face strip is 200 px wide; measured interior brightness
(author scan, x=10..190 mean): y46–65 ≈ 39 (dark), y66–85 ≈ 100
(mid grey), y86–105 ≈ 135 (pale, bluish highlight at its top row,
e.g. pixel `(100,87)=(190,199,255)`). Row spans are exactly 20 px and
x199 is the black edge, x200 transparent — i.e. three full 200×20
button variants stacked at y = 46, 66, 86.

Variant mapping: `RESEARCH.md` Agent22 (§472–487, “centers measured
locally”) states **disabled y46 / normal y66 / hover y86**
(`VERIFIED-IN-REPO-DOC`, consistent with the measured brightness
progression above). Note this contradicts the author’s initial
from-memory guess (normal46/hover66/disabled86) — **trust the repo’s
local measurement + §7 diff**, not memory. Recorded here as
`KNOWN-VANILLA via RESEARCH.md:476 · conf MEDIUM-HIGH`, P0-verify by
hover screenshot.

### 4.2 `GuiButton` drawing rules (`KNOWN-VANILLA · HIGH` unless noted)

-bind `widgets.png`; pick the row by state:
  `disabled → y46`, `enabled+hovered → y86`, `enabled normal → y66`
  (see §4.1 caveat).
- Draw in **two halves** so arbitrary widths sample correctly:
  left `drawTexturedModalRect(x, y, 0, rowY, w/2, 20)`,
  right `drawTexturedModalRect(x+w/2, y, 200−w/2, rowY, w/2, 20)`.
  For the standard 200-wide button this is `(0,row,100,20)` +
  `(100,row,100,20)`; for the 98-wide bottom-row buttons (§5.3) it is
  `(0,row,49,20)` + `(151,row,49,20)`. (`RESEARCH.md` Agent22 lists
  “button >200 split” as an open differential item §11 — the >200
  case is NOT needed for the home screen, whose widest button is 200.)
- Standard size **200 × 20** scaled px (`REPO-CURRENT`: `screens.rs`
  `BUTTON_W=200.0`, `BUTTON_H=20.0` — agrees).
- Label text (`KNOWN-VANILLA · MED-HIGH`): centred horizontally
  (`x + w/2 − stringWidth/2`), vertically at `y + (20−8)/2 = y+6`,
  drawn **with shadow** (offset +1,+1, colour `(c & 0xFCFCFC) >> 2` —
  this darkening formula is also in `RESEARCH.md` Agent22, measured).
  Colours: normal `0xE0E0E0` (14737632), hovered `0xFFFFA0`
  (16777120), disabled `0xA0A0A0` (10526880).
- Interaction (`RESEARCH.md` Agent22, measured): **click fires on
  mouse-down**, not release. Hover = pointer inside the rect
  (scaled coordinates; mouse conversion `floor(raw·scaled/fb)`, §5.1).
  Buttons do not drag, do not repeat, and a press outside → release
  inside does nothing. This rules out egui’s default release-click
  semantics for same-to-same behaviour (§6.3).

### 4.3 Other widgets on the home screen

None. The 1.8.9 home screen has no text fields, sliders, checkboxes,
scroll lists, or icon buttons (the language button lives in Options).
`widgets.png`’s other regions (sliders, checkboxes, etc. elsewhere in
the 256×256 sheet) are **NOT** used by the home screen — do not draw
them.

---

## 5. Layout metrics and exact strings

### 5.1 Coordinate system (`VERIFIED-IN-REPO-DOC` + `REPO-CURRENT`)

All layout below is in **scaled (GUI) coordinates**: framebuffer size
divided by the GUI scale factor (ceiling division), exactly as
`crates/mc189-gui/src/screens.rs` implements
(`scaled_width/height/dimensions`, `gui_scale`: Auto = largest scale
keeping scaled size ≥ 320×240; explicit setting = literal; the
module’s unicode odd→even increment is flagged `[M] verify` in-code).
`RESEARCH.md` Agent22 independently records the same auto-scale rule
and `mouse = floor(raw·scaled/fb)`. Scaled examples from the repo’s
own tests: 1920×1080 auto→scale 4→480×270; 1280×720 auto→scale 3→
427×240. All Y positions below are from the **top** of the scaled
screen unless stated.

### 5.2 Logo and splash placement

| Element | Placement (scaled px) | Evidence |
|---|---|---|
| Logo left x | `W/2 − 137` (integer division) | KNOWN-VANILLA · MED (§3.2) |
| Logo dest y | `30` | KNOWN-VANILLA · MED |
| Logo halves | left `(0,0,99,20)` at `k`; right at `k+99` (§3.2 anomaly) | KNOWN-VANILLA · MED |
| Splash anchor | `(W/2 + 90, 70)`, rotate −20°, pulse scale (§3.3), yellow `0xFFFF00`, shadowed, centred at anchor, baseline −4 | KNOWN-VANILLA · MED-HIGH |

Note: some later versions anchor splash Y relative to the button
column (`H/4+48` region) instead of absolute 70. In 1.8.9 the
absolute `70` is MEDIUM-HIGH; §7 diff at two different window heights
(240 and 270 scaled) discriminates immediately (absolute → splash
stays at 70; relative → splash moves). Flagged P0.

### 5.3 Menu entries — exact order, keys, strings

Layout (`KNOWN-VANILLA · MED-HIGH`): button column top
`j = H/4 + 48`; row pitch **24** (20 px button + 4 px gap); full-width
rows are `200×20` at `x = W/2 − 100`; the last row is two 98-wide
buttons with a 4 px gap (`x = W/2 − 100` and `x = W/2 + 2`):

| # | id | y (scaled) | x | size | lang key | en_US string (`VERIFIED-IN-TREE`) |
|---|---|---|---|---|---|---|
| 1 | `singleplayer` | `j` | `W/2−100` | 200×20 | `menu.singleplayer` | `Singleplayer` (en_US.lang:27) |
| 2 | `multiplayer` | `j+24` | `W/2−100` | 200×20 | `menu.multiplayer` | `Multiplayer` (en_US.lang:28) |
| 3 | `online`/Realms | `j+48` | `W/2−100` | 200×20 | `menu.online` | `Minecraft Realms` (en_US.lang:29) |
| 4 | `options` | `j+72` | `W/2−100` | 98×20 | `menu.options` | `Options...` (en_US.lang:30) |
| 5 | `quit` | `j+72` | `W/2+2` | 98×20 | `menu.quit` | `Quit Game` (en_US.lang:31) |

All strings verified by grep in
`assets/minecraft/lang/en_US.lang` (`VERIFIED-IN-TREE`, lines 27–31;
keys are stored as `key=value` with no trailing ellipsis beyond the
literal `...` in `Options...`). At the minimum scaled size 320×240:
`j = 240/4+48 = 108`; rows at y = 108, 132, 156, 180; last row ends
at y=200, leaving the bottom 40 px clear for the version/copyright
line (§5.5) — consistent with reference screenshots.

Related keys that exist in the file but are **not** home-screen rows
(do not add buttons for them): `menu.returnToMenu=Save and Quit to
Title` (en_US.lang:32 — pause menu, singleplayer only, **n/a here**),
`menu.disconnect=Disconnect` (:33, pause), `menu.returnToGame`,
`menu.game`, `menu.shareToLan`, `menu.playdemo=Play Demo World`
(:247) / `menu.resetdemo=Reset Demo World` (:248). Demo variant:
in demo mode vanilla replaces rows 1–2 area with demo buttons
(`KNOWN-VANILLA · MED`); the strings exist in-tree, the conditional
layout does not need to be implemented for the normal (non-demo)
home screen but must not break if `menu.playdemo` is ever wired.

⚠️ `REPO-CURRENT` discrepancy — the existing Rust model does **not**
match vanilla: `crates/mc189-gui/src/screens.rs`
`MainMenu::layout` currently emits **four** full-width centred
buttons (singleplayer, multiplayer, options, quit) via
`centered_column` (vertically centred, pitch 24, no Realms row, no
98-wide bottom row, `lang` module has no `MENU_ONLINE` const).
Same-to-same requires: add `lang::MENU_ONLINE = "menu.online"`,
emit five widgets per the table above anchored at `j=H/4+48` (not
vertically centred), add a `GuiAction` for Realms (today’s enum has
`OpenSingleplayer/OpenMultiplayer/OpenOptions/Quit` only — Realms
needs its own variant or an explicit `None`-with-id convention;
prefer a new variant, spec only). Existing tests asserting 4 widgets
(`main_menu_layout_within_320x240`) will need updating by whoever
implements this; that is expected, not a regression.

### 5.4 Panorama darkening gradients

So the background is **not** panorama-only (`KNOWN-VANILLA · MED-HIGH`):
after drawing the cube and before the logo, vanilla draws two
vertical gradient rects over the full width:

```
drawGradientRect(0, H−50, W, H,   0x81000000, 0x00FFFFFF)  // bottom 50 px: 50% black → transparent
drawGradientRect(0, 0,    W, H/2, 0x81000000, 0x00000000)  // top half:     50% black → transparent
```

(ARGB literals as remembered: `-2130706433 = 0x81000000`,
`16777215 = 0x00FFFFFF`, `0 = 0x00000000`.) Effect: top edge and
bottom 50 px are darkened ≈50% fading inward; the middle band is
undarkened. There is **no blur** and no other overlay. Verify the
50 px / H/2 extents and the 0x81 alpha by diff (§7); if the literals
differ, the diff will show a uniform brightness ratio in those bands.

### 5.5 Version and copyright lines

`NOT FOUND IN TREE` as data: neither string exists in `en_US.lang`
(grep for `Minecraft 1.8.9` / `Copyright Mojang` / `Do not distribute`
in the lang file: no hits) — they are **hard-coded literals** in
vanilla `GuiMainMenu` (`KNOWN-VANILLA · HIGH`):

```
drawStringWithShadow("Minecraft 1.8.9", 2, H−10, 0xFFFFFF)
drawStringWithShadow("Copyright Mojang AB. Do not distribute!",
                     W − stringWidth(that) − 2, H−10, 0xFFFFFF)
```

- Bottom-left, x=2, baseline row `H−10` (8 px font → occupies
  `H−10 … H−2`); bottom-right right-aligned, right margin 2 px.
  Colour white (`−1`), shadowed (+1,+1 darkened).
- **No Forge line** in a vanilla install. (Forge, if present, appends
  its own line under the version string at runtime; this repo is
  vanilla-only for the home screen — do not add a Forge line, and do
  not add any “Cascade” branding to these corners.)
- The window title is a separate concern (the game binary sets its
  own); do not confuse it with the in-screen version string.

### 5.6 Font metrics needed for centring/shadow

`REPO-CURRENT` + `VERIFIED-IN-REPO-DOC`: `crates/mc189-gui/src/font.rs`
loads the prepared tree’s `textures/font/ascii.png` (128×128,
256 glyphs in 8×8 cells; advance = inkWidth+1, space special-cased
to 4; spot checks `i`=2, `l`=3, `t`=4, `f`=5, `I`=4) and
`font/glyph_sizes.bin` (exactly 65,536 B, high nibble first ink
column / low nibble last ink column per 16 px unicode cell);
`string_width`, `layout` (pen-relative `GlyphQuad`s, bold flag),
`§`-code styles (colour clears style flags; bold adds +1 advance and
double-draws +1 px). `Font::load` accepts the prepared domain root
(`…/assets/minecraft`) and probes parent layouts. Home-screen text
is all ASCII, shadowed, 8 px tall in scaled units; button labels
therefore use the ascii page only, but the splash/version/copyright
centring must use `string_width` (not char count).

---

## 6. Implementation plan (mapping to this repo)

### 6.1 `mc189-gui` — screen model

Files: `crates/mc189-gui/src/screens.rs` (model) + `src/font.rs`
(text). `REPO-CURRENT` facts that shape the work:

- `screens.rs` exists on disk with `MainMenu`, `GuiWidget`,
  `GuiAction`, `lang` keys, GUI-scale helpers, and tests — **but**
  `crates/mc189-gui/src/lib.rs` currently declares only `pub mod font`
  (screens is not wired into the crate; grep for `mod screens` finds
  no declarer). First implementation step: wire `pub mod screens;`
  (and re-exports) — without it nothing below compiles. The crate is
  currently a standalone TEMP workspace (`crates/mc189-gui/Cargo.toml`
  `[workspace]` table, “remove when integrating”) — do not disturb
  other crates’ isolation assumptions beyond this wiring.
- Change `MainMenu::layout` to the §5.3 five-widget `j=H/4+48`
  geometry; add `MENU_ONLINE`; add a Realms action. Keep the
  render-agnostic contract: `layout()` returns scaled-coord
  `GuiWidget`s `{id,label(key),x,y,w,h,enabled}`; the renderer
  resolves keys via the runtime lang file and draws widgets.png
  faces (§4.2) — no display strings in `screens.rs` (existing rule).
- Add a splash loader (runtime): read
  `<prepared>/assets/minecraft/texts/splashes.txt`, split lines,
  pick one (injectable RNG/choice for tests). `MainMenu::new(splash)`
  already accepts the string — keep that seam for deterministic tests.
- Add lang-file loading (runtime): parse
  `assets/minecraft/lang/en_US.lang` `key=value` lines into a map;
  missing key → display the key itself (vanilla fallback behaviour
  `KNOWN-VANILLA · MED`; never hard-code the English strings from
  §5.3 into the model — they are quoted here only as verification).

### 6.2 `mc189-render` — panorama cube + GUI quads (glow backend)

Files: `crates/mc189-render/src/lib.rs` (frozen `Renderer` trait) +
`src/glow_renderer.rs` (only glow-aware module; `GlowRenderer::new_from_eframe`
takes `cc.gl`). `REPO-CURRENT` constraints:

- One shader programme: `atlas × vertexColour × lightmap`, uniforms
  for fog + alpha-test; `RenderLayer::Gui` exists (depth test off,
  blend SRC_ALPHA/ONE_MINUS_SRC_ALPHA, alpha-test 0). Atlas upload
  flips vertically (trait contract: first row = top; GL v=1 = top)
  and sets magnification `NEAREST`, min `LINEAR_MIPMAP_LINEAR`.
  Lightmap defaults to full-bright `Lightmap16::generate(1,1)`.
- Panorama plan: build **six separate face textures** (or one
  6-face atlas with per-face UVs) uploaded with `LINEAR`
  magnification/minification (§2.2), disable fog for the home screen
  (`fog_end = INFINITY` per `Environment` docs; set
  `fog_start/fog_end` accordingly) and use light `[15,15]` vertices
  so the lightmap multiply is identity-white (vanilla face shading
  §2.2 is already baked as vertex colours 64→255; do not double-apply
  lightmap darkening). Draw order per frame: panorama (depth on is
  irrelevant inside the cube; culling is disabled by the backend —
  keep it disabled, faces are viewed from inside), then gradient
  rects (§5.4), logo, splash, buttons, corner strings.
  - Camera: use the existing `Camera { pos:[0,0,0], yaw: rotation(t),
    pitch:0, fov }` with `fov` chosen for the angular coverage of
    §2.2 (start from 120°, verify §7); `rotation(t) =
    −360°·((t_ms mod 120000)/120000)` with `t_ms` injectable.
    Cube geometry: unit cube centred at origin, faces per §2.2
    rotations, quad corners `(±1,±1,+1)` pre-rotation, UVs
    `(0,0)` bottom-left … `(1,1)` top-right, vertex colours bottom
    `(64,64,64,255)` top `(255,255,255,255)`. Because the backend
    flips rows on upload, authors must pass pixels top-row-first
    (same contract as `AtlasImage`) and set top vertices to v=1.
  - The frozen trait has no “upload arbitrary texture” call beyond
    `set_atlas(&AtlasImage)`/`set_lightmap`. Options (implementer’s
    choice, spec does not change the trait): (a) stitch the six
    faces + logo + widgets + font pages into one `AtlasImage` and
    draw sub-rects (simplest, keeps trait; but panorama needs LINEAR
    while buttons/font need NEAREST — a single texture can only have
    one mag filter in the current backend, so (a) forces a compromise
    that will fail §7 on panorama edges); (b) extend the glow backend
    (not the trait) with extra texture slots + sampler control,
    mirroring the existing out-of-band `set_atlas_index` precedent.
    Recommend (b) if same-to-same is required; document whichever is
    chosen. **Do not** silently accept NEAREST panorama.
- GUI text plan: rasterise `font::GlyphQuad`s (§5.6) as textured
  quads from `ascii.png` (and lazily-loaded unicode pages) with
  NEAREST sampling, shadow pass at (+1,+1) with
  `(c & 0xFCFCFC)>>2`, bold double-draw at +1 px x. Splash needs a
  rotated/scaled text pass (§3.3): emit quads in splash-local space
  and transform by the translate/rotate/scale matrix (§6.3).

### 6.3 `mc189-game` — app shell, input, click handling

Files: `crates/mc189-game/src/main.rs` + `src/play.rs`.
`REPO-CURRENT`: `main.rs` launches `play::run(seed)` directly into
the playable slice (“No args: launch the playable window”);
`play.rs` `PlayApp::update` polls egui input, draws the world via
`GlowRenderer` (`begin_frame`→`draw_chunk`→`present`), then paints
egui HUD boxes on top. There is **no menu state today**.

Plan (additive, do not fork the play path):

1. Introduce an app-state enum at the `PlayApp` level (or a thin
   wrapper app in `main.rs`): `Home(MainMenu)` → on
   `OpenSingleplayer` transition to the existing play state;
   `OpenMultiplayer/OpenOptions/Realms` → the corresponding existing
   screen models in `mc189-gui::screens` (`Multiplayer`, `Options`
   exist there); `Quit` → clean exit (`ctx.send_viewport_cmd(Close)`
   / `ViewportCommand::Close` in eframe 0.29 — verify API at
   implementation time). Pause menu (`menu.returnToMenu`) is a
   different screen; home-screen Quit must not save anything.
2. Frame order on the home screen: `renderer.resize(fb)`;
   `begin_frame(panorama cam, no-fog env)`; draw panorama mesh;
   gradient rects; logo halves (§3.2 chosen rects); splash (§3.3);
   buttons (§4.2 faces + centred shadowed labels, hover/disabled
   rows); version/copyright (§5.5); `present()`. egui must draw
   **nothing** on this screen (no egui widgets — they cannot match
   vanilla pixels; egui is input + windowing only here).
3. Input (custom hit-test, not egui buttons):
   - Convert pointer points: `scaled = floor(raw_points · ppp ·
     scaled/fb)` (equivalently `floor(raw·scaled/fb)` per
     `RESEARCH.md` Agent22) using `screens::scaled_dimensions`.
   - Hover: pointer (scaled) inside a widget rect → hover row +
     hover text colour (§4.2).
   - **Click on mouse-down** (`RESEARCH.md` Agent22): on
     `pointer.button_pressed(Primary)` (egui press event, *not*
     `clicked()` which fires on release), if a widget is hovered and
     enabled, call `MainMenu::activate(id)` once. Ignore releases,
     drags, and middle/right buttons on the home screen.
   - `ctx.request_repaint()` every frame (already the pattern in
     `play.rs`) — panorama rotation and splash pulse are wall-clock
     driven (§2.2/§3.3), so no tick coupling.
4. Clock injection: home-screen rendering must take `now_ms` as a
   parameter (default: real `Instant`/system millis) so §7 can freeze
   panorama angle and splash pulse. Do not read the clock deep
   inside geometry builders.

### 6.4 Asset loading (runtime paths)

All paths relative to the prepared domain root
`<prepared>/assets/minecraft/` (the `Font::load` convention):

| Asset | Path under domain root |
|---|---|
| Panorama faces | `textures/gui/title/background/panorama_{0..5}.png` |
| Logo | `textures/gui/title/minecraft.png` |
| Widgets | `textures/gui/widgets.png` |
| Font | `textures/font/ascii.png`, `font/glyph_sizes.bin`, `textures/font/unicode_page_%02x.png` |
| Lang | `lang/en_US.lang` |
| Splashes | `texts/splashes.txt` |

Missing-asset behaviour: fail loudly with the path in the error
(existing `FontError` style) — **never** substitute a generated
placeholder logo/button/panorama into the home screen.

---

## 7. Acceptance checklist (screenshot-diff without running the original here)

Method (describe; the implementer with a licensed 1.8.9 install runs it):

1. **Reference capture (user’s original 1.8.9, local-only):** launch
   vanilla 1.8.9 at fixed framebuffer sizes matching scaled sizes
   320×240 (GUI scale 1, framebuffer 320×240) and 854×480-ish
   (scale 2), windowed, no resource packs, default options. Capture
   PNG screenshots for: (a) idle menu, (b) each button hovered,
   (c) splash visible. Record capture wall-time modulo 120 s (for
   panorama angle) per shot. These reference PNGs stay **local-only**
   (same legal status as the assets; never commit them).
2. **Deterministic subject capture:** run this repo’s home screen
   with injected `now_ms` set to the reference angle, injected fixed
   splash string, same framebuffer/scale. Capture the framebuffer
   (glow readback or OS screenshot — implementer’s choice).
3. **Diff:** per-region pixel comparison (panorama centre,
   gradients top/bottom bands, logo bbox, each button rect +
   hover variants, splash bbox, corner strings). Report % differing
   pixels and max channel delta per region; iterate until the
   checklist below passes. Panorama/gradient regions tolerate only
   filtering-level differences (≤1–2/255 per channel); text/button
   regions should be near-exact at scale 1.

Checklist (all must pass before calling the home screen “same-to-same”):

- [ ] Panorama: six faces in correct rotational slots (§2.2);
      sky face up, ground down; 120 s rotation direction/rate match
      at two timestamps 30 s apart; LINEAR edge smoothness matches;
      no blur anywhere.
- [ ] Gradients: top-half and bottom-50 px darkening extents/alpha
      match (§5.4) within tolerance in both bands.
- [ ] Logo: two-half draw rects chosen by diff evidence (§3.2 P0
      resolved and recorded); position `W/2−137, 30`; logo does not
      clip mid-letter unless the reference does too.
- [ ] Splash: yellow `0xFFFF00`, −20° tilt, centred at
      `(W/2+90, 70)` (or the diff-proven anchor, §5.2), pulse
      amplitude/period match at two phases 500 ms apart; string
      sourced from `texts/splashes.txt` (injectable in tests).
- [ ] Buttons: five rows per §5.3 (incl. Realms + 98-wide
      Options/Quit row); 200×20 / 98×20 faces from correct
      `widgets.png` rows (§4.1 P0 resolved by hover diff);
      split-half sampling for 98-wide buttons; labels centred,
      shadowed, correct colours per state; hover follows pointer.
- [ ] Interaction: click fires on mouse-**down** (press inside →
      action; press outside, release inside → nothing); each row
      routes to the correct next screen / exit; disabled state
      (if ever shown) is inert.
- [ ] Text: version bottom-left `Minecraft 1.8.9` at `(2, H−10)`,
      copyright bottom-right right-aligned margin 2, both white
      shadowed; no Forge/Cascade lines; font advances match
      `font.rs` spot checks (`i=2,l=3,t=4,f=5,I=4,space=4`).
- [ ] Scaling: pixel-correct at scaled 320×240 and at a larger
      auto-scale size (e.g. 480×270); mouse mapping matches
      `floor(raw·scaled/fb)` at window edges.
- [ ] Legal: no asset bytes in repo/diff fixtures committed;
      home screen fails loudly (path-named error) when the prepared
      tree is absent; builds/runs with the tree present.

---

## 8. Verification commands used for this spec (reproduce)

```bash
ls -R local-assets/vanilla-1.8.9/assets/minecraft/textures/gui/title
python3 -c 'import struct; …'   # PNG IHDR size read for every file in §2.1/§3.1/§4.1
grep "^menu\." local-assets/vanilla-1.8.9/assets/minecraft/lang/en_US.lang
grep -c "^splash\." local-assets/vanilla-1.8.9/assets/minecraft/lang/en_US.lang   # → 0
wc -l local-assets/vanilla-1.8.9/assets/minecraft/texts/splashes.txt              # → 358
grep -in "panorama\|GuiMainMenu\|splash" RESEARCH.md WORLDGEN.md                  # → no home-screen spec
```

`NOT FOUND IN TREE` summary (explicit): panorama `.mcmeta` files;
`textures/gui/title/splashes/` directory; `splash.*` lang keys;
version/copyright strings in `en_US.lang`; any panorama/logo layout
code or docs in `RESEARCH.md`/`WORLDGEN.md`. Everything tagged
`KNOWN-VANILLA` above is absent from the asset tree by definition
(it is program behaviour, not data) and is fenced behind §7.

## 9. Legal note

Assets are loaded at runtime from the user’s local, legally obtained
1.8.9 install (prepared tree under `local-assets/`, git-ignored)
only. This specification contains file names, paths, dimensions,
and short UI strings — no copied image data, no embedded textures,
no reference screenshots. Reference screenshots for §7, if captured,
remain local-only on the user’s machine and must not be committed
or redistributed, exactly like the assets themselves.
