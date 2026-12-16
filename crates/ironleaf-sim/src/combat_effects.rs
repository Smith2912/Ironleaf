//! Clean-room MC 26.3 status effects (40), potions (46), tools/armor, combat,
//! enchanting (43 enchantments), anvils, XP progression, and beds/respawn.

use crate::survival_mechanics::{
    AIR_REFILL_PER_TICK, MAX_AIR_TICKS, MAX_HEALTH, SurvivalVitals, VitalsTickOutcome,
};
use ironleaf_model::{
    BlockId, BlockPos, DimensionId, FluidId, VanillaBlockState, VanillaItemId, WorldAccess,
    blocks::{self, FLAG_TOOL_REQUIRED},
    items::{self, ToolKind, ToolTier},
};

pub const EFFECT_COUNT: usize = 40;
pub const POTION_COUNT: usize = 46;
pub const ENCHANTMENT_COUNT: usize = 43;
pub const MAX_ANVIL_LEVEL_COST: u32 = 40;
pub const SHIELD_AXE_DISABLE_TICKS: u32 = 100;
pub const SHIELD_BLOCK_DELAY_TICKS: u32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EffectId(pub u8);

impl EffectId {
    pub const SPEED: Self = Self(0);
    pub const SLOWNESS: Self = Self(1);
    pub const HASTE: Self = Self(2);
    pub const MINING_FATIGUE: Self = Self(3);
    pub const STRENGTH: Self = Self(4);
    pub const INSTANT_HEALTH: Self = Self(5);
    pub const INSTANT_DAMAGE: Self = Self(6);
    pub const JUMP_BOOST: Self = Self(7);
    pub const NAUSEA: Self = Self(8);
    pub const REGENERATION: Self = Self(9);
    pub const RESISTANCE: Self = Self(10);
    pub const FIRE_RESISTANCE: Self = Self(11);
    pub const WATER_BREATHING: Self = Self(12);
    pub const INVISIBILITY: Self = Self(13);
    pub const BLINDNESS: Self = Self(14);
    pub const NIGHT_VISION: Self = Self(15);
    pub const HUNGER: Self = Self(16);
    pub const WEAKNESS: Self = Self(17);
    pub const POISON: Self = Self(18);
    pub const WITHER: Self = Self(19);
    pub const HEALTH_BOOST: Self = Self(20);
    pub const ABSORPTION: Self = Self(21);
    pub const SATURATION: Self = Self(22);
    pub const GLOWING: Self = Self(23);
    pub const LEVITATION: Self = Self(24);
    pub const LUCK: Self = Self(25);
    pub const UNLUCK: Self = Self(26);
    pub const SLOW_FALLING: Self = Self(27);
    pub const CONDUIT_POWER: Self = Self(28);
    pub const DOLPHINS_GRACE: Self = Self(29);
    pub const BAD_OMEN: Self = Self(30);
    pub const HERO_OF_THE_VILLAGE: Self = Self(31);
    pub const DARKNESS: Self = Self(32);
    pub const TRIAL_OMEN: Self = Self(33);
    pub const RAID_OMEN: Self = Self(34);
    pub const WIND_CHARGED: Self = Self(35);
    pub const WEAVING: Self = Self(36);
    pub const OOZING: Self = Self(37);
    pub const INFESTED: Self = Self(38);
    pub const BREATH_OF_THE_NAUTILUS: Self = Self(39);
    #[inline]
    pub const fn is_valid(self) -> bool {
        (self.0 as usize) < EFFECT_COUNT
    }
    #[inline]
    pub fn meta(self) -> Option<&'static EffectMeta> {
        EFFECTS.get(usize::from(self.0))
    }
    #[inline]
    pub fn from_name(name: &str) -> Option<Self> {
        effect_from_name(name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectCategory {
    Beneficial,
    Harmful,
    Neutral,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectMeta {
    pub id: EffectId,
    pub name: &'static str,
    pub category: EffectCategory,
    pub color: u32,
    pub is_instant: bool,
}

pub static EFFECTS: [EffectMeta; EFFECT_COUNT] = [
    EffectMeta {
        id: EffectId(0),
        name: "speed",
        category: EffectCategory::Beneficial,
        color: 3402751,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(1),
        name: "slowness",
        category: EffectCategory::Harmful,
        color: 9154528,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(2),
        name: "haste",
        category: EffectCategory::Beneficial,
        color: 14270531,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(3),
        name: "mining_fatigue",
        category: EffectCategory::Harmful,
        color: 4866583,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(4),
        name: "strength",
        category: EffectCategory::Beneficial,
        color: 16762624,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(5),
        name: "instant_health",
        category: EffectCategory::Beneficial,
        color: 16262179,
        is_instant: true,
    },
    EffectMeta {
        id: EffectId(6),
        name: "instant_damage",
        category: EffectCategory::Harmful,
        color: 11101546,
        is_instant: true,
    },
    EffectMeta {
        id: EffectId(7),
        name: "jump_boost",
        category: EffectCategory::Beneficial,
        color: 16646020,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(8),
        name: "nausea",
        category: EffectCategory::Harmful,
        color: 5578058,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(9),
        name: "regeneration",
        category: EffectCategory::Beneficial,
        color: 13458603,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(10),
        name: "resistance",
        category: EffectCategory::Beneficial,
        color: 9520880,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(11),
        name: "fire_resistance",
        category: EffectCategory::Beneficial,
        color: 16750848,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(12),
        name: "water_breathing",
        category: EffectCategory::Beneficial,
        color: 10017472,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(13),
        name: "invisibility",
        category: EffectCategory::Beneficial,
        color: 16185078,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(14),
        name: "blindness",
        category: EffectCategory::Harmful,
        color: 2039587,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(15),
        name: "night_vision",
        category: EffectCategory::Beneficial,
        color: 12779366,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(16),
        name: "hunger",
        category: EffectCategory::Harmful,
        color: 5797459,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(17),
        name: "weakness",
        category: EffectCategory::Harmful,
        color: 4738376,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(18),
        name: "poison",
        category: EffectCategory::Harmful,
        color: 8889187,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(19),
        name: "wither",
        category: EffectCategory::Harmful,
        color: 7561558,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(20),
        name: "health_boost",
        category: EffectCategory::Beneficial,
        color: 16284963,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(21),
        name: "absorption",
        category: EffectCategory::Beneficial,
        color: 2445989,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(22),
        name: "saturation",
        category: EffectCategory::Beneficial,
        color: 16262179,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(23),
        name: "glowing",
        category: EffectCategory::Neutral,
        color: 9740385,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(24),
        name: "levitation",
        category: EffectCategory::Harmful,
        color: 13565951,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(25),
        name: "luck",
        category: EffectCategory::Beneficial,
        color: 5882118,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(26),
        name: "unluck",
        category: EffectCategory::Harmful,
        color: 12624973,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(27),
        name: "slow_falling",
        category: EffectCategory::Beneficial,
        color: 15978425,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(28),
        name: "conduit_power",
        category: EffectCategory::Beneficial,
        color: 1950417,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(29),
        name: "dolphins_grace",
        category: EffectCategory::Beneficial,
        color: 8954814,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(30),
        name: "bad_omen",
        category: EffectCategory::Neutral,
        color: 745784,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(31),
        name: "hero_of_the_village",
        category: EffectCategory::Beneficial,
        color: 4521796,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(32),
        name: "darkness",
        category: EffectCategory::Harmful,
        color: 2696993,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(33),
        name: "trial_omen",
        category: EffectCategory::Neutral,
        color: 1484454,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(34),
        name: "raid_omen",
        category: EffectCategory::Neutral,
        color: 14565464,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(35),
        name: "wind_charged",
        category: EffectCategory::Harmful,
        color: 12438015,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(36),
        name: "weaving",
        category: EffectCategory::Harmful,
        color: 7891290,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(37),
        name: "oozing",
        category: EffectCategory::Harmful,
        color: 10092451,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(38),
        name: "infested",
        category: EffectCategory::Harmful,
        color: 9214860,
        is_instant: false,
    },
    EffectMeta {
        id: EffectId(39),
        name: "breath_of_the_nautilus",
        category: EffectCategory::Beneficial,
        color: 65518,
        is_instant: false,
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PotionId(pub u8);

impl PotionId {
    pub const WATER: Self = Self(0);
    pub const MUNDANE: Self = Self(1);
    pub const THICK: Self = Self(2);
    pub const AWKWARD: Self = Self(3);
    pub const NIGHT_VISION: Self = Self(4);
    pub const LONG_NIGHT_VISION: Self = Self(5);
    pub const INVISIBILITY: Self = Self(6);
    pub const LONG_INVISIBILITY: Self = Self(7);
    pub const LEAPING: Self = Self(8);
    pub const LONG_LEAPING: Self = Self(9);
    pub const STRONG_LEAPING: Self = Self(10);
    pub const FIRE_RESISTANCE: Self = Self(11);
    pub const LONG_FIRE_RESISTANCE: Self = Self(12);
    pub const SWIFTNESS: Self = Self(13);
    pub const LONG_SWIFTNESS: Self = Self(14);
    pub const STRONG_SWIFTNESS: Self = Self(15);
    pub const SLOWNESS: Self = Self(16);
    pub const LONG_SLOWNESS: Self = Self(17);
    pub const STRONG_SLOWNESS: Self = Self(18);
    pub const TURTLE_MASTER: Self = Self(19);
    pub const LONG_TURTLE_MASTER: Self = Self(20);
    pub const STRONG_TURTLE_MASTER: Self = Self(21);
    pub const WATER_BREATHING: Self = Self(22);
    pub const LONG_WATER_BREATHING: Self = Self(23);
    pub const HEALING: Self = Self(24);
    pub const STRONG_HEALING: Self = Self(25);
    pub const HARMING: Self = Self(26);
    pub const STRONG_HARMING: Self = Self(27);
    pub const POISON: Self = Self(28);
    pub const LONG_POISON: Self = Self(29);
    pub const STRONG_POISON: Self = Self(30);
    pub const REGENERATION: Self = Self(31);
    pub const LONG_REGENERATION: Self = Self(32);
    pub const STRONG_REGENERATION: Self = Self(33);
    pub const STRENGTH: Self = Self(34);
    pub const LONG_STRENGTH: Self = Self(35);
    pub const STRONG_STRENGTH: Self = Self(36);
    pub const WEAKNESS: Self = Self(37);
    pub const LONG_WEAKNESS: Self = Self(38);
    pub const LUCK: Self = Self(39);
    pub const SLOW_FALLING: Self = Self(40);
    pub const LONG_SLOW_FALLING: Self = Self(41);
    pub const WIND_CHARGED: Self = Self(42);
    pub const WEAVING: Self = Self(43);
    pub const OOZING: Self = Self(44);
    pub const INFESTED: Self = Self(45);
    #[inline]
    pub const fn is_valid(self) -> bool {
        (self.0 as usize) < POTION_COUNT
    }
    #[inline]
    pub fn meta(self) -> Option<&'static PotionMeta> {
        POTIONS.get(usize::from(self.0))
    }
    #[inline]
    pub fn from_name(name: &str) -> Option<Self> {
        potion_from_name(name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PotionEffectSpec {
    pub effect: EffectId,
    pub duration: i32,
    pub amplifier: u8,
    pub ambient: bool,
    pub show_particles: bool,
    pub show_icon: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PotionMeta {
    pub id: PotionId,
    pub name: &'static str,
    pub base_name: &'static str,
    pub effects: &'static [PotionEffectSpec],
}

pub static POTIONS: [PotionMeta; POTION_COUNT] = [
    PotionMeta {
        id: PotionId(0),
        name: "water",
        base_name: "water",
        effects: &[],
    },
    PotionMeta {
        id: PotionId(1),
        name: "mundane",
        base_name: "mundane",
        effects: &[],
    },
    PotionMeta {
        id: PotionId(2),
        name: "thick",
        base_name: "thick",
        effects: &[],
    },
    PotionMeta {
        id: PotionId(3),
        name: "awkward",
        base_name: "awkward",
        effects: &[],
    },
    PotionMeta {
        id: PotionId(4),
        name: "night_vision",
        base_name: "night_vision",
        effects: &[PotionEffectSpec {
            effect: EffectId(15),
            duration: 3600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(5),
        name: "long_night_vision",
        base_name: "night_vision",
        effects: &[PotionEffectSpec {
            effect: EffectId(15),
            duration: 9600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(6),
        name: "invisibility",
        base_name: "invisibility",
        effects: &[PotionEffectSpec {
            effect: EffectId(13),
            duration: 3600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(7),
        name: "long_invisibility",
        base_name: "invisibility",
        effects: &[PotionEffectSpec {
            effect: EffectId(13),
            duration: 9600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(8),
        name: "leaping",
        base_name: "leaping",
        effects: &[PotionEffectSpec {
            effect: EffectId(7),
            duration: 3600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(9),
        name: "long_leaping",
        base_name: "leaping",
        effects: &[PotionEffectSpec {
            effect: EffectId(7),
            duration: 9600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(10),
        name: "strong_leaping",
        base_name: "leaping",
        effects: &[PotionEffectSpec {
            effect: EffectId(7),
            duration: 1800,
            amplifier: 1,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(11),
        name: "fire_resistance",
        base_name: "fire_resistance",
        effects: &[PotionEffectSpec {
            effect: EffectId(11),
            duration: 3600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(12),
        name: "long_fire_resistance",
        base_name: "fire_resistance",
        effects: &[PotionEffectSpec {
            effect: EffectId(11),
            duration: 9600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(13),
        name: "swiftness",
        base_name: "swiftness",
        effects: &[PotionEffectSpec {
            effect: EffectId(0),
            duration: 3600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(14),
        name: "long_swiftness",
        base_name: "swiftness",
        effects: &[PotionEffectSpec {
            effect: EffectId(0),
            duration: 9600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(15),
        name: "strong_swiftness",
        base_name: "swiftness",
        effects: &[PotionEffectSpec {
            effect: EffectId(0),
            duration: 1800,
            amplifier: 1,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(16),
        name: "slowness",
        base_name: "slowness",
        effects: &[PotionEffectSpec {
            effect: EffectId(1),
            duration: 1800,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(17),
        name: "long_slowness",
        base_name: "slowness",
        effects: &[PotionEffectSpec {
            effect: EffectId(1),
            duration: 4800,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(18),
        name: "strong_slowness",
        base_name: "slowness",
        effects: &[PotionEffectSpec {
            effect: EffectId(1),
            duration: 400,
            amplifier: 3,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(19),
        name: "turtle_master",
        base_name: "turtle_master",
        effects: &[
            PotionEffectSpec {
                effect: EffectId(1),
                duration: 400,
                amplifier: 3,
                ambient: false,
                show_particles: true,
                show_icon: true,
            },
            PotionEffectSpec {
                effect: EffectId(10),
                duration: 400,
                amplifier: 2,
                ambient: false,
                show_particles: true,
                show_icon: true,
            },
        ],
    },
    PotionMeta {
        id: PotionId(20),
        name: "long_turtle_master",
        base_name: "turtle_master",
        effects: &[
            PotionEffectSpec {
                effect: EffectId(1),
                duration: 800,
                amplifier: 3,
                ambient: false,
                show_particles: true,
                show_icon: true,
            },
            PotionEffectSpec {
                effect: EffectId(10),
                duration: 800,
                amplifier: 2,
                ambient: false,
                show_particles: true,
                show_icon: true,
            },
        ],
    },
    PotionMeta {
        id: PotionId(21),
        name: "strong_turtle_master",
        base_name: "turtle_master",
        effects: &[
            PotionEffectSpec {
                effect: EffectId(1),
                duration: 400,
                amplifier: 5,
                ambient: false,
                show_particles: true,
                show_icon: true,
            },
            PotionEffectSpec {
                effect: EffectId(10),
                duration: 400,
                amplifier: 3,
                ambient: false,
                show_particles: true,
                show_icon: true,
            },
        ],
    },
    PotionMeta {
        id: PotionId(22),
        name: "water_breathing",
        base_name: "water_breathing",
        effects: &[PotionEffectSpec {
            effect: EffectId(12),
            duration: 3600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(23),
        name: "long_water_breathing",
        base_name: "water_breathing",
        effects: &[PotionEffectSpec {
            effect: EffectId(12),
            duration: 9600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(24),
        name: "healing",
        base_name: "healing",
        effects: &[PotionEffectSpec {
            effect: EffectId(5),
            duration: 1,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(25),
        name: "strong_healing",
        base_name: "healing",
        effects: &[PotionEffectSpec {
            effect: EffectId(5),
            duration: 1,
            amplifier: 1,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(26),
        name: "harming",
        base_name: "harming",
        effects: &[PotionEffectSpec {
            effect: EffectId(6),
            duration: 1,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(27),
        name: "strong_harming",
        base_name: "harming",
        effects: &[PotionEffectSpec {
            effect: EffectId(6),
            duration: 1,
            amplifier: 1,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(28),
        name: "poison",
        base_name: "poison",
        effects: &[PotionEffectSpec {
            effect: EffectId(18),
            duration: 900,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(29),
        name: "long_poison",
        base_name: "poison",
        effects: &[PotionEffectSpec {
            effect: EffectId(18),
            duration: 1800,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(30),
        name: "strong_poison",
        base_name: "poison",
        effects: &[PotionEffectSpec {
            effect: EffectId(18),
            duration: 432,
            amplifier: 1,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(31),
        name: "regeneration",
        base_name: "regeneration",
        effects: &[PotionEffectSpec {
            effect: EffectId(9),
            duration: 900,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(32),
        name: "long_regeneration",
        base_name: "regeneration",
        effects: &[PotionEffectSpec {
            effect: EffectId(9),
            duration: 1800,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(33),
        name: "strong_regeneration",
        base_name: "regeneration",
        effects: &[PotionEffectSpec {
            effect: EffectId(9),
            duration: 450,
            amplifier: 1,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(34),
        name: "strength",
        base_name: "strength",
        effects: &[PotionEffectSpec {
            effect: EffectId(4),
            duration: 3600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(35),
        name: "long_strength",
        base_name: "strength",
        effects: &[PotionEffectSpec {
            effect: EffectId(4),
            duration: 9600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(36),
        name: "strong_strength",
        base_name: "strength",
        effects: &[PotionEffectSpec {
            effect: EffectId(4),
            duration: 1800,
            amplifier: 1,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(37),
        name: "weakness",
        base_name: "weakness",
        effects: &[PotionEffectSpec {
            effect: EffectId(17),
            duration: 1800,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(38),
        name: "long_weakness",
        base_name: "weakness",
        effects: &[PotionEffectSpec {
            effect: EffectId(17),
            duration: 4800,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(39),
        name: "luck",
        base_name: "luck",
        effects: &[PotionEffectSpec {
            effect: EffectId(25),
            duration: 6000,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(40),
        name: "slow_falling",
        base_name: "slow_falling",
        effects: &[PotionEffectSpec {
            effect: EffectId(27),
            duration: 1800,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(41),
        name: "long_slow_falling",
        base_name: "slow_falling",
        effects: &[PotionEffectSpec {
            effect: EffectId(27),
            duration: 4800,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(42),
        name: "wind_charged",
        base_name: "wind_charged",
        effects: &[PotionEffectSpec {
            effect: EffectId(35),
            duration: 3600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(43),
        name: "weaving",
        base_name: "weaving",
        effects: &[PotionEffectSpec {
            effect: EffectId(36),
            duration: 3600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(44),
        name: "oozing",
        base_name: "oozing",
        effects: &[PotionEffectSpec {
            effect: EffectId(37),
            duration: 3600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
    PotionMeta {
        id: PotionId(45),
        name: "infested",
        base_name: "infested",
        effects: &[PotionEffectSpec {
            effect: EffectId(38),
            duration: 3600,
            amplifier: 0,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }],
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EnchantmentId(pub u8);

impl EnchantmentId {
    pub const AQUA_AFFINITY: Self = Self(0);
    pub const BANE_OF_ARTHROPODS: Self = Self(1);
    pub const BINDING_CURSE: Self = Self(2);
    pub const BLAST_PROTECTION: Self = Self(3);
    pub const BREACH: Self = Self(4);
    pub const CHANNELING: Self = Self(5);
    pub const DENSITY: Self = Self(6);
    pub const DEPTH_STRIDER: Self = Self(7);
    pub const EFFICIENCY: Self = Self(8);
    pub const FEATHER_FALLING: Self = Self(9);
    pub const FIRE_ASPECT: Self = Self(10);
    pub const FIRE_PROTECTION: Self = Self(11);
    pub const FLAME: Self = Self(12);
    pub const FORTUNE: Self = Self(13);
    pub const FROST_WALKER: Self = Self(14);
    pub const IMPALING: Self = Self(15);
    pub const INFINITY: Self = Self(16);
    pub const KNOCKBACK: Self = Self(17);
    pub const LOOTING: Self = Self(18);
    pub const LOYALTY: Self = Self(19);
    pub const LUCK_OF_THE_SEA: Self = Self(20);
    pub const LUNGE: Self = Self(21);
    pub const LURE: Self = Self(22);
    pub const MENDING: Self = Self(23);
    pub const MULTISHOT: Self = Self(24);
    pub const PIERCING: Self = Self(25);
    pub const POWER: Self = Self(26);
    pub const PROJECTILE_PROTECTION: Self = Self(27);
    pub const PROTECTION: Self = Self(28);
    pub const PUNCH: Self = Self(29);
    pub const QUICK_CHARGE: Self = Self(30);
    pub const RESPIRATION: Self = Self(31);
    pub const RIPTIDE: Self = Self(32);
    pub const SHARPNESS: Self = Self(33);
    pub const SILK_TOUCH: Self = Self(34);
    pub const SMITE: Self = Self(35);
    pub const SOUL_SPEED: Self = Self(36);
    pub const SWEEPING_EDGE: Self = Self(37);
    pub const SWIFT_SNEAK: Self = Self(38);
    pub const THORNS: Self = Self(39);
    pub const UNBREAKING: Self = Self(40);
    pub const VANISHING_CURSE: Self = Self(41);
    pub const WIND_BURST: Self = Self(42);
    #[inline]
    pub const fn is_valid(self) -> bool {
        (self.0 as usize) < ENCHANTMENT_COUNT
    }
    #[inline]
    pub fn meta(self) -> Option<&'static EnchantmentMeta> {
        ENCHANTMENTS.get(usize::from(self.0))
    }
    #[inline]
    pub fn from_name(name: &str) -> Option<Self> {
        enchantment_from_name(name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExclusiveGroup {
    None,
    Damage,
    Armor,
    Boots,
    Bow,
    Crossbow,
    Mining,
    Riptide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnchantmentMeta {
    pub id: EnchantmentId,
    pub name: &'static str,
    pub weight: u8,
    pub max_level: u8,
    pub anvil_cost: u8,
    pub min_cost_base: i32,
    pub min_cost_per_level: i32,
    pub max_cost_base: i32,
    pub max_cost_per_level: i32,
    pub exclusive_group: ExclusiveGroup,
    pub supported_mask: u32,
    pub primary_mask: u32,
    pub is_treasure: bool,
    pub is_curse: bool,
    pub in_enchanting_table: bool,
    pub on_random_loot: bool,
}

pub static ENCHANTMENTS: [EnchantmentMeta; ENCHANTMENT_COUNT] = [
    EnchantmentMeta {
        id: EnchantmentId(0),
        name: "aqua_affinity",
        weight: 2,
        max_level: 1,
        anvil_cost: 4,
        min_cost_base: 1,
        min_cost_per_level: 0,
        max_cost_base: 41,
        max_cost_per_level: 0,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000200,
        primary_mask: 0x00000200,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(1),
        name: "bane_of_arthropods",
        weight: 5,
        max_level: 5,
        anvil_cost: 2,
        min_cost_base: 5,
        min_cost_per_level: 8,
        max_cost_base: 25,
        max_cost_per_level: 8,
        exclusive_group: ExclusiveGroup::Damage,
        supported_mask: 0x00100000,
        primary_mask: 0x00002000,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(2),
        name: "binding_curse",
        weight: 1,
        max_level: 1,
        anvil_cost: 8,
        min_cost_base: 25,
        min_cost_per_level: 0,
        max_cost_base: 50,
        max_cost_per_level: 0,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000020,
        primary_mask: 0x00000020,
        is_treasure: true,
        is_curse: true,
        in_enchanting_table: false,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(3),
        name: "blast_protection",
        weight: 2,
        max_level: 4,
        anvil_cost: 4,
        min_cost_base: 5,
        min_cost_per_level: 8,
        max_cost_base: 13,
        max_cost_per_level: 8,
        exclusive_group: ExclusiveGroup::Armor,
        supported_mask: 0x00000001,
        primary_mask: 0x00000001,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(4),
        name: "breach",
        weight: 2,
        max_level: 4,
        anvil_cost: 4,
        min_cost_base: 15,
        min_cost_per_level: 9,
        max_cost_base: 65,
        max_cost_per_level: 9,
        exclusive_group: ExclusiveGroup::Damage,
        supported_mask: 0x00001000,
        primary_mask: 0x00001000,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(5),
        name: "channeling",
        weight: 1,
        max_level: 1,
        anvil_cost: 8,
        min_cost_base: 25,
        min_cost_per_level: 0,
        max_cost_base: 50,
        max_cost_per_level: 0,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00040000,
        primary_mask: 0x00040000,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(6),
        name: "density",
        weight: 5,
        max_level: 5,
        anvil_cost: 2,
        min_cost_base: 5,
        min_cost_per_level: 8,
        max_cost_base: 25,
        max_cost_per_level: 8,
        exclusive_group: ExclusiveGroup::Damage,
        supported_mask: 0x00001000,
        primary_mask: 0x00001000,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(7),
        name: "depth_strider",
        weight: 2,
        max_level: 3,
        anvil_cost: 4,
        min_cost_base: 10,
        min_cost_per_level: 10,
        max_cost_base: 25,
        max_cost_per_level: 10,
        exclusive_group: ExclusiveGroup::Boots,
        supported_mask: 0x00000100,
        primary_mask: 0x00000100,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(8),
        name: "efficiency",
        weight: 10,
        max_level: 5,
        anvil_cost: 1,
        min_cost_base: 1,
        min_cost_per_level: 10,
        max_cost_base: 51,
        max_cost_per_level: 10,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00004000,
        primary_mask: 0x00004000,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(9),
        name: "feather_falling",
        weight: 5,
        max_level: 4,
        anvil_cost: 2,
        min_cost_base: 5,
        min_cost_per_level: 6,
        max_cost_base: 11,
        max_cost_per_level: 6,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000100,
        primary_mask: 0x00000100,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(10),
        name: "fire_aspect",
        weight: 2,
        max_level: 2,
        anvil_cost: 4,
        min_cost_base: 10,
        min_cost_per_level: 20,
        max_cost_base: 60,
        max_cost_per_level: 20,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000040,
        primary_mask: 0x00002000,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(11),
        name: "fire_protection",
        weight: 5,
        max_level: 4,
        anvil_cost: 2,
        min_cost_base: 10,
        min_cost_per_level: 8,
        max_cost_base: 18,
        max_cost_per_level: 8,
        exclusive_group: ExclusiveGroup::Armor,
        supported_mask: 0x00000001,
        primary_mask: 0x00000001,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(12),
        name: "flame",
        weight: 2,
        max_level: 1,
        anvil_cost: 4,
        min_cost_base: 20,
        min_cost_per_level: 0,
        max_cost_base: 50,
        max_cost_per_level: 0,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000002,
        primary_mask: 0x00000002,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(13),
        name: "fortune",
        weight: 2,
        max_level: 3,
        anvil_cost: 4,
        min_cost_base: 15,
        min_cost_per_level: 9,
        max_cost_base: 65,
        max_cost_per_level: 9,
        exclusive_group: ExclusiveGroup::Mining,
        supported_mask: 0x00008000,
        primary_mask: 0x00008000,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(14),
        name: "frost_walker",
        weight: 2,
        max_level: 2,
        anvil_cost: 4,
        min_cost_base: 10,
        min_cost_per_level: 10,
        max_cost_base: 25,
        max_cost_per_level: 10,
        exclusive_group: ExclusiveGroup::Boots,
        supported_mask: 0x00000100,
        primary_mask: 0x00000100,
        is_treasure: true,
        is_curse: false,
        in_enchanting_table: false,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(15),
        name: "impaling",
        weight: 2,
        max_level: 5,
        anvil_cost: 4,
        min_cost_base: 1,
        min_cost_per_level: 8,
        max_cost_base: 21,
        max_cost_per_level: 8,
        exclusive_group: ExclusiveGroup::Damage,
        supported_mask: 0x00040000,
        primary_mask: 0x00040000,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(16),
        name: "infinity",
        weight: 1,
        max_level: 1,
        anvil_cost: 8,
        min_cost_base: 20,
        min_cost_per_level: 0,
        max_cost_base: 50,
        max_cost_per_level: 0,
        exclusive_group: ExclusiveGroup::Bow,
        supported_mask: 0x00000002,
        primary_mask: 0x00000002,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(17),
        name: "knockback",
        weight: 5,
        max_level: 2,
        anvil_cost: 2,
        min_cost_base: 5,
        min_cost_per_level: 20,
        max_cost_base: 55,
        max_cost_per_level: 20,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00002000,
        primary_mask: 0x00002000,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(18),
        name: "looting",
        weight: 2,
        max_level: 3,
        anvil_cost: 4,
        min_cost_base: 15,
        min_cost_per_level: 9,
        max_cost_base: 65,
        max_cost_per_level: 9,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00002000,
        primary_mask: 0x00002000,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(19),
        name: "loyalty",
        weight: 5,
        max_level: 3,
        anvil_cost: 2,
        min_cost_base: 12,
        min_cost_per_level: 7,
        max_cost_base: 50,
        max_cost_per_level: 0,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00040000,
        primary_mask: 0x00040000,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(20),
        name: "luck_of_the_sea",
        weight: 2,
        max_level: 3,
        anvil_cost: 4,
        min_cost_base: 15,
        min_cost_per_level: 9,
        max_cost_base: 65,
        max_cost_per_level: 9,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000080,
        primary_mask: 0x00000080,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(21),
        name: "lunge",
        weight: 5,
        max_level: 3,
        anvil_cost: 2,
        min_cost_base: 5,
        min_cost_per_level: 8,
        max_cost_base: 25,
        max_cost_per_level: 8,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000800,
        primary_mask: 0x00000800,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(22),
        name: "lure",
        weight: 2,
        max_level: 3,
        anvil_cost: 4,
        min_cost_base: 15,
        min_cost_per_level: 9,
        max_cost_base: 65,
        max_cost_per_level: 9,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000080,
        primary_mask: 0x00000080,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(23),
        name: "mending",
        weight: 2,
        max_level: 1,
        anvil_cost: 4,
        min_cost_base: 25,
        min_cost_per_level: 25,
        max_cost_base: 75,
        max_cost_per_level: 25,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000010,
        primary_mask: 0x00000010,
        is_treasure: true,
        is_curse: false,
        in_enchanting_table: false,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(24),
        name: "multishot",
        weight: 2,
        max_level: 1,
        anvil_cost: 4,
        min_cost_base: 20,
        min_cost_per_level: 0,
        max_cost_base: 50,
        max_cost_per_level: 0,
        exclusive_group: ExclusiveGroup::Crossbow,
        supported_mask: 0x00000008,
        primary_mask: 0x00000008,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(25),
        name: "piercing",
        weight: 10,
        max_level: 4,
        anvil_cost: 1,
        min_cost_base: 1,
        min_cost_per_level: 10,
        max_cost_base: 50,
        max_cost_per_level: 0,
        exclusive_group: ExclusiveGroup::Crossbow,
        supported_mask: 0x00000008,
        primary_mask: 0x00000008,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(26),
        name: "power",
        weight: 10,
        max_level: 5,
        anvil_cost: 1,
        min_cost_base: 1,
        min_cost_per_level: 10,
        max_cost_base: 16,
        max_cost_per_level: 10,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000002,
        primary_mask: 0x00000002,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(27),
        name: "projectile_protection",
        weight: 5,
        max_level: 4,
        anvil_cost: 2,
        min_cost_base: 3,
        min_cost_per_level: 6,
        max_cost_base: 9,
        max_cost_per_level: 6,
        exclusive_group: ExclusiveGroup::Armor,
        supported_mask: 0x00000001,
        primary_mask: 0x00000001,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(28),
        name: "protection",
        weight: 10,
        max_level: 4,
        anvil_cost: 1,
        min_cost_base: 1,
        min_cost_per_level: 11,
        max_cost_base: 12,
        max_cost_per_level: 11,
        exclusive_group: ExclusiveGroup::Armor,
        supported_mask: 0x00000001,
        primary_mask: 0x00000001,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(29),
        name: "punch",
        weight: 2,
        max_level: 2,
        anvil_cost: 4,
        min_cost_base: 12,
        min_cost_per_level: 20,
        max_cost_base: 37,
        max_cost_per_level: 20,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000002,
        primary_mask: 0x00000002,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(30),
        name: "quick_charge",
        weight: 5,
        max_level: 3,
        anvil_cost: 2,
        min_cost_base: 12,
        min_cost_per_level: 20,
        max_cost_base: 50,
        max_cost_per_level: 0,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000008,
        primary_mask: 0x00000008,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(31),
        name: "respiration",
        weight: 2,
        max_level: 3,
        anvil_cost: 4,
        min_cost_base: 10,
        min_cost_per_level: 10,
        max_cost_base: 40,
        max_cost_per_level: 10,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000200,
        primary_mask: 0x00000200,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(32),
        name: "riptide",
        weight: 2,
        max_level: 3,
        anvil_cost: 4,
        min_cost_base: 17,
        min_cost_per_level: 7,
        max_cost_base: 50,
        max_cost_per_level: 0,
        exclusive_group: ExclusiveGroup::Riptide,
        supported_mask: 0x00040000,
        primary_mask: 0x00040000,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(33),
        name: "sharpness",
        weight: 10,
        max_level: 5,
        anvil_cost: 1,
        min_cost_base: 1,
        min_cost_per_level: 11,
        max_cost_base: 21,
        max_cost_per_level: 11,
        exclusive_group: ExclusiveGroup::Damage,
        supported_mask: 0x00010000,
        primary_mask: 0x00002000,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(34),
        name: "silk_touch",
        weight: 1,
        max_level: 1,
        anvil_cost: 8,
        min_cost_base: 15,
        min_cost_per_level: 0,
        max_cost_base: 65,
        max_cost_per_level: 0,
        exclusive_group: ExclusiveGroup::Mining,
        supported_mask: 0x00008000,
        primary_mask: 0x00008000,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(35),
        name: "smite",
        weight: 5,
        max_level: 5,
        anvil_cost: 2,
        min_cost_base: 5,
        min_cost_per_level: 8,
        max_cost_base: 25,
        max_cost_per_level: 8,
        exclusive_group: ExclusiveGroup::Damage,
        supported_mask: 0x00100000,
        primary_mask: 0x00002000,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(36),
        name: "soul_speed",
        weight: 1,
        max_level: 3,
        anvil_cost: 8,
        min_cost_base: 10,
        min_cost_per_level: 10,
        max_cost_base: 25,
        max_cost_per_level: 10,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000100,
        primary_mask: 0x00000100,
        is_treasure: true,
        is_curse: false,
        in_enchanting_table: false,
        on_random_loot: false,
    },
    EnchantmentMeta {
        id: EnchantmentId(37),
        name: "sweeping_edge",
        weight: 2,
        max_level: 3,
        anvil_cost: 4,
        min_cost_base: 5,
        min_cost_per_level: 9,
        max_cost_base: 20,
        max_cost_per_level: 9,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00020000,
        primary_mask: 0x00020000,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(38),
        name: "swift_sneak",
        weight: 1,
        max_level: 3,
        anvil_cost: 8,
        min_cost_base: 25,
        min_cost_per_level: 25,
        max_cost_base: 75,
        max_cost_per_level: 25,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000400,
        primary_mask: 0x00000400,
        is_treasure: true,
        is_curse: false,
        in_enchanting_table: false,
        on_random_loot: false,
    },
    EnchantmentMeta {
        id: EnchantmentId(39),
        name: "thorns",
        weight: 1,
        max_level: 3,
        anvil_cost: 8,
        min_cost_base: 10,
        min_cost_per_level: 20,
        max_cost_base: 60,
        max_cost_per_level: 20,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000001,
        primary_mask: 0x00000004,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(40),
        name: "unbreaking",
        weight: 5,
        max_level: 3,
        anvil_cost: 2,
        min_cost_base: 5,
        min_cost_per_level: 8,
        max_cost_base: 55,
        max_cost_per_level: 8,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00000010,
        primary_mask: 0x00000010,
        is_treasure: false,
        is_curse: false,
        in_enchanting_table: true,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(41),
        name: "vanishing_curse",
        weight: 1,
        max_level: 1,
        anvil_cost: 8,
        min_cost_base: 25,
        min_cost_per_level: 0,
        max_cost_base: 50,
        max_cost_per_level: 0,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00080000,
        primary_mask: 0x00080000,
        is_treasure: true,
        is_curse: true,
        in_enchanting_table: false,
        on_random_loot: true,
    },
    EnchantmentMeta {
        id: EnchantmentId(42),
        name: "wind_burst",
        weight: 2,
        max_level: 3,
        anvil_cost: 4,
        min_cost_base: 15,
        min_cost_per_level: 9,
        max_cost_base: 65,
        max_cost_per_level: 9,
        exclusive_group: ExclusiveGroup::None,
        supported_mask: 0x00001000,
        primary_mask: 0x00001000,
        is_treasure: true,
        is_curse: false,
        in_enchanting_table: false,
        on_random_loot: false,
    },
];

static ITEM_ENCHANTABLE_MASKS: [u32; 1658] = [
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x080020,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x080010,
    0x080010, 0x000000, 0x080030, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x080231, 0x000000, 0x000000, 0x000000, 0x080010, 0x000000, 0x000000,
    0x080012, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x1b2050,
    0x08c010, 0x08c010, 0x19c010, 0x08c010, 0x1b2050, 0x08c010, 0x08c010, 0x19c010, 0x08c010,
    0x1b2050, 0x08c010, 0x08c010, 0x19c010, 0x08c010, 0x1b2050, 0x08c010, 0x08c010, 0x19c010,
    0x08c010, 0x1b2050, 0x08c010, 0x08c010, 0x19c010, 0x08c010, 0x1b2050, 0x08c010, 0x08c010,
    0x19c010, 0x08c010, 0x1b2050, 0x08c010, 0x08c010, 0x19c010, 0x08c010, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x080231, 0x080035, 0x080431,
    0x080131, 0x080231, 0x080035, 0x080431, 0x080131, 0x080231, 0x080035, 0x080431, 0x080131,
    0x080231, 0x080035, 0x080431, 0x080131, 0x080231, 0x080035, 0x080431, 0x080131, 0x080231,
    0x080035, 0x080431, 0x080131, 0x080231, 0x080035, 0x080431, 0x080131, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x080000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x080090, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x084010, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x181050, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x080020, 0x080020,
    0x080020, 0x080020, 0x080020, 0x080020, 0x080020, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x080010, 0x192850, 0x192850,
    0x192850, 0x192850, 0x192850, 0x192850, 0x192850, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x0c0010, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x080018, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x080010, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000,
];

const MINE_PICKAXE: u16 = 1 << 0;
const MINE_AXE: u16 = 1 << 1;
const MINE_SHOVEL: u16 = 1 << 2;
const MINE_HOE: u16 = 1 << 3;
const NEEDS_STONE: u16 = 1 << 4;
const NEEDS_IRON: u16 = 1 << 5;
const NEEDS_DIAMOND: u16 = 1 << 6;
const BLOCK_LEAVES: u16 = 1 << 7;
const BLOCK_WOOL: u16 = 1 << 8;
const BLOCK_COBWEB: u16 = 1 << 9;
const BLOCK_BAMBOO: u16 = 1 << 10;

static BLOCK_MINING_FLAGS: [u16; 1286] = [
    0x0000, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0004, 0x0004, 0x0004, 0x0004,
    0x0001, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0004, 0x0004, 0x0004, 0x0004, 0x0004, 0x0021, 0x0021, 0x0011, 0x0011,
    0x0001, 0x0001, 0x0001, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0004, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0088, 0x0088,
    0x0088, 0x0088, 0x0088, 0x0088, 0x0088, 0x0088, 0x0088, 0x0088, 0x0088, 0x0088, 0x0088, 0x0088,
    0x0008, 0x0008, 0x0000, 0x0011, 0x0011, 0x0011, 0x0001, 0x0001, 0x0001, 0x0001, 0x0002, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0008, 0x0001, 0x0001, 0x0001, 0x0200, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001, 0x0001, 0x0100, 0x0100, 0x0100, 0x0100, 0x0100,
    0x0100, 0x0100, 0x0100, 0x0100, 0x0100, 0x0100, 0x0100, 0x0100, 0x0100, 0x0100, 0x0100, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0021, 0x0011, 0x0001, 0x0000, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0001, 0x0041, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0001, 0x0002, 0x0002, 0x0002, 0x0000, 0x0021, 0x0021, 0x0021, 0x0002, 0x0000,
    0x0004, 0x0001, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0002, 0x0001, 0x0001, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0000, 0x0001, 0x0001, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0021, 0x0021, 0x0000, 0x0000,
    0x0001, 0x0004, 0x0001, 0x0004, 0x0000, 0x0000, 0x0004, 0x0000, 0x0002, 0x0002, 0x0001, 0x0004,
    0x0004, 0x0001, 0x0001, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0002, 0x0002, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0002, 0x0002, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0002, 0x0002, 0x0002, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0000, 0x0002, 0x0002, 0x0000, 0x0000, 0x0000, 0x0000, 0x0002, 0x0002, 0x0000, 0x0002,
    0x0001, 0x0001, 0x0001, 0x0004, 0x0000, 0x0000, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0000, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0000, 0x0000, 0x0001,
    0x0000, 0x0000, 0x0002, 0x0000, 0x0001, 0x0021, 0x0021, 0x0001, 0x0000, 0x0000, 0x0021, 0x0002,
    0x0002, 0x0002, 0x0000, 0x0000, 0x0001, 0x0001, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0001, 0x0001, 0x0001, 0x0002, 0x0001, 0x0001, 0x0000, 0x0002,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0000, 0x0000, 0x0000, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0000, 0x0008, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001, 0x0001, 0x0001, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0001, 0x0001, 0x0001, 0x0001, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0002, 0x0002, 0x0000, 0x0002, 0x0002, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0004, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001, 0x0008, 0x0001,
    0x0001, 0x0000, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0004, 0x0004, 0x0004, 0x0004, 0x0004, 0x0004, 0x0004, 0x0004, 0x0004, 0x0004, 0x0004, 0x0004,
    0x0004, 0x0004, 0x0004, 0x0004, 0x0000, 0x0000, 0x0008, 0x0000, 0x0000, 0x0000, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0001, 0x0001, 0x0400, 0x0402, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0000, 0x0002, 0x0002, 0x0001, 0x0001, 0x0002, 0x0002, 0x0001, 0x0002,
    0x0002, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0002, 0x0002, 0x0000, 0x0002, 0x0002, 0x0002, 0x0002, 0x0001, 0x0000, 0x0008, 0x0000,
    0x0000, 0x0002, 0x0002, 0x0002, 0x0002, 0x0001, 0x0000, 0x0008, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002,
    0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0002, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0002, 0x0008, 0x0002, 0x0002, 0x0000, 0x0000, 0x0041, 0x0041, 0x0041,
    0x0041, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0000, 0x0000, 0x0008, 0x0008, 0x0008, 0x0008, 0x0008, 0x0008, 0x0011, 0x0011, 0x0011, 0x0011,
    0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011,
    0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011,
    0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011,
    0x0011, 0x0011, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0011, 0x0011,
    0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011,
    0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011,
    0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0011, 0x0001, 0x0001,
    0x0001, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0008, 0x0000, 0x0000, 0x0000, 0x0008, 0x0002,
    0x0002, 0x0000, 0x0000, 0x0004, 0x0004, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001,
    0x0001, 0x0001, 0x0001, 0x0011, 0x0011, 0x0021, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0011, 0x0000, 0x0000, 0x0001, 0x0008, 0x0008, 0x0000, 0x0000, 0x0000, 0x0000,
    0x0000, 0x0000,
];

// ---------------------------------------------------------------------------
// Name Lookups
// ---------------------------------------------------------------------------

#[inline]
fn strip_mc(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

pub fn effect_from_name(name: &str) -> Option<EffectId> {
    let key = strip_mc(name);
    EFFECTS.iter().find(|e| e.name == key).map(|e| e.id)
}

pub fn potion_from_name(name: &str) -> Option<PotionId> {
    let key = strip_mc(name);
    POTIONS.iter().find(|p| p.name == key).map(|p| p.id)
}

pub fn enchantment_from_name(name: &str) -> Option<EnchantmentId> {
    let key = strip_mc(name);
    let idx = ENCHANTMENTS.binary_search_by(|m| m.name.cmp(key)).ok()?;
    Some(ENCHANTMENTS[idx].id)
}

#[inline]
pub fn item_supports_enchantment(item: VanillaItemId, ench: EnchantmentId) -> bool {
    let Some(mask) = ITEM_ENCHANTABLE_MASKS.get(item.0 as usize).copied() else {
        return false;
    };
    let Some(meta) = ench.meta() else {
        return false;
    };
    (mask & meta.supported_mask) != 0
}

#[inline]
pub fn item_primary_enchantment(item: VanillaItemId, ench: EnchantmentId) -> bool {
    let Some(mask) = ITEM_ENCHANTABLE_MASKS.get(item.0 as usize).copied() else {
        return false;
    };
    let Some(meta) = ench.meta() else {
        return false;
    };
    (mask & meta.primary_mask) != 0
}

#[inline]
pub fn enchantments_compatible(a: EnchantmentId, b: EnchantmentId) -> bool {
    if a == b {
        return false;
    }
    let (Some(ma), Some(mb)) = (a.meta(), b.meta()) else {
        return false;
    };
    use EnchantmentId as E;
    !matches!(
        (a, b),
        (E::RIPTIDE, E::CHANNELING | E::LOYALTY)
            | (E::CHANNELING | E::LOYALTY, E::RIPTIDE)
            | (E::INFINITY, E::MENDING)
            | (E::MENDING, E::INFINITY)
    ) && (ma.exclusive_group == ExclusiveGroup::None || ma.exclusive_group != mb.exclusive_group)
}

// ---------------------------------------------------------------------------
// Active Status Effects & Potions
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveEffect {
    pub id: EffectId,
    /// Remaining ticks (`-1` = infinite).
    pub duration: i32,
    pub amplifier: u8,
    pub ambient: bool,
    pub show_particles: bool,
    pub show_icon: bool,
}

impl ActiveEffect {
    pub const fn new(id: EffectId, duration: i32, amplifier: u8) -> Self {
        Self {
            id,
            duration,
            amplifier,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct EffectTickOutcome {
    pub heal: f32,
    pub damage: f32,
    pub magic_damage: f32,
    pub exhaustion: f32,
    pub food_gain: u8,
    pub saturation_gain: f32,
    pub expired: Vec<EffectId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EffectSet {
    active: Vec<ActiveEffect>,
}

impl EffectSet {
    pub fn new() -> Self {
        Self { active: Vec::new() }
    }

    pub fn as_slice(&self) -> &[ActiveEffect] {
        &self.active
    }

    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
    }

    pub fn get(&self, id: EffectId) -> Option<&ActiveEffect> {
        self.active.iter().find(|e| e.id == id)
    }

    pub fn has(&self, id: EffectId) -> bool {
        self.get(id).is_some()
    }

    pub fn amplifier(&self, id: EffectId) -> Option<u8> {
        self.get(id).map(|e| e.amplifier)
    }

    /// Applies or upgrades an effect following MC `LivingEntity.addEffect` / `MobEffectInstance.update`.
    pub fn apply(&mut self, incoming: ActiveEffect) {
        if !incoming.id.is_valid() || incoming.duration == 0 {
            return;
        }
        if incoming.id.meta().is_some_and(|m| m.is_instant) {
            return;
        }
        if let Some(existing) = self.active.iter_mut().find(|e| e.id == incoming.id) {
            if incoming.amplifier > existing.amplifier {
                *existing = incoming;
            } else if incoming.amplifier == existing.amplifier
                && (incoming.duration == -1
                    || (existing.duration != -1 && incoming.duration > existing.duration))
            {
                existing.duration = incoming.duration;
                existing.ambient = incoming.ambient;
                existing.show_particles = incoming.show_particles;
                existing.show_icon = incoming.show_icon;
            }
        } else {
            self.active.push(incoming);
        }
    }

    pub fn remove(&mut self, id: EffectId) -> Option<ActiveEffect> {
        let pos = self.active.iter().position(|e| e.id == id)?;
        Some(self.active.remove(pos))
    }

    /// Drinking a milk bucket clears all active status effects.
    pub fn cure_milk(&mut self) -> Vec<ActiveEffect> {
        core::mem::take(&mut self.active)
    }

    /// Advances all active effects by 1 server tick, computing regeneration, poison, wither, hunger, and saturation.
    pub fn tick(&mut self, health: f32, max_health: f32, food: u8) -> EffectTickOutcome {
        let mut out = EffectTickOutcome::default();
        let mut idx = 0_usize;
        while idx < self.active.len() {
            let eff = self.active[idx];
            let dur = eff.duration;
            let amp = eff.amplifier;
            match eff.id {
                EffectId::REGENERATION => {
                    let interval = (50_i32 >> amp.min(5)).max(1);
                    if (dur == -1 || dur % interval == 0) && health < max_health {
                        out.heal += 1.0_f32.min(max_health - health);
                    }
                }
                EffectId::POISON => {
                    let interval = (25_i32 >> amp.min(4)).max(1);
                    if (dur == -1 || dur % interval == 0) && health > 1.0 {
                        out.magic_damage += (health - 1.0).min(1.0);
                    }
                }
                EffectId::WITHER => {
                    let interval = (40_i32 >> amp.min(5)).max(1);
                    if dur == -1 || dur % interval == 0 {
                        out.damage += 1.0;
                    }
                }
                EffectId::HUNGER => {
                    out.exhaustion += 0.005 * f32::from(amp.saturating_add(1));
                }
                EffectId::SATURATION => {
                    let level = amp.saturating_add(1);
                    let add_food = level.min(20_u8.saturating_sub(food));
                    out.food_gain = out.food_gain.saturating_add(add_food);
                    out.saturation_gain += 2.0 * f32::from(level);
                }
                _ => {}
            }

            if dur > 0 {
                let next_dur = dur - 1;
                if next_dur == 0 {
                    out.expired.push(eff.id);
                    self.active.remove(idx);
                    continue;
                }
                self.active[idx].duration = next_dur;
            }
            idx += 1;
        }
        out
    }

    pub fn speed_multiplier(&self) -> f32 {
        let mut mult = 1.0_f32;
        if let Some(amp) = self.amplifier(EffectId::SPEED) {
            mult += 0.2 * f32::from(amp.saturating_add(1));
        }
        if let Some(amp) = self.amplifier(EffectId::SLOWNESS) {
            mult -= 0.15 * f32::from(amp.saturating_add(1));
        }
        mult.max(0.0)
    }

    pub fn attack_damage_bonus(&self) -> f32 {
        let mut bonus = 0.0_f32;
        if let Some(amp) = self.amplifier(EffectId::STRENGTH) {
            bonus += 3.0 * f32::from(amp.saturating_add(1));
        }
        if let Some(amp) = self.amplifier(EffectId::WEAKNESS) {
            bonus -= 4.0 * f32::from(amp.saturating_add(1));
        }
        bonus
    }

    pub fn attack_speed_multiplier(&self) -> f32 {
        let mut mult = 1.0_f32;
        if let Some(amp) = self.amplifier(EffectId::HASTE) {
            mult += 0.1 * f32::from(amp.saturating_add(1));
        }
        if let Some(amp) = self.amplifier(EffectId::MINING_FATIGUE) {
            mult -= 0.1 * f32::from(amp.saturating_add(1));
        }
        mult.max(0.1)
    }

    pub fn mining_speed_multiplier(&self) -> f32 {
        let mut mult = 1.0_f32;
        let dig_amp = match (
            self.amplifier(EffectId::HASTE),
            self.amplifier(EffectId::CONDUIT_POWER),
        ) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        };
        if let Some(amp) = dig_amp {
            mult *= 1.0 + 0.2 * f32::from(amp.saturating_add(1));
        }
        if let Some(amp) = self.amplifier(EffectId::MINING_FATIGUE) {
            let factor = match amp {
                0 => 0.3,
                1 => 0.09,
                2 => 0.027,
                _ => 0.00081,
            };
            mult *= factor;
        }
        mult
    }

    pub fn damage_resistance_factor(&self) -> f32 {
        let Some(amp) = self.amplifier(EffectId::RESISTANCE) else {
            return 1.0;
        };
        let absorb = (25_i32 - (i32::from(amp) + 1) * 5).max(0);
        (absorb as f32) / 25.0
    }

    pub fn max_health_bonus(&self) -> f32 {
        self.amplifier(EffectId::HEALTH_BOOST)
            .map_or(0.0, |amp| 4.0 * f32::from(amp.saturating_add(1)))
    }

    pub fn absorption_amount(&self) -> f32 {
        self.amplifier(EffectId::ABSORPTION)
            .map_or(0.0, |amp| 4.0 * f32::from(amp.saturating_add(1)))
    }

    pub fn jump_boost_velocity_bonus(&self) -> f32 {
        self.amplifier(EffectId::JUMP_BOOST)
            .map_or(0.0, |amp| 0.1 * f32::from(amp.saturating_add(1)))
    }

    pub fn luck_bonus(&self) -> f32 {
        let pos = self
            .amplifier(EffectId::LUCK)
            .map_or(0.0, |a| f32::from(a.saturating_add(1)));
        let neg = self
            .amplifier(EffectId::UNLUCK)
            .map_or(0.0, |a| f32::from(a.saturating_add(1)));
        pos - neg
    }

    #[inline]
    pub fn is_fire_immune(&self) -> bool {
        self.has(EffectId::FIRE_RESISTANCE)
    }

    #[inline]
    pub fn can_breathe_underwater(&self) -> bool {
        self.has(EffectId::WATER_BREATHING) || self.has(EffectId::CONDUIT_POWER)
    }

    #[inline]
    pub fn pauses_air_depletion(&self) -> bool {
        self.has(EffectId::BREATH_OF_THE_NAUTILUS)
    }

    #[inline]
    pub fn has_night_vision(&self) -> bool {
        self.has(EffectId::NIGHT_VISION) || self.has(EffectId::CONDUIT_POWER)
    }

    /// Returns MC `GameRenderer.getNightVisionScale` factor (`0.0..=1.0`).
    pub fn night_vision_scale(&self) -> f32 {
        if let Some(eff) = self.get(EffectId::NIGHT_VISION) {
            if eff.duration == -1 || eff.duration > 200 {
                return 1.0;
            }
            let phase = (eff.duration as f32) * std::f32::consts::PI * 0.2;
            return 0.7 + phase.sin() * 0.3;
        }
        if self.has(EffectId::CONDUIT_POWER) {
            return 1.0;
        }
        0.0
    }

    #[inline]
    pub fn has_blindness(&self) -> bool {
        self.has(EffectId::BLINDNESS)
    }

    #[inline]
    pub fn has_darkness(&self) -> bool {
        self.has(EffectId::DARKNESS)
    }

    #[inline]
    pub fn has_nausea(&self) -> bool {
        self.has(EffectId::NAUSEA)
    }

    #[inline]
    pub fn is_invisible(&self) -> bool {
        self.has(EffectId::INVISIBILITY)
    }

    #[inline]
    pub fn is_glowing(&self) -> bool {
        self.has(EffectId::GLOWING)
    }

    #[inline]
    pub fn can_sprint(&self) -> bool {
        !self.has(EffectId::BLINDNESS)
    }

    /// Returns MC `LivingEntity.getVisibilityPercent` multiplier (`0.0..=1.0`).
    pub fn visibility_multiplier(&self, armor_pieces_worn: u8, sneaking: bool) -> f32 {
        let mut visibility = if sneaking { 0.8_f32 } else { 1.0_f32 };
        if self.has(EffectId::INVISIBILITY) {
            let armor_frac = f32::from(armor_pieces_worn.min(4)) / 4.0;
            let inv_factor = (0.7 * armor_frac).max(0.1);
            visibility *= inv_factor;
        }
        if self.has(EffectId::BLINDNESS) {
            visibility *= 0.8;
        }
        visibility.clamp(0.0, 1.0)
    }

    #[inline]
    pub fn safe_fall_distance_bonus(&self) -> f32 {
        self.amplifier(EffectId::JUMP_BOOST)
            .map_or(0.0, |amp| f32::from(amp.saturating_add(1)))
    }

    #[inline]
    pub fn negates_fall_damage(&self) -> bool {
        self.has(EffectId::SLOW_FALLING)
    }

    #[inline]
    pub fn slow_falling_gravity(&self, base_gravity: f64, current_vy: f64) -> f64 {
        if current_vy <= 0.0 && self.has(EffectId::SLOW_FALLING) {
            base_gravity.min(0.01)
        } else {
            base_gravity
        }
    }

    /// Returns MC `LivingEntity.travelInAir` vertical delta from Levitation (`None` if inactive).
    #[inline]
    pub fn levitation_delta_vy(&self, current_vy: f64) -> Option<f64> {
        let amp = self.amplifier(EffectId::LEVITATION)?;
        Some((0.05 * f64::from(amp.saturating_add(1)) - current_vy) * 0.2)
    }

    /// Returns MC `LivingEntity` horizontal water drag (`0.96` with Dolphin's Grace, `0.80` default).
    #[inline]
    pub fn water_drag_factor(&self) -> f32 {
        if self.has(EffectId::DOLPHINS_GRACE) {
            0.96
        } else {
            0.80
        }
    }

    /// Returns MC `WeavingMobEffect` cobweb movement speed multiplier (`0.5` vs `0.25`).
    #[inline]
    pub fn cobweb_speed_multiplier(&self) -> f32 {
        if self.has(EffectId::WEAVING) {
            0.5
        } else {
            0.25
        }
    }

    /// Returns MC `ConduitPower` underwater mining speed factor (`1.0` if inactive or not in water).
    #[inline]
    pub fn conduit_mining_multiplier(&self, in_water: bool) -> f32 {
        if !in_water {
            return 1.0;
        }
        match self.amplifier(EffectId::CONDUIT_POWER) {
            Some(amp) => 1.0 + 0.2 * f32::from(amp.saturating_add(1)),
            None => 1.0,
        }
    }

    /// Applies MC `Villager` Hero of the Village emerald discount (`0.3 + 0.0625 * amp`, min `1`).
    pub fn villager_trade_discount(&self, base_cost: u32) -> u32 {
        let Some(amp) = self.amplifier(EffectId::HERO_OF_THE_VILLAGE) else {
            return base_cost;
        };
        if base_cost <= 1 {
            return base_cost;
        }
        let ratio = 0.3_f64 + 0.0625_f64 * f64::from(amp);
        let discount = (f64::from(base_cost) * ratio).floor() as u32;
        base_cost.saturating_sub(discount).max(1)
    }

    /// Converts active `BadOmen` into `RaidOmen` (`600` ticks) or `TrialOmen` (`18000` ticks).
    pub fn try_trigger_bad_omen(
        &mut self,
        in_village: bool,
        in_trial_spawner: bool,
    ) -> Option<EffectId> {
        let bad = self.get(EffectId::BAD_OMEN).copied()?;
        if in_village {
            self.remove(EffectId::BAD_OMEN);
            self.apply(ActiveEffect::new(EffectId::RAID_OMEN, 600, bad.amplifier));
            return Some(EffectId::RAID_OMEN);
        }
        if in_trial_spawner {
            self.remove(EffectId::BAD_OMEN);
            let dur = 18_000_i32.saturating_mul(i32::from(bad.amplifier.saturating_add(1)));
            self.apply(ActiveEffect::new(EffectId::TRIAL_OMEN, dur, bad.amplifier));
            return Some(EffectId::TRIAL_OMEN);
        }
        None
    }

    /// Removes all `Harmful` active effects, returning those removed.
    pub fn clear_harmful(&mut self) -> Vec<ActiveEffect> {
        let mut removed = Vec::new();
        let mut kept = Vec::with_capacity(self.active.len());
        for eff in self.active.drain(..) {
            if eff
                .id
                .meta()
                .is_some_and(|m| m.category == EffectCategory::Harmful)
            {
                removed.push(eff);
            } else {
                kept.push(eff);
            }
        }
        self.active = kept;
        removed
    }

    /// Applies Resistance, Fire Resistance, Slow Falling, and Absorption to incoming damage.
    /// Returns the remaining damage to apply to `health` after updating `absorption`.
    pub fn apply_damage_with_effects(
        &self,
        raw_damage: f32,
        kind: DamageKind,
        absorption: &mut f32,
    ) -> f32 {
        if raw_damage <= 0.0 || !raw_damage.is_finite() {
            return 0.0;
        }
        if kind == DamageKind::Fire && self.is_fire_immune() {
            return 0.0;
        }
        if kind == DamageKind::Fall && self.negates_fall_damage() {
            return 0.0;
        }
        let mut dmg = mitigate_damage(raw_damage, kind, 0.0, 0.0, 0, self, 0);
        if dmg <= 0.0 {
            return 0.0;
        }
        if *absorption > 0.0 {
            let absorbed = (*absorption).min(dmg);
            *absorption -= absorbed;
            dmg -= absorbed;
        }
        dmg.max(0.0)
    }

    /// Evaluates `Infested` on-hurt silverfish spawn (`10%` chance for `1..=2` silverfish).
    pub fn on_hurt_silverfish_count(&self, chance_roll_unit: f32, count_roll_unit: f32) -> u8 {
        if !self.has(EffectId::INFESTED) || chance_roll_unit >= 0.10 {
            return 0;
        }
        if count_roll_unit < 0.5 { 1 } else { 2 }
    }

    /// Evaluates `WindCharged`, `Weaving`, and `Oozing` on-death trigger outputs.
    pub fn on_death_outcomes(&self, cobweb_roll_unit: f32) -> DeathEffectOutcome {
        DeathEffectOutcome {
            wind_burst: self.has(EffectId::WIND_CHARGED),
            cobwebs_spawned: if self.has(EffectId::WEAVING) {
                if cobweb_roll_unit < 0.5 { 2 } else { 3 }
            } else {
                0
            },
            slimes_spawned: if self.has(EffectId::OOZING) { 2 } else { 0 },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeathEffectOutcome {
    pub wind_burst: bool,
    pub cobwebs_spawned: u8,
    pub slimes_spawned: u8,
}

/// Evaluates `InstantHealth` / `InstantDamage` (`(heal, magic_damage)`).
pub fn apply_instant_effect(
    id: EffectId,
    amplifier: u8,
    scale: f32,
    is_undead: bool,
) -> (f32, f32) {
    let clamped_scale = scale.clamp(0.0, 1.0);
    let is_heal = id == EffectId::INSTANT_HEALTH;
    let is_harm = id == EffectId::INSTANT_DAMAGE;
    if !is_heal && !is_harm {
        return (0.0, 0.0);
    }
    let base = if is_heal {
        f32::from(4_u16 << amplifier.min(4))
    } else {
        f32::from(6_u16 << amplifier.min(4))
    };
    let amount = base * clamped_scale;
    if (is_heal && !is_undead) || (is_harm && is_undead) {
        (amount, 0.0)
    } else {
        (0.0, amount)
    }
}

/// Result of checking Totem of Undying death protection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TotemRescueOutcome {
    pub rescued: bool,
    pub consumed_offhand: bool,
    pub consumed_mainhand: bool,
}

/// Attempts Totem of Undying rescue on fatal damage (`LivingEntity.checkTotemDeathProtection`).
/// Clears harmful effects, sets health to `1.0`, and grants Regeneration II (900t),
/// Fire Resistance I (800t), and Absorption II (100t).
pub fn try_totem_rescue(
    vitals: &mut SurvivalVitals,
    effects: &mut EffectSet,
    mainhand_item: &mut Option<VanillaItemId>,
    offhand_item: &mut Option<VanillaItemId>,
    bypasses_invulnerability: bool,
) -> TotemRescueOutcome {
    if vitals.health > 0.0 || bypasses_invulnerability {
        return TotemRescueOutcome::default();
    }
    let Some(totem_id) = items::item_from_name("totem_of_undying") else {
        return TotemRescueOutcome::default();
    };
    let mut consumed_offhand = false;
    let mut consumed_mainhand = false;
    if *offhand_item == Some(totem_id) {
        *offhand_item = None;
        consumed_offhand = true;
    } else if *mainhand_item == Some(totem_id) {
        *mainhand_item = None;
        consumed_mainhand = true;
    } else {
        return TotemRescueOutcome::default();
    }

    vitals.health = 1.0;
    effects.clear_harmful();
    effects.apply(ActiveEffect::new(EffectId::REGENERATION, 900, 1));
    effects.apply(ActiveEffect::new(EffectId::ABSORPTION, 100, 1));
    effects.apply(ActiveEffect::new(EffectId::FIRE_RESISTANCE, 800, 0));
    TotemRescueOutcome {
        rescued: true,
        consumed_offhand,
        consumed_mainhand,
    }
}

/// Combined per-tick survival vitals + active status effects outcome.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CoupledVitalsOutcome {
    pub vitals: VitalsTickOutcome,
    pub effects: EffectTickOutcome,
    pub totem_rescue: TotemRescueOutcome,
    pub effective_max_health: f32,
    pub absorption_remaining: f32,
}

/// Couples `SurvivalVitals::tick` with `EffectSet` (Hunger, Saturation, Regeneration, Poison,
/// Wither, Health Boost, Absorption, Resistance, Water Breathing, Conduit Power, Breath of the
/// Nautilus) and Totem of Undying rescue.
pub fn tick_vitals_with_effects(
    vitals: &mut SurvivalVitals,
    effects: &mut EffectSet,
    in_water: bool,
    absorption: &mut f32,
    mainhand_item: &mut Option<VanillaItemId>,
    offhand_item: &mut Option<VanillaItemId>,
) -> CoupledVitalsOutcome {
    let effective_max_health = MAX_HEALTH + effects.max_health_bonus();
    let max_abs = effects.absorption_amount();
    if *absorption > max_abs {
        *absorption = max_abs;
    }
    if vitals.health <= 0.0 {
        return CoupledVitalsOutcome {
            effective_max_health,
            absorption_remaining: *absorption,
            ..CoupledVitalsOutcome::default()
        };
    }

    let prev_health = vitals.health;
    vitals.health = vitals.health.min(effective_max_health);

    let eff_out = effects.tick(vitals.health, effective_max_health, vitals.food);
    vitals.add_exhaustion(eff_out.exhaustion);
    if eff_out.food_gain > 0 {
        vitals.food = vitals.food.saturating_add(eff_out.food_gain).min(20);
    }
    if eff_out.saturation_gain > 0.0 && eff_out.saturation_gain.is_finite() {
        vitals.saturation =
            (vitals.saturation + eff_out.saturation_gain).min(f32::from(vitals.food));
    }

    let breathes_underwater = effects.can_breathe_underwater();
    let pauses_air = effects.pauses_air_depletion();
    let saved_air = vitals.air_ticks;
    let effective_in_water = in_water && !breathes_underwater && !pauses_air;

    let mut v_out = vitals.tick(effective_in_water);
    if in_water && pauses_air && !breathes_underwater {
        vitals.air_ticks = saved_air;
    } else if breathes_underwater && in_water {
        vitals.air_ticks = vitals
            .air_ticks
            .saturating_add(AIR_REFILL_PER_TICK)
            .min(MAX_AIR_TICKS);
        vitals.drown_timer = 0;
    }

    // Extend natural regeneration cap when Health Boost raises max_health above 20.0.
    if effective_max_health > MAX_HEALTH
        && vitals.health >= MAX_HEALTH
        && vitals.health < effective_max_health
    {
        if vitals.food >= 20 && vitals.saturation > 0.0 {
            vitals.regen_timer = vitals.regen_timer.saturating_add(1);
            if vitals.regen_timer >= 10 {
                let sat_spent = vitals.saturation.min(6.0);
                let heal = (sat_spent / 6.0).min(effective_max_health - vitals.health);
                vitals.health = (vitals.health + heal).min(effective_max_health);
                vitals.add_exhaustion(sat_spent);
                vitals.regen_timer = 0;
                v_out.healed += heal;
            }
        } else if vitals.food >= 18 {
            vitals.regen_timer = vitals.regen_timer.saturating_add(1);
            if vitals.regen_timer >= 80 {
                let heal = 1.0_f32.min(effective_max_health - vitals.health);
                vitals.health = (vitals.health + heal).min(effective_max_health);
                vitals.add_exhaustion(6.0);
                vitals.regen_timer = 0;
                v_out.healed += heal;
            }
        }
    }

    if eff_out.heal > 0.0 {
        let actual_heal = eff_out
            .heal
            .min((effective_max_health - vitals.health).max(0.0));
        vitals.health = (vitals.health + actual_heal).min(effective_max_health);
        v_out.healed += actual_heal;
    }

    if eff_out.magic_damage > 0.0 {
        let poison_dmg =
            effects.apply_damage_with_effects(eff_out.magic_damage, DamageKind::Magic, absorption);
        if poison_dmg > 0.0 && vitals.health > 1.0 {
            let applied = poison_dmg.min(vitals.health - 1.0);
            vitals.health -= applied;
            v_out.damage_taken += applied;
        }
    }

    if eff_out.damage > 0.0 {
        let wither_dmg =
            effects.apply_damage_with_effects(eff_out.damage, DamageKind::Wither, absorption);
        if wither_dmg > 0.0 {
            let applied = wither_dmg.min(vitals.health);
            vitals.health = (vitals.health - wither_dmg).max(0.0);
            v_out.damage_taken += applied;
        }
    }

    let totem_rescue = try_totem_rescue(vitals, effects, mainhand_item, offhand_item, false);
    if totem_rescue.rescued {
        *absorption = effects.absorption_amount();
        v_out.died = false;
    } else {
        v_out.died = prev_health > 0.0 && vitals.health <= 0.0;
    }
    v_out.vitals_changed = v_out.vitals_changed
        || (vitals.health - prev_health).abs() > f32::EPSILON
        || totem_rescue.rescued;

    CoupledVitalsOutcome {
        vitals: v_out,
        effects: eff_out,
        totem_rescue,
        effective_max_health,
        absorption_remaining: *absorption,
    }
}

impl SurvivalVitals {
    /// Advances vitals by 1 tick coupled with `effects`.
    pub fn tick_with_effects(
        &mut self,
        effects: &mut EffectSet,
        in_water: bool,
    ) -> CoupledVitalsOutcome {
        let mut absorption = effects.absorption_amount();
        let mut mainhand = None;
        let mut offhand = None;
        tick_vitals_with_effects(
            self,
            effects,
            in_water,
            &mut absorption,
            &mut mainhand,
            &mut offhand,
        )
    }
}

/// Applies a potion (`0..=45`) with `scale` (`1.0` drinkable/splash center, `0.25` lingering).
/// Returns `(instant_heal, instant_magic_damage)`.
pub fn apply_potion(
    effects: &mut EffectSet,
    potion: PotionId,
    scale: f32,
    is_undead: bool,
) -> (f32, f32) {
    apply_potion_with_duration_scale(effects, potion, scale, 1.0, is_undead)
}

/// Application intensity affects every effect. A stack's duration multiplier
/// affects only timed effects and may extend them beyond their base duration.
pub fn apply_potion_with_duration_scale(
    effects: &mut EffectSet,
    potion: PotionId,
    intensity: f32,
    duration_scale: f32,
    is_undead: bool,
) -> (f32, f32) {
    let Some(meta) = potion.meta() else {
        return (0.0, 0.0);
    };
    let mut heal = 0.0_f32;
    let mut damage = 0.0_f32;
    let intensity = intensity.clamp(0.0, 1.0);
    for spec in meta.effects {
        if spec.effect.meta().is_some_and(|m| m.is_instant) {
            let (h, d) = apply_instant_effect(spec.effect, spec.amplifier, intensity, is_undead);
            heal += h;
            damage += d;
            continue;
        }
        let duration = (spec.duration as f32 * intensity * duration_scale).round() as i32;
        if duration > 0 {
            effects.apply(ActiveEffect {
                id: spec.effect,
                duration,
                amplifier: spec.amplifier,
                ambient: spec.ambient,
                show_particles: spec.show_particles,
                show_icon: spec.show_icon,
            });
        }
    }
    (heal, damage)
}

// ---------------------------------------------------------------------------
// Mining Speed, Harvest Tiers, and Unbreaking Durability
// ---------------------------------------------------------------------------

#[inline]
pub fn block_mining_flags(block: BlockId) -> u16 {
    BLOCK_MINING_FLAGS
        .get(usize::from(block.0))
        .copied()
        .unwrap_or(0)
}

#[inline]
const fn tier_harvest_level(tier: ToolTier) -> u8 {
    match tier {
        ToolTier::Wood | ToolTier::Gold => 0,
        ToolTier::Stone | ToolTier::Copper => 1,
        ToolTier::Iron => 2,
        ToolTier::Diamond | ToolTier::Netherite => 3,
    }
}

pub fn is_correct_tool_for_drops(block: BlockId, tool: Option<VanillaItemId>) -> bool {
    let flags = block_mining_flags(block);
    let required_level = if (flags & NEEDS_DIAMOND) != 0 {
        3
    } else if (flags & NEEDS_IRON) != 0 {
        2
    } else if (flags & NEEDS_STONE) != 0 {
        1
    } else {
        0
    };

    // Level zero includes wood-tier tools. Stone still requires a pickaxe
    // even though it has no higher-tier requirement.
    if required_level == 0
        && blocks::default_state(block)
            .is_some_and(|state| blocks::state_flags(state) & FLAG_TOOL_REQUIRED == 0)
    {
        return true;
    }
    let Some(meta) = tool.and_then(items::item_meta) else {
        return false;
    };
    let Some(kind) = meta.tool_kind else {
        return false;
    };

    if kind == ToolKind::Shears && ((flags & (BLOCK_LEAVES | BLOCK_COBWEB | BLOCK_WOOL)) != 0) {
        return true;
    }
    if kind == ToolKind::Sword && (flags & BLOCK_COBWEB) != 0 {
        return true;
    }

    let matches_family = match kind {
        ToolKind::Pickaxe => (flags & MINE_PICKAXE) != 0,
        ToolKind::Axe => (flags & MINE_AXE) != 0,
        ToolKind::Shovel => (flags & MINE_SHOVEL) != 0,
        ToolKind::Hoe => (flags & MINE_HOE) != 0,
        _ => false,
    };
    if !matches_family {
        return false;
    }
    let tool_level = meta.tool_tier.map_or(0, tier_harvest_level);
    tool_level >= required_level
}

pub fn can_harvest_state(state: VanillaBlockState, tool: Option<VanillaItemId>) -> bool {
    let Some(block) = blocks::state_to_block(state) else {
        return false;
    };
    let requires_tool = (blocks::state_flags(state) & FLAG_TOOL_REQUIRED) != 0;
    if !requires_tool {
        return true;
    }
    is_correct_tool_for_drops(block, tool)
}

pub fn block_destroy_speed(
    block: BlockId,
    tool: Option<VanillaItemId>,
    efficiency_level: u8,
    effects: &EffectSet,
    in_water_without_aqua_affinity: bool,
    on_ground: bool,
) -> f32 {
    let flags = block_mining_flags(block);
    let mut speed = 1.0_f32;
    if let Some(meta) = tool.and_then(items::item_meta)
        && let Some(kind) = meta.tool_kind
    {
        let effective = match kind {
            ToolKind::Pickaxe => (flags & MINE_PICKAXE) != 0,
            ToolKind::Axe => (flags & MINE_AXE) != 0,
            ToolKind::Shovel => (flags & MINE_SHOVEL) != 0,
            ToolKind::Hoe => (flags & MINE_HOE) != 0,
            ToolKind::Shears => (flags & (BLOCK_LEAVES | BLOCK_WOOL | BLOCK_COBWEB)) != 0,
            ToolKind::Sword => (flags & (BLOCK_COBWEB | BLOCK_BAMBOO)) != 0,
            _ => false,
        };
        if effective {
            speed = if kind == ToolKind::Shears {
                if (flags & (BLOCK_LEAVES | BLOCK_COBWEB)) != 0 {
                    15.0
                } else if (flags & BLOCK_WOOL) != 0 {
                    5.0
                } else {
                    1.0
                }
            } else if kind == ToolKind::Sword && (flags & BLOCK_BAMBOO) != 0 {
                30.0
            } else {
                meta.mining_speed
            };
        }
    }

    modified_mining_speed(
        speed,
        efficiency_level,
        effects,
        in_water_without_aqua_affinity,
        on_ground,
    )
}

pub fn modified_mining_speed(
    mut speed: f32,
    efficiency_level: u8,
    effects: &EffectSet,
    in_water_without_aqua_affinity: bool,
    on_ground: bool,
) -> f32 {
    if speed > 1.0 && efficiency_level > 0 {
        let lvl = f32::from(efficiency_level);
        speed += lvl * lvl + 1.0;
    }
    speed *= effects.mining_speed_multiplier();
    if in_water_without_aqua_affinity && !effects.has(EffectId::CONDUIT_POWER) {
        speed /= 5.0;
    }
    if !on_ground {
        speed /= 5.0;
    }
    speed
}

/// Returns total ticks required to break `state`, or `None` if unbreakable (`hardness < 0`).
pub fn block_break_ticks(
    state: VanillaBlockState,
    tool: Option<VanillaItemId>,
    efficiency_level: u8,
    effects: &EffectSet,
    in_water_without_aqua_affinity: bool,
    on_ground: bool,
) -> Option<u32> {
    let hardness = blocks::hardness(state);
    if hardness < 0.0 {
        return None;
    }
    if hardness == 0.0 {
        return Some(1);
    }
    let block = blocks::state_to_block(state)?;
    let speed = block_destroy_speed(
        block,
        tool,
        efficiency_level,
        effects,
        in_water_without_aqua_affinity,
        on_ground,
    );
    let can_harvest = can_harvest_state(state, tool);
    mining_ticks(hardness, speed, can_harvest)
}

pub fn mining_ticks(hardness: f32, speed: f32, can_harvest: bool) -> Option<u32> {
    if hardness < 0. {
        return None;
    }
    if hardness == 0. {
        return Some(1);
    }
    let divisor = if can_harvest { 30.0 } else { 100.0 };
    let progress_per_tick = speed / hardness / divisor;
    if progress_per_tick >= 1.0 {
        Some(1)
    } else if progress_per_tick <= 0.0 {
        None
    } else {
        Some((1.0 / progress_per_tick).ceil() as u32)
    }
}

/// Computes block destroy speed accounting for `AquaAffinity` on the helmet and `ConduitPower`.
pub fn block_destroy_speed_with_armor(
    block: BlockId,
    tool: Option<VanillaItemId>,
    efficiency_level: u8,
    helmet_enchants: &[(EnchantmentId, u8)],
    effects: &EffectSet,
    in_water: bool,
    on_ground: bool,
) -> f32 {
    let has_aqua = enchant_level(helmet_enchants, EnchantmentId::AQUA_AFFINITY) > 0
        || effects.has(EffectId::CONDUIT_POWER);
    block_destroy_speed(
        block,
        tool,
        efficiency_level,
        effects,
        in_water && !has_aqua,
        on_ground,
    )
}

/// Computes block break ticks accounting for `AquaAffinity` on the helmet and `ConduitPower`.
pub fn block_break_ticks_with_armor(
    state: VanillaBlockState,
    tool: Option<VanillaItemId>,
    efficiency_level: u8,
    helmet_enchants: &[(EnchantmentId, u8)],
    effects: &EffectSet,
    in_water: bool,
    on_ground: bool,
) -> Option<u32> {
    let hardness = blocks::hardness(state);
    if hardness < 0.0 {
        return None;
    }
    if hardness == 0.0 {
        return Some(1);
    }
    let block = blocks::state_to_block(state)?;
    let speed = block_destroy_speed_with_armor(
        block,
        tool,
        efficiency_level,
        helmet_enchants,
        effects,
        in_water,
        on_ground,
    );
    let can_harvest = can_harvest_state(state, tool);
    let divisor = if can_harvest { 30.0 } else { 100.0 };
    let progress_per_tick = speed / hardness / divisor;
    if progress_per_tick >= 1.0 {
        Some(1)
    } else if progress_per_tick <= 0.0 {
        None
    } else {
        Some((1.0 / progress_per_tick).ceil() as u32)
    }
}

/// Vanilla Unbreaking check (`DigDurabilityEnchantment.shouldIgnoreDurationDrop`).
pub fn should_consume_durability(is_armor: bool, unbreaking_level: u8, rng_unit: f32) -> bool {
    if unbreaking_level == 0 {
        return true;
    }
    if is_armor {
        rng_unit < 0.6 + 0.4 / (f32::from(unbreaking_level) + 1.0)
    } else {
        rng_unit < 1.0 / (f32::from(unbreaking_level) + 1.0)
    }
}

// ---------------------------------------------------------------------------
// Armor, CombatRules, EPF, Thorns, Melee, Shield, Bow, Crossbow, Trident
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageKind {
    Generic,
    Melee,
    Projectile,
    Fire,
    Explosion,
    Fall,
    Magic,
    Wither,
    Drown,
    Starve,
    Void,
    SonicBoom,
}

impl DamageKind {
    pub const fn bypasses_armor(self) -> bool {
        matches!(
            self,
            Self::Fire
                | Self::Fall
                | Self::Magic
                | Self::Wither
                | Self::Drown
                | Self::Starve
                | Self::Void
                | Self::SonicBoom
        )
    }

    pub const fn bypasses_enchantments(self) -> bool {
        matches!(self, Self::Starve | Self::Void | Self::SonicBoom)
    }
}

/// Vanilla `CombatRules.getDamageAfterAbsorb` with MC 26.3 Breach armor penetration.
pub fn damage_after_armor(damage: f32, armor: f32, toughness: f32, breach_level: u8) -> f32 {
    if damage <= 0.0 {
        return 0.0;
    }
    let f = 2.0 + toughness / 4.0;
    let effective_armor = (armor - damage / f).max(armor * 0.2).min(20.0);
    let mut reduction = effective_armor / 25.0;
    if breach_level > 0 {
        reduction = (reduction - 0.15 * f32::from(breach_level)).max(0.0);
    }
    damage * (1.0 - reduction)
}

/// Vanilla `CombatRules.getDamageAfterMagicAbsorb`.
pub fn damage_after_magic_absorb(damage: f32, epf: u32) -> f32 {
    if damage <= 0.0 {
        return 0.0;
    }
    let k = epf.min(20) as f32;
    damage * (1.0 - k / 25.0)
}

/// Resistance is applied after armor (which depends on the incoming amount)
/// and before protection. Absorption is spent by the health owner last.
pub fn mitigate_damage(
    raw: f32,
    kind: DamageKind,
    armor: f32,
    toughness: f32,
    breach: u8,
    effects: &EffectSet,
    epf: u32,
) -> f32 {
    if !raw.is_finite()
        || raw <= 0.0
        || (kind == DamageKind::Fire && effects.is_fire_immune())
        || (kind == DamageKind::Fall && effects.negates_fall_damage())
    {
        return 0.0;
    }
    let armored = if kind.bypasses_armor() {
        raw
    } else {
        damage_after_armor(raw, armor, toughness, breach)
    };
    if matches!(kind, DamageKind::Starve | DamageKind::Void) {
        return armored;
    }
    let resisted = if let Some(amp) = effects.amplifier(EffectId::RESISTANCE) {
        armored * (25 - (i32::from(amp) + 1) * 5).max(0) as f32 / 25.0
    } else {
        armored
    };
    if kind.bypasses_enchantments() {
        resisted
    } else {
        damage_after_magic_absorb(resisted, epf)
    }
}

pub fn calculate_epf(armor_enchants: &[&[(EnchantmentId, u8)]], kind: DamageKind) -> u32 {
    if kind.bypasses_enchantments() {
        return 0;
    }
    let mut total = 0_u32;
    for piece in armor_enchants {
        for &(ench, lvl) in *piece {
            let l = u32::from(lvl);
            match ench {
                EnchantmentId::PROTECTION => total = total.saturating_add(l),
                EnchantmentId::FIRE_PROTECTION if kind == DamageKind::Fire => {
                    total = total.saturating_add(l * 2)
                }
                EnchantmentId::BLAST_PROTECTION if kind == DamageKind::Explosion => {
                    total = total.saturating_add(l * 2)
                }
                EnchantmentId::PROJECTILE_PROTECTION if kind == DamageKind::Projectile => {
                    total = total.saturating_add(l * 2)
                }
                EnchantmentId::FEATHER_FALLING if kind == DamageKind::Fall => {
                    total = total.saturating_add(l * 3)
                }
                _ => {}
            }
        }
    }
    total.min(20)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThornsPieceOutcome {
    pub piece_index: usize,
    pub damage: f32,
    pub durability_cost: u32,
}

/// Evaluates MC 26.3 `thorns.json` per worn armor piece (`15% * level` each, continuous float
/// `1.0..=5.0` retaliation damage + `2` item durability damage on each triggered piece).
pub fn thorns_retaliation_per_piece(
    armor_enchants: &[&[(EnchantmentId, u8)]],
    piece_rolls: &[(f32, f32)],
) -> (f32, Vec<ThornsPieceOutcome>) {
    let mut total_damage = 0.0_f32;
    let mut outcomes = Vec::new();
    for (piece_index, piece) in armor_enchants.iter().enumerate() {
        let lvl = enchant_level(piece, EnchantmentId::THORNS);
        if lvl == 0 {
            continue;
        }
        let (chance_roll, dmg_roll) = piece_rolls.get(piece_index).copied().unwrap_or((1.0, 0.0));
        if chance_roll < 0.15 * f32::from(lvl) {
            let damage = 1.0 + dmg_roll.clamp(0.0, 1.0) * 4.0;
            total_damage += damage;
            outcomes.push(ThornsPieceOutcome {
                piece_index,
                damage,
                durability_cost: 2,
            });
        }
    }
    (total_damage, outcomes)
}

/// Evaluates MC 26.3 `thorns.json` per worn armor piece using a deterministic `JavaLcg`.
pub fn thorns_retaliation_seeded(
    armor_enchants: &[&[(EnchantmentId, u8)]],
    seed: u64,
) -> (f32, Vec<ThornsPieceOutcome>) {
    let mut rng = JavaLcg::new(seed as i64);
    let mut rolls = Vec::with_capacity(armor_enchants.len());
    for _ in armor_enchants {
        let chance_roll = rng.next_float();
        let dmg_roll = rng.next_float();
        rolls.push((chance_roll, dmg_roll));
    }
    thorns_retaliation_per_piece(armor_enchants, &rolls)
}

/// Computes Thorns retaliation `(retaliation_damage, total_extra_armor_durability_cost)` per worn piece.
pub fn thorns_retaliation(
    armor_enchants: &[&[(EnchantmentId, u8)]],
    roll_unit: f32,
    dmg_roll_0_to_3: u8,
) -> (f32, u32) {
    let mut total_damage = 0.0_f32;
    let mut total_durability = 0_u32;
    let single_dmg = f32::from((dmg_roll_0_to_3 % 4) + 1);
    for piece in armor_enchants {
        let lvl = enchant_level(piece, EnchantmentId::THORNS);
        if lvl > 0 && roll_unit < 0.15 * f32::from(lvl) {
            total_damage += single_dmg;
            total_durability = total_durability.saturating_add(2);
        }
    }
    (total_damage, total_durability)
}

/// Returns `true` if an armor piece with `enchants` can be unequipped by a player.
#[inline]
pub fn can_unequip_armor(enchants: &[(EnchantmentId, u8)], is_creative: bool) -> bool {
    is_creative || enchant_level(enchants, EnchantmentId::BINDING_CURSE) == 0
}

/// Returns `true` if an item with `enchants` vanishes on death (`Curse of Vanishing`).
#[inline]
pub fn should_vanish_on_death(enchants: &[(EnchantmentId, u8)]) -> bool {
    enchant_level(enchants, EnchantmentId::VANISHING_CURSE) > 0
}

/// Returns underwater horizontal water drag accounting for `DepthStrider` (`0..=3`).
#[inline]
pub fn depth_strider_water_drag(depth_strider_level: u8, dolphins_grace: bool) -> f32 {
    let base_drag = if dolphins_grace { 0.96_f32 } else { 0.80_f32 };
    let ds = f32::from(depth_strider_level.min(3)) / 3.0;
    base_drag + (0.91 - base_drag) * ds
}

/// Returns `SoulSpeed` movement speed additive bonus (`0.03 + 0.0105 * level` when `level > 0`).
#[inline]
pub fn soul_speed_bonus(soul_speed_level: u8) -> f32 {
    if soul_speed_level == 0 {
        0.0
    } else {
        0.03 + 0.0105 * f32::from(soul_speed_level)
    }
}

/// Returns `true` if moving on soul sand/soil with `SoulSpeed` triggers `4%` boot durability wear.
#[inline]
pub fn soul_speed_consumes_durability(soul_speed_level: u8, rng_unit: f32) -> bool {
    soul_speed_level > 0 && rng_unit < 0.04
}

/// Returns sneaking speed factor (`0.3 + 0.15 * swift_sneak_level`, clamped to `1.0`).
#[inline]
pub fn sneak_speed_factor(swift_sneak_level: u8) -> f32 {
    (0.3 + 0.15 * f32::from(swift_sneak_level)).min(1.0)
}

/// Returns `true` if a submerged tick consumes 1 air tick under `Respiration` (`1 / (level + 1)`).
#[inline]
pub fn respiration_consumes_air(respiration_level: u8, rng_unit: f32) -> bool {
    if respiration_level == 0 {
        return true;
    }
    rng_unit < 1.0 / (f32::from(respiration_level) + 1.0)
}

/// Returns `FrostWalker` freeze radius (`2 + level`, clamped to `16`).
#[inline]
pub const fn frost_walker_radius(level: u8) -> i32 {
    if level == 0 {
        0
    } else {
        let r = 2 + (level as i32);
        if r > 16 { 16 } else { r }
    }
}

/// Returns `true` if boots have `FrostWalker` (grants immunity to magma/campfire stepping burn).
#[inline]
pub fn is_immune_to_floor_burn(boots_enchants: &[(EnchantmentId, u8)]) -> bool {
    enchant_level(boots_enchants, EnchantmentId::FROST_WALKER) > 0
}

/// Freezes still water source blocks with air above around `feet_pos` into `frosted_ice`.
/// Returns count of frozen water blocks.
pub fn frost_walker_freeze_water(
    world: &mut dyn WorldAccess,
    feet_pos: BlockPos,
    frost_walker_level: u8,
    on_ground: bool,
) -> usize {
    if !on_ground || frost_walker_level == 0 {
        return 0;
    }
    let Some(frosted_ice) = blocks::default_state_by_name("frosted_ice") else {
        return 0;
    };
    let radius = frost_walker_radius(frost_walker_level);
    let r_sq = radius * radius;
    let mut frozen = 0_usize;
    let target_y = feet_pos.y - 1;
    if !world.geometry().contains_y(target_y) {
        return 0;
    }
    for dx in -radius..=radius {
        for dz in -radius..=radius {
            if dx * dx + dz * dz > r_sq {
                continue;
            }
            let pos = BlockPos {
                x: feet_pos.x + dx,
                y: target_y,
                z: feet_pos.z + dz,
            };
            let above = BlockPos {
                x: pos.x,
                y: pos.y + 1,
                z: pos.z,
            };
            let above_air = world.get_block(above).is_ok_and(blocks::is_air);
            if !above_air {
                continue;
            }
            let Ok(st) = world.get_block(pos) else {
                continue;
            };
            if let Some((fid, level, falling)) = blocks::fluid_at(st)
                && fid == FluidId::WATER
                && level == 8
                && !falling
                && world.set_block(pos, frosted_ice).is_ok()
            {
                frozen += 1;
            }
        }
    }
    frozen
}

/// Applies `Mending` XP repair (`2` durability per `1` XP). Returns `(repaired, remaining_xp)`.
pub fn apply_mending_xp(xp_amount: u32, item_damage: u16) -> (u16, u32) {
    if xp_amount == 0 || item_damage == 0 {
        return (0, xp_amount);
    }
    let max_repair = xp_amount.saturating_mul(2).min(u32::from(item_damage)) as u16;
    let xp_consumed = u32::from(max_repair).div_ceil(2);
    (max_repair, xp_amount.saturating_sub(xp_consumed))
}

/// Returns fishing treasure luck bonus (`LuckOfTheSea` + `Luck` effect - `Unluck` effect).
#[inline]
pub fn fishing_treasure_luck(luck_of_the_sea_level: u8, effects: &EffectSet) -> f32 {
    f32::from(luck_of_the_sea_level) + effects.luck_bonus()
}

/// Returns fishing wait time after `Lure` (`5` seconds = `100` ticks reduced per level, min `20`).
#[inline]
pub fn fishing_wait_ticks(lure_level: u8, base_wait_ticks: u32) -> u32 {
    base_wait_ticks
        .saturating_sub(u32::from(lure_level) * 100)
        .max(20)
}

/// Computes `FireProtection` burn duration reduction (`15% * max_level`).
pub fn fire_burn_ticks_after_protection(
    base_burn_ticks: u32,
    armor_enchants: &[&[(EnchantmentId, u8)]],
) -> u32 {
    let mut max_fp = 0_u8;
    for piece in armor_enchants {
        max_fp = max_fp.max(enchant_level(piece, EnchantmentId::FIRE_PROTECTION));
    }
    let reduction = (0.15 * f32::from(max_fp.min(4))).min(0.85);
    ((base_burn_ticks as f32) * (1.0 - reduction))
        .floor()
        .max(0.0) as u32
}

/// Computes `BlastProtection` explosion knockback reduction (`15% * max_level`).
pub fn explosion_knockback_after_protection(
    base_knockback: f32,
    armor_enchants: &[&[(EnchantmentId, u8)]],
) -> f32 {
    let mut max_bp = 0_u8;
    for piece in armor_enchants {
        max_bp = max_bp.max(enchant_level(piece, EnchantmentId::BLAST_PROTECTION));
    }
    let reduction = (0.15 * f32::from(max_bp.min(4))).min(1.0);
    (base_knockback * (1.0 - reduction)).max(0.0)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LungeOutcome {
    pub impulse_magnitude: f32,
    pub exhaustion: f32,
    pub durability_cost: u16,
}

/// Evaluates MC 26.3 `Lunge` spear post-piercing attack dash (`0.458 * level`, `4.0 * level` exhaustion).
pub fn lunge_attack(
    lunge_level: u8,
    in_water: bool,
    is_fall_flying: bool,
    has_vehicle: bool,
    food_level: u8,
) -> Option<LungeOutcome> {
    if lunge_level == 0 || in_water || is_fall_flying || has_vehicle || food_level <= 6 {
        return None;
    }
    let lvl = f32::from(lunge_level);
    Some(LungeOutcome {
        impulse_magnitude: 0.458 * lvl,
        exhaustion: 4.0 * lvl,
        durability_cost: 1,
    })
}

/// Evaluates MC 26.3 `WindBurst` mace smash upward launch knockback multiplier (`[1.2, 1.75, 2.2]`).
pub fn wind_burst_knockback_multiplier(wind_burst_level: u8, fall_distance: f32) -> Option<f32> {
    if wind_burst_level == 0 || fall_distance <= 1.5 {
        return None;
    }
    let mult = match wind_burst_level {
        1 => 1.2,
        2 => 1.75,
        3 => 2.2,
        n => 1.5 + 0.35 * f32::from(n.saturating_sub(1)),
    };
    Some(mult)
}

/// Vanilla `Player.getAttackStrengthScale` (`0.0..=1.0`).
pub fn attack_strength_scale(
    ticks_since_attack: u32,
    weapon: Option<VanillaItemId>,
    effects: &EffectSet,
) -> f32 {
    let speed_mod = weapon
        .and_then(items::item_meta)
        .map_or(0.0, |m| m.attack_speed);
    let attack_speed = ((4.0 + speed_mod) * effects.attack_speed_multiplier()).max(0.1);
    let period = 20.0 / attack_speed;
    ((ticks_since_attack as f32 + 0.5) / period).clamp(0.0, 1.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TargetKind {
    #[default]
    Normal,
    Undead,
    Arthropod,
    Aquatic,
}

#[derive(Debug, Clone, Default)]
pub struct AttackerState {
    pub on_ground: bool,
    pub fall_distance: f32,
    pub is_climbing: bool,
    pub in_water: bool,
    pub is_sprinting: bool,
    pub has_vehicle: bool,
    pub look_dir: [f32; 3],
    pub pos: [f64; 3],
    pub effects: EffectSet,
}

#[derive(Debug, Clone, Default)]
pub struct DefenderState {
    pub kind: TargetKind,
    pub in_water_or_rain: bool,
    pub armor: f32,
    pub armor_toughness: f32,
    pub knockback_resistance: f32,
    pub shield_blocking: bool,
    pub shield_disable_ticks: u32,
    pub look_dir: [f32; 3],
    pub pos: [f64; 3],
    pub effects: EffectSet,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeleeOutcome {
    /// A successful smash resets fall damage, even without Wind Burst.
    pub smash: bool,
    pub wind_burst: Option<f32>,
    pub raw_damage: f32,
    /// Unblocked damage before armor, enchantments and resistance.
    pub armor_impact: f32,
    pub final_damage: f32,
    pub critical: bool,
    pub sweep: bool,
    pub sweep_damage: f32,
    pub knockback_strength: f32,
    pub fire_ticks: u32,
    pub blocked_by_shield: bool,
    pub shield_durability_damage: u32,
    pub shield_disabled_ticks: u32,
    pub attack_scale: f32,
}

pub fn is_critical_hit(attacker: &AttackerState, attack_scale: f32) -> bool {
    attack_scale > 0.9
        && attacker.fall_distance > 0.0
        && !attacker.on_ground
        && !attacker.is_climbing
        && !attacker.in_water
        && !attacker.effects.has(EffectId::BLINDNESS)
        && !attacker.has_vehicle
        && !attacker.is_sprinting
}

#[inline]
fn enchant_level(enchants: &[(EnchantmentId, u8)], target: EnchantmentId) -> u8 {
    enchants
        .iter()
        .filter(|&&(id, _)| id == target)
        .map(|&(_, lvl)| lvl)
        .max()
        .unwrap_or(0)
}

#[inline]
pub fn is_shield_blocking_frontal(
    defender_look: [f32; 3],
    defender_pos: [f64; 3],
    source_pos: [f64; 3],
) -> bool {
    let dx = source_pos[0] - defender_pos[0];
    let dz = source_pos[2] - defender_pos[2];
    let len_sq = dx * dx + dz * dz;
    if len_sq < 1e-12 {
        return true;
    }
    let dot = f64::from(defender_look[0]) * dx + f64::from(defender_look[2]) * dz;
    dot > 0.0
}

#[inline]
pub const fn is_shield_warmed_up(shield_use_ticks: u32) -> bool {
    shield_use_ticks >= SHIELD_BLOCK_DELAY_TICKS
}

#[inline]
pub fn is_projectile_blocked_by_shield(
    defender: &DefenderState,
    shield_use_ticks: u32,
    source_pos: [f64; 3],
    arrow_pierce_level: u8,
) -> bool {
    defender.shield_blocking
        && defender.shield_disable_ticks == 0
        && is_shield_warmed_up(shield_use_ticks)
        && arrow_pierce_level == 0
        && is_shield_blocking_frontal(defender.look_dir, defender.pos, source_pos)
}

#[inline]
pub fn sweep_target_damage(
    base_damage: f32,
    sweeping_level: u8,
    nearby_ench_bonus: f32,
    attack_scale: f32,
) -> f32 {
    let ratio = if sweeping_level == 0 {
        0.0
    } else {
        f32::from(sweeping_level) / (f32::from(sweeping_level) + 1.0)
    };
    let sweep_base = 1.0 + ratio * base_damage;
    (sweep_base + nearby_ench_bonus) * attack_scale
}

pub fn melee_attack(
    attacker: &AttackerState,
    defender: &DefenderState,
    defender_armor_enchants: &[&[(EnchantmentId, u8)]],
    weapon: Option<VanillaItemId>,
    weapon_enchants: &[(EnchantmentId, u8)],
    ticks_since_attack: u32,
) -> MeleeOutcome {
    melee_attack_with_shield_delay(
        attacker,
        defender,
        defender_armor_enchants,
        weapon,
        weapon_enchants,
        ticks_since_attack,
        SHIELD_BLOCK_DELAY_TICKS,
    )
}

pub fn melee_attack_with_shield_delay(
    attacker: &AttackerState,
    defender: &DefenderState,
    defender_armor_enchants: &[&[(EnchantmentId, u8)]],
    weapon: Option<VanillaItemId>,
    weapon_enchants: &[(EnchantmentId, u8)],
    ticks_since_attack: u32,
    defender_shield_use_ticks: u32,
) -> MeleeOutcome {
    melee_attack_with_stats(
        attacker,
        defender,
        defender_armor_enchants,
        MeleeItemStats::for_item(weapon),
        weapon_enchants,
        ticks_since_attack,
        MeleeGuard::vanilla(defender_shield_use_ticks),
    )
}

#[derive(Default, Debug, Clone, Copy)]
pub struct BlockResult {
    pub blocked: f32,
    pub durability: u32,
    pub disabled_ticks: u32,
}

pub struct MeleeGuard<F> {
    pub ticks: u32,
    pub custom: F,
}

impl MeleeGuard<fn(f32, f32) -> Option<BlockResult>> {
    pub fn vanilla(ticks: u32) -> Self {
        Self {
            ticks,
            custom: |_, _| None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MeleeItemStats {
    pub damage: f32,
    pub speed: f32,
    pub disable_ticks: u32,
    pub tool_kind: Option<ToolKind>,
}

impl MeleeItemStats {
    pub fn for_item(item: Option<VanillaItemId>) -> Self {
        let meta = item.and_then(items::item_meta);
        let tool_kind = meta.and_then(|m| m.tool_kind);
        Self {
            damage: 1. + meta.map_or(0., |m| m.attack_damage),
            speed: 4. + meta.map_or(0., |m| m.attack_speed),
            disable_ticks: if tool_kind == Some(ToolKind::Axe) {
                SHIELD_AXE_DISABLE_TICKS
            } else {
                0
            },
            tool_kind,
        }
    }
}

pub fn melee_attack_with_stats(
    attacker: &AttackerState,
    defender: &DefenderState,
    defender_armor_enchants: &[&[(EnchantmentId, u8)]],
    stats: MeleeItemStats,
    weapon_enchants: &[(EnchantmentId, u8)],
    ticks_since_attack: u32,
    guard: MeleeGuard<impl FnOnce(f32, f32) -> Option<BlockResult>>,
) -> MeleeOutcome {
    let speed = (stats.speed * attacker.effects.attack_speed_multiplier()).max(0.1);
    let scale = ((ticks_since_attack as f32 + 0.5) / (20. / speed)).clamp(0., 1.);
    let tool_kind = stats.tool_kind;
    let mut base = stats.damage + attacker.effects.attack_damage_bonus();
    let sharp = enchant_level(weapon_enchants, EnchantmentId::SHARPNESS);
    let smite = enchant_level(weapon_enchants, EnchantmentId::SMITE);
    let boa = enchant_level(weapon_enchants, EnchantmentId::BANE_OF_ARTHROPODS);
    let impaling = enchant_level(weapon_enchants, EnchantmentId::IMPALING);
    let density = enchant_level(weapon_enchants, EnchantmentId::DENSITY);
    let breach = enchant_level(weapon_enchants, EnchantmentId::BREACH);
    let knockback = enchant_level(weapon_enchants, EnchantmentId::KNOCKBACK);
    let fire_aspect = enchant_level(weapon_enchants, EnchantmentId::FIRE_ASPECT);
    let sweeping = enchant_level(weapon_enchants, EnchantmentId::SWEEPING_EDGE);

    let mut ench_bonus = 0.0_f32;
    if sharp > 0 {
        ench_bonus += 0.5 * f32::from(sharp) + 0.5;
    }
    if smite > 0 && defender.kind == TargetKind::Undead {
        ench_bonus += 2.5 * f32::from(smite);
    }
    if boa > 0 && defender.kind == TargetKind::Arthropod {
        ench_bonus += 2.5 * f32::from(boa);
    }
    if impaling > 0 && defender.kind == TargetKind::Aquatic {
        ench_bonus += 2.5 * f32::from(impaling);
    }

    base *= 0.2 + scale * scale * 0.8;
    ench_bonus *= scale;

    let smash = tool_kind == Some(ToolKind::Mace) && attacker.fall_distance > 1.5;
    if smash {
        let f = attacker.fall_distance;
        let smash_base = if f <= 3.0 {
            4.0 * f
        } else if f <= 8.0 {
            12.0 + 2.0 * (f - 3.0)
        } else {
            22.0 + (f - 8.0)
        };
        let density_bonus = if density > 0 {
            0.5 * f32::from(density) * f
        } else {
            0.0
        };
        base += smash_base + density_bonus;
    }

    let critical = is_critical_hit(attacker, scale);
    if critical {
        base *= 1.5;
    }
    let raw_damage = (base + ench_bonus).max(0.0);

    let mut block = BlockResult::default();
    if defender.shield_blocking && defender.shield_disable_ticks == 0 {
        let dx = attacker.pos[0] - defender.pos[0];
        let dz = attacker.pos[2] - defender.pos[2];
        let x = f64::from(defender.look_dir[0]);
        let z = f64::from(defender.look_dir[2]);
        let angle = (x * dz - z * dx).atan2(x * dx + z * dz).abs().to_degrees();
        if let Some(result) = (guard.custom)(raw_damage, angle as f32) {
            block = result;
        } else if is_shield_warmed_up(guard.ticks)
            && is_shield_blocking_frontal(defender.look_dir, defender.pos, attacker.pos)
        {
            block.blocked = raw_damage;
            block.durability = if raw_damage >= 3.0 {
                (1.0 + raw_damage).floor() as u32
            } else {
                0
            };
            block.disabled_ticks = stats.disable_ticks;
        }
    }
    if block.blocked > 0. && block.blocked >= raw_damage {
        return MeleeOutcome {
            smash: false,
            wind_burst: None,
            raw_damage,
            armor_impact: 0.,
            final_damage: 0.0,
            critical,
            sweep: false,
            sweep_damage: 0.0,
            knockback_strength: 0.0,
            fire_ticks: 0,
            blocked_by_shield: true,
            shield_durability_damage: block.durability,
            shield_disabled_ticks: block.disabled_ticks,
            attack_scale: scale,
        };
    }

    let epf = calculate_epf(defender_armor_enchants, DamageKind::Melee);
    let armor_impact = (raw_damage - block.blocked).max(0.);
    let final_damage = mitigate_damage(
        armor_impact,
        DamageKind::Melee,
        defender.armor,
        defender.armor_toughness,
        breach,
        &defender.effects,
        epf,
    );

    let kb_raw =
        0.4 + if attacker.is_sprinting && scale > 0.9 {
            0.5
        } else {
            0.0
        } + 0.5 * f32::from(knockback);
    let knockback_strength = kb_raw * (1.0 - defender.knockback_resistance.clamp(0.0, 1.0));

    let sweep = tool_kind == Some(ToolKind::Sword)
        && scale > 0.9
        && !critical
        && !attacker.is_sprinting
        && attacker.on_ground;
    let sweep_damage = if sweep {
        let ratio = if sweeping == 0 {
            0.0
        } else {
            f32::from(sweeping) / (f32::from(sweeping) + 1.0)
        };
        1.0 + ratio * base
    } else {
        0.0
    };

    MeleeOutcome {
        smash,
        wind_burst: if smash {
            wind_burst_knockback_multiplier(
                enchant_level(weapon_enchants, EnchantmentId::WIND_BURST),
                attacker.fall_distance,
            )
        } else {
            None
        },
        raw_damage,
        armor_impact,
        final_damage,
        critical,
        sweep,
        sweep_damage,
        knockback_strength,
        fire_ticks: u32::from(fire_aspect) * 80,
        blocked_by_shield: block.blocked > 0.,
        shield_durability_damage: block.durability,
        shield_disabled_ticks: block.disabled_ticks,
        attack_scale: scale,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BowShot {
    pub power_fraction: f32,
    pub speed: f32,
    pub base_damage: f32,
    pub crit: bool,
    pub punch_level: u8,
    pub fire_ticks: u32,
    pub consumes_arrow: bool,
}

pub fn bow_shot(charge_ticks: u32, enchants: &[(EnchantmentId, u8)]) -> Option<BowShot> {
    let f = (charge_ticks as f32) / 20.0;
    let power = ((f * f + f * 2.0) / 3.0).min(1.0);
    if power < 0.1 {
        return None;
    }
    let power_lvl = enchant_level(enchants, EnchantmentId::POWER);
    let punch_lvl = enchant_level(enchants, EnchantmentId::PUNCH);
    let flame_lvl = enchant_level(enchants, EnchantmentId::FLAME);
    let inf_lvl = enchant_level(enchants, EnchantmentId::INFINITY);
    let base_damage = 2.0
        + if power_lvl > 0 {
            0.5 * f32::from(power_lvl) + 0.5
        } else {
            0.0
        };
    Some(BowShot {
        power_fraction: power,
        speed: power * 3.0,
        base_damage,
        crit: power >= 1.0,
        punch_level: punch_lvl,
        fire_ticks: if flame_lvl > 0 { 100 } else { 0 },
        consumes_arrow: inf_lvl == 0,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrossbowShot {
    pub required_charge_ticks: u32,
    pub ready: bool,
    pub projectile_count: u8,
    pub spread_angles_deg: [f32; 3],
    pub piercing_level: u8,
}

pub fn crossbow_shot(charge_ticks: u32, enchants: &[(EnchantmentId, u8)]) -> CrossbowShot {
    let qc = enchant_level(enchants, EnchantmentId::QUICK_CHARGE);
    let ms = enchant_level(enchants, EnchantmentId::MULTISHOT);
    let pierce = enchant_level(enchants, EnchantmentId::PIERCING);
    let required = 25_u32.saturating_sub(5 * u32::from(qc));
    let multi = ms > 0;
    CrossbowShot {
        required_charge_ticks: required,
        ready: charge_ticks >= required,
        projectile_count: if multi { 3 } else { 1 },
        spread_angles_deg: if multi {
            [-10.0, 0.0, 10.0]
        } else {
            [0.0, 0.0, 0.0]
        },
        piercing_level: pierce,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TridentOutcome {
    NotReady,
    RiptideRequiresWater,
    RiptideLaunch {
        speed: f32,
        riptide_ticks: u32,
    },
    Throw {
        base_damage: f32,
        loyalty_level: u8,
        channeling: bool,
        impaling_level: u8,
    },
}

pub fn trident_action(
    charge_ticks: u32,
    in_water_or_rain: bool,
    is_thundering: bool,
    enchants: &[(EnchantmentId, u8)],
) -> TridentOutcome {
    if charge_ticks < 10 {
        return TridentOutcome::NotReady;
    }
    let riptide = enchant_level(enchants, EnchantmentId::RIPTIDE);
    if riptide > 0 {
        if !in_water_or_rain {
            return TridentOutcome::RiptideRequiresWater;
        }
        return TridentOutcome::RiptideLaunch {
            speed: 3.0 * ((1.0 + f32::from(riptide)) / 4.0),
            riptide_ticks: 20,
        };
    }
    let loyalty = enchant_level(enchants, EnchantmentId::LOYALTY);
    let channeling = enchant_level(enchants, EnchantmentId::CHANNELING) > 0 && is_thundering;
    let impaling = enchant_level(enchants, EnchantmentId::IMPALING);
    TridentOutcome::Throw {
        base_damage: 8.0,
        loyalty_level: loyalty,
        channeling,
        impaling_level: impaling,
    }
}

// ---------------------------------------------------------------------------
// XP Curve, Enchanting Table, and Anvil Mechanics
// ---------------------------------------------------------------------------

/// Vanilla `Player.getXpNeededForNextLevel`.
#[inline]
pub const fn xp_for_next_level(level: u32) -> u32 {
    if level >= 30 {
        112u32.saturating_add((level - 30).saturating_mul(9))
    } else if level >= 15 {
        37 + (level - 15) * 5
    } else {
        7 + level * 2
    }
}

// Sum each of the three arithmetic progressions exactly. The u32 point
// balance saturates well before level 65536. Bounding even a supplied level
// here also keeps a large /experience command out of the tick loop.
const fn level_floor(level: u32) -> u64 {
    let n = level as u64;
    if n < 15 {
        n * (n + 6)
    } else if n < 30 {
        let k = n - 15;
        315 + k * (69 + 5 * k) / 2
    } else if n <= 65536 {
        let k = n - 30;
        1395 + k * (215 + 9 * k) / 2
    } else {
        u64::MAX
    }
}

pub const fn total_xp_for_level(level: u32) -> u32 {
    let points = level_floor(level);
    if points > u32::MAX as u64 {
        u32::MAX
    } else {
        points as u32
    }
}

pub fn level_from_total_xp(total_xp: u32) -> (u32, f32) {
    let (mut level, mut above) = (0, 65536);
    while above - level > 1 {
        let mid = level + (above - level) / 2;
        if level_floor(mid) <= u64::from(total_xp) {
            level = mid;
        } else {
            above = mid;
        }
    }
    let remaining = total_xp - total_xp_for_level(level);
    (level, remaining as f32 / xp_for_next_level(level) as f32)
}

/// Deterministic Java `Random` LCG (`0x5DEECE66D`, `0xB`, `48`-bit mask) used by `EnchantmentMenu`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JavaLcg {
    seed: u64,
}

impl JavaLcg {
    const MULT: u64 = 0x5DEECE66D;
    const ADD: u64 = 0xB;
    const MASK: u64 = (1_u64 << 48) - 1;

    #[inline]
    pub const fn new(seed: i64) -> Self {
        Self {
            seed: ((seed as u64) ^ Self::MULT) & Self::MASK,
        }
    }

    #[inline]
    fn next_bits(&mut self, bits: u32) -> u32 {
        self.seed = (self.seed.wrapping_mul(Self::MULT).wrapping_add(Self::ADD)) & Self::MASK;
        (self.seed >> (48 - bits)) as u32
    }

    pub fn next_int(&mut self, bound: i32) -> i32 {
        if bound <= 0 {
            return 0;
        }
        let b = bound as u32;
        if b.is_power_of_two() {
            return ((u64::from(b).wrapping_mul(u64::from(self.next_bits(31)))) >> 31) as i32;
        }
        loop {
            let bits = self.next_bits(31);
            let val = bits % b;
            if bits.wrapping_sub(val).wrapping_add(b - 1) <= 0x7FFF_FFFF {
                return val as i32;
            }
        }
    }

    #[inline]
    pub fn next_float(&mut self) -> f32 {
        (self.next_bits(24) as f32) / ((1_u32 << 24) as f32)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnchantOption {
    pub slot: u8,
    pub cost: u32,
    pub lapis_cost: u8,
    pub clue: Option<(EnchantmentId, u8)>,
    pub enchantments: Vec<(EnchantmentId, u8)>,
}

pub fn select_enchantments(
    seed: i64,
    item: VanillaItemId,
    cost: u32,
    allow_treasure: bool,
) -> Vec<(EnchantmentId, u8)> {
    select_with_enchantability(
        seed,
        item,
        cost,
        allow_treasure,
        default_enchantability(item),
    )
}

fn default_enchantability(item: VanillaItemId) -> i32 {
    if items::item_name(item) == Some("book") {
        1
    } else {
        items::item_meta(item).map_or(0, |m| i32::from(m.enchantability))
    }
}

fn select_with_enchantability(
    seed: i64,
    item: VanillaItemId,
    cost: u32,
    allow_treasure: bool,
    enchantability: i32,
) -> Vec<(EnchantmentId, u8)> {
    let is_book = items::item_name(item) == Some("book");
    if enchantability <= 0 {
        return Vec::new();
    }

    let mut rng = JavaLcg::new(seed);
    let mut level = (cost as i32)
        + 1
        + rng.next_int(enchantability / 4 + 1)
        + rng.next_int(enchantability / 4 + 1);
    let bonus = 1.0 + (rng.next_float() + rng.next_float() - 1.0) * 0.15;
    level = ((level as f32) * bonus).round().max(1.0) as i32;

    let mut available: Vec<(EnchantmentId, u8, u8)> = Vec::new();
    for meta in &ENCHANTMENTS {
        if !allow_treasure && !meta.in_enchanting_table {
            continue;
        }
        if !is_book && !item_primary_enchantment(item, meta.id) {
            continue;
        }
        for lvl in (1..=meta.max_level).rev() {
            let l_above = i32::from(lvl - 1);
            let min_c = meta.min_cost_base + meta.min_cost_per_level * l_above;
            let max_c = meta.max_cost_base + meta.max_cost_per_level * l_above;
            if level >= min_c && level <= max_c {
                available.push((meta.id, lvl, meta.weight));
                break;
            }
        }
    }

    let mut chosen = Vec::new();
    if let Some(first) = weighted_pick(&mut rng, &available) {
        chosen.push((first.0, first.1));
        while rng.next_int(50) <= level {
            available.retain(|&(id, _, _)| {
                chosen
                    .iter()
                    .all(|&(cid, _)| enchantments_compatible(cid, id))
            });
            if available.is_empty() {
                break;
            }
            if let Some(next) = weighted_pick(&mut rng, &available) {
                chosen.push((next.0, next.1));
            }
            level /= 2;
        }
    }
    chosen
}

fn weighted_pick(
    rng: &mut JavaLcg,
    candidates: &[(EnchantmentId, u8, u8)],
) -> Option<(EnchantmentId, u8)> {
    let total: i32 = candidates.iter().map(|&(_, _, w)| i32::from(w)).sum();
    if total <= 0 {
        return None;
    }
    let mut roll = rng.next_int(total);
    for &(id, lvl, w) in candidates {
        roll -= i32::from(w);
        if roll < 0 {
            return Some((id, lvl));
        }
    }
    None
}

/// Computes the 3 deterministic Enchanting Table slot options (`0..=15` bookshelves).
pub fn enchant_table_options(
    enchant_seed: i32,
    bookshelves: u8,
    item: VanillaItemId,
) -> [EnchantOption; 3] {
    enchant_table_options_with_value(
        enchant_seed,
        bookshelves,
        item,
        default_enchantability(item),
    )
}

pub fn enchant_table_options_with_value(
    enchant_seed: i32,
    bookshelves: u8,
    item: VanillaItemId,
    enchantability: i32,
) -> [EnchantOption; 3] {
    if enchantability == 0 {
        return [
            EnchantOption {
                slot: 0,
                cost: 0,
                lapis_cost: 1,
                clue: None,
                enchantments: Vec::new(),
            },
            EnchantOption {
                slot: 1,
                cost: 0,
                lapis_cost: 2,
                clue: None,
                enchantments: Vec::new(),
            },
            EnchantOption {
                slot: 2,
                cost: 0,
                lapis_cost: 3,
                clue: None,
                enchantments: Vec::new(),
            },
        ];
    }

    let shelves = i32::from(bookshelves.min(15));
    let mut rng = JavaLcg::new(i64::from(enchant_seed));
    let base = rng.next_int(8) + 1 + (shelves >> 1) + rng.next_int(shelves + 1);
    let costs = [
        (base / 3).max(1) as u32,
        ((base * 2) / 3 + 1) as u32,
        base.max(shelves * 2) as u32,
    ];

    let build_slot = |slot_idx: u8, cost: u32| {
        let slot_seed = i64::from(enchant_seed).wrapping_add(i64::from(slot_idx));
        let enchs = select_with_enchantability(slot_seed, item, cost, false, enchantability);
        let clue = if enchs.is_empty() {
            None
        } else {
            let mut clue_rng = JavaLcg::new(slot_seed);
            let pick = clue_rng.next_int(enchs.len() as i32) as usize;
            enchs.get(pick).copied()
        };
        EnchantOption {
            slot: slot_idx,
            cost,
            lapis_cost: slot_idx + 1,
            clue,
            enchantments: enchs,
        }
    };

    [
        build_slot(0, costs[0]),
        build_slot(1, costs[1]),
        build_slot(2, costs[2]),
    ]
}

#[inline]
pub const fn prior_work_cost(prior_uses: u32) -> u32 {
    (1_u32 << (if prior_uses > 30 { 30 } else { prior_uses })).saturating_sub(1)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnvilItem {
    pub item: VanillaItemId,
    pub count: u8,
    pub damage: u16,
    pub repair_cost: u32,
    pub custom_name: Option<String>,
    pub enchantments: Vec<(EnchantmentId, u8)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnvilOutcome {
    pub result: AnvilItem,
    pub level_cost: u32,
    pub material_units_consumed: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnvilError {
    InvalidInput,
    IncompatibleItems,
    NoChange,
    TooExpensive { cost: u32 },
}

fn is_repair_material_for(target: VanillaItemId, material: VanillaItemId) -> bool {
    let Some(tmeta) = items::item_meta(target) else {
        return false;
    };
    let Some(mname) = items::item_name(material) else {
        return false;
    };
    if tmeta.name == "mace" {
        return mname == "breeze_rod";
    }
    if let Some(tier) = tmeta.tool_tier {
        return match tier {
            ToolTier::Wood => items::has_tag(material, items::ItemTagFlags::PLANKS),
            ToolTier::Stone => items::has_tag(material, items::ItemTagFlags::STONE_TOOL_MATERIALS),
            ToolTier::Copper => mname == "copper_ingot",
            ToolTier::Iron => mname == "iron_ingot",
            ToolTier::Gold => mname == "gold_ingot",
            ToolTier::Diamond => mname == "diamond",
            ToolTier::Netherite => mname == "netherite_ingot",
        };
    }
    // REPAIRS_* tags are on the ingredient, not the damaged equipment.
    if tmeta.max_damage > 0 && tmeta.equip_slot.is_some() {
        use items::ItemTagFlags as Tag;
        let repair_tag = match tmeta.name.split('_').next() {
            Some("leather") => Some(Tag::REPAIRS_LEATHER_ARMOR),
            Some("chainmail") => Some(Tag::REPAIRS_CHAIN_ARMOR),
            Some("copper") => Some(Tag::REPAIRS_COPPER_ARMOR),
            Some("iron") => Some(Tag::REPAIRS_IRON_ARMOR),
            Some("golden") => Some(Tag::REPAIRS_GOLD_ARMOR),
            Some("diamond") => Some(Tag::REPAIRS_DIAMOND_ARMOR),
            Some("netherite") => Some(Tag::REPAIRS_NETHERITE_ARMOR),
            Some("turtle") => Some(Tag::REPAIRS_TURTLE_HELMET),
            Some("wolf") => Some(Tag::REPAIRS_WOLF_ARMOR),
            _ => None,
        };
        if let Some(tag) = repair_tag {
            return items::has_tag(material, tag);
        }
    }
    match tmeta.name {
        "elytra" => mname == "phantom_membrane",
        "shield" => items::has_tag(material, items::ItemTagFlags::PLANKS),
        "shears" | "flint_and_steel" => mname == "iron_ingot",
        _ => false,
    }
}

pub fn anvil_combine(
    left: &AnvilItem,
    right: Option<&AnvilItem>,
    rename: Option<&str>,
    creative_mode: bool,
) -> Result<AnvilOutcome, AnvilError> {
    anvil_combine_with_rules(
        left,
        right,
        rename,
        creative_mode,
        items::max_damage(left.item),
        None,
    )
}

pub fn anvil_combine_with_rules(
    left: &AnvilItem,
    right: Option<&AnvilItem>,
    rename: Option<&str>,
    creative_mode: bool,
    max_dmg: u16,
    repairable: Option<bool>,
) -> Result<AnvilOutcome, AnvilError> {
    if left.item == VanillaItemId::AIR || left.count == 0 {
        return Err(AnvilError::InvalidInput);
    }
    let mut out = left.clone();
    let mut work_cost = 0_u32;
    let mut consumed_units = 0_u8;
    let mut right_repair_cost = 0_u32;

    if let Some(r) = right {
        if r.item == VanillaItemId::AIR || r.count == 0 {
            return Err(AnvilError::InvalidInput);
        }
        right_repair_cost = r.repair_cost;
        let r_is_book =
            items::item_name(r.item) == Some("enchanted_book") && !r.enchantments.is_empty();
        let l_is_book = items::item_name(left.item) == Some("enchanted_book");

        if max_dmg > 0
            && left.damage > 0
            && repairable.unwrap_or_else(|| is_repair_material_for(left.item, r.item))
        {
            let step = (max_dmg / 4).max(1);
            let mut cur_dmg = left.damage;
            while cur_dmg > 0 && consumed_units < r.count {
                cur_dmg = cur_dmg.saturating_sub(step);
                consumed_units += 1;
                work_cost += 1;
            }
            out.damage = cur_dmg;
        } else if r_is_book || (max_dmg > 0 && left.item == r.item) {
            if !r_is_book && max_dmg > 0 && (left.damage > 0 || r.damage > 0) {
                let rem_l = max_dmg.saturating_sub(left.damage);
                let rem_r = max_dmg.saturating_sub(r.damage);
                let combined = rem_l
                    .saturating_add(rem_r)
                    .saturating_add((u32::from(max_dmg) * 12 / 100) as u16)
                    .min(max_dmg);
                let new_dmg = max_dmg.saturating_sub(combined);
                if new_dmg < left.damage {
                    out.damage = new_dmg;
                    work_cost += 2;
                }
            }
            consumed_units = 1;

            let mut applied_any = false;
            for &(ench, r_lvl) in &r.enchantments {
                let conflicts = out
                    .enchantments
                    .iter()
                    .filter(|&&(e, _)| e != ench && !enchantments_compatible(e, ench))
                    .count();
                work_cost = work_cost.saturating_add(conflicts as u32);
                if conflicts != 0
                    || r_lvl == 0
                    || (!creative_mode && !l_is_book && !item_supports_enchantment(left.item, ench))
                {
                    continue;
                }
                let Some(meta) = ench.meta() else {
                    continue;
                };
                let existing = out
                    .enchantments
                    .iter()
                    .find(|&&(e, _)| e == ench)
                    .map(|&(_, l)| l);
                let new_lvl = match existing {
                    Some(l) if l == r_lvl && l < meta.max_level => l + 1,
                    Some(l) => l.max(r_lvl),
                    None => r_lvl,
                }
                .min(meta.max_level);
                if let Some(slot) = out.enchantments.iter_mut().find(|(e, _)| *e == ench) {
                    slot.1 = new_lvl;
                } else {
                    out.enchantments.push((ench, new_lvl));
                }
                applied_any = true;
                let mult = if r_is_book {
                    (meta.anvil_cost / 2).max(1)
                } else {
                    meta.anvil_cost
                };
                work_cost = work_cost.saturating_add(u32::from(new_lvl) * u32::from(mult));
            }
            if !applied_any && !r.enchantments.is_empty() {
                return Err(AnvilError::IncompatibleItems);
            }
        } else {
            return Err(AnvilError::IncompatibleItems);
        }
    }

    if left.count > 1 && work_cost > 0 {
        work_cost = MAX_ANVIL_LEVEL_COST;
    }
    let rename_cost = match rename.map(|name| if name.trim().is_empty() { "" } else { name }) {
        Some(new_name) if !new_name.is_empty() && left.custom_name.as_deref() != Some(new_name) => {
            out.custom_name = Some(new_name.to_owned());
            1_u32
        }
        Some("") if left.custom_name.is_some() => {
            out.custom_name = None;
            1_u32
        }
        _ => 0_u32,
    };

    if work_cost == 0 && rename_cost == 0 {
        return Err(AnvilError::NoChange);
    }

    let prior = left.repair_cost.saturating_add(right_repair_cost);
    let mut total_cost = prior.saturating_add(work_cost).saturating_add(rename_cost);
    if work_cost == 0 && rename_cost > 0 {
        if total_cost >= MAX_ANVIL_LEVEL_COST {
            total_cost = MAX_ANVIL_LEVEL_COST - 1;
        }
        out.repair_cost = left.repair_cost;
    } else {
        if total_cost >= MAX_ANVIL_LEVEL_COST && !creative_mode {
            return Err(AnvilError::TooExpensive { cost: total_cost });
        }
        out.repair_cost = left
            .repair_cost
            .max(right_repair_cost)
            .saturating_mul(2)
            .saturating_add(1);
    }

    Ok(AnvilOutcome {
        result: out,
        level_cost: total_cost,
        material_units_consumed: consumed_units,
    })
}

// ---------------------------------------------------------------------------
// Beds, Sleep & Respawn
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BedUseOutcome {
    Explode {
        pos: BlockPos,
        power: f32,
        fire: bool,
    },
    Occupied,
    NotNightOrThunder {
        respawn_set: BlockPos,
    },
    MonstersNearby {
        respawn_set: BlockPos,
    },
    Sleeping {
        respawn_set: BlockPos,
        skip_night_to_day_time: Option<u64>,
    },
}

#[inline]
pub const fn is_sleep_time(day_time: u64, is_thundering: bool) -> bool {
    if is_thundering {
        return true;
    }
    let tod = day_time % 24_000;
    tod >= 12_541 && tod <= 23_458
}

pub fn try_use_bed(
    dimension: DimensionId,
    day_time: u64,
    is_thundering: bool,
    bed_pos: BlockPos,
    is_occupied: bool,
    monsters_nearby: bool,
) -> BedUseOutcome {
    if !matches!(dimension, DimensionId::Overworld) {
        return BedUseOutcome::Explode {
            pos: bed_pos,
            power: 5.0,
            fire: true,
        };
    }
    if is_occupied {
        return BedUseOutcome::Occupied;
    }
    if !is_sleep_time(day_time, is_thundering) {
        return BedUseOutcome::NotNightOrThunder {
            respawn_set: bed_pos,
        };
    }
    if monsters_nearby {
        return BedUseOutcome::MonstersNearby {
            respawn_set: bed_pos,
        };
    }
    let next_morning = (day_time / 24_000 + 1) * 24_000;
    BedUseOutcome::Sleeping {
        respawn_set: bed_pos,
        skip_night_to_day_time: Some(next_morning),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survival_armor_repair_material_tags() -> Result<(), String> {
        for (armor, material) in [
            ("diamond_helmet", "diamond"),
            ("chainmail_boots", "iron_ingot"),
            ("golden_leggings", "gold_ingot"),
            ("turtle_helmet", "turtle_scute"),
            ("leather_chestplate", "leather"),
        ] {
            let target = items::item_from_name(armor).ok_or(armor)?;
            assert!(
                is_repair_material_for(target, items::item_from_name(material).ok_or(material)?),
                "{armor}"
            );
            assert!(!is_repair_material_for(
                target,
                items::item_from_name("stone").ok_or("stone")?
            ));
        }
        Ok(())
    }

    #[test]
    fn survival_reduction_order_smash_thresholds_and_conflicts() -> Result<(), String> {
        let mut effects = EffectSet::new();
        effects.apply(ActiveEffect::new(EffectId::RESISTANCE, 100, 1));
        // 20 raw, armor 20/toughness 8 => 15 effective points => 8.
        // Resistance II => 4.8, 10 EPF => 2.88.
        let damage = mitigate_damage(20.0, DamageKind::Melee, 20.0, 8.0, 0, &effects, 10);
        assert!((damage - 2.88).abs() < 1e-5);
        assert!(
            (mitigate_damage(20.0, DamageKind::Melee, 20.0, 8.0, 4, &effects, 10) - 7.2).abs()
                < 1e-5
        );
        assert_eq!(
            mitigate_damage(20.0, DamageKind::Void, 20.0, 8.0, 4, &effects, 10),
            20.0
        );
        let mace = items::item_from_name("mace").ok_or("mace")?;
        for (distance, extra) in [(1.5, 0.0), (3.0, 15.0), (8.0, 30.0), (10.0, 34.0)] {
            let att = AttackerState {
                fall_distance: distance,
                is_sprinting: true,
                ..Default::default()
            };
            let hit = melee_attack(
                &att,
                &DefenderState::default(),
                &[],
                Some(mace),
                &[(EnchantmentId::DENSITY, 2), (EnchantmentId::WIND_BURST, 2)],
                100,
            );
            assert_eq!(hit.raw_damage, 6.0 + extra);
            assert_eq!(hit.wind_burst, (distance > 1.5).then_some(1.75));
        }
        use EnchantmentId as E;
        let left = AnvilItem {
            item: items::item_from_name("trident").ok_or("trident")?,
            count: 1,
            damage: 0,
            repair_cost: 63,
            custom_name: Some("Old".into()),
            enchantments: vec![(E::RIPTIDE, 1)],
        };
        let mut right = AnvilItem {
            item: items::item_from_name("enchanted_book").ok_or("book")?,
            enchantments: vec![(E::CHANNELING, 1)],
            repair_cost: 0,
            ..left.clone()
        };
        assert_eq!(
            anvil_combine(&left, Some(&right), None, false),
            Err(AnvilError::IncompatibleItems)
        );
        right.enchantments.push((E::RIPTIDE, 1));
        assert!(matches!(
            anvil_combine(&left, Some(&right), None, false),
            Err(AnvilError::TooExpensive { .. })
        ));
        let merged =
            anvil_combine(&left, Some(&right), None, true).map_err(|e| format!("{e:?}"))?;
        assert_eq!(merged.result.enchantments, vec![(E::RIPTIDE, 2)]);
        let cleared = anvil_combine(&left, None, Some(" "), false).map_err(|e| format!("{e:?}"))?;
        assert_eq!(
            (
                cleared.level_cost,
                cleared.result.repair_cost,
                cleared.result.custom_name
            ),
            (39, 63, None)
        );
        Ok(())
    }

    #[test]
    fn effects_and_potions_match_mc_26_3_counts_and_ticks() -> Result<(), String> {
        assert_eq!(EFFECTS.len(), 40);
        assert_eq!(POTIONS.len(), 46);
        assert_eq!(ENCHANTMENTS.len(), 43);

        let turtle = PotionId::STRONG_TURTLE_MASTER;
        let meta = turtle.meta().ok_or("missing turtle master")?;
        assert_eq!(meta.effects.len(), 2);

        let mut set = EffectSet::new();
        apply_potion(&mut set, PotionId::REGENERATION, 1.0, false);
        let mut ticks_healed = 0_u32;
        for _ in 0..100 {
            let out = set.tick(10.0, 20.0, 20);
            if out.heal > 0.0 {
                ticks_healed += 1;
            }
        }
        assert_eq!(ticks_healed, 2);

        // Poison stops at 1.0 HP; milk cures all effects.
        set.apply(ActiveEffect::new(EffectId::POISON, 50, 0));
        let p_out = set.tick(1.0, 20.0, 20);
        assert_eq!(p_out.magic_damage, 0.0);
        assert!(!set.cure_milk().is_empty());
        assert!(set.is_empty());

        // Instant health heals living and harms undead.
        let (h_living, d_living) = apply_potion(&mut set, PotionId::STRONG_HEALING, 1.0, false);
        assert_eq!((h_living, d_living), (8.0, 0.0));
        let (h_undead, d_undead) = apply_potion(&mut set, PotionId::STRONG_HEALING, 1.0, true);
        assert_eq!((h_undead, d_undead), (0.0, 8.0));
        Ok(())
    }

    #[test]
    fn potion_duration_scale_is_independent_of_application_intensity() {
        for (intensity, scale, ticks) in [(1., 2., 7200), (1., 0.5, 1800), (0.25, 2., 1800)] {
            let mut set = EffectSet::new();
            apply_potion_with_duration_scale(
                &mut set,
                PotionId::SWIFTNESS,
                intensity,
                scale,
                false,
            );
            assert_eq!(set.get(EffectId::SPEED).map(|e| e.duration), Some(ticks));
        }
        let mut set = EffectSet::new();
        apply_potion_with_duration_scale(&mut set, PotionId::SWIFTNESS, 1., 0., false);
        for scale in [0., 0.5, 2.] {
            assert_eq!(
                apply_potion_with_duration_scale(&mut set, PotionId::HEALING, 1., scale, false),
                (4., 0.)
            );
            assert_eq!(
                apply_potion_with_duration_scale(&mut set, PotionId::HARMING, 0.5, scale, false),
                (0., 3.)
            );
        }
        assert!(set.is_empty());
    }

    #[test]
    fn wood_tier_still_requires_the_right_tool_family() -> Result<(), String> {
        let stone = blocks::default_state_by_name("stone").ok_or("stone")?;
        let pick = items::item_from_name("wooden_pickaxe").ok_or("pickaxe")?;
        let effects = EffectSet::new();
        assert!(can_harvest_state(stone, Some(pick)));
        assert_eq!(
            block_break_ticks(stone, Some(pick), 0, &effects, false, true),
            Some(23)
        );
        for tool in [
            None,
            Some(items::item_from_name("stick").ok_or("stick")?),
            Some(items::item_from_name("wooden_axe").ok_or("axe")?),
        ] {
            assert!(!can_harvest_state(stone, tool));
            assert_eq!(
                block_break_ticks(stone, tool, 0, &effects, false, true),
                Some(150)
            );
        }
        for name in ["dirt", "oak_log"] {
            let state = blocks::default_state_by_name(name).ok_or(name)?;
            assert!(can_harvest_state(state, None));
        }
        Ok(())
    }

    #[test]
    fn mining_armor_combat_and_ranged_formulas_match_vanilla() -> Result<(), String> {
        let diamond_ore = blocks::block_from_name("diamond_ore").ok_or("diamond_ore")?;
        let stone_pick = items::item_from_name("stone_pickaxe").ok_or("stone_pickaxe")?;
        let copper_pick = items::item_from_name("copper_pickaxe").ok_or("copper_pickaxe")?;
        let iron_pick = items::item_from_name("iron_pickaxe").ok_or("iron_pickaxe")?;
        assert!(!is_correct_tool_for_drops(diamond_ore, Some(stone_pick)));
        assert!(!is_correct_tool_for_drops(diamond_ore, Some(copper_pick)));
        assert!(is_correct_tool_for_drops(diamond_ore, Some(iron_pick)));

        let stone_state = blocks::default_state_by_name("stone").ok_or("stone")?;
        let eff = EffectSet::new();
        let ticks = block_break_ticks(stone_state, Some(iron_pick), 0, &eff, false, true)
            .ok_or("stone break ticks")?;
        assert_eq!(ticks, 8);

        // Full diamond armor (20 armor, 8 toughness) against 10.0 damage: f=4, eff=20-2.5=17.5 -> 10*(1-0.7)=3.0
        let dmg = damage_after_armor(10.0, 20.0, 8.0, 0);
        assert!((dmg - 3.0).abs() < 1e-5);
        // Breach IV reduces armor reduction by 0.60 -> 0.7 - 0.6 = 0.1 -> 9.0
        let breach_dmg = damage_after_armor(10.0, 20.0, 8.0, 4);
        assert!((breach_dmg - 9.0).abs() < 1e-5);

        // Critical hit & Shield disable by axe.
        let diamond_axe = items::item_from_name("diamond_axe").ok_or("diamond_axe")?;
        let attacker = AttackerState {
            on_ground: false,
            fall_distance: 0.5,
            pos: [0.0, 64.0, 0.0],
            ..AttackerState::default()
        };
        let mut defender = DefenderState {
            shield_blocking: true,
            look_dir: [0.0, 0.0, -1.0],
            pos: [0.0, 64.0, 2.0],
            ..DefenderState::default()
        };
        let blocked = melee_attack(&attacker, &defender, &[], Some(diamond_axe), &[], 40);
        assert!(blocked.blocked_by_shield);
        assert_eq!(blocked.shield_disabled_ticks, 100);

        defender.shield_blocking = false;
        let crit = melee_attack(&attacker, &defender, &[], Some(diamond_axe), &[], 40);
        assert!(crit.critical);
        assert!((crit.raw_damage - 13.5).abs() < 1e-4);

        let bow = bow_shot(
            20,
            &[(EnchantmentId::POWER, 5), (EnchantmentId::INFINITY, 1)],
        )
        .ok_or("bow")?;
        assert!(bow.crit);
        assert!(!bow.consumes_arrow);
        assert!((bow.base_damage - 5.0).abs() < 1e-5);

        let cb = crossbow_shot(
            10,
            &[
                (EnchantmentId::QUICK_CHARGE, 3),
                (EnchantmentId::MULTISHOT, 1),
            ],
        );
        assert!(cb.ready);
        assert_eq!(cb.projectile_count, 3);
        Ok(())
    }

    #[test]
    fn experience_curve_matches_every_representable_level_and_saturates() {
        let mut total = 0u32;
        for level in 0..=65536 {
            assert_eq!(total_xp_for_level(level), total);
            if total == u32::MAX {
                break;
            }
            assert_eq!(level_from_total_xp(total), (level, 0.));
            total = total.saturating_add(xp_for_next_level(level));
        }
        let (max_level, fraction) = level_from_total_xp(u32::MAX);
        assert!(max_level > 30 && max_level < 65536);
        assert!((0.0..1.0).contains(&fraction));
        assert_eq!(total_xp_for_level(u32::MAX), u32::MAX);
        assert_eq!(xp_for_next_level(u32::MAX), u32::MAX);
    }

    #[test]
    fn xp_enchanting_anvil_and_beds_work() -> Result<(), String> {
        assert_eq!(xp_for_next_level(0), 7);
        assert_eq!(xp_for_next_level(15), 37);
        assert_eq!(xp_for_next_level(30), 112);
        assert_eq!(level_from_total_xp(total_xp_for_level(30)).0, 30);

        let diamond_sword = items::item_from_name("diamond_sword").ok_or("diamond_sword")?;
        let opts = enchant_table_options(12345, 15, diamond_sword);
        assert_eq!(opts[0].lapis_cost, 1);
        assert_eq!(opts[2].lapis_cost, 3);
        assert!(opts[2].cost >= 30);
        assert!(!opts[2].enchantments.is_empty());

        assert_eq!(prior_work_cost(0), 0);
        assert_eq!(prior_work_cost(1), 1);
        assert_eq!(prior_work_cost(3), 7);

        let left = AnvilItem {
            item: diamond_sword,
            count: 1,
            damage: 500,
            repair_cost: prior_work_cost(1),
            custom_name: None,
            enchantments: vec![(EnchantmentId::SHARPNESS, 4)],
        };
        let book_id = items::item_from_name("enchanted_book").ok_or("enchanted_book")?;
        let right = AnvilItem {
            item: book_id,
            count: 1,
            damage: 0,
            repair_cost: 0,
            custom_name: None,
            enchantments: vec![(EnchantmentId::SHARPNESS, 4)],
        };
        let combined = anvil_combine(&left, Some(&right), Some("Excalibur"), false)
            .map_err(|e| format!("{e:?}"))?;
        assert!(
            combined
                .result
                .enchantments
                .contains(&(EnchantmentId::SHARPNESS, 5))
        );
        assert_eq!(combined.result.repair_cost, 3);

        let nether_bed = try_use_bed(
            DimensionId::Nether,
            13_000,
            false,
            BlockPos { x: 0, y: 64, z: 0 },
            false,
            false,
        );
        assert!(matches!(
            nether_bed,
            BedUseOutcome::Explode { fire: true, .. }
        ));
        Ok(())
    }

    #[test]
    fn coupled_vitals_totem_and_remaining_effects_enchantments_work() -> Result<(), String> {
        let mut vitals = SurvivalVitals::new();
        vitals.health = 2.0;
        vitals.food = 10;
        let mut effects = EffectSet::new();
        effects.apply(ActiveEffect::new(EffectId::WITHER, 80, 0));
        effects.apply(ActiveEffect::new(EffectId::HEALTH_BOOST, 200, 0));
        effects.apply(ActiveEffect::new(EffectId::SATURATION, 1, 1));

        let totem = items::item_from_name("totem_of_undying").ok_or("totem_of_undying")?;
        let mut mainhand = None;
        let mut offhand = Some(totem);
        let mut absorption = 0.0_f32;

        // Tick 1: wither deals 1.0 -> 1.0 HP, saturation restores food
        let out1 = tick_vitals_with_effects(
            &mut vitals,
            &mut effects,
            true,
            &mut absorption,
            &mut mainhand,
            &mut offhand,
        );
        assert_eq!(out1.effective_max_health, 24.0);
        assert!(!out1.totem_rescue.rescued);
        assert!(vitals.food >= 12);

        // Fatal wither tick -> Totem rescues!
        for _ in 0..45 {
            let out = tick_vitals_with_effects(
                &mut vitals,
                &mut effects,
                false,
                &mut absorption,
                &mut mainhand,
                &mut offhand,
            );
            if out.totem_rescue.rescued {
                assert!(out.totem_rescue.consumed_offhand);
                assert!(offhand.is_none());
                assert!(!effects.has(EffectId::WITHER));
                assert!(effects.has(EffectId::REGENERATION));
                assert!(effects.has(EffectId::FIRE_RESISTANCE));
                assert!(effects.has(EffectId::ABSORPTION));
                assert_eq!(vitals.health, 1.0);
                break;
            }
        }
        assert!(offhand.is_none());

        // Remaining effects & enchantments checks
        assert_eq!(effects.villager_trade_discount(10), 10);
        effects.apply(ActiveEffect::new(EffectId::HERO_OF_THE_VILLAGE, 100, 0));
        assert_eq!(effects.villager_trade_discount(10), 7);
        effects.apply(ActiveEffect::new(EffectId::BAD_OMEN, 100, 1));
        assert_eq!(
            effects.try_trigger_bad_omen(true, false),
            Some(EffectId::RAID_OMEN)
        );
        assert!(effects.has(EffectId::RAID_OMEN));

        let (repaired, rem_xp) = apply_mending_xp(5, 8);
        assert_eq!((repaired, rem_xp), (8, 1));
        assert!(!can_unequip_armor(
            &[(EnchantmentId::BINDING_CURSE, 1)],
            false
        ));
        assert!(can_unequip_armor(
            &[(EnchantmentId::BINDING_CURSE, 1)],
            true
        ));
        assert!(should_vanish_on_death(&[(
            EnchantmentId::VANISHING_CURSE,
            1
        )]));
        assert!(soul_speed_bonus(3) > 0.05);
        assert!(sneak_speed_factor(3) > 0.7);
        assert_eq!(wind_burst_knockback_multiplier(3, 2.0), Some(2.2));
        assert!(lunge_attack(3, false, false, false, 20).is_some());

        // Armor BEFORE Resistance & EPF (LivingEntity.actuallyHurt).
        let mut res_effects = EffectSet::new();
        res_effects.apply(ActiveEffect::new(EffectId::RESISTANCE, 100, 0));
        let res_def = DefenderState {
            armor: 20.0,
            armor_toughness: 0.0,
            effects: res_effects,
            ..DefenderState::default()
        };
        let high_hit_attacker = AttackerState {
            on_ground: true,
            ..AttackerState::default()
        };
        let sword = items::item_from_name("diamond_sword").ok_or("diamond_sword")?;
        let sharp_v = [(EnchantmentId::SHARPNESS, 5)];
        // raw = 1 + 6 + (0.5*5 + 0.5) = 10.0; eff_armor = max(20 - 10/2, 4) = 15.0 -> 10*(1-15/25) = 4.0;
        // then Resistance I (* 0.8) = 3.2.
        let hit_out = melee_attack(
            &high_hit_attacker,
            &res_def,
            &[],
            Some(sword),
            &sharp_v,
            100,
        );
        assert!((hit_out.final_damage - 3.2).abs() < 1e-4);

        // Mace + Density after cooldown scaling and before 1.5x crit.
        let mace = items::item_from_name("mace").ok_or("mace")?;
        let mace_att = AttackerState {
            on_ground: false,
            fall_distance: 4.0,
            ..AttackerState::default()
        };
        let mace_def = DefenderState::default();
        let mace_out = melee_attack(
            &mace_att,
            &mace_def,
            &[],
            Some(mace),
            &[(EnchantmentId::DENSITY, 2)],
            100,
        );
        // base = 6.0 (1 + 5 mace), smash = 12 + 2*(4-3) = 14, density = 0.5*2*4 = 4 => 24 * 1.5 crit = 36.0
        assert!(mace_out.critical);
        assert!((mace_out.raw_damage - 36.0).abs() < 1e-4);

        // Impaling applies only to TargetKind::Aquatic (not Normal in water/rain).
        let trident = items::item_from_name("trident").ok_or("trident")?;
        let wet_normal = DefenderState {
            kind: TargetKind::Normal,
            in_water_or_rain: true,
            ..DefenderState::default()
        };
        let aquatic = DefenderState {
            kind: TargetKind::Aquatic,
            ..DefenderState::default()
        };
        let imp_ench = [(EnchantmentId::IMPALING, 5)];
        let wet_out = melee_attack(
            &high_hit_attacker,
            &wet_normal,
            &[],
            Some(trident),
            &imp_ench,
            100,
        );
        let aq_out = melee_attack(
            &high_hit_attacker,
            &aquatic,
            &[],
            Some(trident),
            &imp_ench,
            100,
        );
        assert!((aq_out.raw_damage - wet_out.raw_damage - 12.5).abs() < 1e-4);

        // Shield 5-tick delay & Piercing bypass.
        let shield_def = DefenderState {
            shield_blocking: true,
            look_dir: [0.0, 0.0, -1.0],
            pos: [0.0, 64.0, 2.0],
            ..DefenderState::default()
        };
        let early = melee_attack_with_shield_delay(
            &high_hit_attacker,
            &shield_def,
            &[],
            Some(sword),
            &[],
            100,
            4,
        );
        assert!(!early.blocked_by_shield);
        let ready = melee_attack_with_shield_delay(
            &high_hit_attacker,
            &shield_def,
            &[],
            Some(sword),
            &[],
            100,
            5,
        );
        assert!(ready.blocked_by_shield);
        assert!(!is_projectile_blocked_by_shield(
            &shield_def,
            5,
            [0.0, 64.0, 0.0],
            1
        ));
        assert!(is_projectile_blocked_by_shield(
            &shield_def,
            5,
            [0.0, 64.0, 0.0],
            0
        ));

        // Thorns per piece with continuous float 1.0..=5.0 + 2 durability each.
        let p0 = [(EnchantmentId::THORNS, 3)];
        let p1 = [(EnchantmentId::THORNS, 2)];
        let (t_dmg, t_outcomes) =
            thorns_retaliation_per_piece(&[&p0, &p1], &[(0.1, 0.5), (0.2, 0.25)]);
        assert_eq!(t_outcomes.len(), 2);
        assert!((t_dmg - 5.0).abs() < 1e-5); // 3.0 + 2.0
        assert_eq!(t_outcomes[0].durability_cost, 2);
        assert_eq!(t_outcomes[1].durability_cost, 2);
        Ok(())
    }
}
