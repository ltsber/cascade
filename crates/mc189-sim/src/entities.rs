//! Entity core: entity value type, kind registry (three namespaces),
//! goal/target AI task lists, and spawn/despawn rules.
//!
//!
//! THREE namespaces never merge:
//! - registry/internalId — save-game `id` strings + numeric internal ids.
//! - `SpawnMob` (wire `0x0F`) type `u8` — equal to internalId for mobs.
//! - `SpawnObject` (wire `0x0E`) type `i8` — DIFFERENT numbering
//!   (Boat obj 1 / internal 41, PrimedTnt obj 50 / internal 20,
//!   EnderCrystal obj 51 / internal 200, FallingSand obj 70 / internal 21).
//!
//! Player / XPOrb / Painting / Lightning bypass the type byte entirely
//! (own packets), so [`EntityKind::from_spawn_type`] never returns them.
//!
//! Uncertainties carried over (do not "fix" silently):
//! - The minecraft-data 1.8 file lists minecart object types 10/11/12 all
//!   as `MinecartRideable` / internal 42 — duplicates, untrusted. Vanilla
//!   distinguishes rideable/chest/furnace minecarts by SpawnObject type
//!   10/11/12; [`EntityKind::from_spawn_object`] additionally honours
//!   subtype-in-`object_data` (1 = chest, 2 = furnace) for type 10.
//! - Object type 74 duplicates FallingSand (70) in the file; the duplicate
//!   is suspect. It maps to FallingSand here and is flagged at the match.
//! - Eye heights are the weakest data (only Player 1.62 and Enderman 2.55
//!   are solid). Everything else uses `Entity.setSize`'s default
//!   `eyeHeight = height * 0.85`.

use mc189_java_math::JavaRandom;

// ---------------------------------------------------------------------------
// SimpleStack (own stack type; no dependency on crate::inventory)
// ---------------------------------------------------------------------------

/// Minimal item stack carried by [`EntityKind::Item`].
///
/// Deliberately owned by this module so entities do not depend on the
/// inventory crate's stack type (which is still a placeholder).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SimpleStack {
    pub id: u16,
    pub count: u8,
    pub damage: u16,
}

impl SimpleStack {
    pub fn new(id: u16, count: u8, damage: u16) -> Self {
        Self { id, count, damage }
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
}

// ---------------------------------------------------------------------------
// Entity
// ---------------------------------------------------------------------------

/// One simulated entity. Position is feet-centre, blocks, `f64`
/// (matching the fixed-point wire positions after decoding).
#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    pub id: u32,
    pub kind: EntityKind,
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub health: f32,
    pub width: f32,
    pub height: f32,
    pub eye_height: f32,
    pub persistence_required: bool,
    pub named: bool,
}

impl Entity {
    /// New entity at `pos`; width/height/eye derive from `kind`,
    /// health defaults to 20 for living kinds (Mob/Player), else 1.
    pub fn new(id: u32, kind: EntityKind, pos: [f64; 3]) -> Self {
        let (width, height) = kind.size().unwrap_or((0.0, 0.0));
        let health = match kind {
            EntityKind::Mob(_) | EntityKind::Player => 20.0,
            _ => 1.0,
        };
        Self {
            id,
            kind,
            pos,
            vel: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            health,
            width,
            height,
            eye_height: 0.0, // filled below (needs kind after move)
            persistence_required: false,
            named: false,
        }
        .with_computed_eye_height()
    }

    fn with_computed_eye_height(mut self) -> Self {
        self.eye_height = self.kind.eye_height(self.height);
        self
    }

    /// Convenience: spawn a mob by SpawnMob type id.
    pub fn mob(id: u32, spawn_type: u16, pos: [f64; 3]) -> Self {
        Self::new(id, EntityKind::Mob(spawn_type), pos)
    }

    /// Named / persistence-required entities never distance-despawn.
    /// Callers must additionally OR in the species rules
    /// (passives, villagers, golems, tamed, passengers, item-holders)
    /// when computing the `persistent` argument of [`can_despawn`].
    pub fn is_persistent(&self) -> bool {
        self.persistence_required || self.named
    }
}

// ---------------------------------------------------------------------------
// EntityKind + registry tables
// ---------------------------------------------------------------------------

/// Which wire namespace a [`EntityKind::from_spawn_type`] lookup is in.
/// The two namespaces never merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnNamespace {
    Mob,
    Object,
}

/// Entity classification. `Mob` carries the SpawnMob/internal id;
/// registry name resolution lives in [`EntityKind::name`] /
/// [`mob_name`]. Object-projectile kinds mirror the SpawnObject table.
#[derive(Debug, Clone, PartialEq)]
pub enum EntityKind {
    Mob(u16),
    Player,
    XpOrb { value: i32 },
    Item { slot: SimpleStack },
    Arrow,
    Painting { motive: String, dir: u8 },
    Lightning,
    Boat,
    MinecartRideable,
    MinecartChest,
    MinecartFurnace,
    PrimedTnt,
    EnderCrystal,
    Snowball,
    ThrownEgg,
    Fireball,
    SmallFireball,
    ThrownEnderpearl,
    WitherSkull,
    FallingSand,
    ItemFrame,
    EyeOfEnderSignal,
    ThrownPotion,
    ThrownExpBottle,
    FireworksRocket,
    LeashKnot,
    ArmorStand,
    FishingFloat,
}

impl EntityKind {
    /// Registry (save-game `id`) name. Corrections over the raw
    /// minecraft-data file: `Horse` not `EntityHorse`,
    /// `Ocelot` not `Ozelot`. Aliases worth knowing: PigZombie is the
    /// zombie-pigman, LavaSlime the magma cube, VillagerGolem the iron
    /// golem, WitherBoss the wither, MushroomCow the mooshroom.
    pub fn name(&self) -> &'static str {
        match self {
            EntityKind::Mob(t) => mob_name(*t).unwrap_or("UnknownMob"),
            EntityKind::Player => "Player",
            EntityKind::XpOrb { .. } => "XPOrb",
            EntityKind::Item { .. } => "Item",
            EntityKind::Arrow => "Arrow",
            EntityKind::Painting { .. } => "Painting",
            EntityKind::Lightning => "LightningBolt",
            EntityKind::Boat => "Boat",
            EntityKind::MinecartRideable => "MinecartRideable",
            EntityKind::MinecartChest => "MinecartChest",
            EntityKind::MinecartFurnace => "MinecartFurnace",
            EntityKind::PrimedTnt => "PrimedTnt",
            EntityKind::EnderCrystal => "EnderCrystal",
            EntityKind::Snowball => "Snowball",
            EntityKind::ThrownEgg => "ThrownEgg",
            EntityKind::Fireball => "Fireball",
            EntityKind::SmallFireball => "SmallFireball",
            EntityKind::ThrownEnderpearl => "ThrownEnderpearl",
            EntityKind::WitherSkull => "WitherSkull",
            EntityKind::FallingSand => "FallingSand",
            EntityKind::ItemFrame => "ItemFrame",
            EntityKind::EyeOfEnderSignal => "EyeOfEnderSignal",
            EntityKind::ThrownPotion => "ThrownPotion",
            EntityKind::ThrownExpBottle => "ThrownExpBottle",
            EntityKind::FireworksRocket => "FireworksRocket",
            EntityKind::LeashKnot => "LeashKnot",
            EntityKind::ArmorStand => "ArmorStand",
            EntityKind::FishingFloat => "FishingFloat",
        }
    }

    /// `(width, height)` in blocks; `None` where vanilla has no
    /// meaningful AABB here (Painting, Lightning, abstract Mob/Monster).
    pub fn size(&self) -> Option<(f32, f32)> {
        match self {
            EntityKind::Mob(t) => mob_size(*t),
            EntityKind::Player => Some((0.6, 1.8)),
            EntityKind::XpOrb { .. } | EntityKind::Item { .. } => Some((0.25, 0.25)),
            EntityKind::Arrow => Some((0.5, 0.5)),
            EntityKind::Painting { .. } | EntityKind::Lightning => None,
            EntityKind::Boat => Some((1.5, 0.6)),
            EntityKind::MinecartRideable
            | EntityKind::MinecartChest
            | EntityKind::MinecartFurnace => Some((0.98, 0.7)),
            EntityKind::PrimedTnt => Some((0.98, 0.98)),
            EntityKind::EnderCrystal => Some((2.0, 2.0)),
            EntityKind::Snowball
            | EntityKind::ThrownEgg
            | EntityKind::ThrownEnderpearl
            | EntityKind::ThrownPotion
            | EntityKind::ThrownExpBottle
            | EntityKind::FireworksRocket => Some((0.25, 0.25)),
            EntityKind::Fireball => Some((1.0, 1.0)),
            EntityKind::SmallFireball | EntityKind::WitherSkull => Some((0.3125, 0.3125)),
            EntityKind::FallingSand => Some((0.98, 0.98)),
            EntityKind::ItemFrame => None,
            EntityKind::EyeOfEnderSignal => Some((0.25, 0.25)),
            EntityKind::LeashKnot => Some((0.5, 0.5)),
            EntityKind::ArmorStand => Some((0.5, 2.0)),
            EntityKind::FishingFloat => Some((0.25, 0.25)),
        }
    }

    /// Eye height above feet. Solid data: Player 1.62, Enderman 2.55.
    /// Everything else: `Entity.setSize` default `height * 0.85`.
    pub fn eye_height(&self, height: f32) -> f32 {
        match self {
            EntityKind::Player => 1.62,
            EntityKind::Mob(58) => 2.55, // Enderman
            _ => height * 0.85,
        }
    }

    /// Follow range: zombie 40, enderman 64, ghast/blaze
    /// 100, most others 16. Non-mobs return 16.
    pub fn follow_range(&self) -> f32 {
        match self {
            EntityKind::Mob(54) => 40.0,  // Zombie
            EntityKind::Mob(58) => 64.0,  // Enderman
            EntityKind::Mob(56) => 100.0, // Ghast
            EntityKind::Mob(61) => 100.0, // Blaze
            _ => 16.0,
        }
    }

    /// Resolve a wire type id in one namespace. `type_id` is taken as
    /// `i32` so both the `u8` (mob) and `i8` (object) wire widths fit;
    /// out-of-range values return `None`. Unknown ids return `None`
    /// (Player/XpOrb/Painting/Lightning have no type byte: own packets).
    pub fn from_spawn_type(ns: SpawnNamespace, type_id: i32) -> Option<Self> {
        match ns {
            SpawnNamespace::Mob => {
                if !(0..=0xFFFF).contains(&type_id) {
                    return None;
                }
                let t = type_id as u16;
                mob_info(t)?;
                Some(EntityKind::Mob(t))
            }
            SpawnNamespace::Object => {
                if !(-128..=127).contains(&type_id) {
                    return None;
                }
                Self::from_spawn_object(type_id as i8, 0)
            }
        }
    }

    /// SpawnMob type byte (`u8`, equals internalId for mobs).
    pub fn from_spawn_mob(type_id: u8) -> Option<Self> {
        Self::from_spawn_type(SpawnNamespace::Mob, type_id as i32)
    }

    /// SpawnObject type byte (`i8`) plus the packet's `object_data`
    /// (`data` i32; presence of velocity on the wire keys off it).
    ///
    /// Minecart ambiguity: the data file lists 10/11/12 all as
    /// MinecartRideable/internal 42 (duplicates, untrusted). Vanilla's
    /// real distinction is the type byte itself (10 rideable, 11 chest,
    /// 12 furnace), so 11/12 win outright; for type 10 the
    /// `object_data` subtype (1 chest, 2 furnace) is honoured when a
    /// server encodes it there instead.
    pub fn from_spawn_object(type_id: i8, object_data: i32) -> Option<Self> {
        Some(match type_id {
            1 => EntityKind::Boat,
            2 => EntityKind::Item {
                slot: SimpleStack::default(),
            },
            10 => match object_data {
                1 => EntityKind::MinecartChest,
                2 => EntityKind::MinecartFurnace,
                _ => EntityKind::MinecartRideable,
            },
            11 => EntityKind::MinecartChest,
            12 => EntityKind::MinecartFurnace,
            50 => EntityKind::PrimedTnt,
            51 => EntityKind::EnderCrystal,
            60 => EntityKind::Arrow,
            61 => EntityKind::Snowball,
            62 => EntityKind::ThrownEgg,
            63 => EntityKind::Fireball,
            64 => EntityKind::SmallFireball,
            65 => EntityKind::ThrownEnderpearl,
            66 => EntityKind::WitherSkull,
            70 => EntityKind::FallingSand,
            71 => EntityKind::ItemFrame,
            72 => EntityKind::EyeOfEnderSignal,
            73 => EntityKind::ThrownPotion,
            // Flag: file's duplicate obj 74 for FallingSand is
            // suspect (70 above is the trusted entry); mapped identically.
            74 => EntityKind::FallingSand,
            75 => EntityKind::ThrownExpBottle,
            76 => EntityKind::FireworksRocket,
            77 => EntityKind::LeashKnot,
            78 => EntityKind::ArmorStand,
            90 => EntityKind::FishingFloat,
            _ => return None,
        })
    }
}

/// SpawnMob/internal-id row (1.8 sizes, file-direct).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobInfo {
    pub spawn_type: u16,
    pub name: &'static str,
    pub width: f32,
    pub height: f32,
}

const MOB_TABLE: &[MobInfo] = &[
    MobInfo {
        spawn_type: 48,
        name: "Mob",
        width: 0.0,
        height: 0.0,
    },
    MobInfo {
        spawn_type: 49,
        name: "Monster",
        width: 0.0,
        height: 0.0,
    },
    MobInfo {
        spawn_type: 50,
        name: "Creeper",
        width: 0.6,
        height: 1.8,
    },
    MobInfo {
        spawn_type: 51,
        name: "Skeleton",
        width: 0.6,
        height: 1.95,
    },
    MobInfo {
        spawn_type: 52,
        name: "Spider",
        width: 1.4,
        height: 0.9,
    },
    MobInfo {
        spawn_type: 53,
        name: "Giant",
        width: 3.6,
        height: 10.8,
    },
    MobInfo {
        spawn_type: 54,
        name: "Zombie",
        width: 0.6,
        height: 1.8,
    },
    MobInfo {
        spawn_type: 55,
        name: "Slime",
        width: 0.51,
        height: 0.51,
    },
    MobInfo {
        spawn_type: 56,
        name: "Ghast",
        width: 4.0,
        height: 4.0,
    },
    MobInfo {
        spawn_type: 57,
        name: "PigZombie",
        width: 0.6,
        height: 1.8,
    },
    MobInfo {
        spawn_type: 58,
        name: "Enderman",
        width: 0.6,
        height: 2.9,
    },
    MobInfo {
        spawn_type: 59,
        name: "CaveSpider",
        width: 0.7,
        height: 0.5,
    },
    MobInfo {
        spawn_type: 60,
        name: "Silverfish",
        width: 0.4,
        height: 0.3,
    },
    MobInfo {
        spawn_type: 61,
        name: "Blaze",
        width: 0.6,
        height: 1.8,
    },
    MobInfo {
        spawn_type: 62,
        name: "LavaSlime",
        width: 0.51,
        height: 0.51,
    },
    MobInfo {
        spawn_type: 63,
        name: "EnderDragon",
        width: 16.0,
        height: 8.0,
    },
    MobInfo {
        spawn_type: 64,
        name: "WitherBoss",
        width: 0.9,
        height: 3.5,
    },
    MobInfo {
        spawn_type: 65,
        name: "Bat",
        width: 0.5,
        height: 0.9,
    },
    MobInfo {
        spawn_type: 66,
        name: "Witch",
        width: 0.6,
        height: 1.8,
    },
    MobInfo {
        spawn_type: 67,
        name: "Endermite",
        width: 0.4,
        height: 0.3,
    },
    MobInfo {
        spawn_type: 68,
        name: "Guardian",
        width: 0.85,
        height: 0.85,
    },
    MobInfo {
        spawn_type: 90,
        name: "Pig",
        width: 0.9,
        height: 0.9,
    },
    MobInfo {
        spawn_type: 91,
        name: "Sheep",
        width: 0.9,
        height: 1.3,
    },
    MobInfo {
        spawn_type: 92,
        name: "Cow",
        width: 0.9,
        height: 1.3,
    },
    MobInfo {
        spawn_type: 93,
        name: "Chicken",
        width: 0.4,
        height: 0.7,
    },
    MobInfo {
        spawn_type: 94,
        name: "Squid",
        width: 0.95,
        height: 0.95,
    },
    MobInfo {
        spawn_type: 95,
        name: "Wolf",
        width: 0.6,
        height: 0.8,
    },
    MobInfo {
        spawn_type: 96,
        name: "MushroomCow",
        width: 0.9,
        height: 1.3,
    },
    MobInfo {
        spawn_type: 97,
        name: "SnowMan",
        width: 0.7,
        height: 1.9,
    },
    // Corrections over the file: Ocelot not Ozelot, Horse not
    // EntityHorse (file typos). VillagerGolem is the file's registry
    // name for the iron golem.
    MobInfo {
        spawn_type: 98,
        name: "Ocelot",
        width: 0.6,
        height: 0.8,
    },
    MobInfo {
        spawn_type: 99,
        name: "VillagerGolem",
        width: 1.4,
        height: 2.9,
    },
    MobInfo {
        spawn_type: 100,
        name: "Horse",
        width: 1.4,
        height: 1.6,
    },
    MobInfo {
        spawn_type: 101,
        name: "Rabbit",
        width: 0.6,
        height: 0.7,
    },
    MobInfo {
        spawn_type: 120,
        name: "Villager",
        width: 0.6,
        height: 1.8,
    },
];

/// SpawnObject row: wire type byte + separate internal registry id.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObjectInfo {
    pub type_id: i8,
    pub internal_id: Option<u16>,
    pub name: &'static str,
    pub width: Option<f32>,
    pub height: Option<f32>,
}

const OBJECT_TABLE: &[ObjectInfo] = &[
    ObjectInfo {
        type_id: 1,
        internal_id: Some(41),
        name: "Boat",
        width: Some(1.5),
        height: Some(0.6),
    },
    ObjectInfo {
        type_id: 2,
        internal_id: Some(1),
        name: "Item",
        width: Some(0.25),
        height: Some(0.25),
    },
    ObjectInfo {
        type_id: 10,
        internal_id: Some(42),
        name: "MinecartRideable",
        width: Some(0.98),
        height: Some(0.7),
    },
    ObjectInfo {
        type_id: 11,
        internal_id: Some(42),
        name: "MinecartRideable",
        width: Some(0.98),
        height: Some(0.7),
    },
    ObjectInfo {
        type_id: 12,
        internal_id: Some(42),
        name: "MinecartRideable",
        width: Some(0.98),
        height: Some(0.7),
    },
    ObjectInfo {
        type_id: 50,
        internal_id: Some(20),
        name: "PrimedTnt",
        width: Some(0.98),
        height: Some(0.98),
    },
    ObjectInfo {
        type_id: 51,
        internal_id: Some(200),
        name: "EnderCrystal",
        width: Some(2.0),
        height: Some(2.0),
    },
    ObjectInfo {
        type_id: 60,
        internal_id: Some(10),
        name: "Arrow",
        width: Some(0.5),
        height: Some(0.5),
    },
    ObjectInfo {
        type_id: 61,
        internal_id: Some(11),
        name: "Snowball",
        width: Some(0.25),
        height: Some(0.25),
    },
    ObjectInfo {
        type_id: 62,
        internal_id: Some(7),
        name: "ThrownEgg",
        width: Some(0.25),
        height: Some(0.25),
    },
    ObjectInfo {
        type_id: 63,
        internal_id: Some(12),
        name: "Fireball",
        width: Some(1.0),
        height: Some(1.0),
    },
    ObjectInfo {
        type_id: 64,
        internal_id: Some(13),
        name: "SmallFireball",
        width: Some(0.3125),
        height: Some(0.3125),
    },
    ObjectInfo {
        type_id: 65,
        internal_id: Some(14),
        name: "ThrownEnderpearl",
        width: Some(0.25),
        height: Some(0.25),
    },
    ObjectInfo {
        type_id: 66,
        internal_id: Some(19),
        name: "WitherSkull",
        width: Some(0.3125),
        height: Some(0.3125),
    },
    ObjectInfo {
        type_id: 70,
        internal_id: Some(21),
        name: "FallingSand",
        width: Some(0.98),
        height: Some(0.98),
    },
    ObjectInfo {
        type_id: 71,
        internal_id: Some(18),
        name: "ItemFrame",
        width: None,
        height: None,
    },
    ObjectInfo {
        type_id: 72,
        internal_id: Some(15),
        name: "EyeOfEnderSignal",
        width: Some(0.25),
        height: Some(0.25),
    },
    ObjectInfo {
        type_id: 73,
        internal_id: Some(16),
        name: "ThrownPotion",
        width: Some(0.25),
        height: Some(0.25),
    },
    ObjectInfo {
        type_id: 74,
        internal_id: Some(21),
        name: "FallingSand",
        width: Some(0.98),
        height: Some(0.98),
    },
    ObjectInfo {
        type_id: 75,
        internal_id: Some(17),
        name: "ThrownExpBottle",
        width: Some(0.25),
        height: Some(0.25),
    },
    ObjectInfo {
        type_id: 76,
        internal_id: Some(22),
        name: "FireworksRocket",
        width: Some(0.25),
        height: Some(0.25),
    },
    ObjectInfo {
        type_id: 77,
        internal_id: Some(8),
        name: "LeashKnot",
        width: Some(0.5),
        height: Some(0.5),
    },
    ObjectInfo {
        type_id: 78,
        internal_id: Some(30),
        name: "ArmorStand",
        width: Some(0.5),
        height: Some(2.0),
    },
    ObjectInfo {
        type_id: 90,
        internal_id: None,
        name: "FishingFloat",
        width: Some(0.25),
        height: Some(0.25),
    },
];

pub fn mob_info(spawn_type: u16) -> Option<MobInfo> {
    MOB_TABLE
        .iter()
        .find(|m| m.spawn_type == spawn_type)
        .copied()
}

pub fn mob_name(spawn_type: u16) -> Option<&'static str> {
    mob_info(spawn_type).map(|m| m.name)
}

/// `(width, height)`; abstract ids 48/49 have no size (`None` in
/// effect via zero rows — callers should treat 48/49 specially).
pub fn mob_size(spawn_type: u16) -> Option<(f32, f32)> {
    mob_info(spawn_type).map(|m| (m.width, m.height))
}

pub fn object_info(type_id: i8) -> Option<ObjectInfo> {
    OBJECT_TABLE.iter().find(|o| o.type_id == type_id).copied()
}

pub fn object_name(type_id: i8) -> Option<&'static str> {
    object_info(type_id).map(|o| o.name)
}

/// Internal registry id for a SpawnObject type byte (Boat 1 -> 41).
/// `None` for unknown types and for FishingFloat (no internal id).
pub fn object_internal_id(type_id: i8) -> Option<u16> {
    object_info(type_id).and_then(|o| o.internal_id)
}

// ---------------------------------------------------------------------------
// Spawn / despawn rules
// ---------------------------------------------------------------------------

pub const SPAWN_CAP_MONSTER: usize = 70;
pub const SPAWN_CAP_CREATURE: usize = 10;
pub const SPAWN_CAP_WATER_CREATURE: usize = 5;
pub const SPAWN_CAP_AMBIENT: usize = 15;
/// Eligible-chunk count at which the full caps above apply (17x17).
pub const SPAWN_CAP_ELIGIBLE_FULL: usize = 289;
pub const SPAWN_MIN_DIST_FROM_PLAYER: f64 = 24.0;
pub const SPAWN_MAX_DIST_FROM_PLAYER: f64 = 128.0;
pub const DESPAWN_INSTANT_DIST: f64 = 128.0;
pub const DESPAWN_RANDOM_MIN_DIST: f64 = 32.0;

/// Effective caps at `eligible_chunks` eligible chunks:
/// `floor(base * eligible / 289)` per category, returned in
/// `(monster, creature, water_creature, ambient)` order.
pub fn spawn_caps(eligible_chunks: usize) -> (usize, usize, usize, usize) {
    let cap = |base: usize| base.saturating_mul(eligible_chunks) / SPAWN_CAP_ELIGIBLE_FULL;
    (
        cap(SPAWN_CAP_MONSTER),
        cap(SPAWN_CAP_CREATURE),
        cap(SPAWN_CAP_WATER_CREATURE),
        cap(SPAWN_CAP_AMBIENT),
    )
}

/// Distance-despawn rule: instant above 128 blocks,
/// 1-in-800 per tick between 32 and 128, never at or below 32.
/// Named/tamed/passenger/item-holder entities — and passives,
/// villagers and golems — never distance-despawn; the caller folds
/// all of those into `persistent` (see [`Entity::is_persistent`]).
///
/// RNG consumption contract (load-bearing for stream determinism):
/// exactly one `next_int_bound(800)` draw (Java `nextInt(800)`) is
/// consumed iff `!persistent && 32.0 < dist <= 128.0`; every other
/// case consumes no draws.
pub fn can_despawn(dist: f64, persistent: bool, rand: &mut JavaRandom) -> bool {
    if persistent {
        return false;
    }
    if dist > DESPAWN_INSTANT_DIST {
        return true;
    }
    if dist > DESPAWN_RANDOM_MIN_DIST {
        return rand.next_int_bound(800) == 0;
    }
    false
}

/// [`can_despawn`] for a concrete entity (named/persistence-required
/// short-circuits there; species rules are the caller's addition).
pub fn entity_can_despawn(entity: &Entity, dist: f64, rand: &mut JavaRandom) -> bool {
    can_despawn(dist, entity.is_persistent(), rand)
}

/// Placement gate: spawn sphere 24..=128 blocks from the
/// player. `light_ok` is caller-computed per category (monster
/// light <= 7, creature light >= 9, bat light <= 3 with y <= 63,
/// squid in water y 46..=62, slime chunks y < 40 — those biome/Y
/// checks live with the spawner, not here).
pub fn spawn_position_valid(light_ok: bool, dist_to_player: f64) -> bool {
    light_ok && (SPAWN_MIN_DIST_FROM_PLAYER..=SPAWN_MAX_DIST_FROM_PLAYER).contains(&dist_to_player)
}

// ---------------------------------------------------------------------------
// Geometry helpers for AI
// ---------------------------------------------------------------------------

pub fn dist_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    dx * dx + dy * dy + dz * dz
}

pub fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    dist_sq(a, b).sqrt()
}

/// Minecraft yaw convention (degrees): 0 = +z (south), 90 = -x (west).
pub fn yaw_towards(from: [f64; 3], to: [f64; 3]) -> f32 {
    let dx = to[0] - from[0];
    let dz = to[2] - from[2];
    (-dx).atan2(dz).to_degrees() as f32
}

/// Minecraft pitch convention (degrees, negative = looking up).
pub fn pitch_towards(from: [f64; 3], to: [f64; 3]) -> f32 {
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let dz = to[2] - from[2];
    let horiz = (dx * dx + dz * dz).sqrt();
    (-dy.atan2(horiz)).to_degrees() as f32
}

// ---------------------------------------------------------------------------
// AI context, goals, targets (goal + target task lists,
// lower priority NUMBER first, mutex bits)
// ---------------------------------------------------------------------------

pub const MUTEX_MOVE: u8 = 1;
pub const MUTEX_LOOK: u8 = 2;
pub const MUTEX_JUMP: u8 = 4;

/// Everything a goal/target task may see or mutate in one tick.
/// Positions for other entities are bare `[f64; 3]` by design (the
/// world layer resolves ids/kinds); task behaviour depending on
/// target kind/health is deliberately out of scope here.
pub struct AiContext<'a> {
    pub entity: &'a mut Entity,
    /// Current focus position (attack target, tempt player, parent…)
    /// as set by the running target task / caller.
    pub target: Option<[f64; 3]>,
    /// Other-entity positions visible to goals this tick, in spawn
    /// order when filled by the animal bridge. That fill is capped
    /// at 16.0 blocks (3D inclusive): entities beyond the cap are
    /// absent, so goals needing a longer range cannot rely on this
    /// list (nor on [`Self::nearest_nearby`]) to see them, and
    /// indices into the list are positions within the capped
    /// subset. Callers filling the list themselves supply its
    /// contents entirely.
    pub nearby_entities: Vec<[f64; 3]>,
    pub tick_count: u64,
    pub in_water: bool,
    pub hurt_recently: bool,
    pub attacker_pos: Option<[f64; 3]>,
    pub parent_pos: Option<[f64; 3]>,
    pub is_baby: bool,
    pub love_ticks: u32,
    pub held_item: Option<u16>,
    /// Damage dealt by melee goals this context's lifetime (stub
    /// accounting: the world layer applies it to the real target).
    pub damage_dealt: f32,
    pub arrows_fired: u32,
    pub rng: Option<&'a mut JavaRandom>,
    // Additive animal probes/pose (bridge in animals.rs
    // copies probes in before the scheduler and pose outputs back after).
    pub ahead_blocked: bool,
    pub standing_on_grass: bool,
    pub head_yaw_add: f32,
    pub head_pitch: f32,
    // Additive animal fields (bridge in
    // animals.rs fills all of these per tick, goals may read/write
    // `hanging` only). `ceiling_dist` defaults to the 16.0 cap ("no
    // solid found"), matching the bridge probe's no-hit value; the
    // probe itself runs for bat/flight species only (see the field
    // doc below).
    pub player_pos: Option<[f64; 3]>,
    pub player_sneaking: bool,
    pub sitting: bool,
    pub hanging: bool,
    /// Nearest adult same-kind animal in love within 8 blocks.
    pub mate_pos: Option<[f64; 3]>,
    /// Nearest prey-kind animal within the species aggro range.
    pub prey_pos: Option<[f64; 3]>,
    /// Solid-above-head distance for the bat probe, capped at 16.0
    /// (16.0 = no solid found within the cap). The animal bridge
    /// measures it only for the bat kind and for `Flight` movers;
    /// every other species — including a caller-supplied species
    /// with a custom ceiling-reading goal installed — keeps the
    /// 16.0 no-hit default, since eligibility is not a
    /// per-species-params opt-in.
    pub ceiling_dist: f32,
    // Additive field (killer bunny): bridge-computed in
    // animals.rs (rabbit variant 7 + `entity.named`);
    // gates `animal_goals::KillerBunnyAttack`. Default false.
    pub killer_bunny: bool,
    // Additive field: bridge-computed in
    // animals.rs from `AnimalTickInput.walk_bounds` — true when the
    // point 2.0 blocks ahead of the feet centre along yaw lies outside
    // the walk rect. Default false in both constructors.
    pub ahead_out_of_bounds: bool,
}

impl<'a> AiContext<'a> {
    pub fn new(entity: &'a mut Entity) -> Self {
        Self {
            entity,
            target: None,
            nearby_entities: Vec::new(),
            tick_count: 0,
            in_water: false,
            hurt_recently: false,
            attacker_pos: None,
            parent_pos: None,
            is_baby: false,
            love_ticks: 0,
            held_item: None,
            damage_dealt: 0.0,
            arrows_fired: 0,
            rng: None,
            ahead_blocked: false,
            standing_on_grass: false,
            head_yaw_add: 0.0,
            head_pitch: 0.0,
            player_pos: None,
            player_sneaking: false,
            sitting: false,
            hanging: false,
            mate_pos: None,
            prey_pos: None,
            ceiling_dist: 16.0,
            killer_bunny: false,
            ahead_out_of_bounds: false,
        }
    }

    pub fn with_rng(entity: &'a mut Entity, rng: &'a mut JavaRandom) -> Self {
        let mut ctx = Self::new(entity);
        ctx.rng = Some(rng);
        ctx
    }

    pub fn target_dist(&self) -> Option<f64> {
        self.target.map(|t| dist(self.entity.pos, t))
    }

    /// `(index, pos, dist)` of the closest entry in `nearby_entities`.
    /// The index is the entry's position within that list as supplied
    /// (for bridge-filled lists, within the 16.0-block capped subset
    /// — see [`Self::nearby_entities`]); entries beyond any fill cap
    /// are invisible here.
    pub fn nearest_nearby(&self) -> Option<(usize, [f64; 3], f64)> {
        let mut best: Option<(usize, [f64; 3], f64)> = None;
        for (i, p) in self.nearby_entities.iter().enumerate() {
            let d = dist(self.entity.pos, *p);
            if best.map_or(true, |(_, _, bd)| d < bd) {
                best = Some((i, *p, d));
            }
        }
        best
    }

    pub fn face_towards(&mut self, pos: [f64; 3]) {
        let from = self.entity.pos;
        self.entity.yaw = yaw_towards(from, pos);
        self.entity.pitch = pitch_towards(from, pos);
    }

    /// Set horizontal velocity toward `pos` at `speed` (blocks/tick
    /// scale is the caller's), face it, return pre-move distance.
    pub fn move_towards(&mut self, pos: [f64; 3], speed: f64) -> f64 {
        let from = self.entity.pos;
        let d = dist(from, pos);
        self.face_towards(pos);
        if d > 1e-9 {
            self.entity.vel[0] = (pos[0] - from[0]) / d * speed;
            self.entity.vel[2] = (pos[2] - from[2]) / d * speed;
        }
        d
    }

    /// Set horizontal velocity away from `pos`; return pre-move distance.
    pub fn move_away_from(&mut self, pos: [f64; 3], speed: f64) -> f64 {
        let from = self.entity.pos;
        let d = dist(from, pos);
        if d > 1e-9 {
            self.entity.vel[0] = (from[0] - pos[0]) / d * speed;
            self.entity.vel[2] = (from[2] - pos[2]) / d * speed;
            self.entity.yaw = yaw_towards(pos, from);
        }
        d
    }
}

/// A goal task. Priority is list order in the scheduler (index 0 =
/// runs first). `can_use` must be side-effect free w.r.t. the goal's
/// own state (the scheduler may probe several goals per tick);
/// state advances only in `tick`. `mutex` returns the
/// `MUTEX_*` bitmask this goal occupies while running.
pub trait Goal {
    fn mutex(&self) -> u8;
    fn can_use(&mut self, ctx: &AiContext) -> bool;
    fn tick(&mut self, ctx: &mut AiContext);
}

/// Swim: buoyancy while in water (passive default).
#[derive(Debug, Default, Clone, Copy)]
pub struct Swim;

impl Goal for Swim {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE
    }
    fn can_use(&mut self, ctx: &AiContext) -> bool {
        ctx.in_water
    }
    fn tick(&mut self, ctx: &mut AiContext) {
        ctx.entity.vel[1] = 0.12;
        if let Some(t) = ctx.target {
            ctx.face_towards(t);
        }
    }
}

/// Panic: flee at `speed` when recently hurt.
#[derive(Debug, Clone, Copy)]
pub struct Panic {
    pub speed: f32,
}

impl Panic {
    pub fn new(speed: f32) -> Self {
        Self { speed }
    }
}

impl Default for Panic {
    fn default() -> Self {
        Self { speed: 1.25 }
    }
}

impl Goal for Panic {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE
    }
    fn can_use(&mut self, ctx: &AiContext) -> bool {
        ctx.hurt_recently
    }
    fn tick(&mut self, ctx: &mut AiContext) {
        let speed = f64::from(self.speed);
        if let Some(a) = ctx.attacker_pos {
            ctx.move_away_from(a, speed);
        } else if let Some(t) = ctx.target {
            ctx.move_away_from(t, speed);
        } else {
            let yaw = f64::from(ctx.entity.yaw).to_radians();
            ctx.entity.vel[0] = -yaw.sin() * speed;
            ctx.entity.vel[2] = yaw.cos() * speed;
        }
    }
}

/// Wander: pick a new heading every `cooldown` ticks (heading from
/// the context RNG when present, else keep current yaw) and walk.
#[derive(Debug, Clone, Copy)]
pub struct Wander {
    pub speed: f32,
    pub cooldown: u32,
}

impl Wander {
    pub fn new(speed: f32) -> Self {
        Self { speed, cooldown: 0 }
    }
}

impl Goal for Wander {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE
    }
    fn can_use(&mut self, ctx: &AiContext) -> bool {
        ctx.entity.on_ground && ctx.target.is_none()
    }
    fn tick(&mut self, ctx: &mut AiContext) {
        self.cooldown = self.cooldown.saturating_sub(1);
        if self.cooldown == 0 {
            if let Some(rng) = ctx.rng.as_deref_mut() {
                ctx.entity.yaw = rng.next_float() * 360.0;
            }
            self.cooldown = 40;
        }
        let yaw = f64::from(ctx.entity.yaw).to_radians();
        let speed = f64::from(self.speed);
        ctx.entity.vel[0] = -yaw.sin() * speed;
        ctx.entity.vel[2] = yaw.cos() * speed;
    }
}

/// WatchClosest: face the nearest nearby entity within `range`.
#[derive(Debug, Clone, Copy)]
pub struct WatchClosest {
    pub range: f32,
}

impl WatchClosest {
    pub fn new(range: f32) -> Self {
        Self { range }
    }
}

impl Default for WatchClosest {
    fn default() -> Self {
        Self { range: 6.0 }
    }
}

impl Goal for WatchClosest {
    fn mutex(&self) -> u8 {
        MUTEX_LOOK
    }
    fn can_use(&mut self, ctx: &AiContext) -> bool {
        ctx.nearest_nearby()
            .is_some_and(|(_, _, d)| d <= f64::from(self.range))
    }
    fn tick(&mut self, ctx: &mut AiContext) {
        if let Some((_, p, _)) = ctx.nearest_nearby() {
            ctx.face_towards(p);
        }
    }
}

/// AttackOnCollide: approach the target and deal `damage` on
/// contact (centre distance <= [`MELEE_RANGE`]), 20-tick cooldown.
/// Damage is accumulated into `ctx.damage_dealt` (stub accounting).
pub const MELEE_RANGE: f64 = 2.0;

#[derive(Debug, Clone, Copy)]
pub struct AttackOnCollide {
    pub speed: f32,
    pub damage: f32,
    pub cooldown: u32,
}

impl AttackOnCollide {
    pub fn new(speed: f32, damage: f32) -> Self {
        Self {
            speed,
            damage,
            cooldown: 0,
        }
    }
}

impl Goal for AttackOnCollide {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE
    }
    fn can_use(&mut self, ctx: &AiContext) -> bool {
        ctx.target.is_some()
    }
    fn tick(&mut self, ctx: &mut AiContext) {
        self.cooldown = self.cooldown.saturating_sub(1);
        if let Some(t) = ctx.target {
            let d = ctx.move_towards(t, f64::from(self.speed));
            if d <= MELEE_RANGE && self.cooldown == 0 {
                ctx.damage_dealt += self.damage;
                self.cooldown = 20;
            }
        }
    }
}

/// ArrowAttack (skeleton): fires every `interval` ticks (40 normal,
/// 20 on Hard) at targets within 15 blocks; backs off
/// inside 4 blocks (strafe/sun-flee stubbed). Shots are counted in
/// `ctx.arrows_fired`.
pub const ARROW_ATTACK_RANGE: f64 = 15.0;
pub const ARROW_ATTACK_MIN_RANGE: f64 = 4.0;

#[derive(Debug, Clone, Copy)]
pub struct ArrowAttack {
    pub interval: u32,
    pub cooldown: u32,
    pub speed: f32,
}

impl ArrowAttack {
    pub fn new(interval: u32) -> Self {
        Self {
            interval,
            cooldown: 0,
            speed: 1.0,
        }
    }
}

impl Default for ArrowAttack {
    fn default() -> Self {
        Self::new(40)
    }
}

impl Goal for ArrowAttack {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE | MUTEX_LOOK
    }
    fn can_use(&mut self, ctx: &AiContext) -> bool {
        ctx.target_dist().is_some_and(|d| d <= ARROW_ATTACK_RANGE)
    }
    fn tick(&mut self, ctx: &mut AiContext) {
        self.cooldown = self.cooldown.saturating_sub(1);
        if let Some(t) = ctx.target {
            let d = dist(ctx.entity.pos, t);
            if d < ARROW_ATTACK_MIN_RANGE {
                ctx.move_away_from(t, f64::from(self.speed));
            } else if d > 1.0 {
                ctx.move_towards(t, f64::from(self.speed) * 0.5);
            }
            ctx.face_towards(t);
            if self.cooldown == 0 {
                ctx.arrows_fired += 1;
                self.cooldown = self.interval.max(1);
            }
        }
    }
}

/// LeapAtTarget: launch at a close target (`leap_y` vertical,
/// `horizontal` toward it), 10-tick cooldown.
#[derive(Debug, Clone, Copy)]
pub struct LeapAtTarget {
    pub leap_y: f32,
    pub horizontal: f32,
    pub cooldown: u32,
}

impl LeapAtTarget {
    pub fn new() -> Self {
        Self {
            leap_y: 0.4,
            horizontal: 0.4,
            cooldown: 0,
        }
    }
}

impl Default for LeapAtTarget {
    fn default() -> Self {
        Self::new()
    }
}

impl Goal for LeapAtTarget {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE | MUTEX_JUMP
    }
    fn can_use(&mut self, ctx: &AiContext) -> bool {
        self.cooldown == 0 && ctx.entity.on_ground && ctx.target_dist().is_some_and(|d| d <= 3.0)
    }
    fn tick(&mut self, ctx: &mut AiContext) {
        if let Some(t) = ctx.target {
            let from = ctx.entity.pos;
            let d = dist(from, t);
            if d > 1e-9 {
                ctx.entity.vel[0] = (t[0] - from[0]) / d * f64::from(self.horizontal);
                ctx.entity.vel[2] = (t[2] - from[2]) / d * f64::from(self.horizontal);
            }
            ctx.entity.vel[1] = f64::from(self.leap_y);
            ctx.entity.on_ground = false;
            ctx.face_towards(t);
        }
        self.cooldown = 10;
    }
}

/// Tempt: follow the holder of `food_item` until `stop_dist`.
#[derive(Debug, Clone, Copy)]
pub struct Tempt {
    pub food_item: u16,
    pub stop_dist: f32,
    pub speed: f32,
}

impl Tempt {
    pub fn new(food_item: u16, stop_dist: f32) -> Self {
        Self {
            food_item,
            stop_dist,
            speed: 1.25,
        }
    }
}

impl Goal for Tempt {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE
    }
    fn can_use(&mut self, ctx: &AiContext) -> bool {
        ctx.held_item == Some(self.food_item)
            && ctx
                .target_dist()
                .is_some_and(|d| d > f64::from(self.stop_dist))
    }
    fn tick(&mut self, ctx: &mut AiContext) {
        if let Some(t) = ctx.target {
            ctx.move_towards(t, f64::from(self.speed));
        }
    }
}

/// Mate: approach the nearest nearby entity while in love
/// (`ctx.love_ticks > 0`, vanilla also windows the partner search).
#[derive(Debug, Default, Clone, Copy)]
pub struct Mate;

impl Goal for Mate {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE | MUTEX_LOOK
    }
    fn can_use(&mut self, ctx: &AiContext) -> bool {
        ctx.love_ticks > 0 && ctx.nearest_nearby().is_some_and(|(_, _, d)| d <= 8.0)
    }
    fn tick(&mut self, ctx: &mut AiContext) {
        if let Some((_, p, _)) = ctx.nearest_nearby() {
            ctx.move_towards(p, 1.0);
        }
    }
}

/// FollowParent: babies trail their parent beyond 3 blocks.
#[derive(Debug, Default, Clone, Copy)]
pub struct FollowParent;

impl Goal for FollowParent {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE
    }
    fn can_use(&mut self, ctx: &AiContext) -> bool {
        ctx.is_baby
            && ctx
                .parent_pos
                .is_some_and(|p| dist(ctx.entity.pos, p) > 3.0)
    }
    fn tick(&mut self, ctx: &mut AiContext) {
        if let Some(p) = ctx.parent_pos {
            ctx.move_towards(p, 1.25);
        }
    }
}

/// AvoidEntity: flee the nearest nearby entity within `range`
/// (far speed `speed`, near speed `near_speed` inside half range).
#[derive(Debug, Clone, Copy)]
pub struct AvoidEntity {
    pub range: f32,
    pub speed: f32,
    pub near_speed: f32,
}

impl AvoidEntity {
    pub fn new(range: f32, speed: f32, near_speed: f32) -> Self {
        Self {
            range,
            speed,
            near_speed,
        }
    }
}

impl Goal for AvoidEntity {
    fn mutex(&self) -> u8 {
        MUTEX_MOVE
    }
    fn can_use(&mut self, ctx: &AiContext) -> bool {
        ctx.nearest_nearby()
            .is_some_and(|(_, _, d)| d <= f64::from(self.range))
    }
    fn tick(&mut self, ctx: &mut AiContext) {
        if let Some((_, p, d)) = ctx.nearest_nearby() {
            let half = f64::from(self.range) * 0.5;
            let speed = if d <= half {
                f64::from(self.near_speed)
            } else {
                f64::from(self.speed)
            };
            ctx.move_away_from(p, speed);
        }
    }
}

/// Target task (target list): picks/refreshes
/// `ctx.target`. Same priority/mutex discipline as [`Goal`];
/// `can_use` is side-effect free, effects land in `tick`.
pub trait TargetTask {
    fn mutex(&self) -> u8 {
        0
    }
    fn can_use(&mut self, ctx: &AiContext) -> bool;
    fn tick(&mut self, _ctx: &mut AiContext) {}
}

/// HurtByTarget: target the attacker after recent damage.
#[derive(Debug, Default, Clone, Copy)]
pub struct HurtByTarget;

impl TargetTask for HurtByTarget {
    fn can_use(&mut self, ctx: &AiContext) -> bool {
        ctx.hurt_recently && ctx.attacker_pos.is_some()
    }
    fn tick(&mut self, ctx: &mut AiContext) {
        ctx.target = ctx.attacker_pos;
    }
}

/// NearestAttackable: target the closest nearby entity within
/// `range`. LOS/light behaviour is stubbed: when `require_los` is
/// set, [`los_stub`] is consulted and currently always returns true
/// (real raycast + light checks belong to the world layer).
#[derive(Debug, Clone, Copy)]
pub struct NearestAttackable {
    pub range: f32,
    pub require_los: bool,
}

impl NearestAttackable {
    pub fn new(range: f32, require_los: bool) -> Self {
        Self { range, require_los }
    }
}

/// LOS stub: true unconditionally. TODO(world): segment raycast
/// against opaque blocks + light check once WorldAccess lands.
pub fn los_stub(_from: [f64; 3], _to: [f64; 3]) -> bool {
    true
}

impl TargetTask for NearestAttackable {
    fn can_use(&mut self, ctx: &AiContext) -> bool {
        match ctx.nearest_nearby() {
            Some((_, p, d)) if d <= f64::from(self.range) => {
                !self.require_los || los_stub(ctx.entity.pos, p)
            }
            _ => false,
        }
    }
    fn tick(&mut self, ctx: &mut AiContext) {
        if let Some((_, p, _)) = ctx.nearest_nearby() {
            ctx.target = Some(p);
        }
    }
}

// ---------------------------------------------------------------------------
// Selection + scheduler
// ---------------------------------------------------------------------------

/// First-priority usable goal index (list order = priority, lower
/// index first). Mutex discipline: exactly one goal is returned, so
/// no two returned goals can co-run; a higher-priority usable goal
/// therefore always pre-empts a conflicting lower-priority runner
/// (vanilla EntityAITasks rule). Returns `None` if none is usable.
pub fn select_goal(goals: &mut [&mut dyn Goal], ctx: &AiContext) -> Option<usize> {
    goals.iter_mut().position(|g| g.can_use(ctx))
}

/// First-priority usable target-task index; see [`select_goal`].
pub fn select_target(tasks: &mut [&mut dyn TargetTask], ctx: &AiContext) -> Option<usize> {
    tasks.iter_mut().position(|t| t.can_use(ctx))
}

/// Simple per-entity scheduler: each tick runs the first usable
/// target task (setting `ctx.target`) then the first usable goal —
/// exactly one of each per tick. Goals/targets are stored in
/// priority order (index 0 first). Mutex bits are honoured by
/// construction: a candidate pre-empts the previous runner; the
/// previous runner's mutex bits are exposed via `Goal::mutex` for
/// callers that later run disjoint goals concurrently.
#[derive(Default)]
pub struct AiScheduler {
    pub goals: Vec<Box<dyn Goal>>,
    pub targets: Vec<Box<dyn TargetTask>>,
    pub running_goal: Option<usize>,
    pub running_target: Option<usize>,
}

impl AiScheduler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_goal(&mut self, goal: Box<dyn Goal>) {
        self.goals.push(goal);
    }

    pub fn add_target(&mut self, target: Box<dyn TargetTask>) {
        self.targets.push(target);
    }

    /// Tick target selection then one goal; returns the goal index
    /// ticked this tick (`None` if no goal was usable).
    pub fn tick(&mut self, ctx: &mut AiContext) -> Option<usize> {
        let chosen_target = self.targets.iter_mut().position(|t| t.can_use(ctx));
        self.running_target = chosen_target;
        if let Some(i) = chosen_target {
            self.targets[i].tick(ctx);
        }

        let chosen_goal = self.goals.iter_mut().position(|g| g.can_use(ctx));
        self.running_goal = chosen_goal;
        if let Some(i) = chosen_goal {
            self.goals[i].tick(ctx);
        }
        chosen_goal
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn test_entity() -> Entity {
        Entity::mob(1, 54, [0.0, 0.0, 0.0]) // Zombie
    }

    #[test]
    fn spawn_caps_math() {
        assert_eq!(spawn_caps(289), (70, 10, 5, 15));
        assert_eq!(spawn_caps(0), (0, 0, 0, 0));
        assert_eq!(spawn_caps(578), (140, 20, 10, 30));
        // floor(): 70*144/289=34, 10*144/289=4, 5*144/289=2, 15*144/289=7
        assert_eq!(spawn_caps(144), (34, 4, 2, 7));
        // 70*288/289 = 69 (floor), others just under full cap
        assert_eq!(spawn_caps(288), (69, 9, 4, 14));
    }

    #[test]
    fn spawn_position_boundaries() {
        assert!(spawn_position_valid(true, 24.0));
        assert!(spawn_position_valid(true, 128.0));
        assert!(spawn_position_valid(true, 50.0));
        assert!(!spawn_position_valid(true, 23.999));
        assert!(!spawn_position_valid(true, 128.001));
        assert!(!spawn_position_valid(false, 50.0));
    }

    /// First seed (from 0) whose first nextInt(800) draw is/isn't 0.
    fn seed_with_first_draw_zero(want_zero: bool) -> i64 {
        (0..100_000)
            .find(|&s| (JavaRandom::new(s).next_int_bound(800) == 0) == want_zero)
            .expect("seed search")
    }

    #[test]
    fn despawn_never_draws_outside_random_band() {
        // persistent: never, no draw — even beyond 128.
        let mut r = JavaRandom::new(42);
        let before = r.raw_seed();
        assert!(!can_despawn(1_000.0, true, &mut r));
        assert_eq!(r.raw_seed(), before);

        // <= 32: never, no draw (32 itself included).
        for d in [0.0, 10.0, 32.0] {
            let mut r = JavaRandom::new(42);
            let before = r.raw_seed();
            assert!(!can_despawn(d, false, &mut r), "dist {d}");
            assert_eq!(r.raw_seed(), before, "dist {d} must not draw");
        }

        // > 128: instant, no draw — even on a seed that would draw != 0.
        let seed = seed_with_first_draw_zero(false);
        let mut r = JavaRandom::new(seed);
        let before = r.raw_seed();
        assert!(can_despawn(128.001, false, &mut r));
        assert!(can_despawn(1_000.0, false, &mut r));
        assert_eq!(r.raw_seed(), before);
    }

    #[test]
    fn despawn_random_band_consumes_exactly_one_draw() {
        // 32 < dist <= 128: result is (nextInt(800) == 0), one draw.
        for seed_zero in [true, false] {
            let seed = seed_with_first_draw_zero(seed_zero);
            let mut r = JavaRandom::new(seed);
            let result = can_despawn(64.0, false, &mut r);
            assert_eq!(result, seed_zero);
            let mut expect = JavaRandom::new(seed);
            let _ = expect.next_int_bound(800);
            assert_eq!(r.raw_seed(), expect.raw_seed(), "exactly one draw");
        }
        // 128 is inside the random band, not the instant band.
        let seed = seed_with_first_draw_zero(false);
        let mut r = JavaRandom::new(seed);
        assert!(!can_despawn(128.0, false, &mut r));
        let seed = seed_with_first_draw_zero(true);
        let mut r = JavaRandom::new(seed);
        assert!(can_despawn(128.0, false, &mut r));
    }

    #[test]
    fn despawn_named_entity_persistent() {
        let mut e = test_entity();
        e.named = true;
        let mut r = JavaRandom::new(7);
        let before = r.raw_seed();
        assert!(!entity_can_despawn(&e, 500.0, &mut r));
        assert_eq!(r.raw_seed(), before);
    }

    #[test]
    fn mob_registry_table() {
        assert_eq!(mob_name(50), Some("Creeper"));
        assert_eq!(mob_size(50), Some((0.6, 1.8)));
        assert_eq!(EntityKind::Mob(51).name(), "Skeleton");
        assert_eq!(mob_size(51), Some((0.6, 1.95)));
        assert_eq!(mob_name(57), Some("PigZombie"));
        assert_eq!(mob_size(58), Some((0.6, 2.9))); // Enderman
        assert_eq!(mob_size(68), Some((0.85, 0.85))); // Guardian
        assert_eq!(mob_name(98), Some("Ocelot")); // not Ozelot
        assert_eq!(mob_name(100), Some("Horse")); // not EntityHorse
        assert_eq!(mob_name(120), Some("Villager"));
        assert_eq!(mob_name(999), None);
        assert_eq!(EntityKind::Mob(999).name(), "UnknownMob");
        // Eye heights: solid cases only.
        assert_eq!(EntityKind::Player.eye_height(1.8), 1.62);
        assert_eq!(EntityKind::Mob(58).eye_height(2.9), 2.55);
        let e = Entity::mob(9, 58, [0.0, 0.0, 0.0]);
        assert_eq!((e.width, e.height, e.eye_height), (0.6, 2.9, 2.55));
        // Follow ranges.
        assert_eq!(EntityKind::Mob(54).follow_range(), 40.0);
        assert_eq!(EntityKind::Mob(58).follow_range(), 64.0);
        assert_eq!(EntityKind::Mob(56).follow_range(), 100.0);
        assert_eq!(EntityKind::Mob(61).follow_range(), 100.0);
        assert_eq!(EntityKind::Mob(90).follow_range(), 16.0);
    }

    #[test]
    fn spawn_type_namespaces_never_merge() {
        // Mob 50 = Creeper; Object 50 = PrimedTnt. Never merged.
        assert_eq!(
            EntityKind::from_spawn_type(SpawnNamespace::Mob, 50),
            Some(EntityKind::Mob(50))
        );
        assert_eq!(
            EntityKind::from_spawn_type(SpawnNamespace::Object, 50),
            Some(EntityKind::PrimedTnt)
        );
        assert_eq!(EntityKind::from_spawn_mob(51), Some(EntityKind::Mob(51)));
        assert_eq!(EntityKind::from_spawn_type(SpawnNamespace::Mob, 999), None);
        assert_eq!(
            EntityKind::from_spawn_type(SpawnNamespace::Object, 99),
            None
        );
        assert_eq!(
            EntityKind::from_spawn_type(SpawnNamespace::Object, 1_000),
            None
        );
    }

    #[test]
    fn object_registry_and_internal_ids() {
        assert_eq!(object_internal_id(1), Some(41)); // Boat
        assert_eq!(object_internal_id(2), Some(1)); // Item
        assert_eq!(object_internal_id(51), Some(200)); // EnderCrystal
        assert_eq!(object_internal_id(60), Some(10)); // Arrow
        assert_eq!(object_internal_id(70), Some(21)); // FallingSand
        assert_eq!(object_name(90), Some("FishingFloat"));
        assert_eq!(object_internal_id(90), None);
        assert_eq!(object_internal_id(99), None);
        assert_eq!(
            EntityKind::from_spawn_object(2, 0),
            Some(EntityKind::Item {
                slot: SimpleStack::default()
            })
        );
        assert_eq!(
            EntityKind::from_spawn_object(60, 0),
            Some(EntityKind::Arrow)
        );
    }

    #[test]
    fn minecart_variants_and_object_data() {
        // Type-byte distinction (vanilla): 10/11/12.
        assert_eq!(
            EntityKind::from_spawn_object(10, 0),
            Some(EntityKind::MinecartRideable)
        );
        assert_eq!(
            EntityKind::from_spawn_object(11, 0),
            Some(EntityKind::MinecartChest)
        );
        assert_eq!(
            EntityKind::from_spawn_object(12, 0),
            Some(EntityKind::MinecartFurnace)
        );
        // object_data subtype on type 10.
        assert_eq!(
            EntityKind::from_spawn_object(10, 1),
            Some(EntityKind::MinecartChest)
        );
        assert_eq!(
            EntityKind::from_spawn_object(10, 2),
            Some(EntityKind::MinecartFurnace)
        );
        assert_eq!(
            EntityKind::from_spawn_type(SpawnNamespace::Object, 10),
            Some(EntityKind::MinecartRideable)
        );
    }

    #[test]
    fn select_goal_first_priority_usable() {
        let mut watch = WatchClosest::new(1.0);
        let mut wander = Wander::new(1.0);
        let mut e = test_entity();
        e.on_ground = true;
        e.yaw = 90.0;
        let mut ctx = AiContext::new(&mut e);
        // No nearby entity: WatchClosest (idx 0) unusable, Wander wins.
        let mut goals: Vec<&mut dyn Goal> = vec![&mut watch, &mut wander];
        assert_eq!(select_goal(&mut goals, &ctx), Some(1));
        ctx.nearby_entities.push([0.5, 0.0, 0.0]);
        assert_eq!(select_goal(&mut goals, &ctx), Some(0));
    }

    #[test]
    fn scheduler_preempts_by_priority_and_ticks_target() {
        let mut sched = AiScheduler::new();
        sched.add_target(Box::new(HurtByTarget));
        sched.add_goal(Box::new(Panic::default()));
        sched.add_goal(Box::new(Wander::new(1.0)));

        let mut e = test_entity();
        e.on_ground = true;
        e.yaw = 0.0; // facing +z
        let mut ctx = AiContext::new(&mut e);

        // Not hurt: Wander (idx 1) runs, walks forward (+z at speed 1).
        assert_eq!(sched.tick(&mut ctx), Some(1));
        assert_eq!(ctx.entity.vel[2], 1.0);
        assert_eq!(ctx.target, None);

        // Hurt by attacker at -z: HurtByTarget sets target, Panic
        // (idx 0) pre-empts Wander and flees toward +z.
        ctx.hurt_recently = true;
        ctx.attacker_pos = Some([0.0, 0.0, -5.0]);
        assert_eq!(sched.tick(&mut ctx), Some(0));
        assert_eq!(ctx.target, Some([0.0, 0.0, -5.0]));
        assert!(ctx.entity.vel[2] > 0.0, "fleeing away from -z attacker");
        assert_eq!(sched.running_target, Some(0));
    }

    #[test]
    fn nearest_attackable_selects_closest_in_range() {
        let mut task = NearestAttackable::new(10.0, true);
        let mut e = test_entity();
        let mut ctx = AiContext::new(&mut e);
        ctx.nearby_entities = vec![[100.0, 0.0, 0.0], [3.0, 0.0, 0.0]];
        assert!(task.can_use(&ctx));
        task.tick(&mut ctx);
        assert_eq!(ctx.target, Some([3.0, 0.0, 0.0]));

        let mut far = NearestAttackable::new(2.0, false);
        assert!(!far.can_use(&ctx), "closest is beyond 2.0 range");
    }

    #[test]
    fn wander_tick_moves_and_resets_cooldown() {
        let mut wander = Wander::new(0.5);
        let mut e = test_entity();
        e.on_ground = true;
        e.yaw = 90.0; // facing -x
        let mut ctx = AiContext::new(&mut e);
        assert!(wander.can_use(&ctx));
        wander.tick(&mut ctx);
        assert_eq!(wander.cooldown, 40);
        assert!(
            (ctx.entity.vel[0] + 0.5).abs() < 1e-6,
            "vel x = {}",
            ctx.entity.vel[0]
        );
        assert!(ctx.entity.vel[2].abs() < 1e-6);
    }

    #[test]
    fn attack_on_collide_deals_damage_in_range() {
        let mut atk = AttackOnCollide::new(1.0, 3.0);
        let mut e = test_entity();
        let mut ctx = AiContext::new(&mut e);
        ctx.target = Some([1.0, 0.0, 0.0]);
        assert!(atk.can_use(&ctx));
        atk.tick(&mut ctx);
        assert_eq!(ctx.damage_dealt, 3.0);
        // Cooldown blocks an immediate second hit.
        atk.tick(&mut ctx);
        assert_eq!(ctx.damage_dealt, 3.0);
    }
}
