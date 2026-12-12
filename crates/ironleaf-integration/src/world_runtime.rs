//! Unified MC 26.3 Phases A–E multi-dimension runtime orchestrator (`ILRG v3` persistent).
//!
//! Coordinates `DimensionManager` (`Overworld`, `Nether`, `End`), `VanillaStreamingAdapter`
//! (unrestricted chunk staging + `3x3` cross-chunk lighting + `affected_light_chunks_for_edit`),
//! `FlowingFluidSimulator`, `ScheduledTickQueue`, `FallingBlockManager`, `RandomTickEngine`,
//! `WeatherState`, `RedstoneEngine`, `vanilla_recipes`, `loot_tables`, `combat_effects`,
//! `EntityShardManager` + `mob_behaviors`, `portals`, `EndDragonFight`, and `ILRG v3`
//! checkpoint round-tripping with lossless legacy `v1`/`v2` upgrades.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use ironleaf_java::gameplay_inventory::{
    ArmorTrimData, InventoryLimits, ItemDataComponent, PotionContentsData, RegistryOrDirect,
    TextComponentNbt, TrimMaterialDirect, TrimPatternDirect, VanillaItemStack,
    decode_vanilla_optional_stack, encode_vanilla_optional_stack,
};
use ironleaf_java::multiplayer_packets::ContainerClickMode;
use ironleaf_model::{
    BiomeId, BiomeLookup, BlockEntityRecord, BlockPos, BlockState, BlockWorld, ChunkPos,
    DimensionGeometry, DimensionId, EntityWorldAccess, FluidId, LightLookup, VanillaBlockState,
    VanillaItemId, WorldAccess, WorldError,
    blocks::{
        self, block_from_name, block_meta, default_state, fluid_at, get_property, state_to_block,
        with_property,
    },
    items::{self, EquipSlot},
};
use ironleaf_sim::{
    combat_effects::{
        self, ActiveEffect, AnvilError, AnvilItem, AnvilOutcome, AttackerState, BedUseOutcome,
        DamageKind, DefenderState, ENCHANTMENT_COUNT, EffectId, EffectSet, EnchantOption,
        EnchantmentId, JavaLcg, PotionId, SHIELD_AXE_DISABLE_TICKS, TargetKind, ThornsPieceOutcome,
        damage_after_armor, damage_after_magic_absorb, is_shield_warmed_up,
        melee_attack_with_shield_delay, should_consume_durability, thorns_retaliation_per_piece,
        try_totem_rescue,
    },
    ender_dragon::{
        CRYSTAL_BEAM_BREAK_DAMAGE, DragonPhase, DragonRespawnStage, DragonRespawnState,
        EndDragonFight, EnderDragonPartKind, EnderDragonState, destroy_end_crystal,
    },
    entities::{
        BoatState, BoatWoodType, EntityCategory, EntityData, EntityDataValue, EntityInstance,
        EntityKindState, EntityManagerError, EntityPose, EntityShardManager, EntityTypeId,
        GossipKind, GossipRecord, MinecartKind, MinecartState, MobBrainState, MountState,
        ProjectileKind, ProjectileState, VillagerOffer, VillagerState, data_idx, entity_meta,
        villager_trades::{VillagerBiomeType, VillagerProfession},
    },
    fluids::{
        CardinalDirection, FlowingFluidSimulator, FluidRuleConfig, FluidState, FluidTickQueue,
        SpongeBlock, WetSpongeBlock, use_bucket,
    },
    inventory::ItemId as LegacyItemId,
    loot_tables::{LootContext, LootDrop, SplitMixLootRng, evaluate_loot_table_by_name},
    mob_behaviors::{
        self, RiderVehicleInput, TradeError, TradeResult, apply_paddle_boat, barter_piglin_gold,
        claim_workstation, dye_wolf_collar, execute_villager_trade, interact_mount,
        profession_for_workstation, record_gossip, restock_villager, shear_sheep,
        step_mount_control, tame_cat, tame_wolf, tick_shard_entities, toggle_pet_sitting,
        try_spawn_iron_golem,
    },
    portals::{
        DATA_KEPT_ALL, END_SPAWN_POS, EndGatewayState, EndPortalInsertOutcome, PlayerPortalTracker,
        PortalAxis, PortalForcer, enter_end_gateway, enter_end_portal, insert_eye_of_ender,
        travel_nether_portal, try_ignite_nether_portal,
    },
    redstone::{ContainerSlot, ContainerState, CopperBulbBlock, RedstoneEngine},
    survival_mechanics::SurvivalVitals,
    vanilla_recipes::{
        BLAZE_POWDER_FUEL_POINTS, BrewingBottle, BrewingStandState, CraftingGrid, CraftingOutput,
        CraftingSlotItem, RECIPE_INDEX, RecipeType, SHAPED_RECIPES, SHAPELESS_INGREDIENTS,
        SHAPELESS_RECIPES, find_blasting, find_crafting_recipe, find_smelting, find_smoking,
        smithing_craft, stonecutter_craft, stonecutter_options, vanilla_fuel_burn_ticks,
    },
    world_ticks::{
        FallingBlockManager, RANDOM_TICK_SPEED, RandomTickEngine, ScheduledTickQueue, TickKind,
        TickRng, WeatherState, is_falling_block, tick_precipitation_at,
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
        StoredMovingPistonV3, StoredPlayerV3, StoredProjectileV3, StoredRedstoneBlockEventV3,
        StoredRedstoneStateV3, StoredRedstoneTickV3, StoredRegionGround, StoredRegionGroundItem,
        StoredRegionLedger, StoredScheduledTickV3, StoredStackV3, StoredTickKindV3,
        StoredTorchToggleV3, StoredVillagerGossipV3, StoredVillagerOfferV3, StoredVillagerV3,
        StoredWeatherV3, decode_region_checkpoint_v3_or_upgrade, disambiguate_block_entity_v3,
    },
};
use ironleaf_world::{
    block_updates::propagate_neighbor_updates,
    chunk_light::ChunkLightData,
    dimensions::{DimensionError, DimensionManager, DimensionState, VanillaBiomeGrid},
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
pub const MAX_NON_PLAYER_ENTITIES_PER_SHARD: usize = 512;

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
            if self.damage > 0 {
                if let Some(ItemDataComponent::Damage(d)) = decoded
                    .added_components
                    .iter_mut()
                    .find(|c| matches!(c, ItemDataComponent::Damage(_)))
                {
                    *d = u32::from(self.damage);
                } else {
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
        let components_nbt =
            if !stack.added_components.is_empty() || !stack.removed_components.is_empty() {
                encode_vanilla_optional_stack(Some(stack), InventoryLimits::vanilla_extended())
                    .unwrap_or_default()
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
        self.components_nbt =
            if !stack.added_components.is_empty() || !stack.removed_components.is_empty() {
                encode_vanilla_optional_stack(Some(stack), InventoryLimits::vanilla_extended())
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
    }

    #[inline]
    pub fn max_stack_size(&self) -> u8 {
        items::max_stack_size(self.item).clamp(1, 99)
    }

    #[inline]
    pub fn can_stack_with(&self, other: &Self) -> bool {
        self.item == other.item
            && self.damage == other.damage
            && self.components_nbt == other.components_nbt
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

    pub fn to_crafting_slot_item(&self) -> CraftingSlotItem {
        let mut slot = CraftingSlotItem::simple(self.item);
        slot.count = self.count;
        slot.damage = self.damage;
        slot.potion = self.potion_id();
        slot.dyed_color = self.dyed_color();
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
        stack
    }

    pub fn to_stored_v3(&self) -> StoredStackV3 {
        let wear = (self.damage > 0).then(|| StoredToolWear {
            damage: u32::from(self.damage),
            maximum: u32::from(items::max_damage(self.item)),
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
    EnchantingTable,
    Anvil,
    Stonecutter,
    SmithingTable,
    Grindstone,
    Hopper,
    Dispenser,
    Dropper,
    Merchant { villager_entity_id: i32 },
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
            Self::BlastFurnace => Some(10),
            Self::BrewingStand => Some(11),
            Self::CraftingTable => Some(12),
            Self::EnchantingTable => Some(13),
            Self::Furnace => Some(14),
            Self::Grindstone => Some(15),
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
            Self::EnchantingTable => 2,
            Self::Anvil => 3,
            Self::Stonecutter => 2,
            Self::SmithingTable => 4,
            Self::Grindstone => 3,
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
            Self::EnchantingTable => "Enchant",
            Self::Anvil => "Repair & Name",
            Self::Stonecutter => "Stonecutter",
            Self::SmithingTable => "Upgrade Gear",
            Self::Grindstone => "Repair & Disenchant",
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
    pub ledger: StoredRegionLedger,
    pub last_attack_tick: Option<u64>,
    pub fall_distance: f32,
    pub shield_blocking: bool,
    pub shield_disable_ticks: u32,
    pub shield_use_ticks: u32,
    pub main_hand_right: bool,
    pub skin_customisation: u8,
    pub absorption: f32,
    pub score: i32,
    pub shoulder_left: Option<u32>,
    pub shoulder_right: Option<u32>,
}

impl RuntimePlayer {
    pub fn new(uuid: [u8; 16], username: String, entity_id: i32, spawn_pos: BlockPos) -> Self {
        Self {
            uuid,
            username,
            entity_id,
            dimension: DimensionId::Overworld,
            position: [
                f64::from(spawn_pos.x) + 0.5,
                f64::from(spawn_pos.y),
                f64::from(spawn_pos.z) + 0.5,
            ],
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
            ledger: zero_stored_ledger(),
            last_attack_tick: None,
            fall_distance: 0.0,
            shield_blocking: false,
            shield_disable_ticks: 0,
            shield_use_ticks: 0,
            main_hand_right: true,
            skin_customisation: 0,
            absorption: 0.0,
            score: 0,
            shoulder_left: None,
            shoulder_right: None,
        }
    }

    pub fn held_item(&self) -> Option<&RuntimeItemStack> {
        let idx = usize::from(self.selected_slot.min(8));
        self.slots[idx].as_ref()
    }

    pub fn held_item_id(&self) -> Option<VanillaItemId> {
        self.held_item().map(|s| s.item)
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
            ledger: stored.ledger,
            last_attack_tick: None,
            fall_distance: 0.0,
            shield_blocking: false,
            shield_disable_ticks: 0,
            shield_use_ticks: 0,
            main_hand_right: true,
            skin_customisation: 0,
            absorption: effects.absorption_amount(),
            score: 0,
            shoulder_left: None,
            shoulder_right: None,
        }
    }
}

/// Rich runtime events emitted for Play packet broadcasting in `multiplayer_host` / `multiplayer_server`.
#[derive(Debug, Clone, PartialEq)]
pub enum RuntimeEvent {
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
    /// Transient crafting grid (`0..=3` for 2x2 inventory, `0..=8` for 3x3 crafting table).
    craft_slots: [Option<RuntimeItemStack>; 9],
    /// Transient workbench inputs (`Anvil`/`Enchanting`/`Stonecutter`/`Smithing`/`Grindstone`/`Merchant`).
    temp_slots: [Option<RuntimeItemStack>; 4],
    selected_recipe: Option<usize>,
    selected_trade: Option<usize>,
    rename_text: String,
    bookshelf_count: u8,
    enchant_seed: i32,
    quick_craft_mode: Option<u8>,
    quick_craft_slots: Vec<usize>,
}

impl PlayerMenuSession {
    fn new(container_id: u8, enchant_seed: i32) -> Self {
        Self {
            container_id,
            craft_slots: std::array::from_fn(|_| None),
            temp_slots: std::array::from_fn(|_| None),
            selected_recipe: None,
            selected_trade: None,
            rename_text: String::new(),
            bookshelf_count: 0,
            enchant_seed,
            quick_craft_mode: None,
            quick_craft_slots: Vec::new(),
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
    pub falling_blocks: FallingBlockManager,
    pub redstone: RedstoneEngine,
    pub block_deltas: BTreeMap<BlockPos, VanillaBlockState>,
    pub block_entities: BTreeMap<BlockPos, BlockEntityRecord>,
    pub furnaces: BTreeMap<BlockPos, RuntimeFurnaceState>,
    pub brewing_stands: BTreeMap<BlockPos, BrewingStandState>,
    pub chest_slots: BTreeMap<BlockPos, [Option<RuntimeItemStack>; 27]>,
    pub small_containers: BTreeMap<BlockPos, Vec<Option<RuntimeItemStack>>>,
    pub dropped_stacks: BTreeMap<i32, RuntimeItemStack>,
    pub end_gateways: BTreeMap<BlockPos, EndGatewayState>,
    pub entities: EntityShardManager,
    scheduled_ticks_shadow: BTreeMap<(BlockPos, TickKind, u64), StoredScheduledTickV3>,
    redstone_ticks_shadow: Vec<StoredRedstoneTickV3>,
    redstone_block_events_shadow: Vec<StoredRedstoneBlockEventV3>,
    redstone_torch_toggles_shadow: Vec<StoredTorchToggleV3>,
    redstone_base_tick: u64,
    next_scheduled_seq: u64,
    next_redstone_seq: u64,
}

impl DimensionRuntime {
    fn new(dimension: DimensionId, center: ChunkPos) -> Self {
        Self {
            dimension,
            adapter: None,
            center,
            fluid_queue: FluidTickQueue::new(),
            scheduled_ticks: ScheduledTickQueue::new(),
            falling_blocks: FallingBlockManager::new(),
            redstone: RedstoneEngine::new(),
            block_deltas: BTreeMap::new(),
            block_entities: BTreeMap::new(),
            furnaces: BTreeMap::new(),
            brewing_stands: BTreeMap::new(),
            chest_slots: BTreeMap::new(),
            small_containers: BTreeMap::new(),
            dropped_stacks: BTreeMap::new(),
            end_gateways: BTreeMap::new(),
            entities: EntityShardManager::new(),
            scheduled_ticks_shadow: BTreeMap::new(),
            redstone_ticks_shadow: Vec::new(),
            redstone_block_events_shadow: Vec::new(),
            redstone_torch_toggles_shadow: Vec::new(),
            redstone_base_tick: 0,
            next_scheduled_seq: 0,
            next_redstone_seq: 0,
        }
    }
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
    fn spawn_item(
        &mut self,
        pos: [f64; 3],
        item: VanillaItemId,
        count: u8,
    ) -> Result<u64, WorldError> {
        if count == 0 || !item.is_valid() {
            return Ok(0);
        }
        let eid = self
            .entities
            .spawn_entity(EntityTypeId::ITEM, self.dimension, pos)
            .map_err(|_| WorldError::Capacity)?;
        if let Some(ent) = self.entities.get_mut(eid) {
            if let EntityKindState::Item(ref mut st) = ent.kind {
                st.item = item;
                st.count = count;
                st.pickup_delay = 10;
            }
        }
        self.events.push(RuntimeEvent::EntitySpawned {
            dimension: self.dimension,
            entity_id: eid,
        });
        Ok(u64::try_from(eid).unwrap_or(0))
    }

    fn spawn_xp_orb(&mut self, pos: [f64; 3], amount: u32) -> Result<u64, WorldError> {
        let eid = self
            .entities
            .spawn_entity(EntityTypeId::EXPERIENCE_ORB, self.dimension, pos)
            .map_err(|_| WorldError::Capacity)?;
        if let Some(ent) = self.entities.get_mut(eid)
            && let EntityKindState::XpOrb(ref mut orb) = ent.kind
        {
            orb.value = amount;
        }
        self.events.push(RuntimeEvent::EntitySpawned {
            dimension: self.dimension,
            entity_id: eid,
        });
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
    light: BTreeMap<ChunkPos, ChunkLightData>,
    biomes: BTreeMap<ChunkPos, VanillaBiomeGrid>,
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
                if let Some(cl) = dim_state.light_data(cpos) {
                    light.insert(cpos, cl.clone());
                }
                if let Some(bg) = dim_state.biome_grid(cpos) {
                    biomes.insert(cpos, bg.clone());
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
    adapter: Option<&'a mut VanillaStreamingAdapter>,
    block_deltas: &'a mut BTreeMap<BlockPos, VanillaBlockState>,
    block_entities: &'a mut BTreeMap<BlockPos, BlockEntityRecord>,
    edited_positions: Vec<(BlockPos, VanillaBlockState)>,
    edited_block_entities: Vec<BlockEntityRecord>,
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
        block_deltas: &'a mut BTreeMap<BlockPos, VanillaBlockState>,
        block_entities: &'a mut BTreeMap<BlockPos, BlockEntityRecord>,
        world_tick: u64,
        day_time: u64,
        sky_darkness: u8,
    ) -> Self {
        Self {
            dimension,
            dim_state,
            adapter,
            block_deltas,
            block_entities,
            edited_positions: Vec::new(),
            edited_block_entities: Vec::new(),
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
        let chunk = ChunkPos {
            x: pos.x.div_euclid(16),
            z: pos.z.div_euclid(16),
        };
        let store = self.dim_state.store();
        if store.is_loaded(chunk) {
            let raw = store.block(pos).unwrap_or(BlockState(0));
            return Ok(VanillaBlockState(raw.0));
        }
        if let Some(&delta) = self.block_deltas.get(&pos) {
            return Ok(delta);
        }
        Ok(VanillaBlockState(0))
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
        }
        self.block_entities.remove(&pos)
    }

    fn schedule_block_tick(&mut self, pos: BlockPos, delay: u32, priority: i8) {
        self.queued_block_ticks.push((pos, delay, priority));
    }

    fn schedule_fluid_tick(&mut self, pos: BlockPos, delay: u32, priority: i8) {
        self.queued_fluid_ticks.push((pos, delay, priority));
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
    pub players: BTreeMap<[u8; 16], RuntimePlayer>,
    pub pending_events: Vec<RuntimeEvent>,
    player_menus: BTreeMap<[u8; 16], PlayerMenuSession>,
    rng_seed: u64,
    explosions_this_tick: usize,
    deferred_explosions: VecDeque<(DimensionId, [f64; 3], f32, bool, bool)>,
    prev_raining: bool,
    prev_thundering: bool,
    prev_rain_level: f32,
    prev_thunder_level: f32,
    prev_dragon_boss_visible: bool,
}

impl WorldRuntime {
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
        let mut overworld = DimensionRuntime::new(DimensionId::Overworld, origin);
        overworld.adapter = Some(overworld_adapter);

        let spawn = dimensions.dimension(DimensionId::Overworld).spawn_pos();
        let nether = DimensionRuntime::new(DimensionId::Nether, origin);
        let end = DimensionRuntime::new(DimensionId::End, origin);
        let weather = WeatherState::new();
        let dragon_fight = EndDragonFight::new(config.seed);

        Ok(Self {
            config: config.clone(),
            dimensions,
            overworld,
            nether,
            end,
            weather,
            portal_forcer: PortalForcer,
            dragon_fight,
            dragon_arena_initialized: false,
            world_tick: 0,
            day_time: 1_000,
            default_spawn_dim: DimensionId::Overworld,
            default_spawn_pos: spawn,
            keep_inventory: false,
            players: BTreeMap::new(),
            pending_events: Vec::new(),
            player_menus: BTreeMap::new(),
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
    }

    pub const fn keep_inventory(&self) -> bool {
        self.keep_inventory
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
        if dim == DimensionId::End && !self.dragon_arena_initialized {
            self.initialize_end_arena_if_needed()?;
        }
        Ok(())
    }

    fn initialize_end_arena_if_needed(&mut self) -> Result<(), WorldRuntimeError> {
        if self.dragon_arena_initialized {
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
            &mut rt.block_deltas,
            &mut rt.block_entities,
            self.world_tick,
            self.day_time,
            sky_dark,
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
            let chunk_deltas: Vec<(BlockPos, VanillaBlockState)> = self
                .dim_runtime(dim)
                .block_deltas
                .iter()
                .filter(|(p, _)| p.x.div_euclid(16) == chunk.x && p.z.div_euclid(16) == chunk.z)
                .map(|(&p, &s)| (p, s))
                .collect();
            if !chunk_deltas.is_empty() {
                let dim_state = self.dimensions.dimension_mut(dim);
                for (pos, state) in chunk_deltas {
                    let _ = dim_state.set_block_raw(pos, state);
                }
                dim_state.recompute_light_with_neighbors(chunk);
            }
        }
        Ok(())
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
        let threshold = compression_threshold.unwrap_or(256);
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
        Ok(bytes.to_vec())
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
        let chunk = ChunkPos {
            x: pos.x.div_euclid(16),
            z: pos.z.div_euclid(16),
        };
        let store = self.dimensions.dimension(dim).store();
        if store.is_loaded(chunk) {
            let raw = store.block(pos).unwrap_or(BlockState(0));
            return Ok(VanillaBlockState(raw.0));
        }
        if let Some(&delta) = self.dim_runtime(dim).block_deltas.get(&pos) {
            return Ok(delta);
        }
        Ok(VanillaBlockState(0))
    }

    /// Sets a block in `dim`, propagates neighbor updates + redstone + falling/fluid ticks,
    /// updates `3x3` cross-chunk lighting, and returns all affected light chunks.
    pub fn set_block(
        &mut self,
        dim: DimensionId,
        pos: BlockPos,
        new_state: VanillaBlockState,
    ) -> Result<Vec<ChunkPos>, WorldRuntimeError> {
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

            let mut bridge = DimWorldBridge::new(
                dim,
                dim_state,
                rt.adapter.as_mut(),
                &mut rt.block_deltas,
                &mut rt.block_entities,
                world_tick,
                day_time,
                sky_darkness,
            )
            .with_weather(is_raining, is_thundering);
            bridge.set_block(pos, new_state)?;
            if let Some(bname) = block_name(new_state)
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
            let _ = propagate_neighbor_updates(&mut bridge, pos, true);

            let rs_before = rt.redstone.pending_ticks_len();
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
                if old_state != new_state {
                    if !blocks::is_air(old_state) {
                        if vanilla_block_entity_type(new_state).is_none() {
                            rt.chest_slots.remove(&pos);
                            rt.small_containers.remove(&pos);
                            rt.furnaces.remove(&pos);
                            rt.brewing_stands.remove(&pos);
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
            sync_redstone_shadows_after_call(rt, rs_before, &watch_states);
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
        let rt = self.dim_runtime_mut(dim);
        let eid = rt.entities.spawn_entity(EntityTypeId::ITEM, dim, pos)?;
        if let Some(ent) = rt.entities.get_mut(eid) {
            if let EntityKindState::Item(ref mut st) = ent.kind {
                st.item = stack.item;
                st.count = stack.count;
                st.pickup_delay = 10;
            }
            ent.data.set(
                data_idx::ITEM_STACK,
                EntityDataValue::ItemStack {
                    item: Some(stack.item),
                    count: stack.count,
                },
            );
            ent.data.clear_dirty();
        }
        if stack.damage > 0 || !stack.components_nbt.is_empty() {
            rt.dropped_stacks.insert(eid, stack);
        }
        self.pending_events.push(RuntimeEvent::EntitySpawned {
            dimension: dim,
            entity_id: eid,
        });
        Ok(eid)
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

    /// Breaks a block as `player_uuid`, checks harvestability, evaluates vanilla loot tables
    /// (with Fortune/Silk Touch), drops container contents (preserving ShulkerBox container
    /// component), damages held tool (respecting Unbreaking), and clears with 3x3 relighting.
    pub fn break_block_by_player(
        &mut self,
        player_uuid: [u8; 16],
        pos: BlockPos,
    ) -> Result<Vec<ChunkPos>, WorldRuntimeError> {
        let (dim, held_item, tool_enchantments, unbreaking_level) = {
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
            (player.dimension, held.map(|s| s.item), enchants, unbreaking)
        };
        let state = self.get_block(dim, pos)?;
        if blocks::is_air(state) {
            return Ok(Vec::new());
        }
        if blocks::hardness(state) < 0.0 {
            return Ok(Vec::new());
        }

        let bname = block_name(state).unwrap_or("");
        let is_shulker = bname == "shulker_box" || bname.ends_with("_shulker_box");
        let drop_pos = [
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + 0.5,
            f64::from(pos.z) + 0.5,
        ];

        // Drop or package container contents before `set_block(..., AIR)` clears maps.
        if is_shulker {
            let contents = self.dim_runtime_mut(dim).chest_slots.remove(&pos);
            if let Some(bid) = state_to_block(state)
                && let Some(item) = blocks::block_to_item(bid)
                && item.is_valid()
            {
                let mut shulker_stack = RuntimeItemStack::new(item, 1);
                if let Some(slots) = contents {
                    shulker_stack.with_container_items(&slots);
                }
                let _ = self.spawn_item_stack_entity(dim, drop_pos, shulker_stack);
            }
        } else {
            let mut extra_drops: Vec<RuntimeItemStack> = Vec::new();
            {
                let rt = self.dim_runtime_mut(dim);
                if let Some(slots) = rt.chest_slots.remove(&pos) {
                    extra_drops.extend(slots.into_iter().flatten());
                }
                if let Some(slots) = rt.small_containers.remove(&pos) {
                    extra_drops.extend(slots.into_iter().flatten());
                }
                if let Some(f) = rt.furnaces.remove(&pos) {
                    if let Some(s) = f.input {
                        extra_drops.push(s);
                    }
                    if let Some(s) = f.fuel {
                        extra_drops.push(s);
                    }
                    if let Some(s) = f.output {
                        extra_drops.push(s);
                    }
                }
                if let Some(b) = rt.brewing_stands.remove(&pos) {
                    for bslot in b.bottles.into_iter().flatten() {
                        let mut st = RuntimeItemStack::new(bslot.item, 1);
                        st.with_potion_id(Some(bslot.potion));
                        extra_drops.push(st);
                    }
                    if let Some(r) = b.reagent {
                        extra_drops.push(RuntimeItemStack::new(r, 1));
                    }
                    if b.fuel_points > 0
                        && let Some(bp) = items::item_from_name("blaze_powder")
                    {
                        let count = b.fuel_points.div_ceil(BLAZE_POWDER_FUEL_POINTS).max(1);
                        extra_drops.push(RuntimeItemStack::new(bp, count));
                    }
                }
            }
            for stack in extra_drops {
                let _ = self.spawn_item_stack_entity(dim, drop_pos, stack);
            }
        }

        let can_harvest = combat_effects::can_harvest_state(state, held_item);
        if !is_shulker && can_harvest && !bname.is_empty() {
            let table_name = format!("blocks/{bname}");
            self.rng_seed =
                mob_behaviors::splitmix64(self.rng_seed ^ (pos.x as u64) ^ (pos.z as u64));
            let mut rng = SplitMixLootRng::new(self.rng_seed);
            let ctx = LootContext {
                tool: held_item,
                tool_enchantments,
                ..LootContext::default()
            };
            let loot = evaluate_loot_table_by_name(&table_name, &ctx, &mut rng).unwrap_or_default();
            if loot.is_empty() {
                if let Some(bid) = state_to_block(state)
                    && let Some(item) = blocks::block_to_item(bid)
                    && item.is_valid()
                {
                    let _ = self.spawn_item_entity(dim, drop_pos, item, 1);
                }
            } else {
                for drop in loot {
                    if drop.count > 0 && drop.item.is_valid() {
                        let stack = runtime_stack_from_loot_drop(&drop);
                        let _ = self.spawn_item_stack_entity(dim, drop_pos, stack);
                    }
                }
            }
        }

        self.rng_seed = mob_behaviors::splitmix64(self.rng_seed ^ self.world_tick);
        let rng_unit = ((self.rng_seed >> 40) as f32) / ((1_u64 << 24) as f32);
        if should_consume_durability(false, unbreaking_level, rng_unit)
            && let Some(player) = self.players.get_mut(&player_uuid)
        {
            let slot_idx = usize::from(player.selected_slot.min(8));
            if let Some(stack) = player.slots[slot_idx].as_mut() {
                let max_dmg = items::max_damage(stack.item);
                if max_dmg > 0 {
                    stack.damage = stack.damage.saturating_add(1);
                    if u32::from(stack.damage) >= u32::from(max_dmg) {
                        player.slots[slot_idx] = None;
                        player.ledger.broken_tools = player.ledger.broken_tools.saturating_add(1);
                    }
                    self.pending_events
                        .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
                }
            }
        }

        self.set_block(dim, pos, VanillaBlockState::AIR)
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
        if !blocks::is_air(existing)
            && fluid_at(existing).is_none()
            && !blocks::is_replaceable(existing)
        {
            return Ok(Vec::new());
        }
        self.set_block(dim, pos, state)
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
        if !blocks::is_air(existing)
            && fluid_at(existing).is_none()
            && !blocks::is_replaceable(existing)
        {
            return Ok(None);
        }

        let bname = block_name(base_state).unwrap_or("");
        let mut final_state = orient_block_state(bname, base_state, face, yaw, pitch, cursor_y);

        // Slab double-slab merge check when clicking an existing slab.
        if bname.ends_with("_slab")
            && block_name(clicked_existing) == Some(bname)
            && ((face == 1 && get_property(clicked_existing, "type") == Some("bottom"))
                || (face == 0 && get_property(clicked_existing, "type") == Some("top")))
        {
            let double_state =
                with_property(clicked_existing, "type", "double").unwrap_or(clicked_existing);
            let _ = self.set_block(dim, clicked_pos, double_state)?;
            self.consume_player_slot_one(player_uuid, slot_idx);
            return Ok(Some((clicked_pos, double_state)));
        }

        // Two-high door placement check.
        if bname.ends_with("_door") {
            let above = BlockPos {
                x: target_pos.x,
                y: target_pos.y + 1,
                z: target_pos.z,
            };
            let above_state = self.get_block(dim, above)?;
            if !blocks::is_air(above_state) && !blocks::is_replaceable(above_state) {
                return Ok(None);
            }
            let lower = with_property(final_state, "half", "lower").unwrap_or(final_state);
            let upper = with_property(final_state, "half", "upper").unwrap_or(lower);
            let _ = self.set_block(dim, target_pos, lower)?;
            let _ = self.set_block(dim, above, upper)?;
            self.consume_player_slot_one(player_uuid, slot_idx);
            return Ok(Some((target_pos, lower)));
        }

        // Waterlogging if placed inside water source.
        if fluid_at(existing).is_some_and(|(fid, lvl, _)| fid == FluidId::WATER && lvl == 0)
            && let Some(wl) = with_property(final_state, "waterlogged", "true")
        {
            final_state = wl;
        }

        let _ = self.set_block(dim, target_pos, final_state)?;

        // Restore ShulkerBox contents from placed item's Container component.
        if (bname == "shulker_box" || bname.ends_with("_shulker_box"))
            && let Some(items) = stack.container_items()
        {
            let mut chest = std::array::from_fn(|_| None);
            for (i, slot) in items.into_iter().take(27).enumerate() {
                chest[i] = slot;
            }
            self.dim_runtime_mut(dim)
                .chest_slots
                .insert(target_pos, chest);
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
        let (dim, held) = {
            let p = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            (p.dimension, item.or_else(|| p.held_item_id()))
        };
        let chunk = ChunkPos {
            x: pos.x.div_euclid(16),
            z: pos.z.div_euclid(16),
        };
        self.ensure_chunk(dim, chunk)?;
        let current = self.get_block(dim, pos)?;
        let name = block_name(current).unwrap_or("");
        let sky_darkness = weather_sky_darkness(&self.weather);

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
                &mut rt.block_deltas,
                &mut rt.block_entities,
                self.world_tick,
                self.day_time,
                sky_darkness,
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
                &mut rt.block_deltas,
                &mut rt.block_entities,
                self.world_tick,
                self.day_time,
                sky_darkness,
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

        // 3. Bucket use (`use_bucket`)
        if let Some(held_id) = held
            && let Some(it_name) = items::item_name(held_id)
            && matches!(it_name, "bucket" | "water_bucket" | "lava_bucket")
        {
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
                &mut rt.block_deltas,
                &mut rt.block_entities,
                self.world_tick,
                self.day_time,
                sky_darkness,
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
                    false,
                    self.world_tick,
                )?
            };
            bridge.flush_to_adapter_and_relight(&mut self.pending_events);
            if outcome.success {
                if let Some(p) = self.players.get_mut(&player_uuid) {
                    let slot = usize::from(p.selected_slot.min(8));
                    if let Some(ref mut cur) = p.slots[slot] {
                        if cur.count > 1 {
                            cur.count -= 1;
                            let rem = p.give_item(outcome.result_item, 1);
                            if rem > 0 {
                                let drop_pos = p.position;
                                let _ =
                                    self.spawn_item_entity(dim, drop_pos, outcome.result_item, rem);
                            }
                        } else {
                            p.slots[slot] = Some(RuntimeItemStack::new(outcome.result_item, 1));
                        }
                    } else {
                        p.slots[slot] = Some(RuntimeItemStack::new(outcome.result_item, 1));
                    }
                    self.pending_events
                        .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
                }
                return Ok(true);
            }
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
                    let _ = self.set_block(dim, pos, VanillaBlockState::AIR);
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
                    }
                    if let Some(next_morning) = skip_night_to_day_time {
                        self.day_time = next_morning;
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
            &mut rt.block_deltas,
            &mut rt.block_entities,
            world_tick,
            day_time,
            sky_darkness,
        )
        .with_weather(is_raining, is_thundering);
        let mut pending_explosions = Vec::new();
        let mut pending_falling = Vec::new();
        let rs_before = rt.redstone.pending_ticks_len();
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
        let edited_end = bridge.edited_positions.len();
        let mut watch_positions = vec![pos];
        for &(ep, _) in &bridge.edited_positions[edited_start..edited_end] {
            watch_positions.push(ep);
        }
        let watch_states = collect_redstone_watch_states(&bridge, &watch_positions, edited_start);
        let queued_bt = std::mem::take(&mut bridge.queued_block_ticks);
        let queued_ft = std::mem::take(&mut bridge.queued_fluid_ticks);
        bridge.flush_to_adapter_and_relight(&mut self.pending_events);
        sync_redstone_shadows_after_call(rt, rs_before, &watch_states);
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
                    &mut rt.block_deltas,
                    &mut rt.block_entities,
                    self.world_tick,
                    self.day_time,
                    sky_darkness,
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
        let (dim, held, player_eid, player_effects) = {
            let p = self
                .players
                .get(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            (
                p.dimension,
                item.or_else(|| p.held_item_id()),
                p.entity_id,
                p.effects.clone(),
            )
        };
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
                            } else if let Some(dye_idx) = dye_color_from_item(it)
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
            && let Some(p) = self.players.get_mut(&player_uuid)
        {
            let _ = p.consume_item(it, 1);
            self.pending_events
                .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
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
        let Some(vehicle) = rt.entities.get_mut(vid) else {
            return false;
        };
        if let (Some(l), Some(r)) = (paddle_left, paddle_right)
            && apply_paddle_boat(vehicle, l, r)
        {
            return true;
        }
        step_mount_control(vehicle, input)
    }

    /// Attacks an entity (including `EnderDragon` parts, `EndCrystal`s, or players)
    /// with live attacker/defender combat modifiers, 5-tick shield warm-up, Thorns, and Totem rescue.
    pub fn attack_entity(
        &mut self,
        player_uuid: [u8; 16],
        target_id: i32,
        damage_override: Option<f32>,
    ) -> Result<bool, WorldRuntimeError> {
        let (
            dim,
            player_eid,
            attacker_pos,
            held_item,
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
                .get_mut(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            let ticks_since = p.last_attack_tick.map_or(100, |t| {
                u32::try_from(self.world_tick.saturating_sub(t)).unwrap_or(u32::MAX)
            });
            p.last_attack_tick = Some(self.world_tick);
            let held_stack = p.held_item();
            let held_id = held_stack.map(|s| s.item);
            let enchants = held_stack
                .map(RuntimeItemStack::enchantments)
                .unwrap_or_default();
            (
                dim_from_player(p),
                p.entity_id,
                p.position,
                held_id,
                enchants,
                ticks_since,
                p.effects.clone(),
                p.on_ground,
                p.fall_distance,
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
                melee_attack_with_shield_delay(
                    &attacker_state,
                    def,
                    &ench_refs,
                    held_item,
                    &weapon_enchants,
                    ticks_since_attack,
                    *shield_use_ticks,
                )
            });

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
            return Ok(true);
        }

        let final_dmg = damage_override
            .or_else(|| outcome.map(|o| o.final_damage))
            .unwrap_or(1.0);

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
                self.pending_events.push(RuntimeEvent::DragonBossBarUpdated);
                return Ok(true);
            }
        }

        if let Some(def_uuid) = defender_player_uuid {
            let died = if let Some(def_pl) = self.players.get_mut(&def_uuid) {
                if final_dmg > 0.0 {
                    let mut rem = final_dmg;
                    if def_pl.absorption > 0.0 {
                        let absorbed = def_pl.absorption.min(rem);
                        def_pl.absorption -= absorbed;
                        rem -= absorbed;
                    }
                    if rem > 0.0 {
                        def_pl.health = (def_pl.health - rem).max(0.0);
                    }
                    self.pending_events.push(RuntimeEvent::PlayerVitalsChanged {
                        player_uuid: def_uuid,
                    });
                }
                def_pl.health <= 0.0
            } else {
                false
            };
            let def_health = self.players.get(&def_uuid).map(|def_pl| def_pl.health);
            if let Some(ent) = self.dim_runtime_mut(dim).entities.get_mut(target_id) {
                if let Some(hp) = def_health {
                    ent.health = hp;
                    ent.data.set_health(hp);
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
            }
            if died {
                let _ = self.try_totem_rescue_player(def_uuid, false);
            } else {
                self.sync_player_entity_metadata(def_uuid);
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

        let mut hit_info: Option<(bool, EntityTypeId, [f64; 3], bool)> = None;
        {
            let rt = self.dim_runtime_mut(dim);
            let mut sweep_hits = Vec::new();
            if let Some(ent) = rt.entities.get_mut(target_id) {
                let ent_type = ent.type_id;
                let ent_pos = ent.pos;
                let ent_in_water = ent.in_water;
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
                if died {
                    ent.removed = true;
                }
                if let Some(out) = outcome
                    && out.sweep
                    && out.sweep_damage > 0.0
                {
                    sweep_hits.push((ent_pos, out.sweep_damage));
                }
                hit_info = Some((died, ent_type, ent_pos, ent_in_water));
            }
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
                            other.removed = true;
                            sweep_deaths.push(other.id);
                        }
                    }
                }
            }
            for dead_id in sweep_deaths {
                self.pending_events.push(RuntimeEvent::EntityRemoved {
                    dimension: dim,
                    entity_id: dead_id,
                });
            }
        }

        if let Some((died, ent_type, ent_pos, ent_in_water)) = hit_info {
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
            if died {
                self.pending_events.push(RuntimeEvent::EntityRemoved {
                    dimension: dim,
                    entity_id: target_id,
                });
                if let Some(meta) = entity_meta(ent_type) {
                    let table_name = format!("entities/{}", meta.name);
                    self.rng_seed = mob_behaviors::splitmix64(
                        self.rng_seed ^ (u64::try_from(target_id).unwrap_or(0)),
                    );
                    let mut rng = SplitMixLootRng::new(self.rng_seed);
                    let looting = weapon_enchants
                        .iter()
                        .find(|&&(id, _)| id == EnchantmentId::LOOTING)
                        .map_or(0, |&(_, lvl)| lvl);
                    let ctx = LootContext {
                        looting_level: looting,
                        killed_by_player: true,
                        entity_type: Some(meta.name),
                        in_open_water: ent_in_water,
                        tool: held_item,
                        ..LootContext::default()
                    };
                    if let Some(drops) = evaluate_loot_table_by_name(&table_name, &ctx, &mut rng) {
                        for drop in drops {
                            if drop.count > 0 && drop.item.is_valid() {
                                let stack = runtime_stack_from_loot_drop(&drop);
                                let _ = self.spawn_item_stack_entity(dim, ent_pos, stack);
                            }
                        }
                    }
                    if !matches!(meta.category, EntityCategory::Misc) {
                        let rt = self.dim_runtime_mut(dim);
                        if let Ok(xp_id) =
                            rt.entities
                                .spawn_entity(EntityTypeId::EXPERIENCE_ORB, dim, ent_pos)
                        {
                            if let Some(orb_ent) = rt.entities.get_mut(xp_id)
                                && let EntityKindState::XpOrb(ref mut orb) = orb_ent.kind
                            {
                                orb.value = if meta.category == EntityCategory::Monster {
                                    5
                                } else {
                                    2
                                };
                            }
                            self.pending_events.push(RuntimeEvent::EntitySpawned {
                                dimension: dim,
                                entity_id: xp_id,
                            });
                        }
                    }
                }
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
        let Some((dim, eid)) = self.players.get_mut(&uuid).map(|p| {
            let old_y = p.position[1];
            if on_ground {
                p.fall_distance = 0.0;
            } else if position[1] < old_y {
                p.fall_distance += (old_y - position[1]) as f32;
            }
            p.position = position;
            p.yaw = yaw;
            p.pitch = pitch;
            p.on_ground = on_ground;
            if let Some(c) = crouching {
                p.crouching = c;
            }
            if let Some(s) = sprinting {
                p.sprinting = s;
            }
            (p.dimension, p.entity_id)
        }) else {
            return;
        };
        if let Some(ent) = self.dim_runtime_mut(dim).entities.get_mut(eid) {
            ent.pos = position;
            ent.yaw = yaw;
            ent.pitch = pitch;
            ent.on_ground = on_ground;
        }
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
        if from_dim != to_dim {
            let _ = self.close_container(player_uuid);
            self.dim_runtime_mut(from_dim)
                .entities
                .remove_entity(old_eid);
            let new_eid =
                self.dim_runtime_mut(to_dim)
                    .entities
                    .spawn_player(player_uuid, to_dim, dest_pos);
            if let Some(p) = self.players.get_mut(&player_uuid) {
                p.dimension = to_dim;
                p.entity_id = new_eid;
                p.position = dest_pos;
                p.velocity = [0.0; 3];
            }
            self.sync_player_entity_metadata(player_uuid);
        } else {
            let eid = if let Some(p) = self.players.get_mut(&player_uuid) {
                p.position = dest_pos;
                p.velocity = [0.0; 3];
                Some(p.entity_id)
            } else {
                None
            };
            if let Some(id) = eid
                && let Some(e) = self.dim_runtime_mut(to_dim).entities.get_mut(id)
            {
                e.pos = dest_pos;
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
            let mut main_id = p.slots[main_idx].as_ref().map(|s| s.item);
            let mut off_id = p.slots[40].as_ref().map(|s| s.item);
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
            if out.consumed_offhand {
                if let Some(st) = p.slots[40].as_mut() {
                    if st.count > 1 {
                        st.count -= 1;
                    } else {
                        p.slots[40] = None;
                    }
                }
            } else if out.consumed_mainhand
                && let Some(st) = p.slots[main_idx].as_mut()
            {
                if st.count > 1 {
                    st.count -= 1;
                } else {
                    p.slots[main_idx] = None;
                }
            }
            p.health = vitals.health.max(1.0);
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

    /// Applies damage of `kind` to `player_uuid` with full armor, toughness, enchant EPF,
    /// Resistance, absorption, Totem of Undying rescue, and Thorns retaliation.
    pub fn apply_player_damage(
        &mut self,
        player_uuid: [u8; 16],
        raw_damage: f32,
        kind: DamageKind,
        attacker_entity_id: Option<i32>,
    ) -> Result<f32, WorldRuntimeError> {
        if raw_damage <= 0.0 {
            return Ok(0.0);
        }
        let (dim, final_dmg, died, armor_enchants, abs_changed) = {
            let p = self
                .players
                .get_mut(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            if p.health <= 0.0 {
                return Ok(0.0);
            }
            let (armor, toughness, _, enchants) = player_armor_defense(p);
            let after_armor = if kind.bypasses_armor() {
                raw_damage
            } else {
                damage_after_armor(raw_damage, armor, toughness, 0)
            };
            let resistance_lvl = p
                .effects
                .amplifier(EffectId::RESISTANCE)
                .map_or(0, |a| a.saturating_add(1));
            let ench_slices: Vec<&[(EnchantmentId, u8)]> =
                enchants.iter().map(|(_, list)| list.as_slice()).collect();
            let epf = if kind.bypasses_enchantments() {
                0
            } else {
                combat_effects::calculate_epf(&ench_slices, kind)
            };
            let mut reduced = damage_after_magic_absorb(after_armor, epf);
            if resistance_lvl > 0 && kind != DamageKind::Void && kind != DamageKind::Starve {
                let mult = (1.0 - f32::from(resistance_lvl) * 0.2).max(0.0);
                reduced *= mult;
            }
            let mut rem = reduced.max(0.0);
            let mut abs_changed = false;
            if p.absorption > 0.0 && rem > 0.0 {
                let absorbed = rem.min(p.absorption);
                p.absorption -= absorbed;
                rem -= absorbed;
                abs_changed = true;
            }
            let before = p.health;
            p.health = (p.health - rem).max(0.0);
            let lost = (before - p.health).max(0.0);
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
        self.day_time = self.day_time.saturating_add(1);
        self.explosions_this_tick = 0;
        self.dimensions.advance_time(1);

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

        // 1. Weather (`WeatherState::tick_weather`)
        self.rng_seed = mob_behaviors::splitmix64(self.rng_seed ^ self.world_tick);
        let mut rng = TickRng::new(self.rng_seed);
        let _weather_events = self.weather.tick_weather(&mut rng, true);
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

        // 3. Player potion/effects, item/XP pickups & portal travel checks
        let uuids: Vec<[u8; 16]> = self.players.keys().copied().collect();
        for uuid in uuids {
            let mut fatal_effect = false;
            let mut effect_health_delta = 0.0_f32;
            if let Some(player) = self.players.get_mut(&uuid) {
                player.shield_disable_ticks = player.shield_disable_ticks.saturating_sub(1);
                if player.shield_blocking && player.shield_disable_ticks == 0 {
                    player.shield_use_ticks = player.shield_use_ticks.saturating_add(1);
                } else {
                    player.shield_use_ticks = 0;
                }
                let abs_cap = player.effects.absorption_amount();
                if player.absorption > abs_cap {
                    player.absorption = abs_cap;
                }
                let tick_outcome =
                    player
                        .effects
                        .tick(player.health, player.max_health, player.food);
                if !tick_outcome.expired.is_empty() {
                    self.pending_events
                        .push(RuntimeEvent::PlayerEffectsChanged { player_uuid: uuid });
                }
                let health_before_effects = player.health;
                if tick_outcome.heal > 0.0 && player.health > 0.0 {
                    player.health = (player.health + tick_outcome.heal).min(player.max_health);
                    self.pending_events
                        .push(RuntimeEvent::PlayerVitalsChanged { player_uuid: uuid });
                }
                let total_dmg = tick_outcome.damage + tick_outcome.magic_damage;
                if total_dmg > 0.0 && player.health > 0.0 {
                    player.health = (player.health - total_dmg).max(0.0);
                    fatal_effect = player.health <= 0.0;
                    if !fatal_effect {
                        self.pending_events
                            .push(RuntimeEvent::PlayerVitalsChanged { player_uuid: uuid });
                    }
                }
                effect_health_delta = player.health - health_before_effects;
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
            if !rescued_by_totem {
                self.sync_player_entity_metadata_inner(uuid, false, effect_health_delta);
            }
            self.collect_pickups_for_player(uuid);
            self.check_player_portal(uuid)?;
        }

        // 4. End Dragon fight if End is active
        if self.end.adapter.is_some() || self.dragon_arena_initialized {
            if !self.dragon_arena_initialized {
                let _ = self.initialize_end_arena_if_needed();
            }
            let sky_dark = weather_sky_darkness(&self.weather);
            let mut pending_explosions = Vec::new();
            let mut pending_falling = Vec::new();
            {
                let dim_state = self.dimensions.dimension_mut(DimensionId::End);
                let mut bridge = DimWorldBridge::new(
                    DimensionId::End,
                    dim_state,
                    self.end.adapter.as_mut(),
                    &mut self.end.block_deltas,
                    &mut self.end.block_entities,
                    self.world_tick,
                    self.day_time,
                    sky_dark,
                );
                let mut ev = BufferedEntityEvents::new(DimensionId::End);
                let _ = self
                    .dragon_fight
                    .tick(&mut bridge, &mut self.end.entities, &mut ev);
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

    fn step_single_dimension(
        &mut self,
        dim: DimensionId,
        report: &mut TickStepReport,
    ) -> Result<(), WorldRuntimeError> {
        let sky_dark = weather_sky_darkness(&self.weather);
        let weather_snapshot = self.weather.clone();
        let random_tick_speed = self.config.random_tick_speed;
        let world_tick = self.world_tick;
        let day_time = self.day_time;
        self.rng_seed = mob_behaviors::splitmix64(self.rng_seed ^ world_tick);
        let mut rng = TickRng::new(self.rng_seed);

        let mut pending_explosions = Vec::new();
        let mut pending_falling = Vec::new();

        // Snapshot center chunk env before mutably borrowing DimensionState
        let center = self.dim_runtime(dim).center;
        let geom = dim.geometry();
        let mut env_snapshots = Vec::new();
        if random_tick_speed > 0 {
            let ds = self.dimensions.dimension(dim);
            for dz in -1..=1_i32 {
                for dx in -1..=1_i32 {
                    let cpos = ChunkPos {
                        x: center.x + dx,
                        z: center.z + dz,
                    };
                    if ds.light_data(cpos).is_some() {
                        env_snapshots.push((cpos, EnvSnapshot::for_chunk(ds, cpos, geom)));
                    }
                }
            }
        }

        {
            let dim_state = self.dimensions.dimension_mut(dim);
            let rt = match dim {
                DimensionId::Overworld => &mut self.overworld,
                DimensionId::Nether => &mut self.nether,
                DimensionId::End => &mut self.end,
            };

            for furnace in rt.furnaces.values_mut() {
                Self::tick_furnace(furnace);
            }
            for stand in rt.brewing_stands.values_mut() {
                let _ = stand.tick();
            }
            let changed_containers = sync_containers_to_redstone(rt);
            let fluid_cfg = FluidRuleConfig::default();
            let mut bridge = DimWorldBridge::new(
                dim,
                dim_state,
                rt.adapter.as_mut(),
                &mut rt.block_deltas,
                &mut rt.block_entities,
                world_tick,
                day_time,
                sky_dark,
            )
            .with_weather(
                weather_snapshot.is_raining(),
                weather_snapshot.is_thundering(),
            );
            let mut scheduled_tnt_positions: Vec<BlockPos> = Vec::new();
            let mut sponge_check_positions: Vec<BlockPos> = Vec::new();
            let edited_rs_start = bridge.edited_positions.len();
            let rs_before_tick = rt.redstone.pending_ticks_len();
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

                let landed = rt.falling_blocks.tick_all(&mut bridge, &mut ev, &mut rng);
                report.falling_blocks_ticked += landed.len();

                let due = rt
                    .scheduled_ticks
                    .drain_due_ticks(world_tick, MAX_WORLD_TICKS_PER_STEP);
                report.scheduled_ticks += due.len();
                for tick in due {
                    rt.scheduled_ticks_shadow
                        .remove(&(tick.pos, tick.kind, tick.trigger_tick));
                    match tick.kind {
                        TickKind::Block => {
                            let mut local_q = ScheduledTickQueue::new();
                            let step = local_q.execute_block_tick(
                                &mut bridge,
                                &mut ev,
                                &mut rt.falling_blocks,
                                tick.pos,
                                world_tick,
                                &mut rng,
                            );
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

                for (cpos, env) in &env_snapshots {
                    for sec_idx in 0..geom.section_count {
                        let sec_y = (geom.min_y >> 4) + (sec_idx as i32);
                        let _ = RandomTickEngine::tick_section(
                            &mut bridge,
                            env,
                            &mut ev,
                            *cpos,
                            sec_y,
                            random_tick_speed,
                            &mut rng,
                        );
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

                // Villager workstation/bed claims & Iron Golem village spawning
                let mut claimed_workstations = BTreeSet::new();
                let mut claimed_beds = BTreeSet::new();
                let mut villager_ids = Vec::new();
                for e in rt.entities.entities() {
                    if !e.removed
                        && e.type_id == EntityTypeId::VILLAGER
                        && let EntityKindState::Mob(ref b) = e.kind
                        && let Some(ref v) = b.villager
                    {
                        if let Some(wp) = v.workstation_pos {
                            claimed_workstations.insert(wp);
                        }
                        if let Some(bp) = v.bed_pos {
                            claimed_beds.insert(bp);
                        }
                        if !b.is_baby && !v.is_wandering_trader {
                            villager_ids.push(e.id);
                        }
                    }
                }
                for &vid in &villager_ids {
                    let Some((vpos, needs_ws, needs_bed)) = rt.entities.get(vid).and_then(|e| {
                        let EntityKindState::Mob(ref b) = e.kind else {
                            return None;
                        };
                        let v = b.villager.as_ref()?;
                        Some((e.pos, v.workstation_pos.is_none(), v.bed_pos.is_none()))
                    }) else {
                        continue;
                    };
                    if !needs_ws && !needs_bed {
                        continue;
                    }
                    let vx = vpos[0].floor() as i32;
                    let vy = vpos[1].floor() as i32;
                    let vz = vpos[2].floor() as i32;
                    let mut found_ws = None;
                    let mut found_bed = None;
                    for dy in -1..=2_i32 {
                        for dz in -4..=4_i32 {
                            for dx in -4..=4_i32 {
                                let bpos = BlockPos {
                                    x: vx + dx,
                                    y: vy + dy,
                                    z: vz + dz,
                                };
                                let Ok(bst) = bridge.get_block(bpos) else {
                                    continue;
                                };
                                if needs_ws
                                    && found_ws.is_none()
                                    && !claimed_workstations.contains(&bpos)
                                    && profession_for_workstation(bst).is_some()
                                {
                                    found_ws = Some((bpos, bst));
                                }
                                if needs_bed
                                    && found_bed.is_none()
                                    && !claimed_beds.contains(&bpos)
                                    && block_name(bst).is_some_and(|n| n.ends_with("_bed"))
                                {
                                    found_bed = Some(bpos);
                                }
                            }
                        }
                    }
                    if let Some(ent) = rt.entities.get_mut(vid) {
                        if let Some((bpos, bst)) = found_ws
                            && claim_workstation(ent, bpos, bst, world_tick ^ (vid as u64))
                                .is_some()
                        {
                            claimed_workstations.insert(bpos);
                        }
                        if let Some(bed_bp) = found_bed
                            && let EntityKindState::Mob(ref mut b) = ent.kind
                            && let Some(ref mut v) = b.villager
                        {
                            v.bed_pos = Some(bed_bp);
                            claimed_beds.insert(bed_bp);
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
                rt.entities
                    .tick_non_mob_entities(&mut bridge, &mut entity_ev);
                let reports = tick_shard_entities(&mut rt.entities, &mut bridge, &mut entity_ev);
                report.mobs_ticked += reports.len();
                entity_ev.flush_into(
                    &mut rt.entities,
                    &mut self.pending_events,
                    &mut pending_explosions,
                    &mut pending_falling,
                );

                for vid in villager_ids {
                    if let Ok(Some(golem_id)) =
                        try_spawn_iron_golem(&mut rt.entities, vid, world_tick)
                    {
                        self.pending_events.push(RuntimeEvent::EntitySpawned {
                            dimension: dim,
                            entity_id: golem_id,
                        });
                    }
                }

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
                    live_ids_after.insert(ent.id);
                    if !before_ids.contains(&ent.id) && !spawned_already.contains(&ent.id) {
                        self.pending_events.push(RuntimeEvent::EntitySpawned {
                            dimension: dim,
                            entity_id: ent.id,
                        });
                    }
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
            sync_redstone_shadows_after_call(rt, rs_before_tick, &watch_states);
            flush_bridge_ticks(dim_state, rt, world_tick, queued_bt, queued_ft);

            if day_time % 24_000 == 2_000 {
                let day = day_time / 24_000;
                for ent in rt.entities.entities_mut() {
                    if let EntityKindState::Mob(ref mut brain) = ent.kind
                        && let Some(ref mut v) = brain.villager
                    {
                        let _ = restock_villager(v, day);
                    }
                }
            }
            rt.entities.purge_removed();
        }

        report.explosions_triggered += pending_explosions.len();
        for (edim, epos, power, fire, brk) in pending_explosions {
            let _ = self.apply_explosion(edim, epos, power, fire, brk);
        }
        Ok(())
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
        if f.burn_time == 0
            && let Some(fuel) = f.fuel.as_mut()
        {
            let ticks = vanilla_fuel_burn_ticks(fuel.item);
            if ticks > 0 {
                f.burn_time = ticks;
                f.burn_duration = ticks;
                fuel.count -= 1;
                if fuel.count == 0 {
                    f.fuel = None;
                }
            }
        }
        if f.burn_time > 0 {
            f.burn_time -= 1;
            f.cook_total = rec.effective_cooking_time().max(1);
            f.cook_progress = f.cook_progress.saturating_add(1);
            if f.cook_progress >= f.cook_total {
                f.cook_progress = 0;
                if let Some(inp) = f.input.as_mut() {
                    inp.count -= 1;
                    if inp.count == 0 {
                        f.input = None;
                    }
                }
                let result_vid = VanillaItemId(u32::from(rec.result_item));
                match f.output.as_mut() {
                    Some(out) if out.item == result_vid => {
                        out.count = out.count.saturating_add(1).min(64);
                    }
                    None => {
                        f.output = Some(RuntimeItemStack::new(result_vid, 1));
                    }
                    _ => {}
                }
            }
        } else {
            f.cook_progress = f.cook_progress.saturating_sub(2);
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
        let block = self.get_block(dim, pos)?;
        let name = block_name(block).unwrap_or("");
        if name == "nether_portal" && matches!(dim, DimensionId::Overworld | DimensionId::Nether) {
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
            let ready = self
                .players
                .get_mut(&uuid)
                .is_some_and(|p| p.portal_tracker.tick(true, false));
            if ready {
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
                    &mut rt.block_deltas,
                    &mut rt.block_entities,
                    self.world_tick,
                    self.day_time,
                    sky_dark,
                );
                let outcome =
                    travel_nether_portal(dim, pos, &mut bridge, PortalAxis::X, yaw, pitch)?;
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
                &mut rt.block_deltas,
                &mut rt.block_entities,
                self.world_tick,
                self.day_time,
                sky_dark,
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
                &mut self.end.block_deltas,
                &mut self.end.block_entities,
                self.world_tick,
                self.day_time,
                sky_dark,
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
        let _ = self.close_container(player_uuid);
        let (dim, pos, old_level, drops) = {
            let player = self
                .players
                .get_mut(&player_uuid)
                .ok_or(WorldRuntimeError::PlayerNotFound)?;
            player.health = 0.0;
            player.effects = EffectSet::new();
            player.shield_blocking = false;
            player.shield_disable_ticks = 0;
            let mut drops = Vec::new();
            let old_level = player.xp_level;
            if !self.keep_inventory {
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
        if !self.keep_inventory {
            for stack in drops {
                let _ = self.spawn_item_stack_entity(dim, pos, stack);
            }
            let xp_drop = (old_level.saturating_mul(7)).min(100);
            if xp_drop > 0 {
                let rt = self.dim_runtime_mut(dim);
                if let Ok(xp_id) = rt
                    .entities
                    .spawn_entity(EntityTypeId::EXPERIENCE_ORB, dim, pos)
                {
                    if let Some(orb) = rt.entities.get_mut(xp_id)
                        && let EntityKindState::XpOrb(ref mut st) = orb.kind
                    {
                        st.value = xp_drop;
                    }
                    self.pending_events.push(RuntimeEvent::EntitySpawned {
                        dimension: dim,
                        entity_id: xp_id,
                    });
                }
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
                if self
                    .get_block(rdim, rpos)
                    .ok()
                    .and_then(block_name)
                    .is_some_and(|n| n.ends_with("_bed") || n == "respawn_anchor")
                {
                    target_dim = rdim;
                    target_block = rpos;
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
        }
        let p = self
            .players
            .get_mut(&player_uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        p.position = dest_pos;
        p.velocity = [0.0; 3];
        p.health = p.max_health;
        p.food = 20;
        p.saturation = 5.0;
        p.exhaustion = 0.0;
        p.air_ticks = 300;
        p.fall_distance = 0.0;
        p.effects = EffectSet::new();
        p.open_container = None;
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

    fn allocate_player_container_id(&self, player_uuid: [u8; 16]) -> u8 {
        let prev = self
            .players
            .get(&player_uuid)
            .and_then(|p| p.open_container.as_ref().map(|(cid, _, _)| *cid))
            .unwrap_or(0);
        if prev >= 100 || prev == 0 {
            1
        } else {
            prev + 1
        }
    }

    pub fn open_block_container(
        &mut self,
        player_uuid: [u8; 16],
        pos: BlockPos,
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
                    RuntimeContainerKind::DoubleChest {
                        partner_pos: partner,
                    }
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
        }
        self.player_menus.insert(player_uuid, session);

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

    pub fn close_container(&mut self, player_uuid: [u8; 16]) -> Option<u8> {
        let open_kind = self
            .players
            .get(&player_uuid)
            .and_then(|p| p.open_container.as_ref().map(|(_, k, _)| k.clone()));
        let mut return_items: Vec<RuntimeItemStack> = Vec::new();
        let closed_id = if let Some(session) = self.player_menus.remove(&player_uuid) {
            match open_kind {
                None
                | Some(RuntimeContainerKind::Inventory | RuntimeContainerKind::CraftingTable) => {
                    return_items.extend(session.craft_slots.into_iter().flatten());
                }
                Some(
                    RuntimeContainerKind::EnchantingTable
                    | RuntimeContainerKind::Anvil
                    | RuntimeContainerKind::Grindstone
                    | RuntimeContainerKind::Merchant { .. },
                ) => {
                    return_items.extend(session.temp_slots.into_iter().take(2).flatten());
                }
                Some(RuntimeContainerKind::Stonecutter) => {
                    return_items.extend(session.temp_slots.into_iter().take(1).flatten());
                }
                Some(RuntimeContainerKind::SmithingTable) => {
                    return_items.extend(session.temp_slots.into_iter().take(3).flatten());
                }
                Some(_) => {}
            }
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
                let _ = self.spawn_item_stack_entity(dim, pos, stack);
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

    pub fn click_container(
        &mut self,
        player_uuid: [u8; 16],
        container_id: u8,
        slot_num: i16,
        button_num: i8,
        mode: ContainerClickMode,
        creative: bool,
    ) -> Result<ContainerClickResult, WorldRuntimeError> {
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
                                        full.count = cur.max_stack_size();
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
                                        let max_s = cur.max_stack_size();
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
        if slot_num == -999 {
            if mode == ContainerClickMode::Pickup && matches!(button_num, 0 | 1) {
                let drop_stack = if let Some(p) = self.players.get_mut(&player_uuid) {
                    if let Some(ref mut cur) = p.cursor {
                        if button_num == 0 || cur.count <= 1 {
                            p.cursor.take().map(|s| (p.dimension, p.position, s))
                        } else {
                            cur.count -= 1;
                            let mut one = cur.clone();
                            one.count = 1;
                            Some((p.dimension, p.position, one))
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some((ddim, dpos, st)) = drop_stack {
                    let _ = self.spawn_item_stack_entity(ddim, dpos, st);
                }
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
                | ContainerClickMode::Swap => {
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
                            _ => false,
                        };
                        accepted = took;
                        if took && mode != ContainerClickMode::Swap {
                            if let Some(p) = self.players.get_mut(&player_uuid) {
                                p.cursor = cursor;
                            }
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
                            if items::item_meta(st.item).and_then(|m| m.equip_slot)
                                == Some(EquipSlot::Offhand)
                                && working[45].is_none()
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
                    let ok_a = b
                        .as_ref()
                        .is_none_or(|st| can_place_in_menu_slot(&kind, slot_idx, st));
                    let ok_b = a
                        .as_ref()
                        .is_none_or(|st| can_place_in_menu_slot(&kind, target_idx, st));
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
                        let _ = self.spawn_item_stack_entity(pdim, ppos, dropped);
                    }
                }
            }
            ContainerClickMode::PickupAll => {
                if let Some(ref mut c_st) = cursor {
                    let max_s = c_st.max_stack_size();
                    if c_st.count < max_s {
                        for (idx, slot) in working.iter_mut().enumerate() {
                            if c_st.count >= max_s {
                                break;
                            }
                            if is_output_menu_slot(&kind, idx) {
                                continue;
                            }
                            if let Some(s_st) = slot
                                && s_st.can_stack_with(c_st)
                            {
                                let room = max_s.saturating_sub(c_st.count);
                                let take = s_st.count.min(room);
                                c_st.count += take;
                                s_st.count -= take;
                                if s_st.count == 0 {
                                    *slot = None;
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
                        let opts =
                            combat_effects::enchant_table_options(eseed, shelves, item_stack.item);
                        let opt = &opts[btn];
                        if opt.cost > 0 && xp_lvl >= opt.cost && !opt.enchantments.is_empty() {
                            if items::item_name(item_stack.item) == Some("book")
                                && let Some(eb) = items::item_from_name("enchanted_book")
                            {
                                item_stack.item = eb;
                                item_stack.with_enchantments(&opt.enchantments, true);
                            } else {
                                item_stack.with_enchantments(&opt.enchantments, false);
                            }
                            if let Some(p) = self.players.get_mut(&player_uuid) {
                                p.xp_level = p.xp_level.saturating_sub(u32::from(lapis_cost));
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
        let cleaned: String = name.chars().filter(|c| !c.is_control()).take(50).collect();
        if let Some(sess) = self.player_menus.get_mut(&player_uuid) {
            sess.rename_text = cleaned;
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
        (block_name(pstate) == Some(bname) && get_property(pstate, "facing") == Some(facing))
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
            out.push(
                self.evaluate_crafting(&grid)
                    .map(|o| RuntimeItemStack::from_crafting_output(&o)),
            );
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
                out.push(
                    self.evaluate_crafting(&grid)
                        .map(|o| RuntimeItemStack::from_crafting_output(&o)),
                );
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
                if let Some(b) = pos.and_then(|bp| rt.brewing_stands.get(&bp)) {
                    for bslot in b.bottles {
                        out.push(bslot.map(|bt| {
                            let mut s = RuntimeItemStack::new(bt.item, 1);
                            s.with_potion_id(Some(bt.potion));
                            s
                        }));
                    }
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
                    let b = self
                        .dim_runtime_mut(dim)
                        .brewing_stands
                        .entry(bp)
                        .or_default();
                    for i in 0..3 {
                        b.bottles[i] = working.get(i).cloned().flatten().map(|s| BrewingBottle {
                            item: s.item,
                            potion: s.potion_id().unwrap_or(PotionId::WATER),
                        });
                    }
                    b.reagent = working.get(3).cloned().flatten().map(|s| s.item);
                    if b.fuel_points == 0
                        && let Some(ref fstack) = working.get(4).cloned().flatten()
                        && items::item_name(fstack.item) == Some("blaze_powder")
                    {
                        let _ = b.add_blaze_powder();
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
        let nbt_payload = build_vanilla_block_entity_nbt(pos, be_type, existing);
        let rec = BlockEntityRecord {
            pos,
            be_type,
            nbt_payload: nbt_payload.clone(),
        };
        self.dim_runtime_mut(dim).block_entities.insert(pos, rec);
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
                let out = self.player_menus.get(&player_uuid).and_then(|sess| {
                    sess.temp_slots[0].as_ref().and_then(|left| {
                        let anvil_l = AnvilItem {
                            item: left.item,
                            count: left.count,
                            damage: left.damage,
                            repair_cost: left.repair_cost(),
                            custom_name: left.custom_name_text(),
                            enchantments: left.enchantments(),
                        };
                        let anvil_r = sess.temp_slots[1].as_ref().map(|right| AnvilItem {
                            item: right.item,
                            count: right.count,
                            damage: right.damage,
                            repair_cost: right.repair_cost(),
                            custom_name: right.custom_name_text(),
                            enchantments: right.enchantments(),
                        });
                        let rename =
                            (!sess.rename_text.is_empty()).then_some(sess.rename_text.as_str());
                        self.combine_anvil(&anvil_l, anvil_r.as_ref(), rename, false)
                            .ok()
                            .map(|res| {
                                let mut stack = left.clone();
                                stack.damage = res.result.damage;
                                let is_book =
                                    items::item_name(stack.item) == Some("enchanted_book");
                                stack.with_enchantments(&res.result.enchantments, is_book);
                                stack.with_custom_name(res.result.custom_name.as_deref());
                                stack.with_repair_cost(res.result.repair_cost);
                                stack
                            })
                    })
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
                        (Some(t), Some(b), Some(a)) => {
                            smithing_craft(t.item, b.item, a.item).map(|res| {
                                let mut stack = b.clone();
                                stack.item = res.result_item;
                                if let (Some(pat), Some(mat)) =
                                    (res.trim_pattern, res.trim_material)
                                {
                                    stack.with_armor_trim(pat, mat);
                                }
                                stack
                            })
                        }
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
                let Some((l_item, r_item, rename_str, xp_lvl)) = (|| {
                    let sess = self.player_menus.get(&player_uuid)?;
                    let p = self.players.get(&player_uuid)?;
                    let left = sess.temp_slots[0].as_ref()?;
                    let l_anvil = AnvilItem {
                        item: left.item,
                        count: left.count,
                        damage: left.damage,
                        repair_cost: left.repair_cost(),
                        custom_name: left.custom_name_text(),
                        enchantments: left.enchantments(),
                    };
                    let r_anvil = sess.temp_slots[1].as_ref().map(|right| AnvilItem {
                        item: right.item,
                        count: right.count,
                        damage: right.damage,
                        repair_cost: right.repair_cost(),
                        custom_name: right.custom_name_text(),
                        enchantments: right.enchantments(),
                    });
                    Some((l_anvil, r_anvil, sess.rename_text.clone(), p.xp_level))
                })() else {
                    return false;
                };
                let rename = (!rename_str.is_empty()).then_some(rename_str.as_str());
                let Ok(res) = self.combine_anvil(&l_item, r_item.as_ref(), rename, creative) else {
                    return false;
                };
                if !creative && xp_lvl < res.level_cost {
                    return false;
                }
                if !creative && let Some(p) = self.players.get_mut(&player_uuid) {
                    p.xp_level = p.xp_level.saturating_sub(res.level_cost);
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
                    sess.rename_text.clear();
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
                        p.add_xp(xp);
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
            RuntimeContainerKind::EnchantingTable => {
                if let Some(sess) = self.player_menus.get(&player_uuid) {
                    let opts = sess.temp_slots[0].as_ref().map(|s| {
                        combat_effects::enchant_table_options(
                            sess.enchant_seed,
                            sess.bookshelf_count,
                            s.item,
                        )
                    });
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
                let cost = self
                    .player_menus
                    .get(&player_uuid)
                    .and_then(|sess| {
                        let left = sess.temp_slots[0].as_ref()?;
                        let anvil_l = AnvilItem {
                            item: left.item,
                            count: left.count,
                            damage: left.damage,
                            repair_cost: left.repair_cost(),
                            custom_name: left.custom_name_text(),
                            enchantments: left.enchantments(),
                        };
                        let anvil_r = sess.temp_slots[1].as_ref().map(|right| AnvilItem {
                            item: right.item,
                            count: right.count,
                            damage: right.damage,
                            repair_cost: right.repair_cost(),
                            custom_name: right.custom_name_text(),
                            enchantments: right.enchantments(),
                        });
                        let rename =
                            (!sess.rename_text.is_empty()).then_some(sess.rename_text.as_str());
                        self.combine_anvil(&anvil_l, anvil_r.as_ref(), rename, false)
                            .ok()
                            .map(|res| res.level_cost as i16)
                    })
                    .unwrap_or(0);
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
        if !changed_menu_slots.is_empty() {
            self.pending_events
                .push(RuntimeEvent::PlayerInventoryChanged { player_uuid });
        }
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
                    && let Some((_, _, Some(open_p))) = p.open_container
                    && (open_p == target_pos
                        || matches!(
                            kind,
                            RuntimeContainerKind::DoubleChest { partner_pos } if open_p == *partner_pos
                        ))
                {
                    viewer_uuids.push(uid);
                }
            }
        }
        if !viewer_uuids.contains(&player_uuid) {
            viewer_uuids.push(player_uuid);
        }
        let container_data = self.build_container_data(player_uuid, kind, pos);
        ContainerClickResult {
            accepted,
            container_id,
            viewer_uuids,
            changed_menu_slots,
            cursor,
            container_data,
            xp_changed,
            merchant_offers_changed,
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
        for (&pos, slots) in &rt.small_containers {
            if slots.is_empty() {
                continue;
            }
            let be_type = self
                .get_block(dim, pos)
                .ok()
                .and_then(vanilla_block_entity_type)
                .map_or(5, |t| t.0);
            let payload = encode_small_container_v3(slots);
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
            .map(|(&pos, f)| StoredFurnaceV3 {
                pos,
                input: f.input.as_ref().map(RuntimeItemStack::to_stored_v3),
                fuel: f.fuel.as_ref().map(RuntimeItemStack::to_stored_v3),
                output: f.output.as_ref().map(RuntimeItemStack::to_stored_v3),
                burn_time: f.burn_time,
                burn_duration: f.burn_duration,
                cook_progress: f.cook_progress,
                cook_total: f.cook_total,
                blast_or_smoker: f.blast_or_smoker,
            })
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
                .redstone_ticks_shadow
                .iter()
                .filter(|t| t.target_tick > rs_tick)
                .copied()
                .collect(),
            pending_block_events: rt.redstone_block_events_shadow.clone(),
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
        let mut ground_entries = Vec::new();
        for ent in rt.entities.entities() {
            if ent.removed || ent.type_id == EntityTypeId::PLAYER {
                continue;
            }
            let dropped = rt.dropped_stacks.get(&ent.id);
            entities.push(entity_instance_to_stored_v3_with_stack(ent, dropped));
            if let EntityKindState::Item(it) = &ent.kind {
                let stack_v3 = if let Some(ds) = dropped {
                    ds.to_stored_v3()
                } else {
                    StoredStackV3::plain(it.item.0, u32::from(it.count))
                };
                ground_entries.push(StoredRegionGroundItem {
                    id: u64::try_from(ent.id.max(0)).unwrap_or(0),
                    position: BlockPos {
                        x: ent.pos[0].floor() as i32,
                        y: ent.pos[1].floor() as i32,
                        z: ent.pos[2].floor() as i32,
                    },
                    stack: stack_v3.to_legacy(),
                    available_at: self.world_tick,
                });
            }
        }
        let next_ground_id = ground_entries
            .iter()
            .map(|e| e.id.saturating_add(1))
            .max()
            .unwrap_or(1);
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
                next_id: next_ground_id,
                entries: ground_entries,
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

        let players: Vec<StoredPlayerV3> = self
            .players
            .values()
            .map(RuntimePlayer::to_stored_v3)
            .collect();

        Ok(RegionCheckpointV3 {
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
        self.dim_runtime_mut(dim).center = stored_dim.center;
        if dim == DimensionId::Overworld || has_state {
            self.ensure_dimension_adapter(dim, stored_dim.center)?;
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
                &mut rt.block_deltas,
                &mut rt.block_entities,
                self.world_tick,
                self.day_time,
                sky_dark,
            );
            for &(pos, raw_state) in &stored_dim.block_deltas {
                let state = VanillaBlockState(raw_state);
                if state.is_valid() {
                    let _ = bridge.set_block(pos, state);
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
            if let Some(small_slots) = decode_small_container_v3(&be.nbt_payload) {
                self.dim_runtime_mut(dim)
                    .small_containers
                    .insert(be.pos, small_slots);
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
            rt.redstone_base_tick = stored_dim.redstone.current_tick;
            rt.redstone_ticks_shadow = stored_dim.redstone.pending_ticks.clone();
            rt.redstone_block_events_shadow = stored_dim.redstone.pending_block_events.clone();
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
            for rt_tick in &stored_dim.redstone.pending_ticks {
                let delay = u32::try_from(
                    rt_tick
                        .target_tick
                        .saturating_sub(stored_dim.redstone.current_tick)
                        .max(1),
                )
                .unwrap_or(u32::MAX);
                schedule_tick_tracked(
                    rt,
                    rt_tick.pos,
                    TickKind::Redstone,
                    delay,
                    cur_tick,
                    rt_tick.priority,
                );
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

        for be in &stored_dim.redstone.pending_block_events {
            self.pending_events.push(RuntimeEvent::BlockEvent {
                dimension: dim,
                pos: be.pos,
                event_id: be.event_id,
                param: be.param,
            });
        }

        let mut restored_item_signatures: Vec<(BlockPos, u32, u8)> = Vec::new();
        for ent in &stored_dim.entities {
            let tid = EntityTypeId(ent.type_id);
            if let Ok(eid) = self
                .dim_runtime_mut(dim)
                .entities
                .spawn_entity(tid, dim, ent.position)
            {
                let mut dropped_restore: Option<RuntimeItemStack> = None;
                if let Some(inst) = self.dim_runtime_mut(dim).entities.get_mut(eid) {
                    inst.uuid = ent.uuid;
                    inst.vel = ent.velocity;
                    inst.yaw = ent.rotation[0];
                    inst.pitch = ent.rotation[1];
                    inst.health = ent.health;
                    inst.data.set_health(ent.health);
                    restore_entity_from_stored_v3(inst, ent);
                    if let EntityKindState::Item(ref it) = inst.kind {
                        let bpos = BlockPos {
                            x: inst.pos[0].floor() as i32,
                            y: inst.pos[1].floor() as i32,
                            z: inst.pos[2].floor() as i32,
                        };
                        restored_item_signatures.push((bpos, it.item.0, it.count));
                        if let Some((damage, components_nbt)) =
                            decode_item_stack_trailer(&ent.payload)
                            && (damage > 0 || !components_nbt.is_empty())
                        {
                            dropped_restore = Some(RuntimeItemStack {
                                item: it.item,
                                count: it.count,
                                damage,
                                components_nbt,
                            });
                        }
                    }
                }
                if let Some(ds) = dropped_restore {
                    self.dim_runtime_mut(dim).dropped_stacks.insert(eid, ds);
                }
            }
        }

        for g in &stored_dim.ground.entries {
            let count_u8 = u8::try_from(g.stack.count.min(99)).unwrap_or(1).max(1);
            let item_id = VanillaItemId(g.stack.item);
            if !item_id.is_valid() {
                continue;
            }
            if let Some(pos_idx) = restored_item_signatures
                .iter()
                .position(|&(p, it, c)| p == g.position && it == g.stack.item && c == count_u8)
            {
                restored_item_signatures.swap_remove(pos_idx);
                continue;
            }
            let pos = [
                f64::from(g.position.x) + 0.5,
                f64::from(g.position.y) + 0.25,
                f64::from(g.position.z) + 0.5,
            ];
            let mut stack = RuntimeItemStack::new(item_id, count_u8);
            if let Some(wear) = g.stack.wear {
                stack.damage = u16::try_from(wear.damage).unwrap_or(u16::MAX);
            }
            let _ = self.spawn_item_stack_entity(dim, pos, stack);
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
        mut config: WorldRuntimeConfig,
        checkpoint: &RegionCheckpointV3,
    ) -> Result<Self, WorldRuntimeError> {
        config.seed = checkpoint.seed;
        let mut runtime = Box::new(Self::new(config)?);
        runtime.world_tick = u64::try_from(checkpoint.world_time.max(0)).unwrap_or(0);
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

        restore_dragon_fight_v3(&mut runtime.dragon_fight, &checkpoint.dragon_fight);
        runtime.dragon_arena_initialized = checkpoint.dragon_fight.arena_initialized
            || runtime.dragon_fight.dragon_killed
            || runtime.dragon_fight.previously_killed
            || !runtime.dragon_fight.gateways.is_empty()
            || runtime.dragon_fight.dragon.is_some();
        runtime.prev_dragon_boss_visible = runtime.dragon_fight.boss_event.visible;

        for stored_dim in &checkpoint.dimensions {
            let has_player = checkpoint
                .players
                .iter()
                .any(|p| p.dimension_key == stored_dim.dimension_key);
            runtime.restore_dimension_from_v3(stored_dim, has_player)?;
        }
        runtime.restore_players_from_v3(&checkpoint.players);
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
        Self::from_checkpoint_v3(config, &cp3)
    }
}

struct BufferedEntityEvents {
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
            if let Ok(eid) = entities.spawn_entity(EntityTypeId::ITEM, self.dimension, pos) {
                if let Some(ent) = entities.get_mut(eid)
                    && let EntityKindState::Item(ref mut st) = ent.kind
                {
                    st.item = item;
                    st.count = count;
                    st.pickup_delay = 10;
                }
                pending_events.push(RuntimeEvent::EntitySpawned {
                    dimension: self.dimension,
                    entity_id: eid,
                });
            }
        }
        for (pos, amount) in self.xp {
            if let Ok(eid) =
                entities.spawn_entity(EntityTypeId::EXPERIENCE_ORB, self.dimension, pos)
            {
                if let Some(ent) = entities.get_mut(eid)
                    && let EntityKindState::XpOrb(ref mut orb) = ent.kind
                {
                    orb.value = amount;
                }
                pending_events.push(RuntimeEvent::EntitySpawned {
                    dimension: self.dimension,
                    entity_id: eid,
                });
            }
        }
        pending_falling.extend(self.falling_blocks);
        pending_explosions.extend(self.explosions);
        pending_events.extend(self.events);
    }
}

impl EntityWorldAccess for BufferedEntityEvents {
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

fn serialize_entity_kind_payload(ent: &EntityInstance) -> Vec<u8> {
    let mut out = Vec::new();
    match &ent.kind {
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
        Some(
            "guardian" | "elder_guardian" | "squid" | "glow_squid" | "turtle" | "dolphin" | "cod"
            | "salmon" | "pufferfish" | "tropical_fish" | "axolotl" | "tadpole",
        ) => TargetKind::Aquatic,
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
    let mut armor = 0.0_f32;
    let mut toughness = 0.0_f32;
    let mut kb_res = 0.0_f32;
    let mut enchants = Vec::with_capacity(4);
    for slot_idx in 36..=39_usize {
        if let Some(stack) = p.slots.get(slot_idx).and_then(|s| s.as_ref()) {
            if let Some(meta) = items::item_meta(stack.item) {
                armor += meta.armor;
                toughness += meta.armor_toughness;
                kb_res += meta.knockback_resistance;
            }
            enchants.push((slot_idx - 36, stack.enchantments()));
        } else {
            enchants.push((slot_idx - 36, Vec::new()));
        }
    }
    (armor, toughness, kb_res, enchants)
}

fn player_has_shield(p: &RuntimePlayer) -> bool {
    let Some(shield_id) = items::item_from_name("shield") else {
        return false;
    };
    let main_idx = usize::from(p.selected_slot.min(8));
    p.slots[40].as_ref().is_some_and(|s| s.item == shield_id)
        || p.slots[main_idx]
            .as_ref()
            .is_some_and(|s| s.item == shield_id)
}

fn damage_player_shield(p: &mut RuntimePlayer, damage: u32) -> bool {
    if damage == 0 {
        return false;
    }
    let Some(shield_id) = items::item_from_name("shield") else {
        return false;
    };
    let main_idx = usize::from(p.selected_slot.min(8));
    let target_idx = if p.slots[40].as_ref().is_some_and(|s| s.item == shield_id) {
        Some(40)
    } else if p.slots[main_idx]
        .as_ref()
        .is_some_and(|s| s.item == shield_id)
    {
        Some(main_idx)
    } else {
        None
    };
    let Some(idx) = target_idx else {
        return false;
    };
    if let Some(st) = p.slots[idx].as_mut() {
        let dmg_u16 = u16::try_from(damage).unwrap_or(u16::MAX);
        st.damage = st.damage.saturating_add(dmg_u16);
        let max_dmg = items::max_damage(st.item);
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
        if let Some(st) = p.slots[slot_idx].as_mut() {
            let cost = u16::try_from(outcome.durability_cost).unwrap_or(u16::MAX);
            st.damage = st.damage.saturating_add(cost);
            let max_dmg = items::max_damage(st.item);
            if max_dmg > 0 && u32::from(st.damage) >= u32::from(max_dmg) {
                p.slots[slot_idx] = None;
            }
            changed = true;
        }
    }
    changed
}

fn runtime_stack_from_loot_drop(drop: &LootDrop) -> RuntimeItemStack {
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
        schedule_tick_tracked(rt, pos, kind, delay.max(1), world_tick, priority);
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

fn redstone_tick_delay_for_state(state: VanillaBlockState) -> Option<u32> {
    let name = block_name(state)?;
    match name {
        "repeater" => {
            let delay = get_property(state, "delay")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(1)
                .clamp(1, 4);
            Some(delay * 2)
        }
        "comparator" | "redstone_torch" | "redstone_wall_torch" | "observer" => Some(2),
        "redstone_lamp" => Some(4),
        "stone_button" | "polished_blackstone_button" => Some(20),
        _ if name.ends_with("_button") => Some(30),
        "light_weighted_pressure_plate" | "heavy_weighted_pressure_plate" => Some(10),
        _ if name.ends_with("_pressure_plate") => Some(20),
        _ if name.ends_with("_bulb") || name.contains("copper_bulb") => Some(1),
        _ => None,
    }
}

fn sync_redstone_shadows_after_call(
    rt: &mut DimensionRuntime,
    rs_before: usize,
    watch_states: &[(BlockPos, VanillaBlockState)],
) {
    let rs_tick = rt.redstone.current_tick();
    rt.redstone_base_tick = rs_tick;
    rt.redstone_ticks_shadow.retain(|t| t.target_tick > rs_tick);
    rt.redstone_torch_toggles_shadow
        .retain(|t| rs_tick.saturating_sub(t.when) <= 60);

    let state_for = |pos: BlockPos| -> u32 {
        watch_states
            .iter()
            .find(|&&(p, _)| p == pos)
            .map_or(0, |&(_, s)| s.0)
    };

    for ev in rt.redstone.take_events() {
        match ev {
            ironleaf_sim::redstone::RedstoneEvent::TorchBurnout { pos } => {
                rt.redstone_torch_toggles_shadow
                    .push(StoredTorchToggleV3 { pos, when: rs_tick });
            }
            ironleaf_sim::redstone::RedstoneEvent::PistonExtended { pos, direction, .. } => {
                rt.redstone_block_events_shadow
                    .push(StoredRedstoneBlockEventV3 {
                        pos,
                        block_id: state_for(pos),
                        event_id: 0,
                        param: direction.to_3d_data_value(),
                    });
            }
            ironleaf_sim::redstone::RedstoneEvent::PistonRetracted { pos, direction, .. } => {
                rt.redstone_block_events_shadow
                    .push(StoredRedstoneBlockEventV3 {
                        pos,
                        block_id: state_for(pos),
                        event_id: 1,
                        param: direction.to_3d_data_value(),
                    });
            }
            ironleaf_sim::redstone::RedstoneEvent::NotePlayed { pos, note, .. } => {
                rt.redstone_block_events_shadow
                    .push(StoredRedstoneBlockEventV3 {
                        pos,
                        block_id: state_for(pos),
                        event_id: 0,
                        param: note,
                    });
            }
            _ => {}
        }
    }

    for &(pos, st) in watch_states {
        if matches!(
            block_name(st),
            Some("redstone_torch" | "redstone_wall_torch")
        ) && !rt
            .redstone_torch_toggles_shadow
            .iter()
            .any(|t| t.pos == pos && t.when == rs_tick)
        {
            rt.redstone_torch_toggles_shadow
                .push(StoredTorchToggleV3 { pos, when: rs_tick });
        }
        if matches!(block_name(st), Some("piston" | "sticky_piston"))
            && get_property(st, "extended") == Some("true")
            && !rt.redstone_block_events_shadow.iter().any(|e| e.pos == pos)
        {
            rt.redstone_block_events_shadow
                .push(StoredRedstoneBlockEventV3 {
                    pos,
                    block_id: st.0,
                    event_id: 0,
                    param: 0,
                });
        }
    }

    let pending_len = rt.redstone.pending_ticks_len();
    if pending_len == 0 {
        rt.redstone_ticks_shadow.clear();
        return;
    }

    if pending_len <= rs_before && rt.redstone_ticks_shadow.len() >= pending_len {
        return;
    }

    for &(pos, st) in watch_states {
        if let Some(delay) = redstone_tick_delay_for_state(st) {
            let target_tick = rs_tick.saturating_add(u64::from(delay));
            if !rt
                .redstone_ticks_shadow
                .iter()
                .any(|t| t.pos == pos && t.target_tick == target_tick)
            {
                let seq = rt.next_redstone_seq;
                rt.next_redstone_seq = rt.next_redstone_seq.wrapping_add(1);
                rt.redstone_ticks_shadow.push(StoredRedstoneTickV3 {
                    target_tick,
                    priority: -1,
                    seq,
                    pos,
                    block_id: st.0,
                });
            }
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

fn sync_containers_to_redstone(rt: &mut DimensionRuntime) -> Vec<BlockPos> {
    let mut changed = Vec::new();
    for (&pos, slots) in &rt.chest_slots {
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
                let villager_data = if let Some(ref mut v) = brain.villager {
                    v.level = level;
                    v.xp = xp;
                    if !decoded_offers.is_empty() {
                        v.offers = decoded_offers;
                    }
                    Some((v.biome_type, v.profession, v.level))
                } else {
                    None
                };
                if let Some((biome, prof, lvl)) = villager_data {
                    ent.data.set_villager_data(biome, prof, lvl);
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
    let strip_curses_only = |stack: &RuntimeItemStack| -> (Vec<(EnchantmentId, u8)>, u32) {
        let mut curses = Vec::new();
        let mut stripped_xp = 0_u32;
        for (id, lvl) in stack.enchantments() {
            let is_curse = combat_effects::ENCHANTMENTS
                .get(usize::from(id.0))
                .is_some_and(|m| m.is_curse);
            if is_curse {
                curses.push((id, lvl));
            } else if let Some(meta) = combat_effects::ENCHANTMENTS.get(usize::from(id.0)) {
                stripped_xp += (meta.min_cost_base.max(1) as u32)
                    + u32::from(lvl) * (meta.min_cost_per_level.max(1) as u32);
            }
        }
        (curses, stripped_xp)
    };

    match (top, bottom) {
        (None, None) => None,
        (Some(a), Some(b)) => {
            if a.item != b.item {
                return None;
            }
            let max_d = items::max_damage(a.item);
            if max_d == 0 {
                return None;
            }
            let rem_a = max_d.saturating_sub(a.damage);
            let rem_b = max_d.saturating_sub(b.damage);
            let bonus = (u32::from(max_d) * 5 / 100) as u16;
            let new_rem = rem_a.saturating_add(rem_b).saturating_add(bonus).min(max_d);
            let new_dmg = max_d.saturating_sub(new_rem);
            let (mut curses_a, xp_a) = strip_curses_only(a);
            let (curses_b, xp_b) = strip_curses_only(b);
            for (eid, lvl) in curses_b {
                if !curses_a.iter().any(|&(id, _)| id == eid) {
                    curses_a.push((eid, lvl));
                }
            }
            let mut out = RuntimeItemStack::with_damage(a.item, 1, new_dmg);
            out.with_custom_name(a.custom_name_text().as_deref());
            out.with_enchantments(&curses_a, false);
            out.with_repair_cost(0);
            Some((out, xp_a.saturating_add(xp_b)))
        }
        (Some(single), None) | (None, Some(single)) => {
            if single.count != 1 && items::item_name(single.item) != Some("enchanted_book") {
                return None;
            }
            let (curses, stripped_xp) = strip_curses_only(single);
            let is_ench_book = items::item_name(single.item) == Some("enchanted_book");
            if stripped_xp == 0 && single.damage == 0 && single.repair_cost() == 0 {
                return None;
            }
            let mut out = if is_ench_book && curses.is_empty() {
                RuntimeItemStack::new(items::item_from_name("book").unwrap_or(single.item), 1)
            } else {
                let mut res = single.clone();
                res.with_enchantments(&curses, is_ench_book);
                res
            };
            out.with_repair_cost(0);
            Some((out, stripped_xp))
        }
    }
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
    match items::item_meta(stack.item).and_then(|m| m.equip_slot)? {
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
            vanilla_fuel_burn_ticks(stack.item) > 0
                || items::item_name(stack.item) == Some("bucket")
        }
        RuntimeContainerKind::BrewingStand => match slot_idx {
            0..=2 => matches!(
                items::item_name(stack.item),
                Some("glass_bottle" | "potion" | "splash_potion" | "lingering_potion")
            ),
            4 => items::item_name(stack.item) == Some("blaze_powder"),
            _ => true,
        },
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
        RuntimeContainerKind::EnchantingTable if slot_idx == 0 => 1,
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

fn decode_small_container_v3(payload: &[u8]) -> Option<Vec<Option<RuntimeItemStack>>> {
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
    Some(slots)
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
    if payload.len() < 16 || payload[0] != 4 || &payload[6..10] != b"ILST" {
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

#[inline(never)]
fn restore_entity_from_stored_v3(ent: &mut EntityInstance, rec: &StoredEntityRecord) {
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
        ent.riding_entity_id = si.riding_entity_id;
        ent.passenger_ids = si.passenger_ids.clone();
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
                ent.data
                    .set_villager_data(v.biome_type, v.profession, v.level);
                Box::new(v)
            });
            let brain = MobBrainState {
                is_baby: sb.is_baby,
                age_ticks: sb.age_ticks,
                target_entity_id: sb.target_entity_id,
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
                kind: projectile_kind_from_u8(sp.kind),
                owner_id: sp.owner_id,
                target_id: sp.target_id,
                base_damage: sp.base_damage,
                pierce_level: sp.pierce_level,
                loyalty: sp.loyalty,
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
                owner_id: *owner_id,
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
                owner_id: *owner_id,
                hooked_entity: *hooked_entity,
                biting: *biting,
            });
        }
        StoredEntityKindV3::GenericMisc => {
            ent.kind = EntityKindState::GenericMisc;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_storage::region_checkpoint::{
        REGION_CHECKPOINT_V2_MAGIC, RegionCheckpointV2, encode_region_checkpoint_v2,
        encode_region_checkpoint_v3,
    };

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

        let cp = rt.to_checkpoint_v3(42).map_err(|e| e.to_string())?;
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
        rt.set_block(dim, BlockPos { x: 5, y: 64, z: 5 }, ladder)
            .map_err(|e| format!("{e:?}"))?;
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
        assert!(!ow_data.ground.entries.is_empty(), "ground.entries empty");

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
}
