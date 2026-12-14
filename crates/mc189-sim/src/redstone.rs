//! Abstract redstone power model (1.8.9 behavioural spec, Agent 19 in
//! `RESEARCH.md`), over a sparse grid of cells — *not* real block shapes.
//!
//! Documented simplifications (deliberate; the differential QC matrix is a
//! later TESTING-backlog item):
//! * No dust support/shape rules: a dust cell exists where placed. Wire
//!   adjacency is a fixed table (see [`PowerGrid::recompute_dust`]):
//!   horizontal = cost 1 dust-to-dust, first cell from a source is free;
//!   step-down and step-up corners = cost 1 each (RN16 fix);
//!   dust on top of a block reads that block's *strong* power.
//! * Strong/weak table is simplified: repeaters/comparators strongly power
//!   the cell they point into; a redstone block strongly powers adjacent
//!   opaque cells; lever/button/torch/plate/daylight only *weakly* power
//!   adjacent opaque cells (but a source directly adjacent to dust feeds
//!   the dust itself at full strength). Strong power implies weak power
//!   for mechanism activation. Weak power activates mechanisms but never
//!   relays through an opaque block to dust beyond it.
//! * Scheduled-tick order is `(time, prio, seq)` ascending — the tie-break
//!   is UNVERIFIED (RESEARCH unknown P0); lower `prio` wins.
//! * Repeater lock is only sampled at evaluation time; an output already
//!   scheduled still applies at its due time (stale-output simplification).
//! * Piston quasi-connectivity is simplified to "own cell or cell above";
//!   extension is immediate on recompute (no head/block-motion timing).
//!   [`piston_can_move`] is a pure helper outside the grid.
//! * Torch input is the cell below the torch only. Burnout: >8 flips in a
//!   60 gt window burns the torch out until [`RedstoneSim::poke`].
//! * 1.8.9 guards honoured: no observers, no manual dust dots, no
//!   pushable tile entities. Vanilla "stuck dust" locational quirks are
//!   not modelled: [`PowerGrid::recompute_dust`] floods from scratch.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};

/// A grid position `(x, y, z)`.
pub type Pos = (i32, i32, i32);

fn add(a: Pos, b: (i32, i32, i32)) -> Pos {
    (a.0 + b.0, a.1 + b.1, a.2 + b.2)
}

/// The six face directions. For repeaters/comparators/pistons, `facing`
/// is the output/front direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dir {
    North,
    South,
    East,
    West,
    Up,
    Down,
}

impl Dir {
    pub const ALL: [Dir; 6] = [
        Dir::North,
        Dir::South,
        Dir::East,
        Dir::West,
        Dir::Up,
        Dir::Down,
    ];
    pub const HORIZONTAL: [Dir; 4] = [Dir::North, Dir::South, Dir::East, Dir::West];

    pub fn offset(self) -> (i32, i32, i32) {
        match self {
            Dir::North => (0, 0, -1),
            Dir::South => (0, 0, 1),
            Dir::East => (1, 0, 0),
            Dir::West => (-1, 0, 0),
            Dir::Up => (0, 1, 0),
            Dir::Down => (0, -1, 0),
        }
    }

    pub fn opposite(self) -> Dir {
        match self {
            Dir::North => Dir::South,
            Dir::South => Dir::North,
            Dir::East => Dir::West,
            Dir::West => Dir::East,
            Dir::Up => Dir::Down,
            Dir::Down => Dir::Up,
        }
    }

    /// Left/right neighbours of a facing direction. Vertical facings fall
    /// back to West/East (documented simplification; vanilla devices are
    /// horizontal).
    pub fn sides(self) -> (Dir, Dir) {
        match self {
            Dir::North => (Dir::West, Dir::East),
            Dir::South => (Dir::East, Dir::West),
            Dir::East => (Dir::North, Dir::South),
            Dir::West => (Dir::South, Dir::North),
            Dir::Up | Dir::Down => (Dir::West, Dir::East),
        }
    }
}

/// Cell in front of `pos` relative to `dir`.
pub fn step(pos: Pos, dir: Dir) -> Pos {
    add(pos, dir.offset())
}
pub fn behind(pos: Pos, facing: Dir) -> Pos {
    add(pos, facing.opposite().offset())
}

/// Simple power sources. Strength 15 when on (torch/lever/redstone
/// block), variable for button/plate/daylight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceKind {
    Lever,
    Button,
    Torch,
    RedstoneBlock,
    DaylightSensor,
    PressurePlate,
}

/// Comparator mode: compare (default) or subtract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ComparatorMode {
    Compare,
    Subtract,
}

/// One grid cell. Absence from [`PowerGrid::cells`] means air/empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cell {
    /// Redstone dust; `power` is rewritten by every recompute.
    /// Connections are implicit in the simplified adjacency table.
    Dust {
        power: u8,
    },
    /// Lever/button/torch/redstone block/daylight sensor/plate.
    Source {
        kind: SourceKind,
        strength: u8,
    },
    /// Delay is `delay_ticks` game ticks: 2/4/6/8 (setting 1..=4 × 2).
    /// Output is hard 15 when on. `locked` mirrors a side-lock input.
    Repeater {
        facing: Dir,
        delay_ticks: u8,
        locked: bool,
        output: u8,
    },
    Comparator {
        facing: Dir,
        mode: ComparatorMode,
        output: u8,
    },
    Piston {
        facing: Dir,
        extended: bool,
        sticky: bool,
    },
    Lamp {
        powered: bool,
    },
    Door {
        powered: bool,
    },
    Dispenser {
        powered: bool,
    },
    Dropper {
        powered: bool,
    },
    /// `pitch` is 0..=24 and wraps.
    NoteBlock {
        pitch: u8,
        powered: bool,
    },
    /// Generic mechanism sink (fallback for unlisted devices).
    Mechanism {
        powered: bool,
    },
    /// Fully opaque solid block: can be weakly/strongly powered and
    /// relay *strong* power to adjacent dust/mechanisms.
    Opaque,
    /// Transparent solid (glass etc.): never relays, never powered.
    Transparent,
}

impl Cell {
    pub fn dust() -> Cell {
        Cell::Dust { power: 0 }
    }
    pub fn source(kind: SourceKind, strength: u8) -> Cell {
        Cell::Source {
            kind,
            strength: strength.min(15),
        }
    }
    pub fn lever(on: bool) -> Cell {
        Cell::source(SourceKind::Lever, if on { 15 } else { 0 })
    }
    pub fn button(strength: u8) -> Cell {
        Cell::source(SourceKind::Button, strength)
    }
    pub fn torch(on: bool) -> Cell {
        Cell::source(SourceKind::Torch, if on { 15 } else { 0 })
    }
    pub fn redstone_block() -> Cell {
        Cell::source(SourceKind::RedstoneBlock, 15)
    }
    pub fn daylight_sensor(amount: u8) -> Cell {
        Cell::source(SourceKind::DaylightSensor, amount)
    }
    pub fn pressure_plate(strength: u8) -> Cell {
        Cell::source(SourceKind::PressurePlate, strength)
    }
    /// `delay_setting` 1..=4 (clamped); delay = setting × 2 gt.
    pub fn repeater(facing: Dir, delay_setting: u8) -> Cell {
        Cell::repeater_with_delay(facing, delay_setting.clamp(1, 4) * 2)
    }
    /// `delay_ticks` is snapped to the nearest of 2/4/6/8.
    pub fn repeater_with_delay(facing: Dir, delay_ticks: u8) -> Cell {
        let delay_ticks = if delay_ticks <= 2 {
            2
        } else if delay_ticks <= 4 {
            4
        } else if delay_ticks <= 6 {
            6
        } else {
            8
        };
        Cell::Repeater {
            facing,
            delay_ticks,
            locked: false,
            output: 0,
        }
    }
    pub fn comparator(facing: Dir, mode: ComparatorMode) -> Cell {
        Cell::Comparator {
            facing,
            mode,
            output: 0,
        }
    }
    pub fn piston(facing: Dir, sticky: bool) -> Cell {
        Cell::Piston {
            facing,
            extended: false,
            sticky,
        }
    }
    pub fn lamp() -> Cell {
        Cell::Lamp { powered: false }
    }
    pub fn door() -> Cell {
        Cell::Door { powered: false }
    }
    pub fn dispenser() -> Cell {
        Cell::Dispenser { powered: false }
    }
    pub fn dropper() -> Cell {
        Cell::Dropper { powered: false }
    }
    pub fn note_block(pitch: u8) -> Cell {
        Cell::NoteBlock {
            pitch: wrap_pitch(pitch),
            powered: false,
        }
    }
    pub fn mechanism() -> Cell {
        Cell::Mechanism { powered: false }
    }
    pub fn opaque() -> Cell {
        Cell::Opaque
    }
    pub fn glass() -> Cell {
        Cell::Transparent
    }

    /// Repeater setting 1..=4 derived from `delay_ticks`.
    pub fn repeater_delay_setting(&self) -> Option<u8> {
        match self {
            Cell::Repeater { delay_ticks, .. } => Some((delay_ticks / 2).clamp(1, 4)),
            _ => None,
        }
    }

    pub fn is_mechanism(&self) -> bool {
        matches!(
            self,
            Cell::Lamp { .. }
                | Cell::Door { .. }
                | Cell::Dispenser { .. }
                | Cell::Dropper { .. }
                | Cell::NoteBlock { .. }
                | Cell::Mechanism { .. }
                | Cell::Piston { .. }
        )
    }
}

/// Sparse block-face grid plus the wire/strong/weak power model.
#[derive(Debug, Clone, Default)]
pub struct PowerGrid {
    pub cells: HashMap<Pos, Cell>,
}

impl PowerGrid {
    pub fn new() -> PowerGrid {
        PowerGrid {
            cells: HashMap::new(),
        }
    }

    pub fn insert(&mut self, pos: Pos, cell: Cell) -> Option<Cell> {
        self.cells.insert(pos, cell)
    }

    pub fn get(&self, pos: Pos) -> Option<&Cell> {
        self.cells.get(&pos)
    }

    pub fn get_mut(&mut self, pos: Pos) -> Option<&mut Cell> {
        self.cells.get_mut(&pos)
    }

    pub fn remove(&mut self, pos: Pos) -> Option<Cell> {
        self.cells.remove(&pos)
    }

    /// Set the strength of a [`Cell::Source`] at `pos`; false if absent
    /// or not a source.
    pub fn set_source_strength(&mut self, pos: Pos, strength: u8) -> bool {
        match self.cells.get_mut(&pos) {
            Some(Cell::Source { strength: s, .. }) => {
                *s = strength.min(15);
                true
            }
            _ => false,
        }
    }

    /// Current stored dust power at `pos` (0 if not dust).
    pub fn dust_power_at(&self, pos: Pos) -> u8 {
        match self.get(pos) {
            Some(Cell::Dust { power }) => *power,
            _ => 0,
        }
    }

    /// Strong power *received by* the cell at `pos`: max over neighbours
    /// that strongly emit into it — a repeater/comparator pointing into
    /// `pos`, or an adjacent redstone block (simplified table, see the
    /// module docs). Lever/torch/button/plate/daylight do not strongly
    /// power neighbouring opaque cells in this model.
    pub fn strong_power_at(&self, pos: Pos) -> u8 {
        let mut best = 0u8;
        for dir in Dir::ALL {
            let n = step(pos, dir);
            match self.get(n) {
                Some(Cell::Repeater { facing, output, .. })
                | Some(Cell::Comparator { facing, output, .. })
                    if *facing == dir.opposite() =>
                {
                    best = best.max(*output);
                }
                Some(Cell::Source {
                    kind: SourceKind::RedstoneBlock,
                    strength,
                }) => best = best.max(*strength),
                _ => {}
            }
        }
        best
    }

    /// Weak power *received by* the cell at `pos`: max over adjacent
    /// sources, repeaters/comparators pointing in, and strongly-powered
    /// opaque neighbours (strong implies weak). Dust does not weakly
    /// power an adjacent block in this model.
    pub fn weak_power_at(&self, pos: Pos) -> u8 {
        self.weak_power_at_excluding(pos, None)
    }

    fn weak_power_at_excluding(&self, pos: Pos, exclude: Option<Pos>) -> u8 {
        let mut best = 0u8;
        for dir in Dir::ALL {
            let n = step(pos, dir);
            if Some(n) == exclude {
                continue;
            }
            match self.get(n) {
                Some(Cell::Source { strength, .. }) => best = best.max(*strength),
                Some(Cell::Repeater { facing, output, .. })
                | Some(Cell::Comparator { facing, output, .. })
                    if *facing == dir.opposite() =>
                {
                    best = best.max(*output);
                }
                Some(Cell::Opaque) => best = best.max(self.strong_power_at(n)),
                _ => {}
            }
        }
        best
    }

    /// Power a device *behind/at* `pos` reads from that cell: dust
    /// power, source strength, device output, or — for an opaque cell —
    /// its weakly received power (which includes strong).
    pub fn read_power(&self, pos: Pos) -> u8 {
        self.read_power_excluding(pos, None)
    }

    fn read_power_excluding(&self, pos: Pos, exclude: Option<Pos>) -> u8 {
        match self.get(pos) {
            Some(Cell::Dust { power }) => *power,
            Some(Cell::Source { strength, .. }) => *strength,
            Some(Cell::Repeater { output, .. }) => *output,
            Some(Cell::Comparator { output, .. }) => *output,
            Some(Cell::Opaque) => self.weak_power_at_excluding(pos, exclude),
            _ => 0,
        }
    }

    /// Contribution of neighbour cell `n` to a dust cell at the given
    /// step cost (1 in every direction). A source feeds
    /// the first dust cell at full strength horizontally (cost applied
    /// as `strength - (cost - 1)`); dust loses `cost`; an opaque cell
    /// relays only its strong power, at full value.
    fn dust_contrib(&self, n: Pos, step_cost: u8) -> u8 {
        match self.get(n) {
            Some(Cell::Source { strength, .. }) => {
                strength.saturating_sub(step_cost.saturating_sub(1))
            }
            Some(Cell::Dust { power }) => power.saturating_sub(step_cost),
            Some(Cell::Opaque) => self.strong_power_at(n),
            _ => 0,
        }
    }

    /// Candidate power for the dust cell at `pos` from all neighbours.
    fn dust_candidate(&self, pos: Pos) -> u8 {
        let mut best = 0u8;
        // Directional emitters (repeater/comparator) pointing into pos,
        // from any of the six sides.
        for dir in Dir::ALL {
            let n = step(pos, dir);
            match self.get(n) {
                Some(Cell::Repeater { facing, output, .. })
                | Some(Cell::Comparator { facing, output, .. })
                    if *facing == dir.opposite() =>
                {
                    best = best.max(*output);
                }
                _ => {}
            }
        }
        // Horizontal neighbours (cost 1).
        for dir in Dir::HORIZONTAL {
            best = best.max(self.dust_contrib(step(pos, dir), 1));
        }
        // Step-down feeders: one up + horizontal (cost 1, down-corner).
        let up: Pos = (pos.0, pos.1 + 1, pos.2);
        for dir in Dir::HORIZONTAL {
            let o = dir.offset();
            let n = (up.0 + o.0, up.1, up.2 + o.2);
            best = best.max(self.dust_contrib(n, 1));
        }
        // Step-up feeders: one down + horizontal (cost 1, same as every
        // other wire-to-wire step — RN16: −2 was a systematic deviation).
        let down: Pos = (pos.0, pos.1 - 1, pos.2);
        for dir in Dir::HORIZONTAL {
            let o = dir.offset();
            let n = (down.0 + o.0, down.1, down.2 + o.2);
            best = best.max(self.dust_contrib(n, 1));
        }
        // Dust directly on top of a block reads the block below:
        // a source below feeds full strength, an opaque below relays
        // only its strong power (weak never relays).
        best = best.max(match self.get(down) {
            Some(Cell::Source { strength, .. }) => *strength,
            Some(Cell::Opaque) => self.strong_power_at(down),
            _ => 0,
        });
        best
    }

    /// Flood-recompute all dust from scratch (monotone worklist to the
    /// fixpoint; powers only ever rise from 0, so this terminates).
    /// Mechanism `powered` flags are refreshed afterwards.
    pub fn recompute_dust(&mut self) {
        let mut queue: VecDeque<Pos> = VecDeque::new();
        let mut queued: HashSet<Pos> = HashSet::new();
        for (pos, cell) in self.cells.iter_mut() {
            if let Cell::Dust { power } = cell {
                *power = 0;
                queue.push_back(*pos);
                queued.insert(*pos);
            }
        }
        while let Some(pos) = queue.pop_front() {
            queued.remove(&pos);
            let candidate = self.dust_candidate(pos);
            let current = self.dust_power_at(pos);
            if candidate > current {
                if let Some(Cell::Dust { power }) = self.cells.get_mut(&pos) {
                    *power = candidate;
                }
                // Enqueue dust cells this cell can feed: horizontal,
                // step-up, step-down and directly above neighbours.
                let mut neighbours: Vec<Pos> = Vec::with_capacity(13);
                for dir in Dir::HORIZONTAL {
                    neighbours.push(step(pos, dir));
                    let o = dir.offset();
                    neighbours.push((pos.0 + o.0, pos.1 + 1, pos.2 + o.2));
                    neighbours.push((pos.0 + o.0, pos.1 - 1, pos.2 + o.2));
                }
                neighbours.push((pos.0, pos.1 + 1, pos.2));
                for n in neighbours {
                    if matches!(self.get(n), Some(Cell::Dust { .. })) && !queued.contains(&n) {
                        queue.push_back(n);
                        queued.insert(n);
                    }
                }
            }
        }
        self.recompute_mechanisms();
    }

    /// Recompute dust, then mechanism `powered` flags.
    pub fn recompute(&mut self) {
        self.recompute_dust();
    }

    fn mechanism_input_at(&self, pos: Pos, exclude: Option<Pos>) -> u8 {
        let mut best = 0u8;
        for dir in Dir::ALL {
            let n = step(pos, dir);
            if Some(n) == exclude {
                continue;
            }
            best = best.max(match self.get(n) {
                Some(Cell::Dust { power }) => *power,
                Some(Cell::Source { strength, .. }) => *strength,
                Some(Cell::Repeater { facing, output, .. })
                | Some(Cell::Comparator { facing, output, .. })
                    if *facing == dir.opposite() =>
                {
                    *output
                }
                // Weak (incl. strong-implies-weak) power of a neighbouring
                // opaque block activates mechanisms.
                Some(Cell::Opaque) => self.weak_power_at(n),
                _ => 0,
            });
        }
        best
    }

    /// Refresh `powered` on lamp/door/dispenser/dropper/note-block/
    /// generic mechanisms, and `extended` on pistons. Pistons use the
    /// simplified quasi-connectivity rule: own cell or the cell above.
    pub fn recompute_mechanisms(&mut self) {
        let positions: Vec<Pos> = self.cells.keys().copied().collect();
        for pos in positions {
            let is_piston = matches!(self.get(pos), Some(Cell::Piston { .. }));
            let mut input = self.mechanism_input_at(pos, None);
            if is_piston {
                let above: Pos = (pos.0, pos.1 + 1, pos.2);
                input = input.max(self.mechanism_input_at(above, Some(pos)));
            }
            let powered = input > 0;
            match self.cells.get_mut(&pos) {
                Some(Cell::Lamp { powered: p })
                | Some(Cell::Door { powered: p })
                | Some(Cell::Dispenser { powered: p })
                | Some(Cell::Dropper { powered: p })
                | Some(Cell::Mechanism { powered: p }) => *p = powered,
                Some(Cell::NoteBlock { powered: p, .. }) => *p = powered,
                Some(Cell::Piston { extended, .. }) => *extended = powered,
                _ => {}
            }
        }
    }

    /// Update a repeater's `locked` flag from its side inputs.
    pub fn refresh_repeater_lock(&mut self, pos: Pos) {
        let facing = match self.get(pos) {
            Some(Cell::Repeater { facing, .. }) => *facing,
            _ => return,
        };
        let (l, r) = facing.sides();
        let locked = self.read_power(step(pos, l)) > 0 || self.read_power(step(pos, r)) > 0;
        if let Some(Cell::Repeater { locked: lk, .. }) = self.cells.get_mut(&pos) {
            *lk = locked;
        }
    }
}

/// Container readout for comparators:
/// `floor(1 + 14 * sum(count/max_stack) / N)` over *all* `N` slots
/// (empty slots count in `N`). Empty slot list reads 0. A slot with
/// `max_stack == 0` contributes 0.
pub fn container_power(slots: &[(u8, u8)]) -> u8 {
    if slots.is_empty() {
        return 0;
    }
    let mut sum_ratio = 0.0f64;
    for &(count, max_stack) in slots {
        if max_stack > 0 {
            sum_ratio += count as f64 / max_stack as f64;
        }
    }
    // Vanilla: a container holding nothing reads 0 (the +1 term only
    // applies when sum > 0) — RN16 S2 fix.
    if sum_ratio == 0.0 {
        return 0;
    }
    let v = 1.0 + 14.0 * sum_ratio / slots.len() as f64;
    (v + 1e-9).floor().clamp(0.0, 15.0) as u8
}

/// Simplified block classes for the piston/note-block helpers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockClass {
    Air,
    Stone,
    Dirt,
    /// Never movable (push or pull).
    Obsidian,
    Bedrock,
    EnchantingTable,
    EndFrame,
    CommandBlock,
    /// Any block carrying an inventory/tile entity: never movable.
    TileEntity,
    GoldBlock,
    Sand,
    Gravel,
    Glass,
    Wood,
    WoodPlank,
    OtherSolid,
}

impl BlockClass {
    pub fn is_immovable(&self) -> bool {
        matches!(
            self,
            BlockClass::Obsidian
                | BlockClass::Bedrock
                | BlockClass::EnchantingTable
                | BlockClass::EndFrame
                | BlockClass::CommandBlock
                | BlockClass::TileEntity
        )
    }
    pub fn is_air(&self) -> bool {
        matches!(self, BlockClass::Air)
    }
}

/// Whether a piston can push the line of blocks in front of it.
/// `line` is ordered from the piston face outward; `Air` entries are
/// ignored. Limit: at most 12 solid blocks, none immovable
/// (obsidian/bedrock/enchanting table/end frame/command block/tile
/// entity). Sticky pistons push by the same rule.
pub fn piston_can_move(line: &[BlockClass]) -> bool {
    let solid = line.iter().filter(|b| !b.is_air()).count();
    solid <= 12 && line.iter().all(|b| !b.is_immovable())
}

/// Sticky-piston pull: exactly one block — the first (adjacent to the
/// piston face) — is pulled, and only if it exists and is movable.
pub fn piston_sticky_pull(line: &[BlockClass]) -> Option<BlockClass> {
    match line.first() {
        Some(&b) if !b.is_air() && !b.is_immovable() => Some(b),
        _ => None,
    }
}

/// Whether a sticky piston can pull a single block.
pub fn piston_can_pull(sticky: bool, block: BlockClass) -> bool {
    sticky && !block.is_air() && !block.is_immovable()
}

/// Note-block instrument selected by the block below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Instrument {
    Harp,
    Bass,
    Snare,
    Hat,
    Bell,
}

pub fn instrument(below: BlockClass) -> Instrument {
    match below {
        BlockClass::GoldBlock => Instrument::Bell,
        BlockClass::Sand | BlockClass::Gravel => Instrument::Snare,
        BlockClass::Glass => Instrument::Hat,
        BlockClass::Wood | BlockClass::WoodPlank => Instrument::Bass,
        _ => Instrument::Harp,
    }
}

/// Wrap a note-block pitch into 0..=24.
pub fn wrap_pitch(pitch: u8) -> u8 {
    pitch % 25
}

/// Next pitch after a click, wrapping 24 → 0.
pub fn next_pitch(pitch: u8) -> u8 {
    ((pitch as u16 + 1) % 25) as u8
}

/// One scheduled tick action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduledAction {
    /// (Re)evaluate a repeater's input/lock at its due time.
    RepeaterEvaluate {
        pos: Pos,
    },
    /// Apply a repeater output value (fires `delay_ticks` after the
    /// evaluation that scheduled it).
    RepeaterOutput {
        pos: Pos,
        value: u8,
    },
    /// (Re)evaluate a comparator (output applies 1 gt later).
    ComparatorEvaluate {
        pos: Pos,
    },
    ComparatorOutput {
        pos: Pos,
        value: u8,
    },
    /// (Re)evaluate a torch (flip applies 1 gt later).
    TorchEvaluate {
        pos: Pos,
    },
    TorchFlip {
        pos: Pos,
        on: bool,
    },
}

/// A queued tick. Ordering (for the max-heap) is ascending
/// `(time, prio, seq)`: earliest first, lower `prio` first, then
/// insertion sequence. The tie-break is unverified (P0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scheduled {
    pub time: u64,
    pub prio: u8,
    pub seq: u64,
    pub action: ScheduledAction,
}

impl Ord for Scheduled {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .time
            .cmp(&self.time)
            .then_with(|| other.prio.cmp(&self.prio))
            .then_with(|| other.seq.cmp(&self.seq))
    }
}

impl PartialOrd for Scheduled {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Per-torch burnout bookkeeping, kept outside the grid.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TorchState {
    pub burnt: bool,
    /// Game ticks at which this torch flipped, ascending.
    pub toggles: VecDeque<u64>,
}

/// Default priority stamped on internally scheduled device actions.
pub const DEFAULT_PRIO: u8 = 0;
/// Burnout window / threshold: more than 8 flips within 60 gt burns out.
pub const TORCH_BURNOUT_WINDOW: u64 = 60;
pub const TORCH_BURNOUT_MAX_TOGGLES: usize = 8;

/// Game-tick simulation wrapper around a [`PowerGrid`]: owns the
/// scheduled-tick queue, comparator containers and torch states.
#[derive(Debug, Default)]
pub struct RedstoneSim {
    pub gt: u64,
    pub grid: PowerGrid,
    pub queue: BinaryHeap<Scheduled>,
    /// Comparator container contents by block position:
    /// `(count, max_stack)` per slot. Takes precedence over
    /// [`PowerGrid::read_power`] for a comparator's back cell.
    pub containers: HashMap<Pos, Vec<(u8, u8)>>,
    torch_states: HashMap<Pos, TorchState>,
    next_seq: u64,
}

impl RedstoneSim {
    pub fn new(grid: PowerGrid) -> RedstoneSim {
        RedstoneSim {
            gt: 0,
            grid,
            queue: BinaryHeap::new(),
            containers: HashMap::new(),
            torch_states: HashMap::new(),
            next_seq: 0,
        }
    }

    pub fn empty() -> RedstoneSim {
        RedstoneSim::new(PowerGrid::new())
    }

    pub fn set_container(&mut self, pos: Pos, slots: Vec<(u8, u8)>) {
        self.containers.insert(pos, slots);
    }

    pub fn schedule_at(&mut self, time: u64, prio: u8, action: ScheduledAction) {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.queue.push(Scheduled {
            time,
            prio,
            seq,
            action,
        });
    }

    pub fn schedule_in(&mut self, delay_gt: u64, prio: u8, action: ScheduledAction) {
        self.schedule_at(self.gt + delay_gt, prio, action);
    }

    pub fn is_torch_burnt(&self, pos: Pos) -> bool {
        self.torch_states.get(&pos).is_some_and(|s| s.burnt)
    }

    pub fn torch_toggle_count(&self, pos: Pos) -> usize {
        self.torch_states.get(&pos).map_or(0, |s| s.toggles.len())
    }

    /// Advance one game tick: `gt += 1`, then process every action due
    /// at or before the new `gt` in `(time, prio, seq)` order. Returns
    /// the actions processed, in order. Output changes recompute the
    /// grid and re-evaluate neighbouring devices (their own delays
    /// apply from the new `gt`).
    pub fn tick(&mut self) -> Vec<ScheduledAction> {
        self.gt += 1;
        let mut processed = Vec::new();
        while let Some(top) = self.queue.peek() {
            if top.time > self.gt {
                break;
            }
            let item = self.queue.pop().expect("peeked non-empty");
            self.apply(item.action.clone());
            processed.push(item.action);
        }
        processed
    }

    pub fn tick_n(&mut self, n: u64) -> Vec<ScheduledAction> {
        let mut all = Vec::new();
        for _ in 0..n {
            all.extend(self.tick());
        }
        all
    }

    fn apply(&mut self, action: ScheduledAction) {
        match action {
            ScheduledAction::RepeaterEvaluate { pos } => self.evaluate_repeater(pos),
            ScheduledAction::RepeaterOutput { pos, value } => {
                // RN16 S2: recheck lock at apply time — a side input that
                // asserted during the delay freezes the output instead of
                // letting the stale scheduled value land.
                self.grid.refresh_repeater_lock(pos);
                let locked = matches!(
                    self.grid.get(pos),
                    Some(Cell::Repeater { locked: true, .. })
                );
                if locked {
                    self.schedule_in(1, DEFAULT_PRIO, ScheduledAction::RepeaterEvaluate { pos });
                    return;
                }
                if let Some(Cell::Repeater { output, .. }) = self.grid.get_mut(pos) {
                    *output = value.min(15);
                }
                self.grid.recompute();
                self.refresh_around(pos);
            }
            ScheduledAction::ComparatorEvaluate { pos } => self.evaluate_comparator(pos),
            ScheduledAction::ComparatorOutput { pos, value } => {
                if let Some(Cell::Comparator { output, .. }) = self.grid.get_mut(pos) {
                    *output = value.min(15);
                }
                self.grid.recompute();
                self.refresh_around(pos);
            }
            ScheduledAction::TorchEvaluate { pos } => self.evaluate_torch(pos),
            ScheduledAction::TorchFlip { pos, on } => {
                self.apply_torch_flip(pos, on);
                self.grid.recompute();
                self.refresh_around(pos);
            }
        }
    }

    /// Re-evaluate neighbouring repeater/comparator/torch devices after
    /// an output change at `pos`.
    fn refresh_around(&mut self, pos: Pos) {
        let neighbours: Vec<Pos> = Dir::ALL.iter().map(|d| step(pos, *d)).collect();
        for n in neighbours {
            match self.grid.get(n).cloned() {
                Some(Cell::Repeater { .. }) => self.evaluate_repeater(n),
                Some(Cell::Comparator { .. }) => self.evaluate_comparator(n),
                Some(Cell::Source {
                    kind: SourceKind::Torch,
                    ..
                }) => self.evaluate_torch(n),
                _ => {}
            }
        }
    }

    /// Evaluate a repeater now: if either side is powered it is locked —
    /// the output freezes and evaluation retries in 1 gt. Otherwise, if
    /// the desired output (15 iff input > 0) differs, schedule it
    /// `delay_ticks` gt out. The input is read from the cell behind.
    pub fn evaluate_repeater(&mut self, pos: Pos) {
        let (facing, delay_ticks, output) = match self.grid.get(pos) {
            Some(Cell::Repeater {
                facing,
                delay_ticks,
                output,
                ..
            }) => (*facing, *delay_ticks, *output),
            _ => return,
        };
        self.grid.refresh_repeater_lock(pos);
        let locked = matches!(
            self.grid.get(pos),
            Some(Cell::Repeater { locked: true, .. })
        );
        if locked {
            self.schedule_in(1, DEFAULT_PRIO, ScheduledAction::RepeaterEvaluate { pos });
            return;
        }
        let input = self.grid.read_power(behind(pos, facing));
        let desired = if input > 0 { 15 } else { 0 };
        if desired != output {
            self.schedule_in(
                delay_ticks as u64,
                DEFAULT_PRIO,
                ScheduledAction::RepeaterOutput {
                    pos,
                    value: desired,
                },
            );
        }
    }

    /// Evaluate a comparator now (1 gt delay): back input vs. the
    /// stronger side input. Compare mode passes the back signal iff
    /// `back >= side`, else 0; subtract mode emits `back - side`.
    /// A registered container behind the comparator supplies the back
    /// signal via [`container_power`].
    pub fn evaluate_comparator(&mut self, pos: Pos) {
        let (facing, mode, output) = match self.grid.get(pos) {
            Some(Cell::Comparator {
                facing,
                mode,
                output,
            }) => (*facing, *mode, *output),
            _ => return,
        };
        let back_pos = behind(pos, facing);
        let back = match self.containers.get(&back_pos) {
            Some(slots) => container_power(slots),
            None => self.grid.read_power(back_pos),
        };
        let (l, r) = facing.sides();
        let side = self
            .grid
            .read_power(step(pos, l))
            .max(self.grid.read_power(step(pos, r)));
        let desired = match mode {
            ComparatorMode::Compare => {
                if back >= side {
                    back
                } else {
                    0
                }
            }
            ComparatorMode::Subtract => back.saturating_sub(side),
        };
        if desired != output {
            self.schedule_in(
                1,
                DEFAULT_PRIO,
                ScheduledAction::ComparatorOutput {
                    pos,
                    value: desired,
                },
            );
        }
    }

    fn torch_input(&self, torch_pos: Pos) -> u8 {
        let below: Pos = (torch_pos.0, torch_pos.1 - 1, torch_pos.2);
        match self.grid.get(below) {
            Some(Cell::Opaque) => self.grid.weak_power_at_excluding(below, Some(torch_pos)),
            _ => self.grid.read_power_excluding(below, Some(torch_pos)),
        }
    }

    /// Evaluate a torch now: it wants to be on iff the cell below is
    /// unpowered. A burnt torch never self-relights. A needed flip is
    /// scheduled 1 gt out.
    pub fn evaluate_torch(&mut self, pos: Pos) {
        let strength = match self.grid.get(pos) {
            Some(Cell::Source {
                kind: SourceKind::Torch,
                strength,
            }) => *strength,
            _ => return,
        };
        if self.is_torch_burnt(pos) {
            return;
        }
        let desired_on = self.torch_input(pos) == 0;
        if desired_on != (strength > 0) {
            self.schedule_in(
                1,
                DEFAULT_PRIO,
                ScheduledAction::TorchFlip {
                    pos,
                    on: desired_on,
                },
            );
        }
    }

    fn apply_torch_flip(&mut self, pos: Pos, on: bool) {
        if self.is_torch_burnt(pos) {
            self.grid.set_source_strength(pos, 0);
            return;
        }
        let current_on =
            matches!(self.grid.get(pos), Some(Cell::Source { strength, .. }) if *strength > 0);
        if current_on == on {
            return;
        }
        let gt = self.gt;
        let state = self.torch_states.entry(pos).or_default();
        while let Some(&t) = state.toggles.front() {
            if gt.saturating_sub(t) >= TORCH_BURNOUT_WINDOW {
                state.toggles.pop_front();
            } else {
                break;
            }
        }
        state.toggles.push_back(gt);
        if state.toggles.len() > TORCH_BURNOUT_MAX_TOGGLES {
            state.burnt = true;
        }
        let effective_on = on && !state.burnt;
        self.grid
            .set_source_strength(pos, if effective_on { 15 } else { 0 });
    }

    /// Click a note block: pitch advances by one, wrapping 24 → 0.
    /// Returns the new pitch, or `None` if `pos` is not a note block.
    pub fn click_note_block(&mut self, pos: Pos) -> Option<u8> {
        match self.grid.get_mut(pos) {
            Some(Cell::NoteBlock { pitch, .. }) => {
                *pitch = next_pitch(*pitch);
                Some(*pitch)
            }
            _ => None,
        }
    }

    /// Block update at `pos`: clears torch burnout (the only way a
    /// burnt torch relights), advances a note block's pitch, and
    /// re-evaluates any repeater/comparator/torch at `pos`.
    pub fn poke(&mut self, pos: Pos) {
        let cell = self.grid.get(pos).cloned();
        match cell {
            Some(Cell::Source {
                kind: SourceKind::Torch,
                ..
            }) => {
                self.torch_states.remove(&pos);
                self.grid.recompute();
                self.evaluate_torch(pos);
            }
            Some(Cell::Repeater { .. }) => {
                self.grid.recompute();
                self.evaluate_repeater(pos);
            }
            Some(Cell::Comparator { .. }) => {
                self.grid.recompute();
                self.evaluate_comparator(pos);
            }
            Some(Cell::NoteBlock { .. }) => {
                self.click_note_block(pos);
                self.grid.recompute();
            }
            _ => self.grid.recompute(),
        }
    }

    /// Recompute the grid and evaluate every device in it.
    pub fn refresh_all(&mut self) {
        self.grid.recompute();
        let devices: Vec<Pos> = self
            .grid
            .cells
            .iter()
            .filter(|(_, c)| {
                matches!(
                    c,
                    Cell::Repeater { .. }
                        | Cell::Comparator { .. }
                        | Cell::Source {
                            kind: SourceKind::Torch,
                            ..
                        }
                )
            })
            .map(|(p, _)| *p)
            .collect();
        for pos in devices {
            match self.grid.get(pos).cloned() {
                Some(Cell::Repeater { .. }) => self.evaluate_repeater(pos),
                Some(Cell::Comparator { .. }) => self.evaluate_comparator(pos),
                Some(Cell::Source {
                    kind: SourceKind::Torch,
                    ..
                }) => self.evaluate_torch(pos),
                _ => {}
            }
        }
    }
}

impl From<PowerGrid> for RedstoneSim {
    fn from(grid: PowerGrid) -> Self {
        RedstoneSim::new(grid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid_with(entries: &[(Pos, Cell)]) -> PowerGrid {
        let mut g = PowerGrid::new();
        for (pos, cell) in entries {
            g.insert(*pos, cell.clone());
        }
        g
    }

    // (1) Wire propagation: first cell free, -1 per step, 15 cells from 15.
    #[test]
    fn dust_decay_fifteen_cells() {
        let mut entries = vec![((0, 0, 0), Cell::lever(true))];
        for x in 1..=16 {
            entries.push(((x, 0, 0), Cell::dust()));
        }
        let mut g = grid_with(&entries);
        g.recompute_dust();
        for x in 1..=15 {
            assert_eq!(g.dust_power_at((x, 0, 0)), 16 - x as u8, "cell {x}");
        }
        assert_eq!(g.dust_power_at((1, 0, 0)), 15, "first cell is free");
        assert_eq!(g.dust_power_at((16, 0, 0)), 0);
    }

    #[test]
    fn dust_decay_uses_max_not_sum() {
        // Two feeds of 15 and 8: the stronger path wins everywhere.
        let mut g = grid_with(&[
            ((0, 0, 0), Cell::lever(true)),
            ((1, 0, 0), Cell::dust()),
            ((2, 0, 0), Cell::dust()),
            ((3, 0, 0), Cell::dust()),
            ((4, 0, 0), Cell::source(SourceKind::Button, 8)),
        ]);
        g.recompute_dust();
        assert_eq!(g.dust_power_at((1, 0, 0)), 15);
        assert_eq!(g.dust_power_at((2, 0, 0)), 14);
        assert_eq!(g.dust_power_at((3, 0, 0)), 13);
    }

    #[test]
    fn dust_step_up_costs_one_like_step_down() {
        // Going up: x=1 same level (15), then steps up at x=2 (14) and
        // x=3 up (13) — every wire step costs exactly 1 (RN16 fix).
        let mut g = grid_with(&[
            ((0, 0, 0), Cell::lever(true)),
            ((1, 0, 0), Cell::dust()),
            ((2, 1, 0), Cell::dust()),
            ((3, 2, 0), Cell::dust()),
        ]);
        g.recompute_dust();
        assert_eq!(g.dust_power_at((1, 0, 0)), 15);
        assert_eq!(g.dust_power_at((2, 1, 0)), 14);
        assert_eq!(g.dust_power_at((3, 2, 0)), 13);

        // Coming back down the same slope is cheaper (13, not 9).
        let mut g = grid_with(&[
            ((0, 2, 0), Cell::lever(true)),
            ((1, 2, 0), Cell::dust()),
            ((2, 1, 0), Cell::dust()),
            ((3, 0, 0), Cell::dust()),
        ]);
        g.recompute_dust();
        assert_eq!(g.dust_power_at((3, 0, 0)), 13);
    }

    // (2a) Weak power never relays through an opaque block to dust.
    #[test]
    fn weak_power_no_relay_through_opaque() {
        let mut g = grid_with(&[
            ((0, 0, 0), Cell::lever(true)),
            ((1, 0, 0), Cell::opaque()),
            ((2, 0, 0), Cell::dust()),
        ]);
        g.recompute_dust();
        // Lever only weakly powers the opaque block...
        assert_eq!(g.weak_power_at((1, 0, 0)), 15);
        assert_eq!(g.strong_power_at((1, 0, 0)), 0);
        // ...so dust beyond it receives nothing.
        assert_eq!(g.dust_power_at((2, 0, 0)), 0);
    }

    #[test]
    fn weak_power_activates_adjacent_lamp_but_not_dust_beyond() {
        // Lever weakly powers opaque (1,0,0). Lamp sits on the far side
        // of that opaque block at (2,0,0): weak power of the opaque
        // block activates it, while dust at (3,0,0) gets 0 (no relay).
        let mut g = grid_with(&[
            ((0, 0, 0), Cell::lever(true)),
            ((1, 0, 0), Cell::opaque()),
            ((2, 0, 0), Cell::lamp()),
            ((3, 0, 0), Cell::dust()),
        ]);
        g.recompute_dust();
        assert!(matches!(
            g.get((2, 0, 0)),
            Some(Cell::Lamp { powered: true })
        ));
        assert_eq!(g.dust_power_at((3, 0, 0)), 0);
    }

    // (2b) Strong power from a repeater relays through the opaque block.
    #[test]
    fn strong_relay_through_opaque_from_repeater() {
        let mut rep = Cell::repeater(Dir::East, 1);
        if let Cell::Repeater { output, .. } = &mut rep {
            *output = 15;
        }
        let mut g = grid_with(&[
            ((0, 0, 0), rep),
            ((1, 0, 0), Cell::opaque()),
            ((2, 0, 0), Cell::dust()),
        ]);
        g.recompute_dust();
        assert_eq!(g.strong_power_at((1, 0, 0)), 15);
        assert_eq!(g.weak_power_at((1, 0, 0)), 15, "strong implies weak");
        assert_eq!(g.dust_power_at((2, 0, 0)), 15);

        // A redstone block also strongly powers adjacent opaque (table).
        let mut g = grid_with(&[
            ((0, 0, 0), Cell::redstone_block()),
            ((1, 0, 0), Cell::opaque()),
            ((2, 0, 0), Cell::dust()),
        ]);
        g.recompute_dust();
        assert_eq!(g.strong_power_at((1, 0, 0)), 15);
        assert_eq!(g.dust_power_at((2, 0, 0)), 15);

        // A torch is weak-only into opaque: no relay to dust beyond.
        let mut g = grid_with(&[
            ((0, 0, 0), Cell::torch(true)),
            ((1, 0, 0), Cell::opaque()),
            ((2, 0, 0), Cell::dust()),
        ]);
        g.recompute_dust();
        assert_eq!(g.strong_power_at((1, 0, 0)), 0);
        assert_eq!(g.dust_power_at((2, 0, 0)), 0);
    }

    #[test]
    fn repeater_only_powers_front_cell() {
        let mut rep = Cell::repeater(Dir::East, 1);
        if let Cell::Repeater { output, .. } = &mut rep {
            *output = 15;
        }
        let mut g = grid_with(&[
            ((0, 0, 0), rep),
            ((1, 0, 0), Cell::dust()),
            ((-1, 0, 0), Cell::dust()),
            ((0, 0, 1), Cell::dust()),
        ]);
        g.recompute_dust();
        assert_eq!(g.dust_power_at((1, 0, 0)), 15);
        assert_eq!(g.dust_power_at((-1, 0, 0)), 0, "behind gets nothing");
        assert_eq!(g.dust_power_at((0, 0, 1)), 0, "side gets nothing");
    }

    // (3) Repeater delay timing, both edges, and setting -> gt mapping.
    #[test]
    fn repeater_delay_output_timing() {
        let g = grid_with(&[
            ((-1, 0, 0), Cell::lever(true)),
            ((0, 0, 0), Cell::repeater(Dir::East, 1)), // 2 gt
            ((1, 0, 0), Cell::dust()),
        ]);
        let mut sim = RedstoneSim::new(g);
        sim.grid.recompute();
        sim.evaluate_repeater((0, 0, 0));
        sim.tick();
        assert_eq!(sim.gt, 1);
        assert_eq!(sim.grid.dust_power_at((1, 0, 0)), 0, "not yet");
        sim.tick();
        assert_eq!(sim.gt, 2);
        assert_eq!(sim.grid.dust_power_at((1, 0, 0)), 15, "output at +2gt");

        // Falling edge also takes the full delay.
        sim.grid.set_source_strength((-1, 0, 0), 0);
        sim.evaluate_repeater((0, 0, 0));
        sim.tick();
        assert_eq!(sim.grid.dust_power_at((1, 0, 0)), 15, "still on at +1gt");
        sim.tick();
        assert_eq!(sim.grid.dust_power_at((1, 0, 0)), 0, "off at +2gt");

        // Setting 4 -> 8 gt.
        let g2 = grid_with(&[
            ((-1, 0, 0), Cell::lever(true)),
            ((0, 0, 0), Cell::repeater(Dir::East, 4)),
            ((1, 0, 0), Cell::dust()),
        ]);
        let mut sim2 = RedstoneSim::new(g2);
        sim2.evaluate_repeater((0, 0, 0));
        sim2.tick_n(7);
        assert_eq!(sim2.grid.dust_power_at((1, 0, 0)), 0);
        sim2.tick();
        assert_eq!(sim2.gt, 8);
        assert_eq!(sim2.grid.dust_power_at((1, 0, 0)), 15);
    }

    #[test]
    fn repeater_lock_freezes_and_retries_each_gt() {
        let g = grid_with(&[
            ((-1, 0, 0), Cell::lever(true)), // input, on
            ((0, 0, 0), Cell::repeater(Dir::East, 1)),
            ((1, 0, 0), Cell::dust()),
            ((0, 0, 1), Cell::lever(true)), // side lock, on
        ]);
        let mut sim = RedstoneSim::new(g);
        sim.evaluate_repeater((0, 0, 0));
        sim.tick_n(5);
        assert_eq!(
            sim.grid.dust_power_at((1, 0, 0)),
            0,
            "locked repeater never turns on"
        );
        assert!(matches!(
            sim.grid.get((0, 0, 0)),
            Some(Cell::Repeater { locked: true, .. })
        ));
        // Release the lock: normal delay resumes from the next evaluation.
        sim.grid.set_source_strength((0, 0, 1), 0);
        sim.evaluate_repeater((0, 0, 0));
        sim.tick();
        assert_eq!(sim.grid.dust_power_at((1, 0, 0)), 0);
        sim.tick();
        assert_eq!(sim.grid.dust_power_at((1, 0, 0)), 15);
    }

    // (4) Comparator container formula + compare/subtract through the sim.
    #[test]
    fn comparator_container_formula() {
        // Hopper: 5 slots, exactly one full stack -> 3.
        let hopper = [(64u8, 64u8), (0, 64), (0, 64), (0, 64), (0, 64)];
        assert_eq!(container_power(&hopper), 3);
        assert_eq!(container_power(&[(0, 64), (0, 64)]), 0);
        let full = [(64u8, 64u8); 5];
        assert_eq!(container_power(&full), 15);
        assert_eq!(container_power(&[]), 0);
        // Half-full single slot: 1 + 14*0.5 = 8.
        assert_eq!(container_power(&[(32, 64)]), 8);
    }

    #[test]
    fn comparator_reads_container_with_1gt_delay() {
        let g = grid_with(&[
            ((-1, 0, 0), Cell::opaque()), // "hopper" block
            (
                (0, 0, 0),
                Cell::comparator(Dir::East, ComparatorMode::Compare),
            ),
            ((1, 0, 0), Cell::dust()),
        ]);
        let mut sim = RedstoneSim::new(g);
        sim.set_container(
            (-1, 0, 0),
            vec![(64, 64), (0, 64), (0, 64), (0, 64), (0, 64)],
        );
        sim.evaluate_comparator((0, 0, 0));
        assert_eq!(sim.grid.dust_power_at((1, 0, 0)), 0);
        sim.tick(); // 1 gt comparator delay
        assert_eq!(sim.grid.dust_power_at((1, 0, 0)), 3);

        // Subtract mode: back 3, side 2 -> 1.
        let g = grid_with(&[
            ((-1, 0, 0), Cell::opaque()),
            (
                (0, 0, 0),
                Cell::comparator(Dir::East, ComparatorMode::Subtract),
            ),
            ((1, 0, 0), Cell::dust()),
            ((0, 0, 1), Cell::source(SourceKind::Button, 2)),
        ]);
        let mut sim = RedstoneSim::new(g);
        sim.set_container(
            (-1, 0, 0),
            vec![(64, 64), (0, 64), (0, 64), (0, 64), (0, 64)],
        );
        sim.evaluate_comparator((0, 0, 0));
        sim.tick();
        assert_eq!(sim.grid.dust_power_at((1, 0, 0)), 1);
    }

    #[test]
    fn comparator_compare_mode_zeroes_when_side_stronger() {
        let g = grid_with(&[
            ((-1, 0, 0), Cell::source(SourceKind::Button, 5)),
            (
                (0, 0, 0),
                Cell::comparator(Dir::East, ComparatorMode::Compare),
            ),
            ((1, 0, 0), Cell::dust()),
            ((0, 0, 1), Cell::source(SourceKind::Button, 9)),
        ]);
        let mut sim = RedstoneSim::new(g);
        sim.evaluate_comparator((0, 0, 0));
        sim.tick();
        assert_eq!(sim.grid.dust_power_at((1, 0, 0)), 0);
    }

    // Scheduled order: (time, prio, seq) — documented unverified tie-break.
    #[test]
    fn scheduled_order_time_prio_seq() {
        let g = grid_with(&[
            ((0, 0, 0), Cell::repeater(Dir::East, 1)),
            ((10, 0, 0), Cell::repeater(Dir::East, 1)),
        ]);
        let mut sim = RedstoneSim::new(g);
        sim.schedule_at(
            1,
            2,
            ScheduledAction::RepeaterOutput {
                pos: (0, 0, 0),
                value: 15,
            },
        );
        sim.schedule_at(
            1,
            1,
            ScheduledAction::RepeaterOutput {
                pos: (10, 0, 0),
                value: 15,
            },
        );
        sim.schedule_at(
            1,
            1,
            ScheduledAction::RepeaterOutput {
                pos: (0, 0, 0),
                value: 7,
            },
        );
        let processed = sim.tick();
        assert_eq!(processed.len(), 3);
        assert_eq!(
            processed[0],
            ScheduledAction::RepeaterOutput {
                pos: (10, 0, 0),
                value: 15
            },
            "lower prio value first"
        );
        assert_eq!(
            processed[1],
            ScheduledAction::RepeaterOutput {
                pos: (0, 0, 0),
                value: 7
            },
            "same prio: earlier seq first"
        );
        assert_eq!(
            processed[2],
            ScheduledAction::RepeaterOutput {
                pos: (0, 0, 0),
                value: 15
            }
        );
    }

    // (5) Torch flip timing + burnout after 9 toggles within 60 gt.
    #[test]
    fn torch_burnout_after_nine_toggles_in_60gt() {
        let torch: Pos = (0, 1, 0);
        let g = grid_with(&[
            ((0, 0, 0), Cell::opaque()), // block below the torch
            (torch, Cell::torch(true)),
            ((1, 0, 0), Cell::lever(false)), // weakly powers the block below
        ]);
        let mut sim = RedstoneSim::new(g);
        // 9 flips: lever on -> off, lever off -> on, ... all within 60 gt.
        for i in 1..=9 {
            let lever_on = i % 2 == 1;
            sim.grid
                .set_source_strength((1, 0, 0), if lever_on { 15 } else { 0 });
            sim.evaluate_torch(torch);
            sim.tick(); // flip lands 1 gt after evaluation
        }
        assert!(sim.gt <= 60);
        assert!(sim.is_torch_burnt(torch), "9th toggle in 60gt burns out");
        assert_eq!(sim.torch_toggle_count(torch), 9);
        // Torch stays off even when its input clears (no self-relight).
        sim.grid.set_source_strength((1, 0, 0), 0);
        sim.evaluate_torch(torch);
        sim.tick();
        assert!(sim.is_torch_burnt(torch));
        assert!(matches!(
            sim.grid.get(torch),
            Some(Cell::Source { strength: 0, .. })
        ));
        // A block update (poke) clears burnout; relight lands 1 gt later.
        sim.poke(torch);
        sim.tick();
        assert!(!sim.is_torch_burnt(torch));
        assert!(matches!(
            sim.grid.get(torch),
            Some(Cell::Source { strength: 15, .. })
        ));
    }

    #[test]
    fn torch_flips_one_gt_after_evaluation() {
        let torch: Pos = (0, 1, 0);
        let g = grid_with(&[
            ((0, 0, 0), Cell::opaque()),
            (torch, Cell::torch(true)),
            ((1, 0, 0), Cell::lever(true)),
        ]);
        let mut sim = RedstoneSim::new(g);
        sim.evaluate_torch(torch);
        // Not yet flipped in the same tick it was evaluated.
        assert!(matches!(
            sim.grid.get(torch),
            Some(Cell::Source { strength: 15, .. })
        ));
        sim.tick();
        assert!(matches!(
            sim.grid.get(torch),
            Some(Cell::Source { strength: 0, .. })
        ));
    }

    // (6) Piston movement limit / immovable set / sticky single pull.
    #[test]
    fn piston_limit_twelve_and_immovable() {
        assert!(piston_can_move(&[BlockClass::Stone; 12]));
        assert!(!piston_can_move(&[BlockClass::Stone; 13]));
        assert!(piston_can_move(&[]));
        assert!(piston_can_move(&[BlockClass::Stone, BlockClass::Air]));
        for immovable in [
            BlockClass::Obsidian,
            BlockClass::Bedrock,
            BlockClass::EnchantingTable,
            BlockClass::EndFrame,
            BlockClass::CommandBlock,
            BlockClass::TileEntity,
        ] {
            assert!(!piston_can_move(&[BlockClass::Stone, immovable]));
            assert!(immovable.is_immovable());
            assert_eq!(piston_sticky_pull(&[immovable]), None);
        }
        assert!(!BlockClass::Stone.is_immovable());
        assert!(!BlockClass::Glass.is_immovable());
    }

    #[test]
    fn sticky_piston_pulls_exactly_one_block() {
        let line = [BlockClass::Glass, BlockClass::Stone, BlockClass::Dirt];
        assert_eq!(piston_sticky_pull(&line), Some(BlockClass::Glass));
        assert!(piston_can_pull(true, BlockClass::Stone));
        assert!(!piston_can_pull(false, BlockClass::Stone));
        assert!(!piston_can_pull(true, BlockClass::Obsidian));
        assert_eq!(piston_sticky_pull(&[BlockClass::Air]), None);
        assert_eq!(piston_sticky_pull(&[]), None);
    }

    // (7) Note-block instruments and pitch wrap.
    #[test]
    fn note_block_instruments_and_pitch_wrap() {
        assert_eq!(instrument(BlockClass::GoldBlock), Instrument::Bell);
        assert_eq!(instrument(BlockClass::Sand), Instrument::Snare);
        assert_eq!(instrument(BlockClass::Gravel), Instrument::Snare);
        assert_eq!(instrument(BlockClass::Glass), Instrument::Hat);
        assert_eq!(instrument(BlockClass::Wood), Instrument::Bass);
        assert_eq!(instrument(BlockClass::WoodPlank), Instrument::Bass);
        assert_eq!(instrument(BlockClass::Stone), Instrument::Harp);
        assert_eq!(instrument(BlockClass::Air), Instrument::Harp);

        assert_eq!(wrap_pitch(0), 0);
        assert_eq!(wrap_pitch(24), 24);
        assert_eq!(wrap_pitch(25), 0);
        assert_eq!(next_pitch(0), 1);
        assert_eq!(next_pitch(23), 24);
        assert_eq!(next_pitch(24), 0, "pitch wraps");

        let g = grid_with(&[((0, 0, 0), Cell::note_block(24))]);
        let mut sim = RedstoneSim::new(g);
        assert_eq!(sim.click_note_block((0, 0, 0)), Some(0));
        assert_eq!(sim.click_note_block((9, 9, 9)), None);
    }

    #[test]
    fn piston_cell_extends_when_powered_incl_above_cell_qc() {
        // Simplified quasi-connectivity: power above the piston counts.
        let mut g = grid_with(&[
            ((0, 0, 0), Cell::piston(Dir::East, false)),
            ((0, 1, 0), Cell::opaque()),
            ((1, 1, 0), Cell::lever(true)), // weakly powers block above piston
        ]);
        g.recompute_dust();
        assert!(matches!(
            g.get((0, 0, 0)),
            Some(Cell::Piston { extended: true, .. })
        ));
    }
}
