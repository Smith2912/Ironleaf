//! Clean-room MC 26.3 item metadata types and tag bitflags.

use crate::{BlockId, VanillaItemId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemRarity {
    Common,
    Uncommon,
    Rare,
    Epic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EquipSlot {
    Head,
    Chest,
    Legs,
    Feet,
    Body,
    Offhand,
    Saddle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolKind {
    Sword,
    Pickaxe,
    Axe,
    Shovel,
    Hoe,
    Spear,
    Shears,
    Mace,
    Trident,
    Bow,
    Crossbow,
    Brush,
    FishingRod,
    FlintAndSteel,
    Shield,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ToolTier {
    Wood,
    Stone,
    Copper,
    Iron,
    Gold,
    Diamond,
    Netherite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ItemTagFlags(pub u64);

impl ItemTagFlags {
    pub const SWORDS: Self = Self(1_u64 << 0);
    pub const PICKAXES: Self = Self(1_u64 << 1);
    pub const AXES: Self = Self(1_u64 << 2);
    pub const SHOVELS: Self = Self(1_u64 << 3);
    pub const HOES: Self = Self(1_u64 << 4);
    pub const SPEARS: Self = Self(1_u64 << 5);
    pub const HEAD_ARMOR: Self = Self(1_u64 << 6);
    pub const CHEST_ARMOR: Self = Self(1_u64 << 7);
    pub const LEG_ARMOR: Self = Self(1_u64 << 8);
    pub const FOOT_ARMOR: Self = Self(1_u64 << 9);
    pub const LOGS: Self = Self(1_u64 << 10);
    pub const LOGS_THAT_BURN: Self = Self(1_u64 << 11);
    pub const PLANKS: Self = Self(1_u64 << 12);
    pub const COALS: Self = Self(1_u64 << 13);
    pub const DYES: Self = Self(1_u64 << 14);
    pub const ARROWS: Self = Self(1_u64 << 15);
    pub const BEDS: Self = Self(1_u64 << 16);
    pub const DOORS: Self = Self(1_u64 << 17);
    pub const STAIRS: Self = Self(1_u64 << 18);
    pub const SLABS: Self = Self(1_u64 << 19);
    pub const FENCES: Self = Self(1_u64 << 20);
    pub const WALLS: Self = Self(1_u64 << 21);
    pub const BUTTONS: Self = Self(1_u64 << 22);
    pub const WOOL: Self = Self(1_u64 << 23);
    pub const SAPLINGS: Self = Self(1_u64 << 24);
    pub const LEAVES: Self = Self(1_u64 << 25);
    pub const ORES: Self = Self(1_u64 << 26);
    pub const FISHES: Self = Self(1_u64 << 27);
    pub const MEAT: Self = Self(1_u64 << 28);
    pub const BEACON_PAYMENT_ITEMS: Self = Self(1_u64 << 29);
    pub const PIGLIN_LOVED: Self = Self(1_u64 << 30);
    pub const VILLAGER_PLANTABLE_SEEDS: Self = Self(1_u64 << 31);
    pub const TRIMMABLE_ARMOR: Self = Self(1_u64 << 32);
    pub const TRIM_MATERIALS: Self = Self(1_u64 << 33);
    pub const WOODEN_TOOL_MATERIALS: Self = Self(1_u64 << 34);
    pub const STONE_TOOL_MATERIALS: Self = Self(1_u64 << 35);
    pub const COPPER_TOOL_MATERIALS: Self = Self(1_u64 << 36);
    pub const IRON_TOOL_MATERIALS: Self = Self(1_u64 << 37);
    pub const GOLD_TOOL_MATERIALS: Self = Self(1_u64 << 38);
    pub const DIAMOND_TOOL_MATERIALS: Self = Self(1_u64 << 39);
    pub const NETHERITE_TOOL_MATERIALS: Self = Self(1_u64 << 40);
    pub const REPAIRS_LEATHER_ARMOR: Self = Self(1_u64 << 41);
    pub const REPAIRS_CHAIN_ARMOR: Self = Self(1_u64 << 42);
    pub const REPAIRS_COPPER_ARMOR: Self = Self(1_u64 << 43);
    pub const REPAIRS_IRON_ARMOR: Self = Self(1_u64 << 44);
    pub const REPAIRS_GOLD_ARMOR: Self = Self(1_u64 << 45);
    pub const REPAIRS_DIAMOND_ARMOR: Self = Self(1_u64 << 46);
    pub const REPAIRS_NETHERITE_ARMOR: Self = Self(1_u64 << 47);
    pub const REPAIRS_TURTLE_HELMET: Self = Self(1_u64 << 48);
    pub const REPAIRS_WOLF_ARMOR: Self = Self(1_u64 << 49);
    pub const ENCHANTABLE_WEAPON: Self = Self(1_u64 << 50);
    pub const ENCHANTABLE_MINING: Self = Self(1_u64 << 51);
    pub const ENCHANTABLE_ARMOR: Self = Self(1_u64 << 52);
    pub const ENCHANTABLE_DURABILITY: Self = Self(1_u64 << 53);
    pub const SIGNS: Self = Self(1_u64 << 54);
    pub const HANGING_SIGNS: Self = Self(1_u64 << 55);
    pub const BOATS: Self = Self(1_u64 << 56);
    pub const CHEST_BOATS: Self = Self(1_u64 << 57);
    pub const SHULKER_BOXES: Self = Self(1_u64 << 58);
    pub const BANNERS: Self = Self(1_u64 << 59);
    pub const RAILS: Self = Self(1_u64 << 60);
    pub const ANVIL: Self = Self(1_u64 << 61);
    pub const SAND: Self = Self(1_u64 << 62);
    pub const DIRT: Self = Self(1_u64 << 63);

    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemMeta {
    pub id: VanillaItemId,
    pub name: &'static str,
    pub translation_key: &'static str,
    pub max_stack_size: u8,
    pub max_damage: u16,
    pub is_food: bool,
    pub nutrition: u8,
    pub saturation: f32,
    pub always_eat: bool,
    pub placed_block: Option<BlockId>,
    pub rarity: ItemRarity,
    pub fire_resistant: bool,
    pub explosion_resistant: bool,
    pub equip_slot: Option<EquipSlot>,
    pub armor: f32,
    pub armor_toughness: f32,
    pub knockback_resistance: f32,
    pub attack_damage: f32,
    pub attack_speed: f32,
    pub enchantability: u8,
    pub tool_kind: Option<ToolKind>,
    pub tool_tier: Option<ToolTier>,
    pub mining_speed: f32,
    pub tags: ItemTagFlags,
}
