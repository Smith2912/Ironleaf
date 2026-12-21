//! Unified MC 26.3 Phases A–E multi-dimension runtime orchestrator (`ILRG v3` persistent).
//!
//! Coordinates `DimensionManager` (`Overworld`, `Nether`, `End`), `VanillaStreamingAdapter`
//! (unrestricted chunk staging + `3x3` cross-chunk lighting + `affected_light_chunks_for_edit`),
//! `FlowingFluidSimulator`, `ScheduledTickQueue`, `FallingBlockManager`, `RandomTickEngine`,
//! `WeatherState`, `RedstoneEngine`, `vanilla_recipes`, `loot_tables`, `combat_effects`,
//! `EntityShardManager` + `mob_behaviors`, `portals`, `EndDragonFight`, and `ILRG v3`
//! checkpoint round-tripping with lossless legacy `v1`/`v2` upgrades.

mod edit_budget;
mod encounters;
use edit_budget::EditBudget;
mod interactive_blocks;
mod trident;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::sync::Arc;

mod component_rules;
mod container_components;
mod crafting_components;
pub use component_rules::melee_guard;
use ironleaf_java::gameplay_inventory::{
    self as c, ArmorTrimData, DATA_COMPONENT_BUNDLE_CONTENTS, DATA_COMPONENT_WRITABLE_BOOK_CONTENT,
    DATA_COMPONENT_WRITTEN_BOOK_CONTENT, Filterable, InventoryLimits, ItemDataComponent,
    PotionContentsData, RegistryOrDirect, TextComponentNbt, TrimMaterialDirect, TrimPatternDirect,
    VanillaItemStack, WrittenBookData, decode_vanilla_optional_stack,
    encode_vanilla_optional_stack,
};
use ironleaf_java::multiplayer_packets::{
    AttributeModifierWire, AttributeSnapshotWire, ContainerClickMode,
};
use ironleaf_model::{
    BiomeId, BiomeLookup, BlockEntityRecord, BlockPos, BlockState, BlockWorld, ChunkPos,
    DimensionGeometry, DimensionId, EntityWorldAccess, FluidId, LightLookup, VanillaBlockState,
    VanillaItemId, WorldAccess, WorldError,
    blocks::{
        self, block_from_name, block_meta, default_state, fluid_at, get_property, pack_properties,
        state_to_block, with_property,
    },
    items::{self, EquipSlot},
};
use ironleaf_sim::{
    combat_effects::{
        self, ActiveEffect, AnvilError, AnvilItem, AnvilOutcome, AttackerState, BedUseOutcome,
        DamageKind, DefenderState, EFFECTS, ENCHANTMENT_COUNT, EffectId, EffectSet, EnchantOption,
        EnchantmentId, JavaLcg, PotionId, SHIELD_AXE_DISABLE_TICKS, TargetKind, ThornsPieceOutcome,
        effect_from_name, is_shield_warmed_up, melee_attack_with_stats, should_consume_durability,
        thorns_retaliation_per_piece, total_xp_for_level, try_totem_rescue,
    },
    ender_dragon::{
        CRYSTAL_BEAM_BREAK_DAMAGE, DragonPhase, DragonRespawnStage, DragonRespawnState,
        EndDragonFight, EnderDragonPartKind, EnderDragonState, destroy_end_crystal,
    },
    entities::{
        BoatState, BoatWoodType, EntityCategory, EntityData, EntityDataValue, EntityInstance,
        EntityKindState, EntityManagerError, EntityPose, EntityShardManager, EntityTypeId,
        GossipKind, GossipRecord, MinecartKind, MinecartState, MobBrainState, MountState,
        ProjectileKind, ProjectileState, VillagerOffer, VillagerState, data_idx, entity_from_name,
        entity_meta,
        villager_trades::{VillagerBiomeType, VillagerProfession},
    },
    fluids::{
        CardinalDirection, FlowingFluidSimulator, FluidRuleConfig, FluidState, FluidTickQueue,
        SpongeBlock, WetSpongeBlock, use_bucket,
    },
    inventory::ItemId as LegacyItemId,
    loot_tables::{LootContext, LootDrop, SplitMixLootRng, evaluate_loot_table_by_name},
    mob_behaviors::{
        self, RiderVehicleInput, TradeError, TradeResult, barter_piglin_gold, dye_wolf_collar,
        execute_villager_trade, interact_mount, record_gossip, shear_sheep, step_mount_control,
        tame_cat, tame_wolf, tick_shard_entities, toggle_pet_sitting,
    },
    portals::{
        DATA_KEPT_ALL, END_SPAWN_POS, EndGatewayState, EndPortalInsertOutcome, PlayerPortalTracker,
        PortalAxis, PortalForcer, enter_end_gateway, enter_end_portal, insert_eye_of_ender,
        travel_nether_portal, try_ignite_nether_portal,
    },
    redstone::{ContainerSlot, ContainerState, CopperBulbBlock, RedstoneEngine},
    survival_mechanics::{AirChange, SurvivalVitals},
    vanilla_recipes::{
        BLAZE_POWDER_FUEL_POINTS, BrewingBottle, BrewingStandState, CraftingGrid, CraftingOutput,
        CraftingSlotItem, RECIPE_INDEX, RecipeType, SHAPED_RECIPES, SHAPELESS_INGREDIENTS,
        SHAPELESS_RECIPES, find_blasting, find_crafting_recipe, find_smelting, find_smoking,
        smithing_craft, stonecutter_craft, stonecutter_options, vanilla_fuel_burn_ticks,
    },
    world_ticks::{
        FallingBlockManager, MAX_RANDOM_TICK_SPEED, RANDOM_TICK_SPEED, RandomTickEngine,
        ScheduledTickQueue, TickKind, TickRng, WeatherState, is_falling_block,
        tick_precipitation_at,
    },
};
use ironleaf_storage::{
    actors::StoredToolWear,
    region_checkpoint::{
        BLOCK_ENTITY_TYPE_BREWING_STAND, BLOCK_ENTITY_TYPE_CHEST, BLOCK_ENTITY_TYPE_END_GATEWAY,
        BLOCK_ENTITY_TYPE_FURNACE, BLOCK_ENTITY_TYPE_TRAPPED_CHEST, BlockEntityDisambiguationV3,
        RegionCheckpointV3, StoredBlockEntityRecord, StoredBoatV3, StoredBrewingBottleV3,
        StoredBrewingStandV3, StoredChestV3, StoredDimensionData, StoredDragonFightV3,
        StoredDragonRespawnV3, StoredDragonStateV3, StoredEffectV3, StoredEndGatewayV3,
        StoredEntityInstanceV3, StoredEntityKindV3, StoredEntityRecord, StoredFluidTickV3,
        StoredFurnaceV3, StoredItemSlotV3, StoredMinecartV3, StoredMobBrainV3, StoredMountV3,
        StoredMovingPistonV3, StoredPlayerGameplay, StoredPlayerV3, StoredProjectileV3,
        StoredRedstoneBlockEventV3, StoredRedstoneStateV3, StoredRedstoneTickV3,
        StoredRegionGround, StoredRegionLedger, StoredScheduledTickV3, StoredStackV3,
        StoredTickKindV3, StoredTorchToggleV3, StoredVillagerGossipV3, StoredVillagerOfferV3,
        StoredVillagerV3, StoredWeatherV3, StoredWorldSettings,
        decode_region_checkpoint_v3_or_upgrade, disambiguate_block_entity_v3,
    },
};

use ironleaf_world::{
    block_updates::propagate_neighbor_updates,
    chunk_light::ChunkLightData,
    dimensions::{DimensionError, DimensionManager, DimensionState, VanillaBiomeGrid},
    vanilla_biomes::biome_from_name,
    vanilla_structures::{
        STRUCTURE_SET_ENTRIES, STRUCTURE_SETS, STRUCTURES, random_spread_chunk,
        structure_accepts_biome, structure_from_name,
    },
};

use crate::edit_owner::affected_light_chunks_for_edit;
use crate::loading_chunk::{
    MAXIMUM_VANILLA_CHUNK_BYTES, build_vanilla_block_entity_nbt,
    encode_chunk_light_bytes_with_geometry, vanilla_block_entity_type,
};
use crate::normal_region::{
    legacy_to_vanilla_block, legacy_to_vanilla_item,
    vanilla_adapter::{VanillaAdapterError, VanillaStreamingAdapter, default_vanilla_frame_limits},
};

pub const MAX_WORLD_TICKS_PER_STEP: usize = 65_536;
pub const MAX_EXPLOSIONS_PER_TICK: usize = 16;
pub const MAX_FALLING_BLOCKS_PER_SHARD: usize = 256;
pub use ironleaf_sim::entities::MAX_NON_PLAYER_ENTITIES_PER_SHARD;
pub const MAX_FILL_BLOCK_MODIFICATIONS: usize = 32_768;
pub const CLIENT_LOAD_TIMEOUT_TICKS: u16 = 60;
pub const CONTAINER_STILL_VALID_RANGE_SQ: f64 = 64.0;
pub const POWDER_SNOW_FREEZE_TICKS: u16 = 140;

pub use ironleaf_sim::game_rules::{GameRuleMap, GameRuleValue};

/// A rejected block contact lets the network host correct stale client terrain
/// before it retries the player's position. No coordinates are logged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveContact {
    Clear,
    DepartingEdge,
    Block(BlockPos, VanillaBlockState),
    EntityOrBorder,
}

/// Authoritative validation result returned by [`WorldRuntime::validate_and_apply_player_move`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveOutcome {
    pub contact: MoveContact,
    pub accepted: bool,
    pub rubber_band: Option<([f64; 3], f32, f32)>,
    pub kick_flying: bool,
}

/// Notification emitted when an item cooldown starts (`duration_ticks > 0`) or expires (`0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CooldownNotification {
    pub player_uuid: [u8; 16],
    pub cooldown_group: String,
    pub duration_ticks: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CooldownEntry {
    start_tick: u64,
    end_tick: u64,
}

/// Per-player item cooldown registry matching MC 26.3 `net.minecraft.world.item.ItemCooldowns`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemCooldowns {
    tick_count: u64,
    cooldowns: BTreeMap<String, CooldownEntry>,
}

impl ItemCooldowns {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn normalize_group(group: &str) -> String {
        let bare = group.trim();
        if bare.contains(':') {
            bare.to_owned()
        } else {
            format!("minecraft:{bare}")
        }
    }

    pub fn default_duration_for_item(item: VanillaItemId) -> u32 {
        match items::item_name(item) {
            Some("ender_pearl") => 20,
            Some("chorus_fruit") => 20,
            Some("shield") => 100,
            Some("wind_charge") => 10,
            Some("goat_horn") => 140,
            _ => 0,
        }
    }

    pub fn set_cooldown(&mut self, group: &str, ticks: u32) -> Option<(String, i32)> {
        let key = Self::normalize_group(group);
        if ticks == 0 {
            if self.cooldowns.remove(&key).is_some() {
                return Some((key, 0));
            }
            return None;
        }
        let end_tick = self.tick_count.saturating_add(u64::from(ticks));
        self.cooldowns.insert(
            key.clone(),
            CooldownEntry {
                start_tick: self.tick_count,
                end_tick,
            },
        );
        let dur = i32::try_from(ticks).unwrap_or(i32::MAX);
        Some((key, dur))
    }

    pub fn is_on_cooldown(&self, group: &str) -> bool {
        let key = Self::normalize_group(group);
        self.cooldowns
            .get(&key)
            .is_some_and(|e| e.end_tick > self.tick_count)
    }

    pub fn remaining_ticks(&self, group: &str) -> u32 {
        let key = Self::normalize_group(group);
        self.cooldowns.get(&key).map_or(0, |e| {
            u32::try_from(e.end_tick.saturating_sub(self.tick_count)).unwrap_or(u32::MAX)
        })
    }

    pub fn tick(&mut self, player_uuid: [u8; 16]) -> Vec<CooldownNotification> {
        self.tick_count = self.tick_count.saturating_add(1);
        let mut expired = Vec::new();
        self.cooldowns.retain(|group, entry| {
            if entry.end_tick <= self.tick_count {
                expired.push(CooldownNotification {
                    player_uuid,
                    cooldown_group: group.clone(),
                    duration_ticks: 0,
                });
                false
            } else {
                true
            }
        });
        expired
    }
}

const MAX_TRACKED_BEACONS_PER_DIM: usize = 256;

/// Paid selection for the lifetime of this beacon in the current session.
/// A temporary drop in pyramid levels only limits the active effects.
#[derive(Debug, Clone, Copy)]
struct BeaconSelection {
    primary: EffectId,
    secondary: Option<EffectId>,
}

/// Active effects on the most recent pulse, also used by the beacon menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RuntimeBeaconState {
    pub levels: u8,
    pub primary: Option<EffectId>,
    pub secondary: Option<EffectId>,
}

#[inline]
fn block_name(state: VanillaBlockState) -> Option<&'static str> {
    state_to_block(state).and_then(block_meta).map(|m| m.name)
}

/// Errors returned by [`WorldRuntime`] operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldRuntimeError {
    InvalidDimension(String),
    World(WorldError),
    Dimension(DimensionError),
    Adapter(String),
    Entity(EntityManagerError),
    Storage(String),
    PlayerNotFound,
    Trade(TradeError),
    Portal(String),
    InvalidContainer(String),
    Anvil(AnvilError),
}

impl fmt::Display for WorldRuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDimension(d) => write!(f, "invalid dimension `{d}`"),
            Self::World(e) => write!(f, "world error: {e:?}"),
            Self::Dimension(e) => write!(f, "dimension error: {e}"),
            Self::Adapter(s) => write!(f, "streaming adapter error: {s}"),
            Self::Entity(e) => write!(f, "entity error: {e:?}"),
            Self::Storage(s) => write!(f, "storage error: {s}"),
            Self::PlayerNotFound => write!(f, "player not found"),
            Self::Trade(e) => write!(f, "villager trade error: {e:?}"),
            Self::Portal(s) => write!(f, "portal error: {s}"),
            Self::InvalidContainer(s) => write!(f, "container error: {s}"),
            Self::Anvil(e) => write!(f, "anvil error: {e:?}"),
        }
    }
}

impl std::error::Error for WorldRuntimeError {}

impl From<WorldError> for WorldRuntimeError {
    fn from(value: WorldError) -> Self {
        Self::World(value)
    }
}

impl From<DimensionError> for WorldRuntimeError {
    fn from(value: DimensionError) -> Self {
        Self::Dimension(value)
    }
}

impl From<VanillaAdapterError> for WorldRuntimeError {
    fn from(value: VanillaAdapterError) -> Self {
        Self::Adapter(format!("{value:?}"))
    }
}

impl From<EntityManagerError> for WorldRuntimeError {
    fn from(value: EntityManagerError) -> Self {
        Self::Entity(value)
    }
}

impl From<TradeError> for WorldRuntimeError {
    fn from(value: TradeError) -> Self {
        Self::Trade(value)
    }
}

impl From<AnvilError> for WorldRuntimeError {
    fn from(value: AnvilError) -> Self {
        Self::Anvil(value)
    }
}

/// Hard operational budget on total random-tick block samples per dimension per tick.
pub const MAX_RANDOM_TICKS_PER_DIM_TICK: u32 = 16_384;

/// Configuration for creating a [`WorldRuntime`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldRuntimeConfig {
    pub seed: i64,
    pub overworld_radius: i32,
    pub secondary_radius: i32,
    pub max_chunks_per_dimension: usize,
    pub random_tick_speed: u32,
    pub difficulty_normal_or_hard: bool,
}

impl Default for WorldRuntimeConfig {
    fn default() -> Self {
        Self {
            seed: 0,
            overworld_radius: 4,
            secondary_radius: 1,
            max_chunks_per_dimension: 1024,
            random_tick_speed: RANDOM_TICK_SPEED,
            difficulty_normal_or_hard: true,
        }
    }
}

/// Canonical runtime item stack bridging `ironleaf-java`, `ironleaf-sim`, and `ILRG v3`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeItemStack {
    pub item: VanillaItemId,
    pub count: u8,
    pub damage: u16,
    pub components_nbt: Vec<u8>,
}

impl RuntimeItemStack {
    pub fn new(item: VanillaItemId, count: u8) -> Self {
        Self {
            item,
            count: count.max(1),
            damage: 0,
            components_nbt: Vec::new(),
        }
    }

    pub fn with_damage(item: VanillaItemId, count: u8, damage: u16) -> Self {
        Self {
            item,
            count: count.max(1),
            damage,
            components_nbt: Vec::new(),
        }
    }

    pub fn to_java_stack(&self) -> VanillaItemStack {
        if !self.components_nbt.is_empty()
            && let Ok(Some(mut decoded)) = decode_vanilla_optional_stack(
                &self.components_nbt,
                InventoryLimits::vanilla_extended(),
            )
        {
            decoded.count = self.count;
            decoded.item_id = self.item.0 as i32;
            if self.damage == 0 {
                decoded
                    .added_components
                    .retain(|c| !matches!(c, ItemDataComponent::Damage(_)));
            } else if !decoded
                .removed_components
                .contains(&c::DATA_COMPONENT_DAMAGE)
            {
                if let Some(ItemDataComponent::Damage(d)) = decoded
                    .added_components
                    .iter_mut()
                    .find(|c| matches!(c, ItemDataComponent::Damage(_)))
                {
                    *d = u32::from(self.damage);
                } else if self.damage > 0 {
                    decoded
                        .added_components
                        .push(ItemDataComponent::Damage(u32::from(self.damage)));
                }
            }
            return decoded;
        }
        let mut added_components = Vec::new();
        if self.damage > 0 {
            added_components.push(ItemDataComponent::Damage(u32::from(self.damage)));
        }
        VanillaItemStack {
            count: self.count,
            item_id: self.item.0 as i32,
            added_components,
            removed_components: Vec::new(),
        }
    }

    pub fn from_java_stack(stack: &VanillaItemStack) -> Option<Self> {
        if stack.count == 0 || stack.item_id <= 0 {
            return None;
        }
        let item = VanillaItemId(u32::try_from(stack.item_id).ok()?);
        if !item.is_valid() {
            return None;
        }
        let mut damage = 0_u16;
        for comp in &stack.added_components {
            if let ItemDataComponent::Damage(d) = comp {
                damage = u16::try_from(*d).unwrap_or(u16::MAX);
            }
        }
        let components_nbt = if !stack.added_components.is_empty()
            || !stack.removed_components.is_empty()
        {
            encode_vanilla_optional_stack(Some(stack), InventoryLimits::vanilla_extended()).ok()?
        } else {
            Vec::new()
        };
        Some(Self {
            item,
            count: stack.count.min(99),
            damage,
            components_nbt,
        })
    }

    pub fn enchantments(&self) -> Vec<(EnchantmentId, u8)> {
        if self.components_nbt.is_empty() {
            return Vec::new();
        }
        let Ok(Some(decoded)) = decode_vanilla_optional_stack(
            &self.components_nbt,
            InventoryLimits::vanilla_extended(),
        ) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for comp in &decoded.added_components {
            if let ItemDataComponent::Enchantments(pairs)
            | ItemDataComponent::StoredEnchantments(pairs) = comp
            {
                for &(raw_id, raw_lvl) in pairs {
                    if let Ok(eid) = u8::try_from(raw_id)
                        && usize::from(eid) < ENCHANTMENT_COUNT
                    {
                        let lvl = u8::try_from(raw_lvl.clamp(1, 255)).unwrap_or(1);
                        out.push((EnchantmentId(eid), lvl));
                    }
                }
            }
        }
        out
    }

    pub fn custom_name_text(&self) -> Option<String> {
        if self.components_nbt.is_empty() {
            return None;
        }
        let Ok(Some(decoded)) = decode_vanilla_optional_stack(
            &self.components_nbt,
            InventoryLimits::vanilla_extended(),
        ) else {
            return None;
        };
        decoded.added_components.iter().find_map(|c| match c {
            ItemDataComponent::CustomName(TextComponentNbt::Plain(text))
            | ItemDataComponent::CustomName(TextComponentNbt::Compound { text, .. }) => {
                Some(text.clone())
            }
            _ => None,
        })
    }

    pub fn with_custom_name(&mut self, name: Option<&str>) {
        let mut stack = self.to_java_stack();
        stack
            .added_components
            .retain(|c| !matches!(c, ItemDataComponent::CustomName(_)));
        if let Some(text) = name.filter(|s| !s.is_empty()) {
            stack
                .added_components
                .push(ItemDataComponent::CustomName(TextComponentNbt::Plain(
                    text.to_string(),
                )));
        }
        self.apply_java_components(&stack);
    }

    fn apply_java_components(&mut self, stack: &VanillaItemStack) {
        if stack.added_components.is_empty() && stack.removed_components.is_empty() {
            self.components_nbt.clear();
        } else if let Ok(encoded) =
            encode_vanilla_optional_stack(Some(stack), InventoryLimits::vanilla_extended())
        {
            self.components_nbt = encoded;
        }
    }

    pub fn max_stack_size(&self) -> u8 {
        if !self.components_nbt.is_empty() {
            let stack = self.to_java_stack();
            if let Some(ItemDataComponent::MaxStackSize(n)) =
                stack.component(c::DATA_COMPONENT_MAX_STACK_SIZE)
            {
                return (*n).clamp(1, 99) as u8;
            }
            if stack
                .removed_components
                .contains(&c::DATA_COMPONENT_MAX_STACK_SIZE)
            {
                return 1;
            }
        }
        items::max_stack_size(self.item).clamp(1, 99)
    }

    #[inline]
    pub fn can_stack_with(&self, other: &Self) -> bool {
        self.item == other.item
            && self.damage == other.damage
            && (self.components_nbt == other.components_nbt || {
                let mut a = self.to_java_stack();
                let mut b = other.to_java_stack();
                for stack in [&mut a, &mut b] {
                    stack.count = 1;
                    stack
                        .added_components
                        .sort_unstable_by_key(ItemDataComponent::component_id);
                    stack.removed_components.sort_unstable();
                }
                a == b
            })
    }

    pub fn with_enchantments(&mut self, enchants: &[(EnchantmentId, u8)], stored: bool) {
        let mut stack = self.to_java_stack();
        stack.added_components.retain(|c| {
            !matches!(
                c,
                ItemDataComponent::Enchantments(_) | ItemDataComponent::StoredEnchantments(_)
            )
        });
        if !enchants.is_empty() {
            let pairs: Vec<(i32, i32)> = enchants
                .iter()
                .map(|&(id, lvl)| (i32::from(id.0), i32::from(lvl.max(1))))
                .collect();
            if stored {
                stack
                    .added_components
                    .push(ItemDataComponent::StoredEnchantments(pairs));
            } else {
                stack
                    .added_components
                    .push(ItemDataComponent::Enchantments(pairs));
            }
        }
        self.apply_java_components(&stack);
    }

    pub fn repair_cost(&self) -> u32 {
        if self.components_nbt.is_empty() {
            return 0;
        }
        let Ok(Some(decoded)) = decode_vanilla_optional_stack(
            &self.components_nbt,
            InventoryLimits::vanilla_extended(),
        ) else {
            return 0;
        };
        decoded
            .added_components
            .iter()
            .find_map(|c| match c {
                ItemDataComponent::RepairCost(rc) => Some(*rc),
                _ => None,
            })
            .unwrap_or(0)
    }

    pub fn with_repair_cost(&mut self, cost: u32) {
        let mut stack = self.to_java_stack();
        stack
            .added_components
            .retain(|c| !matches!(c, ItemDataComponent::RepairCost(_)));
        if cost > 0 {
            stack
                .added_components
                .push(ItemDataComponent::RepairCost(cost));
        }
        self.apply_java_components(&stack);
    }

    pub fn potion_id(&self) -> Option<PotionId> {
        if self.components_nbt.is_empty() {
            return None;
        }
        let Ok(Some(decoded)) = decode_vanilla_optional_stack(
            &self.components_nbt,
            InventoryLimits::vanilla_extended(),
        ) else {
            return None;
        };
        decoded.added_components.iter().find_map(|c| match c {
            ItemDataComponent::PotionContents(pc) => pc
                .potion_id
                .and_then(|id| u8::try_from(id).ok())
                .map(PotionId)
                .filter(|p| p.is_valid()),
            _ => None,
        })
    }

    pub fn with_potion_id(&mut self, potion: Option<PotionId>) {
        let mut stack = self.to_java_stack();
        stack
            .added_components
            .retain(|c| !matches!(c, ItemDataComponent::PotionContents(_)));
        if let Some(p) = potion.filter(|p| p.is_valid()) {
            stack
                .added_components
                .push(ItemDataComponent::PotionContents(PotionContentsData {
                    potion_id: Some(i32::from(p.0)),
                    custom_color: None,
                    custom_effects: Vec::new(),
                    custom_name: None,
                }));
        }
        self.apply_java_components(&stack);
    }

    pub fn dyed_color(&self) -> Option<u32> {
        if self.components_nbt.is_empty() {
            return None;
        }
        let Ok(Some(decoded)) = decode_vanilla_optional_stack(
            &self.components_nbt,
            InventoryLimits::vanilla_extended(),
        ) else {
            return None;
        };
        decoded.added_components.iter().find_map(|c| match c {
            ItemDataComponent::DyedColor(rgb) => Some(*rgb as u32),
            _ => None,
        })
    }

    pub fn with_dyed_color(&mut self, rgb: Option<u32>) {
        let mut stack = self.to_java_stack();
        stack
            .added_components
            .retain(|c| !matches!(c, ItemDataComponent::DyedColor(_)));
        if let Some(color) = rgb {
            stack
                .added_components
                .push(ItemDataComponent::DyedColor(color as i32));
        }
        self.apply_java_components(&stack);
    }

    pub fn with_armor_trim(&mut self, pattern: &str, material: &str) {
        let mut stack = self.to_java_stack();
        stack
            .added_components
            .retain(|c| !matches!(c, ItemDataComponent::Trim(_)));
        let key = |name: &str| format!("minecraft:{}", name.trim_start_matches("minecraft:"));
        let pat_id =
            ironleaf_java::configuration_exchange::vanilla_trim_pattern_wire_id(&key(pattern));
        let mat_id = ironleaf_java::core_profile::CandidateCoreProfile::new()
            .ok()
            .and_then(|profile| profile.id("minecraft:trim_material", &key(material)).ok());
        if let (Some(pat), Some(mat)) = (pat_id, mat_id) {
            stack
                .added_components
                .push(ItemDataComponent::Trim(ArmorTrimData {
                    material: RegistryOrDirect::Reference(mat.wire_id()),
                    pattern: RegistryOrDirect::Reference(pat),
                }));
        } else {
            stack
                .added_components
                .push(ItemDataComponent::Trim(ArmorTrimData {
                    material: RegistryOrDirect::Direct(TrimMaterialDirect {
                        palette_id: material.to_owned(),
                        description: TextComponentNbt::Plain(material.to_owned()),
                    }),
                    pattern: RegistryOrDirect::Direct(TrimPatternDirect {
                        asset_id: pattern.to_owned(),
                        description: TextComponentNbt::Plain(pattern.to_owned()),
                        decal: false,
                    }),
                }));
        }
        self.apply_java_components(&stack);
    }

    pub fn container_items(&self) -> Option<Vec<Option<Self>>> {
        if self.components_nbt.is_empty() {
            return None;
        }
        let Ok(Some(decoded)) = decode_vanilla_optional_stack(
            &self.components_nbt,
            InventoryLimits::vanilla_extended(),
        ) else {
            return None;
        };
        decoded.added_components.iter().find_map(|c| match c {
            ItemDataComponent::Container(slots) => Some(
                slots
                    .iter()
                    .map(|opt| opt.as_ref().and_then(Self::from_java_stack))
                    .collect(),
            ),
            _ => None,
        })
    }

    pub fn with_container_items(&mut self, slots: &[Option<Self>]) {
        let mut stack = self.to_java_stack();
        stack
            .added_components
            .retain(|c| !matches!(c, ItemDataComponent::Container(_)));
        if slots.iter().any(Option::is_some) {
            let wire_slots = slots
                .iter()
                .map(|opt| opt.as_ref().map(Self::to_java_stack))
                .collect();
            stack
                .added_components
                .push(ItemDataComponent::Container(wire_slots));
        }
        self.apply_java_components(&stack);
    }

    pub fn bundle_items(&self) -> Option<Vec<Self>> {
        let stack = self.to_java_stack();
        let ItemDataComponent::BundleContents(items) =
            stack.component(DATA_COMPONENT_BUNDLE_CONTENTS)?
        else {
            return None;
        };
        items.iter().map(Self::from_java_stack).collect()
    }

    pub fn with_bundle_items(&mut self, items: &[Self]) {
        let mut stack = self.to_java_stack();
        stack
            .added_components
            .retain(|c| c.component_id() != DATA_COMPONENT_BUNDLE_CONTENTS);
        stack
            .removed_components
            .retain(|id| *id != DATA_COMPONENT_BUNDLE_CONTENTS);
        if !items.is_empty() {
            stack
                .added_components
                .push(ItemDataComponent::BundleContents(
                    items.iter().map(Self::to_java_stack).collect(),
                ));
        }
        self.apply_java_components(&stack);
    }

    pub fn to_crafting_slot_item(&self) -> CraftingSlotItem {
        let mut slot = CraftingSlotItem::simple(self.item);
        slot.count = self.count;
        slot.damage = self.damage;
        slot.potion = self.potion_id();
        slot.dyed_color = self.dyed_color();
        self.copy_recipe_inputs(&mut slot);
        slot
    }

    pub fn from_crafting_output(out: &CraftingOutput) -> Self {
        let mut stack = Self::with_damage(out.item, out.count, out.damage);
        if out.potion.is_some() {
            stack.with_potion_id(out.potion);
        }
        if out.dyed_color.is_some() {
            stack.with_dyed_color(out.dyed_color);
        }
        stack.copy_recipe_output(&out.dynamic_data);
        stack
    }

    pub fn to_stored_v3(&self) -> StoredStackV3 {
        let wear = (self.damage > 0).then(|| StoredToolWear {
            damage: u32::from(self.damage),
            maximum: u32::from(self.max_damage()),
        });
        StoredStackV3 {
            item: self.item.0,
            count: u32::from(self.count.clamp(1, 99)),
            wear,
            components_payload: self.components_nbt.clone(),
        }
    }

    pub fn from_stored_v3(stored: &StoredStackV3) -> Self {
        Self {
            item: VanillaItemId(stored.item),
            count: u8::try_from(stored.count.clamp(1, 99)).unwrap_or(99),
            damage: stored
                .wear
                .as_ref()
                .map_or(0, |w| u16::try_from(w.damage).unwrap_or(u16::MAX)),
            components_nbt: stored.components_payload.clone(),
        }
    }
}

/// Active container type attached to a player window or block entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeContainerKind {
    Inventory,
    Chest,
    DoubleChest { partner_pos: BlockPos },
    Barrel,
    ShulkerBox,
    EnderChest,
    CraftingTable,
    Furnace,
    BlastFurnace,
    Smoker,
    BrewingStand,
    Beacon,
    EnchantingTable,
    Anvil,
    Stonecutter,
    SmithingTable,
    Grindstone,
    Hopper,
    Dispenser,
    Dropper,
    Merchant { villager_entity_id: i32 },
    StorageCart { id: i32, hopper: bool },
}

impl RuntimeContainerKind {
    /// MC 26.3 `BuiltInRegistries.MENU` zero-based screen type ID (`assets/screens.json`),
    /// or `None` for player own-inventory (`container_id == 0`).
    pub const fn menu_type_id(&self) -> Option<i32> {
        match self {
            Self::Inventory => None,
            Self::Chest | Self::Barrel | Self::EnderChest => Some(2),
            Self::DoubleChest { .. } => Some(5),
            Self::Dispenser | Self::Dropper => Some(6),
            Self::Anvil => Some(8),
            Self::Beacon => Some(9),
            Self::BlastFurnace => Some(10),
            Self::BrewingStand => Some(11),
            Self::CraftingTable => Some(12),
            Self::EnchantingTable => Some(13),
            Self::Furnace => Some(14),
            Self::Grindstone => Some(15),
            Self::StorageCart { hopper, .. } => Some(if *hopper { 16 } else { 2 }),
            Self::Hopper => Some(16),
            Self::Merchant { .. } => Some(19),
            Self::ShulkerBox => Some(20),
            Self::SmithingTable => Some(21),
            Self::Smoker => Some(22),
            Self::Stonecutter => Some(24),
        }
    }

    pub const fn container_slot_count(&self) -> usize {
        match self {
            Self::Inventory => 10, // 0=output, 1..=4=craft, 5..=8=armor, 45=offhand handled separately
            Self::Chest | Self::Barrel | Self::ShulkerBox | Self::EnderChest => 27,
            Self::DoubleChest { .. } => 54,
            Self::CraftingTable => 10,
            Self::Furnace | Self::BlastFurnace | Self::Smoker => 3,
            Self::BrewingStand => 5,
            Self::Beacon => 1,
            Self::EnchantingTable => 2,
            Self::Anvil => 3,
            Self::Stonecutter => 2,
            Self::SmithingTable => 4,
            Self::Grindstone => 3,
            Self::StorageCart { hopper, .. } => {
                if *hopper {
                    5
                } else {
                    27
                }
            }
            Self::Hopper => 5,
            Self::Dispenser | Self::Dropper => 9,
            Self::Merchant { .. } => 3,
        }
    }

    pub const fn default_title(&self) -> &'static str {
        match self {
            Self::Inventory => "Inventory",
            Self::Chest => "Chest",
            Self::DoubleChest { .. } => "Large Chest",
            Self::Barrel => "Barrel",
            Self::ShulkerBox => "Shulker Box",
            Self::EnderChest => "Ender Chest",
            Self::CraftingTable => "Crafting",
            Self::Furnace => "Furnace",
            Self::BlastFurnace => "Blast Furnace",
            Self::Smoker => "Smoker",
            Self::BrewingStand => "Brewing Stand",
            Self::Beacon => "Beacon",
            Self::EnchantingTable => "Enchant",
            Self::Anvil => "Repair & Name",
            Self::Stonecutter => "Stonecutter",
            Self::SmithingTable => "Upgrade Gear",
            Self::Grindstone => "Repair & Disenchant",
            Self::StorageCart { hopper, .. } => {
                if *hopper {
                    "Minecart with Hopper"
                } else {
                    "Minecart with Chest"
                }
            }
            Self::Hopper => "Item Hopper",
            Self::Dispenser => "Dispenser",
            Self::Dropper => "Dropper",
            Self::Merchant { .. } => "Villager",
        }
    }
}

/// Persisted/active block-entity furnace payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeFurnaceState {
    pub input: Option<RuntimeItemStack>,
    pub fuel: Option<RuntimeItemStack>,
    pub output: Option<RuntimeItemStack>,
    pub burn_time: u16,
    pub burn_duration: u16,
    pub cook_progress: u16,
    pub cook_total: u16,
    pub blast_or_smoker: u8,
}

impl RuntimeFurnaceState {
    fn to_stored_v3(&self, pos: BlockPos) -> StoredFurnaceV3 {
        StoredFurnaceV3 {
            pos,
            input: self.input.as_ref().map(RuntimeItemStack::to_stored_v3),
            fuel: self.fuel.as_ref().map(RuntimeItemStack::to_stored_v3),
            output: self.output.as_ref().map(RuntimeItemStack::to_stored_v3),
            burn_time: self.burn_time,
            burn_duration: self.burn_duration,
            cook_progress: self.cook_progress,
            cook_total: self.cook_total,
            blast_or_smoker: self.blast_or_smoker,
        }
    }
}

impl Default for RuntimeFurnaceState {
    fn default() -> Self {
        Self {
            input: None,
            fuel: None,
            output: None,
            burn_time: 0,
            burn_duration: 0,
            cook_progress: 0,
            cook_total: 200,
            blast_or_smoker: 0,
        }
    }
}

/// Player state managed by [`WorldRuntime`] across all three dimensions.
#[derive(Debug, Clone, PartialEq)]
pub struct RuntimePlayer {
    pub uuid: [u8; 16],
    pub username: String,
    pub entity_id: i32,
    pub dimension: DimensionId,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub crouching: bool,
    pub sprinting: bool,
    pub health: f32,
    pub max_health: f32,
    pub food: u8,
    pub saturation: f32,
    pub exhaustion: f32,
    pub air_ticks: i16,
    // Transient, consumed once. The socket host already sampled the
    // player's pose, water column and Respiration for this tick.
    survival_input: Option<(AirChange, bool)>,
    pub last_survival_damage: Option<DamageKind>,
    pub xp_level: u32,
    pub xp_progress: f32,
    pub xp_total: u32,
    pub selected_slot: u8,
    pub respawn: Option<(DimensionId, BlockPos, bool)>,
    pub effects: EffectSet,
    /// Vanilla player inventory slots: 0..=8 hotbar, 9..=35 main, 36..=39 armor, 40 offhand.
    pub slots: [Option<RuntimeItemStack>; 41],
    pub ender_chest: [Option<RuntimeItemStack>; 27],
    pub cursor: Option<RuntimeItemStack>,
    pub portal_tracker: PlayerPortalTracker,
    pub open_container: Option<(u8, RuntimeContainerKind, Option<BlockPos>)>,
    // Per connection. Closing a menu must not immediately recycle the
    // window ID for late clicks or another viewer's slot updates.
    next_window_id: u8,
    pub ledger: StoredRegionLedger,
    pub last_attack_tick: Option<u64>,
    pub fall_distance: f32,
    pub shield_blocking: bool,
    pub riptide_ticks: u32,
    riptide_stack: Option<RuntimeItemStack>,
    pub shield_disable_ticks: u32,
    pub shield_use_ticks: u32,
    pub main_hand_right: bool,
    pub skin_customisation: u8,
    pub absorption: f32,
    pub score: i32,
    pub shoulder_left: Option<u32>,
    pub shoulder_right: Option<u32>,
    pub creative: bool,
    pub spectator: bool,
    pub adventure: bool,
    pub allow_flight: bool,
    pub fall_flying: bool,
    pub sleeping: bool,
    pub sleep_pos: Option<BlockPos>,
    pub pose: EntityPose,
    pub eye_height: f32,
    pub freeze_ticks: u16,
    pub fire_ticks: i16,
    pub invulnerable_ticks: u16,
    pub regen_timer: u16,
    pub starve_timer: u16,
    pub drown_timer: u16,
    pub has_client_loaded: bool,
    pub client_load_timeout_ticks: u16,
    pub waiting_for_respawn: bool,
    pub received_position_this_tick: bool,
    pub received_movement_this_tick: bool,
    pub first_good_pos: [f64; 3],
    pub above_ground_ticks: u32,
    pub client_is_floating: bool,
    pub(crate) floating_checked_this_tick: bool,
    pub container_state_id: i32,
    pub container_resync_needed: bool,
    pub item_cooldowns: ItemCooldowns,
}

impl RuntimePlayer {
    pub fn new(uuid: [u8; 16], username: String, entity_id: i32, spawn_pos: BlockPos) -> Self {
        let pos = [
            f64::from(spawn_pos.x) + 0.5,
            f64::from(spawn_pos.y),
            f64::from(spawn_pos.z) + 0.5,
        ];
        Self {
            uuid,
            username,
            entity_id,
            dimension: DimensionId::Overworld,
            position: pos,
            velocity: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
            crouching: false,
            sprinting: false,
            health: 20.0,
            max_health: 20.0,
            food: 20,
            saturation: 5.0,
            exhaustion: 0.0,
            air_ticks: 300,
            survival_input: None,
            last_survival_damage: None,
            xp_level: 0,
            xp_progress: 0.0,
            xp_total: 0,
            selected_slot: 0,
            respawn: None,
            effects: EffectSet::new(),
            slots: std::array::from_fn(|_| None),
            ender_chest: std::array::from_fn(|_| None),
            cursor: None,
            portal_tracker: PlayerPortalTracker::default(),
            open_container: None,
            next_window_id: 1,
            ledger: zero_stored_ledger(),
            last_attack_tick: None,
            fall_distance: 0.0,
            shield_blocking: false,
            riptide_ticks: 0,
            riptide_stack: None,
            shield_disable_ticks: 0,
            shield_use_ticks: 0,
            main_hand_right: true,
            skin_customisation: 0,
            absorption: 0.0,
            score: 0,
            shoulder_left: None,
            shoulder_right: None,
            creative: false,
            spectator: false,
            adventure: false,
            allow_flight: false,
            fall_flying: false,
            sleeping: false,
            sleep_pos: None,
            pose: EntityPose::Standing,
            eye_height: 1.62,
            freeze_ticks: 0,
            fire_ticks: 0,
            invulnerable_ticks: 0,
            regen_timer: 0,
            starve_timer: 0,
            drown_timer: 0,
            has_client_loaded: false,
            client_load_timeout_ticks: CLIENT_LOAD_TIMEOUT_TICKS,
            waiting_for_respawn: false,
            received_position_this_tick: false,
            received_movement_this_tick: false,
            first_good_pos: pos,
            above_ground_ticks: 0,
            client_is_floating: false,
            floating_checked_this_tick: false,
            container_state_id: 1,
            container_resync_needed: false,
            item_cooldowns: ItemCooldowns::new(),
        }
    }

    pub fn held_item(&self) -> Option<&RuntimeItemStack> {
        let idx = usize::from(self.selected_slot.min(8));
        self.slots[idx].as_ref()
    }

    pub fn held_item_id(&self) -> Option<VanillaItemId> {
        self.held_item().map(|s| s.item)
    }

    /// Provide the host's breathing and regeneration decisions for
    /// the next tick. Runtime game rules still take precedence.
    pub fn prepare_survival_tick(&mut self, air: AirChange, regenerate: bool) {
        self.survival_input = Some((air, regenerate));
    }

    // A duration refresh preserves spent hearts. A newly granted or
    // stronger effect contributes only the increase in capacity.
    fn apply_timed_effect(&mut self, effect: ActiveEffect) {
        if effect.id != EffectId::ABSORPTION {
            self.effects.apply(effect);
            return;
        }
        let previous = self.effects.absorption_amount();
        self.effects.apply(effect);
        let cap = self.effects.absorption_amount();
        self.absorption = self.absorption.min(previous) + (cap - previous).max(0.);
    }

    // All callers must finish armor/Resistance calculations before spending
    // absorption. Return the actual health loss, including the lethal cap.
    fn spend_health(&mut self, damage: f32) -> f32 {
        let absorbed = self.absorption.min(damage.max(0.));
        self.absorption -= absorbed;
        let before = self.health;
        self.health = (before - (damage - absorbed).max(0.)).max(0.);
        before - self.health
    }

    // Retain the fraction of the bar when buying levels. Only whole points
    // are representable and rounding must not award the next level.
    fn set_level_preserving_progress(&mut self, level: u32) {
        let width = combat_effects::xp_for_next_level(level);
        let points = (self.xp_progress.clamp(0., 1.) * width as f32).round() as u32;
        self.xp_total = total_xp_for_level(level).saturating_add(points.min(width - 1));
        (self.xp_level, self.xp_progress) = combat_effects::level_from_total_xp(self.xp_total);
    }

    fn pay_levels(&mut self, cost: u32) {
        self.set_level_preserving_progress(self.xp_level.saturating_sub(cost));
    }

    pub fn add_xp(&mut self, amount: u32) {
        self.xp_total = self.xp_total.saturating_add(amount);
        let (level, prog) = combat_effects::level_from_total_xp(self.xp_total);
        self.xp_level = level;
        self.xp_progress = prog;
    }

    pub fn give_stack(&mut self, mut stack: RuntimeItemStack) -> Option<RuntimeItemStack> {
        if !stack.item.is_valid() || stack.count == 0 {
            return None;
        }
        let max_stack = stack.max_stack_size();
        for slot in &mut self.slots[0..36] {
            if let Some(existing) = slot
                && existing.can_stack_with(&stack)
                && existing.count < max_stack
            {
                let add = stack.count.min(max_stack - existing.count);
                existing.count += add;
                stack.count -= add;
                if stack.count == 0 {
                    return None;
                }
            }
        }
        for slot in &mut self.slots[0..36] {
            if slot.is_none() {
                let put = stack.count.min(max_stack);
                let mut placed = stack.clone();
                placed.count = put;
                *slot = Some(placed);
                stack.count -= put;
                if stack.count == 0 {
                    return None;
                }
            }
        }
        Some(stack)
    }

    pub fn give_item(&mut self, item: VanillaItemId, count: u8) -> u8 {
        if !item.is_valid() || count == 0 {
            return count;
        }
        self.give_stack(RuntimeItemStack::new(item, count))
            .map_or(0, |rem| rem.count)
    }

    pub fn consume_item(&mut self, item: VanillaItemId, mut count: u8) -> bool {
        if count == 0 {
            return true;
        }
        let available: u32 = self.slots[0..36]
            .iter()
            .flatten()
            .filter(|s| s.item == item)
            .map(|s| u32::from(s.count))
            .sum();
        if available < u32::from(count) {
            return false;
        }
        for slot in &mut self.slots[0..36] {
            if let Some(existing) = slot
                && existing.item == item
            {
                let take = count.min(existing.count);
                existing.count -= take;
                count -= take;
                if existing.count == 0 {
                    *slot = None;
                }
                if count == 0 {
                    return true;
                }
            }
        }
        count == 0
    }

    pub fn game_mode_id(&self) -> u8 {
        if self.spectator {
            3
        } else if self.creative {
            1
        } else if self.adventure {
            2
        } else {
            0
        }
    }

    pub fn to_stored_v3(&self) -> StoredPlayerV3 {
        let effects = self
            .effects
            .as_slice()
            .iter()
            .map(|eff| StoredEffectV3 {
                effect_id: eff.id.0,
                amplifier: eff.amplifier,
                duration_ticks: eff.duration,
                ambient: eff.ambient,
                show_particles: eff.show_particles,
                show_icon: eff.show_icon,
            })
            .collect();
        StoredPlayerV3 {
            gameplay: Some(StoredPlayerGameplay {
                mode: self.game_mode_id(),
                absorption: self.absorption.min(self.effects.absorption_amount()),
            }),
            player_uuid: self.uuid,
            dimension_key: self.dimension.as_str().to_string(),
            position: self.position,
            velocity: self.velocity,
            rotation: [self.yaw, self.pitch],
            motion: None,
            health: self.health,
            food: i32::from(self.food),
            saturation: self.saturation,
            exhaustion: self.exhaustion,
            air_ticks: self.air_ticks,
            xp_level: self.xp_level,
            xp_progress: self.xp_progress,
            xp_total: self.xp_total,
            selected_slot: self.selected_slot,
            respawn: self
                .respawn
                .map(|(dim, pos, forced)| (dim.as_str().to_string(), pos, forced)),
            effects,
            inventory_max_count: 64,
            slots: std::array::from_fn(|i| {
                self.slots[i].as_ref().map(RuntimeItemStack::to_stored_v3)
            }),
            ender_chest: std::array::from_fn(|i| {
                self.ender_chest[i]
                    .as_ref()
                    .map(RuntimeItemStack::to_stored_v3)
            }),
            cursor: self.cursor.as_ref().map(RuntimeItemStack::to_stored_v3),
            ledger: self.ledger,
        }
    }

    pub fn from_stored_v3(stored: &StoredPlayerV3, username: String, entity_id: i32) -> Self {
        let dimension =
            DimensionId::from_key(&stored.dimension_key).unwrap_or(DimensionId::Overworld);
        let mut effects = EffectSet::new();
        for eff in &stored.effects {
            let eid = EffectId(eff.effect_id);
            if eid.is_valid() {
                effects.apply(ActiveEffect {
                    id: eid,
                    amplifier: eff.amplifier,
                    duration: eff.duration_ticks,
                    ambient: eff.ambient,
                    show_particles: eff.show_particles,
                    show_icon: eff.show_icon,
                });
            }
        }
        // Legacy records carried only the effect. Preserve that historical
        // default exactly once. An explicit zero is never a missing value.
        let cap = effects.absorption_amount();
        let mode = stored.gameplay.map_or(0, |g| g.mode);
        let absorption = stored.gameplay.map_or(cap, |g| g.absorption.clamp(0., cap));
        Self {
            uuid: stored.player_uuid,
            username,
            entity_id,
            dimension,
            position: stored.position,
            velocity: stored.velocity,
            yaw: stored.rotation[0],
            pitch: stored.rotation[1],
            on_ground: true,
            crouching: stored.motion.as_ref().is_some_and(|m| m.crouching),
            sprinting: false,
            health: stored.health,
            max_health: 20.0,
            food: u8::try_from(stored.food.clamp(0, 20)).unwrap_or(20),
            saturation: stored.saturation,
            exhaustion: stored.exhaustion,
            air_ticks: stored.air_ticks,
            survival_input: None,
            last_survival_damage: None,
            xp_level: stored.xp_level,
            xp_progress: stored.xp_progress,
            xp_total: stored.xp_total,
            selected_slot: stored.selected_slot.min(8),
            respawn: stored
                .respawn
                .as_ref()
                .and_then(|(d, p, f)| DimensionId::from_key(d).map(|dim| (dim, *p, *f))),
            effects: effects.clone(),
            slots: std::array::from_fn(|i| {
                stored.slots[i]
                    .as_ref()
                    .map(RuntimeItemStack::from_stored_v3)
            }),
            ender_chest: std::array::from_fn(|i| {
                stored.ender_chest[i]
                    .as_ref()
                    .map(RuntimeItemStack::from_stored_v3)
            }),
            cursor: stored.cursor.as_ref().map(RuntimeItemStack::from_stored_v3),
            portal_tracker: PlayerPortalTracker::default(),
            open_container: None,
            next_window_id: 1,
            ledger: stored.ledger,
            last_attack_tick: None,
            fall_distance: 0.0,
            shield_blocking: false,
            riptide_ticks: 0,
            riptide_stack: None,
            shield_disable_ticks: 0,
            shield_use_ticks: 0,
            main_hand_right: true,
            skin_customisation: 0,
            absorption,
            score: 0,
            shoulder_left: None,
            shoulder_right: None,
            creative: mode == 1,
            spectator: mode == 3,
            adventure: mode == 2,
            allow_flight: matches!(mode, 1 | 3),
            fall_flying: false,
            sleeping: false,
            sleep_pos: None,
            pose: EntityPose::Standing,
            eye_height: 1.62,
            freeze_ticks: 0,
            fire_ticks: 0,
            invulnerable_ticks: 0,
            regen_timer: 0,
            starve_timer: 0,
            drown_timer: 0,
            has_client_loaded: false,
            client_load_timeout_ticks: CLIENT_LOAD_TIMEOUT_TICKS,
            waiting_for_respawn: false,
            received_position_this_tick: false,
            received_movement_this_tick: false,
            first_good_pos: stored.position,
            above_ground_ticks: 0,
            client_is_floating: false,
            floating_checked_this_tick: false,
            container_state_id: 1,
            container_resync_needed: false,
            item_cooldowns: ItemCooldowns::new(),
        }
    }
}

/// Rich runtime events emitted for Play packet broadcasting in `multiplayer_host` / `multiplayer_server`.
#[derive(Debug, Clone, PartialEq)]
pub enum RuntimeEvent {
    CommandMinecartActivated {
        dimension: DimensionId,
        entity_id: i32,
        rail: BlockPos,
    },
    PearlTeleport {
        player_uuid: [u8; 16],
        pos: [f64; 3],
    },
    BlockChanged {
        dimension: DimensionId,
        pos: BlockPos,
        new_state: VanillaBlockState,
        affected_light_chunks: Vec<ChunkPos>,
    },
    BlockEntityChanged {
        dimension: DimensionId,
        pos: BlockPos,
        be_type: u16,
        nbt_payload: Vec<u8>,
    },
    BlockEvent {
        dimension: DimensionId,
        pos: BlockPos,
        event_id: u8,
        param: u8,
    },
    Explosion {
        dimension: DimensionId,
        pos: [f64; 3],
        power: f32,
        broken_blocks: Vec<BlockPos>,
    },
    Sound {
        dimension: DimensionId,
        pos: [f64; 3],
        sound_id: u16,
        volume: f32,
        pitch: f32,
    },
    LevelEvent {
        dimension: DimensionId,
        pos: BlockPos,
        event_id: u32,
        data: i32,
    },
    WeatherChanged {
        raining: bool,
        thundering: bool,
        rain_level: f32,
        thunder_level: f32,
    },
    EntitySpawned {
        dimension: DimensionId,
        entity_id: i32,
    },
    EntityRemoved {
        dimension: DimensionId,
        entity_id: i32,
    },
    EntityEvent {
        dimension: DimensionId,
        entity_id: i32,
        status: u8,
    },
    PassengersChanged {
        dimension: DimensionId,
        vehicle_id: i32,
        passengers: Vec<i32>,
    },
    ItemPickedUp {
        dimension: DimensionId,
        player_uuid: [u8; 16],
        item_entity_id: i32,
        collector_entity_id: i32,
        count: u8,
    },
    PlayerDimensionChanged {
        player_uuid: [u8; 16],
        from: DimensionId,
        to: DimensionId,
        pos: [f64; 3],
        yaw: f32,
        pitch: f32,
    },
    PlayerVitalsChanged {
        player_uuid: [u8; 16],
    },
    PlayerExperienceChanged {
        player_uuid: [u8; 16],
    },
    PlayerEffectsChanged {
        player_uuid: [u8; 16],
    },
    DefaultSpawnChanged {
        dimension: DimensionId,
        pos: BlockPos,
    },
    DragonBossBarUpdated,
    EntityMetadataUpdated {
        dimension: DimensionId,
        entity_id: i32,
        encoded_metadata: Vec<u8>,
    },
    PlayerImpulse {
        player_uuid: [u8; 16],
        velocity: [f64; 3],
    },
    PlayerInventoryChanged {
        player_uuid: [u8; 16],
    },
    ContainerOpened {
        player_uuid: [u8; 16],
        container_id: u8,
        kind: RuntimeContainerKind,
        pos: Option<BlockPos>,
    },
    MerchantOpened {
        player_uuid: [u8; 16],
        container_id: u8,
        villager_entity_id: i32,
        offers: Vec<VillagerOffer>,
        villager_level: u8,
        villager_xp: i32,
        show_progress: bool,
        can_restock: bool,
    },
    ContainerClosed {
        player_uuid: [u8; 16],
        container_id: u8,
    },
}

/// Complete entity spawn snapshot for translating `EntitySpawned` into MC 26.3 `AddEntity` + `SetEntityData`.
#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeEntitySnapshot {
    pub entity_id: i32,
    pub uuid: [u8; 16],
    pub type_id: EntityTypeId,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
    pub data_value: i32,
    pub encoded_metadata: Vec<u8>,
}

/// Result of opening a block or entity container via [`WorldRuntime`].
#[derive(Debug, Clone, PartialEq)]
pub struct OpenedContainerInfo {
    pub container_id: u8,
    pub menu_type: i32,
    pub title: String,
    pub kind: RuntimeContainerKind,
    pub slots: Vec<Option<RuntimeItemStack>>,
    pub container_data: Vec<(i16, i16)>,
}

/// Authoritative outcome of a container click, button click, rename, or trade selection.
#[derive(Debug, Clone, PartialEq)]
pub struct ContainerClickResult {
    pub accepted: bool,
    pub container_id: u8,
    pub viewer_uuids: Vec<[u8; 16]>,
    pub changed_menu_slots: Vec<(usize, Option<RuntimeItemStack>)>,
    pub cursor: Option<RuntimeItemStack>,
    pub container_data: Vec<(i16, i16)>,
    pub xp_changed: bool,
    pub merchant_offers_changed: bool,
    pub state_id: i32,
    pub needs_resync: bool,
}

/// Authoritative respawn state returned by [`WorldRuntime::respawn_player`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerRespawnInfo {
    pub dimension: DimensionId,
    pub position: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub food: u8,
    pub saturation: f32,
}

#[derive(Debug, Clone)]
struct PlayerMenuSession {
    container_id: u8,
    return_space: Option<(DimensionId, usize)>,
    /// Transient crafting grid (`0..=3` for 2x2 inventory, `0..=8` for 3x3 crafting table).
    craft_slots: [Option<RuntimeItemStack>; 9],
    /// Transient workbench inputs (`Anvil`/`Enchanting`/`Stonecutter`/`Smithing`/`Grindstone`/`Merchant`).
    temp_slots: [Option<RuntimeItemStack>; 4],
    selected_recipe: Option<usize>,
    selected_trade: Option<usize>,
    rename_text: Option<String>,
    bookshelf_count: u8,
    enchant_seed: i32,
    quick_craft_mode: Option<u8>,
    quick_craft_slots: Vec<usize>,
    bundle_selected: BTreeMap<usize, i32>,
    open_player_pos: Option<[f64; 3]>,
    open_within_range: bool,
}

impl PlayerMenuSession {
    /// Inputs owned by this player. Shared storage and output previews
    /// already have an owner or do not exist until the craft completes.
    fn owned_inputs(&self, kind: Option<&RuntimeContainerKind>) -> &[Option<RuntimeItemStack>] {
        match kind {
            None | Some(RuntimeContainerKind::Inventory) => &self.craft_slots[..4],
            Some(RuntimeContainerKind::CraftingTable) => &self.craft_slots,
            Some(
                RuntimeContainerKind::EnchantingTable
                | RuntimeContainerKind::Anvil
                | RuntimeContainerKind::Grindstone
                | RuntimeContainerKind::Merchant { .. },
            ) => &self.temp_slots[..2],
            Some(RuntimeContainerKind::Stonecutter | RuntimeContainerKind::Beacon) => {
                &self.temp_slots[..1]
            }
            Some(RuntimeContainerKind::SmithingTable) => &self.temp_slots[..3],
            Some(_) => &[],
        }
    }

    fn anvil_result(&self, creative: bool) -> Result<AnvilOutcome, AnvilError> {
        self.temp_slots[0]
            .as_ref()
            .ok_or(AnvilError::InvalidInput)?
            .anvil_result(
                self.temp_slots[1].as_ref(),
                self.rename_text.as_deref(),
                creative,
            )
    }

    fn new(container_id: u8, enchant_seed: i32) -> Self {
        Self {
            container_id,
            return_space: None,
            craft_slots: std::array::from_fn(|_| None),
            temp_slots: std::array::from_fn(|_| None),
            selected_recipe: None,
            selected_trade: None,
            rename_text: None,
            bookshelf_count: 0,
            enchant_seed,
            quick_craft_mode: None,
            quick_craft_slots: Vec::new(),
            bundle_selected: BTreeMap::new(),
            open_player_pos: None,
            open_within_range: false,
        }
    }
}

/// Summary statistics from one [`WorldRuntime::step_tick`] call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TickStepReport {
    pub world_tick: u64,
    pub day_time: u64,
    pub fluid_ticks: usize,
    pub scheduled_ticks: usize,
    pub redstone_ticks: usize,
    pub falling_blocks_ticked: usize,
    pub explosions_triggered: usize,
    pub mobs_ticked: usize,
    pub events_emitted: usize,
}

/// Per-dimension simulation state managed inside [`WorldRuntime`].
pub struct DimensionRuntime {
    pub dimension: DimensionId,
    pub adapter: Option<VanillaStreamingAdapter>,
    pub center: ChunkPos,
    pub fluid_queue: FluidTickQueue,
    pub scheduled_ticks: ScheduledTickQueue,
    tick_rng: TickRng,
    pub falling_blocks: FallingBlockManager,
    pub redstone: RedstoneEngine,
    pub block_deltas: BTreeMap<BlockPos, VanillaBlockState>,
    pub block_entities: BTreeMap<BlockPos, BlockEntityRecord>,
    pub furnaces: BTreeMap<BlockPos, RuntimeFurnaceState>,
    bottle_stacks: BTreeMap<(BlockPos, usize), RuntimeItemStack>,
    pub brewing_stands: BTreeMap<BlockPos, BrewingStandState>,
    pub chest_slots: BTreeMap<BlockPos, [Option<RuntimeItemStack>; 27]>,
    pub small_containers: BTreeMap<BlockPos, Vec<Option<RuntimeItemStack>>>,
    pub dropped_stacks: BTreeMap<i32, RuntimeItemStack>,
    cart_stacks: BTreeMap<i32, Vec<Option<RuntimeItemStack>>>,
    pub end_gateways: BTreeMap<BlockPos, EndGatewayState>,
    pub entities: EntityShardManager,
    pub crafter_disabled_slots: BTreeMap<BlockPos, u16>,
    pub beacons: BTreeMap<BlockPos, RuntimeBeaconState>,
    beacon_selections: BTreeMap<BlockPos, BeaconSelection>,
    scheduled_ticks_shadow: BTreeMap<(BlockPos, TickKind, u64), StoredScheduledTickV3>,
    redstone_torch_toggles_shadow: Vec<StoredTorchToggleV3>,
    next_scheduled_seq: u64,
}

impl DimensionRuntime {
    fn set_cart_stacks(&mut self, id: i32, slots: Vec<Option<RuntimeItemStack>>) {
        // Refresh the simulation's slot mask on both menu writes and save restoration.
        let protected = std::array::from_fn(|i| {
            slots
                .get(i)
                .and_then(Option::as_ref)
                .is_some_and(|s| s.damage != 0 || !s.components_nbt.is_empty())
        });
        self.entities.set_hopper_protected_slots(id, protected);
        self.cart_stacks.insert(id, slots);
    }

    fn new(dimension: DimensionId, center: ChunkPos, seed: u64) -> Self {
        Self {
            dimension,
            adapter: None,
            center,
            fluid_queue: FluidTickQueue::new(),
            scheduled_ticks: ScheduledTickQueue::new(),
            tick_rng: TickRng::new(seed),
            falling_blocks: FallingBlockManager::new(),
            redstone: {
                let mut engine = RedstoneEngine::new();
                engine.set_defer_block_events(true);
                engine
            },
            block_deltas: BTreeMap::new(),
            block_entities: BTreeMap::new(),
            furnaces: BTreeMap::new(),
            bottle_stacks: BTreeMap::new(),
            brewing_stands: BTreeMap::new(),
            chest_slots: BTreeMap::new(),
            small_containers: BTreeMap::new(),
            dropped_stacks: BTreeMap::new(),
            cart_stacks: BTreeMap::new(),
            end_gateways: BTreeMap::new(),
            entities: EntityShardManager::new(),
            crafter_disabled_slots: BTreeMap::new(),
            beacons: BTreeMap::new(),
            beacon_selections: BTreeMap::new(),
            scheduled_ticks_shadow: BTreeMap::new(),
            redstone_torch_toggles_shadow: Vec::new(),
            next_scheduled_seq: 0,
        }
    }
}

fn placement_can_replace(state: VanillaBlockState) -> bool {
    blocks::is_air(state)
        || blocks::is_replaceable(state)
        || matches!(block_name(state), Some("water" | "lava"))
}

fn source_water(state: VanillaBlockState) -> bool {
    matches!(fluid_at(state), Some((FluidId::WATER, 8, false)))
}

/// Pending rewards keep the same identity and components as active loot,
/// but become visible to clients only when a simulation slot is available.
enum Reward {
    Item(VanillaItemId, u8),
    Xp(u32),
}

fn spawn_reward(
    entities: &mut EntityShardManager,
    events: &mut Vec<RuntimeEvent>,
    dimension: DimensionId,
    pos: [f64; 3],
    reward: Reward,
) -> Result<i32, WorldError> {
    let kind = match reward {
        Reward::Item(_, _) => EntityTypeId::ITEM,
        Reward::Xp(_) => EntityTypeId::EXPERIENCE_ORB,
    };
    let id = entities
        .spawn_loot(kind, dimension, pos)
        .map_err(|_| WorldError::Capacity)?;
    let entity = entities
        .initializing_entity(id)
        .ok_or(WorldError::Unavailable)?;
    match (&mut entity.kind, reward) {
        (EntityKindState::Item(state), Reward::Item(item, count)) => {
            state.item = item;
            state.count = count;
            state.pickup_delay = 10;
            entity.data.set(
                data_idx::ITEM_STACK,
                EntityDataValue::ItemStack {
                    item: Some(item),
                    count,
                },
            );
            entity.data.clear_dirty();
        }
        (EntityKindState::XpOrb(orb), Reward::Xp(value)) => orb.value = value,
        _ => return Err(WorldError::Unavailable),
    }
    if entities.get(id).is_some() {
        events.push(RuntimeEvent::EntitySpawned {
            dimension,
            entity_id: id,
        });
    }
    Ok(id)
}

/// Local `EntityWorldAccess` collector that records side effects and spawns entities in a shard.
struct RuntimeEntityEvents<'a> {
    dimension: DimensionId,
    entities: &'a mut EntityShardManager,
    events: &'a mut Vec<RuntimeEvent>,
    pending_explosions: &'a mut Vec<(DimensionId, [f64; 3], f32, bool, bool)>,
    pending_falling: &'a mut Vec<(BlockPos, VanillaBlockState)>,
    explosions_this_tick: &'a mut usize,
}

impl EntityWorldAccess for RuntimeEntityEvents<'_> {
    fn shear_at(&mut self, pos: BlockPos, seed: u64) -> bool {
        let Some(tool) = items::item_from_name("shears") else {
            return false;
        };
        let Some(mut sheep) = self
            .entities
            .entities()
            .iter()
            .find(|e| {
                !e.removed
                    && e.type_id == EntityTypeId::SHEEP
                    && matches!(&e.kind,EntityKindState::Mob(b) if !b.sheared && !b.is_baby)
                    && e.pos[0].floor() as i32 == pos.x
                    && e.pos[1].floor() as i32 == pos.y
                    && e.pos[2].floor() as i32 == pos.z
            })
            .cloned()
        else {
            return false;
        };
        if !shear_sheep(&mut sheep, tool, self, seed) {
            return false;
        }
        if let Some(ent) = self.entities.get_mut(sheep.id) {
            *ent = sheep;
        }
        true
    }
    fn spawn_dispensed_entity(&mut self, pos: [f64; 3], name: &str) -> bool {
        let Some(kind) = ironleaf_sim::entities::entity_from_name(name) else {
            return false;
        };
        let Ok(id) = self.entities.spawn_entity(kind, self.dimension, pos) else {
            return false;
        };
        self.events.push(RuntimeEvent::EntitySpawned {
            dimension: self.dimension,
            entity_id: id,
        });
        true
    }

    fn spawn_item(
        &mut self,
        pos: [f64; 3],
        item: VanillaItemId,
        count: u8,
    ) -> Result<u64, WorldError> {
        if count == 0 || !item.is_valid() {
            return Ok(0);
        }
        let eid = spawn_reward(
            self.entities,
            self.events,
            self.dimension,
            pos,
            Reward::Item(item, count),
        )?;
        Ok(u64::try_from(eid).unwrap_or(0))
    }

    fn spawn_xp_orb(&mut self, pos: [f64; 3], amount: u32) -> Result<u64, WorldError> {
        let eid = spawn_reward(
            self.entities,
            self.events,
            self.dimension,
            pos,
            Reward::Xp(amount),
        )?;
        Ok(u64::try_from(eid).unwrap_or(0))
    }

    fn spawn_falling_block(
        &mut self,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<u64, WorldError> {
        if self.entities.falling_block_count() >= MAX_FALLING_BLOCKS_PER_SHARD {
            return Err(WorldError::Capacity);
        }
        self.pending_falling.push((pos, state));
        Ok(0)
    }

    fn trigger_explosion(
        &mut self,
        pos: [f64; 3],
        power: f32,
        fire: bool,
        break_blocks: bool,
    ) -> Result<(), WorldError> {
        let _ = self.explosions_this_tick;
        self.pending_explosions
            .push((self.dimension, pos, power, fire, break_blocks));
        Ok(())
    }

    fn emit_block_event(&mut self, pos: BlockPos, event_id: u8, param: u8) {
        self.events.push(RuntimeEvent::BlockEvent {
            dimension: self.dimension,
            pos,
            event_id,
            param,
        });
    }

    fn emit_sound(&mut self, pos: [f64; 3], sound_id: u16, volume: f32, pitch: f32) {
        self.events.push(RuntimeEvent::Sound {
            dimension: self.dimension,
            pos,
            sound_id,
            volume,
            pitch,
        });
    }

    fn emit_level_event(&mut self, pos: BlockPos, event_id: u32, data: i32) {
        self.events.push(RuntimeEvent::LevelEvent {
            dimension: self.dimension,
            pos,
            event_id,
            data,
        });
    }
}

/// Lightweight read-only environment lookup snapshot used during random & precipitation ticks
/// so `DimWorldBridge` can hold `&mut DimensionState` without alias conflicts.
struct EnvSnapshot {
    light: BTreeMap<ChunkPos, Arc<ChunkLightData>>,
    biomes: BTreeMap<ChunkPos, Arc<VanillaBiomeGrid>>,
    fallback_biome: BiomeId,
}

impl EnvSnapshot {
    fn for_chunk(dim_state: &DimensionState, chunk: ChunkPos, geom: DimensionGeometry) -> Self {
        let mut light = BTreeMap::new();
        let mut biomes = BTreeMap::new();
        for dz in -1..=1_i32 {
            for dx in -1..=1_i32 {
                let cpos = ChunkPos {
                    x: chunk.x + dx,
                    z: chunk.z + dz,
                };
                if let Some(cl) = dim_state.light_snapshot(cpos) {
                    light.insert(cpos, cl);
                }
                if let Some(bg) = dim_state.biome_snapshot(cpos) {
                    biomes.insert(cpos, bg);
                }
            }
        }
        let sample_y = 64.clamp(geom.min_y, geom.max_y() - 1);
        let fallback_biome = dim_state
            .biome_at(BlockPos {
                x: chunk.x * 16 + 8,
                y: sample_y,
                z: chunk.z * 16 + 8,
            })
            .unwrap_or(BiomeId(0));
        Self {
            light,
            biomes,
            fallback_biome,
        }
    }
}

impl BiomeLookup for EnvSnapshot {
    fn biome_at(&self, pos: BlockPos) -> Option<BiomeId> {
        let cpos = ChunkPos {
            x: pos.x.div_euclid(16),
            z: pos.z.div_euclid(16),
        };
        if let Some(bg) = self.biomes.get(&cpos) {
            return Some(bg.biome_at_local(pos.x.rem_euclid(16), pos.y, pos.z.rem_euclid(16)));
        }
        Some(self.fallback_biome)
    }
}

impl LightLookup for EnvSnapshot {
    fn sky_light(&self, pos: BlockPos) -> u8 {
        let cpos = ChunkPos {
            x: pos.x.div_euclid(16),
            z: pos.z.div_euclid(16),
        };
        self.light.get(&cpos).map_or(15, |cl| {
            cl.sky_light(
                pos.x.rem_euclid(16) as u8,
                pos.y,
                pos.z.rem_euclid(16) as u8,
            )
        })
    }

    fn block_light(&self, pos: BlockPos) -> u8 {
        let cpos = ChunkPos {
            x: pos.x.div_euclid(16),
            z: pos.z.div_euclid(16),
        };
        self.light.get(&cpos).map_or(0, |cl| {
            cl.block_light(
                pos.x.rem_euclid(16) as u8,
                pos.y,
                pos.z.rem_euclid(16) as u8,
            )
        })
    }
}

/// Writable [`WorldAccess`] bridge over [`DimensionState`] + optional [`VanillaStreamingAdapter`]
/// + canonical `block_deltas` & `block_entities`.
struct DimWorldBridge<'a> {
    dimension: DimensionId,
    dim_state: &'a mut DimensionState,
    // Physics and sky checks usually read a whole run in one column.
    read_column: std::cell::RefCell<Option<ironleaf_world::ReadColumn>>,
    adapter: Option<&'a mut VanillaStreamingAdapter>,
    edit_budget: &'a mut EditBudget,
    block_deltas: &'a mut BTreeMap<BlockPos, VanillaBlockState>,
    block_entities: &'a mut BTreeMap<BlockPos, BlockEntityRecord>,
    edited_positions: Vec<(BlockPos, VanillaBlockState)>,
    edited_block_entities: Vec<BlockEntityRecord>,
    block_drops_enabled: bool,
    fire_spread_enabled: bool,
    queued_block_ticks: Vec<(BlockPos, u32, i8)>,
    queued_fluid_ticks: Vec<(BlockPos, u32, i8)>,
    world_tick: u64,
    day_time: u64,
    sky_darkness: u8,
    is_raining: bool,
    is_thundering: bool,
}

impl<'a> DimWorldBridge<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        dimension: DimensionId,
        dim_state: &'a mut DimensionState,
        adapter: Option<&'a mut VanillaStreamingAdapter>,
        edit_budget: &'a mut EditBudget,
        block_deltas: &'a mut BTreeMap<BlockPos, VanillaBlockState>,
        block_entities: &'a mut BTreeMap<BlockPos, BlockEntityRecord>,
        world_tick: u64,
        day_time: u64,
        sky_darkness: u8,
        rules: &GameRuleMap,
    ) -> Self {
        Self {
            dimension,
            dim_state,
            read_column: std::cell::RefCell::new(None),
            adapter,
            edit_budget,
            block_deltas,
            block_entities,
            edited_positions: Vec::new(),
            edited_block_entities: Vec::new(),
            block_drops_enabled: rules.rule_bool("block_drops"),
            fire_spread_enabled: rules.rule_i32("fire_spread_radius_around_player") != 0,
            queued_block_ticks: Vec::new(),
            queued_fluid_ticks: Vec::new(),
            world_tick,
            day_time,
            sky_darkness,
            is_raining: false,
            is_thundering: false,
        }
    }

    fn with_weather(mut self, is_raining: bool, is_thundering: bool) -> Self {
        self.is_raining = is_raining;
        self.is_thundering = is_thundering;
        self
    }

    fn flush_to_adapter_and_relight(mut self, events: &mut Vec<RuntimeEvent>) -> Vec<ChunkPos> {
        let mut chunks_to_relight = BTreeSet::new();
        if !self.edited_positions.is_empty() {
            if let Some(adapter) = self.adapter.as_mut() {
                let _ =
                    adapter.apply_streaming_deltas(&self.edited_positions, self.world_tick.max(1));
            }
            for (pos, new_state) in self.edited_positions.drain(..) {
                let chunk = ChunkPos {
                    x: pos.x.div_euclid(16),
                    z: pos.z.div_euclid(16),
                };
                chunks_to_relight.insert(chunk);
                let affected = affected_light_chunks_for_edit(pos);
                for &c in &affected {
                    if self.dim_state.light_data(c).is_some() {
                        chunks_to_relight.insert(c);
                    }
                }
                events.push(RuntimeEvent::BlockChanged {
                    dimension: self.dimension,
                    pos,
                    new_state,
                    affected_light_chunks: affected,
                });
            }
            for &c in &chunks_to_relight {
                self.dim_state.recompute_light_with_neighbors(c);
                if let Some(adapter) = self.adapter.as_mut() {
                    adapter.invalidate_outer_chunk_cache(c);
                }
            }
        }
        for rec in self.edited_block_entities.drain(..) {
            if let Some(adapter) = self.adapter.as_mut() {
                adapter.invalidate_outer_chunk_cache(ChunkPos {
                    x: rec.pos.x.div_euclid(16),
                    z: rec.pos.z.div_euclid(16),
                });
            }
            events.push(RuntimeEvent::BlockEntityChanged {
                dimension: self.dimension,
                pos: rec.pos,
                be_type: rec.be_type.0,
                nbt_payload: rec.nbt_payload,
            });
        }
        chunks_to_relight.into_iter().collect()
    }
}

impl WorldAccess for DimWorldBridge<'_> {
    fn local_light(&self) -> Option<&dyn LightLookup> {
        Some(&*self.dim_state)
    }

    fn is_spawnable_chunk(&self, pos: BlockPos) -> bool {
        self.dim_state.is_mob_ticking(pos)
            && self
                .dim_state
                .light_data(ironleaf_world::chunk_position(pos))
                .is_some()
    }

    fn is_mob_ticking(&self, pos: BlockPos) -> bool {
        self.dim_state.is_mob_ticking(pos)
    }

    fn is_position_loaded(&self, pos: BlockPos) -> bool {
        self.geometry().contains_y(pos.y)
            && self.dim_state.store().is_loaded(ChunkPos {
                x: pos.x.div_euclid(16),
                z: pos.z.div_euclid(16),
            })
    }

    fn dimension(&self) -> DimensionId {
        self.dimension
    }

    fn geometry(&self) -> DimensionGeometry {
        self.dim_state.geometry()
    }

    fn get_block(&self, pos: BlockPos) -> Result<VanillaBlockState, WorldError> {
        let geom = self.geometry();
        if !geom.contains_y(pos.y) {
            return Err(WorldError::Unavailable);
        }
        let mut cached = self.read_column.borrow_mut();
        if let Some(raw) = cached.as_ref().and_then(|column| column.block(pos)) {
            return Ok(VanillaBlockState(raw.0));
        }
        let chunk = ironleaf_world::chunk_position(pos);
        *cached = self.dim_state.store().read_column(chunk);
        if let Some(raw) = cached.as_ref().and_then(|column| column.block(pos)) {
            return Ok(VanillaBlockState(raw.0));
        }
        if let Some(&delta) = self.block_deltas.get(&pos) {
            return Ok(delta);
        }
        Err(WorldError::Unavailable)
    }

    fn set_block(
        &mut self,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<VanillaBlockState, WorldError> {
        let geom = self.geometry();
        if !geom.contains_y(pos.y) {
            return Err(WorldError::Unavailable);
        }
        let chunk = ChunkPos {
            x: pos.x.div_euclid(16),
            z: pos.z.div_euclid(16),
        };
        let new = !self.block_deltas.contains_key(&pos);
        let new_entity =
            vanilla_block_entity_type(state).is_some() && !self.block_entities.contains_key(&pos);
        self.edit_budget.check(
            self.block_deltas.len(),
            usize::from(new),
            self.block_entities.len(),
            usize::from(new_entity),
            0,
        )?;
        // A load may evict a different column. Release even on a failed
        // write and before replaying edits or triggering copy-on-write.
        *self.read_column.get_mut() = None;
        if !self.dim_state.store().is_loaded(chunk) {
            self.dim_state
                .ensure_chunk(chunk)
                .map_err(|_| WorldError::Unavailable)?;
            for (&dpos, &dstate) in self.block_deltas.iter() {
                if dpos.x.div_euclid(16) == chunk.x && dpos.z.div_euclid(16) == chunk.z {
                    let _ = self.dim_state.set_block_raw(dpos, dstate);
                }
            }
        }
        let prev = VanillaBlockState(self.dim_state.store().block(pos).unwrap_or(BlockState(0)).0);
        self.dim_state.set_block_raw(pos, state)?;
        self.block_deltas.insert(pos, state);
        self.edit_budget.record(new, new_entity, 0);
        if vanilla_block_entity_type(state).is_none() {
            self.block_entities.remove(&pos);
        } else if !self.block_entities.contains_key(&pos)
            && let Some(be_type) = vanilla_block_entity_type(state)
        {
            let nbt = build_vanilla_block_entity_nbt(pos, be_type, None);
            let record = BlockEntityRecord {
                pos,
                be_type,
                nbt_payload: nbt,
            };
            self.block_entities.insert(pos, record.clone());
            if let Some(adapter) = self.adapter.as_mut() {
                let _ = adapter.editor_mut().set_block_entity(record.clone());
            }
            self.edited_block_entities.push(record);
        }
        self.edited_positions.push((pos, state));
        Ok(prev)
    }

    fn get_block_entity(&self, pos: BlockPos) -> Option<&BlockEntityRecord> {
        self.block_entities
            .get(&pos)
            .or_else(|| self.dim_state.block_entity(pos))
    }

    fn set_block_entity(&mut self, record: BlockEntityRecord) -> Result<(), WorldError> {
        let prior = self.block_entities.get(&record.pos);
        let extra = record
            .nbt_payload
            .len()
            .saturating_sub(prior.map_or(0, |be| be.nbt_payload.len()));
        self.edit_budget.check(
            self.block_deltas.len(),
            0,
            self.block_entities.len(),
            usize::from(prior.is_none()),
            extra,
        )?;
        self.edit_budget.record(false, prior.is_none(), extra);
        if let Some(adapter) = self.adapter.as_mut() {
            let _ = adapter.editor_mut().set_block_entity(record.clone());
        }
        self.block_entities.insert(record.pos, record.clone());
        self.edited_block_entities.push(record);
        Ok(())
    }

    fn remove_block_entity(&mut self, pos: BlockPos) -> Option<BlockEntityRecord> {
        if let Some(adapter) = self.adapter.as_mut() {
            adapter.editor_mut().remove_block_entity(pos);
            adapter.invalidate_outer_chunk_cache(ChunkPos {
                x: pos.x >> 4,
                z: pos.z >> 4,
            });
        }
        self.block_entities.remove(&pos)
    }

    fn schedule_block_tick(&mut self, pos: BlockPos, delay: u32, priority: i8) {
        self.queued_block_ticks.push((pos, delay, priority));
    }

    fn schedule_fluid_tick(&mut self, pos: BlockPos, delay: u32, priority: i8) {
        self.queued_fluid_ticks.push((pos, delay, priority));
    }

    fn visit_portal_pois(
        &self,
        center: BlockPos,
        radius: i32,
        visit: &mut dyn FnMut(BlockPos),
    ) -> bool {
        // Active portals are created by edits. The ordered delta map also
        // covers saved portals outside the currently loaded chunk window.
        let lo = BlockPos {
            x: center.x.saturating_sub(radius),
            y: i32::MIN,
            z: i32::MIN,
        };
        let hi = BlockPos {
            x: center.x.saturating_add(radius),
            y: i32::MAX,
            z: i32::MAX,
        };
        for (&p, &state) in self.block_deltas.range(lo..=hi) {
            if center.z.abs_diff(p.z) <= radius as u32 && block_name(state) == Some("nether_portal")
            {
                visit(p);
            }
        }
        true
    }
    fn block_drops_enabled(&self) -> bool {
        self.block_drops_enabled
    }

    fn fire_spread_enabled(&self) -> bool {
        self.fire_spread_enabled
    }
    fn world_tick(&self) -> u64 {
        self.world_tick
    }

    fn day_time(&self) -> u64 {
        self.day_time
    }

    fn is_raining(&self) -> bool {
        self.is_raining
    }

    fn is_thundering(&self) -> bool {
        self.is_thundering
    }

    fn sky_darkness(&self) -> u8 {
        self.sky_darkness
    }

    fn spawn_pos(&self) -> BlockPos {
        self.dim_state.spawn_pos()
    }
}

/// Complete Phases A–E multi-dimension gameplay runtime.
pub struct WorldRuntime {
    edit_budget: EditBudget,
    pub surveys: Vec<ironleaf_storage::region_checkpoint::StoredSurvey>,
    encounters: encounters::Encounters,
    warnings: BTreeMap<[u8; 16], (u64, u8)>,
    pub timers: ironleaf_sim::timer_queue::TimerQueue,
    pub config: WorldRuntimeConfig,
    pub dimensions: DimensionManager,
    pub overworld: DimensionRuntime,
    pub nether: DimensionRuntime,
    pub end: DimensionRuntime,
    pub weather: WeatherState,
    pub portal_forcer: PortalForcer,
    pub dragon_fight: EndDragonFight,
    pub dragon_arena_initialized: bool,
    pub world_tick: u64,
    pub day_time: u64,
    pub default_spawn_dim: DimensionId,
    pub default_spawn_pos: BlockPos,
    pub keep_inventory: bool,
    pub gamerules: GameRuleMap,
    pub difficulty: u8,
    pub difficulty_locked: bool,
    pub players: BTreeMap<[u8; 16], RuntimePlayer>,
    pub pending_events: Vec<RuntimeEvent>,
    pub pending_cooldown_notifications: Vec<CooldownNotification>,
    player_menus: BTreeMap<[u8; 16], PlayerMenuSession>,
    rng_seed: u64,
    weather_rng: TickRng,
    explosions_this_tick: usize,
    deferred_explosions: VecDeque<(DimensionId, [f64; 3], f32, bool, bool)>,
    prev_raining: bool,
    prev_thundering: bool,
    prev_rain_level: f32,
    prev_thunder_level: f32,
    prev_dragon_boss_visible: bool,
}

impl WorldRuntime {
    /// Use the two-wave wire evaluator consistently in all dimensions.
    pub fn set_experimental_wire(&mut self, enabled: bool) {
        for rt in [&mut self.overworld, &mut self.nether, &mut self.end] {
            rt.redstone.set_experimental_wire(enabled);
        }
    }

    /// Host dispatch consumes these in deadline order.
    pub fn take_due_functions(&mut self) -> VecDeque<String> {
        self.timers
            .drain_due(self.world_tick, ironleaf_sim::timer_queue::MAX_TIMERS)
            .into()
    }

    pub fn new(config: WorldRuntimeConfig) -> Result<Self, WorldRuntimeError> {
        const MIN_SAFE_CHUNKS_PER_DIMENSION: usize = 1024;
        let min_chunks = usize::try_from((config.overworld_radius * 2 + 1).pow(2)).unwrap_or(81);
        let max_chunks = config
            .max_chunks_per_dimension
            .max(min_chunks + 16)
            .max(MIN_SAFE_CHUNKS_PER_DIMENSION);
        let mut dimensions = DimensionManager::new(config.seed, max_chunks)?;
        let origin = ChunkPos { x: 0, z: 0 };

        let overworld_adapter = VanillaStreamingAdapter::from_dimension_manager(
            &mut dimensions,
            DimensionId::Overworld,
            origin,
            config.overworld_radius.max(1),
        )?;
        let mut overworld = DimensionRuntime::new(
            DimensionId::Overworld,
            origin,
            (config.seed as u64).wrapping_add(1),
        );
        overworld.adapter = Some(overworld_adapter);

        let spawn = dimensions.dimension(DimensionId::Overworld).spawn_pos();
        let nether = DimensionRuntime::new(
            DimensionId::Nether,
            origin,
            (config.seed as u64).wrapping_add(2),
        );
        let end = DimensionRuntime::new(
            DimensionId::End,
            origin,
            (config.seed as u64).wrapping_add(3),
        );
        let weather = WeatherState::new();
        let dragon_fight = EndDragonFight::new(config.seed);

        let mut clamped_config = config.clone();
        clamped_config.random_tick_speed =
            clamped_config.random_tick_speed.min(MAX_RANDOM_TICK_SPEED);
        let mut gamerules = GameRuleMap::new();
        let _ = gamerules.set(
            "random_tick_speed",
            &clamped_config.random_tick_speed.to_string(),
        );
        let difficulty = if clamped_config.difficulty_normal_or_hard {
            2
        } else {
            1
        };

        Ok(Self {
            config: clamped_config,
            edit_budget: EditBudget::default(),
            surveys: Vec::new(),
            encounters: Default::default(),
            dimensions,
            overworld,
            nether,
            end,
            weather,
            warnings: Default::default(),
            timers: Default::default(),
            portal_forcer: PortalForcer,
            dragon_fight,
            dragon_arena_initialized: false,
            world_tick: 0,
            day_time: 1_000,
            default_spawn_dim: DimensionId::Overworld,
            default_spawn_pos: spawn,
            keep_inventory: false,
            gamerules,
            difficulty,
            difficulty_locked: false,
            players: BTreeMap::new(),
            pending_events: Vec::new(),
            pending_cooldown_notifications: Vec::new(),
            player_menus: BTreeMap::new(),
            weather_rng: TickRng::new(config.seed as u64),
            rng_seed: (config.seed as u64) ^ 0x5EED_CAFE_BABE_1234,
            explosions_this_tick: 0,
            deferred_explosions: VecDeque::new(),
            prev_raining: false,
            prev_thundering: false,
            prev_rain_level: 0.0,
            prev_thunder_level: 0.0,
            prev_dragon_boss_visible: false,
        })
    }

    pub fn set_keep_inventory(&mut self, keep: bool) {
        self.keep_inventory = keep;
        let _ = self
            .gamerules
            .set("keep_inventory", if keep { "true" } else { "false" });
    }

    pub const fn keep_inventory(&self) -> bool {
        self.keep_inventory
    }

    pub const fn gamerules(&self) -> &GameRuleMap {
        &self.gamerules
    }

    pub fn gamerules_mut(&mut self) -> &mut GameRuleMap {
        &mut self.gamerules
    }

    pub fn get_gamerule(&self, name: &str) -> Option<String> {
        self.gamerules.get(name)
    }

    fn monsters_enabled(&self) -> bool {
        self.difficulty != 0 && self.rule_bool("spawn_monsters")
    }

    pub fn set_gamerule(&mut self, name: &str, value: &str) -> Result<String, String> {
        let out = self.gamerules.set(name, value)?;
        match GameRuleMap::canonical_key(name) {
            "keep_inventory" => {
                self.keep_inventory = self.gamerules.rule_bool("keep_inventory");
            }
            "random_tick_speed" => {
                self.config.random_tick_speed =
                    u32::try_from(self.gamerules.rule_i32("random_tick_speed").max(0))
                        .unwrap_or(RANDOM_TICK_SPEED)
                        .min(MAX_RANDOM_TICK_SPEED);
            }
            _ => {}
        }
        Ok(out)
    }

    pub fn all_gamerule_pairs(&self) -> Vec<(String, String)> {
        self.gamerules.all_pairs()
    }

    pub fn rule_bool(&self, name: &str) -> bool {
        self.gamerules.rule_bool(name)
    }

    pub fn rule_i32(&self, name: &str) -> i32 {
        self.gamerules.rule_i32(name)
    }

    pub fn default_spawn_location(&self) -> (DimensionId, [f64; 3]) {
        let p = self.default_spawn_pos;
        (
            self.default_spawn_dim,
            [f64::from(p.x) + 0.5, f64::from(p.y), f64::from(p.z) + 0.5],
        )
    }

    pub fn set_default_spawn(&mut self, dimension: DimensionId, pos: BlockPos) {
        self.default_spawn_dim = dimension;
        self.default_spawn_pos = pos;
        self.dimensions.dimension_mut(dimension).set_spawn_pos(pos);
        self.pending_events
            .push(RuntimeEvent::DefaultSpawnChanged { dimension, pos });
    }

    pub fn dim_runtime(&self, dim: DimensionId) -> &DimensionRuntime {
        match dim {
            DimensionId::Overworld => &self.overworld,
            DimensionId::Nether => &self.nether,
            DimensionId::End => &self.end,
        }
    }

    pub fn dim_runtime_mut(&mut self, dim: DimensionId) -> &mut DimensionRuntime {
        match dim {
            DimensionId::Overworld => &mut self.overworld,
            DimensionId::Nether => &mut self.nether,
            DimensionId::End => &mut self.end,
        }
    }

    /// Ensures the [`VanillaStreamingAdapter`] for `dim` is initialized around `center`.
    pub fn ensure_dimension_adapter(
        &mut self,
        dim: DimensionId,
        center: ChunkPos,
    ) -> Result<(), WorldRuntimeError> {
        self.ensure_terrain_adapter(dim, center)?;
        if dim == DimensionId::End {
            self.initialize_end_arena_if_needed()?;
        }
        Ok(())
    }

    fn ensure_terrain_adapter(
        &mut self,
        dim: DimensionId,
        center: ChunkPos,
    ) -> Result<(), WorldRuntimeError> {
        let radius = match dim {
            DimensionId::Overworld => self.config.overworld_radius.max(1),
            DimensionId::Nether | DimensionId::End => self.config.secondary_radius.max(1),
        };
        let needs_init = self.dim_runtime(dim).adapter.is_none();
        if needs_init {
            let mut adapter = VanillaStreamingAdapter::from_dimension_manager(
                &mut self.dimensions,
                dim,
                center,
                radius,
            )?;
            let deltas: Vec<(BlockPos, VanillaBlockState)> = self
                .dim_runtime(dim)
                .block_deltas
                .iter()
                .map(|(&p, &s)| (p, s))
                .collect();
            if !deltas.is_empty() {
                let _ = adapter.apply_streaming_deltas(&deltas, self.world_tick);
            }
            let rt = self.dim_runtime_mut(dim);
            rt.adapter = Some(adapter);
            rt.center = center;
        }
        Ok(())
    }

    fn arena_fits(&self, occupied: usize) -> bool {
        // One crystal per spike plus the dragon. Check before placing even
        // one pillar, so retries cannot leave a partial set of crystals.
        MAX_NON_PLAYER_ENTITIES_PER_SHARD.saturating_sub(occupied) > self.dragon_fight.spikes.len()
    }

    fn initialize_end_arena_if_needed(&mut self) -> Result<(), WorldRuntimeError> {
        if self.dragon_arena_initialized || !self.arena_fits(self.end.entities.non_player_count()) {
            return Ok(());
        }
        self.dimensions.generate_area(
            DimensionId::End,
            ChunkPos { x: 0, z: 0 },
            self.config.secondary_radius.max(2),
        )?;
        let sky_dark = weather_sky_darkness(&self.weather);
        let dim_state = self.dimensions.dimension_mut(DimensionId::End);
        let rt = &mut self.end;
        let mut bridge = DimWorldBridge::new(
            DimensionId::End,
            dim_state,
            rt.adapter.as_mut(),
            &mut self.edit_budget,
            &mut rt.block_deltas,
            &mut rt.block_entities,
            self.world_tick,
            self.day_time,
            sky_dark,
            &self.gamerules,
        );
        self.dragon_fight
            .initialize_arena(&mut bridge, &mut rt.entities)?;
        bridge.flush_to_adapter_and_relight(&mut self.pending_events);
        self.dragon_arena_initialized = true;
        self.pending_events.push(RuntimeEvent::DragonBossBarUpdated);
        Ok(())
    }

    fn ensure_chunk_replayed(
        &mut self,
        dim: DimensionId,
        chunk: ChunkPos,
    ) -> Result<(), WorldRuntimeError> {
        let was_loaded = self.dimensions.dimension(dim).store().is_loaded(chunk);
        self.dimensions.ensure_chunk(dim, chunk)?;
        if !was_loaded {
            self.replay_loaded_chunk(dim, chunk);
        }
        Ok(())
    }

    /// Both bootstrapping and background terrain must replay the latest
    /// live block changes before clients can receive the chunk.
    fn replay_loaded_chunk(&mut self, dim: DimensionId, chunk: ChunkPos) {
        let first_x = chunk.x.saturating_mul(16);
        let first = BlockPos {
            x: first_x,
            y: i32::MIN,
            z: i32::MIN,
        };
        let last = BlockPos {
            x: first_x.saturating_add(15),
            y: i32::MAX,
            z: i32::MAX,
        };
        let chunk_deltas: Vec<(BlockPos, VanillaBlockState)> = self
            .dim_runtime(dim)
            .block_deltas
            .range(first..=last)
            .filter(|(p, _)| p.z.div_euclid(16) == chunk.z)
            .map(|(&p, &s)| (p, s))
            .collect();
        if !chunk_deltas.is_empty() {
            let dim_state = self.dimensions.dimension_mut(dim);
            for (pos, state) in chunk_deltas {
                let _ = dim_state.set_block_raw(pos, state);
            }
            if dim_state.pending_stream_light() != Some(chunk) {
                dim_state.recompute_light_with_neighbors(chunk);
            }
        }
        let dimension = self.dimensions.dimension(dim);
        let listeners: Vec<_> = dimension
            .chunk_block_entities(chunk)
            .into_iter()
            .filter_map(|record| {
                let state = VanillaBlockState(dimension.store().block(record.pos).ok()?.0);
                Some((record.pos, state))
            })
            .collect();
        for (pos, state) in listeners {
            self.dim_runtime_mut(dim).redstone.track_sculk(pos, state);
        }

        if let Some(adapter) = self.dim_runtime_mut(dim).adapter.as_mut() {
            adapter.invalidate_outer_chunk_cache(chunk);
        }
    }

    pub fn poll_streamed_chunk(&mut self, dim: DimensionId) -> Result<bool, WorldRuntimeError> {
        if let Some(pos) = self.dimensions.dimension_mut(dim).poll_chunk()? {
            self.replay_loaded_chunk(dim, pos);
            return Ok(true);
        }
        Ok(false)
    }

    /// Nonblocking readiness check for the center and its light halo.
    /// Disjoint Overworld windows can prepare in parallel. Multiple viewers
    /// requesting the same terrain still share a single in-flight job.
    pub fn prepare_streamed_chunk(
        &mut self,
        dim: DimensionId,
        chunk: ChunkPos,
    ) -> Result<bool, WorldRuntimeError> {
        let state = self.dimensions.dimension_mut(dim);
        if !state.store().is_loaded(chunk) {
            state.request_chunk(chunk)?;
            return Ok(false);
        }
        for dz in -1..=1 {
            for dx in -1..=1 {
                let neighbor = ChunkPos {
                    x: chunk.x.checked_add(dx).ok_or(WorldError::Unavailable)?,
                    z: chunk.z.checked_add(dz).ok_or(WorldError::Unavailable)?,
                };
                if !state.store().is_loaded(neighbor) {
                    state.request_chunk(neighbor)?;
                    return Ok(false);
                }
            }
        }
        // We can schedule subsequent generation while lighting runs, but
        // staging a packet must wait for the completed neighborhood.
        Ok(state.pending_stream_light().is_none())
    }

    pub fn ensure_chunk(
        &mut self,
        dim: DimensionId,
        chunk: ChunkPos,
    ) -> Result<(), WorldRuntimeError> {
        self.ensure_chunk_replayed(dim, chunk)?;
        self.ensure_dimension_adapter(dim, chunk)?;
        Ok(())
    }

    /// Encodes a chunk into unrestricted MC 26.3 `0x2C` `LevelChunkWithLight` bytes
    /// with `3x3` neighbor lighting and block entities.
    pub fn stage_chunk_compressed(
        &mut self,
        dim: DimensionId,
        chunk: ChunkPos,
        max_bytes: usize,
        compression_threshold: Option<usize>,
    ) -> Result<Vec<u8>, WorldRuntimeError> {
        let threshold = compression_threshold.unwrap_or(256);
        let frame = self.stage_shared_chunk(dim, chunk, max_bytes, threshold)?;
        Ok(frame.to_vec())
    }

    /// Populate or borrow the bounded wire cache without allocating a
    /// second owned packet when preparing a view before login.
    pub fn stage_shared_chunk(
        &mut self,
        dim: DimensionId,
        chunk: ChunkPos,
        max_bytes: usize,
        threshold: usize,
    ) -> Result<Arc<[u8]>, WorldRuntimeError> {
        self.ensure_chunk(dim, chunk)?;
        for dz in -1..=1 {
            for dx in -1..=1 {
                if dx != 0 || dz != 0 {
                    let _ = self.ensure_chunk_replayed(
                        dim,
                        ChunkPos {
                            x: chunk.x + dx,
                            z: chunk.z + dz,
                        },
                    );
                }
            }
        }
        self.dimensions
            .dimension_mut(dim)
            .recompute_light_with_neighbors(chunk);

        let limits = default_vanilla_frame_limits();
        let max_out = max_bytes.min(MAXIMUM_VANILLA_CHUNK_BYTES);
        let rt = match dim {
            DimensionId::Overworld => &mut self.overworld,
            DimensionId::Nether => &mut self.nether,
            DimensionId::End => &mut self.end,
        };
        let Some(adapter) = rt.adapter.as_mut() else {
            return Err(WorldRuntimeError::InvalidDimension(
                dim.as_str().to_string(),
            ));
        };
        let dim_state = self.dimensions.dimension(dim);
        let bytes = adapter.stage_dimension_chunk_compressed(
            dim_state,
            &rt.block_entities,
            chunk,
            max_out,
            threshold,
            limits,
        )?;
        Ok(bytes)
    }

    /// Encodes MC 26.3 `0x31` `LightUpdate` packet payload for an already-sent adjacent chunk.
    pub fn encode_chunk_light_packet_payload(
        &mut self,
        dim: DimensionId,
        chunk: ChunkPos,
    ) -> Result<Vec<u8>, WorldRuntimeError> {
        self.ensure_chunk_replayed(dim, chunk)?;
        let dim_state = self.dimensions.dimension_mut(dim);
        dim_state.recompute_light_with_neighbors(chunk);
        let light = dim_state
            .light_data(chunk)
            .ok_or(WorldRuntimeError::World(WorldError::Unavailable))?;
        let geom = dim.geometry();
        encode_chunk_light_bytes_with_geometry(light, geom, MAXIMUM_VANILLA_CHUNK_BYTES)
            .map_err(|_| WorldRuntimeError::World(WorldError::Unavailable))
    }

    pub fn get_block(
        &self,
        dim: DimensionId,
        pos: BlockPos,
    ) -> Result<VanillaBlockState, WorldRuntimeError> {
        let geom = dim.geometry();
        if !geom.contains_y(pos.y) {
            return Err(WorldRuntimeError::World(WorldError::Unavailable));
        }
        if let Ok(raw) = self.dimensions.dimension(dim).store().block(pos) {
            return Ok(VanillaBlockState(raw.0));
        }
        if let Some(&delta) = self.dim_runtime(dim).block_deltas.get(&pos) {
            return Ok(delta);
        }
        Err(WorldRuntimeError::World(WorldError::Unavailable))
    }

    /// Sets a block in `dim`, propagates neighbor updates + redstone + falling/fluid ticks,
    /// updates `3x3` cross-chunk lighting, and returns all affected light chunks.
    pub fn set_block(
        &mut self,
        dim: DimensionId,
        pos: BlockPos,
        new_state: VanillaBlockState,
    ) -> Result<Vec<ChunkPos>, WorldRuntimeError> {
        self.set_block_from(dim, pos, new_state, None)
    }

    fn set_block_from(
        &mut self,
        dim: DimensionId,
        pos: BlockPos,
        new_state: VanillaBlockState,
        owner: Option<[u8; 16]>,
    ) -> Result<Vec<ChunkPos>, WorldRuntimeError> {
        self.set_block_pair(dim, pos, new_state, owner, None)
    }

    fn set_block_pair(
        &mut self,
        dim: DimensionId,
        pos: BlockPos,
        new_state: VanillaBlockState,
        owner: Option<[u8; 16]>,
        partner: Option<(BlockPos, VanillaBlockState)>,
    ) -> Result<Vec<ChunkPos>, WorldRuntimeError> {
        self.preflight_edits(
            dim,
            std::iter::once(pos).chain(partner.map(|(p, _)| p)),
            new_state,
        )?;
        let chunk = ChunkPos {
            x: pos.x.div_euclid(16),
            z: pos.z.div_euclid(16),
        };
        self.ensure_chunk(dim, chunk)?;
        let old_state = self.get_block(dim, pos)?;
        let sky_darkness = weather_sky_darkness(&self.weather);
        let is_raining = self.weather.is_raining();
        let is_thundering = self.weather.is_thundering();
        let world_tick = self.world_tick;
        let day_time = self.day_time;

        if old_state != new_state
            && state_to_block(old_state) != state_to_block(new_state)
            && !(block_name(old_state).is_some_and(|n| n.contains("anvil"))
                && block_name(new_state).is_some_and(|n| n.contains("anvil")))
        {
            self.remove_encounter(dim, pos);
            let affected_players: Vec<[u8; 16]> = self
                .players
                .iter()
                .filter_map(|(&uid, p)| {
                    (p.dimension == dim
                        && matches!(
                            p.open_container,
                            Some((_, ref k, Some(op)))
                                if op == pos
                                    || matches!(k, RuntimeContainerKind::DoubleChest { partner_pos } if *partner_pos == pos)
                        ))
                    .then_some(uid)
                })
                .collect();
            for uid in affected_players {
                let _ = self.close_container(uid);
            }
        }

        let mut pending_explosions = Vec::new();
        let mut pending_falling = Vec::new();
        let affected = {
            let dim_state = self.dimensions.dimension_mut(dim);
            let rt = match dim {
                DimensionId::Overworld => &mut self.overworld,
                DimensionId::Nether => &mut self.nether,
                DimensionId::End => &mut self.end,
            };

            if state_to_block(old_state) != state_to_block(new_state) {
                // A delayed support check for the old block must never execute
                // as a different callback (for example, priming newly placed TNT).
                let stale: Vec<_> = rt
                    .scheduled_ticks_shadow
                    .range((pos, TickKind::Block, 0)..=(pos, TickKind::Block, u64::MAX))
                    .map(|(&key, _)| key)
                    .collect();
                for key in stale {
                    rt.scheduled_ticks_shadow.remove(&key);
                    rt.scheduled_ticks.cancel(pos, key.1, key.2);
                }
                rt.crafter_disabled_slots.remove(&pos);
                rt.small_containers.remove(&pos);
                rt.chest_slots.remove(&pos);
                rt.furnaces.remove(&pos);
                rt.brewing_stands.remove(&pos);
                for i in 0..3 {
                    rt.bottle_stacks.remove(&(pos, i));
                }
                match block_name(new_state) {
                    Some("hopper") => {
                        rt.small_containers.insert(pos, vec![None; 5]);
                    }
                    Some("dispenser" | "dropper" | "crafter") => {
                        rt.small_containers.insert(pos, vec![None; 9]);
                    }
                    Some("chest" | "trapped_chest" | "barrel") => {
                        rt.chest_slots.insert(pos, Default::default());
                    }
                    Some("brewing_stand") => {
                        rt.brewing_stands.insert(pos, Default::default());
                    }
                    Some(name @ ("furnace" | "smoker" | "blast_furnace")) => {
                        let mode = match name {
                            "smoker" => 2,
                            "blast_furnace" => 1,
                            _ => 0,
                        };
                        rt.furnaces.insert(
                            pos,
                            RuntimeFurnaceState {
                                blast_or_smoker: mode,
                                cook_total: if mode == 0 { 200 } else { 100 },
                                ..Default::default()
                            },
                        );
                    }
                    Some(n) if n.ends_with("shulker_box") || n.ends_with("copper_chest") => {
                        rt.chest_slots.insert(pos, Default::default());
                    }
                    _ => {}
                }
            }
            let mut bridge = DimWorldBridge::new(
                dim,
                dim_state,
                rt.adapter.as_mut(),
                &mut self.edit_budget,
                &mut rt.block_deltas,
                &mut rt.block_entities,
                world_tick,
                day_time,
                sky_darkness,
                &self.gamerules,
            )
            .with_weather(is_raining, is_thundering);
            bridge.set_block(pos, new_state)?;
            if block_name(old_state) == Some("beacon") && block_name(new_state) != Some("beacon") {
                rt.beacons.remove(&pos);
                rt.beacon_selections.remove(&pos);
            }
            if let Some((second, state)) = partner {
                // Both cells and the shared edit budget were checked before
                // the first write. No neighbor can observe a lone half.
                bridge.set_block(second, state)?;
            } else if let Some(bname) = block_name(new_state)
                && bname.ends_with("_bed")
                && get_property(new_state, "part") == Some("foot")
                && let Some(head_pos) = horizontal_offset(get_property(new_state, "facing"), 1, pos)
                && bridge
                    .get_block(head_pos)
                    .is_ok_and(|s| blocks::is_air(s) || blocks::is_replaceable(s))
            {
                let head_state = with_property(new_state, "part", "head").unwrap_or(new_state);
                let _ = bridge.set_block(head_pos, head_state);
            }
            if let Some(old_name) = block_name(old_state)
                && old_name.ends_with("_bed")
                && block_name(new_state) != Some(old_name)
            {
                let sign = if get_property(old_state, "part") == Some("head") {
                    -1
                } else {
                    1
                };
                if let Some(partner_pos) =
                    horizontal_offset(get_property(old_state, "facing"), sign, pos)
                    && bridge
                        .get_block(partner_pos)
                        .is_ok_and(|s| state_to_block(s) == state_to_block(old_state))
                {
                    let _ = bridge.set_block(partner_pos, VanillaBlockState::AIR);
                }
            }
            let updates = propagate_neighbor_updates(&mut bridge, pos, true);

            let edited_start = bridge.edited_positions.len();
            {
                let mut ev = RuntimeEntityEvents {
                    dimension: dim,
                    entities: &mut rt.entities,
                    events: &mut self.pending_events,
                    pending_explosions: &mut pending_explosions,
                    pending_falling: &mut pending_falling,
                    explosions_this_tick: &mut self.explosions_this_tick,
                };
                for (p, old) in updates.dropped {
                    ironleaf_sim::fluids::drop_block_loot(&bridge, &mut ev, p, old);
                }
                if old_state != new_state {
                    rt.redstone.queue_event(
                        pos,
                        if blocks::is_air(new_state) {
                            "block_destroy"
                        } else if blocks::is_air(old_state) {
                            "block_place"
                        } else {
                            "block_change"
                        },
                        owner.is_some(),
                        owner,
                    );
                    if !blocks::is_air(old_state) {
                        if vanilla_block_entity_type(new_state).is_none() {
                            rt.chest_slots.remove(&pos);
                            rt.small_containers.remove(&pos);
                            rt.furnaces.remove(&pos);
                            rt.brewing_stands.remove(&pos);
                            for i in 0..3 {
                                rt.bottle_stacks.remove(&(pos, i));
                            }
                            rt.redstone.remove_container(pos);
                        }
                        if matches!(
                            block_name(old_state),
                            Some("redstone_torch" | "redstone_wall_torch")
                        ) {
                            rt.redstone_torch_toggles_shadow.retain(|t| t.pos != pos);
                        }
                        let _ = rt
                            .redstone
                            .on_block_removed(&mut bridge, &mut ev, pos, old_state);
                    }
                    if !blocks::is_air(new_state) {
                        let _ = rt
                            .redstone
                            .on_block_placed(&mut bridge, &mut ev, pos, old_state);
                    }

                    match block_name(new_state) {
                        Some("sponge") => {
                            let _ = SpongeBlock::try_absorb_water(&mut bridge, &mut ev, pos);
                        }
                        Some("wet_sponge") => {
                            let _ = WetSpongeBlock::on_place(&mut bridge, &mut ev, pos);
                        }
                        _ => {}
                    }
                    if fluid_at(new_state).is_some_and(|(f, _, _)| f.is_water()) {
                        for dir in CardinalDirection::LIQUID_INTERACTION_ORDER {
                            let npos = dir.offset(pos);
                            if bridge.get_block(npos).ok().and_then(block_name) == Some("sponge") {
                                let _ = SpongeBlock::try_absorb_water(&mut bridge, &mut ev, npos);
                            }
                        }
                    }
                }
            }
            let edited_end = bridge.edited_positions.len();
            let mut watch_positions = vec![pos];
            watch_positions.extend(partner.map(|(p, _)| p));
            for &(ep, _) in &bridge.edited_positions[edited_start..edited_end] {
                watch_positions.push(ep);
            }
            let watch_states =
                collect_redstone_watch_states(&bridge, &watch_positions, edited_start);

            let queued_bt = std::mem::take(&mut bridge.queued_block_ticks);
            let queued_ft = std::mem::take(&mut bridge.queued_fluid_ticks);

            let mut pending_fire_tick: Option<(BlockPos, u32)> = None;
            if old_state != new_state && matches!(block_name(new_state), Some("fire" | "soul_fire"))
            {
                let delay = if block_name(new_state) == Some("soul_fire") {
                    1
                } else {
                    let roll = mob_behaviors::splitmix64(
                        self.rng_seed ^ world_tick ^ (pos.x as u64) ^ ((pos.z as u64) << 16),
                    );
                    30 + ((roll % 10) as u32)
                };
                pending_fire_tick = Some((pos, delay));
            }

            let roll_4 =
                ((mob_behaviors::splitmix64(world_tick ^ (pos.x as u64) ^ ((pos.z as u64) << 16)))
                    & 3) as u8;
            for check_pos in [
                pos,
                BlockPos {
                    x: pos.x,
                    y: pos.y + 1,
                    z: pos.z,
                },
                BlockPos {
                    x: pos.x,
                    y: pos.y - 1,
                    z: pos.z,
                },
                BlockPos {
                    x: pos.x + 1,
                    y: pos.y,
                    z: pos.z,
                },
                BlockPos {
                    x: pos.x - 1,
                    y: pos.y,
                    z: pos.z,
                },
                BlockPos {
                    x: pos.x,
                    y: pos.y,
                    z: pos.z + 1,
                },
                BlockPos {
                    x: pos.x,
                    y: pos.y,
                    z: pos.z - 1,
                },
            ] {
                if let Ok(st) = bridge.get_block(check_pos) {
                    if let Some((fid, _, _)) = fluid_at(st) {
                        let old_fluid = if check_pos == pos {
                            FluidState::from_block_state(old_state)
                        } else {
                            FluidState::EMPTY
                        };
                        let new_fluid = FluidState::from_block_state(st);
                        let computed = FlowingFluidSimulator::get_spread_delay(
                            &bridge, check_pos, old_fluid, new_fluid, roll_4,
                        );
                        let delay = if computed > 0 {
                            computed
                        } else if fid == FluidId::LAVA && dim == DimensionId::Nether {
                            10_u32
                        } else if fid == FluidId::LAVA {
                            30_u32
                        } else {
                            5_u32
                        };
                        rt.fluid_queue
                            .schedule(check_pos, fid, delay, world_tick, 0);
                    } else if is_falling_block(st) {
                        let _ = rt
                            .falling_blocks
                            .spawn_if_unsupported(&mut bridge, check_pos);
                    }
                }
            }

            for (fpos, fstate) in pending_falling {
                let _ = rt.falling_blocks.spawn_falling(&mut bridge, fpos, fstate);
            }

            let affected = bridge.flush_to_adapter_and_relight(&mut self.pending_events);
            sync_redstone_shadows_after_call(rt, &watch_states);
            flush_bridge_ticks(dim_state, rt, world_tick, queued_bt, queued_ft);
            if let Some((fpos, fdelay)) = pending_fire_tick {
                schedule_tick_tracked(rt, fpos, TickKind::Fire, fdelay, world_tick, 0);
            }
            affected
        };
        for (edim, epos, power, fire, brk) in pending_explosions {
            let _ = self.apply_explosion(edim, epos, power, fire, brk);
        }
        Ok(affected)
    }

    pub fn spawn_item_stack_entity(
        &mut self,
        dim: DimensionId,
        pos: [f64; 3],
        mut stack: RuntimeItemStack,
    ) -> Result<i32, WorldRuntimeError> {
        if stack.count == 0 || !stack.item.is_valid() {
            return Err(WorldRuntimeError::World(WorldError::Unavailable));
        }
        stack.count = stack.count.min(stack.max_stack_size());
        let (rt, events) = self.dimension_and_events(dim);
        let eid = spawn_reward(
            &mut rt.entities,
            events,
            dim,
            pos,
            Reward::Item(stack.item, stack.count),
        )?;
        if stack.damage > 0 || !stack.components_nbt.is_empty() {
            rt.dropped_stacks.insert(eid, stack);
        }
        Ok(eid)
    }

    fn dimension_and_events(
        &mut self,
        dim: DimensionId,
    ) -> (&mut DimensionRuntime, &mut Vec<RuntimeEvent>) {
        let rt = match dim {
            DimensionId::Overworld => &mut self.overworld,
            DimensionId::Nether => &mut self.nether,
            DimensionId::End => &mut self.end,
        };
        (rt, &mut self.pending_events)
    }

    fn spawn_loot_xp(
        &mut self,
        dim: DimensionId,
        pos: [f64; 3],
        value: u32,
    ) -> Result<(), WorldRuntimeError> {
        let (rt, events) = self.dimension_and_events(dim);
        spawn_reward(&mut rt.entities, events, dim, pos, Reward::Xp(value))?;
        Ok(())
    }

    pub fn can_drop_now(&self, dim: DimensionId) -> bool {
        self.dim_runtime(dim).entities.non_player_count()
            < ironleaf_sim::entities::MAX_NON_PLAYER_ENTITIES_PER_SHARD
    }

    /// A voluntary throw must enter the active simulation immediately.
    /// Do not decrement either a hotbar stack or the cursor on refusal.
    pub fn throw_player_stack(
        &mut self,
        uuid: [u8; 16],
        slot: Option<usize>,
        all: bool,
        pos: [f64; 3],
    ) -> Result<bool, WorldRuntimeError> {
        let player = self
            .players
            .get(&uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        let source = match slot {
            Some(i) => player.slots.get(i).and_then(Option::as_ref),
            None => player.cursor.as_ref(),
        };
        let Some(mut stack) = source.cloned() else {
            return Ok(false);
        };
        let dim = player.dimension;
        if !self.can_drop_now(dim) || stack.count == 0 || stack.count > stack.max_stack_size() {
            return Ok(false);
        }
        let count = if all { stack.count } else { 1 };
        stack.count = count;
        self.spawn_item_stack_entity(dim, pos, stack)?;
        let player = self
            .players
            .get_mut(&uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        let source = match slot {
            Some(i) => &mut player.slots[i],
            None => &mut player.cursor,
        };
        if let Some(current) = source {
            current.count -= count;
            if current.count == 0 {
                *source = None;
            }
        }
        Ok(true)
    }

    pub fn spawn_item_entity(
        &mut self,
        dim: DimensionId,
        pos: [f64; 3],
        item: VanillaItemId,
        count: u8,
    ) -> Result<i32, WorldRuntimeError> {
        self.spawn_item_stack_entity(dim, pos, RuntimeItemStack::new(item, count))
    }

    pub fn launch_eye(&mut self, uuid: [u8; 16], slot: usize) -> bool {
        let Some(p) = self.players.get(&uuid) else {
            return false;
        };
        let dim = p.dimension;
        if p.spectator
            || dim != DimensionId::Overworld
            || p.slots
                .get(slot)
                .and_then(Option::as_ref)
                .and_then(|s| items::item_name(s.item))
                != Some("ender_eye")
        {
            return false;
        }
        let mut pos = p.position;
        pos[1] += 1.4;
        let Some(target) = self
            .dimensions
            .dimension(dim)
            .generator()
            .nearest_stronghold([pos[0] as i32, pos[2] as i32], 8)
            .map(|c| BlockPos {
                x: c.x * 16 + 8,
                y: 32,
                z: c.z * 16 + 8,
            })
        else {
            return false;
        };
        let Ok(id) = self.spawn_mob(dim, EntityTypeId::EYE_OF_ENDER, pos) else {
            return false;
        };
        let seed = self.rng_seed ^ id as u64;
        self.dim_runtime_mut(dim)
            .entities
            .signal_eye(id, target, seed);
        if let Some(p) = self.players.get_mut(&uuid)
            && !p.creative
            && let Some(s) = &mut p.slots[slot]
        {
            s.count = s.count.saturating_sub(1);
            if s.count == 0 {
                p.slots[slot] = None;
            }
        }
        true
    }

    pub fn spawn_mob(
        &mut self,
        dim: DimensionId,
        type_id: EntityTypeId,
        pos: [f64; 3],
    ) -> Result<i32, WorldRuntimeError> {
        let rt = self.dim_runtime_mut(dim);
        let eid = rt.entities.spawn_entity(type_id, dim, pos)?;
        self.pending_events.push(RuntimeEvent::EntitySpawned {
            dimension: dim,
            entity_id: eid,
        });
        Ok(eid)
    }

    /// Restore a single absent creature before admitting players, using the
    /// same state and metadata projection as a full checkpoint load.
    pub fn restore_missing_creature(
        &mut self,
        dim: DimensionId,
        record: &StoredEntityRecord,
    ) -> Result<i32, WorldRuntimeError> {
        let ty = EntityTypeId(record.type_id);
        if !ty
            .meta()
            .is_some_and(|m| m.category == EntityCategory::Creature)
            || !matches!(
                record.kind,
                Some(StoredEntityKindV3::Mob(_) | StoredEntityKindV3::Mount(_))
            )
            || !record.position.iter().all(|v| v.is_finite())
            || self.players.contains_key(&record.uuid)
            || [
                DimensionId::Overworld,
                DimensionId::Nether,
                DimensionId::End,
            ]
            .iter()
            .any(|&d| {
                self.dim_runtime(d)
                    .entities
                    .entities()
                    .iter()
                    .any(|e| e.uuid == record.uuid)
            })
        {
            return Err(WorldRuntimeError::Storage(
                "invalid or duplicate saved creature".into(),
            ));
        }
        let shard = &mut self.dim_runtime_mut(dim).entities;
        let id = shard.spawn_entity(ty, dim, record.position)?;
        let entity = shard
            .get_mut(id)
            .ok_or_else(|| WorldRuntimeError::Storage("missing restored creature".into()))?;
        // A single recovered creature has no trustworthy ID mapping into this save.
        hydrate_saved_entity(entity, record, &RestoredEntityIds::default());
        Ok(id)
    }

    /// Resolve the entity family from the server-held egg. Component patches
    /// can specialize that family, but cannot select an unrelated entity ID.
    pub fn use_spawn_egg(
        &mut self,
        uuid: [u8; 16],
        slot: usize,
        clicked: BlockPos,
        target: BlockPos,
    ) -> Result<Option<i32>, WorldRuntimeError> {
        let player = self
            .players
            .get(&uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        if player.spectator
            || player.health <= 0.
            || (slot != 40 && slot != usize::from(player.selected_slot.min(8)))
        {
            return Ok(None);
        }
        let Some(stack) = player.slots[slot].clone() else {
            return Ok(None);
        };
        let Some(ty) = items::item_name(stack.item)
            .and_then(|s| s.strip_suffix("_spawn_egg"))
            .and_then(entity_from_name)
            .filter(|ty| ty.meta().is_some_and(|m| m.mob))
        else {
            return Ok(None);
        };
        let (dim, creative, adventure) = (player.dimension, player.creative, player.adventure);
        if adventure
            && !stack.permits_block_with_data(
                self.get_block(dim, clicked)?,
                true,
                self.dim_runtime(dim).block_entities.get(&clicked),
            )
        {
            return Ok(None);
        }
        let state = self.get_block(dim, target)?;
        if !blocks::is_air(state) && !blocks::is_replaceable(state) && fluid_at(state).is_none() {
            return Ok(None);
        }
        let id = self.spawn_mob(
            dim,
            ty,
            [
                f64::from(target.x) + 0.5,
                f64::from(target.y),
                f64::from(target.z) + 0.5,
            ],
        )?;
        if let Some(entity) = self.dim_runtime_mut(dim).entities.get_mut(id) {
            stack.apply_entity_components(entity);
        }
        if !creative {
            self.consume_player_slot_one(uuid, slot);
        }
        Ok(Some(id))
    }

    /// Breaks a block as `player_uuid`, checks harvestability, evaluates vanilla loot tables
    /// (with Fortune/Silk Touch), drops container contents (preserving ShulkerBox container
    /// component), damages held tool (respecting Unbreaking), and clears with 3x3 relighting.
    pub fn break_block_by_player(
        &mut self,
        player_uuid: [u8; 16],
        pos: BlockPos,
    ) -> Result<Vec<ChunkPos>, WorldRuntimeError> {
        let (dim, held_item, tool_enchantments, unbreaking_level, creative) = {
            let player = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            let held = player.held_item();
            let enchants = held.map(RuntimeItemStack::enchantments).unwrap_or_default();
            let unbreaking = enchants
                .iter()
                .find(|&&(id, _)| id == EnchantmentId::UNBREAKING)
                .map_or(0, |&(_, lvl)| lvl);
            (
                player.dimension,
                held.map(|s| s.item),
                enchants,
                unbreaking,
                player.creative,
            )
        };
        let state = self.get_block(dim, pos)?;
        if !self.permits_break_at(player_uuid, pos, state) {
            return Ok(Vec::new());
        }

        self.preflight_break(dim, pos)?;
        let bname = block_name(state).unwrap_or("");
        let is_shulker = bname == "shulker_box" || bname.ends_with("_shulker_box");
        let drop_pos = [
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + 0.5,
            f64::from(pos.z) + 0.5,
        ];

        // Build the complete harvest without removing shared storage. A
        // refusal must preserve the block, inventory, tool and loot roll.
        let mut drops = Vec::new();
        let mut seed = self.rng_seed;
        // Generated loot follows the mode and gamerule. Existing contents
        // remain owned items, including a filled shulker's container data.
        let generate_loot = !creative && self.rule_bool("block_drops");
        if is_shulker {
            let contents = self.dim_runtime(dim).chest_slots.get(&pos);
            if (generate_loot || contents.is_some_and(|s| s.iter().any(Option::is_some)))
                && let Some(bid) = state_to_block(state)
                && let Some(item) = blocks::block_to_item(bid)
                && item.is_valid()
            {
                let mut shulker_stack = RuntimeItemStack::new(item, 1);
                if let Some(slots) = contents {
                    shulker_stack.with_container_items(slots);
                }
                drops.push(shulker_stack);
            }
        } else {
            let rt = self.dim_runtime(dim);
            if let Some(slots) = rt.chest_slots.get(&pos) {
                drops.extend(slots.iter().flatten().cloned());
            }
            if let Some(slots) = rt.small_containers.get(&pos) {
                drops.extend(slots.iter().flatten().cloned());
            }
            if let Some(f) = rt.furnaces.get(&pos) {
                drops.extend(
                    [&f.input, &f.fuel, &f.output]
                        .into_iter()
                        .flatten()
                        .cloned(),
                );
            }
            drops.extend((0..3).filter_map(|i| bottle_stack(rt, pos, i)));
            if let Some(b) = rt.brewing_stands.get(&pos) {
                if let Some(r) = b.reagent {
                    drops.push(RuntimeItemStack::new(r, 1));
                }
                if b.fuel_points > 0
                    && let Some(bp) = items::item_from_name("blaze_powder")
                {
                    drops.push(RuntimeItemStack::new(
                        bp,
                        b.fuel_points.div_ceil(BLAZE_POWDER_FUEL_POINTS).max(1),
                    ));
                }
            }
        }

        let can_harvest = self
            .players
            .get(&player_uuid)
            .and_then(RuntimePlayer::held_item)
            .and_then(|s| s.mining_properties(state))
            .map_or_else(
                || combat_effects::can_harvest_state(state, held_item),
                |(_, correct)| correct,
            );
        if generate_loot && !is_shulker && can_harvest && !bname.is_empty() {
            let table_name = format!("blocks/{bname}");
            seed = mob_behaviors::splitmix64(seed ^ (pos.x as u64) ^ (pos.z as u64));
            let mut rng = SplitMixLootRng::new(seed);
            let ctx = LootContext {
                block_state: Some(state),
                above_block_state: self
                    .get_block(
                        dim,
                        BlockPos {
                            y: pos.y + 1,
                            ..pos
                        },
                    )
                    .ok(),
                below_block_state: self
                    .get_block(
                        dim,
                        BlockPos {
                            y: pos.y - 1,
                            ..pos
                        },
                    )
                    .ok(),
                biome_name: self
                    .dimensions
                    .dimension(dim)
                    .biome_at(pos)
                    .and_then(ironleaf_world::vanilla_biomes::biome_name),
                tool: held_item,
                tool_enchantments,
                ..LootContext::default()
            };
            let loot = evaluate_loot_table_by_name(&table_name, &ctx, &mut rng);
            if loot.is_none() {
                if let Some(bid) = state_to_block(state)
                    && let Some(item) = blocks::block_to_item(bid)
                    && item.is_valid()
                {
                    drops.push(RuntimeItemStack::new(item, 1));
                }
            } else if let Some(loot) = loot {
                for drop in loot {
                    if drop.count > 0 && drop.item.is_valid() {
                        let stack = runtime_stack_from_loot_drop(&drop);
                        drops.push(stack);
                    }
                }
            }
        }

        if drops.iter().any(|s| !s.item.is_valid() || s.count == 0) {
            return Err(WorldError::Unavailable.into());
        }
        self.dim_runtime_mut(dim)
            .entities
            .reserve_loot(drops.len())
            .map_err(|_| WorldError::Capacity)?;
        let changed = self.set_block_from(dim, pos, VanillaBlockState::AIR, Some(player_uuid));
        self.dim_runtime_mut(dim).entities.release_loot(drops.len());
        let changed = changed?;
        for stack in drops {
            self.spawn_item_stack_entity(dim, drop_pos, stack)?;
        }
        if bname == "jukebox" {
            self.pending_events.push(RuntimeEvent::LevelEvent {
                dimension: dim,
                pos,
                event_id: 1011,
                data: 0,
            });
        }
        if !creative {
            self.rng_seed = mob_behaviors::splitmix64(seed ^ self.world_tick);
        }
        let rng_unit = ((self.rng_seed >> 40) as f32) / ((1_u64 << 24) as f32);
        if !creative
            && should_consume_durability(false, unbreaking_level, rng_unit)
            && let Some(player) = self.players.get_mut(&player_uuid)
        {
            let slot_idx = usize::from(player.selected_slot.min(8));
            if let Some(stack) = player.slots[slot_idx].as_mut() {
                let max_dmg = stack.max_damage();
                if max_dmg > 0 {
                    let cost = match stack.to_java_stack().component(c::DATA_COMPONENT_TOOL) {
                        Some(ItemDataComponent::Tool(tool)) => {
                            u16::try_from(tool.damage_per_block).unwrap_or(u16::MAX)
                        }
                        _ => 1,
                    };
                    stack.damage = stack.damage.saturating_add(cost);
                    if u32::from(stack.damage) >= u32::from(max_dmg) {
                        player.slots[slot_idx] = None;
                        player.ledger.broken_tools = player.ledger.broken_tools.saturating_add(1);
                    }
                    self.pending_events
                        .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
                }
            }
        }

        Ok(changed)
    }

    fn placement_obstructed(
        &self,
        dim: DimensionId,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> bool {
        use ironleaf_sim::entities::EntityAabb;
        let origin = [f64::from(pos.x), f64::from(pos.y), f64::from(pos.z)];
        // The bounded player table avoids scanning entities in every shard.
        // Test the oriented shape, including thin doors and half slabs.
        self.players.values().any(|p| {
            if p.dimension != dim
                || p.spectator
                || p.health <= 0.
                || (p.position[0] - origin[0]).abs() > 2.
                || (p.position[2] - origin[2]).abs() > 2.
                || (p.position[1] - origin[1]).abs() > 3.
            {
                return false;
            }
            let body =
                EntityAabb::from_pos_size(p.position, 0.6, collision_height_for_pose(p.pose));
            blocks::collision_shapes(state)
                .iter()
                .filter_map(|&i| blocks::shape_box(i))
                .any(|shape| {
                    body.intersects(&EntityAabb {
                        min: std::array::from_fn(|i| origin[i] + f64::from(shape.min[i])),
                        max: std::array::from_fn(|i| origin[i] + f64::from(shape.max[i])),
                    })
                })
        })
    }

    pub fn place_block_by_player(
        &mut self,
        player_uuid: [u8; 16],
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<Vec<ChunkPos>, WorldRuntimeError> {
        let dim = self
            .players
            .get(&player_uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?
            .dimension;
        let existing = self.get_block(dim, pos)?;
        if !placement_can_replace(existing) {
            return Ok(Vec::new());
        }
        let state = blocks::with_waterlogged(state, source_water(existing)).unwrap_or(state);
        self.set_block_from(dim, pos, state, Some(player_uuid))
    }

    /// Places a block from player's main or offhand with MC 26.3 orientation
    /// (stairs, slabs, logs, doors, beds, chests, furnaces, pistons, observers, repeaters,
    /// comparators, hoppers, trapdoors, ladders, buttons, levers, torches) and waterlogging.
    pub fn place_block_oriented_by_player(
        &mut self,
        player_uuid: [u8; 16],
        clicked_pos: BlockPos,
        face: u8,
        cursor_y: f32,
        offhand: bool,
    ) -> Result<Option<(BlockPos, VanillaBlockState)>, WorldRuntimeError> {
        let (dim, yaw, pitch, slot_idx, held_stack) = {
            let p = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            let idx = if offhand {
                40
            } else {
                usize::from(p.selected_slot.min(8))
            };
            (p.dimension, p.yaw, p.pitch, idx, p.slots[idx].clone())
        };
        let Some(stack) = held_stack else {
            return Ok(None);
        };
        let Some(bid) = items::placed_block(stack.item) else {
            return Ok(None);
        };
        let Some(base_state) = default_state(bid) else {
            return Ok(None);
        };
        let clicked_existing = self.get_block(dim, clicked_pos)?;
        if self.players.get(&player_uuid).is_some_and(|p| {
            p.spectator
                || p.adventure
                    && !stack.permits_block_with_data(
                        clicked_existing,
                        true,
                        self.dim_runtime(dim).block_entities.get(&clicked_pos),
                    )
        }) {
            return Ok(None);
        }
        let replacing = !blocks::is_air(clicked_existing)
            && fluid_at(clicked_existing).is_none()
            && blocks::is_replaceable(clicked_existing);
        let (dx, dy, dz) = match face {
            0 => (0, -1, 0),
            1 => (0, 1, 0),
            2 => (0, 0, -1),
            3 => (0, 0, 1),
            4 => (-1, 0, 0),
            5 => (1, 0, 0),
            _ => return Ok(None),
        };
        let target_pos = if replacing {
            clicked_pos
        } else {
            BlockPos {
                x: clicked_pos.x + dx,
                y: clicked_pos.y + dy,
                z: clicked_pos.z + dz,
            }
        };
        let existing = self.get_block(dim, target_pos)?;
        if !placement_can_replace(existing) {
            return Ok(None);
        }

        let bname = block_name(base_state).unwrap_or("");
        let mut final_state = orient_block_state(bname, base_state, face, yaw, pitch, cursor_y);

        if let Some(ItemDataComponent::BlockState(properties)) = stack
            .to_java_stack()
            .component(c::DATA_COMPONENT_BLOCK_STATE)
        {
            for prop in properties {
                if let Some(next) = with_property(final_state, &prop.name, &prop.value) {
                    final_state = next;
                }
            }
        }

        // Slab double-slab merge check when clicking an existing slab.
        if bname.ends_with("_slab")
            && block_name(clicked_existing) == Some(bname)
            && ((face == 1 && get_property(clicked_existing, "type") == Some("bottom"))
                || (face == 0 && get_property(clicked_existing, "type") == Some("top")))
        {
            let double_state =
                with_property(clicked_existing, "type", "double").unwrap_or(clicked_existing);
            let double_state =
                blocks::with_waterlogged(double_state, false).unwrap_or(double_state);
            if self.placement_obstructed(dim, clicked_pos, double_state) {
                return Ok(None);
            }
            self.set_block_from(dim, clicked_pos, double_state, Some(player_uuid))?;
            self.consume_player_slot_one(player_uuid, slot_idx);
            return Ok(Some((clicked_pos, double_state)));
        }

        let partner = if bname.ends_with("_door") {
            use ironleaf_world::block_updates::{Direction, is_face_sturdy};
            let below = CardinalDirection::Down.offset(target_pos);
            if !self
                .get_block(dim, below)
                .is_ok_and(|s| is_face_sturdy(s, Direction::Up))
            {
                return Ok(None);
            }
            let above = CardinalDirection::Up.offset(target_pos);
            final_state =
                with_property(final_state, "half", "lower").ok_or(WorldError::Unavailable)?;
            let upper =
                with_property(final_state, "half", "upper").ok_or(WorldError::Unavailable)?;
            Some((above, upper))
        } else if bname.ends_with("_bed") {
            final_state =
                with_property(final_state, "part", "foot").ok_or(WorldError::Unavailable)?;
            let head = horizontal_offset(get_property(final_state, "facing"), 1, target_pos)
                .ok_or(WorldError::Unavailable)?;
            Some((
                head,
                with_property(final_state, "part", "head").ok_or(WorldError::Unavailable)?,
            ))
        } else {
            None
        };
        if self.placement_obstructed(dim, target_pos, final_state) {
            return Ok(None);
        }
        if let Some((second, state)) = partner {
            if !self.get_block(dim, second).is_ok_and(placement_can_replace)
                || !self
                    .dimensions
                    .dimension(dim)
                    .store()
                    .is_loaded(ironleaf_world::chunk_position(second))
                || self.placement_obstructed(dim, second, state)
            {
                return Ok(None);
            }
            self.set_block_pair(dim, target_pos, final_state, Some(player_uuid), partner)?;
            self.consume_player_slot_one(player_uuid, slot_idx);
            return Ok(Some((target_pos, final_state)));
        }

        // Waterlogging if placed inside water source.
        if let Some(wl) = blocks::with_waterlogged(final_state, source_water(existing)) {
            final_state = wl;
        }

        let storage = matches!(bname, "chest" | "trapped_chest" | "barrel" | "shulker_box")
            || bname.ends_with("_shulker_box");
        let payload = if bname.ends_with("_sign") {
            let Ok(sign) = stack.to_java_stack().sign_block_entity() else {
                return Ok(None);
            };
            sign.map(|tag| tag.as_bytes().to_vec())
        } else if storage {
            stack.container_lock_data()
        } else {
            None
        };
        // Reject unsupported data before consuming the item or changing the
        // block. Chunk serialization must never silently discard a lock.
        let record = if let Some(nbt_payload) = payload {
            let Some(be_type) = vanilla_block_entity_type(final_state) else {
                return Ok(None);
            };
            if !crate::loading_chunk::is_valid_unnamed_compound(&nbt_payload) {
                return Ok(None);
            }
            Some(BlockEntityRecord {
                pos: target_pos,
                be_type,
                nbt_payload,
            })
        } else {
            None
        };
        let contents = if storage {
            stack.placed_container_contents(self.rng_seed)
        } else {
            None
        };
        // Include carried NBT and the serialized contents of a placed
        // container. Both can greatly exceed the empty block allowance.
        let mut extra = record.as_ref().map_or(0, |be| be.nbt_payload.len());
        if extra > ironleaf_storage::region_checkpoint::MAX_REGION_V3_BLOB_BYTES {
            return Ok(None);
        }
        if let Some(slots) = &contents {
            for item in slots.iter().flatten() {
                if item.components_nbt.len()
                    > ironleaf_storage::region_checkpoint::MAX_REGION_V3_BLOB_BYTES
                {
                    return Ok(None);
                }
                // Presence, item and count, optional wear and blob size.
                extra = extra.saturating_add(22 + item.components_nbt.len());
            }
        }
        if extra > 0 {
            self.preflight_payload(dim, target_pos, extra)?;
        }
        let _ = self.set_block_from(dim, target_pos, final_state, Some(player_uuid))?;
        self.edit_budget.record(false, false, extra);
        if let Some(record) = record {
            let rt = self.dim_runtime_mut(dim);
            if let Some(adapter) = rt.adapter.as_mut() {
                let _ = adapter.editor_mut().set_block_entity(record.clone());
            }
            rt.block_entities.insert(target_pos, record);
            self.emit_block_entity_changed(dim, target_pos);
        }
        if let Some(slots) = contents {
            self.rng_seed = mob_behaviors::splitmix64(self.rng_seed);
            self.dim_runtime_mut(dim)
                .chest_slots
                .insert(target_pos, slots);
        }

        self.consume_player_slot_one(player_uuid, slot_idx);
        Ok(Some((target_pos, final_state)))
    }

    fn consume_player_slot_one(&mut self, player_uuid: [u8; 16], slot_idx: usize) {
        if let Some(p) = self.players.get_mut(&player_uuid)
            && slot_idx < p.slots.len()
            && let Some(ref mut s) = p.slots[slot_idx]
        {
            if s.count > 1 {
                s.count -= 1;
            } else {
                p.slots[slot_idx] = None;
            }
            self.pending_events
                .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
        }
    }

    /// A single bucket is replaced in its own hand. A stack of empties
    /// needs a free inventory slot or an immediately available ground slot
    /// before taking the source. The opposite hand is never a destination.
    pub fn use_bucket_in_slot(
        &mut self,
        player_uuid: [u8; 16],
        pos: BlockPos,
        slot: usize,
        face: CardinalDirection,
    ) -> Result<bool, WorldRuntimeError> {
        let player = self
            .players
            .get(&player_uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        if player.spectator || player.health <= 0.0 || !(slot < 9 || slot == 40) {
            return Ok(false);
        }
        let Some(stack) = player.slots[slot].as_ref() else {
            return Ok(false);
        };
        let held_id = stack.item;
        if !matches!(
            items::item_name(held_id),
            Some("bucket" | "water_bucket" | "lava_bucket")
        ) || stack.count == 0
        {
            return Ok(false);
        }
        let (dim, creative, sneaking, player_pos) = (
            player.dimension,
            player.creative,
            player.crouching,
            player.position,
        );
        let single = stack.count == 1;
        let other = if slot == 40 {
            usize::from(player.selected_slot.min(8))
        } else {
            40
        };
        let destination = if single {
            Some(slot)
        } else {
            (0..36).find(|&index| index != other && player.slots[index].is_none())
        };
        if !creative && destination.is_none() && !self.can_drop_now(dim) {
            return Ok(false);
        }
        self.ensure_chunk(
            dim,
            ChunkPos {
                x: pos.x.div_euclid(16),
                z: pos.z.div_euclid(16),
            },
        )?;
        let sky_darkness = weather_sky_darkness(&self.weather);
        let dim_state = self.dimensions.dimension_mut(dim);
        let rt = match dim {
            DimensionId::Overworld => &mut self.overworld,
            DimensionId::Nether => &mut self.nether,
            DimensionId::End => &mut self.end,
        };
        let mut bridge = DimWorldBridge::new(
            dim,
            dim_state,
            rt.adapter.as_mut(),
            &mut self.edit_budget,
            &mut rt.block_deltas,
            &mut rt.block_entities,
            self.world_tick,
            self.day_time,
            sky_darkness,
            &self.gamerules,
        );
        let mut pending_explosions = Vec::new();
        let mut pending_falling = Vec::new();
        let outcome = {
            let mut ev = RuntimeEntityEvents {
                dimension: dim,
                entities: &mut rt.entities,
                events: &mut self.pending_events,
                pending_explosions: &mut pending_explosions,
                pending_falling: &mut pending_falling,
                explosions_this_tick: &mut self.explosions_this_tick,
            };
            use_bucket(
                &mut bridge,
                &mut ev,
                &mut rt.fluid_queue,
                held_id,
                pos,
                face,
                sneaking,
                self.world_tick,
            )?
        };
        for &(changed, _) in &outcome.changed_blocks {
            propagate_neighbor_updates(&mut bridge, changed, true);
        }
        let queued_bt = std::mem::take(&mut bridge.queued_block_ticks);
        let queued_ft = std::mem::take(&mut bridge.queued_fluid_ticks);
        bridge.flush_to_adapter_and_relight(&mut self.pending_events);
        flush_bridge_ticks(dim_state, rt, self.world_tick, queued_bt, queued_ft);
        if outcome.success {
            rt.redstone.player_event(
                outcome.target_pos,
                if items::item_name(held_id) == Some("bucket") {
                    "fluid_pickup"
                } else {
                    "fluid_place"
                },
                player_uuid,
            );
            if !creative {
                let replacement = RuntimeItemStack::new(outcome.result_item, 1);
                if destination.is_none() {
                    self.spawn_item_stack_entity(dim, player_pos, replacement.clone())?;
                }
                let player = self
                    .players
                    .get_mut(&player_uuid)
                    .ok_or(WorldRuntimeError::PlayerNotFound)?;
                if !single && let Some(stack) = player.slots[slot].as_mut() {
                    stack.count -= 1;
                }
                if let Some(index) = destination {
                    player.slots[index] = Some(replacement);
                }
                self.pending_events
                    .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
            }
        }
        Ok(outcome.success)
    }

    /// Handles right-click / interact on block (`RedstoneEngine`, portals, buckets, beds).
    pub fn interact_block(
        &mut self,
        player_uuid: [u8; 16],
        pos: BlockPos,
        item: Option<VanillaItemId>,
    ) -> Result<bool, WorldRuntimeError> {
        self.interact_block_with_face(player_uuid, pos, item, CardinalDirection::Up)
    }

    pub fn interact_block_with_face(
        &mut self,
        player_uuid: [u8; 16],
        pos: BlockPos,
        item: Option<VanillaItemId>,
        face: CardinalDirection,
    ) -> Result<bool, WorldRuntimeError> {
        let p = self
            .players
            .get(&player_uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        self.interact_block_in_hand(
            player_uuid,
            pos,
            item.or_else(|| p.held_item_id()),
            face,
            usize::from(p.selected_slot.min(8)),
        )
    }

    fn interact_block_in_hand(
        &mut self,
        player_uuid: [u8; 16],
        pos: BlockPos,
        held: Option<VanillaItemId>,
        face: CardinalDirection,
        slot: usize,
    ) -> Result<bool, WorldRuntimeError> {
        let dim = self
            .players
            .get(&player_uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?
            .dimension;
        let chunk = ChunkPos {
            x: pos.x.div_euclid(16),
            z: pos.z.div_euclid(16),
        };
        self.ensure_chunk(dim, chunk)?;
        let current = self.get_block(dim, pos)?;
        let name = block_name(current).unwrap_or("");
        let sky_darkness = weather_sky_darkness(&self.weather);

        if matches!(name, "obsidian" | "bedrock")
            && held.and_then(items::item_name) == Some("end_crystal")
        {
            let player = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            let creative = player.creative;
            let Some(slot) = [usize::from(player.selected_slot.min(8)), 40]
                .into_iter()
                .find(|&slot| {
                    player.slots[slot]
                        .as_ref()
                        .is_some_and(|s| Some(s.item) == held && s.count > 0)
                })
            else {
                return Ok(false);
            };
            let above = BlockPos {
                y: pos.y.saturating_add(1),
                ..pos
            };
            let at = [
                f64::from(pos.x) + 0.5,
                f64::from(above.y),
                f64::from(pos.z) + 0.5,
            ];
            let space = ironleaf_sim::entities::EntityAabb::from_pos_size(at, 1.0, 2.0);
            if player.spectator
                || !blocks::is_air(self.get_block(dim, above)?)
                || self
                    .dim_runtime(dim)
                    .entities
                    .entities()
                    .iter()
                    .any(|e| !e.removed && e.aabb().intersects(&space))
            {
                return Ok(false);
            }
            let id = self.spawn_mob(dim, EntityTypeId::END_CRYSTAL, at)?;
            if let Some(e) = self.dim_runtime_mut(dim).entities.get_mut(id)
                && let EntityKindState::EndCrystal(c) = &mut e.kind
            {
                c.show_bottom = false;
                e.data.set(
                    data_idx::CRYSTAL_SHOW_BOTTOM,
                    EntityDataValue::Boolean(false),
                );
            }
            if !creative {
                self.consume_player_slot_one(player_uuid, slot);
            }
            return Ok(true);
        }

        // 1. Eye of Ender into End Portal Frame
        if name == "end_portal_frame" && held.and_then(items::item_name) == Some("ender_eye") {
            let dim_state = self.dimensions.dimension_mut(dim);
            let rt = match dim {
                DimensionId::Overworld => &mut self.overworld,
                DimensionId::Nether => &mut self.nether,
                DimensionId::End => &mut self.end,
            };
            let mut bridge = DimWorldBridge::new(
                dim,
                dim_state,
                rt.adapter.as_mut(),
                &mut self.edit_budget,
                &mut rt.block_deltas,
                &mut rt.block_entities,
                self.world_tick,
                self.day_time,
                sky_darkness,
                &self.gamerules,
            );
            let mut pending_explosions = Vec::new();
            let mut pending_falling = Vec::new();
            let outcome = {
                let mut ev = RuntimeEntityEvents {
                    dimension: dim,
                    entities: &mut rt.entities,
                    events: &mut self.pending_events,
                    pending_explosions: &mut pending_explosions,
                    pending_falling: &mut pending_falling,
                    explosions_this_tick: &mut self.explosions_this_tick,
                };
                insert_eye_of_ender(&mut bridge, &mut ev, pos)?
            };
            bridge.flush_to_adapter_and_relight(&mut self.pending_events);
            if matches!(outcome, EndPortalInsertOutcome::EyeInserted { .. }) {
                if let (Some(player), Some(eye_item)) = (
                    self.players.get_mut(&player_uuid),
                    items::item_from_name("ender_eye"),
                ) {
                    let _ = player.consume_item(eye_item, 1);
                }
                return Ok(true);
            }
        }

        // 2. Flint and steel -> light Nether portal or ignite TNT
        if held.and_then(items::item_name) == Some("flint_and_steel") {
            let dim_state = self.dimensions.dimension_mut(dim);
            let rt = match dim {
                DimensionId::Overworld => &mut self.overworld,
                DimensionId::Nether => &mut self.nether,
                DimensionId::End => &mut self.end,
            };
            let mut bridge = DimWorldBridge::new(
                dim,
                dim_state,
                rt.adapter.as_mut(),
                &mut self.edit_budget,
                &mut rt.block_deltas,
                &mut rt.block_entities,
                self.world_tick,
                self.day_time,
                sky_darkness,
                &self.gamerules,
            );
            let mut pending_explosions = Vec::new();
            let mut pending_falling = Vec::new();
            let above = BlockPos {
                x: pos.x,
                y: pos.y + 1,
                z: pos.z,
            };
            let lit = {
                let mut ev = RuntimeEntityEvents {
                    dimension: dim,
                    entities: &mut rt.entities,
                    events: &mut self.pending_events,
                    pending_explosions: &mut pending_explosions,
                    pending_falling: &mut pending_falling,
                    explosions_this_tick: &mut self.explosions_this_tick,
                };
                try_ignite_nether_portal(&mut bridge, &mut ev, above, held)?.is_some()
            };
            if lit {
                bridge.flush_to_adapter_and_relight(&mut self.pending_events);
                return Ok(true);
            }
            if name == "tnt" {
                let mut ev = RuntimeEntityEvents {
                    dimension: dim,
                    entities: &mut rt.entities,
                    events: &mut self.pending_events,
                    pending_explosions: &mut pending_explosions,
                    pending_falling: &mut pending_falling,
                    explosions_this_tick: &mut self.explosions_this_tick,
                };
                let _ = rt.redstone.ignite_tnt(&mut bridge, &mut ev, pos, true);
                bridge.flush_to_adapter_and_relight(&mut self.pending_events);
                return Ok(true);
            }
        }

        if matches!(
            held.and_then(items::item_name),
            Some("bucket" | "water_bucket" | "lava_bucket")
        ) {
            if self.players[&player_uuid]
                .slots
                .get(slot)
                .and_then(Option::as_ref)
                .map(|s| s.item)
                != held
            {
                return Ok(false);
            }
            return self.use_bucket_in_slot(player_uuid, pos, slot, face);
        }

        // 4. Bed interaction (`try_use_bed`)
        if name.ends_with("_bed") {
            let bed_state = self.get_block(dim, pos)?;
            let is_occupied = get_property(bed_state, "occupied") == Some("true");
            let bx = f64::from(pos.x) + 0.5;
            let by = f64::from(pos.y) + 0.5;
            let bz = f64::from(pos.z) + 0.5;
            let monsters_nearby = self.dim_runtime(dim).entities.entities().iter().any(|e| {
                !e.removed
                    && entity_meta(e.type_id).is_some_and(|m| m.category == EntityCategory::Monster)
                    && (e.pos[0] - bx).abs() <= 8.0
                    && (e.pos[1] - by).abs() <= 5.0
                    && (e.pos[2] - bz).abs() <= 8.0
            });
            let outcome = combat_effects::try_use_bed(
                dim,
                self.day_time,
                self.weather.is_thundering(),
                pos,
                is_occupied,
                monsters_nearby,
            );
            match outcome {
                BedUseOutcome::Explode { fire, power, .. } => {
                    let _ =
                        self.set_block_from(dim, pos, VanillaBlockState::AIR, Some(player_uuid));
                    let _ = self.apply_explosion(dim, [bx, by, bz], power, fire, true);
                    return Ok(true);
                }
                BedUseOutcome::Occupied => {
                    return Ok(false);
                }
                BedUseOutcome::NotNightOrThunder { respawn_set }
                | BedUseOutcome::MonstersNearby { respawn_set } => {
                    if let Some(p) = self.players.get_mut(&player_uuid) {
                        p.respawn = Some((dim, respawn_set, false));
                    }
                    return Ok(true);
                }
                BedUseOutcome::Sleeping {
                    respawn_set,
                    skip_night_to_day_time,
                } => {
                    if let Some(p) = self.players.get_mut(&player_uuid) {
                        p.respawn = Some((dim, respawn_set, false));
                        p.sleeping = true;
                        p.sleep_pos = Some(respawn_set);
                        p.pose = EntityPose::Sleeping;
                        p.eye_height = eye_height_for_pose(EntityPose::Sleeping);
                    }
                    self.sync_player_entity_metadata(player_uuid);
                    if let Some(next_morning) = skip_night_to_day_time
                        && self.should_skip_night_from_sleeping()
                    {
                        self.day_time = next_morning;
                        let uuids: Vec<[u8; 16]> = self.players.keys().copied().collect();
                        for uid in uuids {
                            if self.players.get(&uid).is_some_and(|p| p.sleeping) {
                                let _ = self.stop_player_sleeping(uid);
                            }
                        }
                    }
                    return Ok(true);
                }
            }
        }

        // 5. Redstone interactive blocks
        let world_tick = self.world_tick;
        let day_time = self.day_time;
        let is_raining = self.weather.is_raining();
        let is_thundering = self.weather.is_thundering();
        let dim_state = self.dimensions.dimension_mut(dim);
        let rt = match dim {
            DimensionId::Overworld => &mut self.overworld,
            DimensionId::Nether => &mut self.nether,
            DimensionId::End => &mut self.end,
        };
        let mut bridge = DimWorldBridge::new(
            dim,
            dim_state,
            rt.adapter.as_mut(),
            &mut self.edit_budget,
            &mut rt.block_deltas,
            &mut rt.block_entities,
            world_tick,
            day_time,
            sky_darkness,
            &self.gamerules,
        )
        .with_weather(is_raining, is_thundering);
        let mut pending_explosions = Vec::new();
        let mut pending_falling = Vec::new();
        let edited_start = bridge.edited_positions.len();
        let handled = {
            let mut ev = RuntimeEntityEvents {
                dimension: dim,
                entities: &mut rt.entities,
                events: &mut self.pending_events,
                pending_explosions: &mut pending_explosions,
                pending_falling: &mut pending_falling,
                explosions_this_tick: &mut self.explosions_this_tick,
            };
            if name == "lever" {
                rt.redstone.toggle_lever(&mut bridge, &mut ev, pos).is_ok()
            } else if name.ends_with("_button") {
                rt.redstone.press_button(&mut bridge, &mut ev, pos).is_ok()
            } else if name == "repeater" {
                rt.redstone.cycle_repeater_delay(&mut bridge, pos).is_ok()
            } else if name == "comparator" {
                rt.redstone
                    .toggle_comparator_mode(&mut bridge, &mut ev, pos)
                    .is_ok()
            } else if name == "daylight_detector" {
                rt.redstone
                    .toggle_daylight_detector(&mut bridge, &mut ev, pos)
                    .is_ok()
            } else if name.ends_with("_door") {
                rt.redstone.interact_door(&mut bridge, pos).unwrap_or(false)
            } else if name.ends_with("_trapdoor") {
                rt.redstone
                    .interact_trapdoor(&mut bridge, pos)
                    .unwrap_or(false)
            } else if name.ends_with("_fence_gate") {
                rt.redstone
                    .interact_fence_gate(&mut bridge, pos)
                    .unwrap_or(false)
            } else if name == "note_block" {
                rt.redstone
                    .interact_note_block(&mut bridge, &mut ev, pos)
                    .is_ok()
            } else if name == "bell" {
                rt.redstone.ring_bell(&mut bridge, &mut ev, pos).is_ok()
            } else {
                false
            }
        };
        if handled {
            let event = if name == "note_block" {
                "note_block_play"
            } else if let Some(open) = get_property(current, "open") {
                if open == "true" {
                    "block_close"
                } else {
                    "block_open"
                }
            } else if name == "lever" || name.ends_with("_button") {
                if get_property(current, "powered") == Some("true") {
                    "block_deactivate"
                } else {
                    "block_activate"
                }
            } else {
                "block_change"
            };
            rt.redstone.player_event(pos, event, player_uuid);
        }
        let edited_end = bridge.edited_positions.len();
        let mut watch_positions = vec![pos];
        for &(ep, _) in &bridge.edited_positions[edited_start..edited_end] {
            watch_positions.push(ep);
        }
        let watch_states = collect_redstone_watch_states(&bridge, &watch_positions, edited_start);
        let queued_bt = std::mem::take(&mut bridge.queued_block_ticks);
        let queued_ft = std::mem::take(&mut bridge.queued_fluid_ticks);
        bridge.flush_to_adapter_and_relight(&mut self.pending_events);
        sync_redstone_shadows_after_call(rt, &watch_states);
        flush_bridge_ticks(dim_state, rt, world_tick, queued_bt, queued_ft);
        Ok(handled)
    }

    pub fn apply_explosion(
        &mut self,
        dim: DimensionId,
        center: [f64; 3],
        power: f32,
        fire: bool,
        break_blocks: bool,
    ) -> Result<Vec<BlockPos>, WorldRuntimeError> {
        if self.explosions_this_tick >= MAX_EXPLOSIONS_PER_TICK {
            self.deferred_explosions
                .push_back((dim, center, power, fire, break_blocks));
            return Ok(Vec::new());
        }
        self.explosions_this_tick += 1;
        self.dim_runtime_mut(dim).redstone.game_event(
            BlockPos {
                x: center[0].floor() as i32,
                y: center[1].floor() as i32,
                z: center[2].floor() as i32,
            },
            "explode",
            false,
        );

        let mut broken = Vec::new();
        let mut tnt_positions = Vec::new();
        if break_blocks && power > 0.0 {
            let radius = power.ceil() as i32;
            let cx = center[0].floor() as i32;
            let cy = center[1].floor() as i32;
            let cz = center[2].floor() as i32;
            let r2 = f64::from(power * power);
            for dy in -radius..=radius {
                for dz in -radius..=radius {
                    for dx in -radius..=radius {
                        if f64::from(dx * dx + dy * dy + dz * dz) > r2 {
                            continue;
                        }
                        let bp = BlockPos {
                            x: cx + dx,
                            y: cy + dy,
                            z: cz + dz,
                        };
                        if let Ok(st) = self.get_block(dim, bp)
                            && !blocks::is_air(st)
                            && blocks::hardness(st) >= 0.0
                            && blocks::blast_resistance(st) <= power * 2.5
                        {
                            if block_name(st) == Some("tnt") {
                                tnt_positions.push(bp);
                            } else {
                                broken.push(bp);
                            }
                        }
                    }
                }
            }
            for &bp in &broken {
                let _ = self.set_block(dim, bp, VanillaBlockState::AIR);
            }
            if !tnt_positions.is_empty() {
                let sky_darkness = weather_sky_darkness(&self.weather);
                let dim_state = self.dimensions.dimension_mut(dim);
                let rt = match dim {
                    DimensionId::Overworld => &mut self.overworld,
                    DimensionId::Nether => &mut self.nether,
                    DimensionId::End => &mut self.end,
                };
                let mut bridge = DimWorldBridge::new(
                    dim,
                    dim_state,
                    rt.adapter.as_mut(),
                    &mut self.edit_budget,
                    &mut rt.block_deltas,
                    &mut rt.block_entities,
                    self.world_tick,
                    self.day_time,
                    sky_darkness,
                    &self.gamerules,
                );
                let mut pending_explosions = Vec::new();
                let mut pending_falling = Vec::new();
                {
                    let mut ev = RuntimeEntityEvents {
                        dimension: dim,
                        entities: &mut rt.entities,
                        events: &mut self.pending_events,
                        pending_explosions: &mut pending_explosions,
                        pending_falling: &mut pending_falling,
                        explosions_this_tick: &mut self.explosions_this_tick,
                    };
                    for tnt_pos in tnt_positions {
                        let _ = rt.redstone.ignite_tnt(&mut bridge, &mut ev, tnt_pos, true);
                    }
                }
                bridge.flush_to_adapter_and_relight(&mut self.pending_events);
                for (edim, epos, epower, efire, ebrk) in pending_explosions {
                    let _ = self.apply_explosion(edim, epos, epower, efire, ebrk);
                }
            }
            if fire
                && let Some(fire_bid) = block_from_name("fire")
                && let Some(fire_state) = default_state(fire_bid)
            {
                let center_pos = BlockPos {
                    x: cx,
                    y: cy,
                    z: cz,
                };
                if self.get_block(dim, center_pos).is_ok_and(blocks::is_air) {
                    let _ = self.set_block(dim, center_pos, fire_state);
                }
            }
        }
        self.pending_events.push(RuntimeEvent::Explosion {
            dimension: dim,
            pos: center,
            power,
            broken_blocks: broken.clone(),
        });
        Ok(broken)
    }

    /// Evaluates a `2x2` or `3x3` crafting grid against MC 26.3's 2,042 recipes.
    pub fn evaluate_crafting(&self, grid: &CraftingGrid) -> Option<CraftingOutput> {
        find_crafting_recipe(grid)
    }

    pub fn evaluate_stonecutter(
        &self,
        input: VanillaItemId,
        recipe_idx: usize,
    ) -> Option<(VanillaItemId, u8)> {
        stonecutter_craft(input, recipe_idx)
    }

    pub fn evaluate_smithing(
        &self,
        template: VanillaItemId,
        base: VanillaItemId,
        addition: VanillaItemId,
    ) -> Option<VanillaItemId> {
        smithing_craft(template, base, addition).map(|out| out.result_item)
    }

    pub fn enchant_options(&self, item: VanillaItemId, bookshelf_count: u8) -> [EnchantOption; 3] {
        combat_effects::enchant_table_options(self.config.seed as i32, bookshelf_count, item)
    }

    pub fn combine_anvil(
        &self,
        left: &AnvilItem,
        right: Option<&AnvilItem>,
        rename: Option<&str>,
        creative: bool,
    ) -> Result<AnvilOutcome, WorldRuntimeError> {
        Ok(combat_effects::anvil_combine(
            left, right, rename, creative,
        )?)
    }

    /// Executes a villager trade for `player_uuid` with entity `villager_id`.
    pub fn trade_with_villager(
        &mut self,
        player_uuid: [u8; 16],
        villager_id: i32,
        offer_idx: usize,
    ) -> Result<TradeResult, WorldRuntimeError> {
        let dim = self
            .players
            .get(&player_uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?
            .dimension;
        let seed = self.rng_seed ^ self.world_tick;
        let villager = self
            .dim_runtime_mut(dim)
            .entities
            .get_mut(villager_id)
            .ok_or(WorldRuntimeError::Entity(
                EntityManagerError::EntityNotFound(villager_id),
            ))?;
        let trade_res = execute_villager_trade(villager, offer_idx, player_uuid, seed)?;
        let player = self
            .players
            .get_mut(&player_uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        if !player.consume_item(trade_res.cost_a_item, trade_res.cost_a_count) {
            return Err(WorldRuntimeError::InvalidContainer(
                "insufficient currency A for trade".to_string(),
            ));
        }
        if let Some(cb) = trade_res.cost_b_item
            && trade_res.cost_b_count > 0
            && !player.consume_item(cb, trade_res.cost_b_count)
        {
            let _ = player.give_item(trade_res.cost_a_item, trade_res.cost_a_count);
            return Err(WorldRuntimeError::InvalidContainer(
                "insufficient currency B for trade".to_string(),
            ));
        }
        let _ = player.give_item(trade_res.result_item, trade_res.result_count);
        if trade_res.villager_xp_gained > 0 {
            player.add_xp(u32::try_from(trade_res.villager_xp_gained).unwrap_or(0));
            self.pending_events
                .push(RuntimeEvent::PlayerExperienceChanged { player_uuid });
        }
        Ok(trade_res)
    }

    pub fn interact_with_entity(
        &mut self,
        player_uuid: [u8; 16],
        target_id: i32,
        item: Option<VanillaItemId>,
    ) -> Result<bool, WorldRuntimeError> {
        let (dim, held, player_eid, player_effects, dye) = {
            let p = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            (
                p.dimension,
                item.or_else(|| p.held_item_id()),
                p.entity_id,
                p.effects.clone(),
                match p.held_item() {
                    Some(stack) if item.is_none_or(|id| stack.item == id) => stack.dye_color(),
                    _ => item.and_then(dye_color_from_item),
                },
            )
        };
        if let Some(e) = self.dim_runtime(dim).entities.get(target_id)
            && matches!(
                e.type_id,
                EntityTypeId::CHEST_MINECART | EntityTypeId::HOPPER_MINECART
            )
        {
            if !self
                .players
                .get(&player_uuid)
                .is_some_and(|p| !p.spectator && distance_sq_points(p.position, e.pos) <= 36.0)
            {
                return Ok(false);
            }
            let kind = RuntimeContainerKind::StorageCart {
                id: target_id,
                hopper: e.type_id == EntityTypeId::HOPPER_MINECART,
            };
            self.close_container(player_uuid);
            let cid = self.allocate_player_container_id(player_uuid);
            if let Some(p) = self.players.get_mut(&player_uuid) {
                p.open_container = Some((cid, kind.clone(), None));
            }
            self.player_menus.insert(
                player_uuid,
                PlayerMenuSession::new(cid, self.config.seed as i32),
            );
            self.pending_events.push(RuntimeEvent::ContainerOpened {
                player_uuid,
                container_id: cid,
                kind,
                pos: None,
            });
            return Ok(true);
        }
        let seed = mob_behaviors::splitmix64(self.rng_seed ^ self.world_tick ^ (target_id as u64));
        self.rng_seed = seed;

        let mut pending_explosions = Vec::new();
        let mut pending_falling = Vec::new();
        let mut handled = false;
        let mut consume_held = false;
        let mut mount_target = false;
        let mut merchant_to_open: Option<(i32, Vec<VillagerOffer>, u8, i32, bool)> = None;
        let mut dirty_entity_id: Option<i32> = None;

        {
            let rt = match dim {
                DimensionId::Overworld => &mut self.overworld,
                DimensionId::Nether => &mut self.nether,
                DimensionId::End => &mut self.end,
            };
            // Sync player's live EffectSet into shard so Hero of the Village discount applies.
            if player_eid > 0 {
                if let Some(set) = rt.entities.entity_effects_mut(player_eid) {
                    *set = player_effects.clone();
                } else {
                    for eff in player_effects.as_slice() {
                        rt.entities.apply_effect(player_eid, *eff);
                    }
                }
            }
            // Split entity borrows via temp Vec lookup or index
            let idx = rt
                .entities
                .entities()
                .iter()
                .position(|e| e.id == target_id && !e.removed);
            if let Some(idx) = idx {
                let type_id = rt.entities.entities()[idx].type_id;
                if matches!(
                    type_id,
                    EntityTypeId::VILLAGER | EntityTypeId::WANDERING_TRADER
                ) {
                    let mut should_update_special = false;
                    if let Some(ent) = rt.entities.get_mut(target_id)
                        && let EntityKindState::Mob(ref mut brain) = ent.kind
                        && let Some(ref mut villager) = brain.villager
                    {
                        if brain.is_baby {
                            handled = true;
                        } else {
                            if (type_id == EntityTypeId::WANDERING_TRADER
                                || villager.is_wandering_trader)
                                && villager.offers.is_empty()
                            {
                                villager.offers =
                                    mob_behaviors::generate_wandering_trader_offers(seed);
                            }
                            if villager.offers.is_empty() {
                                villager.unhappy_counter = 40;
                                self.pending_events.push(RuntimeEvent::EntityEvent {
                                    dimension: dim,
                                    entity_id: target_id,
                                    status: 14,
                                });
                                handled = true;
                            } else {
                                should_update_special = true;
                            }
                        }
                    } else {
                        handled = true;
                    }
                    if should_update_special {
                        let _ = mob_behaviors::update_villager_special_prices_for_player(
                            &mut rt.entities,
                            target_id,
                            player_eid,
                        );
                        if let Some(ent) = rt.entities.get(target_id)
                            && let EntityKindState::Mob(ref brain) = ent.kind
                            && let Some(ref villager) = brain.villager
                        {
                            merchant_to_open = Some((
                                target_id,
                                villager.offers.clone(),
                                villager.level,
                                villager.xp,
                                !villager.is_wandering_trader,
                            ));
                            handled = true;
                        }
                    }
                } else if type_id == EntityTypeId::ZOMBIE_VILLAGER
                    && let Some(it) = held
                    && self.players.get(&player_uuid).is_some_and(|p| {
                        !p.spectator
                            && (p.held_item_id() == Some(it)
                                || p.slots[40].as_ref().is_some_and(|s| s.item == it))
                            && p.position
                                .iter()
                                .zip(rt.entities.entities()[idx].pos)
                                .map(|(a, b)| (a - b).powi(2))
                                .sum::<f64>()
                                <= 36.0
                    })
                    && mob_behaviors::start_cure(&mut rt.entities, target_id, player_uuid, it, seed)
                {
                    consume_held = self.players.get(&player_uuid).is_some_and(|p| !p.creative);
                    dirty_entity_id = Some(target_id);
                    handled = true;
                    self.pending_events.push(RuntimeEvent::EntityEvent {
                        dimension: dim,
                        entity_id: target_id,
                        status: 16,
                    });
                } else if type_id == EntityTypeId::SHEEP
                    && let Some(it) = held
                    && items::item_name(it) == Some("shears")
                {
                    let mut ent = rt.entities.entities()[idx].clone();
                    let mut ev = RuntimeEntityEvents {
                        dimension: dim,
                        entities: &mut rt.entities,
                        events: &mut self.pending_events,
                        pending_explosions: &mut pending_explosions,
                        pending_falling: &mut pending_falling,
                        explosions_this_tick: &mut self.explosions_this_tick,
                    };
                    if shear_sheep(&mut ent, it, &mut ev, seed) {
                        if let Some(slot) = rt.entities.get_mut(target_id) {
                            *slot = ent;
                        }
                        dirty_entity_id = Some(target_id);
                        handled = true;
                    }
                } else if type_id == EntityTypeId::PIGLIN
                    && let Some(it) = held
                    && items::item_name(it) == Some("gold_ingot")
                {
                    let mut ent = rt.entities.entities()[idx].clone();
                    let mut ev = RuntimeEntityEvents {
                        dimension: dim,
                        entities: &mut rt.entities,
                        events: &mut self.pending_events,
                        pending_explosions: &mut pending_explosions,
                        pending_falling: &mut pending_falling,
                        explosions_this_tick: &mut self.explosions_this_tick,
                    };
                    if barter_piglin_gold(&mut ent, it, &mut ev, seed).is_some() {
                        if let Some(slot) = rt.entities.get_mut(target_id) {
                            *slot = ent;
                        }
                        dirty_entity_id = Some(target_id);
                        consume_held = true;
                        handled = true;
                    }
                } else if let Some(ent) = rt.entities.get_mut(target_id) {
                    if type_id == EntityTypeId::WOLF {
                        if let Some(it) = held {
                            if tame_wolf(ent, player_uuid, it, seed) {
                                consume_held = true;
                                dirty_entity_id = Some(target_id);
                                handled = true;
                            } else if let Some(dye_idx) = dye
                                && dye_wolf_collar(ent, player_uuid, dye_idx)
                            {
                                consume_held = true;
                                dirty_entity_id = Some(target_id);
                                handled = true;
                            }
                        }
                        if !handled {
                            handled = toggle_pet_sitting(ent, player_uuid);
                            if handled {
                                dirty_entity_id = Some(target_id);
                            }
                        }
                    } else if type_id == EntityTypeId::CAT
                        && let Some(it) = held
                    {
                        if tame_cat(ent, player_uuid, it, seed) {
                            consume_held = true;
                            dirty_entity_id = Some(target_id);
                            handled = true;
                        } else {
                            handled = toggle_pet_sitting(ent, player_uuid);
                            if handled {
                                dirty_entity_id = Some(target_id);
                            }
                        }
                    } else if let EntityKindState::Minecart(mc) = &mut ent.kind
                        && mc.kind == MinecartKind::Furnace
                        && held
                            .and_then(items::item_name)
                            .is_some_and(|name| matches!(name, "coal" | "charcoal"))
                        && mc.fuel_ticks <= 28_400
                        && let Some(p) = self.players.get(&player_uuid)
                        && (p.held_item_id() == held
                            || p.slots[40].as_ref().is_some_and(|s| Some(s.item) == held))
                        && distance_sq_points(p.position, ent.pos) <= 36.0
                        && !p.spectator
                    {
                        mc.fuel_ticks += 3600;
                        ent.yaw = (-(ent.pos[0] - p.position[0]))
                            .atan2(ent.pos[2] - p.position[2])
                            .to_degrees() as f32;
                        consume_held = !p.creative;
                        handled = true;
                    } else if interact_mount(ent, player_uuid, held, seed) {
                        dirty_entity_id = Some(target_id);
                        handled = true;
                    } else if matches!(
                        ent.kind,
                        EntityKindState::Mount(_) | EntityKindState::Boat(_)
                    ) || matches!(
                        ent.kind,
                        EntityKindState::Minecart(ref mc) if mc.kind == MinecartKind::Rideable
                    ) {
                        mount_target = true;
                    }
                }
            }
        }

        if let Some(eid) = dirty_entity_id
            && let Some(ent) = self.dim_runtime_mut(dim).entities.get_mut(eid)
            && ent.data.has_dirty()
        {
            let encoded = ent.data.encode_wire_bytes(true);
            ent.data.clear_dirty();
            self.pending_events
                .push(RuntimeEvent::EntityMetadataUpdated {
                    dimension: dim,
                    entity_id: eid,
                    encoded_metadata: encoded,
                });
        }

        if let Some((villager_entity_id, offers, villager_level, villager_xp, is_normal_villager)) =
            merchant_to_open
        {
            let _ = self.close_container(player_uuid);
            let cid = self.allocate_player_container_id(player_uuid);
            let kind = RuntimeContainerKind::Merchant { villager_entity_id };
            if let Some(p) = self.players.get_mut(&player_uuid) {
                p.open_container = Some((cid, kind.clone(), None));
            }
            self.player_menus.insert(
                player_uuid,
                PlayerMenuSession::new(cid, self.config.seed as i32),
            );
            self.pending_events.push(RuntimeEvent::ContainerOpened {
                player_uuid,
                container_id: cid,
                kind,
                pos: None,
            });
            self.pending_events.push(RuntimeEvent::MerchantOpened {
                player_uuid,
                container_id: cid,
                villager_entity_id,
                offers,
                villager_level,
                villager_xp,
                show_progress: is_normal_villager,
                can_restock: is_normal_villager,
            });
            return Ok(true);
        }

        if consume_held
            && let Some(it) = held
            && let Some(p) = self.players.get(&player_uuid)
            && let Some(slot) = [usize::from(p.selected_slot.min(8)), 40]
                .into_iter()
                .find(|&i| p.slots[i].as_ref().is_some_and(|s| s.item == it))
        {
            self.consume_player_slot_one(player_uuid, slot);
        }

        if (handled || mount_target)
            && let Some(pos) = self.dim_runtime(dim).entities.get(target_id).map(|e| e.pos)
        {
            let event = if mount_target {
                "entity_mount"
            } else if held.and_then(items::item_name) == Some("shears") {
                "shear"
            } else {
                "entity_interact"
            };
            self.dim_runtime_mut(dim).redstone.player_event(
                event_position(pos),
                event,
                player_uuid,
            );
        }
        if mount_target
            && player_eid > 0
            && self
                .dim_runtime_mut(dim)
                .entities
                .mount_entity(player_eid, target_id)
                .is_ok()
        {
            let passengers = self
                .dim_runtime(dim)
                .entities
                .get(target_id)
                .map(|v| v.passenger_ids.clone())
                .unwrap_or_default();
            self.pending_events.push(RuntimeEvent::PassengersChanged {
                dimension: dim,
                vehicle_id: target_id,
                passengers,
            });
            return Ok(true);
        }
        Ok(handled)
    }

    pub fn step_player_mount_or_boat(
        &mut self,
        player_uuid: [u8; 16],
        input: RiderVehicleInput,
        paddle_left: Option<bool>,
        paddle_right: Option<bool>,
    ) -> bool {
        let Some(p) = self.players.get(&player_uuid) else {
            return false;
        };
        let dim = p.dimension;
        let player_eid = p.entity_id;
        let rt = self.dim_runtime_mut(dim);
        let vehicle_id = rt.entities.get(player_eid).and_then(|e| e.riding_entity_id);
        let Some(vid) = vehicle_id else {
            return false;
        };
        if rt
            .entities
            .boat_input(vid, player_eid, input, paddle_left.zip(paddle_right))
        {
            return true;
        }
        let Some(vehicle) = rt.entities.get_mut(vid) else {
            return false;
        };
        step_mount_control(vehicle, input)
    }

    pub fn finish_smash(&mut self, uuid: [u8; 16], hit: &combat_effects::MeleeOutcome) {
        if !hit.smash || hit.final_damage <= 0.0 {
            return;
        }
        if let Some(p) = self.players.get_mut(&uuid) {
            p.fall_distance = 0.0;
            p.velocity[1] = hit.wind_burst.map_or(0.01, f64::from);
            self.pending_events.push(RuntimeEvent::PlayerImpulse {
                player_uuid: uuid,
                velocity: p.velocity,
            });
        }
    }

    /// Spill storage carts while both the simulation counts and the runtime
    /// components are still available. Refuse removal if the entire inventory
    /// cannot be spawned, so a retry never duplicates a partial spill.
    fn mark_defeated_entity_removed(
        &mut self,
        dim: DimensionId,
        id: i32,
    ) -> Result<bool, WorldRuntimeError> {
        let rt = self.dim_runtime(dim);
        let Some(entity) = rt.entities.get(id) else {
            return Ok(false);
        };
        if let EntityKindState::Minecart(cart) = &entity.kind
            && let Some(slots) = &cart.chest_slots
        {
            let pos = entity.pos;
            let size = if cart.kind == MinecartKind::Hopper {
                5
            } else {
                27
            };
            let stacks = cart_inventory(rt, id, slots, size);
            let available = ironleaf_sim::entities::MAX_NON_PLAYER_ENTITIES_PER_SHARD
                .saturating_sub(rt.entities.non_player_count());
            if stacks.iter().flatten().count() > available {
                return Ok(false);
            }
            if stacks
                .iter()
                .flatten()
                .any(|s| !s.item.is_valid() || s.count == 0 || s.count > s.max_stack_size())
            {
                return Err(WorldRuntimeError::World(WorldError::Unavailable));
            }
            for stack in stacks.into_iter().flatten() {
                self.spawn_item_stack_entity(dim, pos, stack)?;
            }
            self.dim_runtime_mut(dim).cart_stacks.remove(&id);
        }
        let Some(entity) = self.dim_runtime_mut(dim).entities.get_mut(id) else {
            return Ok(false);
        };
        entity.health = 0.0;
        entity.removed = true;
        if entity.meta().mob {
            self.pending_events.push(RuntimeEvent::EntityEvent {
                dimension: dim,
                entity_id: id,
                status: 3,
            });
        }
        Ok(true)
    }

    /// Attacks an entity (including `EnderDragon` parts, `EndCrystal`s, or players)
    /// with live attacker/defender combat modifiers, 5-tick shield warm-up, Thorns, and Totem rescue.
    pub fn attack_entity(
        &mut self,
        player_uuid: [u8; 16],
        target_id: i32,
        damage_override: Option<f32>,
    ) -> Result<bool, WorldRuntimeError> {
        self.attack_entity_inner(player_uuid, target_id, damage_override, false)
    }

    /// A rejected target or full loot queue must not spend an item or a
    /// cooldown. Riptide already spent durability on launch.
    fn finish_entity_hit(
        &mut self,
        player_uuid: [u8; 16],
        spin: bool,
        contact: Option<combat_effects::MeleeOutcome>,
    ) {
        let Some(attacker) = self.players.get_mut(&player_uuid) else {
            return;
        };
        attacker.last_attack_tick = Some(self.world_tick);
        if let Some(hit) = contact {
            if !spin && hit.final_damage > 0. && attacker.damage_held_weapon() {
                self.pending_events
                    .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
            }
            self.finish_smash(player_uuid, &hit);
        }
    }

    fn attack_entity_inner(
        &mut self,
        player_uuid: [u8; 16],
        target_id: i32,
        damage_override: Option<f32>,
        spin: bool,
    ) -> Result<bool, WorldRuntimeError> {
        let (
            dim,
            player_eid,
            attacker_pos,
            held_item,
            melee_stats,
            attack_damage_type,
            weapon_enchants,
            ticks_since_attack,
            attacker_effects,
            on_ground,
            fall_distance,
            sprinting,
            yaw,
            pitch,
        ) = {
            let p = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            if p.health <= 0.
                || p.spectator
                || p.entity_id == target_id
                || damage_override.is_some_and(|n| !n.is_finite() || n < 0.)
            {
                return Ok(false);
            }
            let ticks_since = p.last_attack_tick.map_or(100, |t| {
                u32::try_from(self.world_tick.saturating_sub(t)).unwrap_or(u32::MAX)
            });
            let held_stack = if spin {
                p.riptide_stack.as_ref()
            } else {
                p.held_item()
            };
            let held_id = held_stack.map(|s| s.item);
            let enchants = held_stack
                .map(RuntimeItemStack::enchantments)
                .unwrap_or_default();
            (
                dim_from_player(p),
                p.entity_id,
                p.position,
                held_id,
                p.melee_stats_for(held_stack),
                held_stack.and_then(RuntimeItemStack::attack_damage_type),
                enchants,
                if spin { 100 } else { ticks_since },
                p.effects.clone(),
                p.on_ground,
                if spin || p.fall_flying {
                    0.0
                } else {
                    p.fall_distance
                },
                p.sprinting,
                p.yaw,
                p.pitch,
            )
        };
        let yaw_rad = yaw.to_radians();
        let pitch_rad = pitch.to_radians();
        let cos_p = pitch_rad.cos();
        let look_dir = [
            -yaw_rad.sin() * cos_p,
            -pitch_rad.sin(),
            yaw_rad.cos() * cos_p,
        ];
        let in_water = self.is_in_water_at(dim, attacker_pos, player_eid);
        let is_climbing = self.is_climbing_at(dim, attacker_pos);
        let has_vehicle = self
            .dim_runtime(dim)
            .entities
            .get(player_eid)
            .is_some_and(|e| e.riding_entity_id.is_some());
        let attacker_state = AttackerState {
            on_ground,
            fall_distance,
            is_climbing,
            in_water,
            is_sprinting: sprinting,
            has_vehicle,
            look_dir,
            pos: attacker_pos,
            effects: attacker_effects,
        };

        let defender_player_uuid = self
            .players
            .values()
            .find(|pl| pl.dimension == dim && pl.entity_id == target_id)
            .map(|pl| pl.uuid);

        if defender_player_uuid.is_some_and(|id| !self.can_receive_player_melee(id)) {
            return Ok(false);
        }

        let defender_snapshot: Option<(DefenderState, Vec<ArmorPieceEnchants>, u32)> =
            if let Some(def_uuid) = defender_player_uuid
                && let Some(def_pl) = self.players.get(&def_uuid)
            {
                let (armor, toughness, kb_res, armor_enchants) = player_armor_defense(def_pl);
                let dyaw = def_pl.yaw.to_radians();
                let dpitch = def_pl.pitch.to_radians();
                let dcos = dpitch.cos();
                let def_in_water = self.is_in_water_at(dim, def_pl.position, def_pl.entity_id);
                let shield_blocking = def_pl.shield_blocking
                    && def_pl.shield_disable_ticks == 0
                    && player_has_shield(def_pl);
                Some((
                    DefenderState {
                        kind: TargetKind::Normal,
                        in_water_or_rain: def_in_water
                            || (dim == DimensionId::Overworld && self.weather.is_raining()),
                        armor,
                        armor_toughness: toughness,
                        knockback_resistance: kb_res,
                        shield_blocking,
                        shield_disable_ticks: def_pl.shield_disable_ticks,
                        look_dir: [-dyaw.sin() * dcos, -dpitch.sin(), dyaw.cos() * dcos],
                        pos: def_pl.position,
                        effects: def_pl.effects.clone(),
                    },
                    armor_enchants,
                    def_pl.shield_use_ticks,
                ))
            } else {
                let rt = self.dim_runtime(dim);
                rt.entities.get(target_id).map(|ent| {
                    let kind = entity_target_kind(ent.type_id);
                    let dyaw = ent.yaw.to_radians();
                    let dpitch = ent.pitch.to_radians();
                    let dcos = dpitch.cos();
                    let effects = rt
                        .entities
                        .entity_effects(target_id)
                        .cloned()
                        .unwrap_or_default();
                    let ent_in_water = ent.in_water
                        || (dim == DimensionId::Overworld && self.weather.is_raining());
                    (
                        DefenderState {
                            kind,
                            in_water_or_rain: ent_in_water,
                            armor: entity_base_armor(ent.type_id),
                            armor_toughness: entity_base_toughness(ent.type_id),
                            knockback_resistance: if ent.type_id == EntityTypeId::IRON_GOLEM {
                                1.0
                            } else {
                                0.0
                            },
                            shield_blocking: false,
                            shield_disable_ticks: 0,
                            look_dir: [-dyaw.sin() * dcos, -dpitch.sin(), dyaw.cos() * dcos],
                            pos: ent.pos,
                            effects,
                        },
                        Vec::new(),
                        0,
                    )
                })
            };

        let outcome = defender_snapshot
            .as_ref()
            .map(|(def, armor_enchants, shield_use_ticks)| {
                let ench_refs: Vec<&[(EnchantmentId, u8)]> = armor_enchants
                    .iter()
                    .map(|(_, list)| list.as_slice())
                    .collect();
                melee_attack_with_stats(
                    &attacker_state,
                    def,
                    &ench_refs,
                    melee_stats,
                    &weapon_enchants,
                    ticks_since_attack,
                    melee_guard(
                        defender_player_uuid
                            .and_then(|uuid| self.players.get(&uuid))
                            .and_then(RuntimePlayer::blocking_item),
                        *shield_use_ticks,
                        attack_damage_type,
                        melee_stats.disable_ticks,
                    ),
                )
            });

        if damage_override.is_none()
            && outcome
                .is_some_and(|hit| !hit.final_damage.is_finite() || !hit.armor_impact.is_finite())
        {
            return Ok(false);
        }
        if damage_override.is_none()
            && let Some(out) = outcome
            && out.blocked_by_shield
        {
            if let Some(def_uuid) = defender_player_uuid
                && let Some(def_pl) = self.players.get_mut(&def_uuid)
            {
                let mut inv_changed = false;
                if out.shield_disabled_ticks > 0 {
                    def_pl.shield_disable_ticks = out.shield_disabled_ticks;
                    def_pl.shield_blocking = false;
                    def_pl.shield_use_ticks = 0;
                    if let Some((group, dur)) = def_pl
                        .item_cooldowns
                        .set_cooldown("minecraft:shield", out.shield_disabled_ticks)
                    {
                        self.pending_cooldown_notifications
                            .push(CooldownNotification {
                                player_uuid: def_uuid,
                                cooldown_group: group,
                                duration_ticks: dur,
                            });
                    }
                }
                if out.shield_durability_damage > 0 {
                    inv_changed = damage_player_shield(def_pl, out.shield_durability_damage);
                }
                if inv_changed {
                    self.pending_events
                        .push(RuntimeEvent::PlayerInventoryChanged {
                            player_uuid: def_uuid,
                        });
                }
                self.sync_player_entity_metadata(def_uuid);
            }
            if out.final_damage <= 0. {
                self.finish_entity_hit(player_uuid, spin, Some(out));
                return Ok(true);
            }
        }

        let final_dmg = damage_override
            .or_else(|| outcome.map(|o| o.final_damage))
            .unwrap_or(1.0);
        let contact = outcome.filter(|_| damage_override.is_none());
        if dim == DimensionId::End {
            let is_crystal = self
                .end
                .entities
                .get(target_id)
                .is_some_and(|e| e.type_id == EntityTypeId::END_CRYSTAL);
            if is_crystal {
                let mut ev = BufferedEntityEvents::new(DimensionId::End);
                let mut dragon_opt = self.dragon_fight.dragon.take();
                let broken = destroy_end_crystal(
                    &mut self.end.entities,
                    target_id,
                    dragon_opt.as_mut(),
                    &mut ev,
                )?;
                self.dragon_fight.dragon = dragon_opt;
                let mut explosions = Vec::new();
                let mut falling = Vec::new();
                ev.flush_into(
                    &mut self.end.entities,
                    &mut self.pending_events,
                    &mut explosions,
                    &mut falling,
                );
                for (edim, epos, power, fire, brk) in explosions {
                    let _ = self.apply_explosion(edim, epos, power, fire, brk);
                }
                if broken {
                    self.finish_entity_hit(player_uuid, spin, contact);
                    self.pending_events.push(RuntimeEvent::DragonBossBarUpdated);
                    let _ = CRYSTAL_BEAM_BREAK_DAMAGE;
                    return Ok(true);
                }
            }
            if let Some(ref dragon) = self.dragon_fight.dragon
                && dragon.entity_id == target_id
            {
                let mut ev = BufferedEntityEvents::new(DimensionId::End);
                let mut dragon_opt = self.dragon_fight.dragon.take();
                if let Some(ref mut d_state) = dragon_opt
                    && let Some(dragon_ent) = self.end.entities.get_mut(target_id)
                {
                    d_state.hurt_part(
                        dragon_ent,
                        EnderDragonPartKind::Head,
                        final_dmg,
                        false,
                        &mut ev,
                    );
                    self.dragon_fight
                        .boss_event
                        .set_health(dragon_ent.health, dragon_ent.max_health);
                }
                self.dragon_fight.dragon = dragon_opt;
                let mut explosions = Vec::new();
                let mut falling = Vec::new();
                ev.flush_into(
                    &mut self.end.entities,
                    &mut self.pending_events,
                    &mut explosions,
                    &mut falling,
                );
                self.finish_entity_hit(player_uuid, spin, contact);
                self.pending_events.push(RuntimeEvent::DragonBossBarUpdated);
                return Ok(true);
            }
        }

        if let Some(def_uuid) = defender_player_uuid {
            self.finish_entity_hit(player_uuid, spin, contact);
            self.apply_resolved_melee(
                def_uuid,
                final_dmg,
                contact.map_or(0., |hit| hit.armor_impact),
            )?;
            if final_dmg > 0. {
                self.pending_events.push(RuntimeEvent::PlayerVitalsChanged {
                    player_uuid: def_uuid,
                });
            }
            if let Some(ent) = self.dim_runtime_mut(dim).entities.get_mut(target_id)
                && let Some(out) = outcome
            {
                if out.knockback_strength > 0.0 {
                    let dx = ent.pos[0] - attacker_state.pos[0];
                    let dz = ent.pos[2] - attacker_state.pos[2];
                    let len = (dx * dx + dz * dz).sqrt().max(1e-4);
                    let kb = f64::from(out.knockback_strength);
                    ent.vel[0] += (dx / len) * 0.4 * kb;
                    ent.vel[1] = ent.vel[1].max(0.36);
                    ent.vel[2] += (dz / len) * 0.4 * kb;
                }
                if out.fire_ticks > 0 {
                    let fire_i16 = i16::try_from(out.fire_ticks).unwrap_or(i16::MAX);
                    ent.fire_ticks = ent.fire_ticks.max(fire_i16);
                }
            }
            self.apply_thorns_retaliation(
                player_uuid,
                Some(def_uuid),
                target_id,
                final_dmg,
                defender_snapshot.as_ref().map(|(_, e, _)| e.as_slice()),
            );
            self.pending_events.push(RuntimeEvent::EntityEvent {
                dimension: dim,
                entity_id: target_id,
                status: 2,
            });
            return Ok(true);
        }

        // Roll the entire award before a lethal hit. At saturation leave
        // the target and the RNG intact rather than paying out a prefix.
        let mut rewards = Vec::new();
        let mut xp = 0;
        let mut seed = self.rng_seed;
        let rt = self.dim_runtime(dim);
        if self.rule_bool("mob_drops")
            && let Some(ent) = rt.entities.get(target_id)
            && ent.health <= final_dmg
            && let Some(meta) = entity_meta(ent.type_id)
        {
            let ent_type = ent.type_id;
            let mut mob_loot = LootContext {
                entity_vehicle: ent
                    .riding_entity_id
                    .and_then(|id| rt.entities.get(id))
                    .and_then(|e| entity_meta(e.type_id))
                    .map(|m| m.name),
                ..LootContext::default()
            };
            mob_loot.entity_on_fire =
                ent.fire_ticks > 0 || outcome.is_some_and(|hit| hit.fire_ticks > 0);
            if let EntityKindState::Mob(brain) = &ent.kind {
                mob_loot.sheep_color = [
                    "white",
                    "orange",
                    "magenta",
                    "light_blue",
                    "yellow",
                    "lime",
                    "pink",
                    "gray",
                    "light_gray",
                    "cyan",
                    "purple",
                    "blue",
                    "brown",
                    "green",
                    "red",
                    "black",
                ]
                .get(usize::from(brain.wool_color))
                .copied();
                mob_loot.sheep_sheared = brain.sheared;
                mob_loot.entity_is_baby = brain.is_baby;
                mob_loot.entity_variant = match ent_type {
                    EntityTypeId::CHICKEN => match ent.data.get(data_idx::CHICKEN_VARIANT) {
                        Some(EntityDataValue::Variant { id: 1, .. }) => Some("chicken:cold"),
                        Some(EntityDataValue::Variant { id: 2, .. }) => Some("chicken:warm"),
                        _ => Some("chicken:temperate"),
                    },
                    EntityTypeId::MOOSHROOM => Some(
                        if ent.data.entries().iter().any(
                            |entry| matches!(&entry.value,EntityDataValue::String(v) if v=="brown"),
                        ) {
                            "mooshroom:brown"
                        } else {
                            "mooshroom:red"
                        },
                    ),
                    _ => None,
                };
                mob_loot.cube_mob_size = brain.slime_size;
            }
            let table_name = format!("entities/{}", meta.name);
            seed =
                mob_behaviors::splitmix64(self.rng_seed ^ (u64::try_from(target_id).unwrap_or(0)));
            let mut rng = SplitMixLootRng::new(seed);
            let looting = weapon_enchants
                .iter()
                .find(|&&(id, _)| id == EnchantmentId::LOOTING)
                .map_or(0, |&(_, lvl)| lvl);
            let ctx = LootContext {
                looting_level: looting,
                killed_by_player: true,
                entity_type: Some(meta.name),
                in_open_water: ent.in_water,
                tool: held_item,
                attacker_smelts_loot: weapon_enchants
                    .iter()
                    .any(|&(e, l)| e == EnchantmentId::FIRE_ASPECT && l > 0),
                tool_enchantments: weapon_enchants.clone(),
                luck: attacker_state.effects.luck_bonus(),
                ..mob_loot
            };
            if let Some(drops) = evaluate_loot_table_by_name(&table_name, &ctx, &mut rng) {
                rewards.extend(
                    drops
                        .iter()
                        .filter(|d| d.count > 0 && d.item.is_valid())
                        .map(runtime_stack_from_loot_drop),
                );
            }
            xp = match meta.category {
                EntityCategory::Misc => 0,
                EntityCategory::Monster => 5,
                _ => 2,
            };
        }
        let reserved = rewards.len() + usize::from(xp > 0);
        if reserved != 0
            && self
                .dim_runtime_mut(dim)
                .entities
                .reserve_loot(reserved)
                .is_err()
        {
            return Ok(false);
        }
        let mut hit_info = None;
        {
            let rt = self.dim_runtime_mut(dim);
            let mut sweep_hits = Vec::new();
            if let Some(ent) = rt.entities.get_mut(target_id) {
                let ent_pos = ent.pos;
                if final_dmg > 0.0 {
                    ent.health = (ent.health - final_dmg).max(0.0);
                    ent.data.set_health(ent.health);
                }
                if let Some(out) = outcome {
                    if out.knockback_strength > 0.0 {
                        let dx = ent.pos[0] - attacker_state.pos[0];
                        let dz = ent.pos[2] - attacker_state.pos[2];
                        let len = (dx * dx + dz * dz).sqrt().max(1e-4);
                        let kb = f64::from(out.knockback_strength);
                        ent.vel[0] += (dx / len) * 0.4 * kb;
                        ent.vel[1] = ent.vel[1].max(0.36);
                        ent.vel[2] += (dz / len) * 0.4 * kb;
                    }
                    if out.fire_ticks > 0 {
                        let fire_i16 = i16::try_from(out.fire_ticks).unwrap_or(i16::MAX);
                        ent.fire_ticks = ent.fire_ticks.max(fire_i16);
                    }
                }
                if let EntityKindState::Mob(ref mut brain) = ent.kind
                    && let Some(ref mut v) = brain.villager
                {
                    brain.panic_ticks = brain.panic_ticks.max(60);
                    record_gossip(v, player_uuid, GossipKind::MajorNegative, 25);
                }
                let died = ent.health <= 0.0;
                if let Some(out) = outcome
                    && out.sweep
                    && out.sweep_damage > 0.0
                {
                    sweep_hits.push((ent_pos, out.sweep_damage));
                }
                hit_info = Some((died, ent_pos));
            }
            let removed = if matches!(hit_info, Some((true, ..))) {
                self.mark_defeated_entity_removed(dim, target_id)
            } else {
                Ok(true)
            };
            self.dim_runtime_mut(dim).entities.release_loot(reserved);
            if !removed? {
                return Ok(false);
            }
            if let Some((true, pos)) = hit_info {
                self.rng_seed = seed;
                for stack in rewards {
                    self.spawn_item_stack_entity(dim, pos, stack)?;
                }
                let source = BlockPos {
                    x: pos[0].floor() as i32,
                    y: pos[1].floor() as i32,
                    z: pos[2].floor() as i32,
                };
                if xp > 0
                    && !self
                        .dim_runtime_mut(dim)
                        .redstone
                        .absorb_experience(source, xp)
                {
                    self.spawn_loot_xp(dim, pos, u32::from(xp))?;
                }
            }
            let rt = self.dim_runtime_mut(dim);
            let mut sweep_deaths = Vec::new();
            for (center_pos, sweep_dmg) in sweep_hits {
                for other in rt.entities.entities_mut() {
                    if other.removed
                        || other.id == target_id
                        || other.id == player_eid
                        || other.type_id == EntityTypeId::PLAYER
                        || other.type_id == EntityTypeId::ITEM
                        || other.type_id == EntityTypeId::EXPERIENCE_ORB
                    {
                        continue;
                    }
                    let dx = other.pos[0] - center_pos[0];
                    let dy = (other.pos[1] - center_pos[1]).abs();
                    let dz = other.pos[2] - center_pos[2];
                    if dx * dx + dz * dz <= 1.0 && dy <= 0.25 {
                        other.health = (other.health - sweep_dmg).max(0.0);
                        other.data.set_health(other.health);
                        if other.health <= 0.0 {
                            sweep_deaths.push(other.id);
                        }
                    }
                }
            }
            for dead_id in sweep_deaths {
                if !self.mark_defeated_entity_removed(dim, dead_id)? {
                    continue;
                }
                self.pending_events.push(RuntimeEvent::EntityRemoved {
                    dimension: dim,
                    entity_id: dead_id,
                });
            }
        }

        if let Some((died, ent_pos)) = hit_info {
            self.finish_entity_hit(player_uuid, spin, contact);
            if !died
                && let Some(ent) = self.dim_runtime_mut(dim).entities.get_mut(target_id)
                && ent.data.has_dirty()
            {
                let encoded = ent.data.encode_wire_bytes(true);
                ent.data.clear_dirty();
                self.pending_events
                    .push(RuntimeEvent::EntityMetadataUpdated {
                        dimension: dim,
                        entity_id: target_id,
                        encoded_metadata: encoded,
                    });
            }
            self.pending_events.push(RuntimeEvent::EntityEvent {
                dimension: dim,
                entity_id: target_id,
                status: 2,
            });
            let source = BlockPos {
                x: ent_pos[0].floor() as i32,
                y: ent_pos[1].floor() as i32,
                z: ent_pos[2].floor() as i32,
            };
            self.dim_runtime_mut(dim).redstone.player_event(
                source,
                if died { "entity_die" } else { "entity_damage" },
                player_uuid,
            );
            if died {
                self.pending_events.push(RuntimeEvent::EntityRemoved {
                    dimension: dim,
                    entity_id: target_id,
                });
            }
            self.apply_thorns_retaliation(
                player_uuid,
                None,
                target_id,
                final_dmg,
                defender_snapshot.as_ref().map(|(_, e, _)| e.as_slice()),
            );
            let _ = SHIELD_AXE_DISABLE_TICKS;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn admit_or_get_player(&mut self, uuid: [u8; 16], username: String) -> &RuntimePlayer {
        if let Some(existing) = self.players.get_mut(&uuid) {
            if existing.username.is_empty() && !username.is_empty() {
                existing.username = username;
            }
        } else {
            let spawn = self.default_spawn_pos;
            let dim = self.default_spawn_dim;
            let eid = self.dim_runtime_mut(dim).entities.spawn_player(
                uuid,
                dim,
                [
                    f64::from(spawn.x) + 0.5,
                    f64::from(spawn.y),
                    f64::from(spawn.z) + 0.5,
                ],
            );
            let mut player = RuntimePlayer::new(uuid, username, eid, spawn);
            player.dimension = dim;
            self.players.insert(uuid, player);
        }
        self.sync_player_entity_metadata(uuid);
        self.players
            .entry(uuid)
            .or_insert_with(|| RuntimePlayer::new(uuid, String::new(), 1, self.default_spawn_pos))
    }

    pub fn restore_player_v3(
        &mut self,
        stored: &StoredPlayerV3,
        username: String,
    ) -> &RuntimePlayer {
        let dim = DimensionId::from_key(&stored.dimension_key).unwrap_or(DimensionId::Overworld);
        if let Some(old) = self.players.remove(&stored.player_uuid) {
            self.dim_runtime_mut(old.dimension)
                .entities
                .remove_entity(old.entity_id);
        }
        let eid = self.dim_runtime_mut(dim).entities.spawn_player(
            stored.player_uuid,
            dim,
            stored.position,
        );
        let player = RuntimePlayer::from_stored_v3(stored, username, eid);
        self.players.insert(stored.player_uuid, player);
        self.sync_player_entity_metadata(stored.player_uuid);
        self.players.entry(stored.player_uuid).or_insert_with(|| {
            RuntimePlayer::new(
                stored.player_uuid,
                String::new(),
                eid,
                self.default_spawn_pos,
            )
        })
    }

    pub fn player_game_event(&mut self, uuid: [u8; 16], name: &str) {
        if let Some(p) = self.players.get(&uuid).filter(|p| !p.spectator) {
            let (dim, pos) = (p.dimension, event_position(p.position));
            self.dim_runtime_mut(dim)
                .redstone
                .player_event(pos, name, uuid);
        }
    }

    pub fn remove_player(&mut self, uuid: [u8; 16]) -> Option<StoredPlayerV3> {
        let _ = self.close_container(uuid);
        let player = self.players.remove(&uuid)?;
        self.dim_runtime_mut(player.dimension)
            .entities
            .remove_entity(player.entity_id);
        Some(player.to_stored_v3())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_player_movement(
        &mut self,
        uuid: [u8; 16],
        position: [f64; 3],
        yaw: f32,
        pitch: f32,
        on_ground: bool,
        crouching: Option<bool>,
        sprinting: Option<bool>,
    ) {
        let Some((dim, eid, pose)) = self.players.get_mut(&uuid).map(|p| {
            let old_y = p.position[1];
            if on_ground {
                p.fall_distance = 0.0;
            } else if position[1] < old_y {
                p.fall_distance += (old_y - position[1]) as f32;
            }
            p.position = position;
            p.first_good_pos = position;
            p.yaw = yaw;
            p.pitch = pitch;
            p.on_ground = on_ground;
            if let Some(c) = crouching {
                p.crouching = c;
            }
            if let Some(s) = sprinting {
                p.sprinting = s;
            }
            p.pose = resolve_player_pose(p.sleeping, p.fall_flying, p.crouching, false);
            p.eye_height = eye_height_for_pose(p.pose);
            (p.dimension, p.entity_id, p.pose)
        }) else {
            return;
        };
        if let Some(ent) = self.dim_runtime_mut(dim).entities.get_mut(eid) {
            ent.pos = position;
            ent.yaw = yaw;
            ent.pitch = pitch;
            ent.on_ground = on_ground;
            ent.pose = pose;
            ent.data.set_pose(pose);
        }
    }

    pub fn set_client_loaded(&mut self, uuid: [u8; 16]) -> bool {
        let Some(p) = self.players.get_mut(&uuid) else {
            return false;
        };
        p.waiting_for_respawn = false;
        p.client_load_timeout_ticks = 0;
        p.has_client_loaded = true;
        true
    }

    pub fn on_client_tick_end(&mut self, uuid: [u8; 16]) -> bool {
        let Some(p) = self.players.get_mut(&uuid) else {
            return false;
        };
        if !p.received_movement_this_tick {
            p.velocity = [0.0; 3];
        }
        p.received_movement_this_tick = false;
        p.received_position_this_tick = false;
        p.first_good_pos = p.position;
        true
    }

    pub fn set_player_fall_flying(
        &mut self,
        uuid: [u8; 16],
        fall_flying: bool,
    ) -> Result<bool, WorldRuntimeError> {
        let (dim, eid, pose, enabled) = {
            let p = self
                .players
                .get_mut(&uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            let has_elytra = p.slots[36..40]
                .iter()
                .flatten()
                .any(RuntimeItemStack::can_glide);
            let next = fall_flying && !p.on_ground && has_elytra;
            p.fall_flying = next;
            p.pose = resolve_player_pose(p.sleeping, p.fall_flying, p.crouching, false);
            p.eye_height = eye_height_for_pose(p.pose);
            (p.dimension, p.entity_id, p.pose, next)
        };
        if let Some(ent) = self.dim_runtime_mut(dim).entities.get_mut(eid) {
            ent.pose = pose;
            ent.data.set_pose(pose);
        }
        self.sync_player_entity_metadata(uuid);
        Ok(enabled)
    }

    pub fn stop_player_sleeping(&mut self, uuid: [u8; 16]) -> Result<bool, WorldRuntimeError> {
        let (dim, eid, was_sleeping, sleep_pos, pose) = {
            let p = self
                .players
                .get_mut(&uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            let was = p.sleeping;
            let sp = p.sleep_pos.take();
            p.sleeping = false;
            p.pose = resolve_player_pose(false, p.fall_flying, p.crouching, false);
            p.eye_height = eye_height_for_pose(p.pose);
            (p.dimension, p.entity_id, was, sp, p.pose)
        };
        if let Some(bp) = sleep_pos
            && let Ok(st) = self.get_block(dim, bp)
            && block_name(st).is_some_and(|n| n.ends_with("_bed"))
            && let Some(unoccupied) = with_property(st, "occupied", "false")
        {
            let _ = self.set_block(dim, bp, unoccupied);
        }
        if let Some(ent) = self.dim_runtime_mut(dim).entities.get_mut(eid) {
            ent.pose = pose;
            ent.data.set_pose(pose);
        }
        self.sync_player_entity_metadata(uuid);
        Ok(was_sleeping)
    }

    fn should_skip_night_from_sleeping(&self) -> bool {
        let pct = self.gamerules.rule_i32("players_sleeping_percentage");
        if pct < 0 {
            return false;
        }
        let ow_players: Vec<&RuntimePlayer> = self
            .players
            .values()
            .filter(|p| p.dimension == DimensionId::Overworld && !p.spectator)
            .collect();
        if ow_players.is_empty() {
            return false;
        }
        let sleeping_count = ow_players.iter().filter(|p| p.sleeping).count();
        if sleeping_count == 0 {
            return false;
        }
        if pct == 0 {
            return true;
        }
        let needed = (ow_players.len() as i64 * i64::from(pct) + 99) / 100;
        (sleeping_count as i64) >= needed.max(1)
    }

    /// Validates and applies a player move against MC 26.3 `ServerGamePacketListenerImpl.handleMovePlayer`:
    /// finite-coord check, `clampHorizontal`/`clampVertical`, speed cap (`100.0` / `300.0` blocks²/tick),
    /// solid-block AABB collision (`moved_wrongly`), `above_ground_ticks > 80` anti-fly kick,
    /// exhaustion (`sprint` 0.1/m, `swim` 0.01/m, `jump` 0.05 / `sprint-jump` 0.2), and pose eye height.
    #[allow(clippy::too_many_arguments)]
    pub fn validate_and_apply_player_move(
        &mut self,
        uuid: [u8; 16],
        position: [f64; 3],
        yaw: f32,
        pitch: f32,
        on_ground: bool,
        crouching: Option<bool>,
        sprinting: Option<bool>,
    ) -> MoveOutcome {
        let Some(p_snap) = self.players.get(&uuid).map(|p| {
            (
                p.dimension,
                p.entity_id,
                p.position,
                p.velocity,
                p.yaw,
                p.pitch,
                p.on_ground,
                p.crouching,
                p.sprinting,
                p.creative,
                p.spectator,
                p.allow_flight,
                p.fall_flying,
                p.sleeping,
                p.has_client_loaded,
                p.first_good_pos,
                p.effects.has(EffectId::LEVITATION),
                p.eye_height,
            )
        }) else {
            return MoveOutcome {
                contact: MoveContact::Clear,
                accepted: false,
                rubber_band: None,
                kick_flying: false,
            };
        };
        let (
            dim,
            eid,
            old_pos,
            old_vel,
            old_yaw,
            old_pitch,
            old_on_ground,
            old_crouch,
            old_sprint,
            creative,
            spectator,
            allow_flight,
            fall_flying,
            sleeping,
            has_client_loaded,
            first_good_pos,
            has_levitation,
            _,
        ) = p_snap;

        if !position[0].is_finite()
            || !position[1].is_finite()
            || !position[2].is_finite()
            || !yaw.is_finite()
            || !pitch.is_finite()
        {
            return MoveOutcome {
                contact: MoveContact::Clear,
                accepted: false,
                rubber_band: Some((old_pos, old_yaw, old_pitch)),
                kick_flying: false,
            };
        }

        if !has_client_loaded {
            return MoveOutcome {
                contact: MoveContact::Clear,
                accepted: false,
                rubber_band: None,
                kick_flying: false,
            };
        }

        let target_x = position[0].clamp(-30_000_000.0, 30_000_000.0);
        let target_y = position[1].clamp(-20_000_000.0, 20_000_000.0);
        let target_z = position[2].clamp(-30_000_000.0, 30_000_000.0);
        let target_yaw = wrap_degrees_f32(yaw);
        let target_pitch = wrap_degrees_f32(pitch);

        if let Some(p) = self.players.get_mut(&uuid) {
            p.received_position_this_tick = true;
            p.received_movement_this_tick = true;
        }

        if sleeping {
            let dx = target_x - old_pos[0];
            let dy = target_y - old_pos[1];
            let dz = target_z - old_pos[2];
            if dx * dx + dy * dy + dz * dz > 1.0 {
                return MoveOutcome {
                    contact: MoveContact::Clear,
                    accepted: false,
                    rubber_band: Some((old_pos, target_yaw, target_pitch)),
                    kick_flying: false,
                };
            }
            if let Some(p) = self.players.get_mut(&uuid) {
                p.yaw = target_yaw;
                p.pitch = target_pitch;
            }
            return MoveOutcome {
                contact: MoveContact::Clear,
                accepted: true,
                rubber_band: None,
                kick_flying: false,
            };
        }

        let check_movement = self.gamerules.rule_bool("player_movement_check")
            && (!fall_flying || self.gamerules.rule_bool("elytra_movement_check"));
        if check_movement && !creative && !spectator {
            let fdx = target_x - first_good_pos[0];
            let fdy = target_y - first_good_pos[1];
            let fdz = target_z - first_good_pos[2];
            let moved_sq = fdx * fdx + fdy * fdy + fdz * fdz;
            let expected_sq =
                old_vel[0] * old_vel[0] + old_vel[1] * old_vel[1] + old_vel[2] * old_vel[2];
            let max_sq = if fall_flying { 300.0 } else { 100.0 };
            if moved_sq - expected_sq > max_sq {
                return MoveOutcome {
                    contact: MoveContact::Clear,
                    accepted: false,
                    rubber_band: Some((old_pos, old_yaw, old_pitch)),
                    kick_flying: false,
                };
            }
        }

        let next_crouch = crouching.unwrap_or(old_crouch);
        let next_sprint = sprinting.unwrap_or(old_sprint);
        let next_fall_flying = fall_flying && !on_ground;
        let in_water = self.is_in_water_at(dim, [target_x, target_y, target_z], eid);
        let swimming = in_water && next_sprint;
        let spinning = self.players.get(&uuid).is_some_and(|p| p.riptide_ticks > 0);
        let next_pose = if spinning {
            EntityPose::SpinAttack
        } else {
            resolve_player_pose(sleeping, next_fall_flying, next_crouch, swimming)
        };
        let next_height = collision_height_for_pose(next_pose);
        let contact = if spectator {
            MoveContact::Clear
        } else {
            self.player_move_contact(dim, old_pos, [target_x, target_y, target_z], next_height)
        };
        if matches!(
            contact,
            MoveContact::Block(..) | MoveContact::EntityOrBorder
        ) {
            return MoveOutcome {
                contact,
                accepted: false,
                rubber_band: Some((old_pos, target_yaw, target_pitch)),
                kick_flying: false,
            };
        }

        let dx = target_x - old_pos[0];
        let dy = target_y - old_pos[1];
        let dz = target_z - old_pos[2];
        let is_climbing = self.is_climbing_at(dim, [target_x, target_y, target_z]);
        let no_blocks_around =
            self.no_solid_blocks_around_player(dim, [target_x, target_y, target_z], next_height);

        let mut landing_distance = 0.0_f32;
        let (pose, kick_flying) = if let Some(p) = self.players.get_mut(&uuid) {
            p.position = [target_x, target_y, target_z];
            p.velocity = [dx, dy, dz];
            p.yaw = target_yaw;
            p.pitch = target_pitch;
            p.on_ground = on_ground;
            p.crouching = next_crouch;
            p.sprinting = next_sprint;
            p.fall_flying = next_fall_flying;
            p.pose = next_pose;
            p.eye_height = eye_height_for_pose(next_pose);

            // Include the final downward segment of the landing packet.
            // Accumulate only real descents. A teleport resets the tracker.
            if in_water || is_climbing || p.effects.has(EffectId::SLOW_FALLING) {
                p.fall_distance = 0.;
            } else {
                if dy < 0. {
                    p.fall_distance += (-dy) as f32;
                }
                if on_ground {
                    landing_distance = std::mem::take(&mut p.fall_distance);
                }
            }

            if dy > 0.0 {
                if old_on_ground && !on_ground && !creative && !spectator {
                    let jump_ex = if p.sprinting { 0.2 } else { 0.05 };
                    p.exhaustion = (p.exhaustion + jump_ex).min(40.0);
                }
                p.fall_distance = 0.0;
            }

            if !creative && !spectator {
                let horiz_dist = (dx * dx + dz * dz).sqrt();
                let total_dist = (dx * dx + dy * dy + dz * dz).sqrt();
                if in_water && total_dist > 0.0 {
                    p.exhaustion = (p.exhaustion + 0.01 * total_dist as f32).min(40.0);
                } else if on_ground && p.sprinting && horiz_dist > 0.0 {
                    p.exhaustion = (p.exhaustion + 0.1 * horiz_dist as f32).min(40.0);
                }
            }

            let is_floating = dy >= -0.03125
                && !on_ground
                && !spectator
                && !allow_flight
                && !creative
                && !p.fall_flying
                && !p.sleeping
                && !has_levitation
                && no_blocks_around;
            p.client_is_floating = is_floating;
            if is_floating {
                p.above_ground_ticks = p.above_ground_ticks.saturating_add(1);
            } else {
                p.above_ground_ticks = 0;
            }
            p.floating_checked_this_tick = true;
            (p.pose, p.above_ground_ticks > 80)
        } else {
            (EntityPose::Standing, false)
        };

        if let Some(ent) = self.dim_runtime_mut(dim).entities.get_mut(eid) {
            ent.pos = [target_x, target_y, target_z];
            ent.vel = [dx, dy, dz];
            ent.yaw = target_yaw;
            ent.pitch = target_pitch;
            ent.on_ground = on_ground;
            ent.pose = pose;
            ent.data.set_pose(pose);
        }

        if spinning {
            self.check_spin_impact(uuid, old_pos);
        }
        if !spectator
            && !self.players.get(&uuid).is_some_and(|p| p.crouching)
            && (dx * dx + dz * dz > 0.01 || (on_ground && !old_on_ground))
        {
            let pos = BlockPos {
                x: target_x.floor() as i32,
                y: target_y.floor() as i32,
                z: target_z.floor() as i32,
            };
            if !self
                .get_block(
                    dim,
                    BlockPos {
                        y: pos.y - 1,
                        ..pos
                    },
                )
                .is_ok_and(|state| ironleaf_model::tags::has_block_tag(state, "dampens_vibrations"))
            {
                self.dim_runtime_mut(dim).redstone.player_event(
                    pos,
                    if in_water {
                        "swim"
                    } else if !old_on_ground {
                        "hit_ground"
                    } else {
                        "step"
                    },
                    uuid,
                );
            }
        }
        if landing_distance > 3.0 {
            let _ = self.apply_landing(uuid, landing_distance);
        }

        MoveOutcome {
            contact,
            accepted: true,
            rubber_band: None,
            kick_flying,
        }
    }

    /// Single landing policy for validated moves and direct host intents.
    pub fn apply_landing(
        &mut self,
        uuid: [u8; 16],
        distance: f32,
    ) -> Result<f32, WorldRuntimeError> {
        let p = self
            .players
            .get(&uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        if !distance.is_finite()
            || p.creative
            || p.spectator
            || p.effects.has(EffectId::SLOW_FALLING)
            || self.is_in_water_at(p.dimension, p.position, p.entity_id)
            || self.is_climbing_at(p.dimension, p.position)
        {
            return Ok(0.);
        }
        let jump_bonus = p
            .effects
            .amplifier(EffectId::JUMP_BOOST)
            .map_or(0.0, |a| f32::from(a.saturating_add(1)));
        let ground = BlockPos {
            x: p.position[0].floor() as i32,
            y: (p.position[1] - 0.01).floor() as i32,
            z: p.position[2].floor() as i32,
        };
        let Ok(state) = self.get_block(p.dimension, ground) else {
            return Ok(0.);
        };
        let multiplier = match block_name(state).unwrap_or("") {
            "water" | "powder_snow" | "cobweb" => 0.,
            "slime_block" if !p.crouching => 0.,
            "hay_block" | "honey_block" => 0.2,
            name if name.ends_with("_bed") => 0.5,
            _ => 1.,
        };
        // Suppress only roundoff introduced by accumulating f32 deltas.
        let damage = ((distance - 3. - jump_bonus - 0.00001) * multiplier).ceil();
        self.apply_player_damage(uuid, damage, DamageKind::Fall, None)
    }

    fn player_move_contact(
        &self,
        dim: DimensionId,
        old_pos: [f64; 3],
        new_pos: [f64; 3],
        height: f64,
    ) -> MoveContact {
        let eps = 1.0e-5_f64;
        let half = 0.3_f64;
        let old_box = [
            old_pos[0] - half + eps,
            old_pos[1] + eps,
            old_pos[2] - half + eps,
            old_pos[0] + half - eps,
            old_pos[1] + height - eps,
            old_pos[2] + half - eps,
        ];
        let new_box = [
            new_pos[0] - half + eps,
            new_pos[1] + eps,
            new_pos[2] - half + eps,
            new_pos[0] + half - eps,
            new_pos[1] + height - eps,
            new_pos[2] + half - eps,
        ];
        let bounds = |b: [f64; 6]| ironleaf_sim::entities::EntityAabb {
            min: [b[0], b[1], b[2]],
            max: [b[3], b[4], b[5]],
        };
        if [0, 2]
            .into_iter()
            .any(|i| new_box[i] < -29_999_984.0 || new_box[i + 3] > 29_999_984.0)
            || self.dim_runtime(dim).entities.entities().iter().any(|e| {
                e.is_hard_collider()
                    && e.aabb().intersects(&bounds(new_box))
                    && !e.aabb().intersects(&bounds(old_box))
            })
        {
            return MoveContact::EntityOrBorder;
        }
        let mut contact = MoveContact::Clear;
        let min_bx = new_box[0].floor() as i32;
        let max_bx = new_box[3].floor() as i32;
        let min_by = new_box[1].floor() as i32;
        let max_by = new_box[4].floor() as i32;
        let min_bz = new_box[2].floor() as i32;
        let max_bz = new_box[5].floor() as i32;
        for by in min_by..=max_by {
            for bz in min_bz..=max_bz {
                for bx in min_bx..=max_bx {
                    let bpos = BlockPos {
                        x: bx,
                        y: by,
                        z: bz,
                    };
                    let Ok(st) = self.get_block(dim, bpos) else {
                        continue;
                    };
                    let shapes = blocks::collision_shapes(st);
                    if shapes.is_empty() {
                        continue;
                    }
                    for &sidx in shapes {
                        let Some(sb) = blocks::shape_box(sidx) else {
                            continue;
                        };
                        let bmin = [
                            f64::from(bx) + f64::from(sb.min[0]),
                            f64::from(by) + f64::from(sb.min[1]),
                            f64::from(bz) + f64::from(sb.min[2]),
                        ];
                        let bmax = [
                            f64::from(bx) + f64::from(sb.max[0]),
                            f64::from(by) + f64::from(sb.max[1]),
                            f64::from(bz) + f64::from(sb.max[2]),
                        ];
                        let hits_new = new_box[0] < bmax[0]
                            && new_box[3] > bmin[0]
                            && new_box[1] < bmax[1]
                            && new_box[4] > bmin[1]
                            && new_box[2] < bmax[2]
                            && new_box[5] > bmin[2];
                        if !hits_new {
                            continue;
                        }
                        let hits_old = old_box[0] < bmax[0]
                            && old_box[3] > bmin[0]
                            && old_box[1] < bmax[1]
                            && old_box[4] > bmin[1]
                            && old_box[2] < bmax[2]
                            && old_box[5] > bmin[2];
                        // A descending player may clip the lip of a full cube
                        // while moving away. On consecutive steps the player
                        // can still be airborne over the next edge. Require a
                        // crossing from above and decreasing horizontal overlap.
                        const LIP: f64 = 1.0 / 16.0;
                        let overlap = |p: [f64; 3]| {
                            (p[0] + half - bmin[0])
                                .min(bmax[0] - p[0] + half)
                                .min(p[2] + half - bmin[2])
                                .min(bmax[2] - p[2] + half)
                        };
                        let old_depth = overlap(old_pos);
                        let new_depth = overlap(new_pos);
                        if hits_old {
                            // Do not allow a tolerated overlap to become a
                            // route deeper into the same wall on the next move.
                            if old_depth <= LIP + eps && new_depth > old_depth + eps {
                                return MoveContact::Block(bpos, st);
                            }
                            continue;
                        }
                        let drop = old_pos[1] - new_pos[1];
                        if sb.min == [0.0; 3]
                            && sb.max == [1.0; 3]
                            && old_pos[1] >= bmax[1] - eps
                            && drop > 0.0
                            && drop <= 1.0 + eps
                            && new_depth <= LIP
                            && old_depth > new_depth + eps
                        {
                            contact = MoveContact::DepartingEdge;
                            continue;
                        }
                        return MoveContact::Block(bpos, st);
                    }
                }
            }
        }
        contact
    }

    fn no_solid_blocks_around_player(&self, dim: DimensionId, pos: [f64; 3], height: f64) -> bool {
        let half = 0.3_f64 + 0.0625;
        let min_x = pos[0] - half;
        let max_x = pos[0] + half;
        let min_y = pos[1] - 0.55;
        let max_y = pos[1] + height + 0.0625;
        let min_z = pos[2] - half;
        let max_z = pos[2] + half;
        for by in (min_y.floor() as i32)..=(max_y.floor() as i32) {
            for bz in (min_z.floor() as i32)..=(max_z.floor() as i32) {
                for bx in (min_x.floor() as i32)..=(max_x.floor() as i32) {
                    if let Ok(st) = self.get_block(
                        dim,
                        BlockPos {
                            x: bx,
                            y: by,
                            z: bz,
                        },
                    ) && !blocks::is_air(st)
                    {
                        return false;
                    }
                }
            }
        }
        true
    }

    pub fn set_item_cooldown(
        &mut self,
        player_uuid: [u8; 16],
        item_or_group: &str,
        ticks: u32,
    ) -> Result<(), WorldRuntimeError> {
        let p = self
            .players
            .get_mut(&player_uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        if let Some((cooldown_group, duration_ticks)) =
            p.item_cooldowns.set_cooldown(item_or_group, ticks)
        {
            self.pending_cooldown_notifications
                .push(CooldownNotification {
                    player_uuid,
                    cooldown_group,
                    duration_ticks,
                });
        }
        Ok(())
    }

    pub fn trigger_default_item_cooldown(
        &mut self,
        player_uuid: [u8; 16],
        item: VanillaItemId,
    ) -> Result<u32, WorldRuntimeError> {
        let ticks = ItemCooldowns::default_duration_for_item(item);
        if ticks == 0 {
            return Ok(0);
        }
        let name = items::item_name(item).ok_or(WorldRuntimeError::PlayerNotFound)?;
        self.set_item_cooldown(player_uuid, name, ticks)?;
        Ok(ticks)
    }

    pub fn is_item_on_cooldown(&self, player_uuid: [u8; 16], item_or_group: &str) -> bool {
        self.players
            .get(&player_uuid)
            .is_some_and(|p| p.item_cooldowns.is_on_cooldown(item_or_group))
    }

    pub fn item_cooldown_remaining(&self, player_uuid: [u8; 16], item_or_group: &str) -> u32 {
        self.players
            .get(&player_uuid)
            .map_or(0, |p| p.item_cooldowns.remaining_ticks(item_or_group))
    }

    pub fn drain_cooldown_notifications(&mut self) -> Vec<CooldownNotification> {
        std::mem::take(&mut self.pending_cooldown_notifications)
    }

    /// Computes MC 26.3 `ClientboundUpdateAttributes` snapshots for `player_uuid`
    /// with exact `BuiltInRegistries.ATTRIBUTE` IDs and status-effect + armor modifiers.
    pub fn compute_player_attributes(
        &self,
        player_uuid: [u8; 16],
    ) -> Result<Vec<AttributeSnapshotWire>, WorldRuntimeError> {
        const ATTR_ARMOR: i32 = 1;
        const ATTR_ARMOR_TOUGHNESS: i32 = 2;
        const ATTR_ATTACK_DAMAGE: i32 = 3;
        const ATTR_ATTACK_SPEED: i32 = 5;
        const ATTR_BLOCK_BREAK_SPEED: i32 = 7;
        const ATTR_BLOCK_INTERACTION_RANGE: i32 = 8;
        const ATTR_ENTITY_INTERACTION_RANGE: i32 = 13;
        const ATTR_FLYING_SPEED: i32 = 15;
        const ATTR_GRAVITY: i32 = 18;
        const ATTR_JUMP_STRENGTH: i32 = 19;
        const ATTR_KNOCKBACK_RESISTANCE: i32 = 20;
        const ATTR_LUCK: i32 = 21;
        const ATTR_MAX_ABSORPTION: i32 = 22;
        const ATTR_MAX_HEALTH: i32 = 23;
        const ATTR_MOVEMENT_SPEED: i32 = 26;
        const ATTR_SAFE_FALL_DISTANCE: i32 = 29;
        const ATTR_SCALE: i32 = 30;
        const ATTR_SNEAKING_SPEED: i32 = 31;
        const ATTR_STEP_HEIGHT: i32 = 33;

        let p = self
            .players
            .get(&player_uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;

        let mut armor_mods = Vec::new();
        let mut toughness_mods = Vec::new();
        let mut kb_mods = Vec::new();
        let armor_slot_names: [(usize, &str); 4] = [
            (39, "minecraft:armor.helmet"),
            (38, "minecraft:armor.chestplate"),
            (37, "minecraft:armor.leggings"),
            (36, "minecraft:armor.boots"),
        ];
        for (slot_idx, mod_id) in armor_slot_names {
            if let Some(stack) = p.slots.get(slot_idx).and_then(|s| s.as_ref())
                && !stack.replaces_attributes()
                && let Some(meta) = items::item_meta(stack.item)
            {
                if meta.armor > 0.0 {
                    armor_mods.push(AttributeModifierWire {
                        id: mod_id.to_owned(),
                        amount: f64::from(meta.armor),
                        operation: 0,
                    });
                }
                if meta.armor_toughness > 0.0 {
                    toughness_mods.push(AttributeModifierWire {
                        id: mod_id.to_owned(),
                        amount: f64::from(meta.armor_toughness),
                        operation: 0,
                    });
                }
                if meta.knockback_resistance > 0.0 {
                    kb_mods.push(AttributeModifierWire {
                        id: mod_id.to_owned(),
                        amount: f64::from(meta.knockback_resistance),
                        operation: 0,
                    });
                }
            }
        }

        let mut move_mods = Vec::new();
        if p.sprinting {
            move_mods.push(AttributeModifierWire {
                id: "minecraft:sprinting".to_owned(),
                amount: 0.300_000_011_920_928_96,
                operation: 2,
            });
        }
        if let Some(amp) = p.effects.amplifier(EffectId::SPEED) {
            move_mods.push(AttributeModifierWire {
                id: "minecraft:effect.speed".to_owned(),
                amount: 0.200_000_002_980_232_24 * f64::from(amp.saturating_add(1)),
                operation: 2,
            });
        }
        if let Some(amp) = p.effects.amplifier(EffectId::SLOWNESS) {
            move_mods.push(AttributeModifierWire {
                id: "minecraft:effect.slowness".to_owned(),
                amount: -0.150_000_005_960_464_48 * f64::from(amp.saturating_add(1)),
                operation: 2,
            });
        }

        let mut atk_dmg_mods = Vec::new();
        if let Some(amp) = p.effects.amplifier(EffectId::STRENGTH) {
            atk_dmg_mods.push(AttributeModifierWire {
                id: "minecraft:effect.strength".to_owned(),
                amount: 3.0 * f64::from(amp.saturating_add(1)),
                operation: 0,
            });
        }
        if let Some(amp) = p.effects.amplifier(EffectId::WEAKNESS) {
            atk_dmg_mods.push(AttributeModifierWire {
                id: "minecraft:effect.weakness".to_owned(),
                amount: -4.0 * f64::from(amp.saturating_add(1)),
                operation: 0,
            });
        }

        let mut atk_spd_mods = Vec::new();
        if let Some(amp) = p.effects.amplifier(EffectId::HASTE) {
            atk_spd_mods.push(AttributeModifierWire {
                id: "minecraft:effect.haste".to_owned(),
                amount: 0.100_000_001_490_116_12 * f64::from(amp.saturating_add(1)),
                operation: 2,
            });
        }
        if let Some(amp) = p.effects.amplifier(EffectId::MINING_FATIGUE) {
            atk_spd_mods.push(AttributeModifierWire {
                id: "minecraft:effect.mining_fatigue".to_owned(),
                amount: -0.100_000_001_490_116_12 * f64::from(amp.saturating_add(1)),
                operation: 2,
            });
        }

        let mut max_hp_mods = Vec::new();
        if let Some(amp) = p.effects.amplifier(EffectId::HEALTH_BOOST) {
            max_hp_mods.push(AttributeModifierWire {
                id: "minecraft:effect.health_boost".to_owned(),
                amount: 4.0 * f64::from(amp.saturating_add(1)),
                operation: 0,
            });
        }

        let mut max_abs_mods = Vec::new();
        if let Some(amp) = p.effects.amplifier(EffectId::ABSORPTION) {
            max_abs_mods.push(AttributeModifierWire {
                id: "minecraft:effect.absorption".to_owned(),
                amount: 4.0 * f64::from(amp.saturating_add(1)),
                operation: 0,
            });
        }

        let mut luck_mods = Vec::new();
        if let Some(amp) = p.effects.amplifier(EffectId::LUCK) {
            luck_mods.push(AttributeModifierWire {
                id: "minecraft:effect.luck".to_owned(),
                amount: 1.0 * f64::from(amp.saturating_add(1)),
                operation: 0,
            });
        }
        if let Some(amp) = p.effects.amplifier(EffectId::UNLUCK) {
            luck_mods.push(AttributeModifierWire {
                id: "minecraft:effect.unluck".to_owned(),
                amount: -f64::from(amp.saturating_add(1)),
                operation: 0,
            });
        }

        let mut safe_fall_mods = Vec::new();
        if let Some(amp) = p.effects.amplifier(EffectId::JUMP_BOOST) {
            safe_fall_mods.push(AttributeModifierWire {
                id: "minecraft:effect.jump_boost".to_owned(),
                amount: 1.0 * f64::from(amp.saturating_add(1)),
                operation: 0,
            });
        }

        let mut snapshots = vec![
            AttributeSnapshotWire {
                attribute_id: ATTR_ARMOR,
                base: 0.0,
                modifiers: armor_mods,
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_ARMOR_TOUGHNESS,
                base: 0.0,
                modifiers: toughness_mods,
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_ATTACK_DAMAGE,
                base: 1.0,
                modifiers: atk_dmg_mods,
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_ATTACK_SPEED,
                base: 4.0,
                modifiers: atk_spd_mods,
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_BLOCK_BREAK_SPEED,
                base: 1.0,
                modifiers: Vec::new(),
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_BLOCK_INTERACTION_RANGE,
                base: 4.5,
                modifiers: Vec::new(),
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_ENTITY_INTERACTION_RANGE,
                base: 3.0,
                modifiers: Vec::new(),
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_FLYING_SPEED,
                base: 0.4,
                modifiers: Vec::new(),
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_GRAVITY,
                base: 0.08,
                modifiers: Vec::new(),
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_JUMP_STRENGTH,
                base: 0.419_999_986_886_978_15,
                modifiers: Vec::new(),
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_KNOCKBACK_RESISTANCE,
                base: 0.0,
                modifiers: kb_mods,
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_LUCK,
                base: 0.0,
                modifiers: luck_mods,
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_MAX_ABSORPTION,
                base: 0.0,
                modifiers: max_abs_mods,
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_MAX_HEALTH,
                base: 20.0,
                modifiers: max_hp_mods,
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_MOVEMENT_SPEED,
                base: f64::from(0.1_f32),
                modifiers: move_mods,
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_SAFE_FALL_DISTANCE,
                base: 3.0,
                modifiers: safe_fall_mods,
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_SCALE,
                base: 1.0,
                modifiers: Vec::new(),
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_SNEAKING_SPEED,
                base: 0.3,
                modifiers: Vec::new(),
            },
            AttributeSnapshotWire {
                attribute_id: ATTR_STEP_HEIGHT,
                base: 0.6,
                modifiers: Vec::new(),
            },
        ];
        p.apply_equipment_modifiers(&mut snapshots);
        Ok(snapshots)
    }

    /// Teleports a player through a Nether or End portal (or `DATA_KEPT_ALL = 0x03` Respawn).
    pub fn travel_player_dimension(
        &mut self,
        player_uuid: [u8; 16],
        to_dim: DimensionId,
        dest_pos: [f64; 3],
    ) -> Result<(), WorldRuntimeError> {
        let (from_dim, old_eid, yaw, pitch) = {
            let p = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            (p.dimension, p.entity_id, p.yaw, p.pitch)
        };
        let dest_chunk = ChunkPos {
            x: (dest_pos[0].floor() as i32).div_euclid(16),
            z: (dest_pos[2].floor() as i32).div_euclid(16),
        };
        self.ensure_chunk(to_dim, dest_chunk)?;
        self.dim_runtime_mut(to_dim).redstone.player_event(
            event_position(dest_pos),
            "teleport",
            player_uuid,
        );
        if from_dim != to_dim {
            let _ = self.close_container(player_uuid);
            self.dim_runtime_mut(from_dim)
                .entities
                .remove_entity(old_eid);
            let new_eid =
                self.dim_runtime_mut(to_dim)
                    .entities
                    .spawn_player(player_uuid, to_dim, dest_pos);
            if let Some(ent) = self.dim_runtime_mut(to_dim).entities.get_mut(new_eid) {
                ent.yaw = yaw;
                ent.pitch = pitch;
            }
            if let Some(p) = self.players.get_mut(&player_uuid) {
                p.dimension = to_dim;
                p.entity_id = new_eid;
                p.position = dest_pos;
                p.first_good_pos = dest_pos;
                p.velocity = [0.0; 3];
            }
            self.sync_player_entity_metadata(player_uuid);
        } else {
            let eid = if let Some(p) = self.players.get_mut(&player_uuid) {
                p.position = dest_pos;
                p.first_good_pos = dest_pos;
                p.velocity = [0.0; 3];
                Some(p.entity_id)
            } else {
                None
            };
            if let Some(id) = eid
                && let Some(e) = self.dim_runtime_mut(to_dim).entities.get_mut(id)
            {
                e.pos = dest_pos;
                e.yaw = yaw;
                e.pitch = pitch;
            }
        }
        let _ = DATA_KEPT_ALL;
        self.pending_events
            .push(RuntimeEvent::PlayerDimensionChanged {
                player_uuid,
                from: from_dim,
                to: to_dim,
                pos: dest_pos,
                yaw,
                pitch,
            });
        Ok(())
    }

    /// Encodes player `EntityData` (`15..=20` avatar/player fields plus living/shared metadata).
    pub fn player_metadata_bytes(
        &self,
        player_uuid: [u8; 16],
        dirty_only: bool,
    ) -> Option<Vec<u8>> {
        let p = self.players.get(&player_uuid)?;
        let ent = self.dim_runtime(p.dimension).entities.get(p.entity_id)?;
        Some(ent.data.encode_wire_bytes(dirty_only))
    }

    /// Returns `true` when the player's shield has finished its 5-tick MC warm-up and is not disabled.
    pub fn is_player_shield_warmed_up(&self, player_uuid: [u8; 16]) -> bool {
        self.players.get(&player_uuid).is_some_and(|p| {
            p.shield_disable_ticks == 0
                && p.shield_blocking
                && player_has_shield(p)
                && is_shield_warmed_up(p.shield_use_ticks)
        })
    }

    /// Returns the current End Dragon entity `tick_count`, if spawned.
    pub fn dragon_tick_count(&self) -> Option<u32> {
        self.dragon_fight.dragon.as_ref().map(|d| d.tick_count)
    }

    /// Triggers vanilla `LivingEntity.checkTotemDeathProtection` on a player at `health <= 0.0`.
    pub fn try_totem_rescue_player(
        &mut self,
        player_uuid: [u8; 16],
        bypasses_invulnerability: bool,
    ) -> bool {
        let (rescued, dim, eid) = {
            let Some(p) = self.players.get_mut(&player_uuid) else {
                return false;
            };
            let main_idx = usize::from(p.selected_slot.min(8));
            if p.health > 0. || bypasses_invulnerability {
                return false;
            }
            let selected = [40, main_idx].into_iter().find_map(|slot| {
                let stack = p.slots[slot].as_ref()?;
                let java = stack.to_java_stack();
                if java
                    .removed_components
                    .contains(&c::DATA_COMPONENT_DEATH_PROTECTION)
                {
                    return None;
                }
                if let Some(ItemDataComponent::DeathProtection(effects)) =
                    java.component(c::DATA_COMPONENT_DEATH_PROTECTION)
                {
                    return Some((slot, Some(effects.clone())));
                }
                (items::item_name(stack.item) == Some("totem_of_undying")).then_some((slot, None))
            });
            let Some((slot, custom)) = selected else {
                return false;
            };
            if let Some(effects) = custom {
                p.health = 1.;
                p.consume_effects(&effects, self.world_tick as i64);
            } else {
                let mut main_id = p.slots[slot].as_ref().map(|s| s.item);
                let mut off_id = None;
                let mut vitals = SurvivalVitals {
                    health: p.health,
                    food: p.food,
                    saturation: p.saturation,
                    exhaustion: p.exhaustion,
                    air_ticks: u16::try_from(p.air_ticks.max(0)).unwrap_or(0),
                    regen_timer: 0,
                    starve_timer: 0,
                    drown_timer: 0,
                };
                let out = try_totem_rescue(
                    &mut vitals,
                    &mut p.effects,
                    &mut main_id,
                    &mut off_id,
                    bypasses_invulnerability,
                );
                if !out.rescued {
                    return false;
                }
                p.health = vitals.health.max(1.);
            }
            if let Some(stack) = p.slots[slot].as_mut() {
                if stack.count > 1 {
                    stack.count -= 1;
                } else {
                    p.slots[slot] = None;
                }
            }
            p.absorption = p.absorption.max(p.effects.absorption_amount());
            (true, p.dimension, p.entity_id)
        };
        if rescued {
            self.sync_player_entity_metadata(player_uuid);
            self.pending_events.push(RuntimeEvent::EntityEvent {
                dimension: dim,
                entity_id: eid,
                status: 35,
            });
            self.pending_events
                .push(RuntimeEvent::PlayerEffectsChanged { player_uuid });
            self.pending_events
                .push(RuntimeEvent::PlayerVitalsChanged { player_uuid });
            self.pending_events
                .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
        }
        rescued
    }

    /// Mob attacks and player attacks share the player entity's hit immunity.
    /// Read this before paying any combat costs, even on a blocked hit.
    pub fn can_receive_player_melee(&self, uuid: [u8; 16]) -> bool {
        self.rule_bool("pvp")
            && self.players.get(&uuid).is_some_and(|p| {
                p.health > 0.
                    && !p.creative
                    && !p.spectator
                    && self
                        .dim_runtime(p.dimension)
                        .entities
                        .get(p.entity_id)
                        .is_some_and(|e| e.invulnerable_ticks == 0)
            })
    }

    /// Final PvP damage has already passed armor, shield and effect checks.
    /// The host sends the combat result, so no second health event is needed.
    pub fn apply_resolved_melee(
        &mut self,
        uuid: [u8; 16],
        damage: f32,
        armor_impact: f32,
    ) -> Result<f32, WorldRuntimeError> {
        let p = self
            .players
            .get_mut(&uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        if !damage.is_finite() || damage < 0. || p.creative || p.spectator || p.health <= 0. {
            return Ok(p.health);
        }
        if p.wear_armor_for_hit(armor_impact, self.rng_seed ^ self.world_tick) {
            self.pending_events
                .push(RuntimeEvent::PlayerInventoryChanged { player_uuid: uuid });
        }
        p.spend_health(damage);
        let (dim, eid, died) = (p.dimension, p.entity_id, p.health <= 0.);
        if damage > 0.
            && let Some(e) = self.dim_runtime_mut(dim).entities.get_mut(eid)
        {
            // The mob simulation must see the same contact immunity as
            // subsequent player attacks, including fully absorbed hits.
            e.invulnerable_ticks = ironleaf_sim::entities::DEFAULT_IFRAME_TICKS;
        }
        if died {
            self.try_totem_rescue_player(uuid, false);
        }
        self.sync_player_entity_metadata(uuid);
        self.players
            .get(&uuid)
            .map(|p| p.health)
            .ok_or(WorldRuntimeError::PlayerNotFound)
    }

    /// Applies damage of `kind` to `player_uuid` with full armor, toughness, enchant EPF,
    /// Resistance, absorption, Totem of Undying rescue, and Thorns retaliation.
    pub fn apply_player_damage(
        &mut self,
        player_uuid: [u8; 16],
        raw_damage: f32,
        kind: DamageKind,
        attacker_entity_id: Option<i32>,
    ) -> Result<f32, WorldRuntimeError> {
        self.apply_player_damage_inner(player_uuid, raw_damage, kind, attacker_entity_id, false)
    }

    fn apply_player_damage_inner(
        &mut self,
        player_uuid: [u8; 16],
        raw_damage: f32,
        kind: DamageKind,
        attacker_entity_id: Option<i32>,
        force_bypass_armor: bool,
    ) -> Result<f32, WorldRuntimeError> {
        if !raw_damage.is_finite() || raw_damage <= 0.0 {
            return Ok(0.0);
        }
        let gated_off = match kind {
            DamageKind::Drown => !self.gamerules.rule_bool("drowning_damage"),
            DamageKind::Fall => !self.gamerules.rule_bool("fall_damage"),
            DamageKind::Fire => !self.gamerules.rule_bool("fire_damage"),
            _ => false,
        };
        if gated_off {
            return Ok(0.0);
        }
        let (dim, final_dmg, died, armor_enchants, abs_changed) = {
            let p = self
                .players
                .get_mut(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            if p.health <= 0.0 || p.creative || p.spectator {
                return Ok(0.0);
            }
            if kind == DamageKind::Fire && p.effects.has(EffectId::FIRE_RESISTANCE) {
                return Ok(0.0);
            }
            let (armor, toughness, _, enchants) = player_armor_defense(p);
            let ench_slices: Vec<&[(EnchantmentId, u8)]> =
                enchants.iter().map(|(_, list)| list.as_slice()).collect();
            let epf = if force_bypass_armor || kind.bypasses_enchantments() {
                0
            } else {
                combat_effects::calculate_epf(&ench_slices, kind)
            };
            let rem = combat_effects::mitigate_damage(
                raw_damage,
                kind,
                if force_bypass_armor { 0.0 } else { armor },
                toughness,
                0,
                &p.effects,
                epf,
            );
            if !force_bypass_armor
                && !kind.bypasses_armor()
                && p.wear_armor_for_hit(raw_damage, self.rng_seed ^ self.world_tick)
            {
                self.pending_events
                    .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
            }
            let absorption = p.absorption;
            let lost = p.spend_health(rem);
            let abs_changed = p.absorption != absorption;
            (p.dimension, lost, p.health <= 0.0, enchants, abs_changed)
        };
        let bypasses_invuln = kind == DamageKind::Void;
        let rescued = if died {
            self.try_totem_rescue_player(player_uuid, bypasses_invuln)
        } else {
            false
        };
        if !rescued {
            if abs_changed || final_dmg > 0.0 {
                self.sync_player_entity_metadata(player_uuid);
            }
            self.pending_events
                .push(RuntimeEvent::PlayerVitalsChanged { player_uuid });
        }
        if let Some(attacker_eid) = attacker_entity_id
            && kind == DamageKind::Melee
        {
            self.apply_thorns_retaliation(
                player_uuid,
                Some(player_uuid),
                attacker_eid,
                final_dmg,
                Some(&armor_enchants),
            );
            let _ = dim;
        }
        if final_dmg > 0.
            && let Some(pos) = self.players.get(&player_uuid).map(|p| p.position)
        {
            self.dim_runtime_mut(dim).redstone.player_event(
                event_position(pos),
                if died && !rescued {
                    "entity_die"
                } else {
                    "entity_damage"
                },
                player_uuid,
            );
        }
        Ok(final_dmg)
    }

    fn sync_player_entity_metadata(&mut self, player_uuid: [u8; 16]) {
        self.sync_player_entity_metadata_inner(player_uuid, true, 0.0);
    }

    fn sync_player_entity_metadata_inner(
        &mut self,
        player_uuid: [u8; 16],
        sync_health: bool,
        effect_health_delta: f32,
    ) {
        let Some((dim, eid, health, max_health, absorption, score, main_right, skin_mask, sl, sr)) =
            self.players.get(&player_uuid).map(|p| {
                (
                    p.dimension,
                    p.entity_id,
                    p.health,
                    p.max_health,
                    p.absorption,
                    p.score,
                    p.main_hand_right,
                    p.skin_customisation,
                    p.shoulder_left,
                    p.shoulder_right,
                )
            })
        else {
            return;
        };
        if let Some(ent) = self.dim_runtime_mut(dim).entities.get_mut(eid) {
            if sync_health {
                ent.health = health;
                ent.data.set_health(health);
            } else if effect_health_delta != 0.0 {
                ent.health = (ent.health + effect_health_delta).clamp(0.0, max_health);
                ent.data.set_health(ent.health);
            } else if ent.health > health {
                ent.health = health;
                ent.data.set_health(health);
            }
            ent.data.set(
                data_idx::PLAYER_MAIN_HAND,
                EntityDataValue::Variant {
                    type_id: 42,
                    id: i32::from(u8::from(main_right)),
                },
            );
            ent.data.set(
                data_idx::PLAYER_MODE_CUSTOMISATION,
                EntityDataValue::Byte(skin_mask as i8),
            );
            ent.data.set(
                data_idx::PLAYER_ABSORPTION,
                EntityDataValue::Float(absorption),
            );
            ent.data
                .set(data_idx::PLAYER_SCORE, EntityDataValue::Int(score));
            ent.data.set(
                data_idx::PLAYER_SHOULDER_LEFT,
                EntityDataValue::OptionalUnsignedInt(sl),
            );
            ent.data.set(
                data_idx::PLAYER_SHOULDER_RIGHT,
                EntityDataValue::OptionalUnsignedInt(sr),
            );
        }
    }

    fn is_in_water_at(&self, dim: DimensionId, pos: [f64; 3], entity_id: i32) -> bool {
        if self
            .dim_runtime(dim)
            .entities
            .get(entity_id)
            .is_some_and(|e| e.in_water)
        {
            return true;
        }
        let feet = BlockPos {
            x: pos[0].floor() as i32,
            y: pos[1].floor() as i32,
            z: pos[2].floor() as i32,
        };
        for check in [
            feet,
            BlockPos {
                x: feet.x,
                y: feet.y + 1,
                z: feet.z,
            },
        ] {
            if let Ok(st) = self.get_block(dim, check)
                && let Some(fluid) = fluid_at(st)
                && fluid.0.is_water()
            {
                return true;
            }
        }
        false
    }

    fn is_climbing_at(&self, dim: DimensionId, pos: [f64; 3]) -> bool {
        let feet = BlockPos {
            x: pos[0].floor() as i32,
            y: pos[1].floor() as i32,
            z: pos[2].floor() as i32,
        };
        for check in [
            feet,
            BlockPos {
                x: feet.x,
                y: feet.y + 1,
                z: feet.z,
            },
        ] {
            if let Ok(st) = self.get_block(dim, check)
                && is_climbable_block(st)
            {
                return true;
            }
        }
        false
    }

    fn apply_thorns_retaliation(
        &mut self,
        attacker_uuid: [u8; 16],
        defender_uuid: Option<[u8; 16]>,
        target_id: i32,
        _damage_dealt: f32,
        defender_armor_enchants: Option<&[ArmorPieceEnchants]>,
    ) {
        let Some(ench_list) = defender_armor_enchants else {
            return;
        };
        if ench_list.is_empty() {
            return;
        }
        let slices: Vec<&[(EnchantmentId, u8)]> =
            ench_list.iter().map(|(_, v)| v.as_slice()).collect();
        let has_thorns = slices.iter().any(|piece| {
            piece
                .iter()
                .any(|&(id, lvl)| id == EnchantmentId::THORNS && lvl > 0)
        });
        if !has_thorns {
            return;
        }
        let seed = self.rng_seed
            ^ self.world_tick.wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (target_id as u64);
        let mut lcg = JavaLcg::new(seed as i64);
        let piece_rolls: Vec<(f32, f32)> = (0..slices.len())
            .map(|_| (lcg.next_float(), lcg.next_float()))
            .collect();
        let (retal_dmg, piece_outcomes) = thorns_retaliation_per_piece(&slices, &piece_rolls);
        if let Some(def_uid) = defender_uuid
            && !piece_outcomes.is_empty()
            && let Some(def_pl) = self.players.get_mut(&def_uid)
            && damage_player_armor_pieces(def_pl, &piece_outcomes)
        {
            self.pending_events
                .push(RuntimeEvent::PlayerInventoryChanged {
                    player_uuid: def_uid,
                });
        }
        if retal_dmg > 0.0
            && (defender_uuid != Some(attacker_uuid))
            && let Some(att) = self.players.get_mut(&attacker_uuid)
            && att.health > 0.0
        {
            let mut rem = retal_dmg;
            if att.absorption > 0.0 {
                let absorbed = rem.min(att.absorption);
                att.absorption -= absorbed;
                rem -= absorbed;
            }
            att.health = (att.health - rem).max(0.0);
            let died = att.health <= 0.0;
            if !died || !self.try_totem_rescue_player(attacker_uuid, false) {
                self.sync_player_entity_metadata(attacker_uuid);
                self.pending_events.push(RuntimeEvent::PlayerVitalsChanged {
                    player_uuid: attacker_uuid,
                });
            }
        }
    }

    /// Steps all active dimensions (fluids, scheduled ticks, falling blocks, random ticks,
    /// weather, redstone, furnaces/brewing stands, entities, mobs, portals, End dragon fight).
    pub fn step_tick(&mut self) -> Result<TickStepReport, WorldRuntimeError> {
        self.world_tick = self.world_tick.saturating_add(1);
        // Give saved loot first use of newly freed slots, ahead of spawning.
        for rt in [&mut self.overworld, &mut self.nether, &mut self.end] {
            while let Some(entity_id) = rt.entities.activate_next_loot() {
                self.pending_events.push(RuntimeEvent::EntitySpawned {
                    dimension: rt.dimension,
                    entity_id,
                });
            }
        }
        let advance_time = self.gamerules.rule_bool("advance_time");
        if advance_time {
            self.day_time = self.day_time.saturating_add(1);
            self.dimensions.advance_time(1);
        }
        self.explosions_this_tick = 0;

        let mut report = TickStepReport {
            world_tick: self.world_tick,
            day_time: self.day_time,
            ..TickStepReport::default()
        };

        // 0. Drain deferred explosions queued past MAX_EXPLOSIONS_PER_TICK in prior ticks
        while self.explosions_this_tick < MAX_EXPLOSIONS_PER_TICK {
            let Some((edim, epos, power, fire, brk)) = self.deferred_explosions.pop_front() else {
                break;
            };
            report.explosions_triggered += 1;
            let _ = self.apply_explosion(edim, epos, power, fire, brk);
        }

        // 1. Weather (`WeatherState::tick_weather`, gated by `advance_weather` / `do_weather_cycle`)
        let advance_weather = self.gamerules.rule_bool("advance_weather");
        let _weather_events = self
            .weather
            .tick_weather(&mut self.weather_rng, advance_weather);
        let is_raining = self.weather.is_raining();
        let is_thundering = self.weather.is_thundering();
        let sky_dark = weather_sky_darkness(&self.weather);
        self.dimensions
            .set_weather(is_raining, is_thundering, sky_dark);
        if is_raining != self.prev_raining
            || is_thundering != self.prev_thundering
            || (self.weather.rain_level - self.prev_rain_level).abs() > 0.005
            || (self.weather.thunder_level - self.prev_thunder_level).abs() > 0.005
        {
            self.prev_raining = is_raining;
            self.prev_thundering = is_thundering;
            self.prev_rain_level = self.weather.rain_level;
            self.prev_thunder_level = self.weather.thunder_level;
            self.pending_events.push(RuntimeEvent::WeatherChanged {
                raining: is_raining,
                thundering: is_thundering,
                rain_level: self.weather.rain_level,
                thunder_level: self.weather.thunder_level,
            });
        }

        // Sync any externally lowered `p.health` down to the player entity before ticking mobs,
        // without clobbering prior `ent.health < p.health` mob damage.
        let player_health_refs: Vec<(DimensionId, i32, f32)> = self
            .players
            .values()
            .map(|p| (p.dimension, p.entity_id, p.health))
            .collect();
        for (pdim, peid, phealth) in player_health_refs {
            if let Some(ent) = self.dim_runtime_mut(pdim).entities.get_mut(peid)
                && ent.health > phealth
            {
                ent.health = phealth;
                ent.data.set_health(phealth);
            }
        }

        // 2. Step each active dimension
        for dim in [
            DimensionId::Overworld,
            DimensionId::Nether,
            DimensionId::End,
        ] {
            let has_adapter_or_players = self.dim_runtime(dim).adapter.is_some()
                || !self.dim_runtime(dim).entities.is_empty()
                || self.players.values().any(|p| p.dimension == dim);
            if !has_adapter_or_players {
                continue;
            }
            self.step_single_dimension(dim, &mut report)?;
        }

        // 3. Player potion/effects, cooldowns, hazards, vitals, container range, pickups & portals
        let uuids: Vec<[u8; 16]> = self.players.keys().copied().collect();
        let natural_regen = self.gamerules.rule_bool("natural_health_regeneration");
        let drowning_damage = self.gamerules.rule_bool("drowning_damage");
        let fire_damage = self.gamerules.rule_bool("fire_damage");
        let freeze_damage = self.gamerules.rule_bool("freeze_damage");
        for uuid in uuids {
            if self
                .players
                .get(&uuid)
                .is_some_and(|p| p.open_container.is_some())
                && !self.is_open_container_still_valid(uuid)
            {
                let _ = self.close_container(uuid);
            }

            let player_loc = self.players.get(&uuid).map(|p| {
                (
                    p.dimension,
                    p.entity_id,
                    p.position,
                    p.eye_height,
                    p.sleeping,
                    p.creative,
                    p.spectator,
                    p.health > 0.0,
                    player_has_leather_armor(p),
                    p.effects.has(EffectId::WATER_BREATHING)
                        || p.effects.has(EffectId::CONDUIT_POWER),
                    p.effects.has(EffectId::FIRE_RESISTANCE),
                )
            });
            let (in_water_body, eyes_in_water, in_lava, in_powder_snow, suffocating) =
                if let Some((dim, eid, pos, eye_h, sleeping, _, _, _, _, _, _)) = player_loc {
                    let in_water_body = self.is_in_water_at(dim, pos, eid);
                    let eye_pos = BlockPos {
                        x: pos[0].floor() as i32,
                        y: (pos[1] + f64::from(eye_h)).floor() as i32,
                        z: pos[2].floor() as i32,
                    };
                    let feet_pos = BlockPos {
                        x: pos[0].floor() as i32,
                        y: pos[1].floor() as i32,
                        z: pos[2].floor() as i32,
                    };
                    let body_pos = BlockPos {
                        x: feet_pos.x,
                        y: feet_pos.y + 1,
                        z: feet_pos.z,
                    };
                    let eye_st = self
                        .get_block(dim, eye_pos)
                        .unwrap_or(VanillaBlockState::AIR);
                    let feet_st = self
                        .get_block(dim, feet_pos)
                        .unwrap_or(VanillaBlockState::AIR);
                    let body_st = self
                        .get_block(dim, body_pos)
                        .unwrap_or(VanillaBlockState::AIR);
                    let eyes_in_water = fluid_at(eye_st).is_some_and(|f| f.0.is_water());
                    let in_lava = fluid_at(feet_st).is_some_and(|f| f.0 == FluidId::LAVA)
                        || fluid_at(body_st).is_some_and(|f| f.0 == FluidId::LAVA);
                    let in_powder_snow = block_name(feet_st) == Some("powder_snow")
                        || block_name(body_st) == Some("powder_snow");
                    let suffocating = !sleeping
                        && (blocks::state_flags(eye_st) & blocks::FLAG_SUFFOCATING) != 0
                        && !blocks::collision_shapes(eye_st).is_empty();
                    (
                        in_water_body,
                        eyes_in_water,
                        in_lava,
                        in_powder_snow,
                        suffocating,
                    )
                } else {
                    (false, false, false, false, false)
                };

            let mut fatal_effect = false;
            let mut effect_health_delta = 0.0_f32;
            let mut extra_hazard_dmg: Vec<(f32, DamageKind, bool)> = Vec::new();
            let mut vitals_changed_flag = false;

            if let Some(player) = self.players.get_mut(&uuid) {
                let survival_input = player.survival_input.take();
                player.last_survival_damage = None;
                let expired_cd = player.item_cooldowns.tick(uuid);
                self.pending_cooldown_notifications.extend(expired_cd);

                if !player.waiting_for_respawn && !player.has_client_loaded {
                    if player.client_load_timeout_ticks > 0 {
                        player.client_load_timeout_ticks -= 1;
                    }
                    if player.client_load_timeout_ticks == 0 {
                        player.has_client_loaded = true;
                    }
                }
                player.first_good_pos = player.position;
                if !player.floating_checked_this_tick {
                    if player.client_is_floating
                        && !player.sleeping
                        && !player.creative
                        && !player.spectator
                        && !player.allow_flight
                        && !player.fall_flying
                        && player.health > 0.0
                    {
                        player.above_ground_ticks = player.above_ground_ticks.saturating_add(1);
                    } else {
                        player.above_ground_ticks = 0;
                    }
                }
                player.floating_checked_this_tick = false;
                player.invulnerable_ticks = player.invulnerable_ticks.saturating_sub(1);

                if player.riptide_ticks > 0 {
                    player.riptide_ticks -= 1;
                    player.pose = if player.riptide_ticks == 0 {
                        player.riptide_stack = None;
                        resolve_player_pose(
                            player.sleeping,
                            player.fall_flying,
                            player.crouching,
                            false,
                        )
                    } else {
                        EntityPose::SpinAttack
                    };
                    player.eye_height = eye_height_for_pose(player.pose);
                }
                player.shield_disable_ticks = player.shield_disable_ticks.saturating_sub(1);
                if player.shield_blocking && player.shield_disable_ticks == 0 {
                    player.shield_use_ticks = player.shield_use_ticks.saturating_add(1);
                } else {
                    player.shield_use_ticks = 0;
                }
                let next_max_hp = 20.0
                    + player
                        .effects
                        .amplifier(EffectId::HEALTH_BOOST)
                        .map_or(0.0, |a| 4.0 * f32::from(a.saturating_add(1)));
                player.max_health = next_max_hp;
                if player.health > player.max_health {
                    player.health = player.max_health;
                }
                let tick_outcome =
                    player
                        .effects
                        .tick(player.health, player.max_health, player.food);
                // Expiry takes effect before the HUD and save for this tick.
                player.absorption = player.absorption.min(player.effects.absorption_amount());
                if !tick_outcome.expired.is_empty() {
                    self.pending_events
                        .push(RuntimeEvent::PlayerEffectsChanged { player_uuid: uuid });
                }
                let health_before_effects = player.health;
                if tick_outcome.heal > 0.0 && player.health > 0.0 {
                    player.health = (player.health + tick_outcome.heal).min(player.max_health);
                    vitals_changed_flag = true;
                }
                let total_dmg = tick_outcome.damage + tick_outcome.magic_damage;
                if total_dmg > 0.0 && player.health > 0.0 {
                    player.spend_health(total_dmg);
                    fatal_effect = player.health <= 0.0;
                    if !fatal_effect {
                        vitals_changed_flag = true;
                    }
                }
                effect_health_delta = player.health - health_before_effects;

                if let Some((
                    _,
                    _,
                    _,
                    _,
                    _,
                    creative,
                    spectator,
                    alive,
                    has_leather,
                    can_breathe,
                    fire_res,
                )) = player_loc
                    && alive
                    && !creative
                    && !spectator
                    && player.health > 0.0
                {
                    let mut vitals = SurvivalVitals {
                        health: player.health,
                        food: player.food,
                        saturation: player.saturation,
                        exhaustion: player.exhaustion,
                        air_ticks: u16::try_from(player.air_ticks.max(0)).unwrap_or(0),
                        regen_timer: player.regen_timer,
                        starve_timer: player.starve_timer,
                        drown_timer: player.drown_timer,
                    };
                    let terrain_air = if eyes_in_water {
                        AirChange::Drain
                    } else {
                        AirChange::Refill
                    };
                    let (air, regenerate) = survival_input.unwrap_or((terrain_air, true));
                    let v_out = vitals.tick_with_absorption(
                        if can_breathe { AirChange::Refill } else { air },
                        natural_regen && regenerate,
                        drowning_damage,
                        &mut player.absorption,
                    );
                    player.last_survival_damage = if v_out.drowned {
                        Some(DamageKind::Drown)
                    } else if v_out.starved {
                        Some(DamageKind::Starve)
                    } else {
                        None
                    };
                    let hp_diff = vitals.health - player.health;
                    player.health = vitals.health.min(player.max_health);
                    player.food = vitals.food;
                    player.saturation = vitals.saturation;
                    player.exhaustion = vitals.exhaustion;
                    player.air_ticks = i16::try_from(vitals.air_ticks).unwrap_or(300);
                    player.regen_timer = vitals.regen_timer;
                    player.starve_timer = vitals.starve_timer;
                    player.drown_timer = vitals.drown_timer;
                    if hp_diff.abs() > f32::EPSILON || v_out.vitals_changed {
                        vitals_changed_flag = true;
                    }
                    if player.health <= 0.0 {
                        fatal_effect = true;
                    }

                    if suffocating {
                        extra_hazard_dmg.push((1.0, DamageKind::Generic, true));
                    }
                    if in_lava {
                        player.fire_ticks = player.fire_ticks.max(300);
                        if player.invulnerable_ticks <= 10 && !fire_res && fire_damage {
                            player.invulnerable_ticks = 20;
                            extra_hazard_dmg.push((4.0, DamageKind::Fire, false));
                        }
                    }
                    if in_powder_snow {
                        player.fire_ticks = 0;
                        if !has_leather {
                            player.freeze_ticks = player
                                .freeze_ticks
                                .saturating_add(1)
                                .min(POWDER_SNOW_FREEZE_TICKS);
                            if player.freeze_ticks >= POWDER_SNOW_FREEZE_TICKS
                                && self.world_tick.is_multiple_of(40)
                                && freeze_damage
                            {
                                extra_hazard_dmg.push((1.0, DamageKind::Generic, true));
                            }
                        } else {
                            player.freeze_ticks = player.freeze_ticks.saturating_sub(2);
                        }
                    } else {
                        player.freeze_ticks = player.freeze_ticks.saturating_sub(2);
                    }
                    if player.fire_ticks > 0 {
                        if in_water_body {
                            player.fire_ticks = 0;
                        } else {
                            player.fire_ticks -= 1;
                            if player.fire_ticks % 20 == 0 && !fire_res && fire_damage {
                                extra_hazard_dmg.push((1.0, DamageKind::Fire, false));
                            }
                        }
                    }
                }
            }
            if vitals_changed_flag && !fatal_effect {
                self.pending_events
                    .push(RuntimeEvent::PlayerVitalsChanged { player_uuid: uuid });
            }
            let mut rescued_by_totem = false;
            if fatal_effect {
                if self.try_totem_rescue_player(uuid, false) {
                    rescued_by_totem = true;
                } else {
                    self.pending_events
                        .push(RuntimeEvent::PlayerVitalsChanged { player_uuid: uuid });
                }
            }
            for (hdmg, hkind, bypass_armor) in extra_hazard_dmg {
                let _ = self.apply_player_damage_inner(uuid, hdmg, hkind, None, bypass_armor);
            }
            if !rescued_by_totem {
                self.sync_player_entity_metadata_inner(uuid, false, effect_health_delta);
            }
            if self.players.get(&uuid).is_some_and(|p| p.health > 0.0) {
                self.collect_pickups_for_player(uuid);
                self.check_player_portal(uuid)?;
            }
        }

        if self.world_tick.is_multiple_of(20) {
            self.tick_encounters();
        }
        if self.world_tick.is_multiple_of(40) {
            self.pulse_conduits();
        }
        if self.world_tick.is_multiple_of(80) {
            self.apply_active_beacon_pulses();
        }

        // 4. End Dragon fight if End is active
        if self.end.adapter.is_some() && !self.dragon_arena_initialized {
            self.initialize_end_arena_if_needed()?;
        }
        if self.dragon_arena_initialized {
            let sky_dark = weather_sky_darkness(&self.weather);
            let mut pending_explosions = Vec::new();
            let mut pending_falling = Vec::new();
            {
                let dim_state = self.dimensions.dimension_mut(DimensionId::End);
                let mut bridge = DimWorldBridge::new(
                    DimensionId::End,
                    dim_state,
                    self.end.adapter.as_mut(),
                    &mut self.edit_budget,
                    &mut self.end.block_deltas,
                    &mut self.end.block_entities,
                    self.world_tick,
                    self.day_time,
                    sky_dark,
                    &self.gamerules,
                );
                let mut ev = BufferedEntityEvents::new(DimensionId::End);
                // The fight mutates the shard directly after the regular entity pass.
                // Diff before flushing deferred drops, which emit their own events.
                let live_ids = |shard: &EntityShardManager| {
                    shard
                        .entities()
                        .iter()
                        .filter(|e| !e.removed)
                        .map(|e| e.id)
                        .collect::<BTreeSet<_>>()
                };
                let before = live_ids(&self.end.entities);
                self.dragon_fight
                    .tick(&mut bridge, &mut self.end.entities, &mut ev)?;
                let after = live_ids(&self.end.entities);
                for &entity_id in before.difference(&after) {
                    self.pending_events.push(RuntimeEvent::EntityRemoved {
                        dimension: DimensionId::End,
                        entity_id,
                    });
                }
                for &entity_id in after.difference(&before) {
                    self.pending_events.push(RuntimeEvent::EntitySpawned {
                        dimension: DimensionId::End,
                        entity_id,
                    });
                }
                ev.flush_into(
                    &mut self.end.entities,
                    &mut self.pending_events,
                    &mut pending_explosions,
                    &mut pending_falling,
                );
                for (fpos, fstate) in pending_falling {
                    let _ = self
                        .end
                        .falling_blocks
                        .spawn_falling(&mut bridge, fpos, fstate);
                }
                bridge.flush_to_adapter_and_relight(&mut self.pending_events);
            }
            for (edim, epos, power, fire, brk) in pending_explosions {
                let _ = self.apply_explosion(edim, epos, power, fire, brk);
            }
            let visible = self.dragon_fight.boss_event.visible;
            if visible || self.prev_dragon_boss_visible {
                self.pending_events.push(RuntimeEvent::DragonBossBarUpdated);
                self.prev_dragon_boss_visible = visible;
            }
        }

        report.events_emitted = self.pending_events.len();
        Ok(report)
    }

    // Environment ticks and the spawn cap both use unions of chunk
    // windows. Deduplicate their centers before any store or light lookups.
    fn simulation_centers(&self, dim: DimensionId) -> Vec<ChunkPos> {
        let mut centers: Vec<_> = self
            .players
            .values()
            .filter(|p| p.dimension == dim && p.health > 0. && !p.spectator)
            .map(|p| ChunkPos {
                x: (p.position[0].floor() as i32).div_euclid(16),
                z: (p.position[2].floor() as i32).div_euclid(16),
            })
            .collect();
        centers.sort_unstable();
        centers.dedup();
        centers
    }

    fn random_tick_chunks(&self, dim: DimensionId, centers: &[ChunkPos]) -> BTreeSet<ChunkPos> {
        let ds = self.dimensions.dimension(dim);
        let mut chunks = BTreeSet::new();
        for &ChunkPos { x: cx, z: cz } in centers {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let pos = ChunkPos {
                        x: cx + dx,
                        z: cz + dz,
                    };
                    if ds.store().is_loaded(pos) && ds.light_data(pos).is_some() {
                        chunks.insert(pos);
                    }
                }
            }
        }
        chunks
    }

    fn step_single_dimension(
        &mut self,
        dim: DimensionId,
        report: &mut TickStepReport,
    ) -> Result<(), WorldRuntimeError> {
        let sky_dark = weather_sky_darkness(&self.weather);
        let weather_snapshot = self.weather.clone();
        let allow_monsters = self.monsters_enabled();
        let random_tick_speed = self.config.random_tick_speed.min(MAX_RANDOM_TICK_SPEED);
        let world_tick = self.world_tick;
        let day_time = self.day_time;
        let mut rng = self.dim_runtime(dim).tick_rng;

        let mut hatchlings = Vec::new();
        let mut pending_explosions = Vec::new();
        let mut pending_falling = Vec::new();

        // One 3x3 neighborhood per living player, with overlapping chunks
        // sampled exactly once. Only loaded terrain participates. The hard
        // section budget also bounds snapshot memory for large player lists.
        let geom = dim.geometry();
        let centers = self.simulation_centers(dim);
        let mut env_snapshots = Vec::new();
        if random_tick_speed > 0 {
            let ds = self.dimensions.dimension(dim);
            let chunks = self.random_tick_chunks(dim, &centers);
            let limit = MAX_RANDOM_TICKS_PER_DIM_TICK as usize / geom.section_count;
            let offset = if chunks.len() > limit {
                world_tick as usize % chunks.len()
            } else {
                0
            };
            for &pos in chunks
                .iter()
                .cycle()
                .skip(offset)
                .take(limit.min(chunks.len()))
            {
                env_snapshots.push((pos, EnvSnapshot::for_chunk(ds, pos, geom)));
            }
        }

        {
            let dim_state = self.dimensions.dimension_mut(dim);
            let rt = match dim {
                DimensionId::Overworld => &mut self.overworld,
                DimensionId::Nether => &mut self.nether,
                DimensionId::End => &mut self.end,
            };

            // The simulation owns the lamp, including the first tick after
            // loading a checkpoint with stale block properties. Viewer count
            // must never multiply writes or drive lighting. Never page in a
            // distant chunk solely to update an inactive machine.
            let mut furnace_lights = Vec::new();
            for (&pos, furnace) in &mut rt.furnaces {
                let Ok(state) = dim_state.store().block(pos) else {
                    continue;
                };
                let state = VanillaBlockState(state.0);
                if !matches!(
                    block_name(state),
                    Some("furnace" | "blast_furnace" | "smoker")
                ) {
                    continue;
                }
                Self::tick_furnace(furnace);
                let lit = if furnace.burn_time > 0 {
                    "true"
                } else {
                    "false"
                };
                if get_property(state, "lit") != Some(lit)
                    && let Some(next) = blocks::with_property(state, "lit", lit)
                {
                    furnace_lights.push((pos, next));
                }
            }
            for stand in rt.brewing_stands.values_mut() {
                let _ = stand.tick();
            }
            let changed_containers = sync_containers_to_redstone(rt);
            let mut collected_items = Vec::new();
            for player in self
                .players
                .values()
                .filter(|p| p.dimension == dim && !p.spectator && p.health > 0.)
            {
                let feet = event_position(player.position);
                for (index, slot) in ARMOR_SLOTS {
                    if player.slots[index].is_none() {
                        rt.redstone.offer_armor_slot(feet, slot, player.uuid);
                        rt.redstone.offer_armor_slot(
                            BlockPos {
                                y: feet.y.saturating_add(1),
                                ..feet
                            },
                            slot,
                            player.uuid,
                        );
                    }
                }
            }
            let fluid_cfg = FluidRuleConfig::default();
            let mut bridge = DimWorldBridge::new(
                dim,
                dim_state,
                rt.adapter.as_mut(),
                &mut self.edit_budget,
                &mut rt.block_deltas,
                &mut rt.block_entities,
                world_tick,
                day_time,
                sky_dark,
                &self.gamerules,
            )
            .with_weather(
                weather_snapshot.is_raining(),
                weather_snapshot.is_thundering(),
            );
            for (pos, state) in furnace_lights {
                // Use the regular edit path so the delta, light, client event
                // and cached chunk all describe the same transition. A full
                // edit budget leaves a mismatch to retry on the next tick.
                if let Err(err) = bridge.set_block(pos, state)
                    && !matches!(err, WorldError::Capacity)
                {
                    return Err(err.into());
                }
            }
            let mut scheduled_tnt_positions: Vec<BlockPos> = Vec::new();
            let mut sponge_check_positions: Vec<BlockPos> = Vec::new();
            let edited_rs_start = bridge.edited_positions.len();
            {
                let mut ev = RuntimeEntityEvents {
                    dimension: dim,
                    entities: &mut rt.entities,
                    events: &mut self.pending_events,
                    pending_explosions: &mut pending_explosions,
                    pending_falling: &mut pending_falling,
                    explosions_this_tick: &mut self.explosions_this_tick,
                };
                let fluid_outcome = FlowingFluidSimulator::step_fluid_ticks(
                    &mut bridge,
                    &mut ev,
                    &mut rt.fluid_queue,
                    world_tick,
                    fluid_cfg,
                );
                for &(changed_pos, _) in &fluid_outcome.changed_blocks {
                    FlowingFluidSimulator::reschedule_neighbor_fluids(
                        &mut bridge,
                        &mut rt.fluid_queue,
                        changed_pos,
                        world_tick,
                    );
                    sponge_check_positions.push(changed_pos);
                }
                report.fluid_ticks += fluid_outcome.changed_blocks.len();

                for pos in changed_containers {
                    if let Ok(cur_state) = bridge.get_block(pos) {
                        let _ = rt
                            .redstone
                            .on_block_placed(&mut bridge, &mut ev, pos, cur_state);
                    }
                    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let adj = BlockPos {
                            x: pos.x + dx,
                            y: pos.y,
                            z: pos.z + dz,
                        };
                        if let Ok(adj_state) = bridge.get_block(adj)
                            && !blocks::is_air(adj_state)
                        {
                            let _ =
                                rt.redstone
                                    .on_block_placed(&mut bridge, &mut ev, adj, adj_state);
                        }
                    }
                }

                if let Ok(rs) = rt.redstone.tick(&mut bridge, &mut ev) {
                    report.redstone_ticks += rs.scheduled_ticks_run;
                }

                for (id, n) in rt.redstone.take_pickups() {
                    if let Some(ent) = ev.entities.get_mut(id)
                        && !ent.removed
                        && let EntityKindState::Item(it) = &mut ent.kind
                    {
                        it.count = it.count.saturating_sub(n);
                        if it.count == 0 {
                            // The entity tick snapshots only live IDs, so it won't report this removal.
                            ent.removed = true;
                            ev.events.push(RuntimeEvent::EntityRemoved {
                                dimension: dim,
                                entity_id: id,
                            });
                            collected_items.push(id);
                            continue;
                        }
                        if let Some(stack) = rt.dropped_stacks.get_mut(&id) {
                            stack.count = it.count;
                        }
                        ent.data.set(
                            data_idx::ITEM_STACK,
                            EntityDataValue::ItemStack {
                                item: Some(it.item),
                                count: it.count,
                            },
                        );
                    }
                }
                for proj in rt.redstone.take_dispensed_projectiles() {
                    let name = match items::item_name(proj.item) {
                        Some("blue_egg" | "brown_egg") => "egg",
                        Some("tipped_arrow") => "arrow",
                        Some("fire_charge") => "small_fireball",
                        Some(name) => name,
                        None => continue,
                    };
                    if let Some(kind) = ironleaf_sim::entities::entity_from_name(name)
                        && let Ok(id) = ev.entities.spawn_entity(kind, dim, proj.pos)
                        && let Some(ent) = ev.entities.get_mut(id)
                    {
                        ent.vel = proj.velocity;
                        rt.redstone
                            .game_event(event_position(proj.pos), "projectile_shoot", false);
                        if let EntityKindState::Projectile(ps) = &mut ent.kind
                            && let ironleaf_sim::redstone::StackOrigin::Slot(p, i) = proj.origin
                            && let Some(Some(stack)) =
                                rt.small_containers.get(&p).and_then(|v| v.get(i))
                        {
                            apply_projectile_contents(ps, stack);
                        }
                        ev.events.push(RuntimeEvent::EntitySpawned {
                            dimension: dim,
                            entity_id: id,
                        });
                    }
                }
                for action in rt.redstone.take_dispenser_actions() {
                    use ironleaf_sim::redstone::DispenserAction as A;
                    let (p, event) = match action {
                        A::FluidPickedUp { target, .. } => (target, "fluid_pickup"),
                        A::FluidPlaced { target, .. } => (target, "fluid_place"),
                        A::FireStarted { target } => (target, "block_place"),
                        A::BoneMealApplied { target } => (target, "block_change"),
                        A::TntDispensed { target } => (target, "prime_fuse"),
                        _ => continue,
                    };
                    rt.redstone.game_event(p, event, false);
                }
                let landed = rt.falling_blocks.tick_all(&mut bridge, &mut ev, &mut rng);
                report.falling_blocks_ticked += landed.len();

                let due = rt
                    .scheduled_ticks
                    .drain_due_ticks(world_tick, MAX_WORLD_TICKS_PER_STEP);
                for tick in due {
                    rt.scheduled_ticks_shadow
                        .remove(&(tick.pos, tick.kind, tick.trigger_tick));
                    // A scheduled block can be evicted while its timer runs.
                    // Retain the work without reading unknown terrain as air
                    // or synchronously generating it on the tick thread.
                    if !bridge.is_position_loaded(tick.pos) {
                        if geom.contains_y(tick.pos.y) {
                            schedule_tick_parts(
                                ScheduledTickSink {
                                    queue: &mut rt.scheduled_ticks,
                                    shadow: &mut rt.scheduled_ticks_shadow,
                                    next_seq: &mut rt.next_scheduled_seq,
                                },
                                tick.pos,
                                tick.kind,
                                20,
                                world_tick,
                                tick.priority,
                            );
                        }
                        continue;
                    }
                    report.scheduled_ticks += 1;
                    match tick.kind {
                        TickKind::Block => {
                            let mut local_q = ScheduledTickQueue::new();
                            let before = bridge.get_block(tick.pos)?;
                            if let Some(old) =
                                ironleaf_world::block_updates::tick_support(&mut bridge, tick.pos)?
                            {
                                ironleaf_sim::fluids::drop_block_loot(
                                    &bridge, &mut ev, tick.pos, old,
                                );
                            }
                            if bridge.get_block(tick.pos)? != before
                                || get_property(before, "distance").is_some()
                            {
                                continue;
                            }
                            let step = local_q.execute_block_tick(
                                &mut bridge,
                                &mut ev,
                                &mut rt.falling_blocks,
                                tick.pos,
                                world_tick,
                                &mut rng,
                            );
                            hatchlings.extend(step.hatchlings);
                            scheduled_tnt_positions.extend(step.primed_tnt_positions);
                            if let Ok(st) = bridge.get_block(tick.pos)
                                && block_name(st) == Some("sponge")
                            {
                                let _ =
                                    SpongeBlock::try_absorb_water(&mut bridge, &mut ev, tick.pos);
                            }
                            for sub in local_q.drain_due_ticks(u64::MAX, MAX_WORLD_TICKS_PER_STEP) {
                                let delay = u32::try_from(
                                    sub.trigger_tick.saturating_sub(world_tick).max(1),
                                )
                                .unwrap_or(u32::MAX);
                                schedule_tick_parts(
                                    ScheduledTickSink {
                                        queue: &mut rt.scheduled_ticks,
                                        shadow: &mut rt.scheduled_ticks_shadow,
                                        next_seq: &mut rt.next_scheduled_seq,
                                    },
                                    sub.pos,
                                    sub.kind,
                                    delay,
                                    world_tick,
                                    sub.priority,
                                );
                            }
                        }
                        TickKind::Fire => {
                            let mut local_q = ScheduledTickQueue::new();
                            let step = local_q.execute_fire_tick(
                                &mut bridge,
                                tick.pos,
                                world_tick,
                                &mut rng,
                            );
                            scheduled_tnt_positions.extend(step.primed_tnt_positions);
                            for sub in local_q.drain_due_ticks(u64::MAX, MAX_WORLD_TICKS_PER_STEP) {
                                let delay = u32::try_from(
                                    sub.trigger_tick.saturating_sub(world_tick).max(1),
                                )
                                .unwrap_or(u32::MAX);
                                schedule_tick_parts(
                                    ScheduledTickSink {
                                        queue: &mut rt.scheduled_ticks,
                                        shadow: &mut rt.scheduled_ticks_shadow,
                                        next_seq: &mut rt.next_scheduled_seq,
                                    },
                                    sub.pos,
                                    sub.kind,
                                    delay,
                                    world_tick,
                                    sub.priority,
                                );
                            }
                        }
                        TickKind::Fluid(_fid) => {
                            let f_out = FlowingFluidSimulator::tick_fluid_at(
                                &mut bridge,
                                &mut ev,
                                &mut rt.fluid_queue,
                                tick.pos,
                                world_tick,
                                fluid_cfg,
                            );
                            for &(changed_pos, _) in &f_out.changed_blocks {
                                FlowingFluidSimulator::reschedule_neighbor_fluids(
                                    &mut bridge,
                                    &mut rt.fluid_queue,
                                    changed_pos,
                                    world_tick,
                                );
                                sponge_check_positions.push(changed_pos);
                            }
                            report.fluid_ticks += f_out.changed_blocks.len();
                        }
                        TickKind::Redstone => {
                            if let Ok(bs) = bridge.get_block(tick.pos) {
                                let _ = CopperBulbBlock::check_and_flip(
                                    &rt.redstone,
                                    &mut bridge,
                                    tick.pos,
                                );
                                let _ =
                                    rt.redstone
                                        .on_block_placed(&mut bridge, &mut ev, tick.pos, bs);
                            }
                        }
                        TickKind::FallingBlock => {
                            let _ = rt
                                .falling_blocks
                                .spawn_if_unsupported(&mut bridge, tick.pos);
                        }
                    }
                }

                for changed_pos in sponge_check_positions {
                    for (dx, dy, dz) in [
                        (1, 0, 0),
                        (-1, 0, 0),
                        (0, 1, 0),
                        (0, -1, 0),
                        (0, 0, 1),
                        (0, 0, -1),
                    ] {
                        let np = BlockPos {
                            x: changed_pos.x + dx,
                            y: changed_pos.y + dy,
                            z: changed_pos.z + dz,
                        };
                        if let Ok(ns) = bridge.get_block(np)
                            && block_name(ns) == Some("sponge")
                        {
                            let _ = SpongeBlock::try_absorb_water(&mut bridge, &mut ev, np);
                        }
                    }
                }

                let total_sections = env_snapshots.len().saturating_mul(geom.section_count);
                let effective_random_tick_speed = if random_tick_speed == 0 || total_sections == 0 {
                    0
                } else {
                    let section_divisor = u32::try_from(total_sections).unwrap_or(u32::MAX).max(1);
                    let per_section_budget =
                        (MAX_RANDOM_TICKS_PER_DIM_TICK / section_divisor).max(1);
                    random_tick_speed.min(per_section_budget)
                };
                let mut remaining_random_ticks = MAX_RANDOM_TICKS_PER_DIM_TICK;
                for (cpos, env) in &env_snapshots {
                    for sec_idx in 0..geom.section_count {
                        let section_ticks = effective_random_tick_speed.min(remaining_random_ticks);
                        if section_ticks > 0 {
                            remaining_random_ticks -= section_ticks;
                            let sec_y = (geom.min_y >> 4) + (sec_idx as i32);
                            let summary = RandomTickEngine::tick_section(
                                &mut bridge,
                                env,
                                &mut ev,
                                *cpos,
                                sec_y,
                                section_ticks,
                                &mut rng,
                            );
                            hatchlings.extend(summary.hatchlings);
                            scheduled_tnt_positions.extend(summary.primed_tnt_positions);
                            for tree in summary.tree_growths {
                                ironleaf_world::vanilla_features::grow_sapling(
                                    &mut bridge,
                                    tree.pos,
                                    tree.sapling,
                                    rng.next_u64() as i64,
                                )?;
                            }
                        }
                    }
                    if dim == DimensionId::Overworld
                        && weather_snapshot.is_raining()
                        && rng.next_int(16) == 0
                    {
                        let lx = rng.next_int(16) as i32;
                        let lz = rng.next_int(16) as i32;
                        let wx = cpos.x * 16 + lx;
                        let wz = cpos.z * 16 + lz;
                        let mut surface_y = geom.min_y;
                        for y in (geom.min_y..geom.max_y()).rev() {
                            if let Ok(st) = bridge.get_block(BlockPos { x: wx, y, z: wz })
                                && !blocks::is_air(st)
                                && (blocks::blocks_motion(st) || fluid_at(st).is_some())
                            {
                                surface_y = y;
                                break;
                            }
                        }
                        let top = BlockPos {
                            x: wx,
                            y: (surface_y + 1).min(geom.max_y() - 1),
                            z: wz,
                        };
                        let _ =
                            tick_precipitation_at(&mut bridge, env, env, top, 1, &weather_snapshot);
                    }
                }

                // Tick-driven edits need the same neighbor and fluid notifications as player edits.
                let mut budget = MAX_WORLD_TICKS_PER_STEP;
                let changed: BTreeSet<_> = bridge
                    .edited_positions
                    .iter()
                    .map(|&(pos, _)| pos)
                    .collect();
                for pos in changed {
                    if budget == 0 {
                        break;
                    }
                    let summary =
                        ironleaf_world::block_updates::propagate_neighbor_updates_with_limit(
                            &mut bridge,
                            pos,
                            true,
                            Some(budget),
                        );
                    budget = budget.saturating_sub(summary.processed.max(1));
                    for (p, old) in summary.dropped {
                        ironleaf_sim::fluids::drop_block_loot(&bridge, &mut ev, p, old);
                    }
                }
                for (p, kind, count) in hatchlings {
                    for idx in 0..count {
                        let at = [
                            f64::from(p.x) + 0.3 + f64::from(idx) * 0.15,
                            f64::from(p.y) + 0.1,
                            f64::from(p.z) + 0.5,
                        ];
                        if let Ok(id) = ev.entities.spawn_entity(kind, dim, at) {
                            if let Some(ent) = ev.entities.get_mut(id)
                                && let EntityKindState::Mob(ref mut baby) = ent.kind
                            {
                                baby.is_baby = true;
                                baby.age_ticks = -24000;
                            }
                            ev.events.push(RuntimeEvent::EntitySpawned {
                                dimension: dim,
                                entity_id: id,
                            });
                        }
                    }
                }
                let pre_entity_events = self.pending_events.len();
                let before_ids: BTreeSet<i32> = rt
                    .entities
                    .entities()
                    .iter()
                    .filter(|e| !e.removed && e.type_id != EntityTypeId::PLAYER)
                    .map(|e| e.id)
                    .collect();

                let mut entity_ev = BufferedEntityEvents::new(dim);
                if self.gamerules.rule_bool("spawn_mobs") {
                    let state = &*bridge.dim_state;
                    let chunks = state.spawning_chunks(&centers);
                    mob_behaviors::NaturalSpawner::spawn_around_players_with_rules(
                        &mut rt.entities,
                        &bridge,
                        Some(state),
                        Some(state),
                        mob_behaviors::NaturalSpawnRules {
                            spawnable_chunks: chunks,
                            allow_monsters,
                        },
                        self.rng_seed ^ world_tick,
                    );
                }
                rt.entities.protected_items = rt
                    .dropped_stacks
                    .iter()
                    .filter(|(_, s)| s.damage > 0 || !s.components_nbt.is_empty())
                    .map(|(&id, _)| id)
                    .collect();
                rt.entities.max_minecart_speed =
                    self.gamerules.rule_i32("max_minecart_speed").clamp(1, 1000) as u16;
                rt.entities.max_entity_cramming =
                    self.gamerules.rule_i32("max_entity_cramming").max(0) as usize;
                let occupied: Vec<_> = rt
                    .entities
                    .entities()
                    .iter()
                    .filter(|e| !e.removed && !e.passenger_ids.is_empty())
                    .map(|e| (e.id, e.passenger_ids.clone()))
                    .collect();
                let reports = tick_shard_entities(&mut rt.entities, &mut bridge, &mut entity_ev);
                for &(pos, owner) in &entity_ev.impacts {
                    let player = owner
                        .and_then(|id| rt.entities.get(id))
                        .filter(|e| e.type_id == EntityTypeId::PLAYER)
                        .map(|e| e.uuid);
                    rt.redstone
                        .queue_event(pos, "projectile_land", player.is_some(), player);
                }
                for (vehicle_id, previous) in occupied {
                    if let Some(vehicle) = rt.entities.get(vehicle_id)
                        && vehicle.passenger_ids != previous
                    {
                        self.pending_events.push(RuntimeEvent::PassengersChanged {
                            dimension: dim,
                            vehicle_id,
                            passengers: vehicle.passenger_ids.clone(),
                        });
                    }
                }
                for player in self.players.values_mut().filter(|p| p.dimension == dim) {
                    if let Some(rider) = rt.entities.get(player.entity_id)
                        && rider.riding_entity_id.is_some()
                    {
                        player.position = rider.pos;
                        player.velocity = [0.0; 3];
                        player.fall_distance = 0.0;
                    }
                }
                report.mobs_ticked += reports.len();
                for (owner, pos) in rt.entities.take_pearl_teleports() {
                    if let Some(p) = self
                        .players
                        .values_mut()
                        .find(|p| p.dimension == dim && p.entity_id == owner)
                    {
                        p.position = pos;
                        p.fall_distance = 0.0;
                        p.velocity = [0.0; 3];
                        self.pending_events.push(RuntimeEvent::PearlTeleport {
                            player_uuid: p.uuid,
                            pos,
                        });
                    }
                }
                for (projectile, owner, pos) in rt.entities.take_returned_tridents() {
                    let Some(stack) = rt.dropped_stacks.remove(&projectile) else {
                        continue;
                    };
                    let leftover = if let Some(p) = self
                        .players
                        .values_mut()
                        .find(|p| p.dimension == dim && p.entity_id == owner)
                    {
                        self.pending_events
                            .push(RuntimeEvent::PlayerInventoryChanged {
                                player_uuid: p.uuid,
                            });
                        p.give_stack(stack)
                    } else {
                        Some(stack)
                    };
                    if let Some(stack) = leftover {
                        let item_id = spawn_reward(
                            &mut rt.entities,
                            &mut self.pending_events,
                            dim,
                            pos,
                            Reward::Item(stack.item, stack.count),
                        )?;
                        rt.dropped_stacks.insert(item_id, stack);
                    }
                }
                trident::recover_landed(&mut rt.entities, &mut rt.dropped_stacks);
                // Direct kills already emitted their death event before this
                // tick. Physical removal may happen one tick later.
                entity_ev.events.retain(|event| match event {
                    RuntimeEvent::EntityEvent {
                        entity_id,
                        status: 3,
                        ..
                    } => before_ids.contains(entity_id),
                    _ => true,
                });
                entity_ev.flush_into(
                    &mut rt.entities,
                    &mut self.pending_events,
                    &mut pending_explosions,
                    &mut pending_falling,
                );

                let mut spawned_already = BTreeSet::new();
                let mut removed_already = BTreeSet::new();
                for ev_item in &self.pending_events[pre_entity_events..] {
                    match ev_item {
                        RuntimeEvent::EntitySpawned {
                            dimension,
                            entity_id,
                        } if *dimension == dim => {
                            spawned_already.insert(*entity_id);
                        }
                        RuntimeEvent::EntityRemoved {
                            dimension,
                            entity_id,
                        } if *dimension == dim => {
                            removed_already.insert(*entity_id);
                        }
                        _ => {}
                    }
                }

                let mut live_ids_after = BTreeSet::new();
                for tnt_pos in scheduled_tnt_positions {
                    let tnt_world = [
                        f64::from(tnt_pos.x) + 0.5,
                        f64::from(tnt_pos.y),
                        f64::from(tnt_pos.z) + 0.5,
                    ];
                    if let Ok(eid) = rt.entities.spawn_entity(EntityTypeId::TNT, dim, tnt_world) {
                        if let Some(ent) = rt.entities.get_mut(eid) {
                            ent.kind = EntityKindState::PrimedTnt(
                                ironleaf_sim::entities::PrimedTntState {
                                    fuse: 80,
                                    owner_id: None,
                                    block_state: block_from_name("tnt")
                                        .and_then(default_state)
                                        .unwrap_or(VanillaBlockState::AIR),
                                },
                            );
                            ent.data.set(data_idx::TNT_FUSE, EntityDataValue::Int(80));
                            ent.data.clear_dirty();
                        }
                        self.pending_events.push(RuntimeEvent::EntitySpawned {
                            dimension: dim,
                            entity_id: eid,
                        });
                    }
                }

                for ent in rt.entities.entities_mut() {
                    if ent.removed || ent.type_id == EntityTypeId::PLAYER {
                        continue;
                    }
                    if let EntityKindState::Item(item) = ent.kind
                        && let Some(stack) = rt.dropped_stacks.get_mut(&ent.id)
                    {
                        stack.count = item.count;
                    }
                    live_ids_after.insert(ent.id);
                    if !before_ids.contains(&ent.id) && !spawned_already.contains(&ent.id) {
                        self.pending_events.push(RuntimeEvent::EntitySpawned {
                            dimension: dim,
                            entity_id: ent.id,
                        });
                    }
                    ent.sync_kind_metadata();
                    if ent.data.has_dirty() {
                        let encoded = if ent.type_id == EntityTypeId::ITEM {
                            encode_item_entity_metadata(ent, rt.dropped_stacks.get(&ent.id), true)
                        } else {
                            ent.data.encode_wire_bytes(true)
                        };
                        ent.data.clear_dirty();
                        self.pending_events
                            .push(RuntimeEvent::EntityMetadataUpdated {
                                dimension: dim,
                                entity_id: ent.id,
                                encoded_metadata: encoded,
                            });
                    }
                }
                for old_id in before_ids {
                    if !live_ids_after.contains(&old_id) {
                        rt.dropped_stacks.remove(&old_id);
                        rt.cart_stacks.remove(&old_id);
                        if !removed_already.contains(&old_id) {
                            self.pending_events.push(RuntimeEvent::EntityRemoved {
                                dimension: dim,
                                entity_id: old_id,
                            });
                        }
                    }
                }
            }

            for (fpos, fstate) in pending_falling.drain(..) {
                let _ = rt.falling_blocks.spawn_falling(&mut bridge, fpos, fstate);
            }

            let edited_rs_end = bridge.edited_positions.len();
            let mut watch_rs = Vec::new();
            for &(ep, _) in &bridge.edited_positions[edited_rs_start..edited_rs_end] {
                watch_rs.push(ep);
            }
            let watch_states = collect_redstone_watch_states(&bridge, &watch_rs, edited_rs_start);
            let queued_bt = std::mem::take(&mut bridge.queued_block_ticks);
            let queued_ft = std::mem::take(&mut bridge.queued_fluid_ticks);
            bridge.flush_to_adapter_and_relight(&mut self.pending_events);
            sync_containers_from_redstone(rt, &mut self.players, &mut self.pending_events);
            // Ground origins need their original components until all transfers are resolved.
            for id in collected_items {
                rt.dropped_stacks.remove(&id);
            }
            sync_redstone_shadows_after_call(rt, &watch_states);
            flush_bridge_ticks(dim_state, rt, world_tick, queued_bt, queued_ft);

            rt.tick_rng = rng;
            rt.entities.purge_removed();
        }

        for (pos, owner) in self
            .dim_runtime_mut(dim)
            .redstone
            .take_attributed_warnings()
        {
            self.respond_to_shrieker(dim, pos, owner);
        }
        report.explosions_triggered += pending_explosions.len();
        for (edim, epos, power, fire, brk) in pending_explosions {
            let _ = self.apply_explosion(edim, epos, power, fire, brk);
        }
        Ok(())
    }

    fn respond_to_shrieker(&mut self, dim: DimensionId, pos: BlockPos, owner: Option<[u8; 16]>) {
        if owner.is_some_and(|id| {
            self.players
                .get(&id)
                .is_none_or(|p| p.spectator || p.dimension != dim || p.health <= 0.)
        }) {
            return;
        }
        if !self.monsters_enabled() || !self.rule_bool("spawn_wardens") {
            return;
        }
        if self.dim_runtime(dim).entities.entities().iter().any(|e| {
            !e.removed
                && e.type_id == EntityTypeId::WARDEN
                && distance_sq_to_block(e.pos, pos) <= 48. * 48.
        }) {
            return;
        }
        let now = self.world_tick;
        let mut affected = Vec::new();
        let mut level = 0;
        for p in self.players.values() {
            if p.dimension != dim
                || p.spectator
                || p.health <= 0.
                || (Some(p.uuid) != owner && distance_sq_to_block(p.position, pos) > 16. * 16.)
            {
                continue;
            }
            if let Some(&(last, old)) = self.warnings.get(&p.uuid) {
                let elapsed = now.saturating_sub(last);
                if elapsed < 200 {
                    return;
                }
                level = level.max(old.saturating_sub((elapsed / 12000).min(4) as u8));
            }
            affected.push(p.uuid);
        }
        if affected.is_empty() {
            return;
        }
        level = (level + 1).min(4);
        self.warnings
            .retain(|_, (last, level)| now.saturating_sub(*last) < 12000 * u64::from(*level));
        for id in affected {
            if self.warnings.len() >= ironleaf_storage::region_checkpoint::MAX_REGION_V2_PLAYERS
                && !self.warnings.contains_key(&id)
                && let Some((&oldest, _)) = self.warnings.iter().min_by_key(|(_, w)| w.0)
            {
                self.warnings.remove(&oldest);
            }
            self.warnings.insert(id, (now, level));
        }
        let nearby: Vec<_> = self
            .players
            .values()
            .filter(|p| {
                p.dimension == dim
                    && !p.spectator
                    && distance_sq_to_block(p.position, pos) <= 40. * 40.
            })
            .map(|p| p.uuid)
            .collect();
        for id in nearby {
            let _ = self.apply_status_effect_by_name(id, "darkness", 260, 0, false, false);
        }
        if level < 4 {
            return;
        }
        for _ in 0..20 {
            let rng = &mut self.dim_runtime_mut(dim).tick_rng;
            let x = pos.x + rng.next_int_inclusive(-5, 5);
            let z = pos.z + rng.next_int_inclusive(-5, 5);
            for y in (pos.y - 6..=pos.y + 6).rev() {
                if self
                    .get_block(dim, BlockPos { x, y: y - 1, z })
                    .is_ok_and(blocks::is_solid)
                    && (0..3).all(|dy| {
                        self.get_block(dim, BlockPos { x, y: y + dy, z })
                            .is_ok_and(blocks::is_air)
                    })
                {
                    let _ = self.spawn_mob(
                        dim,
                        EntityTypeId::WARDEN,
                        [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5],
                    );
                    return;
                }
            }
        }
    }

    fn tick_furnace(f: &mut RuntimeFurnaceState) {
        let recipe = f.input.as_ref().and_then(|inp| match f.blast_or_smoker {
            1 => find_blasting(inp.item),
            2 => find_smoking(inp.item),
            _ => find_smelting(inp.item),
        });
        let Some(rec) = recipe else {
            f.cook_progress = 0;
            if f.burn_time > 0 {
                f.burn_time -= 1;
            }
            return;
        };
        let result = RuntimeItemStack::new(VanillaItemId(u32::from(rec.result_item)), 1);
        if f.output
            .as_ref()
            .is_some_and(|out| out.count >= out.max_stack_size() || !out.can_stack_with(&result))
        {
            f.cook_progress = 0;
            f.burn_time = f.burn_time.saturating_sub(1);
            return;
        }
        if f.burn_time == 0
            && let Some(fuel) = f.fuel.as_mut()
        {
            let ticks = fuel.cooking_fuel_ticks() >> u32::from(f.blast_or_smoker != 0);
            if ticks > 0 && fuel.count > 0 {
                f.burn_time = ticks;
                f.burn_duration = ticks;
                fuel.count -= 1;
                if fuel.count == 0 {
                    f.fuel = (items::item_name(fuel.item) == Some("lava_bucket"))
                        .then(|| items::item_from_name("bucket"))
                        .flatten()
                        .map(|id| RuntimeItemStack::new(id, 1));
                }
            }
        }
        if f.burn_time == 0 {
            f.cook_progress = f.cook_progress.saturating_sub(2);
            return;
        }
        f.burn_time -= 1;
        f.cook_total = rec.effective_cooking_time().max(1);
        f.cook_progress = f.cook_progress.saturating_add(1);
        if f.cook_progress >= f.cook_total {
            f.cook_progress = 0;
            if let Some(inp) = f.input.as_mut() {
                if items::item_name(inp.item) == Some("wet_sponge")
                    && f.fuel.as_ref().and_then(|s| items::item_name(s.item)) == Some("bucket")
                    && let Some(id) = items::item_from_name("water_bucket")
                {
                    f.fuel = Some(RuntimeItemStack::new(id, 1));
                }
                inp.count = inp.count.saturating_sub(1);
                if inp.count == 0 {
                    f.input = None;
                }
            }
            if let Some(out) = f.output.as_mut() {
                out.count += 1;
            } else {
                f.output = Some(result);
            }
        }
    }

    fn check_player_portal(&mut self, uuid: [u8; 16]) -> Result<(), WorldRuntimeError> {
        let Some((dim, pos, yaw, pitch)) = self.players.get(&uuid).map(|p| {
            (
                p.dimension,
                BlockPos {
                    x: p.position[0].floor() as i32,
                    y: p.position[1].floor() as i32,
                    z: p.position[2].floor() as i32,
                },
                p.yaw,
                p.pitch,
            )
        }) else {
            return Ok(());
        };
        // A cold teleport may precede the terrain worker by several
        // ticks. Never infer a portal transition or abort other players'
        // simulation while waiting for the destination.
        let block = match self.get_block(dim, pos) {
            Ok(state) => state,
            Err(WorldRuntimeError::World(WorldError::Unavailable)) => return Ok(()),
            Err(err) => return Err(err),
        };
        let name = block_name(block).unwrap_or("");
        if name == "nether_portal" && matches!(dim, DimensionId::Overworld | DimensionId::Nether) {
            // Check the rule before touching the destination. Disabling entry
            // must leave the route home available for players in the Nether.
            let allowed =
                dim == DimensionId::Nether || self.rule_bool("allow_entering_nether_using_portals");
            let creative = self.players.get(&uuid).is_some_and(|p| p.creative);
            let delay = self
                .rule_i32(if creative {
                    "players_nether_portal_creative_delay"
                } else {
                    "players_nether_portal_default_delay"
                })
                .max(0) as u32;
            if self
                .players
                .get_mut(&uuid)
                .is_some_and(|p| p.portal_tracker.tick_with_delay(allowed, delay))
            {
                let dest_dim = if dim == DimensionId::Overworld {
                    DimensionId::Nether
                } else {
                    DimensionId::Overworld
                };
                let approx = PortalForcer::scale_coordinates(pos, dim, dest_dim);
                self.ensure_chunk(
                    dest_dim,
                    ChunkPos {
                        x: approx.x.div_euclid(16),
                        z: approx.z.div_euclid(16),
                    },
                )?;
                let sky_dark = weather_sky_darkness(&self.weather);
                let dim_state = self.dimensions.dimension_mut(dest_dim);
                let rt = if dest_dim == DimensionId::Nether {
                    &mut self.nether
                } else {
                    &mut self.overworld
                };
                let mut bridge = DimWorldBridge::new(
                    dest_dim,
                    dim_state,
                    rt.adapter.as_mut(),
                    &mut self.edit_budget,
                    &mut rt.block_deltas,
                    &mut rt.block_entities,
                    self.world_tick,
                    self.day_time,
                    sky_dark,
                    &self.gamerules,
                );
                let axis = get_property(block, "axis")
                    .and_then(PortalAxis::from_axis_str)
                    .unwrap_or(PortalAxis::X);
                let outcome = travel_nether_portal(dim, pos, &mut bridge, axis, yaw, pitch)?;
                bridge.flush_to_adapter_and_relight(&mut self.pending_events);
                self.travel_player_dimension(uuid, outcome.to_dimension, outcome.position)?;
            }
        } else if name == "end_portal" {
            let target_dim = if dim == DimensionId::End {
                DimensionId::Overworld
            } else {
                DimensionId::End
            };
            let respawn = self
                .players
                .get(&uuid)
                .and_then(|p| p.respawn.map(|(d, rp, _)| (d, rp)));
            let world_spawn = self.default_spawn_pos;
            let target_pos = if target_dim == DimensionId::End {
                END_SPAWN_POS
            } else {
                respawn
                    .filter(|(d, _)| *d == DimensionId::Overworld)
                    .map(|(_, rp)| rp)
                    .unwrap_or(world_spawn)
            };
            self.ensure_chunk(
                target_dim,
                ChunkPos {
                    x: target_pos.x.div_euclid(16),
                    z: target_pos.z.div_euclid(16),
                },
            )?;
            let sky_dark = weather_sky_darkness(&self.weather);
            let dim_state = self.dimensions.dimension_mut(target_dim);
            let rt = if target_dim == DimensionId::End {
                &mut self.end
            } else {
                &mut self.overworld
            };
            let mut bridge = DimWorldBridge::new(
                target_dim,
                dim_state,
                rt.adapter.as_mut(),
                &mut self.edit_budget,
                &mut rt.block_deltas,
                &mut rt.block_entities,
                self.world_tick,
                self.day_time,
                sky_dark,
                &self.gamerules,
            );
            let outcome = enter_end_portal(dim, &mut bridge, respawn, world_spawn)?;
            bridge.flush_to_adapter_and_relight(&mut self.pending_events);
            self.travel_player_dimension(uuid, outcome.to_dimension, outcome.position)?;
        } else if name == "end_gateway" && dim == DimensionId::End {
            let sky_dark = weather_sky_darkness(&self.weather);
            let dim_state = self.dimensions.dimension_mut(DimensionId::End);
            let mut gw = *self
                .end
                .end_gateways
                .entry(pos)
                .or_insert_with(|| EndGatewayState::new(pos));
            let mut bridge = DimWorldBridge::new(
                DimensionId::End,
                dim_state,
                self.end.adapter.as_mut(),
                &mut self.edit_budget,
                &mut self.end.block_deltas,
                &mut self.end.block_entities,
                self.world_tick,
                self.day_time,
                sky_dark,
                &self.gamerules,
            );
            let res = enter_end_gateway(&mut bridge, &mut gw)?;
            bridge.flush_to_adapter_and_relight(&mut self.pending_events);
            self.end.end_gateways.insert(pos, gw);
            if res.teleported {
                self.travel_player_dimension(uuid, DimensionId::End, res.destination)?;
            }
        } else if let Some(player) = self.players.get_mut(&uuid) {
            let _ = player.portal_tracker.tick(false, false);
        }
        Ok(())
    }

    pub fn drain_events(&mut self) -> Vec<RuntimeEvent> {
        std::mem::take(&mut self.pending_events)
    }

    fn collect_pickups_for_player(&mut self, player_uuid: [u8; 16]) {
        let Some((dim, player_eid, ppos, health)) = self
            .players
            .get(&player_uuid)
            .map(|p| (p.dimension, p.entity_id, p.position, p.health))
        else {
            return;
        };
        if health <= 0.0 {
            return;
        }
        let mut item_candidates: Vec<(i32, RuntimeItemStack)> = Vec::new();
        let mut xp_candidates: Vec<(i32, u32)> = Vec::new();
        {
            let rt = self.dim_runtime(dim);
            for ent in rt.entities.entities() {
                if ent.removed {
                    continue;
                }
                let dx = (ent.pos[0] - ppos[0]).abs();
                let dy = (ent.pos[1] - ppos[1]).abs();
                let dz = (ent.pos[2] - ppos[2]).abs();
                if dx > 1.5 || dz > 1.5 || dy > 1.75 {
                    continue;
                }
                match &ent.kind {
                    EntityKindState::Item(it)
                        if it.pickup_delay == 0 && it.count > 0 && it.item.is_valid() =>
                    {
                        if dx <= 1.3 && dz <= 1.3 {
                            let stack = rt.dropped_stacks.get(&ent.id).cloned().map_or_else(
                                || RuntimeItemStack::new(it.item, it.count),
                                |mut s| {
                                    s.count = it.count;
                                    s
                                },
                            );
                            item_candidates.push((ent.id, stack));
                        }
                    }
                    EntityKindState::XpOrb(orb) => {
                        xp_candidates.push((ent.id, orb.value));
                    }
                    _ => {}
                }
            }
        }

        for (eid, stack) in item_candidates {
            let orig_count = stack.count;
            let leftover = {
                let Some(player) = self.players.get_mut(&player_uuid) else {
                    break;
                };
                player.give_stack(stack)
            };
            let rem_count = leftover.as_ref().map_or(0, |s| s.count);
            let picked = orig_count.saturating_sub(rem_count);
            if picked == 0 {
                continue;
            }
            self.pending_events.push(RuntimeEvent::ItemPickedUp {
                dimension: dim,
                player_uuid,
                item_entity_id: eid,
                collector_entity_id: player_eid,
                count: picked,
            });
            self.pending_events
                .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
            let rt = self.dim_runtime_mut(dim);
            if rem_count == 0 {
                if let Some(ent) = rt.entities.get_mut(eid) {
                    ent.removed = true;
                }
                rt.dropped_stacks.remove(&eid);
                self.pending_events.push(RuntimeEvent::EntityRemoved {
                    dimension: dim,
                    entity_id: eid,
                });
            } else if let Some(ent) = rt.entities.get_mut(eid) {
                let mut picked_item = None;
                if let EntityKindState::Item(ref mut st) = ent.kind {
                    st.count = rem_count;
                    picked_item = Some(st.item);
                }
                if let Some(rem_stack) = leftover {
                    picked_item = Some(rem_stack.item);
                    if let Some(stored) = rt.dropped_stacks.get_mut(&eid) {
                        stored.count = rem_stack.count;
                    }
                }
                if let Some(it_id) = picked_item {
                    ent.data.set(
                        data_idx::ITEM_STACK,
                        EntityDataValue::ItemStack {
                            item: Some(it_id),
                            count: rem_count,
                        },
                    );
                }
            }
        }

        for (orb_id, xp_val) in xp_candidates {
            if let Some(player) = self.players.get_mut(&player_uuid) {
                player.add_xp(xp_val);
            }
            if let Some(ent) = self.dim_runtime_mut(dim).entities.get_mut(orb_id) {
                ent.removed = true;
            }
            self.pending_events
                .push(RuntimeEvent::PlayerExperienceChanged { player_uuid });
            self.pending_events.push(RuntimeEvent::EntityRemoved {
                dimension: dim,
                entity_id: orb_id,
            });
        }
        self.dim_runtime_mut(dim).entities.purge_removed();
    }

    pub fn entity_snapshot(
        &self,
        dim: DimensionId,
        entity_id: i32,
    ) -> Option<RuntimeEntitySnapshot> {
        let rt = self.dim_runtime(dim);
        let ent = rt.entities.get(entity_id)?;
        if ent.removed {
            return None;
        }
        Some(entity_instance_to_snapshot(
            ent,
            rt.dropped_stacks.get(&entity_id),
        ))
    }

    pub fn list_dimension_entities(&self, dim: DimensionId) -> Vec<RuntimeEntitySnapshot> {
        let rt = self.dim_runtime(dim);
        rt.entities
            .entities()
            .iter()
            .filter(|e| !e.removed && e.type_id != EntityTypeId::PLAYER)
            .map(|e| entity_instance_to_snapshot(e, rt.dropped_stacks.get(&e.id)))
            .collect()
    }

    /// Clears player effects (always) and inventory/XP (unless `keep_inventory`),
    /// spawning ground item & XP orb entities at death position.
    pub fn handle_player_death(&mut self, player_uuid: [u8; 16]) -> Result<(), WorldRuntimeError> {
        if self
            .players
            .get(&player_uuid)
            .is_some_and(|p| p.waiting_for_respawn)
        {
            return Ok(());
        }
        let _ = self.close_container(player_uuid);
        let player = self
            .players
            .get(&player_uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        // If even the bounded overflow is exhausted, keep the entire
        // inventory and XP for this death rather than lose a partial transfer.
        let needed = player.slots.iter().flatten().count()
            + usize::from(player.cursor.is_some())
            + usize::from(player.xp_level > 0);
        let transfer = !self.keep_inventory
            && self.dim_runtime(player.dimension).entities.loot_capacity() >= needed;
        let (dim, pos, old_level, drops) = {
            let player = self
                .players
                .get_mut(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            player.health = 0.0;
            player.effects = EffectSet::new();
            player.absorption = 0.0;
            player.shield_blocking = false;
            player.riptide_ticks = 0;
            player.riptide_stack = None;
            player.shield_disable_ticks = 0;
            player.waiting_for_respawn = true;
            player.has_client_loaded = false;
            player.sleeping = false;
            player.sleep_pos = None;
            player.fall_flying = false;
            player.fire_ticks = 0;
            player.freeze_ticks = 0;
            player.above_ground_ticks = 0;
            let mut drops = Vec::new();
            let old_level = player.xp_level;
            if transfer {
                for slot in &mut player.slots {
                    if let Some(stack) = slot.take() {
                        drops.push(stack);
                    }
                }
                if let Some(cur) = player.cursor.take() {
                    drops.push(cur);
                }
                player.xp_total = 0;
                player.xp_level = 0;
                player.xp_progress = 0.0;
            }
            (player.dimension, player.position, old_level, drops)
        };
        self.sync_player_entity_metadata(player_uuid);
        self.pending_events
            .push(RuntimeEvent::PlayerEffectsChanged { player_uuid });
        self.pending_events
            .push(RuntimeEvent::PlayerVitalsChanged { player_uuid });
        if transfer {
            for stack in drops {
                self.spawn_item_stack_entity(dim, pos, stack)?;
            }
            let xp_drop = (old_level.saturating_mul(7)).min(100);
            if xp_drop > 0 {
                self.spawn_loot_xp(dim, pos, xp_drop)?;
            }
            self.pending_events
                .push(RuntimeEvent::PlayerExperienceChanged { player_uuid });
            self.pending_events
                .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
        }
        Ok(())
    }

    /// Authoritatively resets player vitals & moves them to their respawn point (bed or world spawn)
    /// without emitting a duplicate `PlayerDimensionChanged` event.
    pub fn respawn_player(
        &mut self,
        player_uuid: [u8; 16],
    ) -> Result<PlayerRespawnInfo, WorldRuntimeError> {
        let _ = self.close_container(player_uuid);
        let (from_dim, old_eid, respawn_opt, yaw, pitch) = {
            let p = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            (p.dimension, p.entity_id, p.respawn, p.yaw, p.pitch)
        };
        let mut target_dim = self.default_spawn_dim;
        let mut target_block = self.default_spawn_pos;
        if let Some((rdim, rpos, forced)) = respawn_opt {
            if forced {
                target_dim = rdim;
                target_block = rpos;
            } else {
                let chunk = ChunkPos {
                    x: rpos.x.div_euclid(16),
                    z: rpos.z.div_euclid(16),
                };
                let _ = self.ensure_chunk(rdim, chunk);
                if let Ok(state) = self.get_block(rdim, rpos) {
                    let spawn = match block_name(state) {
                        Some("respawn_anchor") => self.anchor_respawn(rdim, rpos, state)?,
                        Some(name) if name.ends_with("_bed") => Some(rpos),
                        _ => None,
                    };
                    if let Some(valid) = spawn {
                        target_dim = rdim;
                        target_block = valid;
                    }
                }
            }
        }
        let dest_pos = [
            f64::from(target_block.x) + 0.5,
            f64::from(target_block.y),
            f64::from(target_block.z) + 0.5,
        ];
        let dest_chunk = ChunkPos {
            x: target_block.x.div_euclid(16),
            z: target_block.z.div_euclid(16),
        };
        self.ensure_chunk(target_dim, dest_chunk)?;
        if from_dim != target_dim {
            self.dim_runtime_mut(from_dim)
                .entities
                .remove_entity(old_eid);
            let new_eid = self.dim_runtime_mut(target_dim).entities.spawn_player(
                player_uuid,
                target_dim,
                dest_pos,
            );
            if let Some(p) = self.players.get_mut(&player_uuid) {
                p.dimension = target_dim;
                p.entity_id = new_eid;
            }
        } else if let Some(ent) = self.dim_runtime_mut(target_dim).entities.get_mut(old_eid) {
            ent.pos = dest_pos;
            ent.vel = [0.0; 3];
            ent.invulnerable_ticks = 0;
            ent.pending_player_hit = None;
        }
        let p = self
            .players
            .get_mut(&player_uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        p.position = dest_pos;
        p.first_good_pos = dest_pos;
        p.velocity = [0.0; 3];
        p.max_health = 20.0;
        p.health = p.max_health;
        p.invulnerable_ticks = 0;
        p.food = 20;
        p.saturation = 5.0;
        p.exhaustion = 0.0;
        p.air_ticks = 300;
        p.regen_timer = 0;
        p.starve_timer = 0;
        p.drown_timer = 0;
        p.absorption = 0.0;
        p.survival_input = None;
        p.last_survival_damage = None;
        p.fall_distance = 0.0;
        p.effects = EffectSet::new();
        p.open_container = None;
        p.waiting_for_respawn = false;
        p.has_client_loaded = false;
        p.client_load_timeout_ticks = CLIENT_LOAD_TIMEOUT_TICKS;
        p.fire_ticks = 0;
        p.freeze_ticks = 0;
        p.fall_flying = false;
        p.sleeping = false;
        p.sleep_pos = None;
        p.pose = EntityPose::Standing;
        p.eye_height = 1.62;
        p.above_ground_ticks = 0;
        let respawn_info = PlayerRespawnInfo {
            dimension: target_dim,
            position: dest_pos,
            yaw,
            pitch,
            health: p.health,
            food: p.food,
            saturation: p.saturation,
        };
        self.sync_player_entity_metadata(player_uuid);
        Ok(respawn_info)
    }

    fn allocate_player_container_id(&mut self, player_uuid: [u8; 16]) -> u8 {
        let Some(player) = self.players.get_mut(&player_uuid) else {
            return 1;
        };
        let cid = player.next_window_id;
        player.next_window_id = if cid >= 100 { 1 } else { cid + 1 };
        cid
    }

    pub fn open_block_container(
        &mut self,
        player_uuid: [u8; 16],
        mut pos: BlockPos,
    ) -> Result<Option<OpenedContainerInfo>, WorldRuntimeError> {
        let dim = self
            .players
            .get(&player_uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?
            .dimension;
        let state = self.get_block(dim, pos)?;
        let Some(bname) = block_name(state) else {
            return Ok(None);
        };
        let kind = match bname {
            "crafting_table" => RuntimeContainerKind::CraftingTable,
            "chest" | "trapped_chest" => {
                if let Some(partner) = self.find_double_chest_partner(dim, pos, state, bname) {
                    // Menu slots 0..27 always address the left half,
                    // independent of which lid opened this viewer's window.
                    let mut partner_pos = partner;
                    if get_property(state, "type") == Some("right") {
                        std::mem::swap(&mut pos, &mut partner_pos);
                    }
                    RuntimeContainerKind::DoubleChest { partner_pos }
                } else {
                    RuntimeContainerKind::Chest
                }
            }
            "barrel" => RuntimeContainerKind::Barrel,
            "shulker_box" => RuntimeContainerKind::ShulkerBox,
            _ if bname.ends_with("_shulker_box") => RuntimeContainerKind::ShulkerBox,
            "ender_chest" => RuntimeContainerKind::EnderChest,
            "furnace" => RuntimeContainerKind::Furnace,
            "blast_furnace" => RuntimeContainerKind::BlastFurnace,
            "smoker" => RuntimeContainerKind::Smoker,
            "brewing_stand" => RuntimeContainerKind::BrewingStand,
            "beacon" => RuntimeContainerKind::Beacon,
            "enchanting_table" => RuntimeContainerKind::EnchantingTable,
            "anvil" | "chipped_anvil" | "damaged_anvil" => RuntimeContainerKind::Anvil,
            "stonecutter" => RuntimeContainerKind::Stonecutter,
            "smithing_table" => RuntimeContainerKind::SmithingTable,
            "grindstone" => RuntimeContainerKind::Grindstone,
            "hopper" => RuntimeContainerKind::Hopper,
            "dispenser" => RuntimeContainerKind::Dispenser,
            "dropper" => RuntimeContainerKind::Dropper,
            _ => return Ok(None),
        };

        if !self.can_open_lock(dim, pos, player_uuid)
            || matches!(&kind, RuntimeContainerKind::DoubleChest {partner_pos} if !self.can_open_lock(dim, *partner_pos,player_uuid))
        {
            return Ok(None);
        }
        let _ = self.close_container(player_uuid);

        // Ensure persistent container storage entry exists in DimensionRuntime.
        match &kind {
            RuntimeContainerKind::Chest
            | RuntimeContainerKind::Barrel
            | RuntimeContainerKind::ShulkerBox => {
                self.dim_runtime_mut(dim)
                    .chest_slots
                    .entry(pos)
                    .or_insert_with(|| std::array::from_fn(|_| None));
            }
            RuntimeContainerKind::DoubleChest { partner_pos } => {
                let rt = self.dim_runtime_mut(dim);
                rt.chest_slots
                    .entry(pos)
                    .or_insert_with(|| std::array::from_fn(|_| None));
                rt.chest_slots
                    .entry(*partner_pos)
                    .or_insert_with(|| std::array::from_fn(|_| None));
            }
            RuntimeContainerKind::Furnace => {
                self.dim_runtime_mut(dim)
                    .furnaces
                    .entry(pos)
                    .or_insert_with(|| RuntimeFurnaceState {
                        blast_or_smoker: 0,
                        cook_total: 200,
                        ..RuntimeFurnaceState::default()
                    });
            }
            RuntimeContainerKind::BlastFurnace => {
                self.dim_runtime_mut(dim)
                    .furnaces
                    .entry(pos)
                    .or_insert_with(|| RuntimeFurnaceState {
                        blast_or_smoker: 1,
                        cook_total: 100,
                        ..RuntimeFurnaceState::default()
                    });
            }
            RuntimeContainerKind::Smoker => {
                self.dim_runtime_mut(dim)
                    .furnaces
                    .entry(pos)
                    .or_insert_with(|| RuntimeFurnaceState {
                        blast_or_smoker: 2,
                        cook_total: 100,
                        ..RuntimeFurnaceState::default()
                    });
            }
            RuntimeContainerKind::BrewingStand => {
                self.dim_runtime_mut(dim)
                    .brewing_stands
                    .entry(pos)
                    .or_default();
            }
            RuntimeContainerKind::Hopper => {
                self.dim_runtime_mut(dim)
                    .small_containers
                    .entry(pos)
                    .or_insert_with(|| vec![None; 5]);
            }
            RuntimeContainerKind::Dispenser | RuntimeContainerKind::Dropper => {
                self.dim_runtime_mut(dim)
                    .small_containers
                    .entry(pos)
                    .or_insert_with(|| vec![None; 9]);
            }
            _ => {}
        }

        let bookshelf_count = if matches!(kind, RuntimeContainerKind::EnchantingTable) {
            self.count_nearby_bookshelves(dim, pos)
        } else {
            0
        };
        let cid = self.allocate_player_container_id(player_uuid);
        let mut session = PlayerMenuSession::new(cid, self.config.seed as i32);
        session.bookshelf_count = bookshelf_count;
        if let Some(p) = self.players.get_mut(&player_uuid) {
            p.open_container = Some((cid, kind.clone(), Some(pos)));
            session.open_player_pos = Some(p.position);
            session.open_within_range =
                distance_sq_to_block(p.position, pos) <= CONTAINER_STILL_VALID_RANGE_SQ;
        }
        self.player_menus.insert(player_uuid, session);

        self.dim_runtime_mut(dim)
            .redstone
            .player_event(pos, "container_open", player_uuid);
        let slots = self.build_menu_slot_snapshot(player_uuid, &kind, Some(pos));
        let container_data = self.build_container_data(player_uuid, &kind, Some(pos));
        self.pending_events.push(RuntimeEvent::ContainerOpened {
            player_uuid,
            container_id: cid,
            kind: kind.clone(),
            pos: Some(pos),
        });
        let menu_type = kind.menu_type_id().unwrap_or(2);
        Ok(Some(OpenedContainerInfo {
            container_id: cid,
            menu_type,
            title: kind.default_title().to_owned(),
            kind,
            slots,
            container_data,
        }))
    }

    // A forced close (logout, death or workstation removal) cannot ask
    // the client to retry. Reserve a place for every owned input and the
    // cursor before the first transfer. Shared storage needs no reservation.
    fn reserve_menu_returns(
        &mut self,
        uuid: [u8; 16],
        dim: DimensionId,
        kind: &RuntimeContainerKind,
    ) -> Result<(), WorldRuntimeError> {
        let session = self
            .player_menus
            .get(&uuid)
            .ok_or(WorldError::Unavailable)?;
        let needed = session.owned_inputs(Some(kind)).len() + 1;
        let current = session.return_space.map_or(0, |(_, count)| count);
        if needed > current {
            self.dim_runtime_mut(dim)
                .entities
                .reserve_loot(needed - current)
                .map_err(|_| WorldError::Capacity)?;
            if let Some(menu) = self.player_menus.get_mut(&uuid) {
                menu.return_space = Some((dim, needed));
            }
        }
        Ok(())
    }

    // Auto-fill must leave the previous grid intact if all its contents
    // cannot move back to the inventory together.
    fn can_return_inputs(&self, uuid: [u8; 16], kind: &RuntimeContainerKind) -> bool {
        let (Some(player), Some(session)) = (self.players.get(&uuid), self.player_menus.get(&uuid))
        else {
            return false;
        };
        let mut next = player.clone();
        session
            .owned_inputs(Some(kind))
            .iter()
            .flatten()
            .all(|s| next.give_stack(s.clone()).is_none())
    }

    pub fn close_container(&mut self, player_uuid: [u8; 16]) -> Option<u8> {
        if let Some((dim, pos)) = self
            .players
            .get(&player_uuid)
            .and_then(|p| Some((p.dimension, p.open_container.as_ref()?.2?)))
        {
            self.dim_runtime_mut(dim)
                .redstone
                .player_event(pos, "container_close", player_uuid);
        }
        let open_kind = self
            .players
            .get(&player_uuid)
            .and_then(|p| p.open_container.as_ref().map(|(_, k, _)| k.clone()));
        let mut return_items: Vec<RuntimeItemStack> = Vec::new();
        let closed_id = if let Some(session) = self.player_menus.remove(&player_uuid) {
            if let Some((dim, count)) = session.return_space {
                self.dim_runtime_mut(dim).entities.release_loot(count);
            }
            return_items.extend(
                session
                    .owned_inputs(open_kind.as_ref())
                    .iter()
                    .flatten()
                    .cloned(),
            );
            Some(session.container_id)
        } else {
            self.players
                .get(&player_uuid)
                .and_then(|p| p.open_container.as_ref().map(|(cid, _, _)| *cid))
        };

        let mut drop_info = None;
        if let Some(p) = self.players.get_mut(&player_uuid) {
            p.open_container = None;
            if let Some(cur) = p.cursor.take() {
                return_items.push(cur);
            }
            let mut overflow = Vec::new();
            for item in return_items {
                if let Some(rem) = p.give_stack(item) {
                    overflow.push(rem);
                }
            }
            if !overflow.is_empty() {
                drop_info = Some((p.dimension, p.position, overflow));
            }
        }
        if let Some((dim, pos, overflow)) = drop_info {
            for stack in overflow {
                // A saved cursor may predate any interaction or reservation.
                // In that case its original player field remains durable.
                if self
                    .spawn_item_stack_entity(dim, pos, stack.clone())
                    .is_err()
                    && let Some(player) = self.players.get_mut(&player_uuid)
                {
                    debug_assert!(player.cursor.is_none());
                    player.cursor = Some(stack);
                }
            }
        }
        if let Some(cid) = closed_id {
            if cid > 0 {
                self.pending_events.push(RuntimeEvent::ContainerClosed {
                    player_uuid,
                    container_id: cid,
                });
            }
            self.pending_events
                .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
        }
        closed_id
    }

    /// Checks MC 26.3 `AbstractContainerMenu::stillValid` (`<= 8.0` blocks from block center or entity).
    pub fn is_open_container_still_valid(&self, player_uuid: [u8; 16]) -> bool {
        let Some(p) = self.players.get(&player_uuid) else {
            return false;
        };
        let Some((_, ref kind, pos_opt)) = p.open_container else {
            return true;
        };
        match kind {
            RuntimeContainerKind::Inventory => true,
            RuntimeContainerKind::StorageCart {
                id: villager_entity_id,
                ..
            }
            | RuntimeContainerKind::Merchant { villager_entity_id } => self
                .dim_runtime(p.dimension)
                .entities
                .get(*villager_entity_id)
                .is_some_and(|ent| {
                    !ent.removed
                        && distance_sq_points(p.position, ent.pos) <= CONTAINER_STILL_VALID_RANGE_SQ
                }),
            _ => {
                let Some(bp) = pos_opt else {
                    return false;
                };
                if distance_sq_to_block(p.position, bp) > CONTAINER_STILL_VALID_RANGE_SQ {
                    return false;
                }
                let Ok(state) = self.get_block(p.dimension, bp) else {
                    return false;
                };
                let Some(name) = block_name(state) else {
                    return false;
                };
                if let RuntimeContainerKind::DoubleChest { partner_pos } = kind {
                    return block_matches_container_kind(name, kind)
                        && distance_sq_to_block(p.position, *partner_pos)
                            <= CONTAINER_STILL_VALID_RANGE_SQ
                        && self.find_double_chest_partner(p.dimension, bp, state, name)
                            == Some(*partner_pos)
                        && self
                            .get_block(p.dimension, *partner_pos)
                            .is_ok_and(|partner| {
                                self.find_double_chest_partner(
                                    p.dimension,
                                    *partner_pos,
                                    partner,
                                    name,
                                ) == Some(bp)
                            });
                }
                block_matches_container_kind(name, kind)
                    && (!matches!(kind, RuntimeContainerKind::Chest)
                        || self
                            .find_double_chest_partner(p.dimension, bp, state, name)
                            .is_none())
            }
        }
    }

    fn should_auto_close_container(&self, player_uuid: [u8; 16]) -> bool {
        let Some(p) = self.players.get(&player_uuid) else {
            return false;
        };
        let Some((_, ref kind, pos_opt)) = p.open_container else {
            return false;
        };
        if matches!(kind, RuntimeContainerKind::Inventory) {
            return false;
        }
        if matches!(
            kind,
            RuntimeContainerKind::StorageCart { .. }
                | RuntimeContainerKind::Merchant { .. }
                | RuntimeContainerKind::DoubleChest { .. }
        ) {
            return !self.is_open_container_still_valid(player_uuid);
        }
        let Some(bp) = pos_opt else {
            return true;
        };
        let block_ok = self
            .get_block(p.dimension, bp)
            .ok()
            .and_then(block_name)
            .is_some_and(|bn| block_matches_container_kind(bn, kind));
        if !block_ok {
            return true;
        }
        let in_range = distance_sq_to_block(p.position, bp) <= CONTAINER_STILL_VALID_RANGE_SQ;
        if in_range {
            return false;
        }
        self.player_menus.get(&player_uuid).is_some_and(|sess| {
            sess.open_within_range || sess.open_player_pos.is_some_and(|op| op != p.position)
        })
    }

    pub fn validate_open_containers(&mut self) -> Vec<[u8; 16]> {
        let uuids: Vec<[u8; 16]> = self.players.keys().copied().collect();
        let mut closed = Vec::new();
        for uid in uuids {
            if self
                .players
                .get(&uid)
                .is_some_and(|p| p.open_container.is_some())
                && !self.is_open_container_still_valid(uid)
                && self.close_container(uid).is_some()
            {
                closed.push(uid);
            }
        }
        closed
    }

    pub fn select_bundle_item(
        &mut self,
        player_uuid: [u8; 16],
        container_id: u8,
        slot_idx: usize,
        selected_item_index: i32,
    ) -> Result<bool, WorldRuntimeError> {
        let (kind, pos) = {
            let p = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            if container_id == 0 {
                (RuntimeContainerKind::Inventory, None)
            } else {
                let Some((cid, k, bp)) = p.open_container.as_ref() else {
                    return Err(WorldRuntimeError::InvalidContainer(
                        "no open container".to_string(),
                    ));
                };
                if *cid != container_id {
                    return Err(WorldRuntimeError::InvalidContainer(
                        "container_id mismatch".to_string(),
                    ));
                }
                (k.clone(), *bp)
            }
        };
        let slots = self.build_menu_slot_snapshot(player_uuid, &kind, pos);
        let Some(Some(stack)) = slots.get(slot_idx) else {
            return Ok(false);
        };
        if !items::item_name(stack.item).is_some_and(|n| n.ends_with("bundle")) {
            return Ok(false);
        }
        let session = self
            .player_menus
            .entry(player_uuid)
            .or_insert_with(|| PlayerMenuSession::new(container_id, self.config.seed as i32));
        if selected_item_index < 0 {
            session.bundle_selected.remove(&slot_idx);
        } else {
            let cur = session
                .bundle_selected
                .get(&slot_idx)
                .copied()
                .unwrap_or(-1);
            if cur == selected_item_index {
                session.bundle_selected.remove(&slot_idx);
            } else {
                session
                    .bundle_selected
                    .insert(slot_idx, selected_item_index);
            }
        }
        Ok(true)
    }

    pub fn selected_bundle_item(&self, player_uuid: [u8; 16], slot_idx: usize) -> i32 {
        self.player_menus
            .get(&player_uuid)
            .and_then(|s| s.bundle_selected.get(&slot_idx).copied())
            .unwrap_or(-1)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn click_container_with_state(
        &mut self,
        player_uuid: [u8; 16],
        container_id: u8,
        client_state_id: i32,
        slot_num: i16,
        button_num: i8,
        mode: ContainerClickMode,
        creative: bool,
    ) -> Result<ContainerClickResult, WorldRuntimeError> {
        let server_state_id = self
            .players
            .get(&player_uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?
            .container_state_id;
        let state_mismatch = client_state_id != server_state_id;
        let mut res = self.click_container(
            player_uuid,
            container_id,
            slot_num,
            button_num,
            mode,
            creative,
        )?;
        if state_mismatch {
            res.needs_resync = true;
            if let Some(p) = self.players.get_mut(&player_uuid) {
                p.container_resync_needed = true;
            }
        }
        Ok(res)
    }

    pub fn click_container(
        &mut self,
        player_uuid: [u8; 16],
        container_id: u8,
        slot_num: i16,
        button_num: i8,
        mode: ContainerClickMode,
        creative: bool,
    ) -> Result<ContainerClickResult, WorldRuntimeError> {
        if container_id != 0 && self.should_auto_close_container(player_uuid) {
            let _ = self.close_container(player_uuid);
            return Err(WorldRuntimeError::InvalidContainer(
                "container no longer valid".to_string(),
            ));
        }
        let (dim, kind, pos, is_own_inv) = {
            let p = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            if container_id == 0 {
                (p.dimension, RuntimeContainerKind::Inventory, None, true)
            } else {
                let Some((active_id, active_kind, active_pos)) = p.open_container.as_ref() else {
                    return Err(WorldRuntimeError::InvalidContainer(
                        "no open container".to_string(),
                    ));
                };
                if *active_id != container_id {
                    return Err(WorldRuntimeError::InvalidContainer(
                        "container_id mismatch".to_string(),
                    ));
                }
                (p.dimension, active_kind.clone(), *active_pos, false)
            }
        };

        if !self.player_menus.contains_key(&player_uuid) {
            self.player_menus.insert(
                player_uuid,
                PlayerMenuSession::new(container_id, self.config.seed as i32),
            );
        }

        // Snapshot before state for diffing changed slots.
        let before_slots = self.build_menu_slot_snapshot(player_uuid, &kind, pos);
        let before_cursor = self
            .players
            .get(&player_uuid)
            .and_then(|p| p.cursor.clone());
        let before_xp = self.players.get(&player_uuid).map_or(0, |p| p.xp_level);
        let mut accepted = true;
        let mut merchant_offers_changed = false;

        let mut working = before_slots.clone();
        let mut cursor = before_cursor;

        if self.reserve_menu_returns(player_uuid, dim, &kind).is_err() {
            return Ok(self.finish_container_click(
                player_uuid,
                container_id,
                dim,
                &kind,
                pos,
                &before_slots,
                before_xp,
                false,
                false,
            ));
        }
        // Special handling for QuickCraft (drag-split) state machine.
        // Vanilla clients send slot_num == -999 for phase 0 (start) and phase 2 (end),
        // so this must run before checking slot_num == -999 or converting slot_num to usize.
        if mode == ContainerClickMode::QuickCraft {
            let phase = button_num & 0x03;
            let drag_type = (button_num >> 2) & 0x03;
            if let Some(session) = self.player_menus.get_mut(&player_uuid) {
                match phase {
                    0 => {
                        session.quick_craft_mode = Some(drag_type as u8);
                        session.quick_craft_slots.clear();
                    }
                    1 => {
                        if let Ok(slot_idx) = usize::try_from(slot_num)
                            && slot_idx < working.len()
                            && session.quick_craft_mode.is_some()
                            && !is_output_menu_slot(&kind, slot_idx)
                            && !session.quick_craft_slots.contains(&slot_idx)
                        {
                            session.quick_craft_slots.push(slot_idx);
                        }
                    }
                    2 => {
                        if let Some(cur) = cursor.as_mut() {
                            let targets: Vec<usize> = session
                                .quick_craft_slots
                                .iter()
                                .copied()
                                .filter(|&idx| {
                                    idx < working.len()
                                        && !is_output_menu_slot(&kind, idx)
                                        && can_place_in_menu_slot(&kind, idx, cur)
                                        && working[idx]
                                            .as_ref()
                                            .is_none_or(|ex| ex.can_stack_with(cur))
                                })
                                .collect();
                            if !targets.is_empty() {
                                if drag_type == 2 && creative {
                                    for idx in targets {
                                        let mut full = cur.clone();
                                        full.count = slot_max_count(&kind, idx, cur);
                                        working[idx] = Some(full);
                                    }
                                    cursor = None;
                                } else {
                                    let per_slot = if drag_type == 1 {
                                        1_u8
                                    } else {
                                        (cur.count / (targets.len() as u8)).max(1)
                                    };
                                    for idx in targets {
                                        if cur.count == 0 {
                                            break;
                                        }
                                        let max_s = slot_max_count(&kind, idx, cur);
                                        let existing_cnt =
                                            working[idx].as_ref().map_or(0, |s| s.count);
                                        let room = max_s.saturating_sub(existing_cnt);
                                        let put = per_slot.min(cur.count).min(room);
                                        if put > 0 {
                                            if let Some(ref mut ex) = working[idx] {
                                                ex.count += put;
                                            } else {
                                                let mut add_s = cur.clone();
                                                add_s.count = put;
                                                working[idx] = Some(add_s);
                                            }
                                            cur.count -= put;
                                        }
                                    }
                                    if cur.count == 0 {
                                        cursor = None;
                                    }
                                }
                            }
                        }
                        session.quick_craft_mode = None;
                        session.quick_craft_slots.clear();
                    }
                    _ => {
                        session.quick_craft_mode = None;
                        session.quick_craft_slots.clear();
                    }
                }
            }
            self.write_back_menu_slots(player_uuid, dim, &kind, pos, &working, cursor);
            self.refresh_derived_container_output(player_uuid, dim, &kind, pos);
            return Ok(self.finish_container_click(
                player_uuid,
                container_id,
                dim,
                &kind,
                pos,
                &before_slots,
                before_xp,
                true,
                false,
            ));
        }

        // Handle dropping cursor outside window (`slot_num == -999`).
        if (slot_num == -999 || mode == ContainerClickMode::Throw) && !self.can_drop_now(dim) {
            return Ok(self.finish_container_click(
                player_uuid,
                container_id,
                dim,
                &kind,
                pos,
                &before_slots,
                before_xp,
                false,
                false,
            ));
        }
        if slot_num == -999 {
            if mode == ContainerClickMode::Pickup && matches!(button_num, 0 | 1) {
                let at = self
                    .players
                    .get(&player_uuid)
                    .ok_or(WorldRuntimeError::PlayerNotFound)?
                    .position;
                self.throw_player_stack(player_uuid, None, button_num == 0, at)?;
            }
            return Ok(self.finish_container_click(
                player_uuid,
                container_id,
                dim,
                &kind,
                pos,
                &before_slots,
                before_xp,
                accepted,
                merchant_offers_changed,
            ));
        }

        let Ok(slot_idx) = usize::try_from(slot_num) else {
            return Ok(self.finish_container_click(
                player_uuid,
                container_id,
                dim,
                &kind,
                pos,
                &before_slots,
                before_xp,
                false,
                false,
            ));
        };
        if slot_idx >= before_slots.len() {
            return Ok(self.finish_container_click(
                player_uuid,
                container_id,
                dim,
                &kind,
                pos,
                &before_slots,
                before_xp,
                false,
                false,
            ));
        }

        // Clear stale quick-craft if another mode is used.
        if let Some(session) = self.player_menus.get_mut(&player_uuid) {
            session.quick_craft_mode = None;
            session.quick_craft_slots.clear();
        }

        // Output slot handling for crafting / anvil / stonecutter / smithing / grindstone / merchant!
        if is_output_menu_slot(&kind, slot_idx) && working[slot_idx].is_some() {
            let output_stack = working[slot_idx].clone();
            match mode {
                ContainerClickMode::Pickup
                | ContainerClickMode::QuickMove
                | ContainerClickMode::Swap
                | ContainerClickMode::Throw => {
                    if let Some(out_st) = output_stack {
                        let took = match mode {
                            ContainerClickMode::Pickup => {
                                let can_merge = match cursor.as_ref() {
                                    None => true,
                                    Some(c) => {
                                        c.can_stack_with(&out_st)
                                            && c.count.saturating_add(out_st.count)
                                                <= c.max_stack_size()
                                    }
                                };
                                if can_merge
                                    && self.consume_derived_output_inputs(
                                        player_uuid,
                                        dim,
                                        &kind,
                                        creative,
                                        &mut merchant_offers_changed,
                                    )
                                {
                                    if let Some(ref mut c) = cursor {
                                        c.count += out_st.count;
                                    } else {
                                        cursor = Some(out_st);
                                    }
                                    true
                                } else {
                                    false
                                }
                            }
                            ContainerClickMode::QuickMove => {
                                let mut crafted_any = false;
                                for _ in 0..64 {
                                    let cur_out = self
                                        .build_menu_slot_snapshot(player_uuid, &kind, pos)
                                        .get(slot_idx)
                                        .cloned()
                                        .flatten();
                                    let Some(st) = cur_out else { break };
                                    if !self.can_fit_in_player_inv(player_uuid, &st) {
                                        break;
                                    }
                                    if !self.consume_derived_output_inputs(
                                        player_uuid,
                                        dim,
                                        &kind,
                                        creative,
                                        &mut merchant_offers_changed,
                                    ) {
                                        break;
                                    }
                                    if let Some(p) = self.players.get_mut(&player_uuid) {
                                        let _ = p.give_stack(st);
                                    }
                                    self.refresh_derived_container_output(
                                        player_uuid,
                                        dim,
                                        &kind,
                                        pos,
                                    );
                                    crafted_any = true;
                                }
                                if crafted_any {
                                    if let Some(p) = self.players.get_mut(&player_uuid) {
                                        p.cursor = cursor;
                                    }
                                    return Ok(self.finish_container_click(
                                        player_uuid,
                                        container_id,
                                        dim,
                                        &kind,
                                        pos,
                                        &before_slots,
                                        before_xp,
                                        true,
                                        merchant_offers_changed,
                                    ));
                                }
                                false
                            }
                            ContainerClickMode::Swap => {
                                let target_menu_idx = swap_target_menu_index(
                                    &kind,
                                    is_own_inv,
                                    i32::from(button_num),
                                );
                                if let Some(tidx) = target_menu_idx
                                    && working.get(tidx).is_some_and(Option::is_none)
                                    && self.consume_derived_output_inputs(
                                        player_uuid,
                                        dim,
                                        &kind,
                                        creative,
                                        &mut merchant_offers_changed,
                                    )
                                {
                                    // Write direct player swap slot
                                    if let Some(p) = self.players.get_mut(&player_uuid) {
                                        let pslot = if button_num == 40 {
                                            40
                                        } else {
                                            usize::from((button_num as u8).min(8))
                                        };
                                        p.slots[pslot] = Some(out_st);
                                    }
                                    true
                                } else {
                                    false
                                }
                            }
                            ContainerClickMode::Throw => {
                                if cursor.is_some() {
                                    false
                                } else if button_num == 1 {
                                    let target_item = out_st.item;
                                    let mut dropped_any = false;
                                    for _ in 0..64 {
                                        let cur_out = self
                                            .build_menu_slot_snapshot(player_uuid, &kind, pos)
                                            .get(slot_idx)
                                            .cloned()
                                            .flatten();
                                        let Some(st) = cur_out else { break };
                                        if st.item != target_item || !self.can_drop_now(dim) {
                                            break;
                                        }
                                        if !self.consume_derived_output_inputs(
                                            player_uuid,
                                            dim,
                                            &kind,
                                            creative,
                                            &mut merchant_offers_changed,
                                        ) {
                                            break;
                                        }
                                        if let Some((pdim, ppos)) = self
                                            .players
                                            .get(&player_uuid)
                                            .map(|p| (p.dimension, p.position))
                                        {
                                            self.spawn_item_stack_entity(pdim, ppos, st)?;
                                        }
                                        self.refresh_derived_container_output(
                                            player_uuid,
                                            dim,
                                            &kind,
                                            pos,
                                        );
                                        dropped_any = true;
                                    }
                                    dropped_any
                                } else if self.consume_derived_output_inputs(
                                    player_uuid,
                                    dim,
                                    &kind,
                                    creative,
                                    &mut merchant_offers_changed,
                                ) {
                                    if let Some((pdim, ppos)) = self
                                        .players
                                        .get(&player_uuid)
                                        .map(|p| (p.dimension, p.position))
                                    {
                                        self.spawn_item_stack_entity(pdim, ppos, out_st)?;
                                    }
                                    true
                                } else {
                                    false
                                }
                            }
                            _ => false,
                        };
                        accepted = took;
                        if took
                            && mode != ContainerClickMode::Swap
                            && let Some(p) = self.players.get_mut(&player_uuid)
                        {
                            p.cursor = cursor;
                        }
                        self.refresh_derived_container_output(player_uuid, dim, &kind, pos);
                        return Ok(self.finish_container_click(
                            player_uuid,
                            container_id,
                            dim,
                            &kind,
                            pos,
                            &before_slots,
                            before_xp,
                            accepted,
                            merchant_offers_changed,
                        ));
                    }
                }
                _ => {
                    return Ok(self.finish_container_click(
                        player_uuid,
                        container_id,
                        dim,
                        &kind,
                        pos,
                        &before_slots,
                        before_xp,
                        false,
                        false,
                    ));
                }
            }
        }

        // Standard slot manipulation for all 7 modes.
        match mode {
            ContainerClickMode::Pickup => {
                if is_output_menu_slot(&kind, slot_idx) || is_furnace_output_slot(&kind, slot_idx) {
                    if cursor.is_none()
                        && let Some(st) = working[slot_idx].take()
                    {
                        cursor = Some(st);
                    } else if let Some(ref mut c) = cursor
                        && let Some(ref mut st) = working[slot_idx]
                        && c.can_stack_with(st)
                    {
                        let room = c.max_stack_size().saturating_sub(c.count);
                        let move_cnt = st.count.min(room);
                        c.count += move_cnt;
                        st.count -= move_cnt;
                        if st.count == 0 {
                            working[slot_idx] = None;
                        }
                    } else {
                        accepted = false;
                    }
                } else {
                    match (cursor.take(), working[slot_idx].take()) {
                        (None, None) => {}
                        (None, Some(mut st)) => {
                            if button_num == 1 && st.count > 1 {
                                let take = st.count.div_ceil(2);
                                let mut c_st = st.clone();
                                c_st.count = take;
                                st.count -= take;
                                cursor = Some(c_st);
                                working[slot_idx] = Some(st);
                            } else {
                                cursor = Some(st);
                            }
                        }
                        (Some(mut c_st), None) => {
                            if !can_place_in_menu_slot(&kind, slot_idx, &c_st) {
                                cursor = Some(c_st);
                                accepted = false;
                            } else if button_num == 1 && c_st.count > 1 {
                                let mut one = c_st.clone();
                                one.count = 1;
                                c_st.count -= 1;
                                working[slot_idx] = Some(one);
                                cursor = Some(c_st);
                            } else {
                                let limit = slot_max_count(&kind, slot_idx, &c_st);
                                if c_st.count > limit {
                                    let mut placed = c_st.clone();
                                    placed.count = limit;
                                    c_st.count -= limit;
                                    working[slot_idx] = Some(placed);
                                    cursor = Some(c_st);
                                } else {
                                    working[slot_idx] = Some(c_st);
                                }
                            }
                        }
                        (Some(mut c_st), Some(mut s_st)) => {
                            if !can_place_in_menu_slot(&kind, slot_idx, &c_st) {
                                cursor = Some(c_st);
                                working[slot_idx] = Some(s_st);
                                accepted = false;
                            } else if c_st.can_stack_with(&s_st) {
                                let max_s = slot_max_count(&kind, slot_idx, &s_st);
                                let room = max_s.saturating_sub(s_st.count);
                                let move_cnt = if button_num == 1 {
                                    1.min(room).min(c_st.count)
                                } else {
                                    c_st.count.min(room)
                                };
                                s_st.count += move_cnt;
                                c_st.count -= move_cnt;
                                working[slot_idx] = Some(s_st);
                                cursor = (c_st.count > 0).then_some(c_st);
                            } else if c_st.count <= slot_max_count(&kind, slot_idx, &c_st) {
                                working[slot_idx] = Some(c_st);
                                cursor = Some(s_st);
                            } else {
                                working[slot_idx] = Some(s_st);
                                cursor = Some(c_st);
                            }
                        }
                    }
                }
            }
            ContainerClickMode::QuickMove => {
                if let Some(mut st) = working[slot_idx].take() {
                    let container_len = menu_container_len(&kind, is_own_inv);
                    let mut target_ranges: Vec<std::ops::Range<usize>> = Vec::new();
                    if is_own_inv {
                        if (5..=8).contains(&slot_idx) || slot_idx == 45 {
                            target_ranges.push(9..45);
                        } else {
                            if let Some(armor_slot) = armor_menu_slot_for_item(&st)
                                && working[armor_slot].is_none()
                            {
                                target_ranges.push(armor_slot..(armor_slot + 1));
                            }
                            if st.equip_slot() == Some(EquipSlot::Offhand) && working[45].is_none()
                            {
                                target_ranges.push(45..46);
                            }
                            if (9..36).contains(&slot_idx) {
                                target_ranges.push(36..45);
                            } else if (36..45).contains(&slot_idx) {
                                target_ranges.push(9..36);
                            } else {
                                target_ranges.push(9..45);
                            }
                        }
                    } else if slot_idx < container_len {
                        let player_end = container_len + 36;
                        target_ranges.push(container_len..player_end);
                    } else {
                        target_ranges.push(0..container_len);
                        let main_start = container_len;
                        let hotbar_start = container_len + 27;
                        let player_end = container_len + 36;
                        if slot_idx < hotbar_start {
                            target_ranges.push(hotbar_start..player_end);
                        } else {
                            target_ranges.push(main_start..hotbar_start);
                        }
                    }

                    // Merge into existing matching stacks first.
                    for range in &target_ranges {
                        for tidx in range.clone() {
                            if st.count == 0 {
                                break;
                            }
                            if is_output_menu_slot(&kind, tidx)
                                || is_furnace_output_slot(&kind, tidx)
                                || !can_place_in_menu_slot(&kind, tidx, &st)
                            {
                                continue;
                            }
                            if let Some(ref mut existing) = working[tidx]
                                && existing.can_stack_with(&st)
                            {
                                let max_s = slot_max_count(&kind, tidx, existing);
                                let room = max_s.saturating_sub(existing.count);
                                let add = st.count.min(room);
                                existing.count += add;
                                st.count -= add;
                            }
                        }
                    }
                    // Then fill empty slots.
                    for range in &target_ranges {
                        for tidx in range.clone() {
                            if st.count == 0 {
                                break;
                            }
                            if is_output_menu_slot(&kind, tidx)
                                || is_furnace_output_slot(&kind, tidx)
                                || !can_place_in_menu_slot(&kind, tidx, &st)
                            {
                                continue;
                            }
                            if working[tidx].is_none() {
                                let max_s = slot_max_count(&kind, tidx, &st);
                                let put = st.count.min(max_s);
                                let mut placed = st.clone();
                                placed.count = put;
                                working[tidx] = Some(placed);
                                st.count -= put;
                            }
                        }
                    }
                    if st.count > 0 {
                        working[slot_idx] = Some(st);
                    }
                }
            }
            ContainerClickMode::Swap => {
                if let Some(target_idx) =
                    swap_target_menu_index(&kind, is_own_inv, i32::from(button_num))
                    && target_idx < working.len()
                    && target_idx != slot_idx
                {
                    let a = working[slot_idx].clone();
                    let b = working[target_idx].clone();
                    let ok_a = b.as_ref().is_none_or(|st| {
                        can_place_in_menu_slot(&kind, slot_idx, st)
                            && st.count <= slot_max_count(&kind, slot_idx, st)
                    });
                    let ok_b = a.as_ref().is_none_or(|st| {
                        can_place_in_menu_slot(&kind, target_idx, st)
                            && st.count <= slot_max_count(&kind, target_idx, st)
                    });
                    if ok_a && ok_b {
                        working[slot_idx] = b;
                        working[target_idx] = a;
                    } else {
                        accepted = false;
                    }
                } else {
                    accepted = false;
                }
            }
            ContainerClickMode::Clone => {
                if creative
                    && cursor.is_none()
                    && let Some(ref st) = working[slot_idx]
                {
                    let mut cloned = st.clone();
                    cloned.count = st.max_stack_size();
                    cursor = Some(cloned);
                } else {
                    accepted = false;
                }
            }
            ContainerClickMode::Throw => {
                if let Some(ref mut st) = working[slot_idx] {
                    let drop_cnt = if button_num == 1 { st.count } else { 1 };
                    let mut dropped = st.clone();
                    dropped.count = drop_cnt;
                    if st.count <= drop_cnt {
                        working[slot_idx] = None;
                    } else {
                        st.count -= drop_cnt;
                    }
                    if let Some((pdim, ppos)) = self
                        .players
                        .get(&player_uuid)
                        .map(|p| (p.dimension, p.position))
                    {
                        self.spawn_item_stack_entity(pdim, ppos, dropped)?;
                    }
                }
            }
            ContainerClickMode::PickupAll => {
                let slot_blocked =
                    working[slot_idx].is_some() && !is_output_menu_slot(&kind, slot_idx);
                if !slot_blocked && let Some(ref mut c_st) = cursor {
                    let max_s = c_st.max_stack_size();
                    if c_st.count < max_s && !working.is_empty() {
                        let reverse = button_num != 0;
                        let indices: Vec<usize> = if reverse {
                            (0..working.len()).rev().collect()
                        } else {
                            (0..working.len()).collect()
                        };
                        for pass in 0..2 {
                            for &idx in &indices {
                                if c_st.count >= max_s {
                                    break;
                                }
                                if is_output_menu_slot(&kind, idx) {
                                    continue;
                                }
                                if let Some(s_st) = working[idx].as_mut()
                                    && s_st.can_stack_with(c_st)
                                    && (pass != 0 || s_st.count != s_st.max_stack_size())
                                {
                                    let room = max_s.saturating_sub(c_st.count);
                                    let take = s_st.count.min(room);
                                    c_st.count += take;
                                    s_st.count -= take;
                                    if s_st.count == 0 {
                                        working[idx] = None;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            ContainerClickMode::QuickCraft => {}
        }

        self.write_back_menu_slots(player_uuid, dim, &kind, pos, &working, cursor);
        self.refresh_derived_container_output(player_uuid, dim, &kind, pos);
        Ok(self.finish_container_click(
            player_uuid,
            container_id,
            dim,
            &kind,
            pos,
            &before_slots,
            before_xp,
            accepted,
            merchant_offers_changed,
        ))
    }

    pub fn click_container_button(
        &mut self,
        player_uuid: [u8; 16],
        container_id: u8,
        button_id: i32,
    ) -> Result<ContainerClickResult, WorldRuntimeError> {
        let (dim, kind, pos) = {
            let p = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            let Some((cid, k, ppos)) = p.open_container.as_ref() else {
                return Err(WorldRuntimeError::InvalidContainer(
                    "no open container".to_string(),
                ));
            };
            if *cid != container_id {
                return Err(WorldRuntimeError::InvalidContainer(
                    "container_id mismatch".to_string(),
                ));
            }
            (p.dimension, k.clone(), *ppos)
        };
        let before_slots = self.build_menu_slot_snapshot(player_uuid, &kind, pos);
        let before_xp = self.players.get(&player_uuid).map_or(0, |p| p.xp_level);
        let mut accepted = false;

        match kind {
            RuntimeContainerKind::EnchantingTable => {
                if let Ok(btn) = usize::try_from(button_id)
                    && btn < 3
                {
                    let (target_opt, lapis_cnt, xp_lvl, shelves, eseed) = {
                        let sess = self.player_menus.get(&player_uuid);
                        let t = sess.and_then(|s| s.temp_slots[0].clone());
                        let l = sess.and_then(|s| s.temp_slots[1].clone());
                        let xp = self.players.get(&player_uuid).map_or(0, |p| p.xp_level);
                        (
                            t,
                            l.as_ref()
                                .filter(|s| items::item_name(s.item) == Some("lapis_lazuli"))
                                .map_or(0, |s| s.count),
                            xp,
                            sess.map_or(0, |s| s.bookshelf_count),
                            sess.map_or(0, |s| s.enchant_seed),
                        )
                    };
                    let lapis_cost = (btn as u8) + 1;
                    if let Some(mut item_stack) = target_opt
                        && lapis_cnt >= lapis_cost
                    {
                        let opts = item_stack.enchant_options(eseed, shelves);
                        let opt = &opts[btn];
                        if opt.cost > 0
                            && xp_lvl >= opt.cost.max(u32::from(lapis_cost))
                            && !opt.enchantments.is_empty()
                        {
                            if items::item_name(item_stack.item) == Some("book")
                                && let Some(eb) = items::item_from_name("enchanted_book")
                            {
                                item_stack.item = eb;
                                item_stack.with_enchantments(&opt.enchantments, true);
                            } else {
                                item_stack.with_enchantments(&opt.enchantments, false);
                            }
                            if let Some(p) = self.players.get_mut(&player_uuid) {
                                p.pay_levels(u32::from(lapis_cost));
                            }
                            if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                                sess.temp_slots[0] = Some(item_stack);
                                if let Some(ref mut lap) = sess.temp_slots[1] {
                                    if lap.count <= lapis_cost {
                                        sess.temp_slots[1] = None;
                                    } else {
                                        lap.count -= lapis_cost;
                                    }
                                }
                                sess.enchant_seed = mob_behaviors::splitmix64(
                                    sess.enchant_seed as u64 ^ self.world_tick,
                                ) as i32;
                            }
                            accepted = true;
                        }
                    }
                }
            }
            RuntimeContainerKind::Stonecutter => {
                if let Ok(idx) = usize::try_from(button_id)
                    && let Some(sess) = self.player_menus.get_mut(&player_uuid)
                    && let Some(ref inp) = sess.temp_slots[0]
                    && let Some(&(global_idx, rec)) = stonecutter_options(inp.item).get(idx)
                {
                    sess.selected_recipe = Some(global_idx);
                    sess.temp_slots[1] = Some(RuntimeItemStack::new(
                        VanillaItemId(u32::from(rec.result_item)),
                        rec.result_count,
                    ));
                    accepted = true;
                }
            }
            _ => {}
        }

        Ok(self.finish_container_click(
            player_uuid,
            container_id,
            dim,
            &kind,
            pos,
            &before_slots,
            before_xp,
            accepted,
            false,
        ))
    }

    pub fn rename_open_anvil_item(
        &mut self,
        player_uuid: [u8; 16],
        name: &str,
    ) -> Result<ContainerClickResult, WorldRuntimeError> {
        let (dim, cid, kind, pos) = {
            let p = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            let Some((cid, k, ppos)) = p.open_container.as_ref() else {
                return Err(WorldRuntimeError::InvalidContainer(
                    "no open container".to_string(),
                ));
            };
            (p.dimension, *cid, k.clone(), *ppos)
        };
        if !matches!(kind, RuntimeContainerKind::Anvil) {
            return Err(WorldRuntimeError::InvalidContainer(
                "open container is not anvil".to_string(),
            ));
        }
        let before_slots = self.build_menu_slot_snapshot(player_uuid, &kind, pos);
        let before_xp = self.players.get(&player_uuid).map_or(0, |p| p.xp_level);
        let cleaned: String = name
            .chars()
            .filter(|c| !c.is_control() && *c != '§')
            .collect();
        if cleaned.encode_utf16().count() > 50 {
            return Err(WorldRuntimeError::InvalidContainer(
                "anvil name too long".into(),
            ));
        }
        if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
            sess.rename_text = Some(cleaned);
        }
        self.refresh_derived_container_output(player_uuid, dim, &kind, pos);
        Ok(self.finish_container_click(
            player_uuid,
            cid,
            dim,
            &kind,
            pos,
            &before_slots,
            before_xp,
            true,
            false,
        ))
    }

    pub fn select_merchant_trade(
        &mut self,
        player_uuid: [u8; 16],
        offer_idx: i32,
    ) -> Result<ContainerClickResult, WorldRuntimeError> {
        let (dim, cid, kind, pos, villager_id) = {
            let p = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            let Some((cid, k, ppos)) = p.open_container.as_ref() else {
                return Err(WorldRuntimeError::InvalidContainer(
                    "no open container".to_string(),
                ));
            };
            let RuntimeContainerKind::Merchant { villager_entity_id } = k else {
                return Err(WorldRuntimeError::InvalidContainer(
                    "open container is not merchant".to_string(),
                ));
            };
            (p.dimension, *cid, k.clone(), *ppos, *villager_entity_id)
        };
        let Ok(idx) = usize::try_from(offer_idx) else {
            return Err(WorldRuntimeError::InvalidContainer(
                "negative trade index".to_string(),
            ));
        };
        let offer = {
            let ent = self.dim_runtime(dim).entities.get(villager_id).ok_or(
                WorldRuntimeError::Entity(EntityManagerError::EntityNotFound(villager_id)),
            )?;
            let EntityKindState::Mob(ref brain) = ent.kind else {
                return Err(WorldRuntimeError::Trade(TradeError::NotAVillager));
            };
            let v = brain
                .villager
                .as_ref()
                .ok_or(WorldRuntimeError::Trade(TradeError::NotAVillager))?;
            v.offers
                .get(idx)
                .cloned()
                .ok_or(WorldRuntimeError::Trade(TradeError::InvalidOfferIndex))?
        };
        let before_slots = self.build_menu_slot_snapshot(player_uuid, &kind, pos);
        let before_xp = self.players.get(&player_uuid).map_or(0, |p| p.xp_level);

        self.reserve_menu_returns(player_uuid, dim, &kind)?;
        if !self.can_return_inputs(player_uuid, &kind) {
            return Err(WorldError::Capacity.into());
        }
        // Return existing payment slots 0/1 to player inventory before auto-filling.
        if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
            sess.selected_trade = Some(idx);
            let old0 = sess.temp_slots[0].take();
            let old1 = sess.temp_slots[1].take();
            sess.temp_slots[2] = None;
            if let Some(p) = self.players.get_mut(&player_uuid) {
                for s in [old0, old1].into_iter().flatten() {
                    let _ = p.give_stack(s);
                }
                if !offer.is_out_of_stock() {
                    let pull_a = pull_matching_from_player_inv(
                        p,
                        offer.base_cost_a_item,
                        offer.effective_cost_a(),
                    );
                    let pull_b = offer.cost_b_item.and_then(|cb| {
                        (offer.cost_b_count > 0)
                            .then(|| pull_matching_from_player_inv(p, cb, offer.cost_b_count))
                            .flatten()
                    });
                    if let Some(s) = self.player_menus.get_mut(&player_uuid) {
                        s.temp_slots[0] = pull_a;
                        s.temp_slots[1] = pull_b;
                    }
                }
            }
        }
        self.refresh_derived_container_output(player_uuid, dim, &kind, pos);
        Ok(self.finish_container_click(
            player_uuid,
            cid,
            dim,
            &kind,
            pos,
            &before_slots,
            before_xp,
            true,
            false,
        ))
    }

    pub fn place_recipe_in_open_grid(
        &mut self,
        player_uuid: [u8; 16],
        container_id: u8,
        recipe_display_id: usize,
        use_max_items: bool,
    ) -> Result<ContainerClickResult, WorldRuntimeError> {
        let (dim, kind, pos, grid_w) = {
            let p = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            if container_id == 0 {
                (p.dimension, RuntimeContainerKind::Inventory, None, 2_usize)
            } else {
                let Some((cid, k, ppos)) = p.open_container.as_ref() else {
                    return Err(WorldRuntimeError::InvalidContainer(
                        "no open container".to_string(),
                    ));
                };
                if *cid != container_id {
                    return Err(WorldRuntimeError::InvalidContainer(
                        "container_id mismatch".to_string(),
                    ));
                }
                let w = match k {
                    RuntimeContainerKind::CraftingTable => 3,
                    _ => {
                        return Err(WorldRuntimeError::InvalidContainer(
                            "not a crafting container".to_string(),
                        ));
                    }
                };
                (p.dimension, k.clone(), *ppos, w)
            }
        };
        let entry =
            RECIPE_INDEX
                .get(recipe_display_id)
                .ok_or(WorldRuntimeError::InvalidContainer(
                    "unknown recipe_display_id".to_string(),
                ))?;
        let before_slots = self.build_menu_slot_snapshot(player_uuid, &kind, pos);
        let before_xp = self.players.get(&player_uuid).map_or(0, |p| p.xp_level);

        self.player_menus
            .entry(player_uuid)
            .or_insert_with(|| PlayerMenuSession::new(container_id, self.config.seed as i32));
        self.reserve_menu_returns(player_uuid, dim, &kind)?;
        if !self.can_return_inputs(player_uuid, &kind) {
            return Err(WorldError::Capacity.into());
        }
        // Return existing crafting grid items to player inventory first.
        if let Some(sess) = self.player_menus.get_mut(&player_uuid)
            && let Some(p) = self.players.get_mut(&player_uuid)
        {
            for slot in &mut sess.craft_slots {
                if let Some(st) = slot.take() {
                    let _ = p.give_stack(st);
                }
            }
        }

        // Collect required ingredient slots (grid position -> IngredientRef).
        let mut needed: Vec<(usize, ironleaf_sim::vanilla_recipes::IngredientRef)> = Vec::new();
        match entry.kind {
            RecipeType::CraftingShaped => {
                if let Some(rec) = SHAPED_RECIPES.get(usize::from(entry.sub_index))
                    && usize::from(rec.width) <= grid_w
                    && usize::from(rec.height) <= grid_w
                {
                    for y in 0..usize::from(rec.height) {
                        for x in 0..usize::from(rec.width) {
                            let ing = rec.pattern[y * 3 + x];
                            if !ing.is_empty() {
                                needed.push((y * grid_w + x, ing));
                            }
                        }
                    }
                }
            }
            RecipeType::CraftingShapeless => {
                if let Some(rec) = SHAPELESS_RECIPES.get(usize::from(entry.sub_index))
                    && usize::from(rec.ing_len) <= grid_w * grid_w
                {
                    let start = usize::from(rec.ing_start);
                    let len = usize::from(rec.ing_len);
                    for (idx, &ing) in SHAPELESS_INGREDIENTS[start..start + len].iter().enumerate()
                    {
                        needed.push((idx, ing));
                    }
                }
            }
            _ => {}
        }

        let iterations = if use_max_items { 64 } else { 1 };
        let mut accepted = false;
        for _ in 0..iterations {
            let mut pulled: Vec<(usize, RuntimeItemStack)> = Vec::new();
            let mut ok = !needed.is_empty();
            if let Some(p) = self.players.get_mut(&player_uuid) {
                for &(gidx, ing) in &needed {
                    if let Some(st) = pull_ingredient_from_player_inv(p, ing) {
                        pulled.push((gidx, st));
                    } else {
                        ok = false;
                        break;
                    }
                }
                if !ok {
                    for (_, st) in pulled {
                        let _ = p.give_stack(st);
                    }
                    break;
                }
            }
            if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                for (gidx, st) in pulled {
                    if let Some(ref mut ex) = sess.craft_slots[gidx] {
                        if ex.can_stack_with(&st) && ex.count < ex.max_stack_size() {
                            ex.count += 1;
                        }
                    } else {
                        sess.craft_slots[gidx] = Some(st);
                    }
                }
                accepted = true;
            }
        }
        self.refresh_derived_container_output(player_uuid, dim, &kind, pos);
        Ok(self.finish_container_click(
            player_uuid,
            container_id,
            dim,
            &kind,
            pos,
            &before_slots,
            before_xp,
            accepted,
            false,
        ))
    }

    fn find_double_chest_partner(
        &self,
        dim: DimensionId,
        pos: BlockPos,
        state: VanillaBlockState,
        bname: &str,
    ) -> Option<BlockPos> {
        let ctype = get_property(state, "type")?;
        if ctype == "single" {
            return None;
        }
        let facing = get_property(state, "facing")?;
        let offset = match (facing, ctype) {
            ("north", "left") | ("south", "right") => (1, 0),
            ("north", "right") | ("south", "left") => (-1, 0),
            ("east", "left") | ("west", "right") => (0, 1),
            ("east", "right") | ("west", "left") => (0, -1),
            _ => return None,
        };
        let cand = BlockPos {
            x: pos.x + offset.0,
            y: pos.y,
            z: pos.z + offset.1,
        };
        let pstate = self.get_block(dim, cand).ok()?;
        (block_name(pstate) == Some(bname)
            && get_property(pstate, "facing") == Some(facing)
            && get_property(pstate, "type") == Some(if ctype == "left" { "right" } else { "left" }))
        .then_some(cand)
    }

    fn count_nearby_bookshelves(&self, dim: DimensionId, pos: BlockPos) -> u8 {
        let mut count = 0_u8;
        for dy in 0..=1_i32 {
            for dz in -2..=2_i32 {
                for dx in -2..=2_i32 {
                    if dx.abs() != 2 && dz.abs() != 2 {
                        continue;
                    }
                    let shelf = BlockPos {
                        x: pos.x + dx,
                        y: pos.y + dy,
                        z: pos.z + dz,
                    };
                    let between = BlockPos {
                        x: pos.x + dx / 2,
                        y: pos.y + dy,
                        z: pos.z + dz / 2,
                    };
                    if self.get_block(dim, shelf).ok().and_then(block_name) == Some("bookshelf")
                        && self.get_block(dim, between).is_ok_and(blocks::is_air)
                    {
                        count = count.saturating_add(1).min(15);
                    }
                }
            }
        }
        count
    }

    /// Authoritative menu order including transient inputs and derived outputs.
    pub fn menu_slots(&self, uuid: [u8; 16], id: i32) -> Option<Vec<Option<RuntimeItemStack>>> {
        let player = self.players.get(&uuid)?;
        if id == 0 {
            return Some(self.build_menu_slot_snapshot(
                uuid,
                &RuntimeContainerKind::Inventory,
                None,
            ));
        }
        let (active, kind, pos) = player.open_container.as_ref()?;
        (i32::from(*active) == id).then(|| self.build_menu_slot_snapshot(uuid, kind, *pos))
    }

    pub fn open_cart_slots(&self, uuid: [u8; 16]) -> Option<Vec<Option<RuntimeItemStack>>> {
        let (_, kind, _) = self.players.get(&uuid)?.open_container.as_ref()?;
        matches!(kind, RuntimeContainerKind::StorageCart { .. })
            .then(|| self.build_menu_slot_snapshot(uuid, kind, None))
    }

    fn build_menu_slot_snapshot(
        &self,
        player_uuid: [u8; 16],
        kind: &RuntimeContainerKind,
        pos: Option<BlockPos>,
    ) -> Vec<Option<RuntimeItemStack>> {
        let Some(p) = self.players.get(&player_uuid) else {
            return Vec::new();
        };
        let sess = self.player_menus.get(&player_uuid);
        if matches!(kind, RuntimeContainerKind::Inventory) {
            let mut out = Vec::with_capacity(46);
            let grid = CraftingGrid::new_2x2([
                sess.and_then(|s| {
                    s.craft_slots[0]
                        .as_ref()
                        .map(RuntimeItemStack::to_crafting_slot_item)
                }),
                sess.and_then(|s| {
                    s.craft_slots[1]
                        .as_ref()
                        .map(RuntimeItemStack::to_crafting_slot_item)
                }),
                sess.and_then(|s| {
                    s.craft_slots[2]
                        .as_ref()
                        .map(RuntimeItemStack::to_crafting_slot_item)
                }),
                sess.and_then(|s| {
                    s.craft_slots[3]
                        .as_ref()
                        .map(RuntimeItemStack::to_crafting_slot_item)
                }),
            ]);
            out.push(self.evaluate_crafting(&grid).map(|o| {
                RuntimeItemStack::crafted_with_inputs(
                    &o,
                    sess.map_or(&[][..], |s| &s.craft_slots[..]),
                )
            }));
            for i in 0..4 {
                out.push(sess.and_then(|s| s.craft_slots[i].clone()));
            }
            // Armor slots 5..=8 map to Head(39), Chest(38), Legs(37), Feet(36).
            out.push(p.slots[39].clone());
            out.push(p.slots[38].clone());
            out.push(p.slots[37].clone());
            out.push(p.slots[36].clone());
            // Main 9..36, hotbar 0..9, offhand 40.
            out.extend(p.slots[9..36].iter().cloned());
            out.extend(p.slots[0..9].iter().cloned());
            out.push(p.slots[40].clone());
            return out;
        }

        let mut out = Vec::with_capacity(kind.container_slot_count() + 36);
        let rt = self.dim_runtime(p.dimension);
        match kind {
            RuntimeContainerKind::StorageCart { id, .. } => {
                if let Some(e) = rt.entities.get(*id)
                    && let EntityKindState::Minecart(mc) = &e.kind
                    && let Some(slots) = &mc.chest_slots
                {
                    out.extend(cart_inventory(rt, *id, slots, kind.container_slot_count()));
                } else {
                    out.resize(kind.container_slot_count(), None);
                }
            }
            RuntimeContainerKind::Chest
            | RuntimeContainerKind::Barrel
            | RuntimeContainerKind::ShulkerBox => {
                if let Some(slots) = pos.and_then(|bp| rt.chest_slots.get(&bp)) {
                    out.extend(slots.iter().cloned());
                } else {
                    out.resize(27, None);
                }
            }
            RuntimeContainerKind::DoubleChest { partner_pos } => {
                if let Some(slots) = pos.and_then(|bp| rt.chest_slots.get(&bp)) {
                    out.extend(slots.iter().cloned());
                } else {
                    out.resize(27, None);
                }
                if let Some(slots) = rt.chest_slots.get(partner_pos) {
                    out.extend(slots.iter().cloned());
                } else {
                    out.resize(54, None);
                }
            }
            RuntimeContainerKind::EnderChest => {
                out.extend(p.ender_chest.iter().cloned());
            }
            RuntimeContainerKind::CraftingTable => {
                let grid = CraftingGrid::new_3x3(std::array::from_fn(|i| {
                    sess.and_then(|s| {
                        s.craft_slots[i]
                            .as_ref()
                            .map(RuntimeItemStack::to_crafting_slot_item)
                    })
                }));
                out.push(self.evaluate_crafting(&grid).map(|o| {
                    RuntimeItemStack::crafted_with_inputs(
                        &o,
                        sess.map_or(&[][..], |s| &s.craft_slots[..]),
                    )
                }));
                for i in 0..9 {
                    out.push(sess.and_then(|s| s.craft_slots[i].clone()));
                }
            }
            RuntimeContainerKind::Furnace
            | RuntimeContainerKind::BlastFurnace
            | RuntimeContainerKind::Smoker => {
                if let Some(f) = pos.and_then(|bp| rt.furnaces.get(&bp)) {
                    out.push(f.input.clone());
                    out.push(f.fuel.clone());
                    out.push(f.output.clone());
                } else {
                    out.resize(3, None);
                }
            }
            RuntimeContainerKind::BrewingStand => {
                if let Some(bp) = pos
                    && let Some(b) = rt.brewing_stands.get(&bp)
                {
                    out.extend((0..3).map(|i| bottle_stack(rt, bp, i)));
                    out.push(b.reagent.map(|r| RuntimeItemStack::new(r, 1)));
                    let fuel_cnt = if b.fuel_points > 0 { 1 } else { 0 };
                    out.push(
                        (fuel_cnt > 0)
                            .then(|| items::item_from_name("blaze_powder"))
                            .flatten()
                            .map(|bp| RuntimeItemStack::new(bp, fuel_cnt)),
                    );
                } else {
                    out.resize(5, None);
                }
            }
            RuntimeContainerKind::Hopper => {
                if let Some(slots) = pos.and_then(|bp| rt.small_containers.get(&bp)) {
                    out.extend(slots.iter().take(5).cloned());
                    while out.len() < 5 {
                        out.push(None);
                    }
                } else {
                    out.resize(5, None);
                }
            }
            RuntimeContainerKind::Dispenser | RuntimeContainerKind::Dropper => {
                if let Some(slots) = pos.and_then(|bp| rt.small_containers.get(&bp)) {
                    out.extend(slots.iter().take(9).cloned());
                    while out.len() < 9 {
                        out.push(None);
                    }
                } else {
                    out.resize(9, None);
                }
            }
            RuntimeContainerKind::Beacon => out.push(sess.and_then(|s| s.temp_slots[0].clone())),
            RuntimeContainerKind::EnchantingTable | RuntimeContainerKind::Stonecutter => {
                out.push(sess.and_then(|s| s.temp_slots[0].clone()));
                out.push(sess.and_then(|s| s.temp_slots[1].clone()));
            }
            RuntimeContainerKind::Anvil
            | RuntimeContainerKind::Grindstone
            | RuntimeContainerKind::Merchant { .. } => {
                out.push(sess.and_then(|s| s.temp_slots[0].clone()));
                out.push(sess.and_then(|s| s.temp_slots[1].clone()));
                out.push(sess.and_then(|s| s.temp_slots[2].clone()));
            }
            RuntimeContainerKind::SmithingTable => {
                out.push(sess.and_then(|s| s.temp_slots[0].clone()));
                out.push(sess.and_then(|s| s.temp_slots[1].clone()));
                out.push(sess.and_then(|s| s.temp_slots[2].clone()));
                out.push(sess.and_then(|s| s.temp_slots[3].clone()));
            }
            RuntimeContainerKind::Inventory => {}
        }
        out.extend(p.slots[9..36].iter().cloned());
        out.extend(p.slots[0..9].iter().cloned());
        out
    }

    fn write_back_menu_slots(
        &mut self,
        player_uuid: [u8; 16],
        dim: DimensionId,
        kind: &RuntimeContainerKind,
        pos: Option<BlockPos>,
        working: &[Option<RuntimeItemStack>],
        cursor: Option<RuntimeItemStack>,
    ) {
        if matches!(kind, RuntimeContainerKind::Inventory) {
            if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                for i in 0..4 {
                    sess.craft_slots[i] = working.get(1 + i).cloned().flatten();
                }
            }
            if let Some(p) = self.players.get_mut(&player_uuid) {
                p.slots[39] = working.get(5).cloned().flatten();
                p.slots[38] = working.get(6).cloned().flatten();
                p.slots[37] = working.get(7).cloned().flatten();
                p.slots[36] = working.get(8).cloned().flatten();
                for (i, dst) in p.slots[9..36].iter_mut().enumerate() {
                    *dst = working.get(9 + i).cloned().flatten();
                }
                for (i, dst) in p.slots[0..9].iter_mut().enumerate() {
                    *dst = working.get(36 + i).cloned().flatten();
                }
                p.slots[40] = working.get(45).cloned().flatten();
                p.cursor = cursor;
            }
            return;
        }

        let clen = kind.container_slot_count();
        match kind {
            RuntimeContainerKind::StorageCart { id, .. } => {
                let rt = self.dim_runtime_mut(dim);
                if let Some(e) = rt.entities.get_mut(*id)
                    && let EntityKindState::Minecart(mc) = &mut e.kind
                    && let Some(slots) = &mut mc.chest_slots
                {
                    for (slot, src) in slots.iter_mut().zip(working).take(clen) {
                        *slot = src.as_ref().map(|s| (s.item, s.count));
                    }
                    rt.set_cart_stacks(*id, working[..clen].to_vec());
                }
            }
            RuntimeContainerKind::Chest
            | RuntimeContainerKind::Barrel
            | RuntimeContainerKind::ShulkerBox => {
                if let Some(bp) = pos {
                    let slots = self
                        .dim_runtime_mut(dim)
                        .chest_slots
                        .entry(bp)
                        .or_insert_with(|| std::array::from_fn(|_| None));
                    for (i, dst) in slots.iter_mut().enumerate() {
                        *dst = working.get(i).cloned().flatten();
                    }
                }
            }
            RuntimeContainerKind::DoubleChest { partner_pos } => {
                if let Some(bp) = pos {
                    let rt = self.dim_runtime_mut(dim);
                    let primary = rt
                        .chest_slots
                        .entry(bp)
                        .or_insert_with(|| std::array::from_fn(|_| None));
                    for (i, dst) in primary.iter_mut().enumerate() {
                        *dst = working.get(i).cloned().flatten();
                    }
                    let secondary = rt
                        .chest_slots
                        .entry(*partner_pos)
                        .or_insert_with(|| std::array::from_fn(|_| None));
                    for (i, dst) in secondary.iter_mut().enumerate() {
                        *dst = working.get(27 + i).cloned().flatten();
                    }
                }
            }
            RuntimeContainerKind::EnderChest => {
                if let Some(p) = self.players.get_mut(&player_uuid) {
                    for (i, dst) in p.ender_chest.iter_mut().enumerate() {
                        *dst = working.get(i).cloned().flatten();
                    }
                }
            }
            RuntimeContainerKind::CraftingTable => {
                if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                    for i in 0..9 {
                        sess.craft_slots[i] = working.get(1 + i).cloned().flatten();
                    }
                }
            }
            RuntimeContainerKind::Furnace
            | RuntimeContainerKind::BlastFurnace
            | RuntimeContainerKind::Smoker => {
                if let Some(bp) = pos {
                    let f = self.dim_runtime_mut(dim).furnaces.entry(bp).or_default();
                    let next_in = working.first().cloned().flatten();
                    if f.input.as_ref().map(|s| s.item) != next_in.as_ref().map(|s| s.item) {
                        f.cook_progress = 0;
                    }
                    f.input = next_in;
                    f.fuel = working.get(1).cloned().flatten();
                    f.output = working.get(2).cloned().flatten();
                }
            }
            RuntimeContainerKind::BrewingStand => {
                if let Some(bp) = pos {
                    let rt = self.dim_runtime_mut(dim);
                    for i in 0..3 {
                        rt.bottle_stacks.remove(&(bp, i));
                        if let Some(Some(stack)) = working.get(i) {
                            rt.bottle_stacks.insert((bp, i), stack.clone());
                        }
                    }
                    let b = rt.brewing_stands.entry(bp).or_default();
                    for i in 0..3 {
                        b.bottles[i] = working.get(i).cloned().flatten().map(|s| BrewingBottle {
                            item: s.item,
                            potion: s.potion_id().unwrap_or(PotionId::WATER),
                        });
                    }
                    b.reagent = working.get(3).cloned().flatten().map(|s| s.item);
                    if b.fuel_points == 0
                        && let Some(ref fstack) = working.get(4).cloned().flatten()
                        && let Some(points) = fstack.brewing_fuel_points()
                    {
                        b.fuel_points = points;
                        if fstack.count > 1 {
                            let mut rem = fstack.clone();
                            rem.count -= 1;
                            if let Some(p) = self.players.get_mut(&player_uuid) {
                                let _ = p.give_stack(rem);
                            }
                        }
                    }
                }
            }
            RuntimeContainerKind::Hopper => {
                if let Some(bp) = pos {
                    let slots = self
                        .dim_runtime_mut(dim)
                        .small_containers
                        .entry(bp)
                        .or_insert_with(|| vec![None; 5]);
                    slots.resize(5, None);
                    for (i, dst) in slots.iter_mut().enumerate() {
                        *dst = working.get(i).cloned().flatten();
                    }
                }
            }
            RuntimeContainerKind::Dispenser | RuntimeContainerKind::Dropper => {
                if let Some(bp) = pos {
                    let slots = self
                        .dim_runtime_mut(dim)
                        .small_containers
                        .entry(bp)
                        .or_insert_with(|| vec![None; 9]);
                    slots.resize(9, None);
                    for (i, dst) in slots.iter_mut().enumerate() {
                        *dst = working.get(i).cloned().flatten();
                    }
                }
            }
            RuntimeContainerKind::Beacon => {
                if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                    sess.temp_slots[0] = working.first().cloned().flatten();
                }
            }
            RuntimeContainerKind::EnchantingTable | RuntimeContainerKind::Stonecutter => {
                if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                    sess.temp_slots[0] = working.first().cloned().flatten();
                    sess.temp_slots[1] = working.get(1).cloned().flatten();
                }
            }
            RuntimeContainerKind::Anvil
            | RuntimeContainerKind::Grindstone
            | RuntimeContainerKind::Merchant { .. } => {
                if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                    if sess.temp_slots.first() != working.first() {
                        sess.rename_text = None;
                    }
                    sess.temp_slots[0] = working.first().cloned().flatten();
                    sess.temp_slots[1] = working.get(1).cloned().flatten();
                    sess.temp_slots[2] = working.get(2).cloned().flatten();
                }
            }
            RuntimeContainerKind::SmithingTable => {
                if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                    for i in 0..4 {
                        sess.temp_slots[i] = working.get(i).cloned().flatten();
                    }
                }
            }
            RuntimeContainerKind::Inventory => {}
        }
        if let Some(p) = self.players.get_mut(&player_uuid) {
            for (i, dst) in p.slots[9..36].iter_mut().enumerate() {
                *dst = working.get(clen + i).cloned().flatten();
            }
            for (i, dst) in p.slots[0..9].iter_mut().enumerate() {
                *dst = working.get(clen + 27 + i).cloned().flatten();
            }
            p.cursor = cursor;
        }
        if let Some(bp) = pos {
            match kind {
                RuntimeContainerKind::Chest
                | RuntimeContainerKind::Barrel
                | RuntimeContainerKind::ShulkerBox
                | RuntimeContainerKind::Furnace
                | RuntimeContainerKind::BlastFurnace
                | RuntimeContainerKind::Smoker
                | RuntimeContainerKind::BrewingStand
                | RuntimeContainerKind::Hopper
                | RuntimeContainerKind::Dispenser
                | RuntimeContainerKind::Dropper => {
                    self.emit_block_entity_changed(dim, bp);
                }
                RuntimeContainerKind::DoubleChest { partner_pos } => {
                    self.emit_block_entity_changed(dim, bp);
                    self.emit_block_entity_changed(dim, *partner_pos);
                }
                _ => {}
            }
        }
    }

    fn emit_block_entity_changed(&mut self, dim: DimensionId, pos: BlockPos) {
        let be_type = self
            .dim_runtime(dim)
            .block_entities
            .get(&pos)
            .map(|r| r.be_type)
            .or_else(|| {
                self.get_block(dim, pos)
                    .ok()
                    .and_then(vanilla_block_entity_type)
            });
        let Some(be_type) = be_type else {
            return;
        };
        let existing = self.dim_runtime(dim).block_entities.get(&pos);
        let mut nbt_payload = build_vanilla_block_entity_nbt(pos, be_type, existing);
        if let Some(f) = self.dim_runtime(dim).furnaces.get(&pos)
            && let Ok(payload) =
                ironleaf_storage::anvil::furnace::network(&nbt_payload, Some(&f.to_stored_v3(pos)))
        {
            nbt_payload = payload;
        }
        let rec = BlockEntityRecord {
            pos,
            be_type,
            nbt_payload: nbt_payload.clone(),
        };
        let rt = self.dim_runtime_mut(dim);
        rt.block_entities.insert(pos, rec);
        if let Some(adapter) = rt.adapter.as_mut() {
            adapter.invalidate_outer_chunk_cache(ChunkPos {
                x: pos.x >> 4,
                z: pos.z >> 4,
            });
        }
        self.pending_events.push(RuntimeEvent::BlockEntityChanged {
            dimension: dim,
            pos,
            be_type: be_type.0,
            nbt_payload,
        });
    }

    fn refresh_derived_container_output(
        &mut self,
        player_uuid: [u8; 16],
        dim: DimensionId,
        kind: &RuntimeContainerKind,
        _pos: Option<BlockPos>,
    ) {
        match kind {
            RuntimeContainerKind::Anvil => {
                let creative = self.players.get(&player_uuid).is_some_and(|p| p.creative);
                let out = self.player_menus.get(&player_uuid).and_then(|sess| {
                    let res = sess.anvil_result(creative).ok()?.result;
                    let mut stack = sess.temp_slots[0].clone()?;
                    stack.damage = res.damage;
                    stack.with_enchantments(
                        &res.enchantments,
                        items::item_name(stack.item) == Some("enchanted_book"),
                    );
                    if sess.rename_text.is_some() {
                        stack.with_custom_name(res.custom_name.as_deref());
                    }
                    stack.with_repair_cost(res.repair_cost);
                    Some(stack)
                });
                if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                    sess.temp_slots[2] = out;
                }
            }
            RuntimeContainerKind::SmithingTable => {
                if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                    let out = match (
                        &sess.temp_slots[0],
                        &sess.temp_slots[1],
                        &sess.temp_slots[2],
                    ) {
                        (Some(t), Some(b), Some(a)) => smithing_craft(t.item, b.item, a.item)
                            .and_then(|res| {
                                let mut stack = b.clone();
                                stack.item = res.result_item;
                                stack.count = 1;
                                if let (Some(pat), Some(mat)) =
                                    (res.trim_pattern, res.trim_material)
                                {
                                    stack.with_armor_trim(pat, mat);
                                    if stack.can_stack_with(b) {
                                        return None;
                                    }
                                }
                                Some(stack)
                            }),
                        _ => None,
                    };
                    sess.temp_slots[3] = out;
                }
            }
            RuntimeContainerKind::Stonecutter => {
                if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                    sess.temp_slots[1] = sess.temp_slots[0].as_ref().and_then(|inp| {
                        let idx = sess.selected_recipe?;
                        stonecutter_craft(inp.item, idx)
                            .map(|(oid, ocnt)| RuntimeItemStack::new(oid, ocnt))
                    });
                }
            }
            RuntimeContainerKind::Grindstone => {
                if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                    sess.temp_slots[2] = evaluate_grindstone(
                        sess.temp_slots[0].as_ref(),
                        sess.temp_slots[1].as_ref(),
                    )
                    .map(|(stack, _)| stack);
                }
            }
            RuntimeContainerKind::Merchant { villager_entity_id } => {
                let offer_opt = self
                    .player_menus
                    .get(&player_uuid)
                    .and_then(|s| s.selected_trade)
                    .and_then(|tidx| {
                        self.dim_runtime(dim)
                            .entities
                            .get(*villager_entity_id)
                            .and_then(|ent| {
                                if let EntityKindState::Mob(ref b) = ent.kind
                                    && let Some(ref v) = b.villager
                                {
                                    v.offers.get(tidx).cloned()
                                } else {
                                    None
                                }
                            })
                    });
                if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                    sess.temp_slots[2] = offer_opt.and_then(|off| {
                        if off.is_out_of_stock() {
                            return None;
                        }
                        let ok_a = sess.temp_slots[0].as_ref().is_some_and(|s| {
                            s.item == off.base_cost_a_item && s.count >= off.effective_cost_a()
                        });
                        let ok_b = match off.cost_b_item {
                            Some(cb) if off.cost_b_count > 0 => sess.temp_slots[1]
                                .as_ref()
                                .is_some_and(|s| s.item == cb && s.count >= off.cost_b_count),
                            _ => true,
                        };
                        (ok_a && ok_b).then(|| {
                            let mut res = RuntimeItemStack::new(off.result_item, off.result_count);
                            if let (Some(eid), lvl) = (off.enchantment_id, off.enchantment_level)
                                && let Ok(e8) = u8::try_from(eid)
                                && EnchantmentId(e8).is_valid()
                            {
                                let stored = items::item_name(res.item) == Some("enchanted_book");
                                res.with_enchantments(&[(EnchantmentId(e8), lvl.max(1))], stored);
                            }
                            if let Some(pname) = off.potion_id
                                && let Some(pid) = PotionId::from_name(pname)
                            {
                                res.with_potion_id(Some(pid));
                            }
                            res
                        })
                    });
                }
            }
            _ => {}
        }
    }

    fn can_fit_in_player_inv(&self, player_uuid: [u8; 16], stack: &RuntimeItemStack) -> bool {
        let Some(p) = self.players.get(&player_uuid) else {
            return false;
        };
        let max_s = stack.max_stack_size();
        let mut rem = stack.count;
        for slot in &p.slots[0..36] {
            match slot {
                None => return true,
                Some(ex) if ex.can_stack_with(stack) && ex.count < max_s => {
                    let add = rem.min(max_s - ex.count);
                    rem -= add;
                    if rem == 0 {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    fn consume_derived_output_inputs(
        &mut self,
        player_uuid: [u8; 16],
        dim: DimensionId,
        kind: &RuntimeContainerKind,
        creative: bool,
        merchant_offers_changed: &mut bool,
    ) -> bool {
        match kind {
            RuntimeContainerKind::Inventory | RuntimeContainerKind::CraftingTable => {
                let is_3x3 = matches!(kind, RuntimeContainerKind::CraftingTable);
                let grid_len = if is_3x3 { 9 } else { 4 };
                let grid_slots: [Option<CraftingSlotItem>; 9] = {
                    let Some(sess) = self.player_menus.get(&player_uuid) else {
                        return false;
                    };
                    std::array::from_fn(|i| {
                        (i < grid_len)
                            .then(|| {
                                sess.craft_slots[i]
                                    .as_ref()
                                    .map(RuntimeItemStack::to_crafting_slot_item)
                            })
                            .flatten()
                    })
                };
                let grid = if is_3x3 {
                    CraftingGrid::new_3x3(grid_slots)
                } else {
                    CraftingGrid::new_2x2([
                        grid_slots[0].clone(),
                        grid_slots[1].clone(),
                        grid_slots[2].clone(),
                        grid_slots[3].clone(),
                    ])
                };
                let Some(out) = self.evaluate_crafting(&grid) else {
                    return false;
                };
                if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                    for i in 0..grid_len {
                        if let Some(ref mut st) = sess.craft_slots[i] {
                            if out.remainders[i] == Some(st.item) {
                                // A template book or patterned banner remains intact.
                                continue;
                            }
                            if st.count > 1 {
                                st.count -= 1;
                            } else if let Some(rem_id) = out.remainders[i] {
                                sess.craft_slots[i] = Some(RuntimeItemStack::new(rem_id, 1));
                            } else {
                                sess.craft_slots[i] = None;
                            }
                        }
                    }
                }
                true
            }
            RuntimeContainerKind::Anvil => {
                let Some(sess) = self.player_menus.get(&player_uuid) else {
                    return false;
                };
                let Ok(res) = sess.anvil_result(creative) else {
                    return false;
                };
                let xp_lvl = self.players.get(&player_uuid).map_or(0, |p| p.xp_level);
                if !creative && xp_lvl < res.level_cost {
                    return false;
                }
                if !creative && let Some(p) = self.players.get_mut(&player_uuid) {
                    p.pay_levels(res.level_cost);
                }
                if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                    sess.temp_slots[0] = None;
                    if res.material_units_consumed > 0
                        && let Some(ref mut r) = sess.temp_slots[1]
                    {
                        if r.count <= res.material_units_consumed {
                            sess.temp_slots[1] = None;
                        } else {
                            r.count -= res.material_units_consumed;
                        }
                    }
                    sess.temp_slots[2] = None;
                    sess.rename_text = None;
                }
                true
            }
            RuntimeContainerKind::SmithingTable => {
                if let Some(sess) = self.player_menus.get_mut(&player_uuid)
                    && sess.temp_slots[3].is_some()
                {
                    for i in 0..3 {
                        if let Some(ref mut st) = sess.temp_slots[i] {
                            if st.count > 1 {
                                st.count -= 1;
                            } else {
                                sess.temp_slots[i] = None;
                            }
                        }
                    }
                    sess.temp_slots[3] = None;
                    return true;
                }
                false
            }
            RuntimeContainerKind::Stonecutter => {
                if let Some(sess) = self.player_menus.get_mut(&player_uuid)
                    && sess.temp_slots[1].is_some()
                {
                    if let Some(ref mut st) = sess.temp_slots[0] {
                        if st.count > 1 {
                            st.count -= 1;
                        } else {
                            sess.temp_slots[0] = None;
                        }
                    }
                    sess.temp_slots[1] = None;
                    return true;
                }
                false
            }
            RuntimeContainerKind::Grindstone => {
                let xp_gain = self.player_menus.get(&player_uuid).and_then(|sess| {
                    evaluate_grindstone(sess.temp_slots[0].as_ref(), sess.temp_slots[1].as_ref())
                        .map(|(_, xp)| xp)
                });
                if let Some(xp) = xp_gain {
                    if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                        sess.temp_slots[0] = None;
                        sess.temp_slots[1] = None;
                        sess.temp_slots[2] = None;
                    }
                    if xp > 0
                        && let Some(p) = self.players.get_mut(&player_uuid)
                    {
                        self.rng_seed = mob_behaviors::splitmix64(self.rng_seed);
                        let half = xp.div_ceil(2);
                        let bonus = JavaLcg::new(self.rng_seed as i64).next_int(half as i32) as u32;
                        p.add_xp(half + bonus);
                    }
                    return true;
                }
                false
            }
            RuntimeContainerKind::Merchant { villager_entity_id } => {
                let Some(offer_idx) = self
                    .player_menus
                    .get(&player_uuid)
                    .and_then(|s| s.selected_trade)
                else {
                    return false;
                };
                let seed = self.rng_seed ^ self.world_tick;
                let trade_res = {
                    let Some(villager) = self
                        .dim_runtime_mut(dim)
                        .entities
                        .get_mut(*villager_entity_id)
                    else {
                        return false;
                    };
                    let Ok(res) = execute_villager_trade(villager, offer_idx, player_uuid, seed)
                    else {
                        return false;
                    };
                    res
                };
                if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
                    if let Some(ref mut a) = sess.temp_slots[0] {
                        if a.count <= trade_res.cost_a_count {
                            sess.temp_slots[0] = None;
                        } else {
                            a.count -= trade_res.cost_a_count;
                        }
                    }
                    if trade_res.cost_b_count > 0
                        && let Some(ref mut b) = sess.temp_slots[1]
                    {
                        if b.count <= trade_res.cost_b_count {
                            sess.temp_slots[1] = None;
                        } else {
                            b.count -= trade_res.cost_b_count;
                        }
                    }
                    sess.temp_slots[2] = None;
                }
                if trade_res.villager_xp_gained > 0
                    && let Some(p) = self.players.get_mut(&player_uuid)
                {
                    p.add_xp(u32::try_from(trade_res.villager_xp_gained).unwrap_or(0));
                }
                *merchant_offers_changed = true;
                true
            }
            _ => false,
        }
    }

    fn build_container_data(
        &self,
        player_uuid: [u8; 16],
        kind: &RuntimeContainerKind,
        pos: Option<BlockPos>,
    ) -> Vec<(i16, i16)> {
        let Some(p) = self.players.get(&player_uuid) else {
            return Vec::new();
        };
        let rt = self.dim_runtime(p.dimension);
        match kind {
            RuntimeContainerKind::Furnace
            | RuntimeContainerKind::BlastFurnace
            | RuntimeContainerKind::Smoker => {
                if let Some(f) = pos.and_then(|bp| rt.furnaces.get(&bp)) {
                    vec![
                        (0, f.burn_time as i16),
                        (1, f.burn_duration as i16),
                        (2, f.cook_progress as i16),
                        (3, f.cook_total as i16),
                    ]
                } else {
                    vec![(0, 0), (1, 0), (2, 0), (3, 200)]
                }
            }
            RuntimeContainerKind::BrewingStand => {
                if let Some(b) = pos.and_then(|bp| rt.brewing_stands.get(&bp)) {
                    vec![(0, b.brew_time as i16), (1, i16::from(b.fuel_points))]
                } else {
                    vec![(0, 0), (1, 0)]
                }
            }
            RuntimeContainerKind::Beacon => {
                let Some(bp) = pos else { return Vec::new() };
                let current = rt.beacons.get(&bp);
                let encode = |effect: Option<EffectId>| effect.map_or(0, |e| i16::from(e.0) + 1);
                vec![
                    (
                        0,
                        i16::from(self.compute_beacon_pyramid_levels(p.dimension, bp)),
                    ),
                    (1, encode(current.and_then(|b| b.primary))),
                    (2, encode(current.and_then(|b| b.secondary))),
                ]
            }
            RuntimeContainerKind::EnchantingTable => {
                if let Some(sess) = self.player_menus.get(&player_uuid) {
                    let opts = sess.temp_slots[0]
                        .as_ref()
                        .map(|s| s.enchant_options(sess.enchant_seed, sess.bookshelf_count));
                    if let Some(o) = opts {
                        vec![
                            (0, o[0].cost as i16),
                            (1, o[1].cost as i16),
                            (2, o[2].cost as i16),
                            (3, (sess.enchant_seed & 0xFFFF) as i16),
                            (4, o[0].clue.map_or(-1, |(id, _)| i16::from(id.0))),
                            (5, o[1].clue.map_or(-1, |(id, _)| i16::from(id.0))),
                            (6, o[2].clue.map_or(-1, |(id, _)| i16::from(id.0))),
                            (7, o[0].clue.map_or(-1, |(_, l)| i16::from(l))),
                            (8, o[1].clue.map_or(-1, |(_, l)| i16::from(l))),
                            (9, o[2].clue.map_or(-1, |(_, l)| i16::from(l))),
                        ]
                    } else {
                        vec![
                            (0, 0),
                            (1, 0),
                            (2, 0),
                            (3, (sess.enchant_seed & 0xFFFF) as i16),
                            (4, -1),
                            (5, -1),
                            (6, -1),
                            (7, -1),
                            (8, -1),
                            (9, -1),
                        ]
                    }
                } else {
                    Vec::new()
                }
            }
            RuntimeContainerKind::Stonecutter => {
                let sel = self
                    .player_menus
                    .get(&player_uuid)
                    .and_then(|s| s.selected_recipe)
                    .map_or(-1, |i| i as i16);
                vec![(0, sel)]
            }
            RuntimeContainerKind::Anvil => {
                let creative = self.players.get(&player_uuid).is_some_and(|p| p.creative);
                let cost = self
                    .player_menus
                    .get(&player_uuid)
                    .map_or(0, |sess| match sess.anvil_result(creative) {
                        Ok(res) => res.level_cost,
                        Err(AnvilError::TooExpensive { cost }) => cost,
                        _ => 0,
                    })
                    .min(i16::MAX as u32) as i16;
                vec![(0, cost)]
            }
            _ => Vec::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_container_click(
        &mut self,
        player_uuid: [u8; 16],
        container_id: u8,
        dim: DimensionId,
        kind: &RuntimeContainerKind,
        pos: Option<BlockPos>,
        before_slots: &[Option<RuntimeItemStack>],
        before_xp: u32,
        accepted: bool,
        merchant_offers_changed: bool,
    ) -> ContainerClickResult {
        let after_slots = self.build_menu_slot_snapshot(player_uuid, kind, pos);
        let changed_menu_slots: Vec<(usize, Option<RuntimeItemStack>)> = after_slots
            .iter()
            .enumerate()
            .filter(|&(i, after)| before_slots.get(i) != Some(after))
            .map(|(i, after)| (i, after.clone()))
            .collect();
        let cursor = self
            .players
            .get(&player_uuid)
            .and_then(|p| p.cursor.clone());
        let after_xp = self.players.get(&player_uuid).map_or(0, |p| p.xp_level);
        let xp_changed = after_xp != before_xp;
        if xp_changed {
            self.pending_events
                .push(RuntimeEvent::PlayerExperienceChanged { player_uuid });
        }
        // The click result already carries every slot delta and the cursor.
        // An inventory event here would also resend window 0 on every click.
        let mut viewer_uuids = Vec::new();
        if let Some(target_pos) = pos
            && matches!(
                kind,
                RuntimeContainerKind::Chest
                    | RuntimeContainerKind::DoubleChest { .. }
                    | RuntimeContainerKind::Barrel
                    | RuntimeContainerKind::ShulkerBox
                    | RuntimeContainerKind::Furnace
                    | RuntimeContainerKind::BlastFurnace
                    | RuntimeContainerKind::Smoker
                    | RuntimeContainerKind::BrewingStand
                    | RuntimeContainerKind::Hopper
                    | RuntimeContainerKind::Dispenser
                    | RuntimeContainerKind::Dropper
            )
        {
            for (&uid, p) in &self.players {
                if p.dimension == dim
                    && let Some((_, ref open_kind, Some(open_p))) = p.open_container
                    && open_p == target_pos
                    && open_kind == kind
                {
                    viewer_uuids.push(uid);
                }
            }
        }
        if !viewer_uuids.contains(&player_uuid) {
            viewer_uuids.push(player_uuid);
        }
        let container_data = self.build_container_data(player_uuid, kind, pos);
        let state_id = if let Some(p) = self.players.get_mut(&player_uuid) {
            if !changed_menu_slots.is_empty() || accepted {
                p.container_state_id = p.container_state_id.wrapping_add(1) & 0x7fff;
            }
            p.container_state_id
        } else {
            1
        };
        ContainerClickResult {
            accepted,
            container_id,
            viewer_uuids,
            changed_menu_slots,
            cursor,
            container_data,
            xp_changed,
            merchant_offers_changed,
            state_id,
            needs_resync: false,
        }
    }

    #[inline(never)]
    fn export_dimension_v3(&self, dim: DimensionId, rt: &DimensionRuntime) -> StoredDimensionData {
        let block_deltas: Vec<(BlockPos, u32)> =
            rt.block_deltas.iter().map(|(&p, &s)| (p, s.0)).collect();
        let mut block_entities: Vec<StoredBlockEntityRecord> = rt
            .block_entities
            .values()
            .map(|be| StoredBlockEntityRecord {
                pos: be.pos,
                be_type: be.be_type.0,
                nbt_payload: be.nbt_payload.clone(),
            })
            .collect();
        // Store full bottle components beside the compact brewing state.
        let bottles: BTreeMap<_, Vec<_>> = rt
            .brewing_stands
            .keys()
            .filter(|&&p| (0..3).any(|i| rt.bottle_stacks.contains_key(&(p, i))))
            .map(|&p| (p, (0..3).map(|i| bottle_stack(rt, p, i)).collect()))
            .collect();
        for (&pos, slots) in rt.small_containers.iter().chain(&bottles) {
            if slots.is_empty() {
                continue;
            }
            let be_type = self
                .get_block(dim, pos)
                .ok()
                .and_then(vanilla_block_entity_type)
                .map_or(5, |t| t.0);
            let mut payload = encode_small_container_v3(slots);
            let remaining = rt.redstone.crafting_remaining(pos);
            if remaining > 0 || rt.crafter_disabled_slots.contains_key(&pos) {
                let mask = rt.crafter_disabled_slots.get(&pos).copied().unwrap_or(0) & 0x1ff;
                // The mask uses nine bits. Store the pulse countdown above it.
                let mask = mask | (u16::from(remaining) << 9);
                payload.extend_from_slice(b"ILCM");
                payload.extend_from_slice(&mask.to_le_bytes());
            }
            if let Some(existing) = block_entities.iter_mut().find(|r| r.pos == pos) {
                existing.be_type = be_type;
                existing.nbt_payload = payload;
            } else {
                block_entities.push(StoredBlockEntityRecord {
                    pos,
                    be_type,
                    nbt_payload: payload,
                });
            }
        }
        let furnaces: Vec<StoredFurnaceV3> = rt
            .furnaces
            .iter()
            .map(|(&pos, f)| f.to_stored_v3(pos))
            .collect();
        let brewing_stands: Vec<StoredBrewingStandV3> = rt
            .brewing_stands
            .iter()
            .map(|(&pos, b)| StoredBrewingStandV3 {
                pos,
                bottles: std::array::from_fn(|i| {
                    b.bottles[i].map(|bt| StoredBrewingBottleV3 {
                        item: bt.item.0,
                        potion: bt.potion.0,
                    })
                }),
                reagent: b.reagent.map(|r| r.0),
                fuel_points: b.fuel_points,
                brew_time: b.brew_time,
                last_reagent: b.last_reagent.map(|r| r.0),
            })
            .collect();
        let chest_slots: Vec<StoredChestV3> = rt
            .chest_slots
            .iter()
            .map(|(&pos, slots)| {
                let be_type = rt
                    .block_entities
                    .get(&pos)
                    .map(|r| r.be_type.0)
                    .or_else(|| {
                        self.get_block(dim, pos)
                            .ok()
                            .and_then(vanilla_block_entity_type)
                            .map(|t| t.0)
                    })
                    .unwrap_or(BLOCK_ENTITY_TYPE_CHEST);
                StoredChestV3 {
                    pos,
                    be_type,
                    slots: std::array::from_fn(|i| {
                        slots[i].as_ref().map(RuntimeItemStack::to_stored_v3)
                    }),
                }
            })
            .collect();
        let end_gateways: Vec<StoredEndGatewayV3> = rt
            .end_gateways
            .values()
            .map(|gw| StoredEndGatewayV3 {
                pos: gw.pos,
                exit_portal: gw.exit_portal,
                exact_teleport: gw.exact_teleport,
                age: gw.age,
                teleport_cooldown: gw.teleport_cooldown,
            })
            .collect();
        let mut comparator_outputs = Vec::new();
        let mut hopper_cooldowns = Vec::new();
        for &pos in rt.block_deltas.keys() {
            let sig = rt.redstone.get_comparator_signal(pos);
            if sig > 0 {
                comparator_outputs.push((pos, sig));
            }
            let cd = rt.redstone.hopper_cooldown(pos);
            if cd > 0 {
                hopper_cooldowns.push((pos, cd));
            }
        }
        for &pos in rt.small_containers.keys() {
            let cd = rt.redstone.hopper_cooldown(pos);
            if cd > 0 && !hopper_cooldowns.iter().any(|&(p, _)| p == pos) {
                hopper_cooldowns.push((pos, cd));
            }
        }
        let moving_pistons: Vec<StoredMovingPistonV3> = rt
            .redstone
            .moving_pistons()
            .values()
            .map(|mp| StoredMovingPistonV3 {
                pos: mp.pos,
                moved_state: mp.moved_state.0,
                direction: mp.direction.to_3d_data_value(),
                extending: mp.extending,
                is_source_piston: mp.is_source_piston,
                progress: mp.progress,
            })
            .collect();
        let rs_tick = rt.redstone.current_tick();
        let redstone = StoredRedstoneStateV3 {
            current_tick: rs_tick,
            pending_ticks: rt
                .redstone
                .pending_ticks()
                .filter_map(|(pos, id, target_tick, priority, seq)| {
                    Some(StoredRedstoneTickV3 {
                        pos,
                        block_id: default_state(id)?.0,
                        target_tick,
                        priority,
                        seq,
                    })
                })
                .collect(),
            pending_block_events: rt
                .redstone
                .pending_events()
                .filter_map(|(pos, id, event_id, param)| {
                    Some(StoredRedstoneBlockEventV3 {
                        pos,
                        block_id: default_state(id)?.0,
                        event_id,
                        param,
                    })
                })
                .collect(),
            torch_toggles: rt
                .redstone_torch_toggles_shadow
                .iter()
                .filter(|t| rs_tick.saturating_sub(t.when) <= 60)
                .copied()
                .collect(),
            comparator_outputs,
            hopper_cooldowns,
            moving_pistons,
        };
        let mut entities = Vec::new();
        for ent in rt.entities.persisted_entities() {
            if ent.removed || ent.type_id == EntityTypeId::PLAYER {
                continue;
            }
            let dropped = rt.dropped_stacks.get(&ent.id);
            let mut record = entity_instance_to_stored_v3_with_stack(ent, dropped);
            if let EntityKindState::Minecart(mc) = &ent.kind
                && let Some(slots) = &mc.chest_slots
                && rt.cart_stacks.contains_key(&ent.id)
            {
                let size = if mc.kind == MinecartKind::Hopper {
                    5
                } else {
                    27
                };
                record.payload =
                    encode_small_container_v3(&cart_inventory(rt, ent.id, slots, size));
            } else if ent.type_id == EntityTypeId::TRIDENT
                && let Some(stack) = dropped
            {
                record.payload = encode_small_container_v3(&[Some(stack.clone())]);
            } else if let Some((ticks, player)) = rt.entities.cure_progress(ent.id) {
                record.payload = b"ILCU".to_vec();
                record.payload.extend_from_slice(&ticks.to_le_bytes());
                record.payload.extend_from_slice(&player);
            }
            entities.push(record);
        }
        let scheduled_ticks: Vec<StoredScheduledTickV3> =
            rt.scheduled_ticks_shadow.values().copied().collect();
        let fluid_ticks = extract_fluid_ticks_v3(&rt.fluid_queue, self.world_tick);
        StoredDimensionData {
            dimension_key: dim.as_str().to_string(),
            center: rt.center,
            block_deltas,
            block_entities,
            furnaces,
            brewing_stands,
            chest_slots,
            end_gateways,
            entities,
            scheduled_ticks,
            fluid_ticks,
            redstone,
            ground: StoredRegionGround {
                revision: self.world_tick,
                tick: self.world_tick,
                // The legacy list is import-only. Entity records retain
                // precise positions, wear and components in every dimension.
                next_id: 1,
                entries: Vec::new(),
            },
        }
    }

    /// Exports the full multi-dimension runtime state into a canonical [`RegionCheckpointV3`].
    #[inline(never)]
    pub fn to_checkpoint_v3(
        &self,
        generation: u64,
    ) -> Result<RegionCheckpointV3, WorldRuntimeError> {
        let mut dimensions_out = Vec::with_capacity(3);
        for (dim, rt) in [
            (DimensionId::Overworld, &self.overworld),
            (DimensionId::Nether, &self.nether),
            (DimensionId::End, &self.end),
        ] {
            dimensions_out.push(self.export_dimension_v3(dim, rt));
        }

        let mut players = Vec::with_capacity(self.players.len());
        for player in self.players.values() {
            let kind = player.open_container.as_ref().map(|(_, kind, _)| kind);
            let inputs = self
                .player_menus
                .get(&player.uuid)
                .map_or(&[][..], |session| session.owned_inputs(kind));
            if inputs.iter().all(Option::is_none) {
                players.push(player.to_stored_v3());
                continue;
            }
            // Simulate returning only owned inputs on a copy. The cursor has
            // its own ILRG field. Never close or mutate the live session.
            let mut snapshot = player.clone();
            for input in inputs.iter().flatten() {
                if let Some(overflow) = snapshot.give_stack(input.clone()) {
                    let dim = dimensions_out
                        .iter_mut()
                        .find(|d| d.dimension_key == player.dimension.as_str())
                        .ok_or(WorldError::Unavailable)?;
                    snapshot_menu_drop(dim, player, &overflow)?;
                }
            }
            players.push(snapshot.to_stored_v3());
        }

        Ok(RegionCheckpointV3 {
            settings: Some(StoredWorldSettings {
                difficulty: self.difficulty,
                difficulty_locked: self.difficulty_locked,
                rules: self.gamerules.clone(),
            }),
            surveys: self.surveys.clone(),
            tick_snapshot: Some(Box::new(
                ironleaf_storage::region_checkpoint::TickSnapshot {
                    warnings: self.warnings.clone(),
                    streams: [
                        self.weather_rng.state(),
                        self.overworld.tick_rng.state(),
                        self.nether.tick_rng.state(),
                        self.end.tick_rng.state(),
                    ],
                    sculk: [&self.overworld, &self.nether, &self.end]
                        .map(|rt| rt.redstone.sculk_snapshot()),
                },
            )),
            timers: self
                .timers
                .entries()
                .map(|(t, n)| (t, n.to_owned()))
                .collect(),
            generation,
            world_revision: generation,
            seed: self.config.seed,
            world_time: i64::try_from(self.world_tick).unwrap_or(i64::MAX),
            day_time: i64::try_from(self.day_time).unwrap_or(i64::MAX),
            weather: StoredWeatherV3 {
                clear_weather_time: self.weather.clear_weather_time,
                rain_time: self.weather.rain_time,
                thunder_time: self.weather.thunder_time,
                raining: self.weather.raining,
                thundering: self.weather.thundering,
                rain_level: self.weather.rain_level,
                thunder_level: self.weather.thunder_level,
            },
            spawn_dimension: self.default_spawn_dim.as_str().to_string(),
            spawn_pos: self.default_spawn_pos,
            dragon_fight: dragon_fight_to_stored_v3(
                &self.dragon_fight,
                self.dragon_arena_initialized,
            ),
            dimensions: dimensions_out,
            players,
        })
    }

    #[inline(never)]
    fn restore_dimension_from_v3(
        &mut self,
        stored_dim: &StoredDimensionData,
        has_player: bool,
    ) -> Result<(), WorldRuntimeError> {
        let Some(dim) = DimensionId::from_key(&stored_dim.dimension_key) else {
            return Ok(());
        };
        let has_state = !stored_dim.block_deltas.is_empty()
            || !stored_dim.block_entities.is_empty()
            || !stored_dim.furnaces.is_empty()
            || !stored_dim.brewing_stands.is_empty()
            || !stored_dim.chest_slots.is_empty()
            || !stored_dim.end_gateways.is_empty()
            || !stored_dim.entities.is_empty()
            || !stored_dim.scheduled_ticks.is_empty()
            || !stored_dim.fluid_ticks.is_empty()
            || !stored_dim.redstone.pending_ticks.is_empty()
            || !stored_dim.ground.entries.is_empty()
            || has_player;
        let saved_arena = dim == DimensionId::End && self.dragon_arena_initialized;
        self.dim_runtime_mut(dim).center = stored_dim.center;
        if dim == DimensionId::Overworld || has_state {
            // Loading a save must not generate an unsaved End arena. That
            // would edit terrain and allocate entity IDs before the original
            // actors and loot are restored. Normal play initializes it on
            // the next End access or tick, with the real occupancy known.
            self.ensure_terrain_adapter(dim, stored_dim.center)?;
        }

        if !stored_dim.block_deltas.is_empty() {
            let sky_dark = weather_sky_darkness(&self.weather);
            let dim_state = self.dimensions.dimension_mut(dim);
            let rt = match dim {
                DimensionId::Overworld => &mut self.overworld,
                DimensionId::Nether => &mut self.nether,
                DimensionId::End => &mut self.end,
            };
            let mut bridge = DimWorldBridge::new(
                dim,
                dim_state,
                rt.adapter.as_mut(),
                &mut self.edit_budget,
                &mut rt.block_deltas,
                &mut rt.block_entities,
                self.world_tick,
                self.day_time,
                sky_dark,
                &self.gamerules,
            );
            for &(pos, raw_state) in &stored_dim.block_deltas {
                let state = VanillaBlockState(raw_state);
                if !state.is_valid() || !dim.geometry().contains_y(pos.y) {
                    return Err(WorldError::Unavailable.into());
                }
                if bridge.is_position_loaded(pos) {
                    bridge.set_block(pos, state)?;
                } else {
                    // Keep unloaded edits authoritative without generating
                    // every visited chunk or running out of resident slots.
                    bridge.block_deltas.insert(pos, state);
                }
            }
            bridge.flush_to_adapter_and_relight(&mut self.pending_events);
        }

        for sf in &stored_dim.furnaces {
            self.dim_runtime_mut(dim).furnaces.insert(
                sf.pos,
                RuntimeFurnaceState {
                    input: sf.input.as_ref().map(RuntimeItemStack::from_stored_v3),
                    fuel: sf.fuel.as_ref().map(RuntimeItemStack::from_stored_v3),
                    output: sf.output.as_ref().map(RuntimeItemStack::from_stored_v3),
                    burn_time: sf.burn_time,
                    burn_duration: sf.burn_duration,
                    cook_progress: sf.cook_progress,
                    cook_total: sf.cook_total.max(1),
                    blast_or_smoker: sf.blast_or_smoker,
                },
            );
        }

        for sb in &stored_dim.brewing_stands {
            self.dim_runtime_mut(dim).brewing_stands.insert(
                sb.pos,
                BrewingStandState {
                    bottles: std::array::from_fn(|i| {
                        sb.bottles[i].map(|bt| BrewingBottle {
                            item: VanillaItemId(bt.item),
                            potion: combat_effects::PotionId(bt.potion),
                        })
                    }),
                    reagent: sb.reagent.map(VanillaItemId),
                    fuel_points: sb.fuel_points,
                    brew_time: sb.brew_time,
                    last_reagent: sb.last_reagent.map(VanillaItemId),
                },
            );
        }

        for sc in &stored_dim.chest_slots {
            self.dim_runtime_mut(dim).chest_slots.insert(
                sc.pos,
                std::array::from_fn(|i| sc.slots[i].as_ref().map(RuntimeItemStack::from_stored_v3)),
            );
        }

        for gw in &stored_dim.end_gateways {
            self.dim_runtime_mut(dim).end_gateways.insert(
                gw.pos,
                EndGatewayState {
                    pos: gw.pos,
                    exit_portal: gw.exit_portal,
                    exact_teleport: gw.exact_teleport,
                    age: gw.age,
                    teleport_cooldown: gw.teleport_cooldown,
                },
            );
        }

        for be in &stored_dim.block_entities {
            if let Some((small_slots, mask)) = decode_small_container_v3(&be.nbt_payload) {
                let remaining = (mask >> 9) as u8;
                self.dim_runtime_mut(dim).redstone.restore_crafting(
                    be.pos,
                    remaining,
                    stored_dim.redstone.current_tick,
                );
                let mask = mask & 0x1ff;
                if mask != 0 {
                    self.dim_runtime_mut(dim)
                        .crafter_disabled_slots
                        .insert(be.pos, mask);
                }
                let rt = self.dim_runtime_mut(dim);
                if rt.brewing_stands.contains_key(&be.pos) {
                    for (i, slot) in small_slots.into_iter().take(3).enumerate() {
                        if let Some(stack) = slot {
                            rt.bottle_stacks.insert((be.pos, i), stack);
                        }
                    }
                } else {
                    rt.small_containers.insert(be.pos, small_slots);
                }
                let nbt = build_vanilla_block_entity_nbt(
                    be.pos,
                    ironleaf_model::BlockEntityTypeId(be.be_type),
                    None,
                );
                let rec = BlockEntityRecord {
                    pos: be.pos,
                    be_type: ironleaf_model::BlockEntityTypeId(be.be_type),
                    nbt_payload: nbt,
                };
                self.dim_runtime_mut(dim)
                    .block_entities
                    .insert(be.pos, rec.clone());
                if let Some(adapter) = self.dim_runtime_mut(dim).adapter.as_mut() {
                    let _ = adapter.editor_mut().set_block_entity(rec);
                }
                continue;
            }

            let disamb = disambiguate_block_entity_v3(be);
            match disamb {
                BlockEntityDisambiguationV3::Furnace => {
                    self.dim_runtime_mut(dim)
                        .furnaces
                        .entry(be.pos)
                        .or_insert_with(|| decode_legacy_ilc2_furnace(&be.nbt_payload));
                }
                BlockEntityDisambiguationV3::Chest | BlockEntityDisambiguationV3::TrappedChest => {
                    if let Some(slots) = decode_legacy_ilc2_chest(&be.nbt_payload) {
                        self.dim_runtime_mut(dim)
                            .chest_slots
                            .entry(be.pos)
                            .or_insert(slots);
                    }
                }
                _ => {}
            }

            let resolved_be_type = match disamb {
                BlockEntityDisambiguationV3::Furnace => BLOCK_ENTITY_TYPE_FURNACE,
                BlockEntityDisambiguationV3::Chest => BLOCK_ENTITY_TYPE_CHEST,
                BlockEntityDisambiguationV3::TrappedChest => BLOCK_ENTITY_TYPE_TRAPPED_CHEST,
                BlockEntityDisambiguationV3::BrewingStand => BLOCK_ENTITY_TYPE_BREWING_STAND,
                BlockEntityDisambiguationV3::EndGateway => BLOCK_ENTITY_TYPE_END_GATEWAY,
                BlockEntityDisambiguationV3::Other(t) => t,
            };
            let nbt_payload = if be.nbt_payload.starts_with(b"ILC2") {
                build_vanilla_block_entity_nbt(
                    be.pos,
                    ironleaf_model::BlockEntityTypeId(resolved_be_type),
                    None,
                )
            } else {
                be.nbt_payload.clone()
            };
            let rec = BlockEntityRecord {
                pos: be.pos,
                be_type: ironleaf_model::BlockEntityTypeId(resolved_be_type),
                nbt_payload,
            };
            self.dim_runtime_mut(dim)
                .block_entities
                .insert(be.pos, rec.clone());
            if let Some(adapter) = self.dim_runtime_mut(dim).adapter.as_mut() {
                let _ = adapter.editor_mut().set_block_entity(rec);
            }
        }

        {
            let cur_tick = self.world_tick;
            let rt = self.dim_runtime_mut(dim);
            for (&p, &state) in &rt.block_deltas {
                rt.redstone.track_sculk(p, state);
            }
            rt.redstone_torch_toggles_shadow = stored_dim.redstone.torch_toggles.clone();
            for st in &stored_dim.scheduled_ticks {
                let delay = u32::try_from(st.trigger_tick.saturating_sub(cur_tick).max(1))
                    .unwrap_or(u32::MAX);
                let kind = match st.kind {
                    StoredTickKindV3::Block => TickKind::Block,
                    StoredTickKindV3::Fluid(fid) => TickKind::Fluid(FluidId(fid)),
                    StoredTickKindV3::FallingBlock => TickKind::FallingBlock,
                    StoredTickKindV3::Redstone => TickKind::Redstone,
                    StoredTickKindV3::Fire => TickKind::Fire,
                };
                schedule_tick_tracked(rt, st.pos, kind, delay, cur_tick, st.priority);
            }
            rt.redstone.restore_clock(stored_dim.redstone.current_tick);
            for t in &stored_dim.redstone.pending_ticks {
                if let Some(id) = state_to_block(VanillaBlockState(t.block_id)) {
                    rt.redstone
                        .restore_tick(t.pos, id, t.target_tick, t.priority, t.seq);
                }
            }
            for e in &stored_dim.redstone.pending_block_events {
                if let Some(id) = state_to_block(VanillaBlockState(e.block_id)) {
                    rt.redstone.restore_event(e.pos, id, e.event_id, e.param);
                }
            }
            for m in &stored_dim.redstone.moving_pistons {
                rt.redstone
                    .restore_motion(ironleaf_sim::redstone::MovingPistonState {
                        pos: m.pos,
                        moved_state: VanillaBlockState(m.moved_state),
                        direction: ironleaf_sim::redstone::Direction::from_3d_data_value(
                            m.direction,
                        ),
                        extending: m.extending,
                        is_source_piston: m.is_source_piston,
                        progress: m.progress,
                    });
            }
            for ft in &stored_dim.fluid_ticks {
                let delay = u32::try_from(ft.trigger_tick.saturating_sub(cur_tick).max(1))
                    .unwrap_or(u32::MAX);
                let _ = rt.fluid_queue.schedule(
                    ft.pos,
                    FluidId(ft.fluid_id),
                    delay,
                    cur_tick,
                    ft.priority,
                );
            }
            for &(pos, sig) in &stored_dim.redstone.comparator_outputs {
                rt.redstone.set_comparator_signal(pos, sig);
            }
            for &(pos, cd) in &stored_dim.redstone.hopper_cooldowns {
                rt.redstone.set_hopper_cooldown(pos, cd);
            }
        }

        let mut restored_item_signatures = Vec::new();
        // Preserve order for old saves. If a dimension contains deferred
        // loot, restore actors first so no item can displace a saved animal.
        let overflow =
            stored_dim.entities.len() > ironleaf_sim::entities::MAX_NON_PLAYER_ENTITIES_PER_SHARD;
        let deferred = |e: &&StoredEntityRecord| {
            overflow
                && matches!(
                    EntityTypeId(e.type_id),
                    EntityTypeId::ITEM | EntityTypeId::EXPERIENCE_ORB
                )
        };
        // Allocate the entire shard before resolving forward or backward links.
        // Even below the cap, removed entities and players leave holes in saved IDs.
        let mut ids = RestoredEntityIds::default();
        let mut allocated = Vec::new();
        for ent in stored_dim
            .entities
            .iter()
            .filter(|e| !deferred(e))
            .chain(stored_dim.entities.iter().filter(deferred))
        {
            let tid = EntityTypeId(ent.type_id);
            let eid = self
                .dim_runtime_mut(dim)
                .entities
                .spawn_loot(tid, dim, ent.position)?;
            if let Some(instance) = &ent.instance {
                ids.record(instance.entity_id, eid);
            }
            allocated.push((eid, ent));
        }
        if saved_arena {
            ids.remap_fight(&mut self.dragon_fight);
        }
        for (eid, ent) in allocated {
            let tid = EntityTypeId(ent.type_id);
            {
                let mut dropped_restore: Option<RuntimeItemStack> = None;
                if let Some(inst) = self.dim_runtime_mut(dim).entities.initializing_entity(eid) {
                    hydrate_saved_entity(inst, ent, &ids);
                    if let EntityKindState::Projectile(proj) = &mut inst.kind
                        && proj.kind == ProjectileKind::Trident
                        && let Some((damage, components_nbt)) =
                            decode_item_stack_trailer(&ent.payload)
                        && let Some(item) = items::item_from_name("trident")
                    {
                        let stack = RuntimeItemStack {
                            item,
                            count: 1,
                            damage,
                            components_nbt,
                        };
                        dropped_restore = Some(stack);
                    }
                    if let EntityKindState::Item(ref it) = inst.kind {
                        let bpos = BlockPos {
                            x: inst.pos[0].floor() as i32,
                            y: inst.pos[1].floor() as i32,
                            z: inst.pos[2].floor() as i32,
                        };
                        let (damage, components_nbt) =
                            decode_item_stack_trailer(&ent.payload).unwrap_or_default();
                        restored_item_signatures.push((
                            bpos,
                            it.item.0,
                            u32::from(it.count),
                            u32::from(damage),
                        ));
                        if damage > 0 || !components_nbt.is_empty() {
                            dropped_restore = Some(RuntimeItemStack {
                                item: it.item,
                                count: it.count,
                                damage,
                                components_nbt,
                            });
                        }
                    }
                } else {
                    return Err(WorldRuntimeError::Storage(
                        "missing allocated entity".into(),
                    ));
                }
                if tid == EntityTypeId::ZOMBIE_VILLAGER
                    && ent.payload.len() == 24
                    && ent.payload.starts_with(b"ILCU")
                {
                    let mut player = [0; 16];
                    player.copy_from_slice(&ent.payload[8..]);
                    let mut ticks = [0; 4];
                    ticks.copy_from_slice(&ent.payload[4..8]);
                    self.dim_runtime_mut(dim).entities.restore_cure(
                        eid,
                        u32::from_le_bytes(ticks),
                        player,
                    );
                } else if matches!(
                    tid,
                    EntityTypeId::TRIDENT
                        | EntityTypeId::CHEST_MINECART
                        | EntityTypeId::HOPPER_MINECART
                ) && let Some((mut slots, 0)) = decode_small_container_v3(&ent.payload)
                {
                    if tid == EntityTypeId::TRIDENT && slots.len() == 1 {
                        dropped_restore = slots.pop().flatten().filter(|s| {
                            items::item_name(s.item) == Some("trident") && s.count == 1
                        });
                    } else if matches!(
                        tid,
                        EntityTypeId::CHEST_MINECART | EntityTypeId::HOPPER_MINECART
                    ) && slots.len() <= 27
                    {
                        self.dim_runtime_mut(dim).set_cart_stacks(eid, slots);
                    }
                }
                if let Some(ds) = dropped_restore {
                    if tid == EntityTypeId::TRIDENT
                        && let Some(ent) = self.dim_runtime_mut(dim).entities.get_mut(eid)
                        && let EntityKindState::Projectile(proj) = &mut ent.kind
                    {
                        trident::set_enchantments(proj, &ds);
                    }
                    self.dim_runtime_mut(dim).dropped_stacks.insert(eid, ds);
                }
            }
        }

        for g in &stored_dim.ground.entries {
            let item_id = VanillaItemId(g.stack.item);
            if !item_id.is_valid() {
                continue;
            }
            if let Some(pos_idx) =
                restored_item_signatures
                    .iter()
                    .position(|&(p, it, c, damage)| {
                        // An old mirror can omit wear. Explicitly different
                        // damage identifies another tool at the same position.
                        p == g.position
                            && it == g.stack.item
                            && c == g.stack.count
                            && g.stack.wear.is_none_or(|wear| wear.damage == damage)
                    })
            {
                restored_item_signatures.swap_remove(pos_idx);
                continue;
            }
            let pos = [
                f64::from(g.position.x) + 0.5,
                f64::from(g.position.y) + 0.25,
                f64::from(g.position.z) + 0.5,
            ];
            // Legacy counts are u32. Bound the split before spawning anything
            // so a stack cannot be silently clamped or drive an unbounded loop.
            let mut stack = RuntimeItemStack::new(item_id, 1);
            if let Some(wear) = g.stack.wear {
                stack.damage = u16::try_from(wear.damage).map_err(|_| {
                    WorldRuntimeError::Storage("ground item damage out of range".into())
                })?;
            }
            let limit = u32::from(stack.max_stack_size().max(1));
            let mut remaining = g.stack.count;
            if remaining.div_ceil(limit) as usize > self.dim_runtime(dim).entities.loot_capacity() {
                return Err(WorldError::Capacity.into());
            }
            while remaining > 0 {
                stack.count = remaining.min(limit) as u8;
                remaining -= u32::from(stack.count);
                self.spawn_item_stack_entity(dim, pos, stack.clone())?;
            }
        }
        Ok(())
    }

    #[inline(never)]
    fn restore_players_from_v3(&mut self, players: &[StoredPlayerV3]) {
        for sp in players {
            let dim = DimensionId::from_key(&sp.dimension_key).unwrap_or(DimensionId::Overworld);
            let eid =
                self.dim_runtime_mut(dim)
                    .entities
                    .spawn_player(sp.player_uuid, dim, sp.position);
            let player = RuntimePlayer::from_stored_v3(
                sp,
                format!("player_{:02x}{:02x}", sp.player_uuid[0], sp.player_uuid[1]),
                eid,
            );
            self.players.insert(sp.player_uuid, player);
            self.sync_player_entity_metadata(sp.player_uuid);
        }
    }

    /// Restores a [`WorldRuntime`] from a [`RegionCheckpointV3`].
    #[inline(never)]
    pub fn from_checkpoint_v3(
        config: WorldRuntimeConfig,
        checkpoint: &RegionCheckpointV3,
    ) -> Result<Self, WorldRuntimeError> {
        Self::load_checkpoint_v3(config, checkpoint, true)
    }

    /// A multiplayer host retains offline UUID records separately. Never
    /// simulate a login/logout here: closing a full inventory would drop its
    /// saved cursor once at startup and again when the owner logs out.
    pub fn from_checkpoint_v3_offline(
        config: WorldRuntimeConfig,
        checkpoint: &RegionCheckpointV3,
    ) -> Result<Self, WorldRuntimeError> {
        Self::load_checkpoint_v3(config, checkpoint, false)
    }

    #[inline(never)]
    fn load_checkpoint_v3(
        mut config: WorldRuntimeConfig,
        checkpoint: &RegionCheckpointV3,
        admit_players: bool,
    ) -> Result<Self, WorldRuntimeError> {
        config.seed = checkpoint.seed;
        let mut runtime = Box::new(Self::new(config)?);
        if let Some(settings) = &checkpoint.settings {
            if settings.difficulty > 3 {
                return Err(WorldRuntimeError::Storage(
                    "invalid saved difficulty".into(),
                ));
            }
            runtime.difficulty = settings.difficulty;
            runtime.difficulty_locked = settings.difficulty_locked;
            runtime.gamerules = settings.rules.clone();
            runtime.keep_inventory = runtime.rule_bool("keep_inventory");
            runtime.config.random_tick_speed = runtime.rule_i32("random_tick_speed") as u32;
        }
        runtime.world_tick = u64::try_from(checkpoint.world_time.max(0)).unwrap_or(0);
        for (tick, name) in &checkpoint.timers {
            if !runtime.timers.schedule(name, *tick, false) {
                return Err(WorldError::Capacity.into());
            }
        }
        runtime.day_time = u64::try_from(checkpoint.day_time.max(0)).unwrap_or(0);
        runtime.weather.clear_weather_time = checkpoint.weather.clear_weather_time;
        runtime.weather.rain_time = checkpoint.weather.rain_time;
        runtime.weather.thunder_time = checkpoint.weather.thunder_time;
        runtime.weather.raining = checkpoint.weather.raining;
        runtime.weather.thundering = checkpoint.weather.thundering;
        runtime.weather.rain_level = if checkpoint.weather.rain_level.is_finite() {
            checkpoint.weather.rain_level.clamp(0.0, 1.0)
        } else if checkpoint.weather.raining {
            1.0
        } else {
            0.0
        };
        runtime.weather.thunder_level = if checkpoint.weather.thunder_level.is_finite() {
            checkpoint.weather.thunder_level.clamp(0.0, 1.0)
        } else if checkpoint.weather.thundering {
            1.0
        } else {
            0.0
        };
        runtime.prev_raining = checkpoint.weather.raining;
        runtime.prev_thundering = checkpoint.weather.thundering;
        let sky_dark = weather_sky_darkness(&runtime.weather);
        runtime.dimensions.set_weather(
            checkpoint.weather.raining,
            checkpoint.weather.thundering,
            sky_dark,
        );

        runtime.default_spawn_dim =
            DimensionId::from_key(&checkpoint.spawn_dimension).unwrap_or(DimensionId::Overworld);
        runtime.default_spawn_pos = checkpoint.spawn_pos;
        runtime
            .dimensions
            .dimension_mut(runtime.default_spawn_dim)
            .set_spawn_pos(checkpoint.spawn_pos);

        restore_dragon_fight_v3(&mut runtime.dragon_fight, &checkpoint.dragon_fight);
        runtime.dragon_arena_initialized = checkpoint.dragon_fight.arena_initialized
            || runtime.dragon_fight.dragon_killed
            || runtime.dragon_fight.previously_killed
            || !runtime.dragon_fight.gateways.is_empty()
            || runtime.dragon_fight.dragon.is_some();
        runtime.prev_dragon_boss_visible = runtime.dragon_fight.boss_event.visible;

        // Existing valid saves may already occupy the reserved headroom.
        // Restore all records before applying the new-growth policy.
        runtime.edit_budget.restoring = true;
        for stored_dim in &checkpoint.dimensions {
            let has_player = checkpoint
                .players
                .iter()
                .any(|p| p.dimension_key == stored_dim.dimension_key);
            runtime.restore_dimension_from_v3(stored_dim, has_player)?;
        }
        runtime.finish_edit_restore();
        if let Some(snapshot) = &checkpoint.tick_snapshot {
            runtime.weather_rng = TickRng::from_state(snapshot.streams[0]);
            for (idx, rt) in [
                &mut runtime.overworld,
                &mut runtime.nether,
                &mut runtime.end,
            ]
            .into_iter()
            .enumerate()
            {
                rt.tick_rng = TickRng::from_state(snapshot.streams[idx + 1]);
                rt.redstone.restore_sculk(&snapshot.sculk[idx])?;
            }
        }
        if admit_players {
            runtime.restore_players_from_v3(&checkpoint.players);
        }
        if let Some(snapshot) = &checkpoint.tick_snapshot {
            runtime.warnings.clone_from(&snapshot.warnings);
        }
        runtime.surveys.clone_from(&checkpoint.surveys);
        runtime.set_survey_budget();
        runtime.pending_events.clear();
        Ok(*runtime)
    }

    /// Decodes `ILRG v3` or losslessly upgrades `ILRG v1` / `ILRG v2` via
    /// [`legacy_to_vanilla_block`] & [`legacy_to_vanilla_item`] and restores [`WorldRuntime`].
    #[inline(never)]
    pub fn upgrade_and_restore(
        config: WorldRuntimeConfig,
        bytes: &[u8],
    ) -> Result<Self, WorldRuntimeError> {
        let cp3 = decode_region_checkpoint_v3_boxed(bytes)?;
        let mut world = Self::from_checkpoint_v3(config, &cp3)?;
        world.update_save_budget(cp3.generation, bytes.len(), None, None, false);
        Ok(world)
    }

    // -----------------------------------------------------------------------
    // Wave 2 Command & Gameplay Hooks
    // -----------------------------------------------------------------------

    /// Gives `count` of `item_name` (e.g. `"diamond"` or `"minecraft:diamond"`) to `player_uuid`.
    /// Returns the number of items actually inserted into the player's inventory.
    pub fn give_player_item(
        &mut self,
        player_uuid: [u8; 16],
        item_name: &str,
        count: u32,
    ) -> Result<u32, WorldRuntimeError> {
        let bare = item_name.strip_prefix("minecraft:").unwrap_or(item_name);
        let item_id = items::item_from_name(bare).ok_or_else(|| {
            WorldRuntimeError::InvalidContainer(format!("unknown item `{item_name}`"))
        })?;
        let mut remaining = count;
        let mut given = 0_u32;
        {
            let p = self
                .players
                .get_mut(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            let max_s = u32::from(items::max_stack_size(item_id).clamp(1, 99));
            while remaining > 0 {
                let batch = remaining.min(max_s) as u8;
                let unplaced = p.give_item(item_id, batch);
                let placed = u32::from(batch.saturating_sub(unplaced));
                given += placed;
                remaining -= u32::from(batch);
                if unplaced > 0 {
                    break;
                }
            }
        }
        if given > 0 {
            self.pending_events
                .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
        }
        Ok(given)
    }

    /// Clears matching items from `player_uuid`'s inventory (`slots[0..41]` + `cursor`).
    pub fn clear_player_items(
        &mut self,
        player_uuid: [u8; 16],
        item_filter: Option<&str>,
        max_count: Option<u32>,
    ) -> Result<u32, WorldRuntimeError> {
        let filter_id = match item_filter {
            Some(name) => {
                let bare = name.strip_prefix("minecraft:").unwrap_or(name);
                let id = items::item_from_name(bare).ok_or_else(|| {
                    WorldRuntimeError::InvalidContainer(format!("unknown item `{name}`"))
                })?;
                Some(id)
            }
            None => None,
        };
        let mut budget = max_count.unwrap_or(u32::MAX);
        let mut cleared = 0_u32;
        {
            let p = self
                .players
                .get_mut(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            for slot in p.slots.iter_mut().chain(std::iter::once(&mut p.cursor)) {
                if budget == 0 {
                    break;
                }
                if let Some(st) = slot.as_mut()
                    && filter_id.is_none_or(|fid| fid == st.item)
                {
                    let take = u32::from(st.count).min(budget);
                    cleared += take;
                    budget -= take;
                    if take >= u32::from(st.count) {
                        *slot = None;
                    } else {
                        st.count -= take as u8;
                    }
                }
            }
        }
        if cleared > 0 {
            self.pending_events
                .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
        }
        Ok(cleared)
    }

    /// Sets a block at `pos` by vanilla name or `block[prop=val,...]` specification.
    pub fn set_block_by_name(
        &mut self,
        dim: DimensionId,
        pos: BlockPos,
        block_spec: &str,
    ) -> Result<Vec<ChunkPos>, WorldRuntimeError> {
        let state = parse_block_spec(block_spec).ok_or_else(|| {
            WorldRuntimeError::Adapter(format!("unknown block spec `{block_spec}`"))
        })?;
        self.set_block(dim, pos, state)
    }

    /// Fills an inclusive cuboid `[from..=to]` with `block_spec`, capped at `32_768` blocks.
    pub fn fill_blocks_by_name(
        &mut self,
        dim: DimensionId,
        from: BlockPos,
        to: BlockPos,
        block_spec: &str,
    ) -> Result<usize, WorldRuntimeError> {
        let state = parse_block_spec(block_spec).ok_or_else(|| {
            WorldRuntimeError::Adapter(format!("unknown block spec `{block_spec}`"))
        })?;
        let min_x = from.x.min(to.x);
        let max_x = from.x.max(to.x);
        let min_y = from.y.min(to.y);
        let max_y = from.y.max(to.y);
        let min_z = from.z.min(to.z);
        let max_z = from.z.max(to.z);
        let dx = i64::from(max_x) - i64::from(min_x) + 1;
        let dy = i64::from(max_y) - i64::from(min_y) + 1;
        let dz = i64::from(max_z) - i64::from(min_z) + 1;
        let volume = dx.saturating_mul(dy).saturating_mul(dz);
        let cap = i64::from(
            self.gamerules
                .rule_i32("max_block_modifications")
                .clamp(1, MAX_FILL_BLOCK_MODIFICATIONS as i32),
        )
        .min(MAX_FILL_BLOCK_MODIFICATIONS as i64);
        if volume > cap {
            return Err(WorldRuntimeError::Adapter(format!(
                "fill volume {volume} exceeds cap {cap}"
            )));
        }
        let geom = dim.geometry();
        if min_y < geom.min_y || max_y >= geom.max_y() {
            return Err(WorldRuntimeError::Adapter(format!(
                "fill y range {min_y}..={max_y} out of dimension bounds"
            )));
        }

        let positions = (min_x..=max_x).flat_map(|x| {
            (min_y..=max_y).flat_map(move |y| (min_z..=max_z).map(move |z| BlockPos { x, y, z }))
        });
        self.preflight_edits(dim, positions, state)?;
        let min_cx = min_x.div_euclid(16);
        let max_cx = max_x.div_euclid(16);
        let min_cz = min_z.div_euclid(16);
        let max_cz = max_z.div_euclid(16);
        for cz in min_cz..=max_cz {
            for cx in min_cx..=max_cx {
                self.ensure_chunk(dim, ChunkPos { x: cx, z: cz })?;
            }
        }

        let sky_darkness = weather_sky_darkness(&self.weather);
        let is_raining = self.weather.is_raining();
        let is_thundering = self.weather.is_thundering();
        let world_tick = self.world_tick;
        let day_time = self.day_time;
        let dim_state = self.dimensions.dimension_mut(dim);
        let rt = match dim {
            DimensionId::Overworld => &mut self.overworld,
            DimensionId::Nether => &mut self.nether,
            DimensionId::End => &mut self.end,
        };
        let mut bridge = DimWorldBridge::new(
            dim,
            dim_state,
            rt.adapter.as_mut(),
            &mut self.edit_budget,
            &mut rt.block_deltas,
            &mut rt.block_entities,
            world_tick,
            day_time,
            sky_darkness,
            &self.gamerules,
        )
        .with_weather(is_raining, is_thundering);

        let mut count = 0_usize;
        for y in min_y..=max_y {
            for z in min_z..=max_z {
                for x in min_x..=max_x {
                    let bp = BlockPos { x, y, z };
                    if bridge.set_block(bp, state).is_ok() {
                        count += 1;
                    }
                }
            }
        }
        bridge.flush_to_adapter_and_relight(&mut self.pending_events);
        Ok(count)
    }

    /// Summons an entity in `dim` at `pos` by vanilla entity name (`"zombie"` / `"minecraft:zombie"`).
    pub fn summon_entity_by_name(
        &mut self,
        dim: DimensionId,
        entity_name: &str,
        pos: [f64; 3],
    ) -> Result<i32, WorldRuntimeError> {
        let bare = entity_name
            .strip_prefix("minecraft:")
            .unwrap_or(entity_name);
        let type_id = entity_from_name(bare).ok_or_else(|| {
            WorldRuntimeError::InvalidContainer(format!("unknown entity `{entity_name}`"))
        })?;
        self.spawn_mob(dim, type_id, pos)
    }

    /// Kills a player or entity by `target_entity_id` in `dim`.
    pub fn kill_player_or_entity(
        &mut self,
        dim: DimensionId,
        target_entity_id: i32,
    ) -> Result<bool, WorldRuntimeError> {
        let player_uuid = self
            .players
            .values()
            .find(|p| p.dimension == dim && p.entity_id == target_entity_id)
            .map(|p| p.uuid);
        if let Some(uuid) = player_uuid {
            self.handle_player_death(uuid)?;
            return Ok(true);
        }
        let removed = self.mark_defeated_entity_removed(dim, target_entity_id)?;
        if removed {
            self.pending_events.push(RuntimeEvent::EntityRemoved {
                dimension: dim,
                entity_id: target_entity_id,
            });
            self.dim_runtime_mut(dim).entities.purge_removed();
        }
        Ok(removed)
    }

    /// Applies a named MC 26.3 status effect (`"speed"` / `"minecraft:speed"`) to `player_uuid`.
    pub fn apply_status_effect_by_name(
        &mut self,
        player_uuid: [u8; 16],
        effect_name: &str,
        duration_ticks: u32,
        amplifier: u8,
        ambient: bool,
        show_particles: bool,
    ) -> Result<bool, WorldRuntimeError> {
        let bare = effect_name
            .strip_prefix("minecraft:")
            .unwrap_or(effect_name);
        let effect_id = effect_from_name(bare).ok_or_else(|| {
            WorldRuntimeError::InvalidContainer(format!("unknown status effect `{effect_name}`"))
        })?;
        let vitals_changed = {
            let p = self
                .players
                .get_mut(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            let mut v_changed = false;
            if effect_id == EffectId::INSTANT_HEALTH {
                let heal = 4.0 * f32::from(1_u16 << amplifier.min(6));
                p.health = (p.health + heal).min(p.max_health);
                v_changed = true;
            } else if effect_id == EffectId::INSTANT_DAMAGE {
                let dmg = 6.0 * f32::from(1_u16 << amplifier.min(6));
                p.spend_health(dmg);
                v_changed = true;
            } else if effect_id == EffectId::SATURATION {
                let lvl = amplifier.saturating_add(1);
                p.food = p.food.saturating_add(lvl).min(20);
                p.saturation = (p.saturation + f32::from(lvl) * 2.0).min(f32::from(p.food));
                v_changed = true;
            } else {
                p.apply_timed_effect(ActiveEffect {
                    id: effect_id,
                    amplifier,
                    duration: i32::try_from(duration_ticks).unwrap_or(i32::MAX),
                    ambient,
                    show_particles,
                    show_icon: true,
                });
                if effect_id == EffectId::ABSORPTION {
                    v_changed = true;
                }
                if effect_id == EffectId::HEALTH_BOOST {
                    p.max_health = 20.0 + 4.0 * f32::from(amplifier.saturating_add(1));
                    v_changed = true;
                }
            }
            v_changed
        };
        self.sync_player_entity_metadata(player_uuid);
        self.pending_events
            .push(RuntimeEvent::PlayerEffectsChanged { player_uuid });
        if vitals_changed {
            self.pending_events
                .push(RuntimeEvent::PlayerVitalsChanged { player_uuid });
        }
        Ok(true)
    }

    /// Clears either one named effect or all active effects from `player_uuid`.
    pub fn clear_status_effects(
        &mut self,
        player_uuid: [u8; 16],
        effect_name: Option<&str>,
    ) -> Result<usize, WorldRuntimeError> {
        let target_id = match effect_name {
            Some(name) => {
                let bare = name.strip_prefix("minecraft:").unwrap_or(name);
                Some(effect_from_name(bare).ok_or_else(|| {
                    WorldRuntimeError::InvalidContainer(format!("unknown status effect `{name}`"))
                })?)
            }
            None => None,
        };
        let (removed, vitals_changed) = {
            let p = self
                .players
                .get_mut(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            let count = match target_id {
                Some(eid) => usize::from(p.effects.remove(eid).is_some()),
                None => {
                    let mut n = 0;
                    for raw in 0..EFFECTS.len() {
                        if p.effects.remove(EffectId(raw as u8)).is_some() {
                            n += 1;
                        }
                    }
                    n
                }
            };
            let prev_abs = p.absorption;
            let prev_max = p.max_health;
            p.absorption = p.absorption.min(p.effects.absorption_amount());
            p.max_health = 20.0
                + p.effects
                    .amplifier(EffectId::HEALTH_BOOST)
                    .map_or(0.0, |a| 4.0 * f32::from(a.saturating_add(1)));
            if p.health > p.max_health {
                p.health = p.max_health;
            }
            let v_changed = (p.absorption - prev_abs).abs() > f32::EPSILON
                || (p.max_health - prev_max).abs() > f32::EPSILON;
            (count, v_changed)
        };
        if removed > 0 {
            self.sync_player_entity_metadata(player_uuid);
            self.pending_events
                .push(RuntimeEvent::PlayerEffectsChanged { player_uuid });
            if vitals_changed {
                self.pending_events
                    .push(RuntimeEvent::PlayerVitalsChanged { player_uuid });
            }
        }
        Ok(removed)
    }

    /// Sets or adds XP points or levels on `player_uuid`, returning `(xp_level, xp_total, xp_progress)`.
    pub fn set_or_add_xp(
        &mut self,
        player_uuid: [u8; 16],
        amount: i32,
        levels: bool,
        add: bool,
    ) -> Result<(u32, u32, f32), WorldRuntimeError> {
        let out = {
            let p = self
                .players
                .get_mut(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            if levels {
                let next_lvl = if add {
                    if amount >= 0 {
                        p.xp_level.saturating_add(amount as u32)
                    } else {
                        p.xp_level.saturating_sub(amount.unsigned_abs())
                    }
                } else {
                    u32::try_from(amount.max(0)).unwrap_or(0)
                };
                p.set_level_preserving_progress(next_lvl);
            } else if add {
                if amount >= 0 {
                    p.add_xp(amount as u32);
                } else {
                    p.xp_total = p.xp_total.saturating_sub(amount.unsigned_abs());
                    let (lvl, prog) = combat_effects::level_from_total_xp(p.xp_total);
                    p.xp_level = lvl;
                    p.xp_progress = prog;
                }
            } else {
                p.xp_total = u32::try_from(amount.max(0)).unwrap_or(0);
                let (lvl, prog) = combat_effects::level_from_total_xp(p.xp_total);
                p.xp_level = lvl;
                p.xp_progress = prog;
            }
            (p.xp_level, p.xp_total, p.xp_progress)
        };
        self.pending_events
            .push(RuntimeEvent::PlayerExperienceChanged { player_uuid });
        Ok(out)
    }

    /// Sets weather (`/weather clear|rain|thunder`) for `duration_ticks`.
    pub fn set_weather_state(&mut self, raining: bool, thundering: bool, duration_ticks: u32) {
        let dur = duration_ticks.max(1);
        if !raining && !thundering {
            self.weather.clear_weather_time = dur;
            self.weather.rain_time = 0;
            self.weather.thunder_time = 0;
            self.weather.raining = false;
            self.weather.thundering = false;
            self.weather.rain_level = 0.0;
            self.weather.thunder_level = 0.0;
        } else {
            self.weather.clear_weather_time = 0;
            self.weather.rain_time = dur;
            self.weather.thunder_time = if thundering { dur } else { 0 };
            self.weather.raining = true;
            self.weather.thundering = thundering;
            self.weather.rain_level = 1.0;
            self.weather.thunder_level = if thundering { 1.0 } else { 0.0 };
        }
        let sky_dark = weather_sky_darkness(&self.weather);
        self.dimensions
            .set_weather(self.weather.raining, self.weather.thundering, sky_dark);
        self.prev_raining = self.weather.raining;
        self.prev_thundering = self.weather.thundering;
        self.prev_rain_level = self.weather.rain_level;
        self.prev_thunder_level = self.weather.thunder_level;
        self.pending_events.push(RuntimeEvent::WeatherChanged {
            raining: self.weather.raining,
            thundering: self.weather.thundering,
            rain_level: self.weather.rain_level,
            thunder_level: self.weather.thunder_level,
        });
    }

    pub fn set_player_spawnpoint(
        &mut self,
        player_uuid: [u8; 16],
        dim: DimensionId,
        pos: BlockPos,
        forced: bool,
    ) -> Result<(), WorldRuntimeError> {
        let p = self
            .players
            .get_mut(&player_uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        p.respawn = Some((dim, pos, forced));
        Ok(())
    }

    pub fn set_world_spawn(&mut self, dim: DimensionId, pos: BlockPos) {
        self.set_default_spawn(dim, pos);
    }

    /// Edits a `writable_book` in `slot_idx`, optionally signing it into a `written_book`.
    pub fn edit_writable_book(
        &mut self,
        player_uuid: [u8; 16],
        slot_idx: usize,
        pages: Vec<String>,
        title: Option<String>,
        sign: bool,
    ) -> Result<bool, WorldRuntimeError> {
        if slot_idx >= 41 {
            return Ok(false);
        }
        let writable_id = items::item_from_name("writable_book")
            .ok_or_else(|| WorldRuntimeError::InvalidContainer("missing writable_book".into()))?;
        let written_id = items::item_from_name("written_book")
            .ok_or_else(|| WorldRuntimeError::InvalidContainer("missing written_book".into()))?;
        let ok = {
            let p = self
                .players
                .get_mut(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            let author = p.username.clone();
            let Some(stack) = p.slots[slot_idx].as_mut() else {
                return Ok(false);
            };
            if stack.item != writable_id {
                return Ok(false);
            }
            let clamped_pages: Vec<String> = pages
                .into_iter()
                .take(100)
                .map(|pg| pg.chars().take(1024).collect())
                .collect();
            let mut java = stack.to_java_stack();
            java.added_components.retain(|c| {
                let id = c.component_id();
                id != DATA_COMPONENT_WRITABLE_BOOK_CONTENT
                    && id != DATA_COMPONENT_WRITTEN_BOOK_CONTENT
            });
            if sign {
                let book_title: String = title
                    .unwrap_or_else(|| "Untitled".to_owned())
                    .chars()
                    .take(32)
                    .collect();
                java.item_id = written_id.0 as i32;
                java.added_components
                    .push(ItemDataComponent::WrittenBookContent(Box::new(
                        WrittenBookData {
                            title: Filterable::plain(book_title),
                            author,
                            generation: 0,
                            pages: clamped_pages
                                .into_iter()
                                .map(|page| Filterable::plain(TextComponentNbt::Plain(page)))
                                .collect(),
                            resolved: true,
                        },
                    )));
            } else {
                java.added_components
                    .push(ItemDataComponent::WritableBookContent(
                        clamped_pages.into_iter().map(Filterable::plain).collect(),
                    ));
            }
            java.removed_components.retain(|id| {
                !matches!(
                    *id,
                    DATA_COMPONENT_WRITABLE_BOOK_CONTENT | DATA_COMPONENT_WRITTEN_BOOK_CONTENT
                )
            });
            let Some(updated) = RuntimeItemStack::from_java_stack(&java) else {
                return Ok(false);
            };
            *stack = updated;
            true
        };
        if ok {
            self.pending_events
                .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
        }
        Ok(ok)
    }

    /// Commit a paid menu selection only after revalidating the player, block and pyramid.
    pub fn purchase_beacon_effects(
        &mut self,
        uuid: [u8; 16],
        pos: BlockPos,
        primary: Option<EffectId>,
        secondary: Option<EffectId>,
    ) -> Result<bool, WorldRuntimeError> {
        let Some(p) = self.players.get(&uuid) else {
            return Err(WorldRuntimeError::PlayerNotFound);
        };
        let Some((id, RuntimeContainerKind::Beacon, Some(target))) = p.open_container else {
            return Ok(false);
        };
        if p.spectator
            || p.health <= 0.
            || pos != target
            || !self.is_open_container_still_valid(uuid)
            || primary.is_none()
        {
            return Ok(false);
        }
        let paid = self
            .player_menus
            .get(&uuid)
            .filter(|s| s.container_id == id)
            .and_then(|s| s.temp_slots[0].as_ref())
            .is_some_and(|s| {
                s.count == 1 && can_place_in_menu_slot(&RuntimeContainerKind::Beacon, 0, s)
            });
        if !paid || !self.set_beacon_effects(uuid, pos, primary, secondary)? {
            return Ok(false);
        }
        if let Some(s) = self.player_menus.get_mut(&uuid) {
            s.temp_slots[0] = None;
        }
        Ok(true)
    }

    /// Configures a beacon's active primary and optional secondary effects (validated against pyramid level).
    pub fn set_beacon_effects(
        &mut self,
        player_uuid: [u8; 16],
        beacon_pos: BlockPos,
        primary_effect: Option<EffectId>,
        secondary_effect: Option<EffectId>,
    ) -> Result<bool, WorldRuntimeError> {
        let dim = self
            .players
            .get(&player_uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?
            .dimension;
        if self.get_block(dim, beacon_pos).ok().and_then(block_name) != Some("beacon") {
            return Ok(false);
        }
        let Some(prim) = primary_effect else {
            if secondary_effect.is_some() {
                return Ok(false);
            }
            let rt = self.dim_runtime_mut(dim);
            rt.beacons.remove(&beacon_pos);
            rt.beacon_selections.remove(&beacon_pos);
            return Ok(true);
        };
        let levels = self.compute_beacon_pyramid_levels(dim, beacon_pos);
        if !is_valid_beacon_primary(levels, prim)
            || secondary_effect
                .is_some_and(|e| levels < 4 || (e != EffectId::REGENERATION && e != prim))
        {
            return Ok(false);
        }
        let rt = self.dim_runtime_mut(dim);
        // Dormant selections count too, so repeatedly disabling a base
        // cannot bypass the per-dimension limit.
        if !rt.beacon_selections.contains_key(&beacon_pos)
            && rt.beacon_selections.len() >= MAX_TRACKED_BEACONS_PER_DIM
        {
            return Ok(false);
        }
        let sec = secondary_effect;
        rt.beacon_selections.insert(
            beacon_pos,
            BeaconSelection {
                primary: prim,
                secondary: sec,
            },
        );
        rt.beacons.insert(
            beacon_pos,
            RuntimeBeaconState {
                levels,
                primary: Some(prim),
                secondary: sec,
            },
        );
        self.apply_beacon_effects_at(dim, beacon_pos, levels, Some(prim), sec);
        Ok(true)
    }

    fn compute_beacon_pyramid_levels(&self, dim: DimensionId, pos: BlockPos) -> u8 {
        let mut levels = 0_u8;
        for layer in 1..=4_i32 {
            let y = pos.y - layer;
            let mut ok = true;
            for dz in -layer..=layer {
                for dx in -layer..=layer {
                    let b = self
                        .get_block(
                            dim,
                            BlockPos {
                                x: pos.x + dx,
                                y,
                                z: pos.z + dz,
                            },
                        )
                        .ok()
                        .and_then(block_name);
                    if !matches!(
                        b,
                        Some(
                            "iron_block"
                                | "gold_block"
                                | "emerald_block"
                                | "diamond_block"
                                | "netherite_block"
                        )
                    ) {
                        ok = false;
                        break;
                    }
                }
                if !ok {
                    break;
                }
            }
            if ok {
                levels = layer as u8;
            } else {
                break;
            }
        }
        levels
    }

    fn apply_active_beacon_pulses(&mut self) {
        for dim in [
            DimensionId::Overworld,
            DimensionId::Nether,
            DimensionId::End,
        ] {
            let selections: Vec<_> = self
                .dim_runtime(dim)
                .beacon_selections
                .iter()
                .map(|(&pos, &choice)| (pos, choice))
                .collect();
            for (pos, choice) in selections {
                let chunk = ChunkPos {
                    x: pos.x >> 4,
                    z: pos.z >> 4,
                };
                if !self.dimensions.dimension(dim).store().is_loaded(chunk) {
                    self.dim_runtime_mut(dim).beacons.remove(&pos);
                    continue;
                }
                let Ok(block) = self.get_block(dim, pos) else {
                    continue;
                };
                if block_name(block) != Some("beacon") {
                    let rt = self.dim_runtime_mut(dim);
                    rt.beacons.remove(&pos);
                    rt.beacon_selections.remove(&pos);
                    continue;
                }
                let levels = self.compute_beacon_pyramid_levels(dim, pos);
                if !is_valid_beacon_primary(levels, choice.primary) {
                    self.dim_runtime_mut(dim).beacons.remove(&pos);
                    continue;
                }
                let primary = Some(choice.primary);
                let secondary = choice.secondary.filter(|_| levels >= 4);
                self.dim_runtime_mut(dim).beacons.insert(
                    pos,
                    RuntimeBeaconState {
                        levels,
                        primary,
                        secondary,
                    },
                );
                self.apply_beacon_effects_at(dim, pos, levels, primary, secondary);
            }
        }
    }

    fn apply_beacon_effects_at(
        &mut self,
        dim: DimensionId,
        pos: BlockPos,
        levels: u8,
        primary: Option<EffectId>,
        secondary: Option<EffectId>,
    ) {
        let Some(prim) = primary else {
            return;
        };
        let range = f64::from(10 + i32::from(levels) * 10);
        let duration = (9 + u32::from(levels) * 2) * 20;
        let same_double = levels >= 4 && secondary == Some(prim);
        let prim_amp = u8::from(same_double);
        let affected: Vec<[u8; 16]> = self
            .players
            .iter()
            .filter_map(|(&uid, p)| {
                (p.dimension == dim
                    && p.health > 0.0
                    && (p.position[0] - (f64::from(pos.x) + 0.5)).abs() <= range
                    && (p.position[2] - (f64::from(pos.z) + 0.5)).abs() <= range)
                    .then_some(uid)
            })
            .collect();
        for uid in affected {
            if let Some(p) = self.players.get_mut(&uid) {
                let dur_i32 = i32::try_from(duration).unwrap_or(i32::MAX);
                p.effects.apply(ActiveEffect {
                    id: prim,
                    amplifier: prim_amp,
                    duration: dur_i32,
                    ambient: true,
                    show_particles: true,
                    show_icon: true,
                });
                if levels >= 4
                    && let Some(sec) = secondary
                    && sec != prim
                {
                    p.effects.apply(ActiveEffect {
                        id: sec,
                        amplifier: 0,
                        duration: dur_i32,
                        ambient: true,
                        show_particles: true,
                        show_icon: true,
                    });
                }
            }
            self.pending_events
                .push(RuntimeEvent::PlayerEffectsChanged { player_uuid: uid });
        }
    }

    /// Toggles whether a Crafter slot (`0..9`) is disabled (`true`) or enabled (`false`).
    pub fn toggle_crafter_slot(
        &mut self,
        dim: DimensionId,
        pos: BlockPos,
        slot_idx: usize,
        disabled: bool,
    ) -> Result<bool, WorldRuntimeError> {
        if slot_idx >= 9 {
            return Ok(false);
        }
        if self.get_block(dim, pos).ok().and_then(block_name) != Some("crafter") {
            return Ok(false);
        }
        if disabled
            && self
                .dim_runtime(dim)
                .small_containers
                .get(&pos)
                .and_then(|c| c.get(slot_idx))
                .is_some_and(Option::is_some)
        {
            return Ok(false);
        }
        let mask = self
            .dim_runtime_mut(dim)
            .crafter_disabled_slots
            .entry(pos)
            .or_insert(0);
        let bit = 1_u16 << slot_idx;
        if disabled {
            *mask |= bit;
        } else {
            *mask &= !bit;
        }
        Ok(true)
    }

    pub fn is_crafter_slot_disabled(
        &self,
        dim: DimensionId,
        pos: BlockPos,
        slot_idx: usize,
    ) -> bool {
        if slot_idx >= 9 {
            return false;
        }
        self.dim_runtime(dim)
            .crafter_disabled_slots
            .get(&pos)
            .is_some_and(|m| (*m & (1_u16 << slot_idx)) != 0)
    }

    /// Casts a fishing bobber if none is active for `player_uuid`, or reels in an existing bobber.
    pub fn cast_or_reel_fishing_rod(
        &mut self,
        player_uuid: [u8; 16],
    ) -> Result<Option<i32>, WorldRuntimeError> {
        let rod_id = items::item_from_name("fishing_rod")
            .ok_or_else(|| WorldRuntimeError::InvalidContainer("missing fishing_rod".into()))?;
        let (dim, peid, ppos, pyaw, ppitch, creative, rod_slot, rod_enchants) = {
            let p = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            let main_idx = usize::from(p.selected_slot.min(8));
            let found = if p.slots[main_idx].as_ref().is_some_and(|s| s.item == rod_id) {
                Some((
                    main_idx,
                    p.slots[main_idx]
                        .as_ref()
                        .map(RuntimeItemStack::enchantments)
                        .unwrap_or_default(),
                ))
            } else if p.slots[40].as_ref().is_some_and(|s| s.item == rod_id) {
                Some((
                    40,
                    p.slots[40]
                        .as_ref()
                        .map(RuntimeItemStack::enchantments)
                        .unwrap_or_default(),
                ))
            } else {
                None
            };
            let Some((rslot, rench)) = found else {
                return Ok(None);
            };
            (
                p.dimension,
                p.entity_id,
                p.position,
                p.yaw,
                p.pitch,
                p.creative,
                rslot,
                rench,
            )
        };

        let existing_bobber = self
            .dim_runtime(dim)
            .entities
            .entities()
            .iter()
            .find(|e| {
                !e.removed
                    && e.type_id == EntityTypeId::FISHING_BOBBER
                    && matches!(e.kind, EntityKindState::FishingBobber(ref fb) if fb.owner_id == peid)
            })
            .map(|e| {
                let (biting, hooked) = match e.kind {
                    EntityKindState::FishingBobber(ref fb) => (fb.biting, fb.hooked_entity),
                    _ => (false, None),
                };
                (e.id, e.pos, biting, hooked)
            });

        if let Some((bid, bpos, biting, hooked_entity)) = existing_bobber {
            let in_open_water = self
                .dim_runtime(dim)
                .entities
                .fishing_hook_data(bid)
                .is_some_and(|data| data.open_water);
            // Reeling in releases one active slot. Reserve that slot for
            // XP and admit the entire catch before removing the bobber.
            let mut catch = Vec::new();
            if biting && hooked_entity.is_none() {
                let luck_lvl = rod_enchants
                    .iter()
                    .find(|&&(id, _)| id == EnchantmentId::LUCK_OF_THE_SEA)
                    .map_or(0, |&(_, l)| l);
                let seed =
                    mob_behaviors::splitmix64(self.rng_seed ^ self.world_tick ^ (bid as u64));
                let mut rng = SplitMixLootRng::new(seed);
                let ctx = LootContext {
                    tool_enchantments: rod_enchants.clone(),
                    tool: items::item_from_name("fishing_rod"),
                    luck: f32::from(luck_lvl)
                        + self
                            .players
                            .get(&player_uuid)
                            .map_or(0.0, |p| p.effects.luck_bonus()),
                    in_open_water,
                    biome_name: self
                        .dimensions
                        .dimension(dim)
                        .biome_at(BlockPos {
                            x: bpos[0].floor() as i32,
                            y: bpos[1].floor() as i32,
                            z: bpos[2].floor() as i32,
                        })
                        .and_then(ironleaf_world::vanilla_biomes::biome_name),
                    ..LootContext::default()
                };
                if let Some(drops) = evaluate_loot_table_by_name("gameplay/fishing", &ctx, &mut rng)
                {
                    catch.extend(
                        drops
                            .iter()
                            .filter(|d| d.count > 0 && d.item.is_valid())
                            .map(runtime_stack_from_loot_drop),
                    );
                }
                if catch.len() > self.dim_runtime(dim).entities.loot_capacity() {
                    return Err(WorldError::Capacity.into());
                }
                self.rng_seed = seed;
            }
            if let Some(ent) = self.dim_runtime_mut(dim).entities.get_mut(bid) {
                ent.removed = true;
            }
            self.pending_events.push(RuntimeEvent::EntityRemoved {
                dimension: dim,
                entity_id: bid,
            });
            self.dim_runtime_mut(dim).entities.purge_removed();

            if let Some(hooked_id) = hooked_entity {
                if let Some(target) = self.dim_runtime_mut(dim).entities.get_mut(hooked_id) {
                    target.vel[0] += (ppos[0] - target.pos[0]) * 0.1;
                    target.vel[1] += (ppos[1] - target.pos[1]) * 0.1 + 0.08;
                    target.vel[2] += (ppos[2] - target.pos[2]) * 0.1;
                }
            } else if biting {
                for stack in catch {
                    self.spawn_item_stack_entity(dim, bpos, stack)?;
                }
                self.spawn_loot_xp(dim, ppos, 3)?;
            }
            if !creative
                && let Some(p) = self.players.get_mut(&player_uuid)
                && let Some(rod) = p.slots[rod_slot].as_mut()
            {
                let unbreaking = rod_enchants
                    .iter()
                    .find(|&&(id, _)| id == EnchantmentId::UNBREAKING)
                    .map_or(0, |&(_, l)| l);
                let roll = ((mob_behaviors::splitmix64(self.rng_seed) & 0xFFFF) as f32) / 65536.0;
                if should_consume_durability(false, unbreaking, roll) {
                    rod.damage = rod.damage.saturating_add(1);
                    let max_d = items::max_damage(rod.item);
                    if max_d > 0 && rod.damage >= max_d {
                        p.slots[rod_slot] = None;
                    }
                    self.pending_events
                        .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
                }
            }
            return Ok(None);
        }

        let yaw_rad = f64::from(pyaw.to_radians());
        let pitch_rad = f64::from(ppitch.to_radians());
        let cos_p = pitch_rad.cos();
        let look = [
            -yaw_rad.sin() * cos_p,
            -pitch_rad.sin(),
            yaw_rad.cos() * cos_p,
        ];
        let spawn_pos = [
            ppos[0] + look[0] * 0.5,
            ppos[1] + 1.5,
            ppos[2] + look[2] * 0.5,
        ];
        let bid = self.dim_runtime_mut(dim).entities.spawn_entity(
            EntityTypeId::FISHING_BOBBER,
            dim,
            spawn_pos,
        )?;
        if let Some(ent) = self.dim_runtime_mut(dim).entities.get_mut(bid) {
            ent.vel = [look[0] * 0.4, look[1] * 0.4 + 0.1, look[2] * 0.4];
            ent.kind = EntityKindState::FishingBobber(ironleaf_sim::entities::FishingBobberState {
                owner_id: peid,
                hooked_entity: None,
                biting: false,
            });
        }
        self.pending_events.push(RuntimeEvent::EntitySpawned {
            dimension: dim,
            entity_id: bid,
        });
        Ok(Some(bid))
    }

    /// Fires a `firework_rocket` held by `player_uuid`, boosting Elytra flight if fall-flying.
    pub fn use_firework_rocket(
        &mut self,
        player_uuid: [u8; 16],
    ) -> Result<Option<i32>, WorldRuntimeError> {
        let fw_id = items::item_from_name("firework_rocket")
            .ok_or_else(|| WorldRuntimeError::InvalidContainer("missing firework_rocket".into()))?;
        let (dim, peid, ppos, pyaw, ppitch, fall_flying, creative, slot_idx) = {
            let p = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            let main_idx = usize::from(p.selected_slot.min(8));
            let found = if p.slots[main_idx].as_ref().is_some_and(|s| s.item == fw_id) {
                Some(main_idx)
            } else if p.slots[40].as_ref().is_some_and(|s| s.item == fw_id) {
                Some(40)
            } else {
                None
            };
            let Some(sidx) = found else {
                return Ok(None);
            };
            (
                p.dimension,
                p.entity_id,
                p.position,
                p.yaw,
                p.pitch,
                p.fall_flying,
                p.creative,
                sidx,
            )
        };
        let rocket = self
            .players
            .get(&player_uuid)
            .and_then(|p| p.slots[slot_idx].as_ref())
            .map(RuntimeItemStack::to_java_stack);
        let (flight, stars) = match rocket
            .as_ref()
            .and_then(|s| s.component(c::DATA_COMPONENT_FIREWORKS))
        {
            Some(ItemDataComponent::Fireworks(f)) => (
                f.flight_duration.min(255) as u8,
                f.explosions.len().min(255) as u8,
            ),
            _ => (1, 0),
        };
        let seed = self.rng_seed.wrapping_add(self.world_tick) as i64;
        let mut data = ironleaf_sim::entities::FireworkRocketData::new(flight, stars, seed);
        data.owner_id = Some(peid);
        data.attached_entity_id = fall_flying.then_some(peid);
        let eid = self.dim_runtime_mut(dim).entities.spawn_firework_rocket(
            dim,
            [ppos[0], ppos[1] + 1., ppos[2]],
            data,
            seed,
        )?;
        if !creative
            && let Some(p) = self.players.get_mut(&player_uuid)
            && let Some(st) = p.slots[slot_idx].as_mut()
        {
            if st.count > 1 {
                st.count -= 1;
            } else {
                p.slots[slot_idx] = None;
            }
            self.pending_events
                .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
        }
        let yaw_rad = f64::from(pyaw.to_radians());
        let pitch_rad = f64::from(ppitch.to_radians());
        let cos_p = pitch_rad.cos();
        let look = [
            -yaw_rad.sin() * cos_p,
            -pitch_rad.sin(),
            yaw_rad.cos() * cos_p,
        ];
        if fall_flying {
            let new_vel = if let Some(p) = self.players.get_mut(&player_uuid) {
                for (vel_i, &look_i) in p.velocity.iter_mut().zip(look.iter()) {
                    *vel_i += look_i * 0.1 + (look_i * 1.5 - *vel_i) * 0.5;
                }
                Some(p.velocity)
            } else {
                None
            };
            if let Some(vel) = new_vel
                && let Some(ent) = self.dim_runtime_mut(dim).entities.get_mut(peid)
            {
                ent.vel = vel;
            }
        }
        if let Some(ent) = self.dim_runtime_mut(dim).entities.get_mut(eid) {
            ent.vel = [look[0] * 0.5, 0.5, look[2] * 0.5];
            if let EntityKindState::Projectile(p) = &mut ent.kind {
                p.owner_id = Some(peid);
                p.target_id = fall_flying.then_some(peid);
            }
        }
        self.pending_events.push(RuntimeEvent::EntitySpawned {
            dimension: dim,
            entity_id: eid,
        });
        Ok(Some(eid))
    }

    pub const fn difficulty(&self) -> u8 {
        self.difficulty
    }

    pub const fn difficulty_locked(&self) -> bool {
        self.difficulty_locked
    }

    pub fn set_difficulty_locked(&mut self, locked: bool) -> bool {
        self.difficulty_locked = locked;
        self.difficulty_locked
    }

    pub fn set_difficulty(&mut self, difficulty: u8) -> Result<u8, WorldRuntimeError> {
        if self.difficulty_locked {
            return Err(WorldRuntimeError::Adapter(
                "difficulty is locked".to_string(),
            ));
        }
        if difficulty > 3 {
            return Err(WorldRuntimeError::Adapter(format!(
                "invalid difficulty `{difficulty}`"
            )));
        }
        self.difficulty = difficulty;
        self.config.difficulty_normal_or_hard = difficulty >= 2;
        Ok(self.difficulty)
    }

    /// Locates the nearest matching biome or structure in `dim` around `origin` within `max_radius_blocks`.
    pub fn locate_nearest_biome_or_structure(
        &self,
        dim: DimensionId,
        origin: BlockPos,
        target: &str,
        max_radius_blocks: i32,
    ) -> Result<Option<BlockPos>, WorldRuntimeError> {
        let radius = max_radius_blocks.max(16);
        let generator = self.dimensions.dimension(dim).generator();
        let bare = target.strip_prefix('#').unwrap_or(target);

        if let Some(target_biome) = biome_from_name(bare) {
            let step_blocks = 32_i32;
            let max_steps = (radius / step_blocks).max(1);
            let sample_qy = match dim {
                DimensionId::Overworld => 16,
                DimensionId::Nether => 16,
                DimensionId::End => 16,
            };
            let mut best: Option<(i64, BlockPos)> = None;
            for r in 0..=max_steps {
                for dz in -r..=r {
                    for dx in -r..=r {
                        if r > 0 && dx.abs() != r && dz.abs() != r {
                            continue;
                        }
                        let bx = origin.x + dx * step_blocks;
                        let bz = origin.z + dz * step_blocks;
                        let b = generator.biome_at_quart(bx >> 2, sample_qy, bz >> 2);
                        if b == target_biome {
                            let d2 =
                                i64::from(bx - origin.x).pow(2) + i64::from(bz - origin.z).pow(2);
                            if d2 <= i64::from(radius) * i64::from(radius)
                                && best.is_none_or(|(bd2, _)| d2 < bd2)
                            {
                                best = Some((
                                    d2,
                                    BlockPos {
                                        x: bx,
                                        y: generator.preliminary_surface_y(bx, bz),
                                        z: bz,
                                    },
                                ));
                            }
                        }
                    }
                }
                if let Some((_, bp)) = best {
                    return Ok(Some(bp));
                }
            }
            return Ok(None);
        }

        if let Some(struct_id) = structure_from_name(bare) {
            if bare.ends_with("stronghold") && dim == DimensionId::Overworld {
                let Some(cp) = generator.nearest_stronghold([origin.x, origin.z], 4) else {
                    return Ok(None);
                };
                let bx = cp.x * 16 + 4;
                let bz = cp.z * 16 + 4;
                let dx = i128::from(bx) - i128::from(origin.x);
                let dz = i128::from(bz) - i128::from(origin.z);
                let within = dx * dx + dz * dz <= i128::from(radius).pow(2);
                return Ok(within.then_some(BlockPos { x: bx, y: 0, z: bz }));
            }
            let st_meta = &STRUCTURES[usize::from(struct_id.0)];
            let origin_cx = origin.x.div_euclid(16);
            let origin_cz = origin.z.div_euclid(16);
            let max_chunk_r = (radius + 15) / 16;
            for (set_idx, ss) in STRUCTURE_SETS.iter().enumerate() {
                let entries = &STRUCTURE_SET_ENTRIES
                    [usize::from(ss.entry_start)..usize::from(ss.entry_start + ss.entry_len)];
                if !entries.iter().any(|e| e.structure_id == struct_id.0) {
                    continue;
                }
                if let ironleaf_world::vanilla_structures::StaticPlacement::RandomSpread {
                    spacing,
                    separation,
                    spread_type,
                    salt,
                    ..
                } = ss.placement
                {
                    let gx0 = origin_cx.div_euclid(spacing);
                    let gz0 = origin_cz.div_euclid(spacing);
                    let max_grid_r = (max_chunk_r / spacing).max(1) + 1;
                    let mut best: Option<(i64, BlockPos)> = None;
                    for gr in 0..=max_grid_r {
                        for gdz in -gr..=gr {
                            for gdx in -gr..=gr {
                                if gr > 0 && gdx.abs() != gr && gdz.abs() != gr {
                                    continue;
                                }
                                let probe_cx = (gx0 + gdx) * spacing;
                                let probe_cz = (gz0 + gdz) * spacing;
                                let cand = random_spread_chunk(
                                    generator.seed(),
                                    spacing,
                                    separation,
                                    spread_type,
                                    salt,
                                    probe_cx,
                                    probe_cz,
                                );
                                if !generator.is_placement_chunk_for_set(set_idx, cand) {
                                    continue;
                                }
                                let bx = cand.x * 16 + 8;
                                let bz = cand.z * 16 + 8;
                                let biome = generator.biome_at_quart(bx >> 2, 16, bz >> 2);
                                if !structure_accepts_biome(st_meta, biome) {
                                    continue;
                                }
                                let d2 = i64::from(bx - origin.x).pow(2)
                                    + i64::from(bz - origin.z).pow(2);
                                if d2 <= i64::from(radius) * i64::from(radius)
                                    && best.is_none_or(|(bd2, _)| d2 < bd2)
                                {
                                    best = Some((
                                        d2,
                                        BlockPos {
                                            x: bx,
                                            y: generator.preliminary_surface_y(bx, bz),
                                            z: bz,
                                        },
                                    ));
                                }
                            }
                        }
                        if let Some((_, bp)) = best {
                            return Ok(Some(bp));
                        }
                    }
                }
            }
            return Ok(None);
        }

        Err(WorldRuntimeError::InvalidContainer(format!(
            "unknown biome or structure `{target}`"
        )))
    }
}

struct BufferedEntityEvents {
    impacts: Vec<(BlockPos, Option<i32>)>,
    dimension: DimensionId,
    events: Vec<RuntimeEvent>,
    items: Vec<([f64; 3], VanillaItemId, u8)>,
    xp: Vec<([f64; 3], u32)>,
    falling_blocks: Vec<(BlockPos, VanillaBlockState)>,
    explosions: Vec<(DimensionId, [f64; 3], f32, bool, bool)>,
}

impl BufferedEntityEvents {
    fn new(dimension: DimensionId) -> Self {
        Self {
            impacts: Vec::new(),
            dimension,
            events: Vec::new(),
            items: Vec::new(),
            xp: Vec::new(),
            falling_blocks: Vec::new(),
            explosions: Vec::new(),
        }
    }

    fn flush_into(
        self,
        entities: &mut EntityShardManager,
        pending_events: &mut Vec<RuntimeEvent>,
        pending_explosions: &mut Vec<(DimensionId, [f64; 3], f32, bool, bool)>,
        pending_falling: &mut Vec<(BlockPos, VanillaBlockState)>,
    ) {
        for (pos, item, count) in self.items {
            let _ = spawn_reward(
                entities,
                pending_events,
                self.dimension,
                pos,
                Reward::Item(item, count),
            );
        }
        for (pos, amount) in self.xp {
            let _ = spawn_reward(
                entities,
                pending_events,
                self.dimension,
                pos,
                Reward::Xp(amount),
            );
        }
        pending_falling.extend(self.falling_blocks);
        pending_explosions.extend(self.explosions);
        pending_events.extend(self.events);
    }
}

impl EntityWorldAccess for BufferedEntityEvents {
    fn mob_died(&mut self, entity_id: i32) {
        self.events.push(RuntimeEvent::EntityEvent {
            dimension: self.dimension,
            entity_id,
            status: 3,
        });
    }

    fn projectile_landed(&mut self, pos: [f64; 3], owner: Option<i32>) {
        if self.impacts.len() < 256 {
            self.impacts.push((event_position(pos), owner));
        }
    }

    fn activate_command_minecart(&mut self, entity_id: i32, rail: BlockPos) {
        self.events.push(RuntimeEvent::CommandMinecartActivated {
            dimension: self.dimension,
            entity_id,
            rail,
        });
    }
    fn spawn_item(
        &mut self,
        pos: [f64; 3],
        item: VanillaItemId,
        count: u8,
    ) -> Result<u64, WorldError> {
        if count > 0 && item.is_valid() {
            self.items.push((pos, item, count));
        }
        Ok(0)
    }

    fn spawn_xp_orb(&mut self, pos: [f64; 3], amount: u32) -> Result<u64, WorldError> {
        self.xp.push((pos, amount));
        Ok(0)
    }

    fn spawn_falling_block(
        &mut self,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<u64, WorldError> {
        if self.falling_blocks.len() >= MAX_FALLING_BLOCKS_PER_SHARD {
            return Err(WorldError::Capacity);
        }
        self.falling_blocks.push((pos, state));
        Ok(0)
    }

    fn trigger_explosion(
        &mut self,
        pos: [f64; 3],
        power: f32,
        fire: bool,
        break_blocks: bool,
    ) -> Result<(), WorldError> {
        self.explosions
            .push((self.dimension, pos, power, fire, break_blocks));
        Ok(())
    }

    fn emit_block_event(&mut self, pos: BlockPos, event_id: u8, param: u8) {
        self.events.push(RuntimeEvent::BlockEvent {
            dimension: self.dimension,
            pos,
            event_id,
            param,
        });
    }

    fn emit_sound(&mut self, pos: [f64; 3], sound_id: u16, volume: f32, pitch: f32) {
        self.events.push(RuntimeEvent::Sound {
            dimension: self.dimension,
            pos,
            sound_id,
            volume,
            pitch,
        });
    }

    fn emit_level_event(&mut self, pos: BlockPos, event_id: u32, data: i32) {
        self.events.push(RuntimeEvent::LevelEvent {
            dimension: self.dimension,
            pos,
            event_id,
            data,
        });
    }
}

#[cfg(test)]
fn zero_stored_ground() -> StoredRegionGround {
    StoredRegionGround {
        revision: 0,
        tick: 0,
        next_id: 1,
        entries: Vec::new(),
    }
}

fn zero_stored_ledger() -> StoredRegionLedger {
    StoredRegionLedger {
        material_state: 0,
        resource_item: 0,
        resource_stack_limit: 64,
        tool_item: 0,
        tool_durability: 0,
        revision: 0,
        material_budget: 0,
        destroyed_material: 0,
        tool_budget: 0,
        issued_wear: 0,
        spent_wear: 0,
        broken_tools: 0,
        broken_wear: 0,
    }
}

fn weather_sky_darkness(weather: &WeatherState) -> u8 {
    if weather.is_thundering() {
        10
    } else if weather.is_raining() {
        4
    } else {
        0
    }
}

fn dye_color_from_item(item: VanillaItemId) -> Option<u8> {
    match items::item_name(item)? {
        "white_dye" => Some(0),
        "orange_dye" => Some(1),
        "magenta_dye" => Some(2),
        "light_blue_dye" => Some(3),
        "yellow_dye" => Some(4),
        "lime_dye" => Some(5),
        "pink_dye" => Some(6),
        "gray_dye" => Some(7),
        "light_gray_dye" => Some(8),
        "cyan_dye" => Some(9),
        "purple_dye" => Some(10),
        "blue_dye" => Some(11),
        "brown_dye" => Some(12),
        "green_dye" => Some(13),
        "red_dye" => Some(14),
        "black_dye" => Some(15),
        _ => None,
    }
}

// The v3 projectile and cloud records already contain the primary effect.
// Keep additional effects in the optional entity payload for old save compatibility.
const EXTRA_EFFECT_LIMIT: usize = 63;
fn restore_extra_effects(data: &[u8]) -> Vec<ActiveEffect> {
    let Some(bytes) = data.strip_prefix(b"ILPE") else {
        return Vec::new();
    };
    if bytes.len() > EXTRA_EFFECT_LIMIT * 6 || bytes.len() % 6 != 0 {
        return Vec::new();
    }
    bytes
        .as_chunks::<6>()
        .0
        .iter()
        .filter_map(|chunk| {
            let id = EffectId(chunk[0]);
            let duration = i32::from_le_bytes([chunk[2], chunk[3], chunk[4], chunk[5]]);
            (id.is_valid() && duration >= -1).then(|| ActiveEffect::new(id, duration, chunk[1]))
        })
        .collect()
}

fn apply_projectile_contents(ps: &mut ProjectileState, stack: &RuntimeItemStack) {
    let base = stack
        .potion_id()
        .and_then(|p| p.meta())
        .into_iter()
        .flat_map(|meta| meta.effects)
        .map(|spec| ActiveEffect::new(spec.effect, spec.duration, spec.amplifier));
    let custom = stack
        .to_java_stack()
        .added_components
        .into_iter()
        .find_map(|c| match c {
            ItemDataComponent::PotionContents(data) => Some(data.custom_effects),
            _ => None,
        })
        .unwrap_or_default();
    let mut effects = base
        .chain(custom.into_iter().filter_map(|raw| {
            let id = EffectId(u8::try_from(raw.effect_id).ok()?);
            id.is_valid().then(|| {
                ActiveEffect::new(
                    id,
                    raw.details.duration.max(-1),
                    raw.details.amplifier.clamp(0, 255) as u8,
                )
            })
        }))
        .map(|mut effect| {
            if ps.kind == ProjectileKind::Arrow && effect.duration > 0 {
                effect.duration = (effect.duration / 8).max(1);
            }
            effect
        });
    if let Some(first) = effects.next() {
        ps.potion_effect_id = Some(u16::from(first.id.0));
        ps.effect_duration_ticks = first.duration.max(0) as u32;
        ps.effect_amplifier = first.amplifier;
        ps.extra_effects = effects.take(EXTRA_EFFECT_LIMIT).collect();
    }
}

fn serialize_entity_kind_payload(ent: &EntityInstance) -> Vec<u8> {
    let mut out = Vec::new();
    match &ent.kind {
        EntityKindState::Projectile(ProjectileState { extra_effects, .. })
        | EntityKindState::AreaEffectCloud(ironleaf_sim::entities::AreaEffectCloudState {
            extra_effects,
            ..
        }) if !extra_effects.is_empty() => {
            out.extend_from_slice(b"ILPE");
            for effect in extra_effects.iter().take(EXTRA_EFFECT_LIMIT) {
                out.extend_from_slice(&[effect.id.0, effect.amplifier]);
                out.extend_from_slice(&effect.duration.to_le_bytes());
            }
        }
        EntityKindState::Mob(brain) => {
            out.push(1);
            out.push(u8::from(brain.sitting));
            match brain.tamed_owner {
                Some(owner) => {
                    out.push(1);
                    out.extend_from_slice(&owner);
                }
                None => out.push(0),
            }
            if let Some(ref v) = brain.villager {
                out.push(1);
                out.push(v.level);
                out.extend_from_slice(&v.xp.to_le_bytes());
                let offer_cnt = u16::try_from(v.offers.len()).unwrap_or(u16::MAX);
                out.extend_from_slice(&offer_cnt.to_le_bytes());
                for off in v.offers.iter().take(usize::from(offer_cnt)) {
                    out.extend_from_slice(&off.base_cost_a_item.0.to_le_bytes());
                    out.push(off.base_cost_a_count);
                    out.extend_from_slice(&off.result_item.0.to_le_bytes());
                    out.push(off.result_count);
                    out.extend_from_slice(&off.uses.to_le_bytes());
                    out.extend_from_slice(&off.max_uses.to_le_bytes());
                    out.extend_from_slice(&off.xp.to_le_bytes());
                }
            } else {
                out.push(0);
            }
        }
        EntityKindState::Mount(m) => {
            out.push(2);
            out.push(u8::from(m.tamed));
            out.push(u8::from(m.saddled));
            out.push(u8::from(m.has_chest));
            out.push(m.temper);
        }
        EntityKindState::Boat(b) => {
            out.push(3);
            out.push(u8::from(b.paddle_left));
            out.push(u8::from(b.paddle_right));
        }
        EntityKindState::Item(it) => {
            out.push(4);
            out.extend_from_slice(&it.item.0.to_le_bytes());
            out.push(it.count);
        }
        _ => out.push(0),
    }
    out
}

fn horizontal_offset(facing: Option<&str>, sign: i32, pos: BlockPos) -> Option<BlockPos> {
    match facing {
        Some("north") => Some(BlockPos {
            x: pos.x,
            y: pos.y,
            z: pos.z - sign,
        }),
        Some("south") => Some(BlockPos {
            x: pos.x,
            y: pos.y,
            z: pos.z + sign,
        }),
        Some("west") => Some(BlockPos {
            x: pos.x - sign,
            y: pos.y,
            z: pos.z,
        }),
        Some("east") => Some(BlockPos {
            x: pos.x + sign,
            y: pos.y,
            z: pos.z,
        }),
        _ => None,
    }
}

#[inline]
fn dim_from_player(p: &RuntimePlayer) -> DimensionId {
    p.dimension
}

fn entity_target_kind(type_id: EntityTypeId) -> TargetKind {
    match entity_meta(type_id).map(|m| m.name) {
        Some(
            "zombie" | "zombie_villager" | "husk" | "drowned" | "skeleton" | "stray" | "bogged"
            | "parched" | "wither_skeleton" | "wither" | "phantom" | "zombified_piglin" | "zoglin"
            | "zombie_horse" | "skeleton_horse" | "camel_husk",
        ) => TargetKind::Undead,
        Some("spider" | "cave_spider" | "silverfish" | "endermite" | "bee") => {
            TargetKind::Arthropod
        }
        _ if type_id.sensitive_to_impaling() => TargetKind::Aquatic,
        _ => TargetKind::Normal,
    }
}

fn entity_base_armor(type_id: EntityTypeId) -> f32 {
    match entity_meta(type_id).map(|m| m.name) {
        Some("zombie" | "zombie_villager" | "husk" | "drowned") => 2.0,
        Some("shulker") => 20.0,
        Some("magma_cube") => 3.0,
        _ => 0.0,
    }
}

fn entity_base_toughness(type_id: EntityTypeId) -> f32 {
    match entity_meta(type_id).map(|m| m.name) {
        Some("warden") => 0.0,
        _ => 0.0,
    }
}

#[inline]
fn is_climbable_block(state: VanillaBlockState) -> bool {
    matches!(
        block_name(state),
        Some(
            "ladder"
                | "vine"
                | "scaffolding"
                | "weeping_vines"
                | "weeping_vines_plant"
                | "twisting_vines"
                | "twisting_vines_plant"
                | "cave_vines"
                | "cave_vines_plant"
        )
    )
}

type ArmorPieceEnchants = (usize, Vec<(EnchantmentId, u8)>);
type PlayerArmorStats = (f32, f32, f32, Vec<ArmorPieceEnchants>);

fn player_armor_defense(p: &RuntimePlayer) -> PlayerArmorStats {
    let (armor, toughness, kb_res) = p.equipment_defense();
    let mut enchants = Vec::with_capacity(4);
    for slot_idx in 36..=39_usize {
        if let Some(stack) = p.slots[slot_idx].as_ref() {
            enchants.push((slot_idx - 36, stack.enchantments()));
        } else {
            enchants.push((slot_idx - 36, Vec::new()));
        }
    }
    (armor, toughness, kb_res, enchants)
}

fn player_has_shield(p: &RuntimePlayer) -> bool {
    p.blocking_item().is_some()
}

pub fn damage_player_shield(p: &mut RuntimePlayer, damage: u32) -> bool {
    if damage == 0 || p.creative {
        return false;
    }
    let Some(idx) = [40, usize::from(p.selected_slot.min(8))]
        .into_iter()
        .find(|&i| {
            p.slots[i]
                .as_ref()
                .is_some_and(RuntimeItemStack::blocks_attacks)
        })
    else {
        return false;
    };
    if let Some(st) = p.slots[idx].as_mut()
        && st.max_damage() > 0
    {
        let dmg_u16 = u16::try_from(damage).unwrap_or(u16::MAX);
        st.damage = st.damage.saturating_add(dmg_u16);
        let max_dmg = st.max_damage();
        if max_dmg > 0 && u32::from(st.damage) >= u32::from(max_dmg) {
            p.slots[idx] = None;
            p.shield_blocking = false;
            p.shield_use_ticks = 0;
        }
        return true;
    }
    false
}

fn damage_player_armor_pieces(p: &mut RuntimePlayer, outcomes: &[ThornsPieceOutcome]) -> bool {
    let mut changed = false;
    for outcome in outcomes {
        if outcome.durability_cost == 0 || outcome.piece_index >= 4 {
            continue;
        }
        let slot_idx = 36 + outcome.piece_index;
        if let Some(st) = p.slots[slot_idx].as_mut()
            && st.max_damage() > 0
        {
            let cost = u16::try_from(outcome.durability_cost).unwrap_or(u16::MAX);
            st.damage = st.damage.saturating_add(cost);
            let max_dmg = st.max_damage();
            if max_dmg > 0 && u32::from(st.damage) >= u32::from(max_dmg) {
                p.slots[slot_idx] = None;
            }
            changed = true;
        }
    }
    changed
}

pub fn runtime_stack_from_loot_drop(drop: &LootDrop) -> RuntimeItemStack {
    let mut stack = RuntimeItemStack::new(drop.item, drop.count.max(1));
    stack.damage = drop.damage;
    if drop.damage > 0 {
        let mut java = stack.to_java_stack();
        java.added_components
            .retain(|c| !matches!(c, ItemDataComponent::Damage(_)));
        java.added_components
            .push(ItemDataComponent::Damage(u32::from(drop.damage)));
        stack.apply_java_components(&java);
    }
    if drop.potion.is_some() {
        stack.with_potion_id(drop.potion);
    }
    if !drop.enchantments.is_empty() {
        let stored_book = items::item_name(drop.item) == Some("enchanted_book");
        stack.with_enchantments(&drop.enchantments, stored_book);
    }
    if let Some((pat, mat)) = drop.trim {
        stack.with_armor_trim(pat, mat);
    }
    let mut java = stack.to_java_stack();
    if let Some((id, duration)) = drop.stew_effect {
        java.added_components
            .push(ItemDataComponent::SuspiciousStewEffects(vec![
                c::StewEffect {
                    effect_id: i32::from(id.0),
                    duration: i32::from(duration),
                },
            ]));
    }
    if let Some(amp) = drop.ominous_amplifier {
        java.added_components
            .push(ItemDataComponent::OminousBottleAmplifier(i32::from(amp)));
    }
    if !drop.block_state_properties.is_empty() {
        java.added_components.push(ItemDataComponent::BlockState(
            drop.block_state_properties
                .iter()
                .map(|&(k, v)| c::BlockStateProperty {
                    name: k.into(),
                    value: v.into(),
                })
                .collect(),
        ));
    }
    stack.apply_java_components(&java);
    if let Some(name) = drop.custom_name {
        stack.with_custom_name(Some(name));
    }
    stack
}

fn encode_item_entity_metadata(
    ent: &EntityInstance,
    dropped_stack: Option<&RuntimeItemStack>,
    dirty_only: bool,
) -> Vec<u8> {
    let Some(stack) = dropped_stack.filter(|s| s.damage > 0 || !s.components_nbt.is_empty()) else {
        return ent.data.encode_wire_bytes(dirty_only);
    };
    let mut non_item = EntityData::new();
    let mut item_dirty = false;
    for entry in ent.data.entries() {
        if entry.index == data_idx::ITEM_STACK {
            item_dirty = entry.dirty;
        } else if !dirty_only || entry.dirty {
            non_item.set(entry.index, entry.value.clone());
        }
    }
    let mut out = non_item.encode_wire_bytes(false);
    if out.last() == Some(&0xFF) {
        out.pop();
    }
    if (!dirty_only || item_dirty)
        && let Ok(stack_bytes) = encode_vanilla_optional_stack(
            Some(&stack.to_java_stack()),
            InventoryLimits::vanilla_extended(),
        )
    {
        out.push(data_idx::ITEM_STACK);
        out.push(7); // EntityDataSerializers::ITEM_STACK
        out.extend_from_slice(&stack_bytes);
    }
    out.push(0xFF);
    out
}

#[inline]
const fn tick_kind_to_stored_v3(kind: TickKind) -> StoredTickKindV3 {
    match kind {
        TickKind::Block => StoredTickKindV3::Block,
        TickKind::Fluid(fid) => StoredTickKindV3::Fluid(fid.0),
        TickKind::FallingBlock => StoredTickKindV3::FallingBlock,
        TickKind::Redstone => StoredTickKindV3::Redstone,
        TickKind::Fire => StoredTickKindV3::Fire,
    }
}

struct ScheduledTickSink<'a> {
    queue: &'a mut ScheduledTickQueue,
    shadow: &'a mut BTreeMap<(BlockPos, TickKind, u64), StoredScheduledTickV3>,
    next_seq: &'a mut u64,
}

fn schedule_tick_parts(
    sink: ScheduledTickSink<'_>,
    pos: BlockPos,
    kind: TickKind,
    delay: u32,
    world_tick: u64,
    priority: i8,
) {
    if sink.queue.schedule(pos, kind, delay, world_tick, priority) {
        let trigger_tick = world_tick.saturating_add(u64::from(delay));
        let seq = *sink.next_seq;
        *sink.next_seq = sink.next_seq.wrapping_add(1);
        sink.shadow.insert(
            (pos, kind, trigger_tick),
            StoredScheduledTickV3 {
                trigger_tick,
                priority,
                sequence: seq,
                pos,
                kind: tick_kind_to_stored_v3(kind),
            },
        );
    }
}

fn schedule_tick_tracked(
    rt: &mut DimensionRuntime,
    pos: BlockPos,
    kind: TickKind,
    delay: u32,
    world_tick: u64,
    priority: i8,
) {
    schedule_tick_parts(
        ScheduledTickSink {
            queue: &mut rt.scheduled_ticks,
            shadow: &mut rt.scheduled_ticks_shadow,
            next_seq: &mut rt.next_scheduled_seq,
        },
        pos,
        kind,
        delay,
        world_tick,
        priority,
    );
}

fn flush_bridge_ticks(
    dim_state: &DimensionState,
    rt: &mut DimensionRuntime,
    world_tick: u64,
    queued_block: Vec<(BlockPos, u32, i8)>,
    queued_fluid: Vec<(BlockPos, u32, i8)>,
) {
    for (pos, delay, priority) in queued_block {
        let state =
            rt.block_deltas.get(&pos).copied().unwrap_or_else(|| {
                VanillaBlockState(dim_state.store().block(pos).map_or(0, |b| b.0))
            });
        let kind = if matches!(block_name(state), Some("fire" | "soul_fire")) {
            TickKind::Fire
        } else if is_falling_block(state) {
            TickKind::FallingBlock
        } else {
            TickKind::Block
        };
        // Repeated neighbor notifications must not shorten a hydration stage.
        if rt
            .scheduled_ticks_shadow
            .range((pos, kind, 0)..=(pos, kind, u64::MAX))
            .next()
            .is_none()
        {
            schedule_tick_tracked(rt, pos, kind, delay.max(1), world_tick, priority);
        }
    }
    for (pos, delay, priority) in queued_fluid {
        let state =
            rt.block_deltas.get(&pos).copied().unwrap_or_else(|| {
                VanillaBlockState(dim_state.store().block(pos).map_or(0, |b| b.0))
            });
        let fid = fluid_at(state).map_or(FluidId::WATER, |f| f.0);
        let _ = rt
            .fluid_queue
            .schedule(pos, fid, delay.max(1), world_tick, priority);
    }
}

fn collect_redstone_watch_states(
    bridge: &DimWorldBridge<'_>,
    watch_positions: &[BlockPos],
    edited_start: usize,
) -> Vec<(BlockPos, VanillaBlockState)> {
    let mut seen = BTreeSet::new();
    let mut states = Vec::new();
    let mut push_pos = |p: BlockPos| {
        if seen.insert(p)
            && let Ok(st) = bridge.get_block(p)
        {
            states.push((p, st));
        }
    };
    for &wp in watch_positions {
        push_pos(wp);
        for (dx, dy, dz) in [
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ] {
            push_pos(BlockPos {
                x: wp.x + dx,
                y: wp.y + dy,
                z: wp.z + dz,
            });
        }
    }
    for &(ep, _) in bridge.edited_positions.get(edited_start..).unwrap_or(&[]) {
        push_pos(ep);
    }
    states
}

fn sync_redstone_shadows_after_call(
    rt: &mut DimensionRuntime,
    watch_states: &[(BlockPos, VanillaBlockState)],
) {
    let now = rt.redstone.current_tick();
    rt.redstone_torch_toggles_shadow
        .retain(|t| now.saturating_sub(t.when) <= 60);
    for event in rt.redstone.take_events() {
        use ironleaf_sim::redstone::RedstoneEvent as E;
        let (pos, name) = match event {
            E::PistonExtended { pos, .. } => (pos, "block_activate"),
            E::PistonRetracted { pos, .. } => (pos, "block_deactivate"),
            E::NotePlayed { pos, .. } => (pos, "note_block_play"),
            E::BellRung { pos, .. } => (pos, "block_change"),
            E::TntPrimed { pos, .. } => (pos, "prime_fuse"),
            _ => continue,
        };
        rt.redstone.game_event(pos, name, false);
    }
    for &(pos, state) in watch_states {
        if matches!(
            block_name(state),
            Some("redstone_torch" | "redstone_wall_torch")
        ) && !rt
            .redstone_torch_toggles_shadow
            .iter()
            .any(|t| t.pos == pos && t.when == now)
        {
            rt.redstone_torch_toggles_shadow
                .push(StoredTorchToggleV3 { pos, when: now });
        }
    }
}

fn extract_fluid_ticks_v3(queue: &FluidTickQueue, world_tick: u64) -> Vec<StoredFluidTickV3> {
    if queue.is_empty() {
        return Vec::new();
    }
    let mut working = queue.clone();
    let mut out = Vec::new();
    let mut lo = 0_u64;
    while !working.is_empty() {
        let immediate = working.drain_due(lo, MAX_WORLD_TICKS_PER_STEP);
        if !immediate.is_empty() {
            for (pos, fid) in immediate {
                out.push(StoredFluidTickV3 {
                    trigger_tick: lo,
                    pos,
                    fluid_id: fid.0,
                    priority: 0,
                });
            }
            lo = lo.saturating_add(1);
            continue;
        }
        let anchor = lo.max(world_tick);
        let mut step = 1_u64;
        let mut hi = anchor;
        let mut found_hi = false;
        for _ in 0..40 {
            let probe_tick = anchor.saturating_add(step);
            let mut probe = working.clone();
            if !probe.drain_due(probe_tick, 1).is_empty() {
                hi = probe_tick;
                found_hi = true;
                break;
            }
            if probe_tick == u64::MAX {
                break;
            }
            step = step.saturating_mul(2);
        }
        if !found_hi {
            hi = u64::MAX;
            let mut probe = working.clone();
            if probe.drain_due(hi, 1).is_empty() {
                break;
            }
        }
        let mut l = anchor.saturating_add(1);
        let mut r = hi;
        while l < r {
            let mid = l + (r - l) / 2;
            let mut probe = working.clone();
            if probe.drain_due(mid, 1).is_empty() {
                l = mid + 1;
            } else {
                r = mid;
            }
        }
        let batch = working.drain_due(l, MAX_WORLD_TICKS_PER_STEP);
        if batch.is_empty() {
            break;
        }
        for (pos, fid) in batch {
            out.push(StoredFluidTickV3 {
                trigger_tick: l,
                pos,
                fluid_id: fid.0,
                priority: 0,
            });
        }
        lo = l.saturating_add(1);
    }
    out
}

fn protect_components(
    engine: &mut RedstoneEngine,
    pos: BlockPos,
    slots: &[Option<RuntimeItemStack>],
) {
    for (i, slot) in slots.iter().enumerate() {
        engine.set_automation_input(
            pos,
            i,
            slot.as_ref()
                .filter(|s| s.damage != 0 || !s.components_nbt.is_empty())
                .map(RuntimeItemStack::to_crafting_slot_item),
        );
        engine.set_slot_protected(
            pos,
            i,
            slot.as_ref()
                .is_some_and(|s| s.damage != 0 || !s.components_nbt.is_empty()),
        );
    }
}

fn bottle_stack(rt: &DimensionRuntime, p: BlockPos, i: usize) -> Option<RuntimeItemStack> {
    let bt = rt
        .brewing_stands
        .get(&p)?
        .bottles
        .get(i)
        .copied()
        .flatten()?;
    let mut stack = rt
        .bottle_stacks
        .get(&(p, i))
        .cloned()
        .unwrap_or_else(|| RuntimeItemStack::new(bt.item, 1));
    stack.item = bt.item;
    stack.count = 1;
    if items::item_name(bt.item) != Some("glass_bottle") && stack.potion_id() != Some(bt.potion) {
        let mut java = stack.to_java_stack();
        if let Some(ItemDataComponent::PotionContents(data)) = java
            .added_components
            .iter_mut()
            .find(|c| matches!(c, ItemDataComponent::PotionContents(_)))
        {
            data.potion_id = Some(i32::from(bt.potion.0));
            stack.apply_java_components(&java);
        } else {
            stack.with_potion_id(Some(bt.potion));
        }
    }
    Some(stack)
}

fn automation_stack(
    rt: &DimensionRuntime,
    origin: ironleaf_sim::redstone::StackOrigin,
    results: &[RuntimeItemStack],
) -> Option<RuntimeItemStack> {
    use ironleaf_sim::redstone::StackOrigin;
    match origin {
        StackOrigin::Recipe(index) => results.get(index).cloned(),
        StackOrigin::Ground(id) => rt.dropped_stacks.get(&id).cloned(),
        StackOrigin::Slot(p, i) => rt
            .chest_slots
            .get(&p)
            .and_then(|slots| slots.get(i))
            .or_else(|| rt.small_containers.get(&p)?.get(i))
            .or_else(|| {
                let f = rt.furnaces.get(&p)?;
                match i {
                    0 => Some(&f.input),
                    1 => Some(&f.fuel),
                    2 => Some(&f.output),
                    _ => None,
                }
            })
            .and_then(Option::as_ref)
            .cloned()
            .or_else(|| bottle_stack(rt, p, i)),
    }
}

const ARMOR_SLOTS: [(usize, EquipSlot); 4] = [
    (39, EquipSlot::Head),
    (38, EquipSlot::Chest),
    (37, EquipSlot::Legs),
    (36, EquipSlot::Feet),
];

fn sync_containers_from_redstone(
    rt: &mut DimensionRuntime,
    players: &mut BTreeMap<[u8; 16], RuntimePlayer>,
    events: &mut Vec<RuntimeEvent>,
) {
    let mut results = Vec::new();
    for (output, source) in rt.redstone.take_recipe_outputs() {
        // Resolve in recipe order so another machine may consume an earlier output.
        let input = source.and_then(|src| automation_stack(rt, src, &results));
        let stack = RuntimeItemStack::crafted_with_source(&output, input.as_ref());
        results.push(stack);
    }
    for (&pos, slots) in &mut rt.small_containers {
        for (i, slot) in slots.iter_mut().enumerate() {
            if let Some(stack) = slot
                && let Some(damage) = rt.redstone.tool_damage(pos, i)
            {
                stack.damage = damage;
            }
        }
    }
    // Resolve every origin against the same pre-transfer snapshot. This also
    // covers a component-bearing item crossing multiple hoppers in one tick.
    let mut moved: BTreeMap<_, _> = rt
        .redstone
        .take_stack_origins()
        .into_iter()
        .filter_map(|(dest, origin)| Some((dest, automation_stack(rt, origin, &results)?)))
        .collect();
    for (player_uuid, slot, origin) in rt.redstone.take_equipped_stacks() {
        if let Some(player) = players.get_mut(&player_uuid)
            && let Some((index, _)) = ARMOR_SLOTS.into_iter().find(|(_, s)| *s == slot)
            && let Some(mut stack) = automation_stack(rt, origin, &results)
        {
            stack.count = 1;
            player.slots[index] = Some(stack);
            events.push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
        }
    }
    for (id, origin) in rt.redstone.take_ejected_stacks() {
        if let Some(mut stack) = automation_stack(rt, origin, &results)
            && let Some(EntityKindState::Item(item)) = rt.entities.get(id).map(|e| &e.kind)
            && stack.item == item.item
        {
            stack.count = item.count;
            rt.dropped_stacks.insert(id, stack);
        }
    }
    for (pos, origin) in rt.redstone.take_placed_containers() {
        let mut contents = automation_stack(rt, origin, &results)
            .and_then(|s| s.container_items())
            .unwrap_or_default()
            .into_iter();
        rt.chest_slots
            .insert(pos, std::array::from_fn(|_| contents.next().flatten()));
    }
    let mut copy_slot = |key, dst: &mut Option<RuntimeItemStack>, src: ContainerSlot| {
        if let Some((item, n)) = src {
            if let Some(stack) = moved.remove(&key) {
                *dst = Some(stack);
            }
            if let Some(stack) = dst.as_mut().filter(|s| s.item == item) {
                stack.count = n;
            } else {
                *dst = Some(RuntimeItemStack::new(item, n));
            }
        } else {
            *dst = None;
        }
    };
    for (p, slots) in rt
        .chest_slots
        .iter_mut()
        .map(|(p, v)| (p, v.as_mut_slice()))
        .chain(
            rt.small_containers
                .iter_mut()
                .map(|(p, v)| (p, v.as_mut_slice())),
        )
    {
        if let Some(inv) = rt.redstone.get_container(*p) {
            for (i, (slot, &src)) in slots.iter_mut().zip(&inv.slots).enumerate() {
                copy_slot((*p, i), slot, src);
            }
        }
    }
    for (&p, f) in &mut rt.furnaces {
        if let Some(inv) = rt.redstone.get_container(p) {
            for (i, (slot, &src)) in [&mut f.input, &mut f.fuel, &mut f.output]
                .into_iter()
                .zip(&inv.slots)
                .enumerate()
            {
                copy_slot((p, i), slot, src);
            }
        }
    }
    for (&p, b) in &mut rt.brewing_stands {
        if let Some(inv) = rt.redstone.get_container(p)
            && let [a, c, d, reagent, fuel] = inv.slots.as_slice()
        {
            for (i, (bottle, src)) in b.bottles.iter_mut().zip([a, c, d]).enumerate() {
                if let Some(stack) = moved.remove(&(p, i))
                    && src.is_some_and(|(id, _)| stack.item == id)
                {
                    *bottle = Some(BrewingBottle {
                        item: stack.item,
                        potion: stack.potion_id().unwrap_or(PotionId::WATER),
                    });
                    rt.bottle_stacks.insert((p, i), stack);
                } else if bottle.map(|v| v.item) != src.map(|v| v.0) {
                    rt.bottle_stacks.remove(&(p, i));
                    *bottle = src.map(|(item, _)| BrewingBottle {
                        item,
                        potion: PotionId::WATER,
                    });
                }
            }
            b.reagent = reagent.map(|r| r.0);
            if b.fuel_points == 0 && fuel.is_some() {
                b.fuel_points = BLAZE_POWDER_FUEL_POINTS;
            }
        }
    }
}

fn sync_containers_to_redstone(rt: &mut DimensionRuntime) -> Vec<BlockPos> {
    let mut changed = Vec::new();
    for ent in rt.entities.entities() {
        if !ent.removed
            && let EntityKindState::Item(it) = &ent.kind
        {
            let pos = BlockPos {
                x: ent.pos[0].floor() as i32,
                y: ent.pos[1].floor() as i32,
                z: ent.pos[2].floor() as i32,
            };
            rt.redstone.track_item_entity(
                ent.id,
                pos,
                it.item,
                it.count,
                rt.dropped_stacks
                    .get(&ent.id)
                    .is_some_and(|s| s.damage > 0 || !s.components_nbt.is_empty()),
            );
        }
    }
    for (&pos, slots) in &rt.small_containers {
        protect_components(&mut rt.redstone, pos, slots);
        for (i, slot) in slots.iter().enumerate() {
            let damage = slot
                .as_ref()
                .filter(|s| matches!(items::item_name(s.item), Some("flint_and_steel" | "shears")))
                .map(|s| s.damage);
            rt.redstone.set_tool_damage(pos, i, damage);
        }
        rt.redstone.set_crafter_disabled(
            pos,
            rt.crafter_disabled_slots.get(&pos).copied().unwrap_or(0),
        );
        let next = ContainerState {
            slots: slots
                .iter()
                .map(|s| s.as_ref().map(|i| (i.item, i.count)))
                .collect(),
        };
        if rt.redstone.get_container(pos) != Some(&next) {
            rt.redstone.set_container(pos, next);
            changed.push(pos);
        }
    }
    for (&pos, slots) in &rt.chest_slots {
        protect_components(&mut rt.redstone, pos, slots);

        let converted: Vec<ContainerSlot> = slots
            .iter()
            .map(|s| s.as_ref().map(|it| (it.item, it.count)))
            .collect();
        let next = ContainerState { slots: converted };
        if rt.redstone.get_container(pos) != Some(&next) {
            rt.redstone.set_container(pos, next);
            changed.push(pos);
        }
    }
    for (&pos, f) in &rt.furnaces {
        for (i, slot) in [&f.input, &f.fuel, &f.output].into_iter().enumerate() {
            rt.redstone.set_slot_protected(
                pos,
                i,
                slot.as_ref()
                    .is_some_and(|s| s.damage > 0 || !s.components_nbt.is_empty()),
            );
        }
        let slots = vec![
            f.input.as_ref().map(|it| (it.item, it.count)),
            f.fuel.as_ref().map(|it| (it.item, it.count)),
            f.output.as_ref().map(|it| (it.item, it.count)),
        ];
        let next = ContainerState { slots };
        if rt.redstone.get_container(pos) != Some(&next) {
            rt.redstone.set_container(pos, next);
            changed.push(pos);
        }
    }
    let blaze_powder = items::item_from_name("blaze_powder");
    for (&pos, b) in &rt.brewing_stands {
        for (i, bottle) in b.bottles.iter().enumerate() {
            rt.redstone.set_slot_protected(
                pos,
                i,
                rt.bottle_stacks.contains_key(&(pos, i))
                    || bottle.is_some_and(|v| v.potion != PotionId::WATER),
            );
        }
        let slots = vec![
            b.bottles[0].map(|bt| (bt.item, 1)),
            b.bottles[1].map(|bt| (bt.item, 1)),
            b.bottles[2].map(|bt| (bt.item, 1)),
            b.reagent.map(|r| (r, 1)),
            if b.fuel_points > 0 {
                blaze_powder.map(|bp| (bp, 1))
            } else {
                None
            },
        ];
        let next = ContainerState { slots };
        if rt.redstone.get_container(pos) != Some(&next) {
            rt.redstone.set_container(pos, next);
            changed.push(pos);
        }
    }
    changed
}

fn restore_entity_kind_payload(ent: &mut EntityInstance, payload: &[u8]) {
    let Some(&tag) = payload.first() else {
        return;
    };
    match (tag, &mut ent.kind) {
        (1, EntityKindState::Mob(brain)) if payload.len() >= 4 => {
            brain.sitting = payload[1] != 0;
            let mut off = 2;
            if payload.get(off) == Some(&1) && payload.len() >= off + 17 {
                let mut owner = [0_u8; 16];
                owner.copy_from_slice(&payload[off + 1..off + 17]);
                brain.tamed_owner = Some(owner);
                off += 17;
            } else {
                off += 1;
            }
            if payload.get(off) == Some(&1) && payload.len() >= off + 8 {
                let level = payload[off + 1];
                let xp = i32::from_le_bytes([
                    payload[off + 2],
                    payload[off + 3],
                    payload[off + 4],
                    payload[off + 5],
                ]);
                let offer_cnt =
                    usize::from(u16::from_le_bytes([payload[off + 6], payload[off + 7]]));
                off += 8;
                let mut decoded_offers = Vec::with_capacity(offer_cnt.min(64));
                for idx in 0..offer_cnt {
                    if payload.len() < off + 22 {
                        break;
                    }
                    let base_cost_a_item = VanillaItemId(u32::from_le_bytes([
                        payload[off],
                        payload[off + 1],
                        payload[off + 2],
                        payload[off + 3],
                    ]));
                    let base_cost_a_count = payload[off + 4];
                    let result_item = VanillaItemId(u32::from_le_bytes([
                        payload[off + 5],
                        payload[off + 6],
                        payload[off + 7],
                        payload[off + 8],
                    ]));
                    let result_count = payload[off + 9];
                    let uses = i32::from_le_bytes([
                        payload[off + 10],
                        payload[off + 11],
                        payload[off + 12],
                        payload[off + 13],
                    ]);
                    let max_uses = i32::from_le_bytes([
                        payload[off + 14],
                        payload[off + 15],
                        payload[off + 16],
                        payload[off + 17],
                    ]);
                    let offer_xp = i32::from_le_bytes([
                        payload[off + 18],
                        payload[off + 19],
                        payload[off + 20],
                        payload[off + 21],
                    ]);
                    off += 22;
                    decoded_offers.push(VillagerOffer {
                        trade_index: idx as u16,
                        base_cost_a_item,
                        base_cost_a_count,
                        cost_b_item: None,
                        cost_b_count: 0,
                        result_item,
                        result_count,
                        uses,
                        max_uses,
                        xp: offer_xp,
                        special_price_diff: 0,
                        price_multiplier: 0.05,
                        demand: 0,
                        enchantment_id: None,
                        enchantment_level: 0,
                        potion_id: None,
                        exploration_decoration: None,
                    });
                }
                if let Some(ref mut v) = brain.villager {
                    v.level = level;
                    v.xp = xp;
                    if !decoded_offers.is_empty() {
                        v.offers = decoded_offers;
                    }
                }
            }
        }
        (2, EntityKindState::Mount(m)) if payload.len() >= 5 => {
            m.tamed = payload[1] != 0;
            m.saddled = payload[2] != 0;
            m.has_chest = payload[3] != 0;
            m.temper = payload[4];
        }
        (3, EntityKindState::Boat(b)) if payload.len() >= 3 => {
            b.paddle_left = payload[1] != 0;
            b.paddle_right = payload[2] != 0;
        }
        (4, EntityKindState::Item(it)) if payload.len() >= 6 => {
            it.item = VanillaItemId(u32::from_le_bytes([
                payload[1], payload[2], payload[3], payload[4],
            ]));
            it.count = payload[5];
        }
        _ => {}
    }
}

fn entity_instance_to_snapshot(
    ent: &EntityInstance,
    dropped_stack: Option<&RuntimeItemStack>,
) -> RuntimeEntitySnapshot {
    let data_value = match &ent.kind {
        EntityKindState::FallingBlock(fb) => fb.block_state.0 as i32,
        EntityKindState::ItemFrame(fr) => i32::from(fr.facing),
        EntityKindState::Projectile(p) => p.owner_id.unwrap_or(0),
        EntityKindState::FishingBobber(f) => f.owner_id,
        _ => 0,
    };
    let encoded_metadata = if ent.type_id == EntityTypeId::ITEM {
        encode_item_entity_metadata(ent, dropped_stack, false)
    } else {
        ent.data.encode_wire_bytes(false)
    };
    RuntimeEntitySnapshot {
        entity_id: ent.id,
        uuid: ent.uuid,
        type_id: ent.type_id,
        position: ent.pos,
        velocity: ent.vel,
        yaw: ent.yaw,
        pitch: ent.pitch,
        head_yaw: ent.head_yaw,
        data_value,
        encoded_metadata,
    }
}

fn orient_block_state(
    bname: &str,
    base: VanillaBlockState,
    face: u8,
    yaw: f32,
    pitch: f32,
    cursor_y: f32,
) -> VanillaBlockState {
    let mut state = base;
    let quad = ((yaw.rem_euclid(360.0) + 45.0) / 90.0).floor() as i32 % 4;
    let (horiz, opp_horiz) = match quad {
        0 => ("south", "north"),
        1 => ("west", "east"),
        2 => ("north", "south"),
        _ => ("east", "west"),
    };
    if get_property(state, "axis").is_some() {
        let axis = match face {
            0 | 1 => "y",
            2 | 3 => "z",
            _ => "x",
        };
        if let Some(s) = with_property(state, "axis", axis) {
            state = s;
        }
    }
    if get_property(state, "type").is_some() && bname.ends_with("_slab") {
        let slab_type = if face == 0 || (face >= 2 && cursor_y >= 0.5) {
            "top"
        } else {
            "bottom"
        };
        if let Some(s) = with_property(state, "type", slab_type) {
            state = s;
        }
    }
    if get_property(state, "half").is_some()
        && (bname.ends_with("_stairs") || bname.ends_with("_trapdoor"))
    {
        let half = if face == 0 || (face >= 2 && cursor_y >= 0.5) {
            "top"
        } else {
            "bottom"
        };
        if let Some(s) = with_property(state, "half", half) {
            state = s;
        }
    }
    if get_property(state, "facing").is_some() {
        let dir_6way = if pitch > 60.0 {
            "up"
        } else if pitch < -60.0 {
            "down"
        } else {
            opp_horiz
        };
        let desired = if bname.ends_with("_stairs") || bname.ends_with("_door") {
            horiz
        } else if bname == "observer" {
            if pitch > 60.0 {
                "down"
            } else if pitch < -60.0 {
                "up"
            } else {
                horiz
            }
        } else if matches!(
            bname,
            "dispenser" | "dropper" | "piston" | "sticky_piston" | "barrel" | "crafter"
        ) {
            dir_6way
        } else {
            opp_horiz
        };
        if let Some(s) = with_property(state, "facing", desired)
            .or_else(|| with_property(state, "facing", opp_horiz))
        {
            state = s;
        }
    }
    state
}

fn evaluate_grindstone(
    top: Option<&RuntimeItemStack>,
    bottom: Option<&RuntimeItemStack>,
) -> Option<(RuntimeItemStack, u32)> {
    let first = top.or(bottom)?;
    if [top, bottom].into_iter().flatten().any(|s| s.count != 1) {
        return None;
    }
    let mut result = first.clone();
    if let (Some(a), Some(b)) = (top, bottom) {
        if a.item != b.item {
            return None;
        }
        let max = a.max_damage();
        if max == 0 {
            if !a.can_stack_with(b) || a.enchantments().is_empty() {
                return None;
            }
            result.count = 2;
        } else {
            let remaining = max
                .saturating_sub(a.damage)
                .saturating_add(max.saturating_sub(b.damage))
                .saturating_add(max / 20);
            result.damage = max.saturating_sub(remaining);
        }
    } else if first.enchantments().is_empty() {
        return None;
    }
    let mut curses = BTreeMap::<EnchantmentId, u8>::new();
    let mut xp = 0u32;
    for (id, level) in [top, bottom]
        .into_iter()
        .flatten()
        .flat_map(RuntimeItemStack::enchantments)
    {
        let meta = id.meta()?;
        if meta.is_curse {
            let cur = curses.entry(id).or_default();
            *cur = (*cur).max(level);
        } else {
            let cost =
                meta.min_cost_base + i32::from(level.saturating_sub(1)) * meta.min_cost_per_level;
            xp = xp.saturating_add(cost.max(0) as u32);
        }
    }
    let book = items::item_name(first.item) == Some("enchanted_book");
    if book && curses.is_empty() {
        result.item = items::item_from_name("book")?;
    }
    result.with_repair_cost(combat_effects::prior_work_cost(curses.len() as u32));
    result.with_enchantments(&curses.into_iter().collect::<Vec<_>>(), book);
    Some((result, xp))
}

fn pull_matching_from_player_inv(
    player: &mut RuntimePlayer,
    item: VanillaItemId,
    max_count: u8,
) -> Option<RuntimeItemStack> {
    if max_count == 0 || !item.is_valid() {
        return None;
    }
    let mut pulled: Option<RuntimeItemStack> = None;
    for slot in &mut player.slots[0..36] {
        let Some(st) = slot.as_mut() else {
            continue;
        };
        if st.item != item {
            continue;
        }
        let cur_total = pulled.as_ref().map_or(0, |p| p.count);
        if cur_total >= max_count {
            break;
        }
        if let Some(ref p) = pulled
            && !p.can_stack_with(st)
        {
            continue;
        }
        let need = max_count - cur_total;
        let take = st.count.min(need);
        if take == 0 {
            continue;
        }
        if let Some(ref mut p) = pulled {
            p.count += take;
        } else {
            let mut first = st.clone();
            first.count = take;
            pulled = Some(first);
        }
        st.count -= take;
        if st.count == 0 {
            *slot = None;
        }
    }
    pulled
}

fn pull_ingredient_from_player_inv(
    player: &mut RuntimePlayer,
    ing: ironleaf_sim::vanilla_recipes::IngredientRef,
) -> Option<RuntimeItemStack> {
    for slot in &mut player.slots[0..36] {
        let Some(st) = slot.as_mut() else {
            continue;
        };
        if ing.matches(st.item) && st.count > 0 {
            let mut one = st.clone();
            one.count = 1;
            st.count -= 1;
            if st.count == 0 {
                *slot = None;
            }
            return Some(one);
        }
    }
    None
}

const fn is_output_menu_slot(kind: &RuntimeContainerKind, slot_idx: usize) -> bool {
    match kind {
        RuntimeContainerKind::Inventory | RuntimeContainerKind::CraftingTable => slot_idx == 0,
        RuntimeContainerKind::Anvil | RuntimeContainerKind::Grindstone => slot_idx == 2,
        RuntimeContainerKind::Stonecutter => slot_idx == 1,
        RuntimeContainerKind::SmithingTable => slot_idx == 3,
        RuntimeContainerKind::Merchant { .. } => slot_idx == 2,
        _ => false,
    }
}

const fn is_furnace_output_slot(kind: &RuntimeContainerKind, slot_idx: usize) -> bool {
    matches!(
        kind,
        RuntimeContainerKind::Furnace
            | RuntimeContainerKind::BlastFurnace
            | RuntimeContainerKind::Smoker
    ) && slot_idx == 2
}

fn armor_menu_slot_for_item(stack: &RuntimeItemStack) -> Option<usize> {
    match stack.equip_slot()? {
        EquipSlot::Head => Some(5),
        EquipSlot::Chest => Some(6),
        EquipSlot::Legs => Some(7),
        EquipSlot::Feet => Some(8),
        _ => None,
    }
}

fn can_place_in_menu_slot(
    kind: &RuntimeContainerKind,
    slot_idx: usize,
    stack: &RuntimeItemStack,
) -> bool {
    if is_output_menu_slot(kind, slot_idx) || is_furnace_output_slot(kind, slot_idx) {
        return false;
    }
    match kind {
        RuntimeContainerKind::Inventory => match slot_idx {
            5..=8 => armor_menu_slot_for_item(stack) == Some(slot_idx),
            _ => true,
        },
        RuntimeContainerKind::Furnace
        | RuntimeContainerKind::BlastFurnace
        | RuntimeContainerKind::Smoker
            if slot_idx == 1 =>
        {
            stack.cooking_fuel_ticks() > 0 || items::item_name(stack.item) == Some("bucket")
        }
        RuntimeContainerKind::BrewingStand => match slot_idx {
            0..=2 => matches!(
                items::item_name(stack.item),
                Some("glass_bottle" | "potion" | "splash_potion" | "lingering_potion")
            ),
            4 => stack.brewing_fuel_points().is_some(),
            _ => true,
        },
        RuntimeContainerKind::Beacon if slot_idx == 0 => matches!(
            items::item_name(stack.item),
            Some("iron_ingot" | "gold_ingot" | "emerald" | "diamond" | "netherite_ingot")
        ),
        RuntimeContainerKind::SmithingTable if slot_idx < 3 => {
            ironleaf_sim::vanilla_recipes::smithing_slot_accepts(slot_idx, stack.item)
        }
        RuntimeContainerKind::Grindstone if slot_idx < 2 => {
            items::max_damage(stack.item) > 0 || !stack.enchantments().is_empty()
        }
        RuntimeContainerKind::EnchantingTable if slot_idx == 1 => {
            items::item_name(stack.item) == Some("lapis_lazuli")
        }
        RuntimeContainerKind::ShulkerBox if slot_idx < 27 => {
            !items::item_name(stack.item).is_some_and(|n| n.ends_with("shulker_box"))
        }
        _ => true,
    }
}

fn slot_max_count(kind: &RuntimeContainerKind, slot_idx: usize, stack: &RuntimeItemStack) -> u8 {
    match kind {
        RuntimeContainerKind::Beacon | RuntimeContainerKind::EnchantingTable if slot_idx == 0 => 1,
        RuntimeContainerKind::BrewingStand if slot_idx < 3 => 1,
        RuntimeContainerKind::Inventory if (5..=8).contains(&slot_idx) => 1,
        _ => stack.max_stack_size(),
    }
}

const fn menu_container_len(kind: &RuntimeContainerKind, is_own_inv: bool) -> usize {
    if is_own_inv {
        46
    } else {
        kind.container_slot_count()
    }
}

const fn swap_target_menu_index(
    kind: &RuntimeContainerKind,
    is_own_inv: bool,
    button_num: i32,
) -> Option<usize> {
    if is_own_inv {
        match button_num {
            0..=8 => Some(36 + button_num as usize),
            40 => Some(45),
            _ => None,
        }
    } else if button_num >= 0 && button_num <= 8 {
        Some(kind.container_slot_count() + 27 + button_num as usize)
    } else {
        None
    }
}

fn cart_inventory(
    rt: &DimensionRuntime,
    id: i32,
    slots: &ironleaf_sim::entities::ChestSlots,
    size: usize,
) -> Vec<Option<RuntimeItemStack>> {
    slots
        .iter()
        .take(size)
        .enumerate()
        .map(|(i, slot)| {
            let (item, count) = (*slot)?;
            let mut stack = rt
                .cart_stacks
                .get(&id)
                .and_then(|v| v.get(i))
                .and_then(Option::as_ref)
                .filter(|s| s.item == item)
                .cloned()
                .unwrap_or_else(|| RuntimeItemStack::new(item, count));
            stack.count = count;
            Some(stack)
        })
        .collect()
}

fn encode_small_container_v3(slots: &[Option<RuntimeItemStack>]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"ILC3");
    let cnt = u8::try_from(slots.len()).unwrap_or(u8::MAX);
    out.push(cnt);
    for opt in slots.iter().take(usize::from(cnt)) {
        match opt {
            None => out.push(0),
            Some(st) => {
                out.push(1);
                out.extend_from_slice(&st.item.0.to_le_bytes());
                out.push(st.count);
                out.extend_from_slice(&st.damage.to_le_bytes());
                let clen = u32::try_from(st.components_nbt.len()).unwrap_or(0);
                out.extend_from_slice(&clen.to_le_bytes());
                out.extend_from_slice(&st.components_nbt[..clen as usize]);
            }
        }
    }
    out
}

fn decode_small_container_v3(payload: &[u8]) -> Option<(Vec<Option<RuntimeItemStack>>, u16)> {
    if !payload.starts_with(b"ILC3") || payload.len() < 5 {
        return None;
    }
    let cnt = usize::from(payload[4]);
    let mut off = 5_usize;
    let mut slots = Vec::with_capacity(cnt);
    for _ in 0..cnt {
        if off >= payload.len() {
            return None;
        }
        let present = payload[off];
        off += 1;
        if present == 0 {
            slots.push(None);
        } else {
            if off + 11 > payload.len() {
                return None;
            }
            let item = VanillaItemId(u32::from_le_bytes([
                payload[off],
                payload[off + 1],
                payload[off + 2],
                payload[off + 3],
            ]));
            let count = payload[off + 4];
            let damage = u16::from_le_bytes([payload[off + 5], payload[off + 6]]);
            let clen = u32::from_le_bytes([
                payload[off + 7],
                payload[off + 8],
                payload[off + 9],
                payload[off + 10],
            ]) as usize;
            off += 11;
            if off + clen > payload.len() {
                return None;
            }
            let components_nbt = payload[off..off + clen].to_vec();
            off += clen;
            slots.push(Some(RuntimeItemStack {
                item,
                count: count.max(1),
                damage,
                components_nbt,
            }));
        }
    }
    let mask = match &payload[off..] {
        [] => 0,
        [b'I', b'L', b'C', b'M', lo, hi] => u16::from_le_bytes([*lo, *hi]),
        _ => return None,
    };
    Some((slots, mask))
}

fn decode_legacy_ilc2_furnace(payload: &[u8]) -> RuntimeFurnaceState {
    let mut f = RuntimeFurnaceState::default();
    if payload.len() >= 11 && payload.starts_with(b"ILC2") && payload[4] == 1 {
        f.burn_time = u16::from_le_bytes([payload[5], payload[6]]);
        f.burn_duration = u16::from_le_bytes([payload[7], payload[8]]);
        f.cook_progress = u16::from_le_bytes([payload[9], payload[10]]);
    }
    f
}

fn decode_legacy_ilc2_chest(payload: &[u8]) -> Option<[Option<RuntimeItemStack>; 27]> {
    if !payload.starts_with(b"ILC2") || payload.len() < 6 || payload[4] != 0 {
        return None;
    }
    let mut slots: [Option<RuntimeItemStack>; 27] = std::array::from_fn(|_| None);
    let cnt = usize::from(payload[5]).min(27);
    let mut off = 6_usize;
    for dst in slots.iter_mut().take(cnt) {
        if off >= payload.len() {
            break;
        }
        if payload[off] == 0 {
            off += 1;
            continue;
        }
        if off + 6 > payload.len() {
            break;
        }
        let item = VanillaItemId(u32::from_le_bytes([
            payload[off + 1],
            payload[off + 2],
            payload[off + 3],
            payload[off + 4],
        ]));
        let count = payload[off + 5].max(1);
        off += 6;
        *dst = Some(RuntimeItemStack::new(item, count));
    }
    Some(slots)
}

fn dragon_fight_to_stored_v3(df: &EndDragonFight, arena_initialized: bool) -> StoredDragonFightV3 {
    StoredDragonFightV3 {
        dragon_killed: df.dragon_killed,
        previously_killed: df.previously_killed,
        exit_portal: df.exit_portal_location,
        gateways: df
            .gateways
            .iter()
            .filter_map(|&g| u8::try_from(g).ok())
            .collect(),
        remaining_gateways: df
            .remaining_gateway_indices
            .iter()
            .filter_map(|&g| u8::try_from(g).ok())
            .collect(),
        arena_initialized,
        crystals_alive: u32::try_from(df.crystals_alive).unwrap_or(u32::MAX),
        dragon: df.dragon.as_ref().map(|d| StoredDragonStateV3 {
            entity_id: d.entity_id,
            dragon_uuid: None,
            phase: u8::try_from(d.phase.id()).unwrap_or(0),
            phase_ticks: d.phase_ticks,
            sitting_damage_received: d.sitting_damage_received,
            flame_cycles: d.flame_cycles,
            death_ticks: d.death_ticks,
            xp_dropped: d.xp_dropped,
            nearest_crystal_id: d.nearest_crystal_id,
            target_player_id: d.target_player_id,
            target_pos: d.target_pos,
            patrol_node_index: u32::try_from(d.patrol_node_index).unwrap_or(0),
            fireball_cooldown: d.fireball_cooldown,
            flap_time: d.flap_time,
            rng_state: d.rng_state,
        }),
        respawn: df.respawn.as_ref().map(|r| StoredDragonRespawnV3 {
            stage: match r.stage {
                DragonRespawnStage::Start => 0,
                DragonRespawnStage::PreparingToSummonPillars => 1,
                DragonRespawnStage::SummoningPillars => 2,
                DragonRespawnStage::SummoningDragon => 3,
                DragonRespawnStage::End => 4,
            },
            stage_ticks: r.stage_ticks,
            pillar_index: u32::try_from(r.pillar_index).unwrap_or(0),
            crystal_ids: r.crystal_ids,
        }),
        boss_uuid: df.boss_event.uuid,
        boss_progress: df.boss_event.progress,
        boss_visible: df.boss_event.visible,
        ticks_since_crystal_scan: df.ticks_since_crystal_scan,
        ticks_since_dragon_seen: df.ticks_since_dragon_seen,
    }
}

fn restore_dragon_fight_v3(df: &mut EndDragonFight, stored: &StoredDragonFightV3) {
    df.dragon_killed = stored.dragon_killed;
    df.previously_killed = stored.previously_killed;
    df.exit_portal_location = stored.exit_portal;
    df.gateways = stored.gateways.iter().map(|&g| usize::from(g)).collect();
    if !stored.remaining_gateways.is_empty() || stored.arena_initialized {
        df.remaining_gateway_indices = stored
            .remaining_gateways
            .iter()
            .map(|&g| usize::from(g))
            .collect();
    }
    df.crystals_alive = stored.crystals_alive as usize;
    df.ticks_since_crystal_scan = stored.ticks_since_crystal_scan;
    df.ticks_since_dragon_seen = stored.ticks_since_dragon_seen;
    if stored.boss_uuid != [0; 16] {
        df.boss_event.uuid = stored.boss_uuid;
    }
    df.boss_event.progress = stored.boss_progress.clamp(0.0, 1.0);
    df.boss_event.visible = stored.boss_visible;
    df.dragon = stored.dragon.as_ref().map(|sd| {
        let mut d = EnderDragonState::new(sd.entity_id, sd.target_pos, sd.rng_state);
        d.phase = DragonPhase::from_id(i32::from(sd.phase)).unwrap_or(DragonPhase::HoldingPattern);
        d.phase_ticks = sd.phase_ticks;
        d.tick_count = sd.phase_ticks;
        d.sitting_damage_received = sd.sitting_damage_received;
        d.flame_cycles = sd.flame_cycles;
        d.death_ticks = sd.death_ticks;
        d.xp_dropped = sd.xp_dropped;
        d.nearest_crystal_id = sd.nearest_crystal_id;
        d.target_player_id = sd.target_player_id;
        d.target_pos = sd.target_pos;
        d.patrol_node_index = sd.patrol_node_index as usize;
        d.fireball_cooldown = sd.fireball_cooldown;
        d.flap_time = sd.flap_time;
        d.rng_state = sd.rng_state;
        d
    });
    df.respawn = stored.respawn.as_ref().map(|sr| {
        let mut r = DragonRespawnState::new(sr.crystal_ids);
        r.stage = match sr.stage {
            0 => DragonRespawnStage::Start,
            1 => DragonRespawnStage::PreparingToSummonPillars,
            2 => DragonRespawnStage::SummoningPillars,
            3 => DragonRespawnStage::SummoningDragon,
            _ => DragonRespawnStage::End,
        };
        r.stage_ticks = sr.stage_ticks;
        r.pillar_index = sr.pillar_index as usize;
        r
    });
}

fn projectile_kind_to_u8(kind: ProjectileKind) -> u8 {
    match kind {
        ProjectileKind::Arrow => 0,
        ProjectileKind::SpectralArrow => 1,
        ProjectileKind::Trident => 2,
        ProjectileKind::Snowball => 3,
        ProjectileKind::Egg => 4,
        ProjectileKind::EnderPearl => 5,
        ProjectileKind::Potion => 6,
        ProjectileKind::ExperienceBottle => 7,
        ProjectileKind::Fireball => 8,
        ProjectileKind::SmallFireball => 9,
        ProjectileKind::DragonFireball => 10,
        ProjectileKind::WitherSkull => 11,
        ProjectileKind::ShulkerBullet => 12,
        ProjectileKind::LlamaSpit => 13,
        ProjectileKind::WindCharge => 14,
        ProjectileKind::BreezeWindCharge => 15,
        ProjectileKind::FireworkRocket => 16,
    }
}

fn projectile_kind_from_u8(v: u8) -> ProjectileKind {
    match v {
        0 => ProjectileKind::Arrow,
        1 => ProjectileKind::SpectralArrow,
        2 => ProjectileKind::Trident,
        3 => ProjectileKind::Snowball,
        4 => ProjectileKind::Egg,
        5 => ProjectileKind::EnderPearl,
        6 => ProjectileKind::Potion,
        7 => ProjectileKind::ExperienceBottle,
        8 => ProjectileKind::Fireball,
        9 => ProjectileKind::SmallFireball,
        10 => ProjectileKind::DragonFireball,
        11 => ProjectileKind::WitherSkull,
        12 => ProjectileKind::ShulkerBullet,
        13 => ProjectileKind::LlamaSpit,
        14 => ProjectileKind::WindCharge,
        15 => ProjectileKind::BreezeWindCharge,
        _ => ProjectileKind::FireworkRocket,
    }
}

fn boat_wood_to_u8(wood: BoatWoodType) -> u8 {
    match wood {
        BoatWoodType::Acacia => 0,
        BoatWoodType::BambooRaft => 1,
        BoatWoodType::Birch => 2,
        BoatWoodType::Cherry => 3,
        BoatWoodType::DarkOak => 4,
        BoatWoodType::Jungle => 5,
        BoatWoodType::Mangrove => 6,
        BoatWoodType::Oak => 7,
        BoatWoodType::PaleOak => 8,
        BoatWoodType::Poplar => 9,
        BoatWoodType::Spruce => 10,
    }
}

fn boat_wood_from_u8(v: u8) -> BoatWoodType {
    match v {
        0 => BoatWoodType::Acacia,
        1 => BoatWoodType::BambooRaft,
        2 => BoatWoodType::Birch,
        3 => BoatWoodType::Cherry,
        4 => BoatWoodType::DarkOak,
        5 => BoatWoodType::Jungle,
        6 => BoatWoodType::Mangrove,
        7 => BoatWoodType::Oak,
        8 => BoatWoodType::PaleOak,
        9 => BoatWoodType::Poplar,
        _ => BoatWoodType::Spruce,
    }
}

fn minecart_kind_to_u8(kind: MinecartKind) -> u8 {
    match kind {
        MinecartKind::Rideable => 0,
        MinecartKind::Chest => 1,
        MinecartKind::Furnace => 2,
        MinecartKind::Tnt => 3,
        MinecartKind::Hopper => 4,
        MinecartKind::Spawner => 5,
        MinecartKind::CommandBlock => 6,
    }
}

fn minecart_kind_from_u8(v: u8) -> MinecartKind {
    match v {
        0 => MinecartKind::Rideable,
        1 => MinecartKind::Chest,
        2 => MinecartKind::Furnace,
        3 => MinecartKind::Tnt,
        4 => MinecartKind::Hopper,
        5 => MinecartKind::Spawner,
        _ => MinecartKind::CommandBlock,
    }
}

fn static_potion_name(name: &str) -> Option<&'static str> {
    combat_effects::PotionId::from_name(name)
        .and_then(|pid| combat_effects::POTIONS.get(usize::from(pid.0)))
        .map(|m| m.name)
}

fn static_decoration_name(name: &str) -> Option<&'static str> {
    match name {
        "jungle_temple" => Some("jungle_temple"),
        "swamp_hut" => Some("swamp_hut"),
        "village_desert" => Some("village_desert"),
        "village_plains" => Some("village_plains"),
        "village_savanna" => Some("village_savanna"),
        "village_snowy" => Some("village_snowy"),
        "village_taiga" => Some("village_taiga"),
        "trial_chambers" => Some("trial_chambers"),
        "monument" => Some("monument"),
        "mansion" => Some("mansion"),
        _ => None,
    }
}

#[inline(never)]
fn decode_region_checkpoint_v3_boxed(
    bytes: &[u8],
) -> Result<Box<RegionCheckpointV3>, WorldRuntimeError> {
    decode_region_checkpoint_v3_or_upgrade(
        bytes,
        |legacy| legacy_to_vanilla_block(legacy).0,
        |legacy| legacy_to_vanilla_item(LegacyItemId(legacy)).0,
    )
    .map(Box::new)
    .map_err(|e| WorldRuntimeError::Storage(format!("{e:?}")))
}

fn decode_item_stack_trailer(payload: &[u8]) -> Option<(u16, Vec<u8>)> {
    if payload.len() < 16 || !matches!(payload[0], 4 | 5) || &payload[6..10] != b"ILST" {
        return None;
    }
    let damage = u16::from_le_bytes([payload[10], payload[11]]);
    let clen = u32::from_le_bytes([payload[12], payload[13], payload[14], payload[15]]) as usize;
    let end = 16_usize.checked_add(clen)?;
    if payload.len() < end {
        return None;
    }
    Some((damage, payload[16..end].to_vec()))
}

fn serialize_entity_kind_payload_with_stack(
    ent: &EntityInstance,
    dropped_stack: Option<&RuntimeItemStack>,
) -> Vec<u8> {
    let mut out = serialize_entity_kind_payload(ent);
    if matches!(ent.kind, EntityKindState::Item(_))
        && let Some(st) = dropped_stack
        && (st.damage > 0 || !st.components_nbt.is_empty())
    {
        out.extend_from_slice(b"ILST");
        out.extend_from_slice(&st.damage.to_le_bytes());
        let clen = u32::try_from(st.components_nbt.len()).unwrap_or(u32::MAX);
        out.extend_from_slice(&clen.to_le_bytes());
        out.extend_from_slice(&st.components_nbt[..clen as usize]);
    }
    out
}

/// Full inventories use the same item record as a real menu close. The
/// record exists only in the snapshot and never consumes a live entity ID.
fn snapshot_menu_drop(
    dim: &mut StoredDimensionData,
    player: &RuntimePlayer,
    stack: &RuntimeItemStack,
) -> Result<(), WorldRuntimeError> {
    use ironleaf_sim::entities::{MAX_NON_PLAYER_ENTITIES_PER_SHARD, MAX_PENDING_LOOT_PER_SHARD};
    if dim.entities.len() >= MAX_NON_PLAYER_ENTITIES_PER_SHARD + MAX_PENDING_LOOT_PER_SHARD {
        return Err(WorldError::Capacity.into());
    }
    let ordinal = u32::try_from(dim.entities.len()).map_err(|_| WorldError::Capacity)?;
    let mut uuid = player.uuid;
    // Distinct from the owner, deterministic across repeated snapshots.
    uuid[0] ^= 0x80;
    uuid[12..].copy_from_slice(&ordinal.to_be_bytes());
    while dim.entities.iter().any(|e| e.uuid == uuid) {
        let suffix = u32::from_be_bytes([uuid[12], uuid[13], uuid[14], uuid[15]]);
        uuid[12..].copy_from_slice(&suffix.wrapping_add(1).to_be_bytes());
    }
    // No live entity ever had this item as a target. Zero keeps it out of
    // the restore map, even when the next positive ID belonged to a player.
    let mut entity = EntityInstance::new(
        0,
        uuid,
        EntityTypeId::ITEM,
        player.dimension,
        player.position,
    );
    entity.kind = EntityKindState::Item(ironleaf_sim::entities::ItemEntityState {
        item: stack.item,
        count: stack.count,
        pickup_delay: 10,
    });
    dim.entities.push(entity_instance_to_stored_v3_with_stack(
        &entity,
        Some(stack),
    ));
    Ok(())
}

fn entity_instance_to_stored_v3_with_stack(
    ent: &EntityInstance,
    dropped_stack: Option<&RuntimeItemStack>,
) -> StoredEntityRecord {
    let instance = Some(StoredEntityInstanceV3 {
        entity_id: ent.id,
        head_yaw: ent.head_yaw,
        max_health: ent.max_health,
        on_ground: ent.on_ground,
        horizontal_collision: ent.horizontal_collision,
        vertical_collision: ent.vertical_collision,
        in_water: ent.in_water,
        in_lava: ent.in_lava,
        air_ticks: ent.air_ticks,
        fire_ticks: ent.fire_ticks,
        frozen_ticks: ent.frozen_ticks,
        invulnerable_ticks: ent.invulnerable_ticks,
        fall_distance: ent.fall_distance,
        age_ticks: ent.age_ticks,
        no_gravity: ent.no_gravity,
        silent: ent.silent,
        riding_entity_id: ent.riding_entity_id,
        passenger_ids: ent.passenger_ids.clone(),
        pose: ent.pose as u8,
        custom_name: ent.custom_name.clone(),
    });
    let to_slot = |opt: Option<(VanillaItemId, u8)>| {
        opt.map(|(it, c)| StoredItemSlotV3 {
            item: it.0,
            count: c,
        })
    };
    let kind = match &ent.kind {
        EntityKindState::Player {
            crouching,
            sprinting,
            fall_flying,
            held_item,
            wearing_gold_armor,
        } => StoredEntityKindV3::Player {
            crouching: *crouching,
            sprinting: *sprinting,
            fall_flying: *fall_flying,
            held_item: held_item.map(|i| i.0),
            wearing_gold_armor: *wearing_gold_armor,
        },
        EntityKindState::Mob(b) => {
            let villager = b.villager.as_ref().map(|v| {
                Box::new(StoredVillagerV3 {
                    profession: v.profession as u8,
                    biome_type: v.biome_type as u8,
                    level: v.level,
                    xp: v.xp,
                    offers: v
                        .offers
                        .iter()
                        .map(|o| StoredVillagerOfferV3 {
                            trade_index: o.trade_index,
                            base_cost_a_item: o.base_cost_a_item.0,
                            base_cost_a_count: o.base_cost_a_count,
                            cost_b_item: o.cost_b_item.map(|i| i.0),
                            cost_b_count: o.cost_b_count,
                            result_item: o.result_item.0,
                            result_count: o.result_count,
                            uses: o.uses,
                            max_uses: o.max_uses,
                            xp: o.xp,
                            special_price_diff: o.special_price_diff,
                            price_multiplier: o.price_multiplier,
                            demand: o.demand,
                            enchantment_id: o.enchantment_id,
                            enchantment_level: o.enchantment_level,
                            potion_id: o.potion_id.map(str::to_owned),
                            exploration_decoration: o.exploration_decoration.map(str::to_owned),
                        })
                        .collect(),
                    workstation_pos: v.workstation_pos,
                    bed_pos: v.bed_pos,
                    restocks_today: v.restocks_today,
                    last_restock_day: v.last_restock_day,
                    last_gossip_tick: v.last_gossip_tick,
                    last_golem_detect_tick: v.last_golem_detect_tick,
                    unhappy_counter: v.unhappy_counter,
                    gossips: v
                        .gossips
                        .iter()
                        .map(|g| StoredVillagerGossipV3 {
                            target_uuid: g.target_uuid,
                            kind: match g.kind {
                                GossipKind::MajorNegative => 0,
                                GossipKind::MinorNegative => 1,
                                GossipKind::MinorPositive => 2,
                                GossipKind::MajorPositive => 3,
                                GossipKind::Trading => 4,
                            },
                            value: g.value,
                        })
                        .collect(),
                    is_sleeping: v.is_sleeping,
                    is_wandering_trader: v.is_wandering_trader,
                    despawn_delay: v.despawn_delay,
                })
            });
            StoredEntityKindV3::Mob(Box::new(StoredMobBrainV3 {
                is_baby: b.is_baby,
                age_ticks: b.age_ticks,
                target_entity_id: b.target_entity_id,
                anger_ticks: b.anger_ticks,
                anger_target_uuid: b.anger_target_uuid,
                attack_cooldown: b.attack_cooldown,
                ranged_cooldown: b.ranged_cooldown,
                panic_ticks: b.panic_ticks,
                wander_timer: b.wander_timer,
                wander_dir: b.wander_dir,
                home_pos: b.home_pos,
                tamed_owner: b.tamed_owner,
                sitting: b.sitting,
                collar_color: b.collar_color,
                wool_color: b.wool_color,
                sheared: b.sheared,
                grass_eat_timer: b.grass_eat_timer,
                egg_lay_timer: b.egg_lay_timer,
                creeper_swell: b.creeper_swell,
                creeper_max_swell: b.creeper_max_swell,
                creeper_powered: b.creeper_powered,
                creeper_ignited: b.creeper_ignited,
                slime_size: b.slime_size,
                jump_delay: b.jump_delay,
                bee_has_nectar: b.bee_has_nectar,
                bee_stung: b.bee_stung,
                bee_hive_pos: b.bee_hive_pos,
                puff_state: b.puff_state,
                guardian_beam_ticks: b.guardian_beam_ticks,
                piglin_barter_ticks: b.piglin_barter_ticks,
                piglin_admiring_item: b.piglin_admiring_item.map(|i| i.0),
                hoglin_conversion_ticks: b.hoglin_conversion_ticks,
                warden_anger: b.warden_anger,
                creaking_active: b.creaking_active,
                shulker_peek: b.shulker_peek,
                shulker_attach_face: b.shulker_attach_face,
                player_created: b.player_created,
                persistent: b.persistent,
                villager,
            }))
        }
        EntityKindState::Mount(m) => StoredEntityKindV3::Mount(Box::new(StoredMountV3 {
            tamed: m.tamed,
            owner_uuid: m.owner_uuid,
            saddled: m.saddled,
            has_chest: m.has_chest,
            temper: m.temper,
            max_temper: m.max_temper,
            variant: m.variant,
            jump_strength: m.jump_strength,
            speed_bonus: m.speed_bonus,
            jump_charge: m.jump_charge,
            is_rearing: m.is_rearing,
            dash_cooldown: m.dash_cooldown,
            is_sitting: m.is_sitting,
            armor_item: m.armor_item.map(|i| i.0),
            chest_slots: std::array::from_fn(|i| to_slot(m.chest_slots[i])),
            wander_timer: m.wander_timer,
            wander_dir: m.wander_dir,
        })),
        EntityKindState::Boat(b) => StoredEntityKindV3::Boat(StoredBoatV3 {
            wood: boat_wood_to_u8(b.wood),
            has_chest: b.has_chest,
            paddle_left: b.paddle_left,
            paddle_right: b.paddle_right,
            delta_rotation: b.delta_rotation,
            bubble_time: b.bubble_time,
            hurt_time: b.hurt_time,
            hurt_dir: b.hurt_dir,
            damage: b.damage,
            chest_slots: b
                .chest_slots
                .as_ref()
                .map(|cs| Box::new(std::array::from_fn(|i| to_slot(cs[i])))),
        }),
        EntityKindState::Minecart(m) => StoredEntityKindV3::Minecart(StoredMinecartV3 {
            kind: minecart_kind_to_u8(m.kind),
            custom_block: m.custom_block.map(|b| b.0),
            custom_offset: m.custom_offset,
            tnt_fuse: m.tnt_fuse,
            fuel_ticks: m.fuel_ticks,
            chest_slots: m
                .chest_slots
                .as_ref()
                .map(|cs| Box::new(std::array::from_fn(|i| to_slot(cs[i])))),
        }),
        EntityKindState::Projectile(p) => StoredEntityKindV3::Projectile(StoredProjectileV3 {
            kind: projectile_kind_to_u8(p.kind),
            owner_id: p.owner_id,
            target_id: p.target_id,
            base_damage: p.base_damage,
            pierce_level: p.pierce_level,
            loyalty: p.loyalty,
            in_ground: p.in_ground,
            pickup_allowed: p.pickup_allowed,
            crit: p.crit,
            potion_effect_id: p.potion_effect_id,
            effect_duration_ticks: p.effect_duration_ticks,
            effect_amplifier: p.effect_amplifier,
            explosion_power: p.explosion_power,
            shake_ticks: p.shake_ticks,
        }),
        EntityKindState::Item(it) => StoredEntityKindV3::Item {
            item: it.item.0,
            count: it.count,
            pickup_delay: it.pickup_delay,
        },
        EntityKindState::XpOrb(x) => StoredEntityKindV3::XpOrb { value: x.value },
        EntityKindState::FallingBlock(fb) => StoredEntityKindV3::FallingBlock {
            block_state: fb.block_state.0,
            start_pos: fb.start_pos,
            hurt_entities: fb.hurt_entities,
            fall_damage_per_distance: fb.fall_damage_per_distance,
            max_fall_damage: fb.max_fall_damage,
        },
        EntityKindState::PrimedTnt(t) => StoredEntityKindV3::PrimedTnt {
            fuse: t.fuse,
            owner_id: t.owner_id,
            block_state: t.block_state.0,
        },
        EntityKindState::EndCrystal(c) => StoredEntityKindV3::EndCrystal {
            beam_target: c.beam_target,
            show_bottom: c.show_bottom,
        },
        EntityKindState::ArmorStand(a) => StoredEntityKindV3::ArmorStand {
            small: a.small,
            show_arms: a.show_arms,
            no_base_plate: a.no_base_plate,
            marker: a.marker,
            poses: a.poses,
        },
        EntityKindState::ItemFrame(fr) => StoredEntityKindV3::ItemFrame {
            facing: fr.facing,
            item: fr.item.map(|i| i.0),
            count: fr.count,
            rotation: fr.rotation,
            glowing: fr.glowing,
        },
        EntityKindState::AreaEffectCloud(ac) => StoredEntityKindV3::AreaEffectCloud {
            radius: ac.radius,
            duration: ac.duration,
            wait_time: ac.wait_time,
            effect_id: ac.effect_id,
            amplifier: ac.amplifier,
        },
        EntityKindState::LightningBolt(lb) => StoredEntityKindV3::LightningBolt {
            life_ticks: lb.life_ticks,
            flashes: lb.flashes,
            visual_only: lb.visual_only,
        },
        EntityKindState::FishingBobber(fb) => StoredEntityKindV3::FishingBobber {
            owner_id: fb.owner_id,
            hooked_entity: fb.hooked_entity,
            biting: fb.biting,
        },
        EntityKindState::GenericMisc => StoredEntityKindV3::GenericMisc,
    };
    StoredEntityRecord {
        type_id: ent.type_id.0,
        uuid: ent.uuid,
        position: ent.pos,
        velocity: ent.vel,
        rotation: [ent.yaw, ent.pitch],
        health: ent.health,
        payload: serialize_entity_kind_payload_with_stack(ent, dropped_stack),
        instance,
        kind: Some(kind),
    }
}

/// Runtime IDs are local to a dimension. Missing or ambiguous IDs must never
/// attach a saved link to an unrelated entity that reused the same number.
#[derive(Default)]
struct RestoredEntityIds(BTreeMap<i32, Option<i32>>);

impl RestoredEntityIds {
    fn record(&mut self, saved: i32, live: i32) {
        if saved > 0 {
            self.0
                .entry(saved)
                .and_modify(|id| *id = None)
                .or_insert(Some(live));
        }
    }

    fn resolve(&self, saved: i32) -> Option<i32> {
        self.0.get(&saved).copied().flatten()
    }

    fn remap_fight(&self, fight: &mut EndDragonFight) {
        if let Some(dragon) = &mut fight.dragon {
            dragon.entity_id = self.resolve(dragon.entity_id).unwrap_or(0);
            dragon.nearest_crystal_id = dragon.nearest_crystal_id.and_then(|id| self.resolve(id));
            // Player records carry UUIDs but no previous runtime IDs.
            dragon.target_player_id = None;
        }
        if let Some(respawn) = &mut fight.respawn {
            // Zero is never allocated. A missing crystal aborts the ritual on its next tick.
            respawn.crystal_ids = respawn.crystal_ids.map(|id| self.resolve(id).unwrap_or(0));
        }
    }
}

fn hydrate_saved_entity(
    inst: &mut EntityInstance,
    ent: &StoredEntityRecord,
    ids: &RestoredEntityIds,
) {
    inst.uuid = ent.uuid;
    inst.vel = ent.velocity;
    inst.yaw = ent.rotation[0];
    inst.pitch = ent.rotation[1];
    inst.health = ent.health;
    inst.data.set_health(ent.health);
    restore_entity_from_stored_v3(inst, ent, ids);
    inst.sync_spawn_metadata();
}

#[inline(never)]
fn restore_entity_from_stored_v3(
    ent: &mut EntityInstance,
    rec: &StoredEntityRecord,
    ids: &RestoredEntityIds,
) {
    let resolve = |saved| ids.resolve(saved).filter(|&live| live != ent.id);
    if let Some(ref si) = rec.instance {
        ent.head_yaw = si.head_yaw;
        ent.max_health = si.max_health;
        ent.on_ground = si.on_ground;
        ent.horizontal_collision = si.horizontal_collision;
        ent.vertical_collision = si.vertical_collision;
        ent.in_water = si.in_water;
        ent.in_lava = si.in_lava;
        ent.air_ticks = si.air_ticks;
        ent.fire_ticks = si.fire_ticks;
        ent.frozen_ticks = si.frozen_ticks;
        ent.invulnerable_ticks = si.invulnerable_ticks;
        ent.fall_distance = si.fall_distance;
        ent.age_ticks = si.age_ticks;
        ent.no_gravity = si.no_gravity;
        ent.silent = si.silent;
        ent.riding_entity_id = si.riding_entity_id.and_then(resolve);
        ent.passenger_ids = si
            .passenger_ids
            .iter()
            .copied()
            .filter_map(resolve)
            .collect();
        let pose = EntityPose::from_raw(si.pose).unwrap_or(EntityPose::Standing);
        ent.pose = pose;
        ent.data.set_pose(pose);
        ent.custom_name = si.custom_name.clone();
        if let Some(ref name) = si.custom_name {
            ent.data.set_custom_name(Some(name.clone()), true);
        }
    }
    let Some(ref sk) = rec.kind else {
        restore_entity_kind_payload(ent, &rec.payload);
        return;
    };
    let from_slot = |opt: Option<StoredItemSlotV3>| opt.map(|s| (VanillaItemId(s.item), s.count));
    match sk {
        StoredEntityKindV3::Player {
            crouching,
            sprinting,
            fall_flying,
            held_item,
            wearing_gold_armor,
        } => {
            ent.kind = EntityKindState::Player {
                crouching: *crouching,
                sprinting: *sprinting,
                fall_flying: *fall_flying,
                held_item: held_item.map(VanillaItemId),
                wearing_gold_armor: *wearing_gold_armor,
            };
        }
        StoredEntityKindV3::Mob(sb) => {
            let villager = sb.villager.as_ref().map(|sv| {
                let mut v = VillagerState::new(
                    VillagerBiomeType::from_raw(sv.biome_type).unwrap_or_default(),
                    VillagerProfession::from_raw(sv.profession).unwrap_or_default(),
                );
                v.level = sv.level.max(1);
                v.xp = sv.xp;
                v.offers = sv
                    .offers
                    .iter()
                    .map(|o| VillagerOffer {
                        trade_index: o.trade_index,
                        base_cost_a_item: VanillaItemId(o.base_cost_a_item),
                        base_cost_a_count: o.base_cost_a_count,
                        cost_b_item: o.cost_b_item.map(VanillaItemId),
                        cost_b_count: o.cost_b_count,
                        result_item: VanillaItemId(o.result_item),
                        result_count: o.result_count,
                        uses: o.uses,
                        max_uses: o.max_uses,
                        xp: o.xp,
                        special_price_diff: o.special_price_diff,
                        price_multiplier: o.price_multiplier,
                        demand: o.demand,
                        enchantment_id: o.enchantment_id,
                        enchantment_level: o.enchantment_level,
                        potion_id: o.potion_id.as_deref().and_then(static_potion_name),
                        exploration_decoration: o
                            .exploration_decoration
                            .as_deref()
                            .and_then(static_decoration_name),
                    })
                    .collect();
                v.workstation_pos = sv.workstation_pos;
                v.bed_pos = sv.bed_pos;
                v.restocks_today = sv.restocks_today;
                v.last_restock_day = sv.last_restock_day;
                v.last_gossip_tick = sv.last_gossip_tick;
                v.last_golem_detect_tick = sv.last_golem_detect_tick;
                v.unhappy_counter = sv.unhappy_counter;
                v.gossips = sv
                    .gossips
                    .iter()
                    .map(|g| GossipRecord {
                        target_uuid: g.target_uuid,
                        kind: match g.kind {
                            0 => GossipKind::MajorNegative,
                            1 => GossipKind::MinorNegative,
                            2 => GossipKind::MinorPositive,
                            3 => GossipKind::MajorPositive,
                            _ => GossipKind::Trading,
                        },
                        value: g.value,
                    })
                    .collect();
                v.is_sleeping = sv.is_sleeping;
                v.is_wandering_trader = sv.is_wandering_trader;
                v.despawn_delay = sv.despawn_delay;
                Box::new(v)
            });
            let brain = MobBrainState {
                is_baby: sb.is_baby,
                age_ticks: sb.age_ticks,
                target_entity_id: sb.target_entity_id.and_then(resolve),
                anger_ticks: sb.anger_ticks,
                anger_target_uuid: sb.anger_target_uuid,
                attack_cooldown: sb.attack_cooldown,
                ranged_cooldown: sb.ranged_cooldown,
                panic_ticks: sb.panic_ticks,
                wander_timer: sb.wander_timer,
                wander_dir: sb.wander_dir,
                cached_path: Vec::new(),
                path_index: 0,
                path_recalc_cooldown: 0,
                home_pos: sb.home_pos,
                tamed_owner: sb.tamed_owner,
                sitting: sb.sitting,
                collar_color: sb.collar_color,
                wool_color: sb.wool_color,
                sheared: sb.sheared,
                grass_eat_timer: sb.grass_eat_timer,
                egg_lay_timer: sb.egg_lay_timer,
                creeper_swell: sb.creeper_swell,
                creeper_max_swell: sb.creeper_max_swell,
                creeper_powered: sb.creeper_powered,
                creeper_ignited: sb.creeper_ignited,
                slime_size: sb.slime_size,
                jump_delay: sb.jump_delay,
                bee_has_nectar: sb.bee_has_nectar,
                bee_stung: sb.bee_stung,
                bee_hive_pos: sb.bee_hive_pos,
                puff_state: sb.puff_state,
                guardian_beam_ticks: sb.guardian_beam_ticks,
                piglin_barter_ticks: sb.piglin_barter_ticks,
                piglin_admiring_item: sb.piglin_admiring_item.map(VanillaItemId),
                hoglin_conversion_ticks: sb.hoglin_conversion_ticks,
                warden_anger: sb.warden_anger,
                creaking_active: sb.creaking_active,
                shulker_peek: sb.shulker_peek,
                shulker_attach_face: sb.shulker_attach_face,
                player_created: sb.player_created,
                persistent: sb.persistent,
                villager,
            };
            ent.kind = EntityKindState::Mob(Box::new(brain));
        }
        StoredEntityKindV3::Mount(sm) => {
            ent.kind = EntityKindState::Mount(Box::new(MountState {
                tamed: sm.tamed,
                owner_uuid: sm.owner_uuid,
                saddled: sm.saddled,
                has_chest: sm.has_chest,
                temper: sm.temper,
                max_temper: sm.max_temper,
                variant: sm.variant,
                jump_strength: sm.jump_strength,
                speed_bonus: sm.speed_bonus,
                jump_charge: sm.jump_charge,
                is_rearing: sm.is_rearing,
                dash_cooldown: sm.dash_cooldown,
                is_sitting: sm.is_sitting,
                armor_item: sm.armor_item.map(VanillaItemId),
                chest_slots: std::array::from_fn(|i| from_slot(sm.chest_slots[i])),
                wander_timer: sm.wander_timer,
                wander_dir: sm.wander_dir,
            }));
        }
        StoredEntityKindV3::Boat(sb) => {
            ent.kind = EntityKindState::Boat(BoatState {
                wood: boat_wood_from_u8(sb.wood),
                has_chest: sb.has_chest,
                paddle_left: sb.paddle_left,
                paddle_right: sb.paddle_right,
                delta_rotation: sb.delta_rotation,
                bubble_time: sb.bubble_time,
                hurt_time: sb.hurt_time,
                hurt_dir: sb.hurt_dir,
                damage: sb.damage,
                chest_slots: sb
                    .chest_slots
                    .as_ref()
                    .map(|cs| Box::new(std::array::from_fn(|i| from_slot(cs[i])))),
            });
        }
        StoredEntityKindV3::Minecart(sm) => {
            ent.kind = EntityKindState::Minecart(MinecartState {
                kind: minecart_kind_from_u8(sm.kind),
                custom_block: sm.custom_block.map(VanillaBlockState),
                custom_offset: sm.custom_offset,
                tnt_fuse: sm.tnt_fuse,
                fuel_ticks: sm.fuel_ticks,
                chest_slots: sm
                    .chest_slots
                    .as_ref()
                    .map(|cs| Box::new(std::array::from_fn(|i| from_slot(cs[i])))),
            });
        }
        StoredEntityKindV3::Projectile(sp) => {
            ent.kind = EntityKindState::Projectile(ProjectileState {
                extra_effects: restore_extra_effects(&rec.payload),
                kind: projectile_kind_from_u8(sp.kind),
                owner_id: sp.owner_id.and_then(resolve),
                target_id: sp.target_id.and_then(resolve),
                base_damage: sp.base_damage,
                pierce_level: sp.pierce_level,
                loyalty: sp.loyalty,
                impaling: 0,
                channeling: false,
                in_ground: sp.in_ground,
                pickup_allowed: sp.pickup_allowed,
                crit: sp.crit,
                potion_effect_id: sp.potion_effect_id,
                effect_duration_ticks: sp.effect_duration_ticks,
                effect_amplifier: sp.effect_amplifier,
                explosion_power: sp.explosion_power,
                shake_ticks: sp.shake_ticks,
            });
        }
        StoredEntityKindV3::Item {
            item,
            count,
            pickup_delay,
        } => {
            let item_id = VanillaItemId(*item);
            ent.kind = EntityKindState::Item(ironleaf_sim::entities::ItemEntityState {
                item: item_id,
                count: *count,
                pickup_delay: *pickup_delay,
            });
            ent.data.set(
                data_idx::ITEM_STACK,
                EntityDataValue::ItemStack {
                    item: Some(item_id),
                    count: *count,
                },
            );
        }
        StoredEntityKindV3::XpOrb { value } => {
            ent.kind = EntityKindState::XpOrb(ironleaf_sim::entities::XpOrbState { value: *value });
        }
        StoredEntityKindV3::FallingBlock {
            block_state,
            start_pos,
            hurt_entities,
            fall_damage_per_distance,
            max_fall_damage,
        } => {
            ent.kind = EntityKindState::FallingBlock(ironleaf_sim::entities::FallingBlockState {
                block_state: VanillaBlockState(*block_state),
                start_pos: *start_pos,
                hurt_entities: *hurt_entities,
                fall_damage_per_distance: *fall_damage_per_distance,
                max_fall_damage: *max_fall_damage,
            });
        }
        StoredEntityKindV3::PrimedTnt {
            fuse,
            owner_id,
            block_state,
        } => {
            ent.kind = EntityKindState::PrimedTnt(ironleaf_sim::entities::PrimedTntState {
                fuse: *fuse,
                owner_id: owner_id.and_then(resolve),
                block_state: VanillaBlockState(*block_state),
            });
        }
        StoredEntityKindV3::EndCrystal {
            beam_target,
            show_bottom,
        } => {
            ent.kind = EntityKindState::EndCrystal(ironleaf_sim::entities::EndCrystalState {
                beam_target: *beam_target,
                show_bottom: *show_bottom,
            });
        }
        StoredEntityKindV3::ArmorStand {
            small,
            show_arms,
            no_base_plate,
            marker,
            poses,
        } => {
            ent.kind =
                EntityKindState::ArmorStand(Box::new(ironleaf_sim::entities::ArmorStandState {
                    small: *small,
                    show_arms: *show_arms,
                    no_base_plate: *no_base_plate,
                    marker: *marker,
                    poses: *poses,
                }));
        }
        StoredEntityKindV3::ItemFrame {
            facing,
            item,
            count,
            rotation,
            glowing,
        } => {
            ent.kind = EntityKindState::ItemFrame(ironleaf_sim::entities::ItemFrameState {
                facing: *facing,
                item: item.map(VanillaItemId),
                count: *count,
                rotation: *rotation,
                glowing: *glowing,
            });
        }
        StoredEntityKindV3::AreaEffectCloud {
            radius,
            duration,
            wait_time,
            effect_id,
            amplifier,
        } => {
            ent.kind =
                EntityKindState::AreaEffectCloud(ironleaf_sim::entities::AreaEffectCloudState {
                    extra_effects: restore_extra_effects(&rec.payload),
                    radius: *radius,
                    duration: *duration,
                    wait_time: *wait_time,
                    effect_id: *effect_id,
                    amplifier: *amplifier,
                });
        }
        StoredEntityKindV3::LightningBolt {
            life_ticks,
            flashes,
            visual_only,
        } => {
            ent.kind = EntityKindState::LightningBolt(ironleaf_sim::entities::LightningBoltState {
                life_ticks: *life_ticks,
                flashes: *flashes,
                visual_only: *visual_only,
            });
        }
        StoredEntityKindV3::FishingBobber {
            owner_id,
            hooked_entity,
            biting,
        } => {
            ent.kind = EntityKindState::FishingBobber(ironleaf_sim::entities::FishingBobberState {
                owner_id: resolve(*owner_id).unwrap_or(0),
                hooked_entity: hooked_entity.and_then(resolve),
                biting: *biting,
            });
        }
        StoredEntityKindV3::GenericMisc => {
            ent.kind = EntityKindState::GenericMisc;
        }
    }
}

pub const fn eye_height_for_pose(pose: EntityPose) -> f32 {
    match pose {
        EntityPose::Standing => 1.62,
        EntityPose::Crouching => 1.27,
        EntityPose::Swimming | EntityPose::FallFlying | EntityPose::SpinAttack => 0.4,
        EntityPose::Sleeping => 0.2,
        _ => 1.62,
    }
}

pub const fn collision_height_for_pose(pose: EntityPose) -> f64 {
    match pose {
        EntityPose::Standing => 1.8,
        EntityPose::Crouching => 1.5,
        EntityPose::Swimming | EntityPose::FallFlying | EntityPose::SpinAttack => 0.6,
        EntityPose::Sleeping => 0.2,
        _ => 1.8,
    }
}

const fn resolve_player_pose(
    sleeping: bool,
    fall_flying: bool,
    crouching: bool,
    swimming: bool,
) -> EntityPose {
    if sleeping {
        EntityPose::Sleeping
    } else if fall_flying {
        EntityPose::FallFlying
    } else if swimming {
        EntityPose::Swimming
    } else if crouching {
        EntityPose::Crouching
    } else {
        EntityPose::Standing
    }
}

fn wrap_degrees_f32(deg: f32) -> f32 {
    let mut wrapped = deg % 360.0;
    if wrapped >= 180.0 {
        wrapped -= 360.0;
    }
    if wrapped < -180.0 {
        wrapped += 360.0;
    }
    wrapped
}

fn player_has_leather_armor(p: &RuntimePlayer) -> bool {
    (36..=39).any(|slot| {
        p.slots[slot]
            .as_ref()
            .and_then(|s| items::item_name(s.item))
            .is_some_and(|n| {
                matches!(
                    n,
                    "leather_helmet" | "leather_chestplate" | "leather_leggings" | "leather_boots"
                )
            })
    })
}

#[inline]
fn event_position([x, y, z]: [f64; 3]) -> BlockPos {
    BlockPos {
        x: x.floor() as i32,
        y: y.floor() as i32,
        z: z.floor() as i32,
    }
}

fn distance_sq_to_block(pos: [f64; 3], bp: BlockPos) -> f64 {
    let dx = pos[0] - (f64::from(bp.x) + 0.5);
    let dy = pos[1] - (f64::from(bp.y) + 0.5);
    let dz = pos[2] - (f64::from(bp.z) + 0.5);
    dx * dx + dy * dy + dz * dz
}

#[inline]
fn distance_sq_points(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

fn block_matches_container_kind(bname: &str, kind: &RuntimeContainerKind) -> bool {
    match kind {
        RuntimeContainerKind::CraftingTable => bname == "crafting_table",
        RuntimeContainerKind::Chest | RuntimeContainerKind::DoubleChest { .. } => {
            matches!(bname, "chest" | "trapped_chest")
        }
        RuntimeContainerKind::Barrel => bname == "barrel",
        RuntimeContainerKind::ShulkerBox => {
            bname == "shulker_box" || bname.ends_with("_shulker_box")
        }
        RuntimeContainerKind::EnderChest => bname == "ender_chest",
        RuntimeContainerKind::Furnace => bname == "furnace",
        RuntimeContainerKind::BlastFurnace => bname == "blast_furnace",
        RuntimeContainerKind::Smoker => bname == "smoker",
        RuntimeContainerKind::BrewingStand => bname == "brewing_stand",
        RuntimeContainerKind::Beacon => bname == "beacon",
        RuntimeContainerKind::EnchantingTable => bname == "enchanting_table",
        RuntimeContainerKind::Anvil => matches!(bname, "anvil" | "chipped_anvil" | "damaged_anvil"),
        RuntimeContainerKind::Stonecutter => bname == "stonecutter",
        RuntimeContainerKind::SmithingTable => bname == "smithing_table",
        RuntimeContainerKind::Grindstone => bname == "grindstone",
        RuntimeContainerKind::Hopper => bname == "hopper",
        RuntimeContainerKind::Dispenser => bname == "dispenser",
        RuntimeContainerKind::Dropper => bname == "dropper",
        RuntimeContainerKind::StorageCart { .. }
        | RuntimeContainerKind::Inventory
        | RuntimeContainerKind::Merchant { .. } => true,
    }
}

pub fn parse_block_spec(spec: &str) -> Option<VanillaBlockState> {
    let trimmed = spec.trim();
    let (name_part, props_part) = if let Some(idx) = trimmed.find('[') {
        let rest = trimmed.get(idx + 1..)?.strip_suffix(']')?;
        (&trimmed[..idx], Some(rest))
    } else {
        (trimmed, None)
    };
    let bare = name_part.strip_prefix("minecraft:").unwrap_or(name_part);
    let bid = block_from_name(bare)?;
    if let Some(props_str) = props_part {
        let mut pairs = Vec::new();
        for kv in props_str.split(',').filter(|s| !s.trim().is_empty()) {
            let (k, v) = kv.split_once('=')?;
            pairs.push((k.trim(), v.trim()));
        }
        pack_properties(bid, &pairs)
    } else {
        default_state(bid)
    }
}

fn is_valid_beacon_primary(levels: u8, effect: EffectId) -> bool {
    match levels {
        1 => effect == EffectId::SPEED || effect == EffectId::HASTE,
        2 => {
            effect == EffectId::SPEED
                || effect == EffectId::HASTE
                || effect == EffectId::RESISTANCE
                || effect == EffectId::JUMP_BOOST
        }
        3 | 4 => {
            effect == EffectId::SPEED
                || effect == EffectId::HASTE
                || effect == EffectId::RESISTANCE
                || effect == EffectId::JUMP_BOOST
                || effect == EffectId::STRENGTH
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    mod phase1;
    mod phase2;
    mod phase4;
    mod phase6;

    use super::*;
    use ironleaf_storage::region_checkpoint::{
        REGION_CHECKPOINT_V2_MAGIC, RegionCheckpointV2, encode_region_checkpoint_v2,
        encode_region_checkpoint_v3,
    };

    #[test]
    fn survival_dynamic_component_round_trips() -> Result<(), String> {
        use ironleaf_java::gameplay_inventory as inv;
        let stack = |name: &str| {
            items::item_from_name(name)
                .map(|item| RuntimeItemStack::new(item, 1))
                .ok_or_else(|| name.to_string())
        };
        let craft = |inputs: [Option<RuntimeItemStack>; 4]| -> Result<RuntimeItemStack, String> {
            let grid = CraftingGrid::new_2x2(std::array::from_fn(|i| {
                inputs[i]
                    .as_ref()
                    .map(RuntimeItemStack::to_crafting_slot_item)
            }));
            let out = find_crafting_recipe(&grid).ok_or("no recipe")?;
            let result = RuntimeItemStack::crafted_with_inputs(&out, &inputs);
            let wire = result.to_java_stack();
            let decoded = RuntimeItemStack::from_java_stack(&wire).ok_or("decode")?;
            assert_eq!(decoded.to_java_stack(), wire);
            Ok(decoded)
        };
        let star = craft([
            Some(stack("gunpowder")?),
            Some(stack("red_dye")?),
            Some(stack("diamond")?),
            None,
        ])?;
        let faded = craft([Some(star), Some(stack("blue_dye")?), None, None])?;
        let explosion = faded
            .to_crafting_slot_item()
            .firework_explosion
            .ok_or("star")?;
        assert!(explosion.has_trail);
        assert_eq!(
            (explosion.colors.len(), explosion.fade_colors.len()),
            (1, 1)
        );
        let rocket = craft([
            Some(faded),
            Some(stack("gunpowder")?),
            Some(stack("paper")?),
            None,
        ])?;
        assert_eq!(rocket.count, 3);
        assert!(
            matches!(rocket.to_java_stack().added_components.first(),Some(ItemDataComponent::Fireworks(data)) if data.flight_duration==1 && data.explosions.len()==1)
        );
        let mut inner = stack("diamond")?;
        inner.with_custom_name(Some("Nested"));
        let mut box_item = stack("shulker_box")?;
        box_item.with_container_items(&[None, Some(inner.clone())]);
        let colored = craft([Some(stack("cyan_dye")?), Some(box_item), None, None])?;
        assert_eq!(colored.container_items(), Some(vec![None, Some(inner)]));
        let mut book = stack("written_book")?.to_java_stack();
        book.added_components
            .push(ItemDataComponent::WrittenBookContent(Box::new(
                WrittenBookData {
                    title: Filterable::plain("Title".into()),
                    author: "Author".into(),
                    generation: 0,
                    pages: vec![Filterable::plain(TextComponentNbt::Plain(
                        "First page".into(),
                    ))],
                    resolved: true,
                },
            )));
        let source = RuntimeItemStack::from_java_stack(&book).ok_or("written")?;
        let copy = craft([
            Some(stack("writable_book")?),
            Some(source.clone()),
            None,
            None,
        ])?;
        assert_eq!(source.to_crafting_slot_item().book_generation, 0);
        assert_eq!(copy.to_crafting_slot_item().book_generation, 1);
        assert!(
            matches!(copy.to_java_stack().added_components.first(),Some(ItemDataComponent::WrittenBookContent(data)) if data.pages[0].raw==TextComponentNbt::Plain("First page".into()) && data.resolved)
        );
        let stew = craft([
            Some(stack("bowl")?),
            Some(stack("poppy")?),
            Some(stack("red_mushroom")?),
            Some(stack("brown_mushroom")?),
        ])?;
        assert!(
            matches!(stew.to_java_stack().added_components.first(),Some(ItemDataComponent::SuspiciousStewEffects(data)) if data==&[inv::StewEffect{effect_id:i32::from(EffectId::NIGHT_VISION.0),duration:100}])
        );
        let craft_table =
            |inputs: [Option<RuntimeItemStack>; 9]| -> Result<RuntimeItemStack, String> {
                let grid = CraftingGrid::new_3x3(std::array::from_fn(|i| {
                    inputs[i]
                        .as_ref()
                        .map(RuntimeItemStack::to_crafting_slot_item)
                }));
                let out = find_crafting_recipe(&grid).ok_or("no 3x3 recipe")?;
                let result = RuntimeItemStack::crafted_with_inputs(&out, &inputs);
                let java = result.to_java_stack();
                let decoded = RuntimeItemStack::from_java_stack(&java).ok_or("decode")?;
                assert_eq!(decoded.to_java_stack(), java);
                Ok(decoded)
            };
        let mut map = stack("filled_map")?.to_java_stack();
        map.added_components.push(ItemDataComponent::MapId(42));
        let map = RuntimeItemStack::from_java_stack(&map).ok_or("map")?;
        let cloned = craft([Some(stack("map")?), None, Some(map.clone()), None])?;
        assert_eq!(
            (cloned.to_crafting_slot_item().map_id, cloned.count),
            (Some(42), 2)
        );
        let paper = stack("paper")?;
        let mut grid = std::array::from_fn(|_| Some(paper.clone()));
        grid[4] = Some(map);
        let extended = craft_table(grid)?;
        assert_eq!(extended.to_crafting_slot_item().map_id, Some(42));
        assert!(
            extended
                .to_java_stack()
                .added_components
                .iter()
                .any(|c| matches!(c, ItemDataComponent::MapPostProcessing(1)))
        );
        let arrow = stack("arrow")?;
        let mut grid = std::array::from_fn(|_| Some(arrow.clone()));
        let mut potion = stack("lingering_potion")?;
        potion.with_potion_id(Some(combat_effects::PotionId::HEALING));
        grid[4] = Some(potion);
        let tipped = craft_table(grid)?;
        assert_eq!(
            (tipped.count, tipped.potion_id()),
            (8, Some(combat_effects::PotionId::HEALING))
        );
        let mut grid = std::array::from_fn(|_| None);
        for i in [1, 3, 5, 7] {
            grid[i] = Some(stack(if i == 3 {
                "blade_pottery_sherd"
            } else {
                "brick"
            })?);
        }
        let pot = craft_table(grid)?;
        assert!(matches!(pot.to_java_stack().added_components.first(),
            Some(ItemDataComponent::PotDecorations(sides)) if **sides == [None, Some(stack("blade_pottery_sherd")?.to_java_stack()), None, None]));
        let mut banner = stack("blue_banner")?.to_java_stack();
        let pattern = ItemDataComponent::BannerPatterns(vec![inv::BannerPatternLayerData {
            pattern: RegistryOrDirect::Reference(5),
            color: 14,
        }]);
        banner.added_components.push(pattern.clone());
        let shield = craft([
            RuntimeItemStack::from_java_stack(&banner),
            None,
            Some(stack("shield")?),
            None,
        ])?;
        assert!(shield.to_java_stack().added_components.contains(&pattern));
        assert_eq!(shield.to_crafting_slot_item().banner_base_color, Some(11));
        Ok(())
    }

    #[test]
    fn survival_smelting_output_capacity_and_bucket_remainders() -> Result<(), String> {
        let item = |name: &str, count| {
            items::item_from_name(name)
                .map(|id| RuntimeItemStack::new(id, count))
                .ok_or_else(|| name.to_string())
        };
        let mut f = RuntimeFurnaceState {
            input: Some(item("raw_iron", 1)?),
            fuel: Some(item("coal", 1)?),
            blast_or_smoker: 1,
            ..Default::default()
        };
        let mut named = item("iron_ingot", 1)?;
        named.with_custom_name(Some("Reserved"));
        for blocked in [item("stone", 1)?, item("iron_ingot", 64)?, named] {
            f.output = Some(blocked);
            let before = f.clone();
            WorldRuntime::tick_furnace(&mut f);
            assert_eq!(before, f);
        }
        f.output = Some(item("iron_ingot", 63)?);
        WorldRuntime::tick_furnace(&mut f);
        assert_eq!(f.burn_duration, 800);
        for _ in 1..f.cook_total {
            WorldRuntime::tick_furnace(&mut f);
        }
        assert_eq!(f.output, Some(item("iron_ingot", 64)?));
        assert_eq!(f.input, None);
        let mut f = RuntimeFurnaceState {
            input: Some(item("wet_sponge", 1)?),
            fuel: Some(item("lava_bucket", 1)?),
            ..Default::default()
        };
        WorldRuntime::tick_furnace(&mut f);
        assert_eq!(f.fuel, Some(item("bucket", 1)?));
        for _ in 1..f.cook_total {
            WorldRuntime::tick_furnace(&mut f);
        }
        assert_eq!(f.fuel, Some(item("water_bucket", 1)?));
        assert_eq!(f.output, Some(item("sponge", 1)?));
        Ok(())
    }

    #[test]
    fn survival_station_costs_curses_and_trident_release() -> Result<(), String> {
        use EnchantmentId as E;
        let item = |name: &str| {
            items::item_from_name(name)
                .map(|id| RuntimeItemStack::new(id, 1))
                .ok_or_else(|| name.to_string())
        };
        let mut helm = item("diamond_helmet")?;
        helm.damage = 50;
        assert!(evaluate_grindstone(Some(&helm), None).is_none());
        helm.with_enchantments(&[(E::PROTECTION, 1), (E::VANISHING_CURSE, 1)], false);
        helm.with_repair_cost(31);
        helm.with_custom_name(Some("Keep"));
        let (result, xp) =
            evaluate_grindstone(Some(&helm), Some(&item("diamond_helmet")?)).ok_or("repair")?;
        assert_eq!(result.enchantments(), vec![(E::VANISHING_CURSE, 1)]);
        assert_eq!(result.custom_name_text().as_deref(), Some("Keep"));
        assert_eq!((result.repair_cost(), result.damage, xp), (1, 0, 1));
        assert!(
            result
                .to_java_stack()
                .added_components
                .iter()
                .all(|c| !matches!(c, ItemDataComponent::Damage(_)))
        );
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            overworld_radius: 0,
            secondary_radius: 0,
            ..Default::default()
        })
        .map_err(|e| e.to_string())?;
        let id = [0x47; 16];
        rt.admit_or_get_player(id, "Survival".into());
        let dim = DimensionId::Overworld;
        let mut menu = PlayerMenuSession::new(1, 0);
        menu.temp_slots = [
            Some(item("sentry_armor_trim_smithing_template")?),
            Some(helm),
            Some(item("gold_ingot")?),
            None,
        ];
        rt.player_menus.insert(id, menu);
        rt.refresh_derived_container_output(id, dim, &RuntimeContainerKind::SmithingTable, None);
        let session = rt.player_menus.get_mut(&id).ok_or("menu")?;
        let trimmed = session.temp_slots[3].clone().ok_or("trim")?;
        assert!(
            trimmed
                .to_java_stack()
                .added_components
                .iter()
                .any(|c| matches!(
                    c,
                    ItemDataComponent::Trim(ArmorTrimData {
                        material: RegistryOrDirect::Reference(4),
                        ..
                    })
                ))
        );
        session.temp_slots[1] = Some(trimmed);
        rt.refresh_derived_container_output(id, dim, &RuntimeContainerKind::SmithingTable, None);
        assert!(rt.player_menus[&id].temp_slots[3].is_none());

        let mut stack = item("trident")?;
        stack.with_enchantments(&[(E::RIPTIDE, 3)], false);
        let p = rt.players.get_mut(&id).ok_or("player")?;
        p.position = [0.5, 210.0, 0.5];
        p.slots[0] = Some(stack);
        p.creative = false;
        let owner = p.entity_id;
        assert!(!rt.release_trident(id, 0, 10));
        rt.dim_runtime_mut(dim)
            .entities
            .get_mut(owner)
            .ok_or("owner")?
            .in_water = true;
        assert!(!rt.release_trident(id, 0, 9));
        assert!(rt.release_trident(id, 0, 10));
        let p = rt.players.get_mut(&id).ok_or("player")?;
        assert_eq!(p.riptide_ticks, 20);
        assert_eq!(p.velocity, [0.0, 0.0, 3.0]);
        let start = p.position;
        p.position[2] += 3.0;
        let mut cows = Vec::new();
        for z in [2.5, 1.5] {
            cows.push(
                rt.dim_runtime_mut(dim)
                    .entities
                    .spawn_entity(EntityTypeId::COW, dim, [0.5, 210.0, z])
                    .map_err(|e| format!("{e:?}"))?,
            );
        }
        rt.check_spin_impact(id, start);
        let entities = &rt.dim_runtime(dim).entities;
        let far = entities.get(cows[0]).ok_or("far")?;
        let near = entities.get(cows[1]).ok_or("near")?;
        assert_eq!(far.health, far.max_health);
        assert!(near.health < near.max_health);
        let p = rt.players.get_mut(&id).ok_or("player")?;
        assert_eq!(p.riptide_ticks, 0);
        assert!(p.velocity[2] < 0.0);
        let held = p.slots[0].as_mut().ok_or("held")?;
        assert_eq!(held.damage, 1);
        held.with_enchantments(&[(E::CHANNELING, 1), (E::IMPALING, 4)], false);
        assert!(rt.release_trident(id, 0, 10));
        assert!(rt.players[&id].slots[0].is_none());
        let state = rt.dim_runtime_mut(dim);
        let thrown = state
            .entities
            .entities_mut()
            .iter_mut()
            .find(|e| e.type_id == EntityTypeId::TRIDENT)
            .ok_or("missing trident")?;
        let EntityKindState::Projectile(proj) = &mut thrown.kind else {
            return Err("projectile".into());
        };
        assert!(proj.channeling && proj.impaling == 4);
        proj.in_ground = true;
        trident::recover_landed(&mut state.entities, &mut state.dropped_stacks);
        assert!(
            state
                .dropped_stacks
                .values()
                .any(|s| s.damage == 2 && s.enchantments().contains(&(E::IMPALING, 4)))
        );
        Ok(())
    }

    #[test]
    fn storage_cart_pickup_and_destruction_preserve_full_stacks() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 42,
            overworld_radius: 1,
            secondary_radius: 1,
            random_tick_speed: 0,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| e.to_string())?;
        let dim = DimensionId::Overworld;
        let uuid = [7; 16];
        rt.admit_or_get_player(uuid, "Rider".to_string());
        let mut pos = rt.players.get(&uuid).ok_or("player")?.position;
        pos[0] += 2.0;
        let diamond = items::item_from_name("diamond").ok_or("diamond")?;
        let mut named = RuntimeItemStack::new(diamond, 2);
        named.with_custom_name(Some("Named"));
        let plain = RuntimeItemStack::new(diamond, 3);
        let trident = items::item_from_name("trident").ok_or("trident")?;
        let mut damaged = RuntimeItemStack::with_damage(trident, 1, 5);
        damaged.with_enchantments(&[(EnchantmentId::LOYALTY, 3)], false);

        for (ty, hopper, last) in [
            (EntityTypeId::HOPPER_MINECART, true, 4),
            (EntityTypeId::CHEST_MINECART, false, 26),
        ] {
            let id = rt.spawn_mob(dim, ty, pos).map_err(|e| e.to_string())?;
            assert!(
                rt.interact_with_entity(uuid, id, None)
                    .map_err(|e| e.to_string())?
            );
            let kind = RuntimeContainerKind::StorageCart { id, hopper };
            let mut slots = rt.open_cart_slots(uuid).ok_or("cart menu")?;
            slots[0] = Some(named.clone());
            slots[last] = Some(damaged.clone());
            rt.write_back_menu_slots(uuid, dim, &kind, None, &slots, None);
            if hopper {
                let item = rt
                    .spawn_item_entity(dim, pos, diamond, 3)
                    .map_err(|e| e.to_string())?;
                rt.step_tick().map_err(|e| e.to_string())?;
                assert!(rt.overworld.entities.get(item).is_none());
                let updated = rt.open_cart_slots(uuid).ok_or("hopper menu")?;
                assert_eq!(updated[0].as_ref(), Some(&named));
                assert_eq!(updated[1].as_ref(), Some(&plain));
            }
            if !hopper {
                // One free entity slot cannot hold both stacks. A later retry
                // must still drop the original contents exactly once.
                let limit = ironleaf_sim::entities::MAX_NON_PLAYER_ENTITIES_PER_SHARD;
                let mut fillers = Vec::new();
                let entities = &mut rt.overworld.entities;
                for _ in entities.non_player_count()..limit - 1 {
                    fillers.push(
                        entities
                            .spawn_entity(EntityTypeId::PIG, dim, pos)
                            .map_err(|e| format!("{e:?}"))?,
                    );
                }
                assert!(
                    !rt.kill_player_or_entity(dim, id)
                        .map_err(|e| e.to_string())?
                );
                assert_eq!(rt.overworld.entities.non_player_count(), limit - 1);
                assert_eq!(rt.open_cart_slots(uuid).ok_or("retained cart")?, slots);
                for filler in fillers {
                    rt.overworld.entities.remove_entity(filler);
                }
            }
            rt.close_container(uuid);
            let before = rt
                .overworld
                .entities
                .entities()
                .iter()
                .map(|e| e.id)
                .collect::<Vec<_>>();
            assert!(
                rt.attack_entity(uuid, id, Some(100.0))
                    .map_err(|e| e.to_string())?
            );
            assert!(rt.overworld.entities.get(id).is_none());
            assert!(!rt.overworld.cart_stacks.contains_key(&id));
            let drops = rt
                .overworld
                .entities
                .entities()
                .iter()
                .filter_map(|e| {
                    if let EntityKindState::Item(item) = e.kind
                        && !before.contains(&e.id)
                    {
                        Some(
                            rt.overworld
                                .dropped_stacks
                                .get(&e.id)
                                .cloned()
                                .unwrap_or_else(|| RuntimeItemStack::new(item.item, item.count)),
                        )
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            assert_eq!(drops.len(), if hopper { 3 } else { 2 });
            assert!(drops.contains(&named));
            assert!(drops.contains(&damaged));
            assert_eq!(drops.contains(&plain), hopper);
        }
        Ok(())
    }

    #[test]
    fn section_seven_cart_inventory_cure_and_projectiles() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 42,
            overworld_radius: 1,
            secondary_radius: 1,
            random_tick_speed: 0,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| e.to_string())?;
        let dim = DimensionId::Overworld;
        let uuid = [7; 16];
        rt.admit_or_get_player(uuid, "Rider".to_string());
        let pos = rt.players.get(&uuid).ok_or("player")?.position;
        let cart = rt
            .spawn_mob(dim, EntityTypeId::CHEST_MINECART, pos)
            .map_err(|e| e.to_string())?;
        assert!(
            rt.interact_with_entity(uuid, cart, None)
                .map_err(|e| e.to_string())?
        );
        let mut slots = rt.open_cart_slots(uuid).ok_or("menu")?;
        assert_eq!(slots.len(), 63);
        let kind = RuntimeContainerKind::StorageCart {
            id: cart,
            hopper: false,
        };
        let trident = items::item_from_name("trident").ok_or("trident")?;
        let mut weapon = RuntimeItemStack::with_damage(trident, 1, 5);
        weapon.with_enchantments(&[(EnchantmentId::LOYALTY, 3)], false);
        slots[0] = Some(weapon.clone());
        rt.write_back_menu_slots(uuid, dim, &kind, None, &slots, None);
        assert_eq!(rt.open_cart_slots(uuid).ok_or("readback")?[0], slots[0]);
        rt.close_container(uuid);
        let zombie = rt
            .spawn_mob(dim, EntityTypeId::ZOMBIE_VILLAGER, pos)
            .map_err(|e| e.to_string())?;
        let apple = items::item_from_name("golden_apple").ok_or("apple")?;
        let p = rt.players.get_mut(&uuid).ok_or("player")?;
        p.slots[0] = Some(RuntimeItemStack::new(apple, 1));
        p.slots[1] = Some(weapon);
        p.slots[2] = Some(RuntimeItemStack::new(
            items::item_from_name("ender_eye").ok_or("eye")?,
            1,
        ));
        rt.overworld
            .entities
            .apply_effect(zombie, ActiveEffect::new(EffectId::WEAKNESS, 100, 0));
        assert!(
            rt.interact_with_entity(uuid, zombie, None)
                .map_err(|e| e.to_string())?
        );
        assert!(rt.overworld.entities.cure_progress(zombie).is_some());
        rt.players.get_mut(&uuid).ok_or("player")?.selected_slot = 1;
        assert!(!rt.release_trident(uuid, 1, 9));
        assert!(rt.release_trident(uuid, 1, 10));
        assert!(rt.launch_eye(uuid, 2));
        let id = rt
            .overworld
            .entities
            .entities()
            .iter()
            .find(|e| e.type_id == EntityTypeId::TRIDENT)
            .ok_or("thrown")?
            .id;
        let e = rt.overworld.entities.get_mut(id).ok_or("thrown")?;
        if let EntityKindState::Projectile(proj) = &mut e.kind {
            assert_eq!(proj.loyalty, 3);
            proj.in_ground = true;
        }
        let arrow = rt
            .spawn_mob(dim, EntityTypeId::ARROW, [0.5, 220.0, 0.5])
            .map_err(|e| e.to_string())?;
        rt.step_tick().map_err(|e| e.to_string())?;
        assert_eq!(
            rt.overworld.entities.get(arrow).ok_or("arrow")?.age_ticks,
            1
        );
        assert!(rt.overworld.entities.get(id).is_none());
        let p = rt.players.get(&uuid).ok_or("player")?;
        assert!(
            p.slots
                .iter()
                .flatten()
                .any(|s| s.item == trident && s.damage == 6)
        );
        assert!(!p.slots.iter().flatten().any(|s| s.item == apple));
        let base = BlockPos { x: 3, y: 220, z: 3 };
        rt.set_block_by_name(dim, base, "obsidian")
            .map_err(|e| e.to_string())?;
        let crystal = items::item_from_name("end_crystal").ok_or("crystal")?;
        let p = rt.players.get_mut(&uuid).ok_or("player")?;
        p.selected_slot = 0;
        p.slots[0] = Some(RuntimeItemStack::new(crystal, 2));
        assert!(
            rt.interact_block(uuid, base, Some(crystal))
                .map_err(|e| e.to_string())?
        );
        assert!(
            !rt.interact_block(uuid, base, Some(crystal))
                .map_err(|e| e.to_string())?
        );
        assert_eq!(
            rt.players
                .get(&uuid)
                .and_then(|p| p.held_item())
                .map(|s| s.count),
            Some(1)
        );
        assert!(
            rt.overworld
                .entities
                .entities()
                .iter()
                .any(|e| matches!(&e.kind,EntityKindState::EndCrystal(c) if !c.show_bottom))
        );
        Ok(())
    }

    #[test]
    fn streamed_terrain_replays_edits_before_animals_and_wire_frames()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::time::{Duration, Instant};
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 0,
            overworld_radius: 1,
            random_tick_speed: 0,
            ..Default::default()
        })?;
        let dim = DimensionId::Overworld;
        let chunk = ChunkPos { x: -3, z: 0 };
        let lamp = BlockPos {
            x: -33,
            y: 200,
            z: 7,
        };
        let glowstone = blocks::default_state_by_name("glowstone").ok_or("glowstone")?;
        let pig = rt.spawn_mob(dim, EntityTypeId::PIG, [-32.5, 201.0, 7.5])?;
        let horse = rt.spawn_mob(dim, EntityTypeId::HORSE, [-39.5, 201.0, 7.5])?;
        assert!(!rt.prepare_streamed_chunk(dim, chunk)?);
        // Apply the current delta after the job has started. A completion
        // must never replace it, even with several repeated requests.
        rt.overworld.block_deltas.insert(lamp, glowstone);
        for _ in 0..20 {
            assert!(!rt.prepare_streamed_chunk(dim, chunk)?);
            rt.step_tick()?;
        }
        for id in [pig, horse] {
            let animal = rt.overworld.entities.get(id).ok_or("missing animal")?;
            assert_eq!(animal.pos[1], 201.0);
        }
        let deadline = Instant::now() + Duration::from_secs(90);
        let mut installed = 0;
        while !rt.prepare_streamed_chunk(dim, chunk)? {
            assert!(Instant::now() < deadline, "stream did not converge");
            if rt.poll_streamed_chunk(dim)? {
                installed += 1;
            } else {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        assert_eq!(installed, 9);
        assert_eq!(rt.get_block(dim, lamp)?, glowstone);
        let state = rt.dimensions.dimension(dim);
        let east = ChunkPos { x: -2, z: 0 };
        assert_eq!(
            state
                .light_data(east)
                .ok_or("light")?
                .block_light(0, 200, 7),
            14
        );
        let mut neighbors = Vec::new();
        for x in -4..=-2 {
            for z in -1..=1 {
                let pos = ChunkPos { x, z };
                if pos != chunk {
                    neighbors.push(state.store().snapshot_chunk(pos).ok_or("neighbor")?);
                }
            }
        }
        let records: Vec<_> = state
            .chunk_block_entities(chunk)
            .into_iter()
            .cloned()
            .collect();
        let reference = crate::loading_chunk::stage_vanilla_snapshot_chunk_compressed(
            &state.store().snapshot_chunk(chunk).ok_or("center")?,
            &neighbors.iter().collect::<Vec<_>>(),
            state.geometry(),
            &state.biome_grid(chunk).ok_or("biomes")?.sections,
            &records,
            MAXIMUM_VANILLA_CHUNK_BYTES,
            256,
            default_vanilla_frame_limits(),
        )
        .map_err(|e| format!("{e:?}"))?;
        let frame =
            rt.stage_chunk_compressed(dim, chunk, MAXIMUM_VANILLA_CHUNK_BYTES, Some(256))?;
        assert!(
            reference == frame,
            "resident frame differs from snapshot encoding"
        );
        rt.set_block(dim, lamp, VanillaBlockState::AIR)?;
        let updated =
            rt.stage_chunk_compressed(dim, chunk, MAXIMUM_VANILLA_CHUNK_BYTES, Some(256))?;
        assert!(frame != updated, "stale cached frame after an edit");
        // Light can arrive from another chunk without this chunk being
        // edited or explicitly removed from the adapter's frame cache.
        let state = rt.dimensions.dimension_mut(dim);
        state
            .set_block_raw(BlockPos { x: -32, ..lamp }, glowstone)
            .map_err(WorldRuntimeError::World)?;
        state.recompute_light_with_neighbors(east);
        assert_eq!(
            state
                .light_data(chunk)
                .ok_or("light")?
                .block_light(15, 200, 7),
            14
        );
        let relit =
            rt.stage_chunk_compressed(dim, chunk, MAXIMUM_VANILLA_CHUNK_BYTES, Some(256))?;
        assert!(relit != updated, "stale cached light after neighbor update");
        Ok(())
    }

    #[test]
    fn world_runtime_boots_stages_chunks_lights_across_borders_and_ticks() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 42,
            overworld_radius: 2,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| e.to_string())?;

        let bytes = rt
            .stage_chunk_compressed(
                DimensionId::Overworld,
                ChunkPos { x: 0, z: 0 },
                MAXIMUM_VANILLA_CHUNK_BYTES,
                Some(256),
            )
            .map_err(|e| e.to_string())?;
        assert!(!bytes.is_empty());

        let torch = default_state(block_from_name("torch").ok_or("missing torch")?)
            .ok_or("missing torch default state")?;
        let affected = rt
            .set_block(
                DimensionId::Overworld,
                BlockPos { x: 15, y: 80, z: 8 },
                torch,
            )
            .map_err(|e| e.to_string())?;
        assert!(affected.contains(&ChunkPos { x: 0, z: 0 }));
        assert!(affected.contains(&ChunkPos { x: 1, z: 0 }));

        let light_payload = rt
            .encode_chunk_light_packet_payload(DimensionId::Overworld, ChunkPos { x: 1, z: 0 })
            .map_err(|e| e.to_string())?;
        assert!(!light_payload.is_empty());

        let report = rt.step_tick().map_err(|e| e.to_string())?;
        assert_eq!(report.world_tick, 1);
        Ok(())
    }

    #[test]
    fn checkpoint_preserves_join_metadata_for_each_entity_type()
    -> Result<(), Box<dyn std::error::Error>> {
        use ironleaf_sim::entities::ENTITIES;
        let cfg = WorldRuntimeConfig {
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        };
        let mut rt = WorldRuntime::new(cfg.clone())?;
        let dim = DimensionId::Overworld;
        let pos = [1.5, 84.0, 1.5];
        let diamond = items::item_from_name("diamond").ok_or("missing diamond")?;
        rt.spawn_item_entity(dim, pos, diamond, 3)?;
        for meta in &ENTITIES {
            if matches!(meta.id, EntityTypeId::ITEM | EntityTypeId::PLAYER) {
                continue;
            }
            let id = rt.spawn_mob(dim, meta.id, pos)?;
            let ent = rt
                .dim_runtime_mut(dim)
                .entities
                .get_mut(id)
                .ok_or("missing entity")?;
            if meta.id == EntityTypeId::COW {
                ent.apply_damage(2.5, None, 0);
            }
            if let EntityKindState::XpOrb(orb) = &mut ent.kind {
                orb.value = 12;
                ent.sync_kind_metadata();
            }
        }
        let checkpoint = rt.to_checkpoint_v3(1)?;
        let bytes = encode_region_checkpoint_v3(&checkpoint).map_err(|e| format!("{e:?}"))?;
        let loaded = WorldRuntime::upgrade_and_restore(cfg, &bytes)?;
        // A client can join before the first tick. Its slots and serializers
        // come from the entity type, not the generic fields in a save record.
        let after = loaded.list_dimension_entities(dim);
        assert_eq!(after.len(), ENTITIES.len() - 1);
        for before in rt.list_dimension_entities(dim) {
            let entity = after
                .iter()
                .find(|e| e.uuid == before.uuid)
                .ok_or("missing restored entity")?;
            assert_eq!(entity.type_id, before.type_id);
            assert_eq!(
                entity.encoded_metadata,
                before.encoded_metadata,
                "{:?}",
                before.type_id.meta().map(|m| m.name)
            );
        }
        Ok(())
    }

    #[test]
    fn world_runtime_v3_checkpoint_and_v1_upgrade_roundtrip() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 777,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| e.to_string())?;
        let uuid = [0x11_u8; 16];
        rt.admit_or_get_player(uuid, "Tester".to_string());
        let diamond = items::item_from_name("diamond").ok_or("missing diamond")?;
        if let Some(p) = rt.players.get_mut(&uuid) {
            p.give_item(diamond, 5);
            p.add_xp(45);
        }
        let stone = default_state(block_from_name("stone").ok_or("missing stone")?)
            .ok_or("missing stone state")?;
        rt.set_block(
            DimensionId::Overworld,
            BlockPos { x: 2, y: 70, z: 2 },
            stone,
        )
        .map_err(|e| e.to_string())?;
        let _ = rt.step_tick().map_err(|e| e.to_string())?;

        let cp3 = rt.to_checkpoint_v3(3).map_err(|e| e.to_string())?;
        let raw_v3 = encode_region_checkpoint_v3(&cp3).map_err(|e| format!("{e:?}"))?;
        let restored = WorldRuntime::upgrade_and_restore(
            WorldRuntimeConfig {
                seed: 777,
                overworld_radius: 1,
                secondary_radius: 1,
                ..WorldRuntimeConfig::default()
            },
            &raw_v3,
        )
        .map_err(|e| e.to_string())?;
        assert_eq!(restored.world_tick, 1);
        assert_eq!(
            restored
                .get_block(DimensionId::Overworld, BlockPos { x: 2, y: 70, z: 2 })
                .map_err(|e| e.to_string())?,
            stone
        );
        let rp = restored
            .players
            .get(&uuid)
            .ok_or("missing restored player")?;
        assert_eq!(rp.xp_total, 45);
        assert_eq!(
            rp.slots[0].as_ref().map(|s| (s.item, s.count)),
            Some((diamond, 5))
        );

        let v2_bytes = encode_region_checkpoint_v2(&RegionCheckpointV2 {
            generation: 1,
            seed: 1,
            center: ChunkPos { x: 0, z: 0 },
            world_revision: 1,
            world_time: 10,
            day_time: 500,
            players: Vec::new(),
            containers: Vec::new(),
            ground: zero_stored_ground(),
            block_deltas: vec![(BlockPos { x: 1, y: 65, z: 1 }, BlockState(10))],
        })
        .map_err(|e| format!("{e:?}"))?;
        assert_eq!(&v2_bytes[..5], REGION_CHECKPOINT_V2_MAGIC);
        let upgraded = WorldRuntime::upgrade_and_restore(
            WorldRuntimeConfig {
                seed: 1,
                overworld_radius: 1,
                secondary_radius: 1,
                ..WorldRuntimeConfig::default()
            },
            &v2_bytes,
        )
        .map_err(|e| e.to_string())?;
        assert_eq!(
            upgraded
                .get_block(DimensionId::Overworld, BlockPos { x: 1, y: 65, z: 1 })
                .map_err(|e| e.to_string())?,
            legacy_to_vanilla_block(BlockState(10))
        );
        Ok(())
    }

    #[test]
    fn runtime_events_emit_spawn_metadata_vitals_weather_pickup_block_entity_and_default_spawn()
    -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 101,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| e.to_string())?;
        let puuid = [0x22_u8; 16];
        rt.admit_or_get_player(puuid, "EventsTester".to_string());
        let _ = rt.drain_events();

        // DefaultSpawnChanged
        let new_spawn = BlockPos {
            x: 24,
            y: 72,
            z: -12,
        };
        rt.set_default_spawn(DimensionId::Overworld, new_spawn);
        let events = rt.drain_events();
        assert!(events.iter().any(|ev| matches!(
            ev,
            RuntimeEvent::DefaultSpawnChanged {
                dimension: DimensionId::Overworld,
                pos
            } if *pos == new_spawn
        )));

        // EntitySpawned + entity_snapshot + EntityMetadataUpdated + PlayerVitalsChanged + EntityRemoved
        let zombie_eid = rt
            .dim_runtime_mut(DimensionId::Overworld)
            .entities
            .spawn_entity(
                EntityTypeId::ZOMBIE,
                DimensionId::Overworld,
                [4.0, 64.0, 4.0],
            )
            .map_err(|e| format!("{e:?}"))?;
        let snap = rt
            .entity_snapshot(DimensionId::Overworld, zombie_eid)
            .ok_or("missing zombie snapshot")?;
        assert_eq!(snap.type_id, EntityTypeId::ZOMBIE);
        let _ = rt.drain_events();

        let _ = rt
            .attack_entity(puuid, zombie_eid, Some(100.0))
            .map_err(|e| e.to_string())?;
        let atk_events = rt.drain_events();
        assert!(atk_events.iter().any(|ev| matches!(
            ev,
            RuntimeEvent::EntityRemoved {
                dimension: DimensionId::Overworld,
                entity_id
            } if *entity_id == zombie_eid
        )));

        // ItemPickedUp
        let diamond = items::item_from_name("diamond").ok_or("missing diamond")?;
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.position = [8.0, 64.0, 8.0];
        }
        let item_eid = rt
            .spawn_item_stack_entity(
                DimensionId::Overworld,
                [8.2, 64.0, 8.2],
                RuntimeItemStack::new(diamond, 3),
            )
            .map_err(|e| e.to_string())?;
        if let Some(ent) = rt
            .dim_runtime_mut(DimensionId::Overworld)
            .entities
            .get_mut(item_eid)
            && let EntityKindState::Item(ref mut st) = ent.kind
        {
            st.pickup_delay = 0;
        }
        let spawn_evs = rt.drain_events();
        assert!(spawn_evs.iter().any(|ev| matches!(
            ev,
            RuntimeEvent::EntitySpawned {
                dimension: DimensionId::Overworld,
                entity_id
            } if *entity_id == item_eid
        )));
        rt.step_tick().map_err(|e| e.to_string())?;
        let pickup_evs = rt.drain_events();
        assert!(pickup_evs.iter().any(|ev| matches!(
            ev,
            RuntimeEvent::ItemPickedUp {
                dimension: DimensionId::Overworld,
                player_uuid,
                item_entity_id,
                count: 3,
                ..
            } if *player_uuid == puuid && *item_entity_id == item_eid
        )));

        // WeatherChanged
        rt.weather.raining = true;
        rt.weather.rain_time = 200;
        rt.weather.rain_level = 0.5;
        rt.step_tick().map_err(|e| e.to_string())?;
        let weather_evs = rt.drain_events();
        assert!(
            weather_evs
                .iter()
                .any(|ev| matches!(ev, RuntimeEvent::WeatherChanged { raining: true, .. }))
        );

        // BlockEntityChanged on chest open/click
        let chest = default_state(block_from_name("chest").ok_or("missing chest")?)
            .ok_or("missing chest state")?;
        let chest_pos = BlockPos { x: 2, y: 65, z: 2 };
        rt.set_block(DimensionId::Overworld, chest_pos, chest)
            .map_err(|e| e.to_string())?;
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.slots[0] = Some(RuntimeItemStack::new(diamond, 2));
        }
        let opened = rt
            .open_block_container(puuid, chest_pos)
            .map_err(|e| e.to_string())?
            .ok_or("expected chest to open")?;
        let _ = rt.drain_events();
        let _ = rt
            .click_container(
                puuid,
                opened.container_id,
                27 + 27,
                0,
                ContainerClickMode::QuickMove,
                false,
            )
            .map_err(|e| e.to_string())?;
        let be_evs = rt.drain_events();
        assert!(be_evs.iter().any(|ev| matches!(
            ev,
            RuntimeEvent::BlockEntityChanged {
                dimension: DimensionId::Overworld,
                pos,
                ..
            } if *pos == chest_pos
        )));
        Ok(())
    }

    #[test]
    fn villager_and_wandering_trader_right_click_opens_merchant_never_mounts() -> Result<(), String>
    {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 202,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| e.to_string())?;
        let puuid = [0x33_u8; 16];
        rt.admit_or_get_player(puuid, "TraderTester".to_string());
        let villager_eid = rt
            .dim_runtime_mut(DimensionId::Overworld)
            .entities
            .spawn_entity(
                EntityTypeId::VILLAGER,
                DimensionId::Overworld,
                [2.0, 64.0, 2.0],
            )
            .map_err(|e| format!("{e:?}"))?;
        let emerald = items::item_from_name("emerald").ok_or("missing emerald")?;
        let bread = items::item_from_name("bread").ok_or("missing bread")?;
        if let Some(v) = rt
            .dim_runtime_mut(DimensionId::Overworld)
            .entities
            .get_mut(villager_eid)
            && let EntityKindState::Mob(ref mut brain) = v.kind
        {
            let mut vst = VillagerState::new(VillagerBiomeType::Plains, VillagerProfession::Farmer);
            vst.offers.push(VillagerOffer {
                trade_index: 0,
                base_cost_a_item: emerald,
                base_cost_a_count: 1,
                cost_b_item: None,
                cost_b_count: 0,
                result_item: bread,
                result_count: 6,
                uses: 0,
                max_uses: 16,
                xp: 2,
                special_price_diff: 0,
                price_multiplier: 0.05,
                demand: 0,
                enchantment_id: None,
                enchantment_level: 0,
                potion_id: None,
                exploration_decoration: None,
            });
            brain.villager = Some(Box::new(vst));
        }
        let _ = rt.drain_events();
        let interacted = rt
            .interact_with_entity(puuid, villager_eid, None)
            .map_err(|e| e.to_string())?;
        assert!(interacted);
        let p = rt.players.get(&puuid).ok_or("missing player")?;
        assert!(matches!(
            p.open_container,
            Some((
                _,
                RuntimeContainerKind::Merchant {
                    villager_entity_id
                },
                None
            )) if villager_entity_id == villager_eid
        ));
        let player_eid = p.entity_id;
        let player_ent = rt
            .dim_runtime(DimensionId::Overworld)
            .entities
            .get(player_eid)
            .ok_or("missing player entity")?;
        assert_eq!(player_ent.riding_entity_id, None);
        let evs = rt.drain_events();
        assert!(evs.iter().any(|ev| matches!(
            ev,
            RuntimeEvent::MerchantOpened {
                player_uuid,
                villager_entity_id,
                offers,
                ..
            } if *player_uuid == puuid && *villager_entity_id == villager_eid && offers.len() == 1
        )));

        let _ = rt.close_container(puuid);
        let trader_eid = rt
            .dim_runtime_mut(DimensionId::Overworld)
            .entities
            .spawn_entity(
                EntityTypeId::WANDERING_TRADER,
                DimensionId::Overworld,
                [4.0, 64.0, 2.0],
            )
            .map_err(|e| format!("{e:?}"))?;
        let trader_ok = rt
            .interact_with_entity(puuid, trader_eid, None)
            .map_err(|e| e.to_string())?;
        assert!(trader_ok);
        let p2 = rt.players.get(&puuid).ok_or("missing player")?;
        assert!(matches!(
            p2.open_container,
            Some((
                _,
                RuntimeContainerKind::Merchant {
                    villager_entity_id
                },
                None
            )) if villager_entity_id == trader_eid
        ));
        Ok(())
    }

    #[test]
    fn streaming_radius_12_stages_without_window_thrashing_and_replays_deltas() -> Result<(), String>
    {
        let cfg = WorldRuntimeConfig::default();
        assert!(cfg.max_chunks_per_dimension >= 1024);
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 303,
            overworld_radius: 1,
            secondary_radius: 1,
            ..cfg
        })
        .map_err(|e| e.to_string())?;
        let initial_center = rt.dim_runtime(DimensionId::Overworld).center;

        let diamond_block =
            default_state(block_from_name("diamond_block").ok_or("missing diamond_block")?)
                .ok_or("missing diamond_block state")?;
        let outer_pos = BlockPos {
            x: 12 * 16 + 3,
            y: 70,
            z: 4,
        };
        let outer_chunk = ChunkPos { x: 12, z: 0 };
        rt.set_block(DimensionId::Overworld, outer_pos, diamond_block)
            .map_err(|e| e.to_string())?;

        // Stage outer chunks at radius 12 without shifting the runtime streaming center.
        for cx in [
            outer_chunk,
            ChunkPos { x: -12, z: 0 },
            ChunkPos { x: 0, z: 12 },
        ] {
            let bytes = rt
                .stage_chunk_compressed(
                    DimensionId::Overworld,
                    cx,
                    MAXIMUM_VANILLA_CHUNK_BYTES,
                    Some(256),
                )
                .map_err(|e| e.to_string())?;
            assert!(!bytes.is_empty());
        }
        assert_eq!(
            rt.dim_runtime(DimensionId::Overworld).center,
            initial_center
        );
        assert_eq!(
            rt.dim_runtime(DimensionId::Overworld)
                .adapter
                .as_ref()
                .map(|a| a.center()),
            Some(initial_center)
        );
        assert_eq!(
            rt.get_block(DimensionId::Overworld, outer_pos)
                .map_err(|e| e.to_string())?,
            diamond_block
        );

        // Even after chunk eviction, ensure_chunk_replayed preserves/replays block_deltas.
        let _ = rt.ensure_chunk_replayed(DimensionId::Overworld, outer_chunk);
        assert_eq!(
            rt.get_block(DimensionId::Overworld, outer_pos)
                .map_err(|e| e.to_string())?,
            diamond_block
        );
        Ok(())
    }

    #[test]
    fn authoritative_containers_clicks_crafting_stations_and_death_keep_inventory()
    -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 404,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| e.to_string())?;
        let puuid = [0x44_u8; 16];
        rt.admit_or_get_player(puuid, "ContainerTester".to_string());

        let oak_planks = items::item_from_name("oak_planks").ok_or("missing oak_planks")?;
        let stick = items::item_from_name("stick").ok_or("missing stick")?;
        let stone = items::item_from_name("stone").ok_or("missing stone")?;
        let iron_ingot = items::item_from_name("iron_ingot").ok_or("missing iron_ingot")?;
        let raw_iron = items::item_from_name("raw_iron").ok_or("missing raw_iron")?;
        let coal = items::item_from_name("coal").ok_or("missing coal")?;

        // Player inventory: 2x2 craft planks -> sticks via QuickCraft & Pickup
        if let Some(p) = rt.players.get_mut(&puuid) {
            let mut sword = RuntimeItemStack::with_damage(
                items::item_from_name("diamond_sword").ok_or("missing diamond_sword")?,
                1,
                12,
            );
            sword.with_custom_name(Some("Leafblade"));
            sword.with_enchantments(&[(EnchantmentId(12), 2)], false);
            p.slots[0] = Some(RuntimeItemStack::new(oak_planks, 4));
            p.slots[40] = Some(sword.clone());
            p.ender_chest[0] = Some(sword);
        }
        // Pick up planks from slot 36 (hotbar 0) and place in 2x2 craft slots 1 and 3.
        let r1 = rt
            .click_container(puuid, 0, 36, 0, ContainerClickMode::Pickup, false)
            .map_err(|e| e.to_string())?;
        assert!(r1.accepted);
        let _ = rt
            .click_container(puuid, 0, 1, 1, ContainerClickMode::Pickup, false)
            .map_err(|e| e.to_string())?;
        let _ = rt
            .click_container(puuid, 0, 3, 1, ContainerClickMode::Pickup, false)
            .map_err(|e| e.to_string())?;
        let _ = rt
            .click_container(puuid, 0, 36, 0, ContainerClickMode::Pickup, false)
            .map_err(|e| e.to_string())?;
        // Slot 0 should now produce 4 sticks!
        let out_res = rt
            .click_container(puuid, 0, 0, 0, ContainerClickMode::Pickup, false)
            .map_err(|e| e.to_string())?;
        assert_eq!(
            out_res.cursor.as_ref().map(|s| (s.item, s.count)),
            Some((stick, 4))
        );
        let _ = rt
            .click_container(puuid, 0, 37, 0, ContainerClickMode::Pickup, false)
            .map_err(|e| e.to_string())?;

        // Swap hotbar 1 with hotbar 2
        let sw = rt
            .click_container(puuid, 0, 37, 2, ContainerClickMode::Swap, false)
            .map_err(|e| e.to_string())?;
        assert!(sw.accepted);
        assert_eq!(
            rt.players
                .get(&puuid)
                .and_then(|p| p.slots[2].as_ref())
                .map(|s| s.item),
            Some(stick)
        );

        // Stonecutter
        let sc_pos = BlockPos { x: 1, y: 65, z: 0 };
        let sc_block = default_state(block_from_name("stonecutter").ok_or("missing stonecutter")?)
            .ok_or("missing stonecutter state")?;
        rt.set_block(DimensionId::Overworld, sc_pos, sc_block)
            .map_err(|e| e.to_string())?;
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.slots[3] = Some(RuntimeItemStack::new(stone, 2));
        }
        let sc_open = rt
            .open_block_container(puuid, sc_pos)
            .map_err(|e| e.to_string())?
            .ok_or("missing stonecutter open")?;
        assert_eq!(sc_open.kind, RuntimeContainerKind::Stonecutter);
        let _ = rt
            .click_container(
                puuid,
                sc_open.container_id,
                2 + 27 + 3,
                0,
                ContainerClickMode::QuickMove,
                false,
            )
            .map_err(|e| e.to_string())?;
        let btn_res = rt
            .click_container_button(puuid, sc_open.container_id, 0)
            .map_err(|e| e.to_string())?;
        assert!(
            btn_res
                .changed_menu_slots
                .iter()
                .any(|(idx, st)| *idx == 1 && st.is_some())
        );
        let _ = rt.close_container(puuid);

        // Anvil rename (place solid support beneath anvil since anvil is a falling block)
        let anvil_pos = BlockPos { x: 2, y: 65, z: 0 };
        let anvil_support = BlockPos { x: 2, y: 64, z: 0 };
        let stone_block = default_state(block_from_name("stone").ok_or("missing stone")?)
            .ok_or("missing stone state")?;
        rt.set_block(DimensionId::Overworld, anvil_support, stone_block)
            .map_err(|e| e.to_string())?;
        let anvil_block = default_state(block_from_name("anvil").ok_or("missing anvil")?)
            .ok_or("missing anvil state")?;
        rt.set_block(DimensionId::Overworld, anvil_pos, anvil_block)
            .map_err(|e| e.to_string())?;
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.xp_level = 10;
            p.slots[4] = Some(RuntimeItemStack::new(iron_ingot, 1));
        }
        let av_open = rt
            .open_block_container(puuid, anvil_pos)
            .map_err(|e| e.to_string())?
            .ok_or("missing anvil open")?;
        let _ = rt
            .click_container(
                puuid,
                av_open.container_id,
                3 + 27 + 4,
                0,
                ContainerClickMode::QuickMove,
                false,
            )
            .map_err(|e| e.to_string())?;
        let ren = rt
            .rename_open_anvil_item(puuid, "Silver Bar")
            .map_err(|e| e.to_string())?;
        assert!(ren.accepted);
        let _ = rt.close_container(puuid);

        // BlastFurnace cooks 2x faster than Furnace
        let bf_pos = BlockPos { x: 3, y: 65, z: 0 };
        let bf_block =
            default_state(block_from_name("blast_furnace").ok_or("missing blast_furnace")?)
                .ok_or("missing blast_furnace state")?;
        rt.set_block(DimensionId::Overworld, bf_pos, bf_block)
            .map_err(|e| e.to_string())?;
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.slots[5] = Some(RuntimeItemStack::new(raw_iron, 1));
            p.slots[6] = Some(RuntimeItemStack::new(coal, 1));
        }
        let bf_open = rt
            .open_block_container(puuid, bf_pos)
            .map_err(|e| e.to_string())?
            .ok_or("missing blast_furnace open")?;
        assert_eq!(bf_open.kind, RuntimeContainerKind::BlastFurnace);
        let _ = rt.close_container(puuid);
        rt.dim_runtime_mut(DimensionId::Overworld).furnaces.insert(
            bf_pos,
            RuntimeFurnaceState {
                input: Some(RuntimeItemStack::new(raw_iron, 1)),
                fuel: Some(RuntimeItemStack::new(coal, 1)),
                output: None,
                burn_time: 0,
                burn_duration: 0,
                cook_progress: 0,
                cook_total: 100,
                blast_or_smoker: 1,
            },
        );
        for _ in 0..100 {
            rt.step_tick().map_err(|e| e.to_string())?;
        }
        let bf_state = rt
            .dim_runtime(DimensionId::Overworld)
            .furnaces
            .get(&bf_pos)
            .ok_or("missing blast furnace state")?;
        assert_eq!(
            bf_state.output.as_ref().map(|s| (s.item, s.count)),
            Some((iron_ingot, 1))
        );

        // Death with keep_inventory = true preserves slots & ender_chest, keep_inventory = false clears slots
        rt.set_keep_inventory(true);
        rt.handle_player_death(puuid).map_err(|e| e.to_string())?;
        assert!(
            rt.players
                .get(&puuid)
                .and_then(|p| p.slots[40].as_ref())
                .is_some()
        );
        let _ = rt.respawn_player(puuid).map_err(|e| e.to_string())?;
        rt.set_keep_inventory(false);
        rt.handle_player_death(puuid).map_err(|e| e.to_string())?;
        assert!(
            rt.players
                .get(&puuid)
                .is_some_and(|p| p.slots.iter().all(Option::is_none))
        );
        assert!(
            rt.players
                .get(&puuid)
                .and_then(|p| p.ender_chest[0].as_ref())
                .is_some()
        );
        Ok(())
    }

    #[test]
    fn ilrg_v3_roundtrip_preserves_furnaces_brewing_chests_gateways_dragon_weather_and_entities()
    -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 505,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| e.to_string())?;

        let puuid = [0x55_u8; 16];
        rt.admit_or_get_player(puuid, "StorageTester".to_string());
        let diamond_pick =
            items::item_from_name("diamond_pickaxe").ok_or("missing diamond_pickaxe")?;
        let emerald = items::item_from_name("emerald").ok_or("missing emerald")?;
        let iron_ingot = items::item_from_name("iron_ingot").ok_or("missing iron_ingot")?;
        let coal = items::item_from_name("coal").ok_or("missing coal")?;

        if let Some(p) = rt.players.get_mut(&puuid) {
            let mut worn_pick = RuntimeItemStack::with_damage(diamond_pick, 1, 2000);
            worn_pick.with_enchantments(&[(EnchantmentId(14), 3)], false);
            p.slots[0] = Some(worn_pick.clone());
            p.ender_chest[5] = Some(worn_pick);
        }

        rt.weather.raining = true;
        rt.weather.thundering = true;
        rt.weather.rain_level = 0.75;
        rt.weather.thunder_level = 0.4;

        rt.dragon_fight.dragon_killed = true;
        rt.dragon_fight.previously_killed = true;
        rt.dragon_fight.gateways = vec![0, 4];
        rt.dragon_fight.remaining_gateway_indices = vec![1, 2, 3];
        rt.dragon_fight.crystals_alive = 2;
        rt.dragon_fight.boss_event.progress = 0.35;
        rt.dragon_fight.boss_event.visible = true;

        let furnace_pos = BlockPos { x: 4, y: 65, z: 4 };
        let brewing_pos = BlockPos { x: 5, y: 65, z: 4 };
        let chest_pos = BlockPos { x: 6, y: 65, z: 4 };
        let hopper_pos = BlockPos { x: 7, y: 65, z: 4 };
        let gw_pos = BlockPos {
            x: 10,
            y: 75,
            z: 10,
        };

        let ow = rt.dim_runtime_mut(DimensionId::Overworld);
        ow.furnaces.insert(
            furnace_pos,
            RuntimeFurnaceState {
                input: Some(RuntimeItemStack::new(iron_ingot, 5)),
                fuel: Some(RuntimeItemStack::new(coal, 3)),
                output: Some(RuntimeItemStack::new(emerald, 2)),
                burn_time: 120,
                burn_duration: 1600,
                cook_progress: 45,
                cook_total: 100,
                blast_or_smoker: 1,
            },
        );
        ow.brewing_stands.insert(
            brewing_pos,
            BrewingStandState {
                bottles: [
                    Some(BrewingBottle {
                        item: items::item_from_name("potion").ok_or("missing potion")?,
                        potion: combat_effects::PotionId(2),
                    }),
                    None,
                    None,
                ],
                reagent: Some(items::item_from_name("nether_wart").ok_or("missing nether_wart")?),
                fuel_points: 17,
                brew_time: 210,
                last_reagent: None,
            },
        );
        let mut chest_arr: [Option<RuntimeItemStack>; 27] = std::array::from_fn(|_| None);
        chest_arr[0] = Some(RuntimeItemStack::with_damage(diamond_pick, 1, 1800));
        ow.chest_slots.insert(chest_pos, chest_arr);
        ow.small_containers.insert(
            hopper_pos,
            vec![
                Some(RuntimeItemStack::new(emerald, 9)),
                None,
                None,
                None,
                None,
            ],
        );
        ow.end_gateways.insert(
            gw_pos,
            EndGatewayState {
                pos: gw_pos,
                exit_portal: Some(BlockPos {
                    x: 100,
                    y: 70,
                    z: 200,
                }),
                exact_teleport: true,
                age: 555,
                teleport_cooldown: 12,
            },
        );

        let v_eid = ow
            .entities
            .spawn_entity(
                EntityTypeId::VILLAGER,
                DimensionId::Overworld,
                [1.0, 64.0, 1.0],
            )
            .map_err(|e| format!("{e:?}"))?;
        if let Some(ve) = ow.entities.get_mut(v_eid)
            && let EntityKindState::Mob(ref mut brain) = ve.kind
        {
            let mut vs =
                VillagerState::new(VillagerBiomeType::Taiga, VillagerProfession::Librarian);
            vs.level = 3;
            vs.xp = 88;
            vs.workstation_pos = Some(BlockPos { x: 1, y: 64, z: 2 });
            vs.offers.push(VillagerOffer {
                trade_index: 0,
                base_cost_a_item: emerald,
                base_cost_a_count: 14,
                cost_b_item: None,
                cost_b_count: 0,
                result_item: emerald,
                result_count: 1,
                uses: 1,
                max_uses: 12,
                xp: 5,
                special_price_diff: -2,
                price_multiplier: 0.2,
                demand: 1,
                enchantment_id: Some(12),
                enchantment_level: 3,
                potion_id: Some("long_invisibility"),
                exploration_decoration: Some("monument"),
            });
            brain.villager = Some(Box::new(vs));
        }

        let crystal_eid = ow
            .entities
            .spawn_entity(
                EntityTypeId::END_CRYSTAL,
                DimensionId::Overworld,
                [0.0, 80.0, 0.0],
            )
            .map_err(|e| format!("{e:?}"))?;
        if let Some(ce) = ow.entities.get_mut(crystal_eid) {
            ce.custom_name = Some("AnchorCrystal".to_string());
            if let EntityKindState::EndCrystal(ref mut ec) = ce.kind {
                ec.beam_target = Some(BlockPos { x: 0, y: 90, z: 0 });
                ec.show_bottom = false;
            }
        }

        ow.block_entities.insert(
            furnace_pos,
            BlockEntityRecord {
                pos: furnace_pos,
                be_type: ironleaf_model::BlockEntityTypeId(28),
                nbt_payload: vec![10, 0],
            },
        );
        rt.emit_block_entity_changed(DimensionId::Overworld, furnace_pos);
        let furnace = &rt.dim_runtime(DimensionId::Overworld).block_entities[&furnace_pos];
        let timers = ironleaf_storage::region_checkpoint::parse_furnace_block_entity_nbt(
            &furnace.nbt_payload,
        )
        .ok_or("missing furnace timers")?;
        assert_eq!(
            (
                timers.cooking_time_spent,
                timers.cooking_total_time,
                timers.lit_time_remaining,
                timers.lit_total_time
            ),
            (45, 100, 120, 1600)
        );

        let cp = rt.to_checkpoint_v3(42).map_err(|e| e.to_string())?;
        use ironleaf_storage::anvil::actors::{entity_nbt, parse_entity, parse_player, player_nbt};
        for player in &cp.players {
            let root = player_nbt(player).map_err(|e| e.to_string())?;
            assert_eq!(parse_player(&root).map_err(|e| e.to_string())?, *player);
        }
        for entity in cp.dimensions.iter().flat_map(|dim| &dim.entities) {
            let root = entity_nbt(entity).map_err(|e| e.to_string())?;
            assert_eq!(parse_entity(&root).map_err(|e| e.to_string())?, *entity);
        }
        let bytes = encode_region_checkpoint_v3(&cp).map_err(|e| format!("{e:?}"))?;
        let restored = WorldRuntime::upgrade_and_restore(
            WorldRuntimeConfig {
                seed: 505,
                overworld_radius: 1,
                secondary_radius: 1,
                ..WorldRuntimeConfig::default()
            },
            &bytes,
        )
        .map_err(|e| e.to_string())?;

        assert!((restored.weather.rain_level - 0.75).abs() < 1e-4);
        assert!((restored.weather.thunder_level - 0.4).abs() < 1e-4);
        assert!(restored.dragon_fight.dragon_killed);
        assert_eq!(
            restored.dragon_fight.remaining_gateway_indices,
            vec![1, 2, 3]
        );
        assert!((restored.dragon_fight.boss_event.progress - 0.35).abs() < 1e-4);
        assert!(restored.dragon_fight.boss_event.visible);

        let r_ow = restored.dim_runtime(DimensionId::Overworld);
        assert_eq!(
            r_ow.furnaces
                .get(&furnace_pos)
                .map(|f| (f.cook_progress, f.blast_or_smoker)),
            Some((45, 1))
        );
        assert_eq!(
            r_ow.brewing_stands
                .get(&brewing_pos)
                .map(|b| (b.fuel_points, b.brew_time)),
            Some((17, 210))
        );
        assert_eq!(
            r_ow.chest_slots
                .get(&chest_pos)
                .and_then(|arr| arr[0].as_ref())
                .map(|s| s.damage),
            Some(1800)
        );
        assert_eq!(
            r_ow.small_containers
                .get(&hopper_pos)
                .and_then(|v| v.first())
                .and_then(|o| o.as_ref())
                .map(|s| (s.item, s.count)),
            Some((emerald, 9))
        );
        assert_eq!(
            r_ow.end_gateways
                .get(&gw_pos)
                .map(|g| (g.exact_teleport, g.age)),
            Some((true, 555))
        );
        let r_villager = r_ow
            .entities
            .entities()
            .iter()
            .find(|e| e.type_id == EntityTypeId::VILLAGER)
            .ok_or("missing restored villager")?;
        if let EntityKindState::Mob(ref brain) = r_villager.kind
            && let Some(ref v) = brain.villager
        {
            assert_eq!(v.level, 3);
            assert_eq!(v.xp, 88);
            assert_eq!(v.offers.len(), 1);
            assert_eq!(v.offers[0].potion_id, Some("long_invisibility"));
            assert_eq!(v.offers[0].exploration_decoration, Some("monument"));
        } else {
            return Err("villager brain missing after restore".to_string());
        }
        let r_crystal = r_ow
            .entities
            .entities()
            .iter()
            .find(|e| e.type_id == EntityTypeId::END_CRYSTAL)
            .ok_or("missing restored end crystal")?;
        assert_eq!(r_crystal.custom_name.as_deref(), Some("AnchorCrystal"));
        Ok(())
    }

    #[test]
    fn quick_craft_drag_with_minus_999_endpoints_crafts_planks_into_sticks() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 77,
            overworld_radius: 0,
            secondary_radius: 0,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;
        let uuid = [0xab; 16];
        rt.admit_or_get_player(uuid, "Crafter".to_string());
        let planks = items::item_from_name("oak_planks").ok_or("missing oak_planks")?;
        let stick = items::item_from_name("stick").ok_or("missing stick")?;
        if let Some(p) = rt.players.get_mut(&uuid) {
            p.cursor = Some(RuntimeItemStack::new(planks, 4));
        }

        let start = rt
            .click_container(uuid, 0, -999, 0, ContainerClickMode::QuickCraft, false)
            .map_err(|e| format!("{e:?}"))?;
        assert!(start.accepted);
        let add1 = rt
            .click_container(uuid, 0, 1, 1, ContainerClickMode::QuickCraft, false)
            .map_err(|e| format!("{e:?}"))?;
        assert!(add1.accepted);
        let add2 = rt
            .click_container(uuid, 0, 3, 1, ContainerClickMode::QuickCraft, false)
            .map_err(|e| format!("{e:?}"))?;
        assert!(add2.accepted);
        let end = rt
            .click_container(uuid, 0, -999, 2, ContainerClickMode::QuickCraft, false)
            .map_err(|e| format!("{e:?}"))?;
        assert!(end.accepted);

        let craft_take = rt
            .click_container(uuid, 0, 0, 0, ContainerClickMode::Pickup, false)
            .map_err(|e| format!("{e:?}"))?;
        assert!(craft_take.accepted);
        let cursor = rt
            .players
            .get(&uuid)
            .and_then(|p| p.cursor.as_ref())
            .ok_or("missing crafted sticks on cursor")?;
        assert_eq!(cursor.item, stick);
        assert_eq!(cursor.count, 4);
        Ok(())
    }

    #[test]
    fn live_combat_modifiers_shield_delay_thorns_and_totem_rescue() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 101,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;
        let att_uuid = [0x11; 16];
        let def_uuid = [0x22; 16];
        rt.admit_or_get_player(att_uuid, "Attacker".to_string());
        rt.admit_or_get_player(def_uuid, "Defender".to_string());

        let dim = DimensionId::Overworld;
        let sword = items::item_from_name("diamond_sword").ok_or("missing diamond_sword")?;
        let axe = items::item_from_name("iron_axe").ok_or("missing iron_axe")?;
        let shield = items::item_from_name("shield").ok_or("missing shield")?;
        let totem = items::item_from_name("totem_of_undying").ok_or("missing totem_of_undying")?;
        let chestplate =
            items::item_from_name("diamond_chestplate").ok_or("missing diamond_chestplate")?;
        let water = block_from_name("water")
            .and_then(default_state)
            .ok_or("missing water")?;
        let ladder = block_from_name("ladder")
            .and_then(default_state)
            .ok_or("missing ladder")?;

        // 1. Live in_water and is_climbing negate falling sprint crits
        let mob1 = rt
            .spawn_mob(dim, EntityTypeId::ZOMBIE, [5.5, 64.0, 5.5])
            .map_err(|e| format!("{e:?}"))?;
        let mob2 = rt
            .spawn_mob(dim, EntityTypeId::ZOMBIE, [5.5, 64.0, 5.5])
            .map_err(|e| format!("{e:?}"))?;
        let mob3 = rt
            .spawn_mob(dim, EntityTypeId::ZOMBIE, [5.5, 64.0, 5.5])
            .map_err(|e| format!("{e:?}"))?;
        if let Some(att) = rt.players.get_mut(&att_uuid) {
            att.slots[0] = Some(RuntimeItemStack::new(sword, 1));
            att.selected_slot = 0;
            att.position = [5.5, 64.0, 5.5];
            att.on_ground = false;
            att.fall_distance = 1.5;
            att.sprinting = false;
        }
        rt.attack_entity(att_uuid, mob1, None)
            .map_err(|e| format!("{e:?}"))?;
        let dry_hp = rt
            .dim_runtime(dim)
            .entities
            .get(mob1)
            .map(|e| e.health)
            .ok_or("missing mob1")?;

        // Step 10 ticks to recharge attack cooldown, then place attacker in water
        for _ in 0..15 {
            rt.step_tick().map_err(|e| format!("{e:?}"))?;
        }
        rt.set_block(dim, BlockPos { x: 5, y: 64, z: 5 }, water)
            .map_err(|e| format!("{e:?}"))?;
        if let Some(att) = rt.players.get_mut(&att_uuid) {
            att.on_ground = false;
            att.fall_distance = 1.5;
        }
        rt.attack_entity(att_uuid, mob2, None)
            .map_err(|e| format!("{e:?}"))?;
        let water_hp = rt
            .dim_runtime(dim)
            .entities
            .get(mob2)
            .map(|e| e.health)
            .ok_or("missing mob2")?;
        assert!(
            water_hp > dry_hp,
            "in_water must negate crit bonus: dry_hp={dry_hp}, water_hp={water_hp}"
        );

        for _ in 0..15 {
            rt.step_tick().map_err(|e| format!("{e:?}"))?;
        }
        // Neighbor updates remove a ladder without a sturdy backing block.
        rt.set_block_by_name(dim, BlockPos { x: 4, y: 64, z: 5 }, "stone")
            .map_err(|e| format!("{e:?}"))?;
        let ladder = with_property(ladder, "facing", "east").ok_or("ladder facing")?;
        rt.set_block(dim, BlockPos { x: 5, y: 64, z: 5 }, ladder)
            .map_err(|e| format!("{e:?}"))?;
        assert!(rt.is_climbing_at(dim, rt.players[&att_uuid].position));
        if let Some(att) = rt.players.get_mut(&att_uuid) {
            att.on_ground = false;
            att.fall_distance = 1.5;
        }
        rt.attack_entity(att_uuid, mob3, None)
            .map_err(|e| format!("{e:?}"))?;
        let climb_hp = rt
            .dim_runtime(dim)
            .entities
            .get(mob3)
            .map(|e| e.health)
            .ok_or("missing mob3")?;
        assert!(
            climb_hp > dry_hp,
            "is_climbing must negate crit bonus: dry_hp={dry_hp}, climb_hp={climb_hp}"
        );

        // Clear blocks at [5, 64, 5] and test defender shield 5-tick delay + Thorns + Protection
        rt.set_block(dim, BlockPos { x: 5, y: 64, z: 5 }, VanillaBlockState::AIR)
            .map_err(|e| format!("{e:?}"))?;
        let def_eid = rt
            .players
            .get(&def_uuid)
            .map(|p| p.entity_id)
            .ok_or("missing def")?;
        let mut chest = RuntimeItemStack::new(chestplate, 1);
        chest.with_enchantments(
            &[(EnchantmentId::PROTECTION, 4), (EnchantmentId::THORNS, 3)],
            false,
        );
        if let Some(def) = rt.players.get_mut(&def_uuid) {
            def.position = [5.5, 64.0, 6.5];
            def.yaw = 180.0; // facing -Z toward attacker
            def.slots[38] = Some(chest);
            def.slots[40] = Some(RuntimeItemStack::new(shield, 1));
            def.shield_blocking = true;
            def.shield_use_ticks = 0;
        }
        if let Some(att) = rt.players.get_mut(&att_uuid) {
            att.position = [5.5, 64.0, 5.5];
            att.yaw = 0.0;
            att.on_ground = true;
            att.fall_distance = 0.0;
            att.health = 20.0;
        }
        // Only 2 ticks of shield use -> NOT warmed up (< 5 ticks), so hit lands!
        rt.step_tick().map_err(|e| format!("{e:?}"))?;
        rt.step_tick().map_err(|e| format!("{e:?}"))?;
        assert!(!rt.is_player_shield_warmed_up(def_uuid));
        for _ in 0..12 {
            // Reset shield_use_ticks back to 2 after recharging cooldown to test warm-up gate directly
            if let Some(def) = rt.players.get_mut(&def_uuid) {
                def.shield_blocking = false;
            }
            rt.step_tick().map_err(|e| format!("{e:?}"))?;
        }
        if let Some(def) = rt.players.get_mut(&def_uuid) {
            def.shield_blocking = true;
            def.shield_use_ticks = 2;
        }
        rt.attack_entity(att_uuid, def_eid, None)
            .map_err(|e| format!("{e:?}"))?;
        let def_hp_unwarmed = rt
            .players
            .get(&def_uuid)
            .map(|p| p.health)
            .ok_or("missing def")?;
        assert!(
            def_hp_unwarmed < 20.0,
            "shield with < 5 use ticks must not block: hp={def_hp_unwarmed}"
        );
        // Armor + Protection IV prevented lethal damage from diamond sword
        assert!(
            def_hp_unwarmed > 15.0,
            "expected strong armor/Protection mitigation: {def_hp_unwarmed}"
        );

        // Warm up shield >= 5 ticks -> attack must be blocked, and axe disables shield
        for _ in 0..14 {
            rt.step_tick().map_err(|e| format!("{e:?}"))?;
        }
        assert!(rt.is_player_shield_warmed_up(def_uuid));
        let hp_before_block = rt.players.get(&def_uuid).map(|p| p.health).unwrap_or(0.0);
        rt.attack_entity(att_uuid, def_eid, None)
            .map_err(|e| format!("{e:?}"))?;
        let hp_after_block = rt.players.get(&def_uuid).map(|p| p.health).unwrap_or(0.0);
        assert_eq!(
            hp_after_block, hp_before_block,
            "warmed shield must block full damage"
        );
        let shield_dmg = rt
            .players
            .get(&def_uuid)
            .and_then(|p| p.slots[40].as_ref())
            .map(|s| s.damage)
            .unwrap_or(0);
        assert!(shield_dmg > 0, "blocked hit must damage shield durability");

        if let Some(att) = rt.players.get_mut(&att_uuid) {
            att.slots[0] = Some(RuntimeItemStack::new(axe, 1));
        }
        for _ in 0..16 {
            rt.step_tick().map_err(|e| format!("{e:?}"))?;
        }
        rt.attack_entity(att_uuid, def_eid, None)
            .map_err(|e| format!("{e:?}"))?;
        let disabled = rt
            .players
            .get(&def_uuid)
            .map(|p| p.shield_disable_ticks)
            .unwrap_or(0);
        assert_eq!(disabled, SHIELD_AXE_DISABLE_TICKS);

        // 2. Totem of Undying rescue + EntityEvent status 35, and Void bypass
        rt.pending_events.clear();
        if let Some(def) = rt.players.get_mut(&def_uuid) {
            def.health = 2.0;
            def.slots[40] = Some(RuntimeItemStack::new(totem, 1));
        }
        let _ = rt
            .apply_player_damage(def_uuid, 60.0, DamageKind::Generic, None)
            .map_err(|e| format!("{e:?}"))?;
        let rescued_def = rt.players.get(&def_uuid).ok_or("missing def")?;
        assert!((rescued_def.health - 1.0).abs() < 1e-4);
        assert!(rescued_def.slots[40].is_none(), "totem must be consumed");
        assert!(rescued_def.absorption > 0.0, "totem must grant Absorption");
        assert!(rescued_def.effects.has(EffectId::REGENERATION));
        assert!(rescued_def.effects.has(EffectId::FIRE_RESISTANCE));
        assert!(rt.pending_events.iter().any(|e| matches!(
            e,
            RuntimeEvent::EntityEvent {
                dimension: DimensionId::Overworld,
                entity_id,
                status: 35,
            } if *entity_id == def_eid
        )));

        if let Some(def) = rt.players.get_mut(&def_uuid) {
            def.health = 2.0;
            def.absorption = 0.0;
            def.slots[40] = Some(RuntimeItemStack::new(totem, 1));
        }
        let _ = rt
            .apply_player_damage(def_uuid, 50.0, DamageKind::Void, None)
            .map_err(|e| format!("{e:?}"))?;
        let void_def = rt.players.get(&def_uuid).ok_or("missing def")?;
        assert_eq!(void_def.health, 0.0, "void damage must bypass totem");
        assert!(
            void_def.slots[40].is_some(),
            "void damage must not consume totem"
        );
        Ok(())
    }

    #[test]
    fn scheduled_ticks_execute_fire_block_fluid_redstone_sponge_and_bulb() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 202,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;
        let ow = DimensionId::Overworld;
        let sponge = block_from_name("sponge")
            .and_then(default_state)
            .ok_or("missing sponge")?;
        let wet_sponge = block_from_name("wet_sponge")
            .and_then(default_state)
            .ok_or("missing wet_sponge")?;
        let water = block_from_name("water")
            .and_then(default_state)
            .ok_or("missing water")?;
        let soul_fire = block_from_name("soul_fire")
            .and_then(default_state)
            .ok_or("missing soul_fire")?;
        let tnt = block_from_name("tnt")
            .and_then(default_state)
            .ok_or("missing tnt")?;
        let copper_bulb = block_from_name("copper_bulb")
            .and_then(default_state)
            .ok_or("missing copper_bulb")?;
        let rs_block = block_from_name("redstone_block")
            .and_then(default_state)
            .ok_or("missing redstone_block")?;

        // Sponge absorbs adjacent water on placement
        let wpos = BlockPos { x: 2, y: 66, z: 2 };
        let spos = BlockPos { x: 3, y: 66, z: 2 };
        rt.set_block(ow, wpos, water)
            .map_err(|e| format!("{e:?}"))?;
        rt.set_block(ow, spos, sponge)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(
            rt.get_block(ow, spos).map_err(|e| format!("{e:?}"))?,
            wet_sponge
        );
        assert!(blocks::is_air(
            rt.get_block(ow, wpos).map_err(|e| format!("{e:?}"))?
        ));

        // Wet sponge dries in Nether on placement
        let nether_pos = BlockPos { x: 1, y: 64, z: 1 };
        rt.ensure_chunk(DimensionId::Nether, ChunkPos { x: 0, z: 0 })
            .map_err(|e| format!("{e:?}"))?;
        rt.set_block(DimensionId::Nether, nether_pos, wet_sponge)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(
            rt.get_block(DimensionId::Nether, nether_pos)
                .map_err(|e| format!("{e:?}"))?,
            sponge
        );

        // Unsupported soul_fire extinguishes via TickKind::Fire scheduled tick
        let fire_pos = BlockPos { x: 6, y: 70, z: 6 };
        rt.set_block(ow, fire_pos, soul_fire)
            .map_err(|e| format!("{e:?}"))?;
        rt.step_tick().map_err(|e| format!("{e:?}"))?;
        assert!(
            blocks::is_air(rt.get_block(ow, fire_pos).map_err(|e| format!("{e:?}"))?),
            "soul_fire over non-soul block must extinguish via TickKind::Fire"
        );

        // Scheduled TickKind::Block on TNT ignites it into PrimedTnt entity
        let tnt_pos = BlockPos { x: 8, y: 70, z: 8 };
        rt.set_block(ow, tnt_pos, tnt)
            .map_err(|e| format!("{e:?}"))?;
        let wt = rt.world_tick;
        schedule_tick_tracked(rt.dim_runtime_mut(ow), tnt_pos, TickKind::Block, 1, wt, 0);
        rt.step_tick().map_err(|e| format!("{e:?}"))?;
        assert!(blocks::is_air(
            rt.get_block(ow, tnt_pos).map_err(|e| format!("{e:?}"))?
        ));
        assert!(
            rt.dim_runtime(ow)
                .entities
                .entities()
                .iter()
                .any(|e| !e.removed && e.type_id == EntityTypeId::TNT)
        );

        // CopperBulb toggles lit=true on Redstone tick / neighbor signal
        let bulb_pos = BlockPos {
            x: 10,
            y: 70,
            z: 10,
        };
        rt.set_block(
            ow,
            BlockPos {
                x: 10,
                y: 70,
                z: 11,
            },
            rs_block,
        )
        .map_err(|e| format!("{e:?}"))?;
        rt.set_block(ow, bulb_pos, copper_bulb)
            .map_err(|e| format!("{e:?}"))?;
        let wt2 = rt.world_tick;
        schedule_tick_tracked(
            rt.dim_runtime_mut(ow),
            bulb_pos,
            TickKind::Redstone,
            1,
            wt2,
            0,
        );
        rt.step_tick().map_err(|e| format!("{e:?}"))?;
        let bulb_after = rt.get_block(ow, bulb_pos).map_err(|e| format!("{e:?}"))?;
        assert_eq!(get_property(bulb_after, "lit"), Some("true"));

        // Flowing water spread + get_spread_delay + waterlogged fluid tick
        let stone = block_from_name("stone")
            .and_then(default_state)
            .ok_or("missing stone")?;
        let spread_src = BlockPos {
            x: 12,
            y: 70,
            z: 12,
        };
        let spread_adj = BlockPos {
            x: 13,
            y: 70,
            z: 12,
        };
        for dx in -2..=2 {
            for dz in -2..=2 {
                rt.set_block(
                    ow,
                    BlockPos {
                        x: 12 + dx,
                        y: 69,
                        z: 12 + dz,
                    },
                    stone,
                )
                .map_err(|e| format!("{e:?}"))?;
                rt.set_block(
                    ow,
                    BlockPos {
                        x: 12 + dx,
                        y: 70,
                        z: 12 + dz,
                    },
                    VanillaBlockState::AIR,
                )
                .map_err(|e| format!("{e:?}"))?;
            }
        }
        rt.set_block(ow, spread_src, water)
            .map_err(|e| format!("{e:?}"))?;
        for _ in 0..8 {
            rt.step_tick().map_err(|e| format!("{e:?}"))?;
        }
        let adj_after = rt.get_block(ow, spread_adj).map_err(|e| format!("{e:?}"))?;
        assert!(
            fluid_at(adj_after).is_some(),
            "water must spread to neighbor"
        );

        // Waterlogged oak_slab scheduled via TickKind::Fluid emits fluid_ticks work without panic
        if let Some(slab_base) = block_from_name("oak_slab").and_then(default_state)
            && let Some(wl_slab) = with_property(slab_base, "waterlogged", "true")
        {
            let wl_pos = BlockPos { x: 4, y: 70, z: 4 };
            rt.set_block(ow, wl_pos, VanillaBlockState::AIR)
                .map_err(|e| format!("{e:?}"))?;
            rt.set_block(ow, wl_pos, wl_slab)
                .map_err(|e| format!("{e:?}"))?;
            let wt3 = rt.world_tick;
            schedule_tick_tracked(
                rt.dim_runtime_mut(ow),
                wl_pos,
                TickKind::Fluid(FluidId::WATER),
                1,
                wt3,
                0,
            );
            let rep = rt.step_tick().map_err(|e| format!("{e:?}"))?;
            assert!(rep.scheduled_ticks >= 1);
        }
        Ok(())
    }

    #[test]
    fn il3x_persistence_roundtrips_nonempty_ticks_redstone_ground_item_components_and_dragon_ticks()
    -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 303,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;
        let ow = DimensionId::Overworld;
        let uuid = [0x33; 16];
        rt.admit_or_get_player(uuid, "Saver".to_string());

        let tnt = block_from_name("tnt")
            .and_then(default_state)
            .ok_or("missing tnt")?;
        let water = block_from_name("water")
            .and_then(default_state)
            .ok_or("missing water")?;
        let repeater = block_from_name("repeater")
            .and_then(default_state)
            .ok_or("missing repeater")?;
        let torch = block_from_name("redstone_torch")
            .and_then(default_state)
            .ok_or("missing redstone_torch")?;
        let rs_block = block_from_name("redstone_block")
            .and_then(default_state)
            .ok_or("missing redstone_block")?;
        let piston = block_from_name("piston")
            .and_then(default_state)
            .ok_or("missing piston")?;

        let stone = block_from_name("stone")
            .and_then(default_state)
            .ok_or("missing stone")?;
        let stone_button = block_from_name("stone_button")
            .and_then(default_state)
            .and_then(|s| with_property(s, "face", "floor").or(Some(s)))
            .ok_or("missing stone_button")?;

        let tnt_pos = BlockPos { x: 2, y: 70, z: 2 };
        let fluid_pos = BlockPos { x: 3, y: 70, z: 2 };
        let btn_pos = BlockPos { x: 5, y: 70, z: 5 };
        let torch_pos = BlockPos { x: 7, y: 70, z: 7 };
        let pis_pos = BlockPos { x: 9, y: 70, z: 9 };

        rt.set_block(ow, BlockPos { x: 2, y: 69, z: 2 }, stone)
            .map_err(|e| format!("{e:?}"))?;
        rt.set_block(ow, tnt_pos, tnt)
            .map_err(|e| format!("{e:?}"))?;
        rt.set_block(ow, BlockPos { x: 5, y: 69, z: 5 }, stone)
            .map_err(|e| format!("{e:?}"))?;
        rt.set_block(ow, btn_pos, stone_button)
            .map_err(|e| format!("{e:?}"))?;
        rt.set_block(ow, BlockPos { x: 6, y: 70, z: 5 }, rs_block)
            .map_err(|e| format!("{e:?}"))?;
        // An unsupported repeater breaks and creates a second ground item.
        rt.set_block(ow, BlockPos { x: 6, y: 69, z: 6 }, stone)
            .map_err(|e| format!("{e:?}"))?;
        rt.set_block(ow, BlockPos { x: 6, y: 70, z: 6 }, repeater)
            .map_err(|e| format!("{e:?}"))?;
        rt.set_block(ow, BlockPos { x: 7, y: 69, z: 7 }, stone)
            .map_err(|e| format!("{e:?}"))?;
        rt.set_block(ow, torch_pos, torch)
            .map_err(|e| format!("{e:?}"))?;
        rt.set_block(ow, BlockPos { x: 9, y: 70, z: 8 }, rs_block)
            .map_err(|e| format!("{e:?}"))?;
        rt.set_block(ow, pis_pos, piston)
            .map_err(|e| format!("{e:?}"))?;

        let wt = rt.world_tick;
        schedule_tick_tracked(rt.dim_runtime_mut(ow), tnt_pos, TickKind::Block, 3, wt, 0);
        rt.set_block(ow, fluid_pos, water)
            .map_err(|e| format!("{e:?}"))?;
        let _ = rt
            .dim_runtime_mut(ow)
            .fluid_queue
            .schedule(fluid_pos, FluidId::WATER, 4, wt, 0);
        let pressed = rt
            .interact_block_with_face(uuid, btn_pos, None, CardinalDirection::Up)
            .map_err(|e| format!("{e:?}"))?;
        assert!(pressed, "stone_button press must be handled");
        assert!(
            rt.dim_runtime(ow).redstone.pending_ticks_len() > 0,
            "button press must queue redstone tick"
        );

        let diamond_sword = items::item_from_name("diamond_sword").ok_or("missing sword")?;
        let mut relic = RuntimeItemStack::new(diamond_sword, 1);
        relic.damage = 12;
        relic.with_custom_name(Some("Relic"));
        relic.with_enchantments(&[(EnchantmentId::SHARPNESS, 5)], false);
        let drop_eid = rt
            .spawn_item_stack_entity(ow, [4.5, 65.0, 4.5], relic)
            .map_err(|e| format!("{e:?}"))?;
        let snap_before = rt.entity_snapshot(ow, drop_eid).ok_or("missing snap")?;
        assert!(snap_before.encoded_metadata.len() > 8);

        let mut d = EnderDragonState::new(7001, [0.0, 80.0, 0.0], 123);
        d.tick_count = 432;
        d.phase_ticks = 432;
        rt.dragon_fight.dragon = Some(d);
        rt.dragon_arena_initialized = true;

        let cp = rt.to_checkpoint_v3(77).map_err(|e| e.to_string())?;
        let ow_data = cp
            .dimensions
            .iter()
            .find(|d| d.dimension_key == "minecraft:overworld")
            .ok_or("missing ow")?;
        assert!(!ow_data.scheduled_ticks.is_empty(), "scheduled_ticks empty");
        assert!(!ow_data.fluid_ticks.is_empty(), "fluid_ticks empty");
        assert!(
            !ow_data.redstone.pending_ticks.is_empty(),
            "redstone.pending_ticks empty"
        );
        assert!(
            !ow_data.redstone.torch_toggles.is_empty(),
            "redstone.torch_toggles empty"
        );
        assert!(ow_data.ground.entries.is_empty());
        assert_eq!(
            ow_data
                .entities
                .iter()
                .filter(|e| e.type_id == EntityTypeId::ITEM.0)
                .count(),
            1
        );
        // Old V3 snapshots mirrored this entity in a second, lossy list.
        let mut cp = cp;
        cp.dimensions[0].ground.next_id = 2;
        cp.dimensions[0].ground.entries.push(
            ironleaf_storage::region_checkpoint::StoredRegionGroundItem {
                id: 1,
                position: BlockPos { x: 4, y: 65, z: 4 },
                stack: ironleaf_storage::actors::StoredStack {
                    item: diamond_sword.0,
                    count: 1,
                    wear: None,
                },
                available_at: 0,
            },
        );

        let bytes = encode_region_checkpoint_v3(&cp).map_err(|e| format!("{e:?}"))?;
        let restored = WorldRuntime::upgrade_and_restore(
            WorldRuntimeConfig {
                seed: 303,
                overworld_radius: 1,
                secondary_radius: 1,
                ..WorldRuntimeConfig::default()
            },
            &bytes,
        )
        .map_err(|e| e.to_string())?;
        assert_eq!(restored.dragon_tick_count(), Some(432));

        let r_ow = restored.dim_runtime(ow);
        let item_count = r_ow
            .entities
            .entities()
            .iter()
            .filter(|e| !e.removed && e.type_id == EntityTypeId::ITEM)
            .count();
        assert_eq!(
            item_count, 1,
            "ground entries must not duplicate Item entities"
        );
        let restored_item_eid = r_ow
            .entities
            .entities()
            .iter()
            .find(|e| !e.removed && e.type_id == EntityTypeId::ITEM)
            .map(|e| e.id)
            .ok_or("missing restored item")?;
        let restored_stack = r_ow
            .dropped_stacks
            .get(&restored_item_eid)
            .ok_or("missing restored dropped_stack")?;
        assert_eq!(restored_stack.damage, 12);
        assert_eq!(restored_stack.custom_name_text().as_deref(), Some("Relic"));
        Ok(())
    }

    #[test]
    fn closing_transient_utility_menus_returns_only_inputs_to_inventory_or_drops()
    -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 404,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;
        let uuid = [0x44; 16];
        rt.admit_or_get_player(uuid, "MenuUser".to_string());
        let dim = DimensionId::Overworld;
        let iron = items::item_from_name("iron_ingot").ok_or("missing iron_ingot")?;
        let gold = items::item_from_name("gold_ingot").ok_or("missing gold_ingot")?;
        let diamond = items::item_from_name("diamond").ok_or("missing diamond")?;
        let bedrock_item = items::item_from_name("bedrock").ok_or("missing bedrock")?;

        let cases: &[(&str, usize, usize)] = &[
            ("anvil", 2, 2),
            ("grindstone", 2, 2),
            ("stonecutter", 1, 1),
            ("smithing_table", 3, 3),
            ("enchanting_table", 2, 2),
        ];
        let stone = block_from_name("stone")
            .and_then(default_state)
            .ok_or("missing stone")?;
        for &(block_name_str, input_count, output_idx) in cases {
            if let Some(p) = rt.players.get_mut(&uuid) {
                p.slots = std::array::from_fn(|_| None);
            }
            let pos = BlockPos { x: 2, y: 65, z: 2 };
            rt.set_block(dim, BlockPos { x: 2, y: 64, z: 2 }, stone)
                .map_err(|e| format!("{e:?}"))?;
            let st = block_from_name(block_name_str)
                .and_then(default_state)
                .ok_or(block_name_str)?;
            rt.set_block(dim, pos, st).map_err(|e| format!("{e:?}"))?;
            let opened = rt
                .open_block_container(uuid, pos)
                .map_err(|e| format!("{e:?}"))?;
            assert!(opened.is_some(), "{block_name_str} failed to open");
            if let Some(sess) = rt.player_menus.get_mut(&uuid) {
                for i in 0..input_count {
                    sess.temp_slots[i] = Some(RuntimeItemStack::new(iron, 1));
                }
                if output_idx < sess.temp_slots.len() {
                    // Derived output preview slot must NEVER be duplicated into player inventory on close
                    sess.temp_slots[output_idx] = Some(RuntimeItemStack::new(bedrock_item, 1));
                }
            }
            let _ = rt.close_container(uuid);
            let p = rt.players.get(&uuid).ok_or("missing player")?;
            let iron_total: u32 = p
                .slots
                .iter()
                .flatten()
                .filter(|s| s.item == iron)
                .map(|s| u32::from(s.count))
                .sum();
            let bedrock_total: u32 = p
                .slots
                .iter()
                .flatten()
                .filter(|s| s.item == bedrock_item)
                .map(|s| u32::from(s.count))
                .sum();
            assert_eq!(
                iron_total,
                u32::try_from(input_count).unwrap_or(0),
                "{block_name_str} must return all input slots"
            );
            assert_eq!(
                bedrock_total, 0,
                "{block_name_str} must NOT return derived preview slot"
            );
        }

        // Merchant close safety
        if let Some(p) = rt.players.get_mut(&uuid) {
            p.slots = std::array::from_fn(|_| None);
        }
        let v_eid = rt
            .spawn_mob(dim, EntityTypeId::VILLAGER, [3.5, 64.0, 3.5])
            .map_err(|e| format!("{e:?}"))?;
        if let Some(ve) = rt.dim_runtime_mut(dim).entities.get_mut(v_eid)
            && let EntityKindState::Mob(ref mut brain) = ve.kind
        {
            let mut vs = VillagerState::new(VillagerBiomeType::Plains, VillagerProfession::Farmer);
            vs.offers.push(VillagerOffer {
                trade_index: 0,
                base_cost_a_item: gold,
                base_cost_a_count: 1,
                cost_b_item: None,
                cost_b_count: 0,
                result_item: diamond,
                result_count: 1,
                uses: 0,
                max_uses: 16,
                xp: 2,
                special_price_diff: 0,
                price_multiplier: 0.05,
                demand: 0,
                enchantment_id: None,
                enchantment_level: 0,
                potion_id: None,
                exploration_decoration: None,
            });
            brain.villager = Some(Box::new(vs));
        }
        let opened_merch = rt
            .interact_with_entity(uuid, v_eid, None)
            .map_err(|e| format!("{e:?}"))?;
        assert!(opened_merch && rt.player_menus.contains_key(&uuid));
        if let Some(sess) = rt.player_menus.get_mut(&uuid) {
            sess.temp_slots[0] = Some(RuntimeItemStack::new(gold, 2));
            sess.temp_slots[2] = Some(RuntimeItemStack::new(bedrock_item, 1));
        }
        let _ = rt.close_container(uuid);
        let p_after_merch = rt.players.get(&uuid).ok_or("missing player")?;
        assert_eq!(
            p_after_merch
                .slots
                .iter()
                .flatten()
                .filter(|s| s.item == gold)
                .map(|s| u32::from(s.count))
                .sum::<u32>(),
            2
        );
        assert_eq!(
            p_after_merch
                .slots
                .iter()
                .flatten()
                .filter(|s| s.item == bedrock_item)
                .count(),
            0
        );

        // Full inventory drops crafting grid items as ItemEntity
        let cpos = BlockPos { x: 4, y: 65, z: 4 };
        let ctable = block_from_name("crafting_table")
            .and_then(default_state)
            .ok_or("missing crafting_table")?;
        rt.set_block(dim, cpos, ctable)
            .map_err(|e| format!("{e:?}"))?;
        if let Some(p) = rt.players.get_mut(&uuid) {
            for idx in 0..36 {
                p.slots[idx] = Some(RuntimeItemStack::new(iron, 64));
            }
        }
        let _ = rt
            .open_block_container(uuid, cpos)
            .map_err(|e| format!("{e:?}"))?;
        if let Some(sess) = rt.player_menus.get_mut(&uuid) {
            sess.craft_slots[0] = Some(RuntimeItemStack::new(diamond, 3));
        }
        let _ = rt.close_container(uuid);
        let dropped_diamond = rt.dim_runtime(dim).entities.entities().iter().any(|e| {
            !e.removed
                && matches!(e.kind, EntityKindState::Item(ref it) if it.item == diamond && it.count == 3)
        });
        assert!(
            dropped_diamond,
            "full inventory must drop crafting leftover as ItemEntity"
        );
        Ok(())
    }

    #[test]
    fn entities_villagers_gossip_hero_discount_cramming_and_player_metadata_15_to_20()
    -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 505,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;
        let uuid = [0x55; 16];
        rt.admit_or_get_player(uuid, "VillagerFriend".to_string());
        let dim = DimensionId::Overworld;
        let emerald = items::item_from_name("emerald").ok_or("missing emerald")?;

        // Villager gossip 24000-tick decay + Hero of the Village discount
        let v_eid = rt
            .spawn_mob(dim, EntityTypeId::VILLAGER, [6.5, 64.0, 6.5])
            .map_err(|e| format!("{e:?}"))?;
        if let Some(ve) = rt.dim_runtime_mut(dim).entities.get_mut(v_eid)
            && let EntityKindState::Mob(ref mut brain) = ve.kind
        {
            let mut vs = VillagerState::new(VillagerBiomeType::Plains, VillagerProfession::Farmer);
            vs.offers.push(VillagerOffer {
                trade_index: 0,
                base_cost_a_item: emerald,
                base_cost_a_count: 20,
                cost_b_item: None,
                cost_b_count: 0,
                result_item: emerald,
                result_count: 1,
                uses: 0,
                max_uses: 16,
                xp: 2,
                special_price_diff: 0,
                price_multiplier: 0.2,
                demand: 0,
                enchantment_id: None,
                enchantment_level: 0,
                potion_id: None,
                exploration_decoration: None,
            });
            vs.gossips.push(GossipRecord {
                target_uuid: uuid,
                kind: GossipKind::MinorPositive,
                value: 25,
            });
            brain.villager = Some(Box::new(vs));
        }

        if let Some(p) = rt.players.get_mut(&uuid) {
            p.effects
                .apply(ActiveEffect::new(EffectId::HERO_OF_THE_VILLAGE, 400, 1));
        }
        let _ = rt
            .interact_with_entity(uuid, v_eid, None)
            .map_err(|e| format!("{e:?}"))?;
        let price_diff = rt
            .dim_runtime(dim)
            .entities
            .get(v_eid)
            .and_then(|e| match e.kind {
                EntityKindState::Mob(ref b) => {
                    b.villager.as_ref().map(|v| v.offers[0].special_price_diff)
                }
                _ => None,
            })
            .unwrap_or(0);
        assert!(
            price_diff < 0,
            "Hero of the Village must discount trade: diff={price_diff}"
        );

        // Cross world_tick 24000 to verify gossip decay fires
        rt.world_tick = 23_999;
        rt.step_tick().map_err(|e| format!("{e:?}"))?;
        let gossip_val = rt
            .dim_runtime(dim)
            .entities
            .get(v_eid)
            .and_then(|e| match e.kind {
                EntityKindState::Mob(ref b) => b
                    .villager
                    .as_ref()
                    .and_then(|v| v.gossips.first().map(|g| g.value)),
                _ => None,
            })
            .unwrap_or(25);
        assert!(
            gossip_val < 25,
            "gossip must decay at 24000t boundary: val={gossip_val}"
        );

        // Entity cramming (> 24 entities on same spot)
        let mut cow_ids = Vec::new();
        for _ in 0..26 {
            let cid = rt
                .spawn_mob(dim, EntityTypeId::COW, [12.5, 64.0, 12.5])
                .map_err(|e| format!("{e:?}"))?;
            cow_ids.push(cid);
        }
        rt.step_tick().map_err(|e| format!("{e:?}"))?;
        let crammed = cow_ids.iter().any(|&cid| {
            rt.dim_runtime(dim)
                .entities
                .get(cid)
                .is_some_and(|e| e.health < e.max_health)
        });
        assert!(crammed, "26 stacked cows must incur entity cramming damage");

        // Player metadata indices 15..=20
        if let Some(p) = rt.players.get_mut(&uuid) {
            p.main_hand_right = false;
            p.skin_customisation = 0x7F;
            p.absorption = 4.0;
            p.score = 99;
            p.shoulder_left = Some(12);
            p.shoulder_right = Some(34);
        }
        rt.step_tick().map_err(|e| format!("{e:?}"))?;
        let peid = rt
            .players
            .get(&uuid)
            .map(|p| p.entity_id)
            .ok_or("missing p")?;
        let ent = rt
            .dim_runtime(dim)
            .entities
            .get(peid)
            .ok_or("missing player entity")?;
        for idx in 15..=20 {
            assert!(
                ent.data.get(idx).is_some(),
                "player metadata index {idx} must be populated"
            );
        }
        assert!(
            rt.player_metadata_bytes(uuid, false)
                .is_some_and(|b| b.len() > 10)
        );
        Ok(())
    }

    #[test]
    fn step_tick_preserves_mob_inflicted_damage_on_player_entity() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 606,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;
        let uuid = [0x66; 16];
        rt.admit_or_get_player(uuid, "MobTarget".to_string());
        rt.day_time = 18_000;
        let dim = DimensionId::Overworld;
        let ppos = rt
            .players
            .get(&uuid)
            .map(|p| p.position)
            .ok_or("missing player")?;
        let stone = block_from_name("stone")
            .and_then(default_state)
            .ok_or("missing stone")?;
        let by = ppos[1].floor() as i32;
        for dx in -1..=2 {
            let bx = ppos[0].floor() as i32 + dx;
            let bz = ppos[2].floor() as i32;
            rt.set_block(
                dim,
                BlockPos {
                    x: bx,
                    y: by - 1,
                    z: bz,
                },
                stone,
            )
            .map_err(|e| format!("{e:?}"))?;
            for dy in [0, 1] {
                rt.set_block(
                    dim,
                    BlockPos {
                        x: bx,
                        y: by + dy,
                        z: bz,
                    },
                    VanillaBlockState::AIR,
                )
                .map_err(|e| format!("{e:?}"))?;
            }
        }
        let _zombie = rt
            .spawn_mob(dim, EntityTypeId::ZOMBIE, [ppos[0] + 0.8, ppos[1], ppos[2]])
            .map_err(|e| format!("{e:?}"))?;
        for _ in 0..5 {
            rt.step_tick().map_err(|e| format!("{e:?}"))?;
        }
        let p = rt.players.get(&uuid).ok_or("missing player")?;
        let ent = rt
            .dim_runtime(dim)
            .entities
            .get(p.entity_id)
            .ok_or("missing player entity")?;
        assert!(
            ent.health < p.health,
            "mob damage on player entity must not be wiped by sync_player_entity_metadata: ent_health={}, p_health={}",
            ent.health,
            p.health
        );
        assert!(
            matches!(ent.data.get(data_idx::HEALTH), Some(EntityDataValue::Float(h)) if (*h - ent.health).abs() < 1e-4),
            "player entity HEALTH metadata must match damaged ent.health={}",
            ent.health
        );
        Ok(())
    }

    #[test]
    fn gamerules_all_59_keys_defaults_and_runtime_enforcement() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 707,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;

        let pairs = rt.all_gamerule_pairs();
        assert_eq!(pairs.len(), 59, "must expose all 59 MC 26.3 gamerules");
        assert_eq!(rt.get_gamerule("advance_time").as_deref(), Some("true"));
        assert_eq!(
            rt.get_gamerule("do_daylight_cycle").as_deref(),
            Some("true")
        );
        assert_eq!(
            rt.get_gamerule("players_sleeping_percentage").as_deref(),
            Some("100")
        );
        assert_eq!(
            rt.get_gamerule("max_block_modifications").as_deref(),
            Some("32768")
        );
        assert_eq!(
            rt.get_gamerule("immediate_respawn").as_deref(),
            Some("false")
        );
        assert!(
            rt.set_gamerule("max_snow_accumulation_height", "9")
                .is_err()
        );
        assert!(rt.set_gamerule("pvp", "not_a_bool").is_err());

        // do_daylight_cycle / advance_time = false freezes day_time
        let day_before = rt.day_time;
        rt.set_gamerule("do_daylight_cycle", "false")?;
        rt.step_tick().map_err(|e| format!("{e:?}"))?;
        assert_eq!(
            rt.day_time, day_before,
            "day_time must not advance when advance_time=false"
        );

        // do_weather_cycle / advance_weather = false freezes weather timer
        rt.set_weather_state(true, false, 10);
        rt.set_gamerule("do_weather_cycle", "false")?;
        let rain_t_before = rt.weather.rain_time;
        rt.step_tick().map_err(|e| format!("{e:?}"))?;
        assert_eq!(rt.weather.rain_time, rain_t_before);

        // pvp = false blocks player-vs-player damage
        let p1 = [0xA1; 16];
        let p2 = [0xA2; 16];
        rt.admit_or_get_player(p1, "Alice".to_owned());
        let p2_eid = rt.admit_or_get_player(p2, "Bob".to_owned()).entity_id;
        rt.set_gamerule("pvp", "false")?;
        assert!(
            !rt.attack_entity(p1, p2_eid, Some(5.0))
                .map_err(|e| format!("{e:?}"))?
        );
        assert_eq!(rt.players.get(&p2).map(|p| p.health), Some(20.0));
        rt.set_gamerule("pvp", "true")?;
        assert!(
            rt.attack_entity(p1, p2_eid, Some(5.0))
                .map_err(|e| format!("{e:?}"))?
        );
        assert_eq!(rt.players.get(&p2).map(|p| p.health), Some(15.0));

        // fall_damage / drowning_damage / fire_damage / natural_regeneration gating
        rt.set_gamerule("fall_damage", "false")?;
        assert_eq!(
            rt.apply_player_damage(p2, 6.0, DamageKind::Fall, None)
                .map_err(|e| format!("{e:?}"))?,
            0.0
        );
        rt.set_gamerule("drowning_damage", "false")?;
        assert_eq!(
            rt.apply_player_damage(p2, 2.0, DamageKind::Drown, None)
                .map_err(|e| format!("{e:?}"))?,
            0.0
        );
        rt.set_gamerule("fire_damage", "false")?;
        assert_eq!(
            rt.apply_player_damage(p2, 4.0, DamageKind::Fire, None)
                .map_err(|e| format!("{e:?}"))?,
            0.0
        );
        rt.set_gamerule("natural_regeneration", "false")?;
        for _ in 0..12 {
            rt.step_tick().map_err(|e| format!("{e:?}"))?;
        }
        assert_eq!(
            rt.players.get(&p2).map(|p| p.health),
            Some(15.0),
            "natural_regeneration=false must suppress food healing"
        );

        // players_sleeping_percentage
        let bed = block_from_name("red_bed")
            .and_then(default_state)
            .ok_or("missing red_bed")?;
        let bed_pos = BlockPos { x: 4, y: 65, z: 4 };
        rt.set_block(DimensionId::Overworld, bed_pos, bed)
            .map_err(|e| format!("{e:?}"))?;
        rt.day_time = 15_000;
        rt.set_gamerule("players_sleeping_percentage", "100")?;
        let slept = rt
            .interact_block(p1, bed_pos, None)
            .map_err(|e| format!("{e:?}"))?;
        assert!(slept);
        assert_eq!(
            rt.day_time, 15_000,
            "1/2 players sleeping must not skip night at 100%"
        );
        rt.set_gamerule("players_sleeping_percentage", "50")?;
        let bed2_pos = BlockPos { x: 7, y: 65, z: 4 };
        rt.set_block(DimensionId::Overworld, bed2_pos, bed)
            .map_err(|e| format!("{e:?}"))?;
        let _ = rt.stop_player_sleeping(p1);
        let _ = rt
            .interact_block(p1, bed_pos, None)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(
            rt.day_time, 24_000,
            "1/2 players sleeping must skip night at 50%"
        );

        // immediate_respawn = true defers respawn until host calls respawn_player
        rt.set_gamerule("keep_inventory", "true")?;
        assert!(rt.keep_inventory());
        rt.set_gamerule("immediate_respawn", "true")?;
        rt.handle_player_death(p2).map_err(|e| format!("{e:?}"))?;
        assert_eq!(rt.players.get(&p2).map(|p| p.health), Some(0.0));
        assert_eq!(
            rt.players.get(&p2).map(|p| p.waiting_for_respawn),
            Some(true)
        );
        let _ = rt.respawn_player(p2).map_err(|e| format!("{e:?}"))?;
        assert_eq!(rt.players.get(&p2).map(|p| p.health), Some(20.0));
        assert_eq!(
            rt.players.get(&p2).map(|p| p.waiting_for_respawn),
            Some(false)
        );
        Ok(())
    }

    #[test]
    fn movement_anticheat_client_load_exhaustion_hazards_and_pose() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 708,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;
        let puuid = [0xB1; 16];
        rt.admit_or_get_player(puuid, "Mover".to_owned());
        let dim = DimensionId::Overworld;
        let air = VanillaBlockState::AIR;
        let stone = block_from_name("stone")
            .and_then(default_state)
            .ok_or("missing stone")?;

        // Clear a safe chamber around (0, 64..=69, 0)
        for y in 63..=75 {
            for z in -4..=4 {
                for x in -4..=12 {
                    let st = if y == 63 { stone } else { air };
                    rt.set_block(dim, BlockPos { x, y, z }, st)
                        .map_err(|e| format!("{e:?}"))?;
                }
            }
        }
        rt.update_player_movement(puuid, [0.5, 64.0, 0.5], 0.0, 0.0, true, None, None);

        // Before client loaded, move is rejected without rubber-band; after 60 ticks it auto-loads
        assert!(!rt.players.get(&puuid).is_some_and(|p| p.has_client_loaded));
        let pre =
            rt.validate_and_apply_player_move(puuid, [1.0, 64.0, 0.5], 0.0, 0.0, true, None, None);
        assert!(!pre.accepted);
        for _ in 0..60 {
            rt.step_tick().map_err(|e| format!("{e:?}"))?;
        }
        assert!(rt.players.get(&puuid).is_some_and(|p| p.has_client_loaded));

        // NaN rejection + coordinate clamping
        let nan_out = rt.validate_and_apply_player_move(
            puuid,
            [f64::NAN, 64.0, 0.5],
            0.0,
            0.0,
            true,
            None,
            None,
        );
        assert!(!nan_out.accepted && nan_out.rubber_band.is_some());

        // Speed cap: > 100 blocks^2/tick rejected
        let fast =
            rt.validate_and_apply_player_move(puuid, [20.0, 64.0, 0.5], 0.0, 0.0, true, None, None);
        assert!(!fast.accepted && fast.rubber_band.is_some());

        // Solid-block AABB collision rubber-band
        rt.set_block(dim, BlockPos { x: 2, y: 64, z: 0 }, stone)
            .map_err(|e| format!("{e:?}"))?;
        rt.set_block(dim, BlockPos { x: 2, y: 65, z: 0 }, stone)
            .map_err(|e| format!("{e:?}"))?;
        let wall =
            rt.validate_and_apply_player_move(puuid, [2.5, 64.0, 0.5], 0.0, 0.0, true, None, None);
        assert!(!wall.accepted && wall.rubber_band.is_some());

        // Sprint exhaustion (0.1/m), sprint-jump (0.2), crouch pose (1.27), client_tick_end
        let ok_sprint = rt.validate_and_apply_player_move(
            puuid,
            [1.5, 64.0, 0.5],
            0.0,
            0.0,
            true,
            Some(false),
            Some(true),
        );
        assert!(ok_sprint.accepted);
        let p_after = rt.players.get(&puuid).ok_or("missing player")?;
        assert!(p_after.received_position_this_tick);
        assert!((p_after.exhaustion - 0.1).abs() < 1e-4);
        assert!((p_after.eye_height - 1.62).abs() < 1e-4);

        let jump = rt.validate_and_apply_player_move(
            puuid,
            [1.5, 64.42, 0.5],
            0.0,
            0.0,
            false,
            Some(false),
            Some(true),
        );
        assert!(jump.accepted);
        let ex_after_jump = rt.players.get(&puuid).map_or(0.0, |p| p.exhaustion);
        assert!((ex_after_jump - 0.3).abs() < 1e-4);

        rt.on_client_tick_end(puuid);
        assert!(
            !rt.players
                .get(&puuid)
                .is_some_and(|p| p.received_position_this_tick)
        );

        // Crouching eye height 1.27 & Elytra fall-flying 0.4
        let _ = rt.validate_and_apply_player_move(
            puuid,
            [1.5, 64.0, 0.5],
            0.0,
            0.0,
            true,
            Some(true),
            Some(false),
        );
        assert!((rt.players.get(&puuid).map_or(0.0, |p| p.eye_height) - 1.27).abs() < 1e-4);
        let elytra = items::item_from_name("elytra").ok_or("missing elytra")?;
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.slots[38] = Some(RuntimeItemStack::new(elytra, 1));
            p.on_ground = false;
        }
        assert!(
            rt.set_player_fall_flying(puuid, true)
                .map_err(|e| format!("{e:?}"))?
        );
        assert!((rt.players.get(&puuid).map_or(0.0, |p| p.eye_height) - 0.4).abs() < 1e-4);
        assert!(
            !rt.set_player_fall_flying(puuid, false)
                .map_err(|e| format!("{e:?}"))?
        );

        // Anti-fly kick (> 80 ticks floating in air)
        rt.update_player_movement(
            puuid,
            [0.5, 72.0, 0.5],
            0.0,
            0.0,
            false,
            Some(false),
            Some(false),
        );
        let mut kicked = false;
        for _ in 0..82 {
            let out = rt.validate_and_apply_player_move(
                puuid,
                [0.5, 72.0, 0.5],
                0.0,
                0.0,
                false,
                None,
                None,
            );
            if out.kick_flying {
                kicked = true;
                break;
            }
        }
        assert!(
            kicked,
            "hovering > 80 ticks without allow_flight must trigger kick_flying"
        );

        // Powder snow freeze ticks (140 -> 1.0 dmg per 40t) and leather armor immunity
        let psnow = block_from_name("powder_snow")
            .and_then(default_state)
            .ok_or("missing powder_snow")?;
        rt.set_block(dim, BlockPos { x: 0, y: 64, z: 0 }, psnow)
            .map_err(|e| format!("{e:?}"))?;
        rt.update_player_movement(puuid, [0.5, 64.0, 0.5], 0.0, 0.0, true, None, None);
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.health = 20.0;
            p.freeze_ticks = 139;
        }
        rt.world_tick = 39;
        rt.step_tick().map_err(|e| format!("{e:?}"))?;
        assert_eq!(rt.players.get(&puuid).map(|p| p.freeze_ticks), Some(140));
        assert_eq!(rt.players.get(&puuid).map(|p| p.health), Some(19.0));

        // Lava hazard (4.0 dmg + 300t fire)
        let lava = block_from_name("lava")
            .and_then(default_state)
            .ok_or("missing lava")?;
        rt.set_block(dim, BlockPos { x: 0, y: 64, z: 0 }, lava)
            .map_err(|e| format!("{e:?}"))?;
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.health = 20.0;
            p.invulnerable_ticks = 0;
        }
        rt.step_tick().map_err(|e| format!("{e:?}"))?;
        let p_lava = rt.players.get(&puuid).ok_or("missing player")?;
        assert!(p_lava.health <= 16.0);
        assert!(p_lava.fire_ticks >= 299);
        Ok(())
    }

    #[test]
    fn item_cooldowns_and_player_attributes() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 709,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;
        let puuid = [0xC1; 16];
        rt.admit_or_get_player(puuid, "AttrPlayer".to_owned());

        let pearl = items::item_from_name("ender_pearl").ok_or("missing ender_pearl")?;
        let chorus = items::item_from_name("chorus_fruit").ok_or("missing chorus_fruit")?;
        let shield = items::item_from_name("shield").ok_or("missing shield")?;
        let wind = items::item_from_name("wind_charge").ok_or("missing wind_charge")?;
        let horn = items::item_from_name("goat_horn").ok_or("missing goat_horn")?;

        assert_eq!(
            rt.trigger_default_item_cooldown(puuid, pearl)
                .map_err(|e| format!("{e:?}"))?,
            20
        );
        assert_eq!(
            rt.trigger_default_item_cooldown(puuid, chorus)
                .map_err(|e| format!("{e:?}"))?,
            20
        );
        assert_eq!(
            rt.trigger_default_item_cooldown(puuid, shield)
                .map_err(|e| format!("{e:?}"))?,
            100
        );
        assert_eq!(
            rt.trigger_default_item_cooldown(puuid, wind)
                .map_err(|e| format!("{e:?}"))?,
            10
        );
        assert_eq!(
            rt.trigger_default_item_cooldown(puuid, horn)
                .map_err(|e| format!("{e:?}"))?,
            140
        );
        assert!(rt.is_item_on_cooldown(puuid, "ender_pearl"));
        assert!(rt.is_item_on_cooldown(puuid, "goat_horn"));
        let start_notes = rt.drain_cooldown_notifications();
        assert_eq!(start_notes.len(), 5);

        for _ in 0..20 {
            rt.step_tick().map_err(|e| format!("{e:?}"))?;
        }
        assert!(!rt.is_item_on_cooldown(puuid, "wind_charge"));
        assert!(!rt.is_item_on_cooldown(puuid, "ender_pearl"));
        assert!(rt.is_item_on_cooldown(puuid, "shield"));
        let exp_notes = rt.drain_cooldown_notifications();
        assert!(
            exp_notes
                .iter()
                .any(|n| n.cooldown_group == "minecraft:ender_pearl" && n.duration_ticks == 0)
        );

        // Attributes: armor + Speed + Strength + HealthBoost + Haste + MiningFatigue
        let helm = items::item_from_name("diamond_helmet").ok_or("missing diamond_helmet")?;
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.slots[39] = Some(RuntimeItemStack::new(helm, 1));
        }
        rt.apply_status_effect_by_name(puuid, "speed", 200, 1, false, true)
            .map_err(|e| format!("{e:?}"))?;
        rt.apply_status_effect_by_name(puuid, "strength", 200, 0, false, true)
            .map_err(|e| format!("{e:?}"))?;
        rt.apply_status_effect_by_name(puuid, "health_boost", 200, 0, false, true)
            .map_err(|e| format!("{e:?}"))?;
        rt.apply_status_effect_by_name(puuid, "haste", 200, 0, false, true)
            .map_err(|e| format!("{e:?}"))?;
        rt.apply_status_effect_by_name(puuid, "mining_fatigue", 200, 0, false, true)
            .map_err(|e| format!("{e:?}"))?;

        let attrs = rt
            .compute_player_attributes(puuid)
            .map_err(|e| format!("{e:?}"))?;
        let find_attr = |id: i32| attrs.iter().find(|a| a.attribute_id == id);
        assert!(find_attr(1).is_some_and(|a| {
            a.modifiers
                .iter()
                .any(|m| m.id == "minecraft:armor.helmet" && m.amount == 3.0)
        }));
        assert!(find_attr(2).is_some_and(|a| {
            a.modifiers
                .iter()
                .any(|m| m.id == "minecraft:armor.helmet" && m.amount == 2.0)
        }));
        assert!(find_attr(26).is_some_and(|a| {
            a.modifiers
                .iter()
                .any(|m| m.id == "minecraft:effect.speed" && m.operation == 2)
        }));
        assert!(find_attr(3).is_some_and(|a| {
            a.modifiers
                .iter()
                .any(|m| m.id == "minecraft:effect.strength" && m.amount == 3.0)
        }));
        assert!(find_attr(23).is_some_and(|a| {
            a.modifiers
                .iter()
                .any(|m| m.id == "minecraft:effect.health_boost" && m.amount == 4.0)
        }));
        assert!(find_attr(5).is_some_and(|a| {
            a.modifiers.iter().any(|m| m.id == "minecraft:effect.haste")
                && a.modifiers
                    .iter()
                    .any(|m| m.id == "minecraft:effect.mining_fatigue")
        }));
        Ok(())
    }

    #[test]
    fn container_hardening_and_bundle_selection() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 710,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;
        let puuid = [0xD1; 16];
        rt.admit_or_get_player(puuid, "ContainerHardener".to_owned());
        let dim = DimensionId::Overworld;
        let chest_pos = BlockPos { x: 2, y: 65, z: 2 };
        let chest_st = block_from_name("chest")
            .and_then(default_state)
            .ok_or("missing chest")?;
        rt.set_block(dim, chest_pos, chest_st)
            .map_err(|e| format!("{e:?}"))?;
        rt.update_player_movement(puuid, [2.5, 65.0, 3.5], 0.0, 0.0, true, None, None);

        // A placed lock rejects an empty hand. The same named key can
        // reopen the chest without regenerating its inventory.
        let base = BlockPos { x: 5, y: 80, z: 2 };
        let top = BlockPos { y: 81, ..base };
        rt.set_block(
            dim,
            base,
            blocks::default_state_by_name("stone").ok_or("stone")?,
        )
        .map_err(|e| format!("{e:?}"))?;
        rt.set_block(dim, top, VanillaBlockState::AIR)
            .map_err(|e| format!("{e:?}"))?;
        let mut chest = RuntimeItemStack::new(items::item_from_name("chest").ok_or("chest")?, 1)
            .to_java_stack();
        let lock = c::ComponentTag::from_bytes(vec![8, 0, 3, b'k', b'e', b'y'])
            .map_err(|e| format!("{e:?}"))?;
        chest.added_components.push(ItemDataComponent::Lock(lock));
        let mut content = RuntimeItemStack::new(items::item_from_name("stick").ok_or("stick")?, 1);
        content.with_custom_name(Some("key"));
        chest
            .added_components
            .push(ItemDataComponent::Container(vec![Some(
                content.to_java_stack(),
            )]));
        rt.players.get_mut(&puuid).ok_or("player")?.slots[0] =
            RuntimeItemStack::from_java_stack(&chest);
        assert!(
            rt.place_block_oriented_by_player(puuid, base, 1, 0.5, false)
                .map_err(|e| format!("{e:?}"))?
                .is_some()
        );
        assert!(
            rt.open_block_container(puuid, top)
                .map_err(|e| format!("{e:?}"))?
                .is_none()
        );
        rt.players.get_mut(&puuid).ok_or("player")?.slots[0] = Some(content);
        for _ in 0..2 {
            assert!(
                rt.open_block_container(puuid, top)
                    .map_err(|e| format!("{e:?}"))?
                    .is_some()
            );
            assert_eq!(
                rt.dim_runtime(dim)
                    .chest_slots
                    .get(&top)
                    .and_then(|s| s[0].as_ref())
                    .and_then(RuntimeItemStack::custom_name_text)
                    .as_deref(),
                Some("key")
            );
            let _ = rt.close_container(puuid);
        }
        rt.players.get_mut(&puuid).ok_or("player")?.slots[0] = None;

        let opened = rt
            .open_block_container(puuid, chest_pos)
            .map_err(|e| format!("{e:?}"))?
            .ok_or("expected chest")?;
        assert!(rt.is_open_container_still_valid(puuid));

        // state_id mismatch triggers needs_resync
        let bad_state = rt
            .click_container_with_state(
                puuid,
                opened.container_id,
                999,
                0,
                0,
                ContainerClickMode::Pickup,
                false,
            )
            .map_err(|e| format!("{e:?}"))?;
        assert!(bad_state.needs_resync);

        // 2-pass PickupAll mode=6: prefers partial stack over full stack
        let cobble = items::item_from_name("cobblestone").ok_or("missing cobble")?;
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.slots[0] = Some(RuntimeItemStack::new(cobble, 64)); // slot 54 (full)
            p.slots[1] = Some(RuntimeItemStack::new(cobble, 10)); // slot 55 (partial)
            p.slots[2] = Some(RuntimeItemStack::new(cobble, 60)); // slot 56
        }
        let _ = rt
            .click_container(
                puuid,
                opened.container_id,
                56,
                0,
                ContainerClickMode::Pickup,
                false,
            )
            .map_err(|e| format!("{e:?}"))?;
        let pa = rt
            .click_container(
                puuid,
                opened.container_id,
                56,
                0,
                ContainerClickMode::PickupAll,
                false,
            )
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(pa.cursor.as_ref().map(|s| s.count), Some(64));
        // Partial slot (slots[1]) must be drained first (down to 6) while full slot (slots[0]) stays 64!
        let p_after = rt.players.get(&puuid).ok_or("missing player")?;
        assert_eq!(p_after.slots[0].as_ref().map(|s| s.count), Some(64));
        assert_eq!(p_after.slots[1].as_ref().map(|s| s.count), Some(6));
        let _ = rt
            .click_container(
                puuid,
                opened.container_id,
                56,
                0,
                ContainerClickMode::Pickup,
                false,
            )
            .map_err(|e| format!("{e:?}"))?;

        // Moving > 8.0 blocks away auto-closes on step_tick
        rt.update_player_movement(puuid, [20.5, 65.0, 20.5], 0.0, 0.0, true, None, None);
        assert!(!rt.is_open_container_still_valid(puuid));
        rt.step_tick().map_err(|e| format!("{e:?}"))?;
        assert!(
            rt.players
                .get(&puuid)
                .is_some_and(|p| p.open_container.is_none())
        );

        // ShulkerBox nesting rejection
        let sbox_pos = BlockPos {
            x: 20,
            y: 65,
            z: 20,
        };
        let sbox_st = block_from_name("shulker_box")
            .and_then(default_state)
            .ok_or("missing shulker_box")?;
        let sbox_item = items::item_from_name("shulker_box").ok_or("missing shulker_box item")?;
        rt.set_block(dim, sbox_pos, sbox_st)
            .map_err(|e| format!("{e:?}"))?;
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.slots[3] = Some(RuntimeItemStack::new(sbox_item, 1));
        }
        let sopen = rt
            .open_block_container(puuid, sbox_pos)
            .map_err(|e| format!("{e:?}"))?
            .ok_or("expected shulker box")?;
        let _ = rt
            .click_container(
                puuid,
                sopen.container_id,
                27 + 27 + 3,
                0,
                ContainerClickMode::Pickup,
                false,
            )
            .map_err(|e| format!("{e:?}"))?;
        let nest_try = rt
            .click_container(
                puuid,
                sopen.container_id,
                0,
                0,
                ContainerClickMode::Pickup,
                false,
            )
            .map_err(|e| format!("{e:?}"))?;
        assert!(!nest_try.accepted, "nested shulker box must be rejected");
        let _ = rt.close_container(puuid);

        // Throw mode=4 on crafting output
        let planks = items::item_from_name("oak_planks").ok_or("missing oak_planks")?;
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.cursor = None;
            p.slots[4] = Some(RuntimeItemStack::new(planks, 2));
        }
        let _ = rt
            .click_container(puuid, 0, 40, 0, ContainerClickMode::Pickup, false)
            .map_err(|e| format!("{e:?}"))?;
        let _ = rt
            .click_container(puuid, 0, 1, 1, ContainerClickMode::Pickup, false)
            .map_err(|e| format!("{e:?}"))?;
        let _ = rt
            .click_container(puuid, 0, 3, 1, ContainerClickMode::Pickup, false)
            .map_err(|e| format!("{e:?}"))?;
        let throw_out = rt
            .click_container(puuid, 0, 0, 0, ContainerClickMode::Throw, false)
            .map_err(|e| format!("{e:?}"))?;
        assert!(
            throw_out.accepted,
            "Throw mode=4 on output must craft and drop"
        );
        let stick = items::item_from_name("stick").ok_or("missing stick")?;
        assert!(rt.dim_runtime(dim).entities.entities().iter().any(|e| {
            !e.removed && matches!(e.kind, EntityKindState::Item(ref it) if it.item == stick && it.count == 4)
        }));

        // Bundle selection & bundle_items component round-trip
        let bundle_id = items::item_from_name("bundle").ok_or("missing bundle")?;
        let mut bundle_stack = RuntimeItemStack::new(bundle_id, 1);
        bundle_stack.with_bundle_items(&[
            RuntimeItemStack::new(cobble, 4),
            RuntimeItemStack::new(stick, 2),
        ]);
        assert_eq!(bundle_stack.bundle_items().map(|v| v.len()), Some(2));
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.slots[5] = Some(bundle_stack);
        }
        assert!(
            rt.select_bundle_item(puuid, 0, 41, 1)
                .map_err(|e| format!("{e:?}"))?
        );
        assert_eq!(rt.selected_bundle_item(puuid, 41), 1);
        assert!(
            rt.select_bundle_item(puuid, 0, 41, 1)
                .map_err(|e| format!("{e:?}"))?
        );
        assert_eq!(rt.selected_bundle_item(puuid, 41), -1);
        Ok(())
    }

    #[test]
    fn wave2_gameplay_and_command_hooks() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 711,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;
        let puuid = [0xE1; 16];
        rt.admit_or_get_player(puuid, "Wave2Admin".to_owned());
        let dim = DimensionId::Overworld;

        // give / clear
        assert_eq!(
            rt.give_player_item(puuid, "minecraft:diamond", 10)
                .map_err(|e| format!("{e:?}"))?,
            10
        );
        assert_eq!(
            rt.clear_player_items(puuid, Some("diamond"), Some(4))
                .map_err(|e| format!("{e:?}"))?,
            4
        );

        // set_block_by_name & fill_blocks_by_name (with > 32768 cap)
        rt.set_block_by_name(
            dim,
            BlockPos { x: 1, y: 65, z: 1 },
            "oak_stairs[facing=north,half=top]",
        )
        .map_err(|e| format!("{e:?}"))?;
        let filled = rt
            .fill_blocks_by_name(
                dim,
                BlockPos { x: 0, y: 60, z: 0 },
                BlockPos { x: 3, y: 61, z: 3 },
                "stone",
            )
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(filled, 32);
        assert!(
            rt.fill_blocks_by_name(
                dim,
                BlockPos { x: 0, y: 0, z: 0 },
                BlockPos {
                    x: 63,
                    y: 63,
                    z: 63
                },
                "stone",
            )
            .is_err()
        );

        // summon / kill
        let zombie_eid = rt
            .summon_entity_by_name(dim, "minecraft:zombie", [3.5, 64.0, 3.5])
            .map_err(|e| format!("{e:?}"))?;
        assert!(
            rt.kill_player_or_entity(dim, zombie_eid)
                .map_err(|e| format!("{e:?}"))?
        );

        // status effect apply/clear & XP
        assert!(
            rt.apply_status_effect_by_name(puuid, "speed", 100, 1, false, true)
                .map_err(|e| format!("{e:?}"))?
        );
        assert_eq!(
            rt.clear_status_effects(puuid, Some("speed"))
                .map_err(|e| format!("{e:?}"))?,
            1
        );
        let (lvl, _, _) = rt
            .set_or_add_xp(puuid, 5, true, false)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(lvl, 5);

        // weather, spawnpoint, world spawn
        rt.set_weather_state(true, true, 1200);
        assert!(rt.weather.is_thundering());
        let sp = BlockPos {
            x: 10,
            y: 70,
            z: 10,
        };
        rt.set_player_spawnpoint(puuid, dim, sp, true)
            .map_err(|e| format!("{e:?}"))?;
        rt.set_world_spawn(dim, sp);
        assert_eq!(rt.default_spawn_pos, sp);

        // edit_writable_book -> signed written_book
        let wbook = items::item_from_name("writable_book").ok_or("missing writable_book")?;
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.slots[0] = Some(RuntimeItemStack::new(wbook, 1));
        }
        assert!(
            rt.edit_writable_book(
                puuid,
                0,
                vec!["Page 1".to_owned()],
                Some("Ironleaf".to_owned()),
                true
            )
            .map_err(|e| format!("{e:?}"))?
        );
        let signed = rt
            .players
            .get(&puuid)
            .and_then(|p| p.slots[0].as_ref())
            .ok_or("missing signed book")?;
        assert_eq!(items::item_name(signed.item), Some("written_book"));
        assert!(
            decode_vanilla_optional_stack(
                &signed.components_nbt,
                InventoryLimits::vanilla_extended()
            )
            .is_ok_and(|o| o.is_some())
        );

        // set_beacon_effects
        let iron_blk = block_from_name("iron_block")
            .and_then(default_state)
            .ok_or("missing iron_block")?;
        let beacon_blk = block_from_name("beacon")
            .and_then(default_state)
            .ok_or("missing beacon")?;
        rt.fill_blocks_by_name(
            dim,
            BlockPos {
                x: -1,
                y: 63,
                z: -1,
            },
            BlockPos { x: 1, y: 63, z: 1 },
            "iron_block",
        )
        .map_err(|e| format!("{e:?}"))?;
        let _ = iron_blk;
        let bpos = BlockPos { x: 0, y: 64, z: 0 };
        rt.set_block(dim, bpos, beacon_blk)
            .map_err(|e| format!("{e:?}"))?;
        rt.update_player_movement(puuid, [0.5, 65.0, 0.5], 0.0, 0.0, true, None, None);
        assert!(
            rt.set_beacon_effects(puuid, bpos, Some(EffectId::HASTE), None)
                .map_err(|e| format!("{e:?}"))?
        );
        assert!(
            rt.players
                .get(&puuid)
                .is_some_and(|p| p.effects.has(EffectId::HASTE))
        );

        // toggle_crafter_slot
        let cpos = BlockPos { x: 5, y: 65, z: 5 };
        rt.set_block_by_name(dim, cpos, "crafter")
            .map_err(|e| format!("{e:?}"))?;
        assert!(
            rt.toggle_crafter_slot(dim, cpos, 4, true)
                .map_err(|e| format!("{e:?}"))?
        );
        assert!(rt.is_crafter_slot_disabled(dim, cpos, 4));

        // cast_or_reel_fishing_rod & use_firework_rocket
        let rod = items::item_from_name("fishing_rod").ok_or("missing fishing_rod")?;
        let fw = items::item_from_name("firework_rocket").ok_or("missing firework_rocket")?;
        let elytra = items::item_from_name("elytra").ok_or("missing elytra")?;
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.slots[1] = Some(RuntimeItemStack::new(rod, 1));
            p.slots[2] = Some(RuntimeItemStack::new(fw, 2));
            p.slots[38] = Some(RuntimeItemStack::new(elytra, 1));
            p.selected_slot = 1;
            p.on_ground = false;
        }
        let bobber = rt
            .cast_or_reel_fishing_rod(puuid)
            .map_err(|e| format!("{e:?}"))?;
        assert!(bobber.is_some());
        let reeled = rt
            .cast_or_reel_fishing_rod(puuid)
            .map_err(|e| format!("{e:?}"))?;
        assert!(reeled.is_none());
        let _ = rt
            .set_player_fall_flying(puuid, true)
            .map_err(|e| format!("{e:?}"))?;
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.selected_slot = 2;
        }
        let fw_eid = rt
            .use_firework_rocket(puuid)
            .map_err(|e| format!("{e:?}"))?;
        assert!(fw_eid.is_some());

        // difficulty_locked / set_difficulty_locked
        rt.set_difficulty_locked(true);
        assert!(rt.difficulty_locked());
        assert!(rt.set_difficulty(0).is_err());
        rt.set_difficulty_locked(false);
        assert_eq!(rt.set_difficulty(0).map_err(|e| format!("{e:?}"))?, 0);

        // locate_nearest_biome_or_structure
        let found_stronghold = rt
            .locate_nearest_biome_or_structure(
                dim,
                BlockPos { x: 0, y: 64, z: 0 },
                "stronghold",
                5000,
            )
            .map_err(|e| format!("{e:?}"))?;
        assert!(found_stronghold.is_some());
        let found_plains = rt
            .locate_nearest_biome_or_structure(dim, BlockPos { x: 0, y: 64, z: 0 }, "plains", 5000)
            .map_err(|e| format!("{e:?}"))?;
        assert!(found_plains.is_some());
        Ok(())
    }

    #[test]
    fn simulation_centers_read_current_columns_after_edits() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            overworld_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;
        let dim = DimensionId::Overworld;
        let mut bridge = DimWorldBridge::new(
            dim,
            rt.dimensions.dimension_mut(dim),
            None,
            &mut rt.edit_budget,
            &mut rt.overworld.block_deltas,
            &mut rt.overworld.block_entities,
            0,
            0,
            0,
            &rt.gamerules,
        );
        let west = BlockPos {
            x: -1,
            y: 200,
            z: 0,
        };
        let east = BlockPos { x: 0, ..west };
        let read = |b: &DimWorldBridge<'_>, p| b.get_block(p).map_err(|e| format!("{e:?}"));
        let east_before = read(&bridge, east)?;
        let before = read(&bridge, west)?;
        let changed = VanillaBlockState(u32::from(before.0 == 0));
        let result = bridge.set_block(west, changed);
        assert_eq!(result.map_err(|e| format!("{e:?}"))?, before);
        assert_eq!(read(&bridge, west)?, changed);
        assert_eq!(read(&bridge, west)?, changed);
        assert_eq!(read(&bridge, east)?, east_before);
        assert_eq!(read(&bridge, west)?, changed);
        Ok(())
    }

    #[test]
    fn simulation_centers_deduplicate_only_living_players() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            overworld_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;
        for i in 0..6 {
            rt.admit_or_get_player([i; 16], format!("Player{i}"));
            let p = rt.players.get_mut(&[i; 16]).ok_or("missing player")?;
            p.position = [f64::from(i) - 1.0, 65., 0.5];
            if i >= 3 {
                p.position[2] = 32.;
            }
            p.health = if i == 3 { 0. } else { 20. };
            p.spectator = i == 4;
            if i == 5 {
                p.dimension = DimensionId::Nether;
            }
        }
        let dim = DimensionId::Overworld;
        let centers = rt.simulation_centers(dim);
        assert_eq!(centers, [ChunkPos { x: -1, z: 0 }, ChunkPos { x: 0, z: 0 }]);
        let chunks = rt.random_tick_chunks(dim, &centers);
        assert_eq!(chunks.len(), 9);
        assert_eq!(rt.dimensions.dimension(dim).spawning_chunks(&centers), 9);
        Ok(())
    }

    #[test]
    fn random_tick_speed_gamerule_and_config_are_bounded() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 901,
            overworld_radius: 1,
            secondary_radius: 1,
            random_tick_speed: u32::MAX,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;

        assert_eq!(rt.config.random_tick_speed, MAX_RANDOM_TICK_SPEED);
        assert_eq!(
            rt.get_gamerule("random_tick_speed").as_deref(),
            Some("4096")
        );
        assert!(rt.set_gamerule("random_tick_speed", "2147483647").is_err());
        assert_eq!(rt.config.random_tick_speed, MAX_RANDOM_TICK_SPEED);

        rt.set_gamerule("random_tick_speed", "4096")?;
        assert_eq!(rt.config.random_tick_speed, MAX_RANDOM_TICK_SPEED);
        rt.step_tick().map_err(|e| format!("{e:?}"))?;
        assert_eq!(rt.world_tick, 1);
        Ok(())
    }

    #[test]
    fn sprint_swimming_uses_swimming_collision_height_in_one_block_tunnel() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 902,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;
        let puuid = [0xC1; 16];
        rt.admit_or_get_player(puuid, "Swimmer".to_owned());
        let dim = DimensionId::Overworld;
        let stone = block_from_name("stone")
            .and_then(default_state)
            .ok_or("missing stone")?;
        let water = block_from_name("water")
            .and_then(default_state)
            .ok_or("missing water")?;

        for x in 3..=9 {
            rt.set_block(dim, BlockPos { x, y: 63, z: 0 }, stone)
                .map_err(|e| format!("{e:?}"))?;
            rt.set_block(dim, BlockPos { x, y: 64, z: 0 }, water)
                .map_err(|e| format!("{e:?}"))?;
            let ceiling = if x >= 6 {
                stone
            } else {
                VanillaBlockState::AIR
            };
            rt.set_block(dim, BlockPos { x, y: 65, z: 0 }, ceiling)
                .map_err(|e| format!("{e:?}"))?;
            rt.set_block(dim, BlockPos { x, y: 66, z: 0 }, VanillaBlockState::AIR)
                .map_err(|e| format!("{e:?}"))?;
        }

        rt.update_player_movement(
            puuid,
            [5.3, 64.0, 0.5],
            0.0,
            0.0,
            false,
            Some(false),
            Some(false),
        );
        assert!(rt.set_client_loaded(puuid));

        let non_sprint = rt.validate_and_apply_player_move(
            puuid,
            [6.2, 64.0, 0.5],
            0.0,
            0.0,
            false,
            Some(false),
            Some(false),
        );
        assert!(!non_sprint.accepted && non_sprint.rubber_band.is_some());

        let swim_move = rt.validate_and_apply_player_move(
            puuid,
            [6.2, 64.0, 0.5],
            0.0,
            0.0,
            false,
            Some(false),
            Some(true),
        );
        assert!(swim_move.accepted && swim_move.rubber_band.is_none());
        let player = rt.players.get(&puuid).ok_or("missing player")?;
        assert_eq!(player.pose, EntityPose::Swimming);
        assert!((player.eye_height - 0.4).abs() < 1e-4);
        assert_eq!(player.position, [6.2, 64.0, 0.5]);
        Ok(())
    }

    #[test]
    fn beacon_pulses_revalidate_dismantled_and_downgraded_beacons() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 903,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })
        .map_err(|e| format!("{e:?}"))?;
        let puuid = [0xD1; 16];
        rt.admit_or_get_player(puuid, "Beaconer".to_owned());
        let dim = DimensionId::Overworld;
        let bpos = BlockPos { x: 0, y: 64, z: 0 };

        for layer in 1..=4_i32 {
            rt.fill_blocks_by_name(
                dim,
                BlockPos {
                    x: -layer,
                    y: 64 - layer,
                    z: -layer,
                },
                BlockPos {
                    x: layer,
                    y: 64 - layer,
                    z: layer,
                },
                "iron_block",
            )
            .map_err(|e| format!("{e:?}"))?;
        }
        rt.set_block_by_name(dim, bpos, "beacon")
            .map_err(|e| format!("{e:?}"))?;
        rt.update_player_movement(puuid, [0.5, 65.0, 0.5], 0.0, 0.0, true, None, None);

        assert!(
            rt.set_beacon_effects(
                puuid,
                bpos,
                Some(EffectId::STRENGTH),
                Some(EffectId::REGENERATION),
            )
            .map_err(|e| format!("{e:?}"))?
        );

        // Downgrade pyramid from level 4 to level 3: drops REGENERATION, keeps STRENGTH.
        rt.set_block(dim, BlockPos { x: 4, y: 60, z: 4 }, VanillaBlockState::AIR)
            .map_err(|e| format!("{e:?}"))?;
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.effects = EffectSet::new();
        }
        for _ in 0..80 {
            rt.step_tick().map_err(|e| format!("{e:?}"))?;
        }
        assert_eq!(
            rt.dim_runtime(dim)
                .beacons
                .get(&bpos)
                .map(|st| (st.levels, st.primary, st.secondary)),
            Some((3, Some(EffectId::STRENGTH), None))
        );
        let p_after_l3 = rt.players.get(&puuid).ok_or("missing player")?;
        assert!(p_after_l3.effects.has(EffectId::STRENGTH));
        assert!(!p_after_l3.effects.has(EffectId::REGENERATION));

        // Downgrade pyramid from level 3 to level 2: STRENGTH becomes invalid so entry is removed.
        rt.set_block(dim, BlockPos { x: 3, y: 61, z: 3 }, VanillaBlockState::AIR)
            .map_err(|e| format!("{e:?}"))?;
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.effects = EffectSet::new();
        }
        for _ in 0..80 {
            rt.step_tick().map_err(|e| format!("{e:?}"))?;
        }
        assert!(!rt.dim_runtime(dim).beacons.contains_key(&bpos));
        assert!(
            !rt.players
                .get(&puuid)
                .ok_or("missing player")?
                .effects
                .has(EffectId::STRENGTH)
        );

        // Breaking the beacon block directly removes its cached entry immediately and stops HASTE.
        assert!(
            rt.set_beacon_effects(puuid, bpos, Some(EffectId::HASTE), None)
                .map_err(|e| format!("{e:?}"))?
        );
        rt.set_block(dim, bpos, VanillaBlockState::AIR)
            .map_err(|e| format!("{e:?}"))?;
        assert!(!rt.dim_runtime(dim).beacons.contains_key(&bpos));
        if let Some(p) = rt.players.get_mut(&puuid) {
            p.effects = EffectSet::new();
        }
        for _ in 0..80 {
            rt.step_tick().map_err(|e| format!("{e:?}"))?;
        }
        assert!(
            !rt.players
                .get(&puuid)
                .ok_or("missing player")?
                .effects
                .has(EffectId::HASTE)
        );
        Ok(())
    }
    #[test]
    fn dispensed_potion_keeps_both_effects_after_restore() -> Result<(), String> {
        let mut stack =
            RuntimeItemStack::new(items::item_from_name("splash_potion").ok_or("item")?, 1);
        stack.with_potion_id(Some(PotionId::TURTLE_MASTER));
        let mut ent = EntityInstance::new(
            5,
            [8; 16],
            EntityTypeId::SPLASH_POTION,
            DimensionId::Overworld,
            [1., 70., 1.],
        );
        let mut restored = ent.clone();
        let EntityKindState::Projectile(proj) = &mut ent.kind else {
            return Err("projectile".into());
        };
        apply_projectile_contents(proj, &stack);
        assert!(proj.potion_effect_id.is_some());
        assert_eq!(proj.extra_effects.len(), 1);
        let stored = entity_instance_to_stored_v3_with_stack(&ent, None);
        restore_entity_from_stored_v3(&mut restored, &stored, &RestoredEntityIds::default());
        assert_eq!(restored.kind, ent.kind);
        Ok(())
    }

    #[test]
    fn hopper_pickups_reconcile_removed_and_partial_stacks() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            overworld_radius: 1,
            secondary_radius: 1,
            random_tick_speed: 0,
            ..Default::default()
        })
        .map_err(|e| e.to_string())?;
        let dim = DimensionId::Overworld;
        let empty = BlockPos { x: 3, y: 180, z: 5 };
        let almost_full = BlockPos { x: 8, ..empty };
        let hopper = blocks::default_state_by_name("hopper").ok_or("hopper")?;
        for pos in [empty, almost_full] {
            rt.set_block(dim, pos, hopper).map_err(|e| e.to_string())?;
        }
        let item = items::item_from_name("stone").ok_or("stone")?;
        let slots = rt
            .overworld
            .small_containers
            .get_mut(&almost_full)
            .ok_or("hopper slots")?;
        slots.fill(Some(RuntimeItemStack::new(item, 64)));
        slots[0] = Some(RuntimeItemStack::new(item, 62));
        let mut named = RuntimeItemStack::new(item, 3);
        named.with_custom_name(Some("Sample"));
        let full_id = rt
            .spawn_item_stack_entity(dim, [3.5, 181.0, 5.5], named.clone())
            .map_err(|e| e.to_string())?;
        let partial_id = rt
            .spawn_item_stack_entity(dim, [8.5, 181.0, 5.5], RuntimeItemStack::new(item, 5))
            .map_err(|e| e.to_string())?;
        rt.drain_events();
        rt.step_tick().map_err(|e| e.to_string())?;
        let events = rt.drain_events();
        let removals = |id| {
            events
                .iter()
                .filter(|e| {
                    matches!(
                        e, RuntimeEvent::EntityRemoved { dimension, entity_id }
                        if *dimension == dim && *entity_id == id
                    )
                })
                .count()
        };
        assert_eq!(rt.overworld.small_containers[&empty][0], Some(named));
        assert_eq!(removals(full_id), 1);
        assert!(rt.entity_snapshot(dim, full_id).is_none());
        assert!(!rt.overworld.dropped_stacks.contains_key(&full_id));
        assert_eq!(
            rt.overworld.small_containers[&almost_full][0],
            Some(RuntimeItemStack::new(item, 64))
        );
        assert_eq!(removals(partial_id), 0);
        let remaining = rt
            .overworld
            .entities
            .get(partial_id)
            .ok_or("remaining drop")?;
        assert!(matches!(&remaining.kind, EntityKindState::Item(it) if it.count == 3));
        assert!(events.iter().any(|e| matches!(
            e, RuntimeEvent::EntityMetadataUpdated { entity_id, .. } if *entity_id == partial_id
        )));
        Ok(())
    }

    #[test]
    fn crafter_preserves_special_components_in_chests_and_ejected_stacks() -> Result<(), String> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            overworld_radius: 1,
            secondary_radius: 1,
            random_tick_speed: 0,
            ..Default::default()
        })
        .map_err(|e| e.to_string())?;
        let dim = DimensionId::Overworld;
        let state = |name: &str| blocks::default_state_by_name(name).ok_or_else(|| name.to_owned());
        let item = |name: &str| items::item_from_name(name).ok_or_else(|| name.to_owned());
        let crafter =
            with_property(state("crafter")?, "orientation", "east_up").ok_or("orientation")?;
        let mut pulse = |z, ingredients: &[(usize, &str)], chest| -> Result<BlockPos, String> {
            let pos = BlockPos { x: 5, y: 180, z };
            let output = BlockPos { x: 6, ..pos };
            if chest {
                rt.set_block(dim, output, state("chest")?)
                    .map_err(|e| e.to_string())?;
            }
            rt.set_block(dim, pos, crafter).map_err(|e| e.to_string())?;
            let slots = rt
                .overworld
                .small_containers
                .get_mut(&pos)
                .ok_or("crafter")?;
            for &(slot, name) in ingredients {
                slots[slot] = Some(RuntimeItemStack::new(item(name)?, 1));
            }
            rt.set_block(dim, BlockPos { x: 4, ..pos }, state("redstone_block")?)
                .map_err(|e| e.to_string())?;
            Ok(output)
        };
        pulse(
            3,
            &[(0, "paper"), (1, "gunpowder"), (2, "gunpowder")],
            false,
        )?;
        let stew = pulse(
            7,
            &[
                (0, "bowl"),
                (1, "red_mushroom"),
                (2, "brown_mushroom"),
                (3, "poppy"),
            ],
            true,
        )?;
        let pot = pulse(
            11,
            &[
                (1, "angler_pottery_sherd"),
                (3, "brick"),
                (5, "blade_pottery_sherd"),
                (7, "brick"),
            ],
            true,
        )?;
        for _ in 0..5 {
            rt.step_tick().map_err(|e| e.to_string())?;
        }
        let stew = rt.overworld.chest_slots[&stew][0]
            .as_ref()
            .ok_or("stew")?
            .to_java_stack();
        assert_eq!(
            stew.component(c::DATA_COMPONENT_SUSPICIOUS_STEW_EFFECTS),
            Some(&ItemDataComponent::SuspiciousStewEffects(vec![
                c::StewEffect {
                    effect_id: i32::from(EffectId::NIGHT_VISION.0),
                    duration: 100,
                }
            ]))
        );
        let pot = rt.overworld.chest_slots[&pot][0]
            .as_ref()
            .ok_or("pot")?
            .to_java_stack();
        let Some(ItemDataComponent::PotDecorations(sides)) =
            pot.component(c::DATA_COMPONENT_POT_DECORATIONS)
        else {
            return Err("missing pot decorations".into());
        };
        assert_eq!(
            sides.each_ref().map(|s| s.as_ref().map(|v| v.item_id)),
            [
                Some(item("angler_pottery_sherd")?.0 as i32),
                None,
                Some(item("blade_pottery_sherd")?.0 as i32),
                None
            ]
        );
        let rocket = item("firework_rocket")?;
        let (&id, stack) = rt
            .overworld
            .dropped_stacks
            .iter()
            .find(|(_, s)| s.item == rocket)
            .ok_or("ejected rockets")?;
        assert_eq!(stack.count, 3);
        let java = stack.to_java_stack();
        assert!(matches!(
            java.component(c::DATA_COMPONENT_FIREWORKS),
            Some(ItemDataComponent::Fireworks(data)) if data.flight_duration == 2
        ));
        let encoded =
            encode_vanilla_optional_stack(Some(&java), InventoryLimits::vanilla_extended())
                .map_err(|e| format!("{e:?}"))?;
        let snapshot = rt.entity_snapshot(dim, id).ok_or("rocket entity")?;
        assert!(
            snapshot
                .encoded_metadata
                .windows(encoded.len())
                .any(|v| v == encoded)
        );
        Ok(())
    }

    #[test]
    fn delayed_support_automation_and_timers_survive_checkpoint() -> Result<(), String> {
        let config = WorldRuntimeConfig {
            seed: 351,
            overworld_radius: 1,
            secondary_radius: 1,
            random_tick_speed: 0,
            ..Default::default()
        };
        let dim = DimensionId::Overworld;
        let mut rt = WorldRuntime::new(config.clone()).map_err(|e| e.to_string())?;
        let pos = BlockPos { x: 5, y: 180, z: 5 };
        let top = BlockPos { y: 181, ..pos };
        let chest = BlockPos { x: 7, ..pos };
        let hopper = BlockPos { y: 181, ..chest };
        let state = |n: &str| blocks::default_state_by_name(n).ok_or_else(|| n.to_owned());
        rt.set_block(dim, pos, state("farmland")?)
            .map_err(|e| e.to_string())?;
        rt.set_block(dim, top, state("stone")?)
            .map_err(|e| e.to_string())?;
        assert_eq!(
            block_name(rt.get_block(dim, pos).map_err(|e| e.to_string())?),
            Some("farmland")
        );
        rt.set_block(dim, top, VanillaBlockState::AIR)
            .map_err(|e| e.to_string())?;
        rt.step_tick().map_err(|e| e.to_string())?;
        assert_eq!(
            block_name(rt.get_block(dim, pos).map_err(|e| e.to_string())?),
            Some("farmland")
        );
        rt.set_block(dim, top, state("stone")?)
            .map_err(|e| e.to_string())?;
        rt.set_block(dim, chest, state("chest")?)
            .map_err(|e| e.to_string())?;
        rt.set_block(dim, hopper, state("hopper")?)
            .map_err(|e| e.to_string())?;
        let item = items::item_from_name("stone").ok_or("item")?;
        let mut stack = RuntimeItemStack::new(item, 2);
        stack.with_custom_name(Some("Quartz sample"));
        rt.overworld
            .small_containers
            .get_mut(&hopper)
            .ok_or("hopper")?[0] = Some(stack.clone());
        stack.count = 1;
        let stand = BlockPos { x: 2, ..pos };
        let feeder = BlockPos { x: 1, ..pos };
        let mut potion = RuntimeItemStack::new(items::item_from_name("potion").ok_or("potion")?, 1);
        potion.with_potion_id(Some(PotionId::HEALING));
        potion.with_custom_name(Some("Remedy"));
        rt.set_block(dim, stand, state("brewing_stand")?)
            .map_err(|e| e.to_string())?;
        rt.set_block(
            dim,
            feeder,
            with_property(state("hopper")?, "facing", "east").ok_or("hopper facing")?,
        )
        .map_err(|e| e.to_string())?;
        rt.overworld
            .small_containers
            .get_mut(&feeder)
            .ok_or("feeder")?[0] = Some(potion.clone());
        let stale = BlockPos { x: 10, ..pos };
        rt.set_block(dim, stale, state("scaffolding")?)
            .map_err(|e| e.to_string())?;
        rt.set_block(dim, stale, state("tnt")?)
            .map_err(|e| e.to_string())?;
        assert!(rt.timers.schedule("test:tick", rt.world_tick + 3, false));
        for _ in 0..2 {
            rt.step_tick().map_err(|e| e.to_string())?;
        }
        assert_eq!(
            block_name(rt.get_block(dim, pos).map_err(|e| e.to_string())?),
            Some("dirt")
        );
        assert_eq!(rt.overworld.chest_slots[&chest][0], Some(stack.clone()));
        assert_eq!(
            rt.overworld.small_containers[&hopper][0],
            Some(stack.clone())
        );
        assert_eq!(bottle_stack(&rt.overworld, stand, 0), Some(potion.clone()));
        let owner = [89; 16];
        rt.admit_or_get_player(owner, "visitor".into());
        rt.difficulty = 2;
        rt.respond_to_shrieker(dim, pos, Some(owner));
        assert_eq!(rt.warnings.get(&owner), Some(&(rt.world_tick, 1)));
        rt.respond_to_shrieker(dim, pos, Some(owner));
        assert_eq!(rt.warnings[&owner].1, 1);
        let cp = rt.to_checkpoint_v3(1).map_err(|e| e.to_string())?;
        let bytes = encode_region_checkpoint_v3(&cp).map_err(|e| format!("{e:?}"))?;
        let mut restored =
            WorldRuntime::upgrade_and_restore(config, &bytes).map_err(|e| e.to_string())?;
        assert_eq!(restored.warnings, rt.warnings);
        assert_eq!(restored.overworld.tick_rng, rt.overworld.tick_rng);
        assert_eq!(restored.weather_rng, rt.weather_rng);
        assert_eq!(
            bottle_stack(&restored.overworld, stand, 0),
            Some(potion.clone())
        );
        let drain = BlockPos { y: 179, ..stand };
        restored
            .set_block(dim, drain, state("hopper")?)
            .map_err(|e| e.to_string())?;
        restored.step_tick().map_err(|e| e.to_string())?;
        assert_eq!(
            restored.take_due_functions().front().map(String::as_str),
            Some("test:tick")
        );
        assert_eq!(
            block_name(restored.get_block(dim, stale).map_err(|e| e.to_string())?),
            Some("tnt")
        );
        assert_eq!(
            restored.overworld.chest_slots[&chest][0],
            Some(stack.clone())
        );
        assert_eq!(
            restored.overworld.small_containers[&hopper][0],
            Some(stack.clone())
        );
        assert_eq!(restored.overworld.small_containers[&drain][0], Some(potion));
        assert!(bottle_stack(&restored.overworld, stand, 0).is_none());

        // Pulse a crafter into a chest. Recoloring must retain even the nested stack's components.
        let crafter = BlockPos {
            x: 5,
            y: 180,
            z: 10,
        };
        let output = BlockPos { x: 6, ..crafter };
        let input = BlockPos { x: 4, ..crafter };
        let mut box_stack =
            RuntimeItemStack::new(items::item_from_name("shulker_box").ok_or("box")?, 1);
        box_stack.with_custom_name(Some("Samples"));
        box_stack.with_container_items(&[Some(stack.clone())]);
        restored
            .set_block(dim, output, state("chest")?)
            .map_err(|e| e.to_string())?;
        restored
            .set_block(
                dim,
                crafter,
                with_property(state("crafter")?, "orientation", "east_up").ok_or("orientation")?,
            )
            .map_err(|e| e.to_string())?;
        let slots = restored
            .overworld
            .small_containers
            .get_mut(&crafter)
            .ok_or("crafter")?;
        slots[0] = Some(box_stack);
        slots[1] = Some(RuntimeItemStack::new(
            items::item_from_name("cyan_dye").ok_or("dye")?,
            1,
        ));
        restored
            .set_block(dim, input, state("redstone_block")?)
            .map_err(|e| e.to_string())?;
        for _ in 0..5 {
            restored.step_tick().map_err(|e| e.to_string())?;
        }
        let result = restored.overworld.chest_slots[&output][0]
            .as_ref()
            .ok_or("no crafted box")?;
        assert_eq!(items::item_name(result.item), Some("cyan_shulker_box"));
        assert_eq!(result.custom_name_text().as_deref(), Some("Samples"));
        let nested = result.container_items().ok_or("lost contents")?;
        assert_eq!(
            nested[0]
                .as_ref()
                .and_then(RuntimeItemStack::custom_name_text)
                .as_deref(),
            Some("Quartz sample")
        );
        Ok(())
    }
}
