//! Vanilla 1.8.9 blockstate + block-model loader and quad builder.
//!
//! Loads the runtime assets tree (`assets/minecraft/blockstates/*.json`
//! and `assets/minecraft/models/block/*.json`), resolves the model
//! `parent` chain and texture variables, then bakes model elements
//! into world-ready quads for the mesher (integration point).
//!
//! # Parser approach (decision)
//!
//! `mc189-render` has no `serde`/`serde_json` dependency and adding one
//! churns the workspace lockfile for a read-only subset. This module
//! therefore carries a small hand-rolled recursive-descent JSON parser
//! (`objects/arrays/strings/numbers/bools/null`, string escapes incl.
//! `\uXXXX` surrogate pairs, depth-capped at 100) used only here.
//! ~150 lines, fully tested below; object key lookup is last-wins
//! (matching serde_json). Swap-in point if a real serde dep ever lands:
//! replace `Json`/`Parser` only — all typed accessors stay.
//!
//! # Verified 1.8.9 tree inventory (local-assets/vanilla-1.8.9)
//!
//! * 340 blockstate files, **all** in `{"variants": {...}}` shape;
//!   **zero** contain `"multipart"` (multipart arrived in 1.9). If a
//!   future/modded file has it, parsing records
//!   [`BlockStateDef::multipart_unsupported`] and variant selection
//!   fails with [`ModelError::Unsupported`] instead of guessing.
//! * 9 blockstates use variant *arrays* (bedrock, dirt, grass, …):
//!   equal-weight random-pick lists. All refs are retained;
//!   selection returns the first (weight ignored in v1).
//! * 1080 block models; 828 inherit `elements` from `parent`, the
//!   rest define them. All parents are `block/<stem>` form.
//! * Faces carry `uv`, `texture`, optional `cullface`, `tintindex`
//!   (always 0 in vanilla 1.8.9) and in-face `rotation` (301 faces).
//!   Elements carry optional `rotation` (axis x/y/z, angle a multiple
//!   of 22.5 in ±45°, `rescale`) and `shade` (absent ⇒ true).
//! * 6 faces (all of `cube.json`) omit `uv` ⇒ auto-UV (see
//!   [`auto_uv_rect`]). `pane_ns.json` carries a stray `"cull": false`
//!   face key in vanilla itself; unknown face keys are ignored, so it
//!   does **not** become a cullface (vanilla ignores it too).
//! * `display` transforms are parsed as generic JSON and ignored:
//!   this loader builds block-in-world shapes only (item/hand
//!   transforms can be layered later from the same raw files).
//!
//! # Rotation conventions (vanilla)
//!
//! Model space is 0..16 per block, x east / y up / z south.
//! Vanilla rotations are *clockwise viewed from the positive axis
//! tip* (equivalently right-hand-rule by −θ in MC coordinates).
//! Anchor case: blockstate `y=90` turns the east-facing stairs model
//! to face south, i.e. Ry(90°) maps +x → +z. Whole-model (variant)
//! rotations apply **x first, then y, then z** about the block
//! centre (8,8,8) — verified against the stairs `half=top` variants
//! (`x=180, y=90` must yield upside-down south-facing stairs).
//! Element rotations apply about their `origin`, then `rescale`
//! scales the two non-axis components by `1/(|sinθ|+|cosθ|)`. The
//! rescale factor direction is *medium confidence* from the available
//! knowledge; it is pinned by test: the 45° `cross` planes
//! (tallgrass etc.) land exactly on block corners only with the
//! divide form. `uvlock` remapping and in-face `rotation` are also
//! medium confidence (documented at their code); geometry, cull and
//! texture-variable resolution are high confidence.
//!
//! # Face geometry conventions
//!
//! Corner windings reproduce `mesher::CUBE_FACES` exactly (CCW seen
//! from outside; triangles `(0,1,2) (0,2,3)`), generalised to each
//! element box, so a full-cube element emits mesher-identical quad
//! orderings. Per-corner `(fu, fv)` (texture rect fractions, `fv`=0
//! at the rect's top/v1 edge) are `[(0,1),(1,1),(1,0),(0,0)]` for
//! every face under those windings; side faces are upright and
//! unmirrored viewed from outside, up-face texture-top points north,
//! down-face texture-top points south.
//!
//! # API for the mesher integration
//!
//! ```ignore
//! // Load once from the minecraft assets dir (…/assets/minecraft)
//! // or any prepared root containing assets/minecraft:
//! let set = BlockModelSet::load(&mc_dir)?;
//! let set = BlockModelSet::load_from_prepared(&prepared_root)?;
//!
//! // Variant selection (registry maps BlockId+meta -> props):
//! let r: &VariantRef = set.variant_for_props("oak_stairs", &props)?;
//! let r: &VariantRef = set.variant_for_key("oak_stairs",
//!     "facing=south,half=top,shape=straight")?;   // order-insensitive
//! let r: &VariantRef = set.variant_for_meta("stone", 0)?; // meta= / single-variant fallback
//! let refs: &[VariantRef] = set.variant_refs_for_key("dirt", "normal")?; // all weighted refs
//!
//! // Bake quads for one placed block (unit-block space 0..1):
//! let quads: Vec<BuiltQuad> = set.build_quads("oak_stairs",
//!     "facing=south,half=top,shape=straight")?;
//! // …or from an already-resolved model + rotation:
//! let model: &ResolvedModel = set.model("block/oak_stairs").unwrap();
//! let rot = ModelRotation::from_variant(r);
//! let quads = block_models::build_quads(model, &rot);
//!
//! // Per quad, the mesher needs: positions (+ block offset), uvs
//! // (ready for mesher's sprite_uv(atlas, &q.texture, u, v)),
//! // face_dir (geometric, Option), cull_dir (declared cullface
//! // after variant rotation, Option=None means never cull),
//! // tintindex (Option; Some(0) = biome tint hook), shade,
//! // ambient_occlusion, normal, uv_rect, ao_sample_offsets().
//! // Direct Mesh (tests / fallback): white colour, light [0,15]:
//! let mesh = block_models::quads_to_mesh(&quads, &atlas, [x, y, z]);
//! let mesh = block_models::build_block_mesh(model, &rot, &atlas, [0.0; 3]);
//! ```
//!
//! Colour, directional shading, biome tint application and light
//! sampling stay with the mesher: [`BuiltQuad`] carries geometry +
//! `tintindex` + `shade` only.

use crate::atlas::AtlasIndex;
use crate::mesher::FaceDir;
use crate::{Mesh, Vertex};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Loader / parser failures. Payloads are plain strings so the error
/// is `Clone + PartialEq` and printable in diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    /// Filesystem failure; `path` is the file/dir involved.
    Io { path: String, message: String },
    /// JSON syntax error with 1-based line/column of the offset.
    Json {
        context: String,
        line: usize,
        col: usize,
        message: String,
    },
    /// A required JSON field is absent.
    MissingField { context: String, field: String },
    /// A field has the wrong type/shape/value.
    InvalidValue { context: String, message: String },
    /// Recognised but unsupported (e.g. `multipart` blockstates).
    Unsupported { context: String, message: String },
    /// `kind` is "blockstate", "model", "variant" or "directory".
    NotFound { kind: String, name: String },
    /// Model parent chain loops.
    ParentCycle { chain: String },
    /// Texture variable chain (`#a -> #b -> #a`) loops.
    TextureCycle { model: String, var: String },
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModelError::Io { path, message } => write!(f, "io error at {path}: {message}"),
            ModelError::Json {
                context,
                line,
                col,
                message,
            } => write!(f, "json error in {context} at {line}:{col}: {message}"),
            ModelError::MissingField { context, field } => {
                write!(f, "missing field '{field}' in {context}")
            }
            ModelError::InvalidValue { context, message } => {
                write!(f, "invalid value in {context}: {message}")
            }
            ModelError::Unsupported { context, message } => {
                write!(f, "unsupported in {context}: {message}")
            }
            ModelError::NotFound { kind, name } => write!(f, "{kind} not found: {name}"),
            ModelError::ParentCycle { chain } => write!(f, "model parent cycle: {chain}"),
            ModelError::TextureCycle { model, var } => {
                write!(f, "texture variable cycle at #{var} in model {model}")
            }
        }
    }
}
impl std::error::Error for ModelError {}

/// One file that failed to load, collected by [`BlockModelSet::load`]
/// so a single bad file never sinks the whole tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelLoadError {
    pub file: String,
    pub error: ModelError,
}

impl fmt::Display for ModelLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.file, self.error)
    }
}

fn invalid(context: &str, message: impl Into<String>) -> ModelError {
    ModelError::InvalidValue {
        context: context.to_string(),
        message: message.into(),
    }
}

// ---------------------------------------------------------------------------
// Minimal JSON parser (private; see module docs for rationale)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct JsonError {
    message: String,
    line: usize,
    col: usize,
}

impl Json {
    fn type_name(&self) -> &'static str {
        match self {
            Json::Null => "null",
            Json::Bool(_) => "bool",
            Json::Num(_) => "number",
            Json::Str(_) => "string",
            Json::Arr(_) => "array",
            Json::Obj(_) => "object",
        }
    }

    /// Object member lookup; last duplicate wins (serde_json semantics).
    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(members) => members.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Num(n) => Some(*n),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }

    fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(a) => Some(a),
            _ => None,
        }
    }

    fn as_obj(&self) -> Option<&[(String, Json)]> {
        match self {
            Json::Obj(o) => Some(o),
            _ => None,
        }
    }
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

const MAX_JSON_DEPTH: usize = 100;

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn error(&self, message: &str) -> JsonError {
        let upto = &self.text[..self.pos.min(self.text.len())];
        let line = upto.matches('\n').count() + 1;
        let col = upto.rsplit('\n').next().map_or(0, str::len) + 1;
        JsonError {
            message: message.to_string(),
            line,
            col,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn parse_document(&mut self) -> Result<Json, JsonError> {
        self.skip_ws();
        let value = self.parse_value(0)?;
        self.skip_ws();
        if self.pos != self.bytes.len() {
            return Err(self.error("trailing characters after JSON value"));
        }
        Ok(value)
    }

    fn parse_value(&mut self, depth: usize) -> Result<Json, JsonError> {
        if depth > MAX_JSON_DEPTH {
            return Err(self.error("JSON nesting too deep"));
        }
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(depth),
            Some(b'[') => self.parse_array(depth),
            Some(b'"') => Ok(Json::Str(self.parse_string()?)),
            Some(b't') => self.parse_literal("true", Json::Bool(true)),
            Some(b'f') => self.parse_literal("false", Json::Bool(false)),
            Some(b'n') => self.parse_literal("null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(_) => Err(self.error("unexpected character")),
            None => Err(self.error("unexpected end of input")),
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<Json, JsonError> {
        self.pos += 1; // '{'
        let mut members = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Obj(members));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(self.error("expected string object key"));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(self.error("expected ':' after object key"));
            }
            self.pos += 1;
            let value = self.parse_value(depth + 1)?;
            members.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Obj(members));
                }
                _ => return Err(self.error("expected ',' or '}' in object")),
            }
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<Json, JsonError> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Arr(items));
        }
        loop {
            items.push(self.parse_value(depth + 1)?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Arr(items));
                }
                _ => return Err(self.error("expected ',' or ']' in array")),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, JsonError> {
        // Caller guarantees peek() == '"'.
        self.pos += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let Some(b) = self.peek() else {
                return Err(self.error("unterminated string"));
            };
            match b {
                b'"' => {
                    self.pos += 1;
                    break;
                }
                b'\\' => {
                    self.pos += 1;
                    let Some(esc) = self.peek() else {
                        return Err(self.error("unterminated escape"));
                    };
                    self.pos += 1;
                    match esc {
                        b'"' => out.push(b'"'),
                        b'\\' => out.push(b'\\'),
                        b'/' => out.push(b'/'),
                        b'b' => out.push(0x08),
                        b'f' => out.push(0x0C),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            let ch = self.parse_unicode_escape()?;
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                        _ => return Err(self.error("invalid string escape")),
                    }
                }
                0x00..=0x1F => return Err(self.error("unescaped control character in string")),
                _ => {
                    out.push(b);
                    self.pos += 1;
                }
            }
        }
        String::from_utf8(out).map_err(|_| self.error("invalid UTF-8 in string"))
    }

    fn parse_hex4(&mut self) -> Result<u16, JsonError> {
        let mut value: u16 = 0;
        for _ in 0..4 {
            let Some(b) = self.peek() else {
                return Err(self.error("truncated \\u escape"));
            };
            let digit = (b as char)
                .to_digit(16)
                .ok_or_else(|| self.error("bad \\u escape"))?;
            value = value * 16 + digit as u16;
            self.pos += 1;
        }
        Ok(value)
    }

    fn parse_unicode_escape(&mut self) -> Result<char, JsonError> {
        let first = self.parse_hex4()?;
        if (0xD800..0xDC00).contains(&first) {
            // High surrogate: a "\uDC00".."\uDFFF" must follow.
            if self.peek() == Some(b'\\') && self.bytes.get(self.pos + 1) == Some(&b'u') {
                self.pos += 2;
                let second = self.parse_hex4()?;
                if !(0xDC00..0xE000).contains(&second) {
                    return Err(self.error("invalid low surrogate in \\u escape"));
                }
                let cp = 0x10000 + (((first as u32 - 0xD800) << 10) | (second as u32 - 0xDC00));
                return char::from_u32(cp).ok_or_else(|| self.error("invalid \\u code point"));
            }
            return Err(self.error("unpaired high surrogate in \\u escape"));
        }
        if (0xDC00..0xE000).contains(&first) {
            return Err(self.error("unpaired low surrogate in \\u escape"));
        }
        char::from_u32(first as u32).ok_or_else(|| self.error("invalid \\u code point"))
    }

    fn parse_number(&mut self) -> Result<Json, JsonError> {
        let start = self.pos;
        while matches!(
            self.peek(),
            Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
        ) {
            self.pos += 1;
        }
        let token = &self.text[start..self.pos];
        token
            .parse::<f64>()
            .map(Json::Num)
            .map_err(|_| self.error("invalid number"))
    }

    fn parse_literal(&mut self, lit: &str, value: Json) -> Result<Json, JsonError> {
        if self.text[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(value)
        } else {
            Err(self.error("invalid literal"))
        }
    }
}

fn parse_json(text: &str, context: &str) -> Result<Json, ModelError> {
    Parser::new(text)
        .parse_document()
        .map_err(|e| ModelError::Json {
            context: context.to_string(),
            line: e.line,
            col: e.col,
            message: e.message,
        })
}

// Typed accessors over Json, with loader-context errors.

fn req_obj<'a>(v: &'a Json, ctx: &str) -> Result<&'a [(String, Json)], ModelError> {
    v.as_obj()
        .ok_or_else(|| invalid(ctx, format!("expected object, got {}", v.type_name())))
}

fn req_str<'a>(v: &'a Json, ctx: &str, field: &str) -> Result<&'a str, ModelError> {
    v.as_str()
        .ok_or_else(|| invalid(ctx, format!("field '{field}' must be a string")))
}

fn field_bool(obj: &Json, ctx: &str, field: &str, default: bool) -> Result<bool, ModelError> {
    match obj.get(field) {
        None => Ok(default),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| invalid(ctx, format!("field '{field}' must be a bool"))),
    }
}

fn field_f64(obj: &Json, ctx: &str, field: &str, default: f64) -> Result<f64, ModelError> {
    match obj.get(field) {
        None => Ok(default),
        Some(v) => v
            .as_f64()
            .ok_or_else(|| invalid(ctx, format!("field '{field}' must be a number"))),
    }
}

fn vec3(v: &Json, ctx: &str, field: &str) -> Result<[f32; 3], ModelError> {
    let arr = v.as_arr().ok_or_else(|| {
        invalid(
            ctx,
            format!("field '{field}' must be an array of 3 numbers"),
        )
    })?;
    if arr.len() != 3 {
        return Err(invalid(
            ctx,
            format!("field '{field}' must have 3 components, got {}", arr.len()),
        ));
    }
    let mut out = [0f32; 3];
    for (i, c) in arr.iter().enumerate() {
        out[i] = c
            .as_f64()
            .ok_or_else(|| invalid(ctx, format!("field '{field}' component must be a number")))?
            as f32;
    }
    Ok(out)
}

fn vec4(v: &Json, ctx: &str, field: &str) -> Result<[f32; 4], ModelError> {
    let arr = v.as_arr().ok_or_else(|| {
        invalid(
            ctx,
            format!("field '{field}' must be an array of 4 numbers"),
        )
    })?;
    if arr.len() != 4 {
        return Err(invalid(
            ctx,
            format!("field '{field}' must have 4 components, got {}", arr.len()),
        ));
    }
    let mut out = [0f32; 4];
    for (i, c) in arr.iter().enumerate() {
        out[i] = c
            .as_f64()
            .ok_or_else(|| invalid(ctx, format!("field '{field}' component must be a number")))?
            as f32;
    }
    Ok(out)
}

fn face_dir_from_name(name: &str, ctx: &str) -> Result<FaceDir, ModelError> {
    match name {
        "down" => Ok(FaceDir::Down),
        "up" => Ok(FaceDir::Up),
        "north" => Ok(FaceDir::North),
        "south" => Ok(FaceDir::South),
        "west" => Ok(FaceDir::West),
        "east" => Ok(FaceDir::East),
        _ => Err(invalid(ctx, format!("unknown face direction '{name}'"))),
    }
}

// ---------------------------------------------------------------------------
// Typed model / blockstate data
// ---------------------------------------------------------------------------

/// Element rotation axis (`"x" | "y" | "z"` in JSON).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub fn index(self) -> usize {
        match self {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        }
    }
}

/// One element `rotation` block. `angle_deg` is snapped to the
/// vanilla 22.5° grid at parse time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ElementRotation {
    /// Pivot in 0..16 model space.
    pub origin: [f32; 3],
    pub axis: Axis,
    pub angle_deg: f32,
    pub rescale: bool,
}

/// One element face as authored (pre-inheritance textures are raw).
#[derive(Debug, Clone, PartialEq)]
pub struct FaceDef {
    /// Authored `[u1, v1, u2, v2]` in 0..16 texture space, if present.
    pub uv: Option<[f32; 4]>,
    /// Authored texture id: `"#var"` or a sprite path. Interned on
    /// load: equal ids across faces share one allocation.
    pub texture: Arc<str>,
    /// Declared `cullface`; `None` = face is never culled (vanilla).
    pub cullface: Option<FaceDir>,
    /// `tintindex` if present (vanilla 1.8.9 only ever uses 0).
    pub tintindex: Option<i32>,
    /// In-face UV rotation, snapped to 0/90/180/270 (0 = absent).
    pub uv_rotation_deg: f32,
}

/// One model `elements[]` box (0..16 model space).
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub rotation: Option<ElementRotation>,
    /// JSON `shade` (default true). False = mesher skips directional
    /// shading for this element's quads (torches, plants, fire…).
    pub shade: bool,
    /// Faces in authored order.
    pub faces: Vec<(FaceDir, FaceDef)>,
}

impl Element {
    pub fn face(&self, dir: FaceDir) -> Option<&FaceDef> {
        self.faces.iter().find(|(d, _)| *d == dir).map(|(_, f)| f)
    }
}

/// A model file as parsed, before parent merging.
#[derive(Debug, Clone, PartialEq)]
pub struct RawModel {
    /// File stem (e.g. `"oak_stairs"`).
    pub name: String,
    /// Authored `parent` string, if any.
    pub parent: Option<String>,
    /// Raw texture variables (values may themselves be `"#var"`).
    pub textures: BTreeMap<String, String>,
    /// Authored elements; `None` = inherit from parent.
    pub elements: Option<Vec<Element>>,
    /// Authored `ambientocclusion`; `None` = inherit.
    pub ambient_occlusion: Option<bool>,
}

/// A model with the parent chain fully merged. `textures` are the
/// merged *raw* variables (child wins per key); resolve a face
/// texture with [`ResolvedModel::sprite_for_texture`].
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedModel {
    /// File stem.
    pub name: String,
    pub textures: BTreeMap<String, String>,
    /// Element list shared by content across models on load:
    /// models inheriting identical elements (directly or via a
    /// parent) hold the same allocation.
    pub elements: Arc<[Element]>,
    /// Model-level `ambientocclusion` (default true). Baked quads
    /// copy this onto [`BuiltQuad::ambient_occlusion`].
    pub ambient_occlusion: bool,
}

impl ResolvedModel {
    /// Resolve an authored face texture (`"#layer"` or a path) to an
    /// atlas sprite name (`"blocks/<name>"` mesher convention).
    /// Unresolvable variables and cycles yield `"missingno"`, the
    /// atlas fallback sprite — never an error mid-bake.
    pub fn sprite_for_texture(&self, raw: &str) -> String {
        let mut seen: HashSet<String> = HashSet::new();
        let mut cur = raw;
        while let Some(var) = cur.strip_prefix('#') {
            if !seen.insert(var.to_string()) {
                return "missingno".to_string();
            }
            match self.textures.get(var) {
                Some(next) => cur = next,
                None => return "missingno".to_string(),
            }
        }
        sprite_name_for(cur)
    }

    /// All texture variables resolved to sprite names (cycles and
    /// dangling variables map to `"missingno"`).
    pub fn resolved_textures(&self) -> BTreeMap<String, String> {
        self.textures
            .keys()
            .map(|var| (var.clone(), self.sprite_for_texture(&format!("#{var}"))))
            .collect()
    }
}

/// Normalise a texture id to atlas sprite naming: paths containing
/// `/` are kept (`"blocks/stone"`), bare names gain the `blocks/`
/// prefix (defensive; vanilla 1.8.9 block models always carry `/`).
fn sprite_name_for(value: &str) -> String {
    if value.contains('/') {
        value.to_string()
    } else {
        format!("blocks/{value}")
    }
}

/// Canonical map key for a model reference: the file stem. Accepts
/// `"oak_stairs"`, `"block/oak_stairs"` and namespaced forms.
fn model_key(name: &str) -> String {
    name.rsplit('/').next().unwrap_or(name).to_string()
}

/// One blockstate variant reference (`{"model": …, "x": …, …}`).
#[derive(Debug, Clone, PartialEq)]
pub struct VariantRef {
    /// Authored `model` string (stem or `block/…`).
    pub model: String,
    pub x_deg: f32,
    pub y_deg: f32,
    pub z_deg: f32,
    pub uvlock: bool,
    /// Authored `weight` (default 1). Ignored by selection in v1.
    pub weight: u32,
}

/// One `variants` entry: the authored key plus its parsed property
/// set and reference list (usually one; arrays keep all).
#[derive(Debug, Clone, PartialEq)]
pub struct VariantEntry {
    /// Authored key, verbatim (e.g. `"facing=south,half=top,…"`).
    pub key: String,
    /// Property set parsed from `key` (`""` ⇒ empty map).
    pub props: BTreeMap<String, String>,
    pub refs: Vec<VariantRef>,
}

/// A parsed blockstate file.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockStateDef {
    /// File stem (e.g. `"oak_stairs"`).
    pub name: String,
    pub variants: Vec<VariantEntry>,
    /// True when the file has a top-level `"multipart"` key. 1.8.9
    /// vanilla has none (verified over all 340 files); such states
    /// fail selection with [`ModelError::Unsupported`].
    pub multipart_unsupported: bool,
}

impl BlockStateDef {
    /// First reference of the entry whose authored key matches
    /// exactly, else whose property set equals the parsed key's.
    pub fn variant_for_key(&self, key: &str) -> Result<&VariantRef, ModelError> {
        self.matching_entry_key(key)
            .and_then(|e| e.refs.first())
            .ok_or_else(|| self.not_found(key))
    }

    /// All references for a key (weighted-array variants).
    pub fn variant_refs_for_key(&self, key: &str) -> Result<&[VariantRef], ModelError> {
        self.matching_entry_key(key)
            .map(|e| e.refs.as_slice())
            .ok_or_else(|| self.not_found(key))
    }

    /// First reference whose entry property set *equals* `props`.
    pub fn variant_for_props(
        &self,
        props: &BTreeMap<String, String>,
    ) -> Result<&VariantRef, ModelError> {
        self.variants
            .iter()
            .find(|e| &e.props == props)
            .and_then(|e| e.refs.first())
            .ok_or_else(|| self.not_found(&props_to_key(props)))
    }

    fn matching_entry_key(&self, key: &str) -> Option<&VariantEntry> {
        if let Some(e) = self.variants.iter().find(|e| e.key == key) {
            return Some(e);
        }
        let wanted = parse_variant_key(key).ok()?;
        self.variants.iter().find(|e| e.props == wanted)
    }

    fn not_found(&self, key: &str) -> ModelError {
        if self.multipart_unsupported && self.variants.is_empty() {
            ModelError::Unsupported {
                context: format!("blockstate {}", self.name),
                message: "multipart blockstates are unsupported (absent in vanilla 1.8.9)"
                    .to_string(),
            }
        } else {
            ModelError::NotFound {
                kind: "variant".to_string(),
                name: format!("{}:{}", self.name, key),
            }
        }
    }
}

fn props_to_key(props: &BTreeMap<String, String>) -> String {
    props
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// Parse a variant key (`"a=1,b=2"`, `""`, `"inventory"`) into its
/// property map. A bare token without `=` becomes `{token: ""}`…
/// no: such keys (e.g. `"normal"`, `"inventory"`) carry no
/// properties, so they parse to the empty map and match by the
/// authored-key fast path / empty-props entry.
fn parse_variant_key(key: &str) -> Result<BTreeMap<String, String>, ModelError> {
    let mut props = BTreeMap::new();
    for part in key.split(',') {
        let part = part.trim();
        if part.is_empty() || !part.contains('=') {
            continue;
        }
        let (k, v) = part.split_once('=').unwrap();
        props.insert(k.trim().to_string(), v.trim().to_string());
    }
    Ok(props)
}

// ---------------------------------------------------------------------------
// Parse: blockstate + model JSON text
// ---------------------------------------------------------------------------

/// Parse one blockstate file's text. `name` is the file stem.
pub fn parse_blockstate_str(name: &str, text: &str) -> Result<BlockStateDef, ModelError> {
    let ctx = format!("blockstate {name}");
    let root = parse_json(text, &ctx)?;
    req_obj(&root, &ctx)?;
    let multipart_unsupported = root.get("multipart").is_some();
    let Some(variants_v) = root.get("variants") else {
        return Err(ModelError::MissingField {
            context: ctx,
            field: "variants".to_string(),
        });
    };
    let variants_obj = req_obj(variants_v, &format!("{ctx}.variants"))?;
    let mut variants = Vec::new();
    for (key, value) in variants_obj {
        let refs = parse_variant_refs(value, &format!("{ctx}.variants[{key}]"))?;
        variants.push(VariantEntry {
            key: key.clone(),
            props: parse_variant_key(key)?,
            refs,
        });
    }
    Ok(BlockStateDef {
        name: name.to_string(),
        variants,
        multipart_unsupported,
    })
}

fn parse_variant_refs(value: &Json, ctx: &str) -> Result<Vec<VariantRef>, ModelError> {
    let one = |v: &Json| -> Result<VariantRef, ModelError> {
        req_obj(v, ctx)?;
        let model_v = v.get("model").ok_or_else(|| ModelError::MissingField {
            context: ctx.to_string(),
            field: "model".to_string(),
        })?;
        let weight = field_f64(v, ctx, "weight", 1.0)?;
        Ok(VariantRef {
            model: req_str(model_v, ctx, "model")?.to_string(),
            x_deg: field_f64(v, ctx, "x", 0.0)? as f32,
            y_deg: field_f64(v, ctx, "y", 0.0)? as f32,
            z_deg: field_f64(v, ctx, "z", 0.0)? as f32,
            uvlock: field_bool(v, ctx, "uvlock", false)?,
            weight: weight.max(0.0) as u32,
        })
    };
    match value.as_arr() {
        Some(items) => {
            if items.is_empty() {
                return Err(invalid(ctx, "variant array is empty"));
            }
            items.iter().map(one).collect()
        }
        None => Ok(vec![one(value)?]),
    }
}

/// Parse one block-model file's text (before parent merging).
/// `display` and other unknown keys are ignored by design.
pub fn parse_model_str(name: &str, text: &str) -> Result<RawModel, ModelError> {
    let ctx = format!("model {name}");
    let root = parse_json(text, &ctx)?;
    req_obj(&root, &ctx)?;

    let parent = match root.get("parent") {
        None => None,
        Some(v) => Some(req_str(v, &ctx, "parent")?.to_string()),
    };

    let mut textures = BTreeMap::new();
    if let Some(tv) = root.get("textures") {
        for (var, val) in req_obj(tv, &format!("{ctx}.textures"))? {
            textures.insert(
                var.clone(),
                req_str(val, &format!("{ctx}.textures.{var}"), "texture")?.to_string(),
            );
        }
    }

    let elements = match root.get("elements") {
        None => None,
        Some(ev) => {
            let arr = ev
                .as_arr()
                .ok_or_else(|| invalid(&ctx, "field 'elements' must be an array"))?;
            let mut out = Vec::with_capacity(arr.len());
            for (i, e) in arr.iter().enumerate() {
                out.push(parse_element(e, &format!("{ctx}.elements[{i}]"))?);
            }
            Some(out)
        }
    };

    Ok(RawModel {
        name: name.to_string(),
        parent,
        textures,
        elements,
        ambient_occlusion: match root.get("ambientocclusion") {
            None => None,
            Some(v) => Some(
                v.as_bool()
                    .ok_or_else(|| invalid(&ctx, "field 'ambientocclusion' must be a bool"))?,
            ),
        },
    })
}

fn parse_element(v: &Json, ctx: &str) -> Result<Element, ModelError> {
    req_obj(v, ctx)?;
    let req_vec3 = |field: &str| -> Result<[f32; 3], ModelError> {
        let fv = v.get(field).ok_or_else(|| ModelError::MissingField {
            context: ctx.to_string(),
            field: field.to_string(),
        })?;
        vec3(fv, ctx, field)
    };

    let rotation = match v.get("rotation") {
        None => None,
        Some(rv) => {
            req_obj(rv, ctx)?;
            let origin = match rv.get("origin") {
                None => {
                    return Err(ModelError::MissingField {
                        context: ctx.to_string(),
                        field: "rotation.origin".to_string(),
                    })
                }
                Some(ov) => vec3(ov, ctx, "rotation.origin")?,
            };
            let axis_v = rv.get("axis").ok_or_else(|| ModelError::MissingField {
                context: ctx.to_string(),
                field: "rotation.axis".to_string(),
            })?;
            let axis = match req_str(axis_v, ctx, "rotation.axis")? {
                "x" => Axis::X,
                "y" => Axis::Y,
                "z" => Axis::Z,
                other => {
                    return Err(invalid(
                        ctx,
                        format!("rotation.axis must be x/y/z, got '{other}'"),
                    ))
                }
            };
            let angle_v = rv.get("angle").ok_or_else(|| ModelError::MissingField {
                context: ctx.to_string(),
                field: "rotation.angle".to_string(),
            })?;
            let angle = angle_v
                .as_f64()
                .ok_or_else(|| invalid(ctx, "rotation.angle must be a number"))?
                as f32;
            // Vanilla requires multiples of 22.5°; snap to the grid.
            let angle_deg = (angle / 22.5).round() * 22.5;
            Some(ElementRotation {
                origin,
                axis,
                angle_deg,
                rescale: field_bool(rv, ctx, "rescale", false)?,
            })
        }
    };

    let faces_v = v.get("faces").ok_or_else(|| ModelError::MissingField {
        context: ctx.to_string(),
        field: "faces".to_string(),
    })?;
    let mut faces = Vec::new();
    for (dir_name, fv) in req_obj(faces_v, &format!("{ctx}.faces"))? {
        let dir = face_dir_from_name(dir_name, &format!("{ctx}.faces"))?;
        req_obj(fv, &format!("{ctx}.faces.{dir_name}"))?;
        let texture_v = fv.get("texture").ok_or_else(|| ModelError::MissingField {
            context: format!("{ctx}.faces.{dir_name}"),
            field: "texture".to_string(),
        })?;
        let uv = match fv.get("uv") {
            None => None,
            Some(uvv) => Some(vec4(uvv, &format!("{ctx}.faces.{dir_name}"), "uv")?),
        };
        let cullface = match fv.get("cullface") {
            None => None,
            Some(cv) => Some(face_dir_from_name(
                req_str(cv, &format!("{ctx}.faces.{dir_name}"), "cullface")?,
                &format!("{ctx}.faces.{dir_name}.cullface"),
            )?),
        };
        let tintindex = match fv.get("tintindex") {
            None => None,
            Some(tv) => Some(
                tv.as_f64()
                    .ok_or_else(|| invalid(ctx, "face tintindex must be a number"))?
                    as i32,
            ),
        };
        let raw_rot = field_f64(fv, &format!("{ctx}.faces.{dir_name}"), "rotation", 0.0)? as f32;
        // In-face UV rotation: multiple of 90°, normalised to 0..360.
        // (Unknown face keys such as vanilla's stray `"cull"` in
        // pane_ns.json are ignored here, as vanilla ignores them.)
        let uv_rotation_deg = ((raw_rot / 90.0).round() * 90.0).rem_euclid(360.0);
        faces.push((
            dir,
            FaceDef {
                uv,
                texture: Arc::from(req_str(
                    texture_v,
                    &format!("{ctx}.faces.{dir_name}"),
                    "texture",
                )?),
                cullface,
                tintindex,
                uv_rotation_deg,
            },
        ));
    }

    Ok(Element {
        from: req_vec3("from")?,
        to: req_vec3("to")?,
        rotation,
        shade: field_bool(v, ctx, "shade", true)?,
        faces,
    })
}

/// Merge the `parent` chain of `name` over `raw` (file stems as
/// keys). Child textures win per key; child `elements` /
/// `ambientocclusion` replace the parent's when present.
pub fn resolve_model(
    name: &str,
    raw: &BTreeMap<String, RawModel>,
) -> Result<ResolvedModel, ModelError> {
    // Walk child -> ancestor collecting stems, detecting cycles.
    let mut chain: Vec<String> = Vec::new();
    let mut cur = model_key(name);
    loop {
        if chain.contains(&cur) {
            chain.push(cur);
            return Err(ModelError::ParentCycle {
                chain: chain.join(" -> "),
            });
        }
        let Some(model) = raw.get(&cur) else {
            return Err(ModelError::NotFound {
                kind: "model".to_string(),
                name: cur,
            });
        };
        chain.push(cur.clone());
        match &model.parent {
            Some(p) => cur = model_key(p),
            None => break,
        }
    }

    let mut textures: BTreeMap<String, String> = BTreeMap::new();
    let mut elements: Option<Vec<Element>> = None;
    let mut ambient_occlusion: Option<bool> = None;
    // Ancestor first so descendants override.
    for key in chain.iter().rev() {
        let model = &raw[key];
        textures.extend(model.textures.iter().map(|(k, v)| (k.clone(), v.clone())));
        if model.elements.is_some() {
            elements = model.elements.clone();
        }
        if model.ambient_occlusion.is_some() {
            ambient_occlusion = model.ambient_occlusion;
        }
    }

    Ok(ResolvedModel {
        name: model_key(name),
        textures,
        elements: Arc::from(elements.unwrap_or_default()),
        ambient_occlusion: ambient_occlusion.unwrap_or(true),
    })
}

// ---------------------------------------------------------------------------
// Whole-model (variant) rotation
// ---------------------------------------------------------------------------

/// Blockstate variant rotation (`x`/`y`/`z` degrees + `uvlock`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelRotation {
    pub x_deg: f32,
    pub y_deg: f32,
    pub z_deg: f32,
    pub uvlock: bool,
}

impl ModelRotation {
    pub const IDENTITY: Self = Self {
        x_deg: 0.0,
        y_deg: 0.0,
        z_deg: 0.0,
        uvlock: false,
    };

    pub fn from_variant(r: &VariantRef) -> Self {
        Self {
            x_deg: r.x_deg,
            y_deg: r.y_deg,
            z_deg: r.z_deg,
            uvlock: r.uvlock,
        }
    }

    pub fn is_identity(&self) -> bool {
        self.x_deg.rem_euclid(360.0) == 0.0
            && self.y_deg.rem_euclid(360.0) == 0.0
            && self.z_deg.rem_euclid(360.0) == 0.0
    }

    fn has_rotation(&self) -> bool {
        !self.is_identity()
    }
}

impl Default for ModelRotation {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// (sin, cos) of an angle in degrees, exact at multiples of 90°.
fn sin_cos_deg(deg: f32) -> (f32, f32) {
    let quarters = (deg / 90.0).round();
    if (deg - quarters * 90.0).abs() < 1e-3 {
        return match (quarters as i64).rem_euclid(4) {
            0 => (0.0, 1.0),
            1 => (1.0, 0.0),
            2 => (0.0, -1.0),
            _ => (-1.0, 0.0),
        };
    }
    let rad = deg.to_radians();
    (rad.sin(), rad.cos())
}

/// Rotate a vector by the vanilla convention: clockwise viewed from
/// the positive axis tip (right-hand rule by −θ in MC coordinates).
fn rotate_axis(p: [f32; 3], axis: Axis, deg: f32) -> [f32; 3] {
    let (s, c) = sin_cos_deg(deg);
    match axis {
        Axis::X => [p[0], p[1] * c + p[2] * s, -p[1] * s + p[2] * c],
        Axis::Y => [p[0] * c - p[2] * s, p[1], p[0] * s + p[2] * c],
        Axis::Z => [p[0] * c + p[1] * s, -p[0] * s + p[1] * c, p[2]],
    }
}

/// Apply a whole-model rotation about the block centre (8,8,8) in
/// x-then-y-then-z order (vanilla; see module docs).
fn apply_model_rotation(p16: [f32; 3], rot: &ModelRotation) -> [f32; 3] {
    let rel = [p16[0] - 8.0, p16[1] - 8.0, p16[2] - 8.0];
    let rel = rotate_axis(rel, Axis::X, rot.x_deg);
    let rel = rotate_axis(rel, Axis::Y, rot.y_deg);
    let rel = rotate_axis(rel, Axis::Z, rot.z_deg);
    [rel[0] + 8.0, rel[1] + 8.0, rel[2] + 8.0]
}

/// Apply an element rotation (with optional rescale) in 0..16 space.
fn apply_element_rotation(p16: [f32; 3], el: &Element) -> [f32; 3] {
    let Some(r) = el.rotation else {
        return p16;
    };
    let rel = [
        p16[0] - r.origin[0],
        p16[1] - r.origin[1],
        p16[2] - r.origin[2],
    ];
    let mut rotated = rotate_axis(rel, r.axis, r.angle_deg);
    if r.rescale {
        // Vanilla rescale: shrink the rotation-plane components by
        // 1/(|sinθ|+|cosθ|) so e.g. 45° cross planes span the full
        // block again. (Scaling both plane axes uniformly commutes
        // with the rotation, so pre/post order does not matter.)
        let (s, c) = sin_cos_deg(r.angle_deg);
        let denom = s.abs() + c.abs();
        if denom > f32::EPSILON {
            let f = 1.0 / denom;
            let ai = r.axis.index();
            for (a, component) in rotated.iter_mut().enumerate() {
                if a != ai {
                    *component *= f;
                }
            }
        }
    }
    [
        rotated[0] + r.origin[0],
        rotated[1] + r.origin[1],
        rotated[2] + r.origin[2],
    ]
}

/// Rotate a declared cull direction by the variant rotation;
/// `None` when the result is not axis-aligned (cannot happen for
/// vanilla 90°-multiple variant rotations).
fn rotate_cull_dir(dir: FaceDir, rot: &ModelRotation) -> Option<FaceDir> {
    if rot.is_identity() {
        return Some(dir);
    }
    let mut v = dir.normal();
    v = rotate_axis(v, Axis::X, rot.x_deg);
    v = rotate_axis(v, Axis::Y, rot.y_deg);
    v = rotate_axis(v, Axis::Z, rot.z_deg);
    snap_face_dir(v)
}

/// Snap a unit-ish vector to a face direction when it is (near-)
/// axis-aligned, else `None` (diagonal quads from element rotation).
fn snap_face_dir(n: [f32; 3]) -> Option<FaceDir> {
    let (ax, ay, az) = (n[0].abs(), n[1].abs(), n[2].abs());
    const EPS: f32 = 0.999;
    if ax >= EPS && ax >= ay && ax >= az {
        Some(if n[0] > 0.0 {
            FaceDir::East
        } else {
            FaceDir::West
        })
    } else if ay >= EPS {
        Some(if n[1] > 0.0 {
            FaceDir::Up
        } else {
            FaceDir::Down
        })
    } else if az >= EPS {
        Some(if n[2] > 0.0 {
            FaceDir::South
        } else {
            FaceDir::North
        })
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Quad building
// ---------------------------------------------------------------------------

/// One baked model face in unit-block space (positions 0..1 for an
/// unrotated element; rotated elements may exceed slightly, as in
/// vanilla). This is the mesher-facing record — see module docs.
#[derive(Debug, Clone, PartialEq)]
pub struct BuiltQuad {
    /// Corner positions, CCW seen from outside; triangles
    /// `(0,1,2) (0,2,3)` face outward (mesher `push_quad` order).
    pub positions: [[f32; 3]; 4],
    /// Per-corner atlas UVs in mesher convention: absolute
    /// sprite-space fractions, `u` 0=left, `v` 0=sprite bottom /
    /// 1=sprite top — pass straight to mesher's
    /// `sprite_uv(atlas, &texture, uvs[i][0], uvs[i][1])`.
    /// May exceed 0..1 for authored UVs outside [0,16] (vanilla
    /// behaviour; unclamped).
    pub uvs: [[f32; 2]; 4],
    /// Authored texture rect normalised by 16:
    /// `[u1/16, v1/16, u2/16, v2/16]`, v measured from the texture
    /// TOP (model space), orientation as authored (may be inverted).
    /// Informational; `uvs` already encodes it per corner.
    pub uv_rect: [f32; 4],
    /// Resolved atlas sprite name (`"blocks/<name>"` or
    /// `"missingno"` for unresolvable texture variables).
    pub texture: String,
    /// Geometric face direction snapped to an axis, or `None` for
    /// diagonally-rotated quads (see `normal`).
    pub face_dir: Option<FaceDir>,
    /// Exact geometric normal (unit, from corner winding).
    pub normal: [f32; 3],
    /// Declared `cullface` after variant rotation. `None` = the
    /// face is never neighbour-culled (vanilla semantics; distinct
    /// from "cull against geometric normal").
    pub cull_dir: Option<FaceDir>,
    /// Authored `tintindex`; `Some(0)` is the biome-tint hook
    /// (grass/water/leaves), `None` = untinted.
    pub tintindex: Option<i32>,
    /// Element `shade` (default true).
    pub shade: bool,
    /// Model `ambientocclusion` copied down (default true).
    pub ambient_occlusion: bool,
}

impl BuiltQuad {
    /// `i8` vertex normal for the frozen `Vertex` record.
    pub fn normal_i8(&self) -> [i8; 3] {
        let c = |x: f32| (x.clamp(-1.0, 1.0) * 127.0).round() as i8;
        [c(self.normal[0]), c(self.normal[1]), c(self.normal[2])]
    }

    /// Per-corner AO/light neighbour samples in mesher
    /// `ao_and_light` order: for each corner, `[centre, side1,
    /// side2, corner]` cell offsets from the block position, where
    /// centre is the `face_dir` neighbour cell and the tangent
    /// signs follow the corner's position relative to the quad
    /// centre. `None` for diagonal quads (no axis face cell).
    pub fn ao_sample_offsets(&self) -> Option<[[[i32; 3]; 4]; 4]> {
        let dir = self.face_dir?;
        let centre = dir.offset();
        let axis = dir.axis();
        let mut tangents = [0usize, 0];
        let mut ti = 0;
        for a in 0..3 {
            if a != axis {
                tangents[ti] = a;
                ti += 1;
            }
        }
        let quad_centre = [
            self.positions.iter().map(|p| p[0]).sum::<f32>() / 4.0,
            self.positions.iter().map(|p| p[1]).sum::<f32>() / 4.0,
            self.positions.iter().map(|p| p[2]).sum::<f32>() / 4.0,
        ];
        let mut out = [[[0i32; 3]; 4]; 4];
        for (i, p) in self.positions.iter().enumerate() {
            let sign = |a: usize| if p[a] >= quad_centre[a] { 1 } else { -1 };
            let (t1, t2) = (tangents[0], tangents[1]);
            let mut side1 = centre;
            side1[t1] += sign(t1);
            let mut side2 = centre;
            side2[t2] += sign(t2);
            let mut corner = side1;
            corner[t2] += sign(t2);
            out[i] = [centre, side1, side2, corner];
        }
        Some(out)
    }
}

/// Corner positions (0..16 space) for one element face. Windings
/// generalise `mesher::CUBE_FACES` (see module docs).
fn face_corners(dir: FaceDir, f: [f32; 3], t: [f32; 3]) -> [[f32; 3]; 4] {
    match dir {
        FaceDir::Down => [
            [f[0], f[1], f[2]],
            [t[0], f[1], f[2]],
            [t[0], f[1], t[2]],
            [f[0], f[1], t[2]],
        ],
        FaceDir::Up => [
            [f[0], t[1], t[2]],
            [t[0], t[1], t[2]],
            [t[0], t[1], f[2]],
            [f[0], t[1], f[2]],
        ],
        FaceDir::North => [
            [t[0], f[1], f[2]],
            [f[0], f[1], f[2]],
            [f[0], t[1], f[2]],
            [t[0], t[1], f[2]],
        ],
        FaceDir::South => [
            [f[0], f[1], t[2]],
            [t[0], f[1], t[2]],
            [t[0], t[1], t[2]],
            [f[0], t[1], t[2]],
        ],
        FaceDir::West => [
            [f[0], f[1], f[2]],
            [f[0], f[1], t[2]],
            [f[0], t[1], t[2]],
            [f[0], t[1], f[2]],
        ],
        FaceDir::East => [
            [t[0], f[1], t[2]],
            [t[0], f[1], f[2]],
            [t[0], t[1], f[2]],
            [t[0], t[1], t[2]],
        ],
    }
}

/// `(fu, fv)` per corner for every face under [`face_corners`]
/// windings: fu along the rect u1→u2, fv along v1(top)→v2.
const FACE_UV_FRACTIONS: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];

/// Vanilla auto-UV for faces without authored `uv` (only
/// `cube.json` in 1.8.9): rect spans the element's projection.
pub fn auto_uv_rect(dir: FaceDir, from: [f32; 3], to: [f32; 3]) -> [f32; 4] {
    match dir {
        FaceDir::Down | FaceDir::Up => [from[0], from[2], to[0], to[2]],
        FaceDir::North | FaceDir::South => [from[0], 16.0 - to[1], to[0], 16.0 - from[1]],
        FaceDir::West | FaceDir::East => [from[2], 16.0 - to[1], to[2], 16.0 - from[1]],
    }
}

/// `(fu, fv)` for a point on an axis-aligned quad of direction
/// `dir`, using the quad's own corner bbox extents. Used for
/// `uvlock` remapping after a variant rotation.
fn uv_fractions_for(dir: FaceDir, p: [f32; 3], min: [f32; 3], max: [f32; 3]) -> [f32; 2] {
    let frac = |a: usize| -> f32 {
        let ext = max[a] - min[a];
        if ext.abs() < f32::EPSILON {
            0.0
        } else {
            ((p[a] - min[a]) / ext).clamp(0.0, 1.0)
        }
    };
    match dir {
        FaceDir::Down => [frac(0), 1.0 - frac(2)],
        FaceDir::Up => [frac(0), frac(2)],
        FaceDir::North => [1.0 - frac(0), 1.0 - frac(1)],
        FaceDir::South => [frac(0), 1.0 - frac(1)],
        FaceDir::West => [frac(2), 1.0 - frac(1)],
        FaceDir::East => [1.0 - frac(2), 1.0 - frac(1)],
    }
}

/// Rotate texture-space (u right, v DOWN from top) points clockwise
/// as viewed from outside the face, `steps` quarter turns, about
/// the rect centre. Medium confidence: matches community loaders;
/// exact for the square/full rects dominating 1.8.9.
fn rotate_uv_quarter_turns(uv: [f32; 2], centre: [f32; 2], steps: i64) -> [f32; 2] {
    let (dx, dy) = (uv[0] - centre[0], uv[1] - centre[1]);
    let (rx, ry) = match steps.rem_euclid(4) {
        0 => (dx, dy),
        1 => (-dy, dx),
        2 => (-dx, -dy),
        _ => (dy, -dx),
    };
    [centre[0] + rx, centre[1] + ry]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Bake a resolved model's elements into quads under `rotation`
/// (variant/`ModelRotation`), in unit-block space. Zero-area faces
/// (degenerate boxes) are skipped.
pub fn build_quads(model: &ResolvedModel, rotation: &ModelRotation) -> Vec<BuiltQuad> {
    let mut out = Vec::new();
    for el in model.elements.iter() {
        for (dir, face) in &el.faces {
            let dir = *dir;
            let rect = face.uv.unwrap_or_else(|| auto_uv_rect(dir, el.from, el.to));

            // 0..16-space corners: element rotation, then variant.
            let corners = face_corners(dir, el.from, el.to);
            let mut pos16 = [[0.0f32; 3]; 4];
            for i in 0..4 {
                let p = apply_element_rotation(corners[i], el);
                pos16[i] = if rotation.is_identity() {
                    p
                } else {
                    apply_model_rotation(p, rotation)
                };
            }

            // Geometric normal from winding; skip degenerate quads.
            let e1 = [
                pos16[1][0] - pos16[0][0],
                pos16[1][1] - pos16[0][1],
                pos16[1][2] - pos16[0][2],
            ];
            let e2 = [
                pos16[2][0] - pos16[0][0],
                pos16[2][1] - pos16[0][1],
                pos16[2][2] - pos16[0][2],
            ];
            let n = cross(e1, e2);
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if len < 1e-9 {
                continue;
            }
            let normal = [n[0] / len, n[1] / len, n[2] / len];
            let face_dir = snap_face_dir(normal);

            // Texture coordinates (0..16 texture space).
            let mut tex = [[0.0f32; 2]; 4];
            let uvlock_applies = rotation.uvlock && rotation.has_rotation() && face_dir.is_some();
            if uvlock_applies {
                // Texture stays world-locked: recompute fractions
                // from the rotated geometry on its new face plane.
                let nd = face_dir.unwrap();
                let mut min = [f32::INFINITY; 3];
                let mut max = [f32::NEG_INFINITY; 3];
                for p in pos16 {
                    for a in 0..3 {
                        min[a] = min[a].min(p[a]);
                        max[a] = max[a].max(p[a]);
                    }
                }
                for i in 0..4 {
                    let [fu, fv] = uv_fractions_for(nd, pos16[i], min, max);
                    tex[i] = [
                        rect[0] + fu * (rect[2] - rect[0]),
                        rect[1] + fv * (rect[3] - rect[1]),
                    ];
                }
            } else {
                let centre = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
                let steps = (face.uv_rotation_deg / 90.0).round() as i64;
                for i in 0..4 {
                    let [fu, fv] = FACE_UV_FRACTIONS[i];
                    let uv = [
                        rect[0] + fu * (rect[2] - rect[0]),
                        rect[1] + fv * (rect[3] - rect[1]),
                    ];
                    tex[i] = rotate_uv_quarter_turns(uv, centre, steps);
                }
            }

            let mut positions = [[0.0f32; 3]; 4];
            let mut uvs = [[0.0f32; 2]; 4];
            for i in 0..4 {
                positions[i] = [pos16[i][0] / 16.0, pos16[i][1] / 16.0, pos16[i][2] / 16.0];
                // Mesher convention: v=0 sprite bottom, v=1 top;
                // model texture v=0 is the sprite top.
                uvs[i] = [tex[i][0] / 16.0, 1.0 - tex[i][1] / 16.0];
            }

            out.push(BuiltQuad {
                positions,
                uvs,
                uv_rect: [
                    rect[0] / 16.0,
                    rect[1] / 16.0,
                    rect[2] / 16.0,
                    rect[3] / 16.0,
                ],
                texture: model.sprite_for_texture(&face.texture),
                face_dir,
                normal,
                cull_dir: face.cullface.and_then(|c| rotate_cull_dir(c, rotation)),
                tintindex: face.tintindex,
                shade: el.shade,
                ambient_occlusion: model.ambient_occlusion,
            });
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Direct Mesh builder (tests / fallback single-block rendering)
// ---------------------------------------------------------------------------

fn norm_u16(x: f32) -> u16 {
    (x.clamp(0.0, 1.0) * 65535.0).round() as u16
}

/// Sprite UV for one corner — replicates mesher's private
/// `sprite_uv` (atlas rect `[u0,v0,u1,v1]`, `v0` at sprite top,
/// GL flip `v = 1 - v_pixel`) so built meshes match mesher output
/// encoding exactly.
fn atlas_uv(atlas: &AtlasIndex, name: &str, cu: f32, cv: f32) -> [u16; 2] {
    let [u0, v0, u1, v1] = atlas.uv_rect(name);
    let u = u0 + cu * (u1 - u0);
    let v_pixel = v1 - cv * (v1 - v0);
    let v_gl = 1.0 - v_pixel;
    [norm_u16(u), norm_u16(v_gl)]
}

/// Bake quads to a [`Mesh`] at block offset `offset` (world space),
/// with placeholder colour white and light `[0, 15]` — colour,
/// tint, shading and light sampling are the mesher's job when it
/// consumes [`BuiltQuad`]s directly. Indices per quad:
/// `(0,1,2) (0,2,3)`, matching mesher `push_quad`.
pub fn quads_to_mesh(quads: &[BuiltQuad], atlas: &AtlasIndex, offset: [f32; 3]) -> Mesh {
    let mut mesh = Mesh::empty();
    for q in quads {
        let base = mesh.vertices.len() as u32;
        let normal = q.normal_i8();
        for i in 0..4 {
            mesh.vertices.push(Vertex::new(
                [
                    offset[0] + q.positions[i][0],
                    offset[1] + q.positions[i][1],
                    offset[2] + q.positions[i][2],
                ],
                [255, 255, 255, 255],
                atlas_uv(atlas, &q.texture, q.uvs[i][0], q.uvs[i][1]),
                [0, 15],
                normal,
            ));
        }
        mesh.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    mesh
}

/// Convenience: [`build_quads`] + [`quads_to_mesh`] for one block.
pub fn build_block_mesh(
    model: &ResolvedModel,
    rotation: &ModelRotation,
    atlas: &AtlasIndex,
    offset: [f32; 3],
) -> Mesh {
    let quads = build_quads(model, rotation);
    quads_to_mesh(&quads, atlas, offset)
}

// ---------------------------------------------------------------------------
// BlockModelSet: directory loading + selection
// ---------------------------------------------------------------------------

/// All blockstates and resolved block models of one assets tree.
#[derive(Debug, Clone, Default)]
pub struct BlockModelSet {
    blockstates: BTreeMap<String, BlockStateDef>,
    models: BTreeMap<String, ResolvedModel>,
    /// Per-file failures collected during [`Self::load`]; a file
    /// with an entry here is absent from the maps above.
    pub errors: Vec<ModelLoadError>,
    /// The `…/assets/minecraft` dir loaded from, if any.
    pub root: Option<PathBuf>,
}

fn list_json_files(dir: &Path) -> Result<Vec<PathBuf>, ModelError> {
    let rd = std::fs::read_dir(dir).map_err(|e| ModelError::Io {
        path: dir.display().to_string(),
        message: e.to_string(),
    })?;
    let mut files: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .collect();
    files.sort();
    Ok(files)
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

impl BlockModelSet {
    /// Load from a `…/assets/minecraft` directory (the dir holding
    /// `blockstates/` and `models/block/`). Missing `blockstates/`
    /// is an error; individual bad files land in `errors`.
    pub fn load(minecraft_dir: &Path) -> Result<Self, ModelError> {
        let bs_dir = minecraft_dir.join("blockstates");
        let models_dir = minecraft_dir.join("models").join("block");
        if !bs_dir.is_dir() {
            return Err(ModelError::NotFound {
                kind: "directory".to_string(),
                name: bs_dir.display().to_string(),
            });
        }
        let mut set = BlockModelSet {
            root: Some(minecraft_dir.to_path_buf()),
            ..Default::default()
        };

        for file in list_json_files(&bs_dir)? {
            let stem = file_stem(&file);
            match std::fs::read_to_string(&file) {
                Ok(text) => match parse_blockstate_str(&stem, &text) {
                    Ok(def) => {
                        set.blockstates.insert(stem, def);
                    }
                    Err(e) => set.errors.push(ModelLoadError {
                        file: file.display().to_string(),
                        error: e,
                    }),
                },
                Err(e) => set.errors.push(ModelLoadError {
                    file: file.display().to_string(),
                    error: ModelError::Io {
                        path: file.display().to_string(),
                        message: e.to_string(),
                    },
                }),
            }
        }

        if models_dir.is_dir() {
            let mut raw: BTreeMap<String, RawModel> = BTreeMap::new();
            for file in list_json_files(&models_dir)? {
                let stem = file_stem(&file);
                match std::fs::read_to_string(&file) {
                    Ok(text) => match parse_model_str(&stem, &text) {
                        Ok(model) => {
                            raw.insert(stem, model);
                        }
                        Err(e) => set.errors.push(ModelLoadError {
                            file: file.display().to_string(),
                            error: e,
                        }),
                    },
                    Err(e) => set.errors.push(ModelLoadError {
                        file: file.display().to_string(),
                        error: ModelError::Io {
                            path: file.display().to_string(),
                            message: e.to_string(),
                        },
                    }),
                }
            }
            for stem in raw.keys().cloned().collect::<Vec<_>>() {
                match resolve_model(&stem, &raw) {
                    Ok(resolved) => {
                        set.models.insert(stem, resolved);
                    }
                    Err(e) => set.errors.push(ModelLoadError {
                        file: models_dir
                            .join(format!("{stem}.json"))
                            .display()
                            .to_string(),
                        error: e,
                    }),
                }
            }
        }

        intern_and_dedup_models(&mut set.models);

        Ok(set)
    }

    /// Load from a prepared assets root, probing the layouts the
    /// atlas builders accept: `<root>/assets/minecraft`,
    /// `<root>/minecraft`, then `<root>` itself (when it directly
    /// holds `blockstates/`).
    pub fn load_from_prepared(prepared: &Path) -> Result<Self, ModelError> {
        for candidate in [
            prepared.join("assets").join("minecraft"),
            prepared.join("minecraft"),
            prepared.to_path_buf(),
        ] {
            if candidate.join("blockstates").is_dir() {
                return Self::load(&candidate);
            }
        }
        Err(ModelError::NotFound {
            kind: "directory".to_string(),
            name: prepared
                .join("assets/minecraft/blockstates")
                .display()
                .to_string(),
        })
    }

    pub fn blockstate_count(&self) -> usize {
        self.blockstates.len()
    }

    pub fn model_count(&self) -> usize {
        self.models.len()
    }

    pub fn blockstate(&self, name: &str) -> Option<&BlockStateDef> {
        self.blockstates.get(name)
    }

    /// Resolved model by stem or `block/<stem>` reference.
    pub fn model(&self, name: &str) -> Option<&ResolvedModel> {
        self.models
            .get(name)
            .or_else(|| self.models.get(&model_key(name)))
    }

    fn def(&self, block: &str) -> Result<&BlockStateDef, ModelError> {
        self.blockstates
            .get(block)
            .ok_or_else(|| ModelError::NotFound {
                kind: "blockstate".to_string(),
                name: block.to_string(),
            })
    }

    /// All refs (weighted arrays included) for an authored variant
    /// key; key order in `key` does not matter.
    pub fn variant_refs_for_key(
        &self,
        block: &str,
        key: &str,
    ) -> Result<&[VariantRef], ModelError> {
        self.def(block)?.variant_refs_for_key(key)
    }

    /// First ref for an authored variant key; key order-insensitive.
    pub fn variant_for_key(&self, block: &str, key: &str) -> Result<&VariantRef, ModelError> {
        self.def(block)?.variant_for_key(key)
    }

    /// First ref whose entry property set equals `props` exactly
    /// (the registry-facing selector).
    pub fn variant_for_props(
        &self,
        block: &str,
        props: &BTreeMap<String, String>,
    ) -> Result<&VariantRef, ModelError> {
        self.def(block)?.variant_for_props(props)
    }

    /// Meta-based fallback: `meta=<n>` key / property, then the
    /// blockstate's single unconditional variant if it has one.
    /// For property-keyed 1.8.9 states prefer `variant_for_props`.
    pub fn variant_for_meta(&self, block: &str, meta: u8) -> Result<&VariantRef, ModelError> {
        let def = self.def(block)?;
        if let Ok(r) = def.variant_for_key(&format!("meta={meta}")) {
            return Ok(r);
        }
        let mut props = BTreeMap::new();
        props.insert("meta".to_string(), meta.to_string());
        if let Ok(r) = def.variant_for_props(&props) {
            return Ok(r);
        }
        if def.variants.len() == 1 {
            if let Some(r) = def.variants[0].refs.first() {
                return Ok(r);
            }
        }
        Err(def.not_found(&format!("meta={meta}")))
    }

    /// Bake quads for `block` under the variant selected by `key`.
    pub fn build_quads(&self, block: &str, key: &str) -> Result<Vec<BuiltQuad>, ModelError> {
        let variant = self.variant_for_key(block, key)?;
        self.build_quads_for_ref(variant)
    }

    /// Bake quads for an already-selected variant reference.
    pub fn build_quads_for_ref(&self, variant: &VariantRef) -> Result<Vec<BuiltQuad>, ModelError> {
        let model = self
            .model(&variant.model)
            .ok_or_else(|| ModelError::NotFound {
                kind: "model".to_string(),
                name: variant.model.clone(),
            })?;
        Ok(build_quads(model, &ModelRotation::from_variant(variant)))
    }
}

/// Share equal element lists and face texture strings across all
/// resolved models. Texture interning runs first (each model's
/// freshly resolved `Arc` is uniquely owned, so faces mutate in
/// place); list sharing then replaces each model's list pointer
/// with the canonical allocation for its content. Element lists
/// are immutable after resolution, so sharing is invisible to
/// baking — `build_quads` output is unchanged.
fn intern_and_dedup_models(models: &mut BTreeMap<String, ResolvedModel>) {
    let mut pool: HashMap<Arc<str>, Arc<str>> = HashMap::new();
    for model in models.values_mut() {
        let elements = Arc::make_mut(&mut model.elements);
        for el in elements.iter_mut() {
            for (_, face) in &mut el.faces {
                if let Some(canonical) = pool.get(&face.texture).cloned() {
                    face.texture = canonical;
                } else {
                    pool.insert(face.texture.clone(), face.texture.clone());
                }
            }
        }
    }
    let mut uniques: Vec<Arc<[Element]>> = Vec::new();
    for model in models.values_mut() {
        if let Some(canonical) = uniques.iter().find(|u| ***u == *model.elements).cloned() {
            model.elements = canonical;
        } else {
            uniques.push(model.elements.clone());
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32) -> bool {
        (a - b).abs() <= 1e-5
    }

    fn assert_pos(p: [f32; 3], want: [f32; 3], what: &str) {
        for i in 0..3 {
            assert!(
                approx(p[i], want[i]),
                "{what}: coord {i} {} vs {} (pos {p:?})",
                p[i],
                want[i]
            );
        }
    }

    // -- JSON parser ----------------------------------------------------

    #[test]
    fn json_parse_scalars_and_nesting() {
        let v = parse_json(
            r##"{"a": [1, -2.5e2, true, false, null, "x\u00e9\ud83d\ude00"], "b": {"c": 0}}"##,
            "test",
        )
        .unwrap();
        let a = v.get("a").unwrap().as_arr().unwrap();
        assert_eq!(a[0].as_f64(), Some(1.0));
        assert_eq!(a[1].as_f64(), Some(-250.0));
        assert_eq!(a[2].as_bool(), Some(true));
        assert_eq!(a[3].as_bool(), Some(false));
        assert_eq!(a[4], Json::Null);
        assert_eq!(a[5].as_str(), Some("x\u{e9}\u{1F600}"));
        assert_eq!(v.get("b").unwrap().get("c").unwrap().as_f64(), Some(0.0));
        // Duplicate keys: last wins.
        let v = parse_json(r##"{"k": 1, "k": 2}"##, "test").unwrap();
        assert_eq!(v.get("k").unwrap().as_f64(), Some(2.0));
        // Escapes.
        let v = parse_json(r##""a\nb\t\"q\"\\\/""##, "test").unwrap();
        assert_eq!(v.as_str(), Some("a\nb\t\"q\"\\/"));
    }

    #[test]
    fn json_parse_errors_report_position() {
        for bad in [
            "{\"a\": }",
            "{\"a\": 1,}",
            "[1, 2",
            "{\"a\" 1}",
            "\"unterminated",
            "{} garbage",
            "tru",
            "[1,,2]",
            "\"bad\\x\"",
            "\"lone\\ud83d\"",
        ] {
            let err = parse_json(bad, "ctx").unwrap_err();
            match err {
                ModelError::Json { line, col, .. } => {
                    assert!(line >= 1 && col >= 1, "{bad:?} line/col {line}:{col}")
                }
                other => panic!("{bad:?}: wrong error {other:?}"),
            }
        }
        let err = parse_json("{\n  \"a\": tru\n}", "ctx").unwrap_err();
        match err {
            ModelError::Json { line, .. } => assert_eq!(line, 2),
            other => panic!("wrong error {other:?}"),
        }
    }

    // -- Blockstate parsing / selection ---------------------------------

    const STAIRS_BS: &str = r##"{
        "variants": {
            "facing=east,half=bottom,shape=straight":  { "model": "oak_stairs" },
            "facing=south,half=top,shape=straight": { "model": "oak_stairs", "x": 180, "y": 90, "uvlock": true },
            "normal": [ { "model": "stone" }, { "model": "stone_mirrored", "y": 180 } ]
        }
    }"##;

    #[test]
    fn blockstate_parse_and_select_by_key_any_order() {
        let def = parse_blockstate_str("oak_stairs", STAIRS_BS).unwrap();
        assert_eq!(def.variants.len(), 3);
        assert!(!def.multipart_unsupported);

        let r = def
            .variant_for_key("facing=east,half=bottom,shape=straight")
            .unwrap();
        assert_eq!(r.model, "oak_stairs");
        assert_eq!(r.x_deg, 0.0);

        // Same property set, different order.
        let r = def
            .variant_for_key("shape=straight,half=top,facing=south")
            .unwrap();
        assert_eq!((r.x_deg, r.y_deg, r.uvlock), (180.0, 90.0, true));

        // Props-map selection.
        let mut props = BTreeMap::new();
        props.insert("facing".to_string(), "east".to_string());
        props.insert("half".to_string(), "bottom".to_string());
        props.insert("shape".to_string(), "straight".to_string());
        assert_eq!(def.variant_for_props(&props).unwrap().model, "oak_stairs");

        // Weighted array: both refs retained, first selected.
        let refs = def.variant_refs_for_key("normal").unwrap();
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[1].model, "stone_mirrored");
        assert_eq!(refs[1].y_deg, 180.0);
        assert_eq!(def.variant_for_key("normal").unwrap().model, "stone");

        // Unknown variant.
        assert!(matches!(
            def.variant_for_key("facing=up"),
            Err(ModelError::NotFound { .. })
        ));
    }

    #[test]
    fn blockstate_meta_keys_and_multipart_flag() {
        let def = parse_blockstate_str(
            "old",
            r##"{"variants": {"meta=0": {"model":"m0"}, "meta=1": {"model":"m1"}}}"##,
        )
        .unwrap();
        assert_eq!(def.variant_for_key("meta=1").unwrap().model, "m1");

        let def = parse_blockstate_str(
            "mp",
            r##"{"multipart": [{"when": {}, "apply": {"model": "x"}}]}"##,
        );
        // No variants key: MissingField at parse (documented), and a
        // variants+multipart file flags unsupported selection.
        assert!(matches!(def, Err(ModelError::MissingField { .. })));
        let def = parse_blockstate_str(
            "mp",
            r##"{"variants": {"a=1": {"model":"x"}}, "multipart": []}"##,
        )
        .unwrap();
        assert!(def.multipart_unsupported);
        assert!(def.variant_for_key("a=1").is_ok());
        assert!(matches!(
            def.variant_for_key("a=2"),
            Err(ModelError::NotFound { .. })
        ));

        // Parse errors.
        assert!(matches!(
            parse_blockstate_str("b", "{}"),
            Err(ModelError::MissingField { .. })
        ));
        assert!(matches!(
            parse_blockstate_str("b", r##"{"variants": {"": {"y": 90}}}"##),
            Err(ModelError::MissingField { .. })
        ));
        assert!(parse_blockstate_str("b", "not json").is_err());
    }

    // -- Model parsing / parent merge -----------------------------------

    fn raw_model(name: &str, text: &str) -> RawModel {
        parse_model_str(name, text).unwrap()
    }

    #[test]
    fn model_parent_merge_textures_elements_ao() {
        let mut raw = BTreeMap::new();
        raw.insert(
            "cube".to_string(),
            raw_model(
                "cube",
                r##"{
                    "ambientocclusion": false,
                    "textures": {"side": "blocks/parent_side", "top": "blocks/parent_top"},
                    "elements": [{"from":[0,0,0],"to":[16,16,16],
                        "faces":{"north":{"uv":[0,0,16,16],"texture":"#side","cullface":"north"}}}]
                }"##,
            ),
        );
        raw.insert(
            "child".to_string(),
            raw_model(
                "child",
                r##"{
                    "parent": "block/cube",
                    "textures": {"side": "blocks/child_side", "all": "#top"}
                }"##,
            ),
        );
        let resolved = resolve_model("block/child", &raw).unwrap();
        // Child texture wins; parent texture inherited.
        assert_eq!(resolved.textures["side"], "blocks/child_side");
        assert_eq!(resolved.textures["top"], "blocks/parent_top");
        // Elements + AO inherited (child defines neither).
        assert_eq!(resolved.elements.len(), 1);
        assert!(!resolved.ambient_occlusion);
        // Texture variable chain resolves through merged map.
        assert_eq!(resolved.sprite_for_texture("#all"), "blocks/parent_top");
        assert_eq!(resolved.sprite_for_texture("#side"), "blocks/child_side");
        assert_eq!(resolved.sprite_for_texture("#missing"), "missingno");
        let resolved_textures = resolved.resolved_textures();
        assert_eq!(resolved_textures["all"], "blocks/parent_top");

        // Child elements replace parent's wholesale.
        raw.insert(
            "own".to_string(),
            raw_model(
                "own",
                r##"{"parent":"block/cube","elements":[{"from":[0,0,0],"to":[16,8,16],
                    "faces":{"up":{"uv":[0,0,16,16],"texture":"#top"}}}]}"##,
            ),
        );
        let resolved = resolve_model("own", &raw).unwrap();
        assert_eq!(resolved.elements.len(), 1);
        assert_eq!(resolved.elements[0].to, [16.0, 8.0, 16.0]);

        // Parent cycle + missing parent.
        raw.insert(
            "loop_a".to_string(),
            raw_model("loop_a", r##"{"parent":"block/loop_b"}"##),
        );
        raw.insert(
            "loop_b".to_string(),
            raw_model("loop_b", r##"{"parent":"block/loop_a"}"##),
        );
        assert!(matches!(
            resolve_model("loop_a", &raw),
            Err(ModelError::ParentCycle { .. })
        ));
        raw.insert(
            "orphan".to_string(),
            raw_model("orphan", r##"{"parent":"block/nope"}"##),
        );
        assert!(matches!(
            resolve_model("orphan", &raw),
            Err(ModelError::NotFound { .. })
        ));
    }

    #[test]
    fn model_parse_errors() {
        // Missing from/to.
        assert!(parse_model_str("m", r##"{"elements":[{"to":[1,1,1],"faces":{}}]}"##).is_err());
        // vec3 wrong length.
        assert!(parse_model_str(
            "m",
            r##"{"elements":[{"from":[0,0],"to":[1,1,1],"faces":{}}]}"##
        )
        .is_err());
        // Bad axis.
        assert!(parse_model_str(
            "m",
            r##"{"elements":[{"from":[0,0,0],"to":[1,1,1],
                "rotation":{"origin":[0,0,0],"axis":"w","angle":45},"faces":{}}]}"##
        )
        .is_err());
        // Unknown face direction.
        assert!(parse_model_str(
            "m",
            r##"{"elements":[{"from":[0,0,0],"to":[1,1,1],
                "faces":{"sideways":{"texture":"#t"}}}]}"##
        )
        .is_err());
        // Face without texture.
        assert!(parse_model_str(
            "m",
            r##"{"elements":[{"from":[0,0,0],"to":[1,1,1],
                "faces":{"up":{"uv":[0,0,16,16]}}}]}"##
        )
        .is_err());
        // Angle snapped to 22.5 grid.
        let m = raw_model(
            "m",
            r##"{"elements":[{"from":[0,0,0],"to":[1,1,1],
                "rotation":{"origin":[8,8,8],"axis":"y","angle":40},"faces":{}}]}"##,
        );
        assert_eq!(m.elements.unwrap()[0].rotation.unwrap().angle_deg, 45.0);
        // shade default true / explicit false.
        let m = raw_model(
            "m",
            r##"{"elements":[{"from":[0,0,0],"to":[1,1,1],"faces":{}},{"from":[0,0,0],"to":[1,1,1],"shade":false,"faces":{}}]}"##,
        );
        let els = m.elements.unwrap();
        assert!(els[0].shade && !els[1].shade);
    }

    // -- Quad building ---------------------------------------------------

    fn resolved_from(text: &str) -> ResolvedModel {
        let raw = raw_model("test", text);
        let mut map = BTreeMap::new();
        map.insert("test".to_string(), raw);
        resolve_model("test", &map).unwrap()
    }

    const CUBE_MODEL: &str = r##"{
        "textures": {"all": "blocks/stone"},
        "elements": [{"from":[0,0,0],"to":[16,16,16],"faces":{
            "down":  {"uv":[0,0,16,16],"texture":"#all","cullface":"down"},
            "up":    {"uv":[0,0,16,16],"texture":"#all","cullface":"up","tintindex":0},
            "north": {"uv":[0,0,16,16],"texture":"#all","cullface":"north"},
            "east":  {"uv":[0,0,16,16],"texture":"#all"}
        }}]
    }"##;

    #[test]
    fn build_cube_quads_positions_uvs_cull_tint() {
        let model = resolved_from(CUBE_MODEL);
        let quads = build_quads(&model, &ModelRotation::IDENTITY);
        assert_eq!(quads.len(), 4);

        let up = quads
            .iter()
            .find(|q| q.face_dir == Some(FaceDir::Up))
            .unwrap();
        // Mesher CUBE_FACES Up winding, unit space.
        assert_pos(up.positions[0], [0.0, 1.0, 1.0], "up0");
        assert_pos(up.positions[1], [1.0, 1.0, 1.0], "up1");
        assert_pos(up.positions[2], [1.0, 1.0, 0.0], "up2");
        assert_pos(up.positions[3], [0.0, 1.0, 0.0], "up3");
        assert_eq!(up.uv_rect, [0.0, 0.0, 1.0, 1.0]);
        // Mesher-convention UVs: cv=0 at bottom (south edge here).
        assert_eq!(up.uvs, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
        assert_eq!(up.cull_dir, Some(FaceDir::Up));
        assert_eq!(up.tintindex, Some(0));
        assert_eq!(up.texture, "blocks/stone");
        assert!(up.shade && up.ambient_occlusion);
        assert_pos(up.normal, [0.0, 1.0, 0.0], "up normal");

        // No cullface authored => cull_dir None (never culled).
        let east = quads
            .iter()
            .find(|q| q.face_dir == Some(FaceDir::East))
            .unwrap();
        assert_eq!(east.cull_dir, None);
        assert_eq!(east.tintindex, None);

        // Sub-rect UVs land inside the sprite fractionally.
        let model = resolved_from(
            r##"{"textures":{"s":"blocks/side"},
                "elements":[{"from":[0,0,0],"to":[16,8,16],"faces":{
                    "north":{"uv":[0,8,16,16],"texture":"#s"}}}]}"##,
        );
        let q = &build_quads(&model, &ModelRotation::IDENTITY)[0];
        assert_eq!(q.uv_rect, [0.0, 0.5, 1.0, 1.0]);
        // fv=1 (rect bottom v=16) at element bottom y=0 => mesher cv=0.
        assert_eq!(q.uvs[0][1], 0.0);
        assert_eq!(q.uvs[2][1], 0.5);
        assert_pos(q.positions[0], [1.0, 0.0, 0.0], "north0");
        assert_pos(q.positions[2], [0.0, 0.5, 0.0], "north2");
    }

    #[test]
    fn build_auto_uv_and_face_rotation() {
        // Face without uv on a full cube => auto rect [0,0,16,16].
        let model = resolved_from(
            r##"{"textures":{"all":"blocks/x"},
                "elements":[{"from":[0,0,0],"to":[16,16,16],"faces":{
                    "up":{"texture":"#all"}}}]}"##,
        );
        let quads = build_quads(&model, &ModelRotation::IDENTITY);
        assert_eq!(quads[0].uv_rect, [0.0, 0.0, 1.0, 1.0]);

        // Side auto-UV: [fx, 16-ty, tx, 16-fy].
        let model = resolved_from(
            r##"{"textures":{"all":"blocks/x"},
                "elements":[{"from":[2,4,0],"to":[10,12,16],"faces":{
                    "north":{"texture":"#all"}}}]}"##,
        );
        let q = &build_quads(&model, &ModelRotation::IDENTITY)[0];
        assert_eq!(
            q.uv_rect,
            [2.0 / 16.0, 4.0 / 16.0, 10.0 / 16.0, 12.0 / 16.0]
        );

        // In-face rotation 180 flips both axes of texture coords.
        let plain = resolved_from(CUBE_MODEL);
        let rotated_text = CUBE_MODEL.replace(
            "\"up\":    {\"uv\":[0,0,16,16],\"texture\":\"#all\",\"cullface\":\"up\",\"tintindex\":0}",
            "\"up\":    {\"uv\":[0,0,16,16],\"texture\":\"#all\",\"cullface\":\"up\",\"tintindex\":0,\"rotation\":180}",
        );
        assert_ne!(rotated_text, CUBE_MODEL);
        let rotated = resolved_from(&rotated_text);
        let up_plain = build_quads(&plain, &ModelRotation::IDENTITY)
            .into_iter()
            .find(|q| q.face_dir == Some(FaceDir::Up))
            .unwrap();
        let up_rot = build_quads(&rotated, &ModelRotation::IDENTITY)
            .into_iter()
            .find(|q| q.face_dir == Some(FaceDir::Up))
            .unwrap();
        for i in 0..4 {
            assert!(
                approx(up_rot.uvs[i][0], 1.0 - up_plain.uvs[i][0]),
                "rot180 u {i}"
            );
            assert!(
                approx(up_rot.uvs[i][1], 1.0 - up_plain.uvs[i][1]),
                "rot180 v {i}"
            );
        }
    }

    #[test]
    fn build_variant_rotation_stairs_direction() {
        // Tall step on +x (east) half only, like stairs.json element 2.
        let model = resolved_from(
            r##"{"textures":{"s":"blocks/p"},
                "elements":[{"from":[8,8,0],"to":[16,16,16],"faces":{
                    "east":{"uv":[0,0,16,16],"texture":"#s","cullface":"east"},
                    "up":{"uv":[8,0,16,16],"texture":"#s"}}}]}"##,
        );
        // y=90 (vanilla): east-facing tall step becomes south-facing.
        let rot = ModelRotation {
            x_deg: 0.0,
            y_deg: 90.0,
            z_deg: 0.0,
            uvlock: false,
        };
        let quads = build_quads(&model, &rot);
        for q in &quads {
            for p in q.positions {
                assert!(p[2] >= 0.5 - 1e-6, "tall part must be in south half: {p:?}");
            }
        }
        let east_face_now_south = quads
            .iter()
            .find(|q| q.cull_dir == Some(FaceDir::South))
            .expect("declared east cullface rotates to south");
        assert_eq!(east_face_now_south.face_dir, Some(FaceDir::South));

        // x=180 (top-half): flips y and z; tall part goes to bottom.
        let rot = ModelRotation {
            x_deg: 180.0,
            ..ModelRotation::IDENTITY
        };
        let quads = build_quads(&model, &rot);
        assert!(
            quads
                .iter()
                .flat_map(|q| q.positions)
                .all(|p| p[1] <= 0.5 + 1e-6),
            "top-half flip keeps element in bottom half: {:?}",
            quads[0].positions
        );
    }

    #[test]
    fn build_uvlock_remaps_uvs() {
        // North face, asymmetric rect; flip x=180 (north -> south).
        // (Pure Y rotations keep side-face UVs identical with or
        // without uvlock, which is why this uses an X flip.)
        let text = r##"{"textures":{"s":"blocks/p"},
            "elements":[{"from":[0,0,0],"to":[16,16,16],"faces":{
                "north":{"uv":[0,0,8,16],"texture":"#s"}}}]}"##;
        let model = resolved_from(text);
        let plain_rot = ModelRotation {
            x_deg: 180.0,
            ..ModelRotation::IDENTITY
        };
        let locked_rot = ModelRotation {
            uvlock: true,
            ..plain_rot
        };
        let quads_plain = build_quads(&model, &plain_rot);
        let quads_lock = build_quads(&model, &locked_rot);
        let q_plain = &quads_plain[0];
        let q_lock = &quads_lock[0];
        // Same geometry, different UV assignment.
        assert_eq!(q_plain.positions, q_lock.positions);
        assert_ne!(q_plain.uvs, q_lock.uvs);
        // Without uvlock, material corner 0 (x=16,y=0 in model
        // space, fu=0/fv=1) keeps its UVs -> sprite (0, 0).
        assert_eq!(q_plain.uvs[0], [0.0, 0.0]);
        // With uvlock the now-south face recomputes from geometry:
        // corner 0 sits at x=16,y=16 => fu=1 (u=8/16), cv=1.
        assert_eq!(q_lock.face_dir, Some(FaceDir::South));
        assert_eq!(q_lock.uvs, [[0.5, 1.0], [0.0, 1.0], [0.0, 0.0], [0.5, 0.0]]);
    }

    #[test]
    fn build_element_rotation_rescale_cross() {
        // tallgrass-like: zero-thickness plane rotated 45° about Y.
        let mk = |rescale: bool| {
            resolved_from(&format!(
                r##"{{"textures":{{"p":"blocks/grass"}},
                    "elements":[{{"from":[0,0,0],"to":[16,16,0],
                        "rotation":{{"origin":[8,8,8],"axis":"y","angle":45,"rescale":{rescale}}},
                        "faces":{{"north":{{"uv":[0,0,16,16],"texture":"#p"}}}}}}]}}"##
            ))
        };
        let with = build_quads(&mk(true), &ModelRotation::IDENTITY);
        assert_eq!(with.len(), 1);
        assert_eq!(with[0].face_dir, None, "45° plane has diagonal normal");
        for p in with[0].positions {
            assert!(
                (-1e-5..=1.0 + 1e-5).contains(&p[0]) && (-1e-5..=1.0 + 1e-5).contains(&p[2]),
                "rescaled cross corner inside block: {p:?}"
            );
        }
        // Without rescale the same corners overshoot by ~41%.
        let without = build_quads(&mk(false), &ModelRotation::IDENTITY);
        assert!(
            without[0]
                .positions
                .iter()
                .any(|p| p[0] < 0.0 || p[0] > 1.0),
            "unrescaled 45° corners exceed the block"
        );
    }

    #[test]
    fn build_ao_sample_offsets_match_mesher() {
        let model = resolved_from(CUBE_MODEL);
        let up = build_quads(&model, &ModelRotation::IDENTITY)
            .into_iter()
            .find(|q| q.face_dir == Some(FaceDir::Up))
            .unwrap();
        let samples = up.ao_sample_offsets().unwrap();
        // Corner 0 = (0,1,1): centre (0,1,0), sides (-x/+z steps), diag.
        assert_eq!(samples[0], [[0, 1, 0], [-1, 1, 0], [0, 1, 1], [-1, 1, 1]]);
        // Corner 2 = (1,1,0).
        assert_eq!(samples[2], [[0, 1, 0], [1, 1, 0], [0, 1, -1], [1, 1, -1]]);
    }

    #[test]
    fn mesh_builder_matches_mesher_encoding() {
        let model = resolved_from(CUBE_MODEL);
        let mut rects = BTreeMap::new();
        rects.insert("blocks/stone".to_string(), [0u16, 0, 16, 16]);
        rects.insert("missingno".to_string(), [0u16, 0, 16, 16]);
        let atlas = AtlasIndex {
            rects,
            width: 16,
            height: 16,
            skipped: Vec::new(),
        };
        let mesh = build_block_mesh(&model, &ModelRotation::IDENTITY, &atlas, [0.0, 0.0, 0.0]);
        assert_eq!(mesh.vertices.len(), 16); // 4 quads
        assert_eq!(mesh.indices.len(), 24);
        assert_eq!(&mesh.indices[0..6], &[0, 1, 2, 0, 2, 3]);
        assert_eq!(mesh.vertices[0].light, [0, 15]);
        assert_eq!(mesh.vertices[0].color, [255, 255, 255, 255]);
        // Full-sprite rect maps corners to the atlas rect edges
        // (AtlasIndex insets UVs by half a texel: 0.5/16 and
        // 15.5/16 of 65535).
        assert!(mesh
            .vertices
            .iter()
            .any(|v| v.uv[0] <= 2050 && v.uv[1] <= 2050));
        assert!(mesh
            .vertices
            .iter()
            .any(|v| v.uv[0] >= 63480 && v.uv[1] >= 63480));
        // Offset translates positions.
        let quads = build_quads(&model, &ModelRotation::IDENTITY);
        let moved = quads_to_mesh(&quads, &atlas, [10.0, 64.0, -3.0]);
        assert!(moved
            .vertices
            .iter()
            .all(|v| (-3.0..=11.0).contains(&v.pos[2]) && (64.0..=65.0).contains(&v.pos[1])));
    }

    #[test]
    fn load_from_temp_tree() {
        let base = std::env::temp_dir().join(format!(
            "mc189-block-models-test-{}-load",
            std::process::id()
        ));
        let mc = base.join("assets/minecraft");
        std::fs::create_dir_all(mc.join("blockstates")).unwrap();
        std::fs::create_dir_all(mc.join("models/block")).unwrap();
        std::fs::write(
            mc.join("blockstates/stone.json"),
            r##"{"variants": {"": {"model": "block/cube_all"}}}"##,
        )
        .unwrap();
        std::fs::write(
            mc.join("models/block/cube.json"),
            r##"{"parent": "block/cube_all"}"##,
        )
        .unwrap();
        std::fs::write(mc.join("models/block/cube_all.json"), CUBE_MODEL).unwrap();
        std::fs::write(mc.join("models/block/broken.json"), "{nope").unwrap();

        let set = BlockModelSet::load_from_prepared(&base).unwrap();
        assert_eq!(set.blockstate_count(), 1);
        assert_eq!(set.model_count(), 2);
        assert_eq!(
            set.errors.len(),
            1,
            "broken.json collected: {:?}",
            set.errors
        );
        let quads = set.build_quads("stone", "").unwrap();
        assert_eq!(quads.len(), 4);
        assert!(set.model("cube_all").is_some());
        assert!(set.model("block/cube_all").is_some());
        // Meta fallback: single-variant blockstate.
        assert_eq!(
            set.variant_for_meta("stone", 3).unwrap().model,
            "block/cube_all"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn loaded_set_shares_element_lists_and_face_textures() {
        let base = std::env::temp_dir().join(format!(
            "mc189-block-models-test-{}-dedup",
            std::process::id()
        ));
        let mc = base.join("assets/minecraft");
        std::fs::create_dir_all(mc.join("blockstates")).unwrap();
        std::fs::create_dir_all(mc.join("models/block")).unwrap();
        std::fs::write(
            mc.join("blockstates/stone.json"),
            r##"{"variants": {"": {"model": "block/cube_all"}}}"##,
        )
        .unwrap();
        std::fs::write(mc.join("models/block/cube_all.json"), CUBE_MODEL).unwrap();
        // Child inherits elements wholesale from cube_all.
        std::fs::write(
            mc.join("models/block/child.json"),
            r##"{"parent": "block/cube_all", "textures": {"all": "blocks/stone"}}"##,
        )
        .unwrap();
        // Twin authors byte-identical elements of its own.
        std::fs::write(mc.join("models/block/twin.json"), CUBE_MODEL).unwrap();

        let set = BlockModelSet::load_from_prepared(&base).unwrap();
        let parent = set.model("cube_all").unwrap();
        let child = set.model("child").unwrap();
        let twin = set.model("twin").unwrap();
        assert!(
            Arc::ptr_eq(&parent.elements, &child.elements),
            "inherited list shared"
        );
        assert!(
            Arc::ptr_eq(&parent.elements, &twin.elements),
            "identical authored list shared"
        );
        // All four faces authored "#all": one shared allocation,
        // also shared with the twin's faces.
        let mut tex_ptrs: HashSet<*const str> = HashSet::new();
        for el in parent.elements.iter() {
            for (_, face) in &el.faces {
                tex_ptrs.insert(Arc::as_ptr(&face.texture));
            }
        }
        assert_eq!(tex_ptrs.len(), 1, "one interned texture allocation");
        let twin_face = &twin.elements[0].faces[0].1;
        assert_eq!(
            Arc::as_ptr(&twin_face.texture),
            *tex_ptrs.iter().next().unwrap()
        );
        // Baking is unaffected by sharing.
        assert_eq!(
            build_quads(parent, &ModelRotation::IDENTITY),
            build_quads(child, &ModelRotation::IDENTITY)
        );
        assert_eq!(
            build_quads(parent, &ModelRotation::IDENTITY),
            build_quads(twin, &ModelRotation::IDENTITY)
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    // -- Real-tree smoke --------------------------------------------------

    fn real_tree_set() -> Option<BlockModelSet> {
        let root: PathBuf = match std::env::var_os("CASCADE_ASSETS") {
            Some(v) if !v.is_empty() => PathBuf::from(v),
            _ => Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-assets/vanilla-1.8.9"),
        };
        let mc = root.join("assets/minecraft");
        if !mc.join("blockstates").is_dir() {
            return None; // soft-skip: no runtime assets on this machine
        }
        Some(BlockModelSet::load_from_prepared(&root).unwrap())
    }

    #[test]
    fn real_tree_smoke_counts_and_spots() {
        let Some(set) = real_tree_set() else {
            return;
        };
        assert_eq!(set.blockstate_count(), 340, "errors: {:?}", set.errors);
        assert!(
            set.model_count() > 300,
            "expected >300 models, got {} (errors: {})",
            set.model_count(),
            set.errors.len()
        );
        assert!(
            set.errors.is_empty(),
            "vanilla tree should load clean: {:?}",
            &set.errors[..set.errors.len().min(5)]
        );

        // Every variant's model resolves; identity bake never panics.
        let mut total_quads = 0usize;
        for (name, def) in &set.blockstates {
            assert!(
                !def.multipart_unsupported,
                "{name}: multipart in 1.8.9 tree"
            );
            for entry in &def.variants {
                for r in &entry.refs {
                    assert!(
                        set.model(&r.model).is_some(),
                        "{name} variant {} references missing model {}",
                        entry.key,
                        r.model
                    );
                }
            }
        }
        for model in set.models.values() {
            total_quads += build_quads(model, &ModelRotation::IDENTITY).len();
        }
        assert!(total_quads > 3000, "total baked quads {total_quads}");

        // oak_stairs rotation variants.
        let r = set
            .variant_for_key("oak_stairs", "facing=south,half=top,shape=straight")
            .unwrap();
        assert_eq!((r.x_deg, r.y_deg, r.uvlock), (180.0, 90.0, true));
        let quads = set
            .build_quads("oak_stairs", "facing=south,half=top,shape=straight")
            .unwrap();
        assert!(quads.len() >= 10, "stairs quads {}", quads.len());
        // Top-half stairs still span the full block height (top
        // slab now at y 8..16, hanging step below), flipped vs the
        // bottom-half shape: some quad lies entirely in y >= 0.5
        // and some corner touches y == 0.
        let all_y: Vec<f32> = quads
            .iter()
            .flat_map(|q| q.positions)
            .map(|p| p[1])
            .collect();
        let y_max = all_y.iter().copied().fold(f32::MIN, f32::max);
        let y_min = all_y.iter().copied().fold(f32::MAX, f32::min);
        assert!(
            approx(y_max, 1.0) && approx(y_min, 0.0),
            "top-half stairs span full height flipped (min {y_min}, max {y_max})"
        );
        assert!(
            quads
                .iter()
                .any(|q| q.positions.iter().all(|p| p[1] >= 0.5 - 1e-5)),
            "flipped base slab occupies the top half"
        );

        // Slab: bottom half only.
        let quads = set
            .build_quads("stone_slab", "half=bottom")
            .unwrap_or_else(|_| set.build_quads("double_stone_slab", "half=bottom").unwrap());
        assert!(quads
            .iter()
            .flat_map(|q| q.positions)
            .all(|p| p[1] <= 0.5 + 1e-5));

        // Fence: some fence blockstate builds poster elements.
        let fence = set
            .blockstates
            .keys()
            .find(|k| k.contains("fence") && !k.contains("gate"))
            .expect("a fence blockstate");
        let def = set.blockstate(fence).unwrap();
        let key = def.variants[0].key.clone();
        assert!(!set.build_quads(fence, &key).unwrap().is_empty());

        // Torch: 6 faces, shade=false, no cullface, no tint.
        let def = set.blockstate("torch").expect("torch blockstate");
        let key = def
            .variants
            .iter()
            .find(|e| e.props.is_empty() || e.key.contains("facing=up"))
            .map(|e| e.key.clone())
            .unwrap_or_default();
        let quads = set.build_quads("torch", &key).unwrap();
        assert_eq!(quads.len(), 6, "torch faces");
        assert!(quads
            .iter()
            .all(|q| !q.shade && q.cull_dir.is_none() && q.tintindex.is_none()));

        // Plant (tallgrass): rescaled cross stays inside the block.
        let def = set.blockstate("tall_grass").expect("tall_grass blockstate");
        let key = def.variants[0].key.clone();
        let quads = set.build_quads("tall_grass", &key).unwrap();
        assert!(!quads.is_empty());
        for q in &quads {
            for p in q.positions {
                assert!(
                    p.iter().all(|c| (-1e-4..=1.0 + 1e-4).contains(c)),
                    "tallgrass corner escaped block: {p:?}"
                );
            }
        }

        // Grass: overlay side faces carry tintindex 0.
        let quads = set.build_quads("grass", "snowy=false").unwrap();
        assert!(
            quads.iter().any(|q| q.tintindex == Some(0)),
            "grass tint hook present"
        );
    }

    #[test]
    fn real_tree_element_and_texture_dedup_counts() {
        let Some(set) = real_tree_set() else {
            return;
        };
        let total_elements: usize = set.models.values().map(|m| m.elements.len()).sum();
        let mut unique_lists: HashSet<usize> = HashSet::new();
        let mut unique_elements = 0usize;
        let mut total_faces = 0usize;
        let mut unique_textures: HashSet<*const str> = HashSet::new();
        for model in set.models.values() {
            if unique_lists.insert(Arc::as_ptr(&model.elements) as *const () as usize) {
                unique_elements += model.elements.len();
            }
            for el in model.elements.iter() {
                total_faces += el.faces.len();
                for (_, face) in &el.faces {
                    unique_textures.insert(Arc::as_ptr(&face.texture));
                }
            }
        }
        eprintln!(
            "model-set dedup: models={} elements={total_elements} unique_lists={} \
             unique_elements={unique_elements} faces={total_faces} unique_face_textures={}",
            set.models.len(),
            unique_lists.len(),
            unique_textures.len()
        );
        assert!(total_elements > 1000, "vanilla tree element count");
        assert!(
            unique_lists.len() * 2 < total_elements,
            "element lists collapse: {} unique of {total_elements}",
            unique_lists.len()
        );
        assert!(total_faces > 1000, "vanilla tree face count");
        assert!(
            unique_textures.len() * 10 < total_faces,
            "face textures interned: {} unique of {total_faces}",
            unique_textures.len()
        );
    }
}
