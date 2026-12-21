//! Clean-room MC 26.3 bounded A* pathfinding (`<= 200` nodes/mob/tick),
//! full Overworld/Nether/End mob AI, Villagers & 391 trades, Iron Golems, mounts, and boats.

pub(crate) mod village;
use crate::combat_effects::{ActiveEffect, EffectId, EffectSet};
use crate::entities::{
    self, EntityCategory, EntityDataValue, EntityInstance, EntityKindState, EntityManagerError,
    EntityPose, EntityShardManager, EntityTypeId, GOSSIP_DISCARD_THRESHOLD, GossipKind,
    GossipRecord, HORSE_FLAG_SADDLED, HORSE_FLAG_TAME, MAX_NON_PLAYER_ENTITIES_PER_SHARD,
    MAX_PATHFIND_NODES_PER_MOB_PER_TICK, MountState, SpawnRestrictionLocation, VillagerOffer,
    VillagerState, data_idx,
    villager_trades::{
        TradeModifier, VILLAGER_TRADES, VillagerBiomeType, VillagerProfession, VillagerTradeDef,
        profession_level_trade_set, trade_set_by_key,
    },
};
use ironleaf_model::{
    BiomeId, BiomeLookup, BlockPos, DimensionId, EntityWorldAccess, LightLookup, VanillaBlockState,
    VanillaItemId, WorldAccess,
    blocks::{self, blocks_motion, fluid_at, state_to_block},
    items,
};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
pub use village::{PoiKind, PoiManager, start_cure};

// ---------------------------------------------------------------------------
// Deterministic SplitMix64 RNG
// ---------------------------------------------------------------------------

#[inline]
pub const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[inline]
fn yaw_from_delta(dx: f64, dz: f64) -> f32 {
    if dx * dx + dz * dz <= 1.0e-10 {
        0.0
    } else {
        (-dx).atan2(dz).to_degrees() as f32
    }
}

#[inline]
fn site_center(pos: BlockPos) -> [f64; 3] {
    [
        f64::from(pos.x) + 0.5,
        f64::from(pos.y),
        f64::from(pos.z) + 0.5,
    ]
}

fn dist_sq_3d(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

// ---------------------------------------------------------------------------
pub mod navigation;
pub use navigation::{MobPath, NodeEvaluatorKind, PathFinder, PathNavigation, PathType};
pub mod brain;
use brain::{Activity, Goal, MemoryModuleType, Sensor};

// Villager Professions, Workstations, Trading (391 Trades), Gossip & Iron Golems
// ---------------------------------------------------------------------------

pub const VILLAGER_LEVEL_XP_THRESHOLDS: [i32; 5] = [0, 10, 70, 150, 250];
pub const VILLAGER_MAX_RESTOCKS_PER_DAY: u8 = 2;

pub fn profession_for_workstation(state: VanillaBlockState) -> Option<VillagerProfession> {
    let bid = state_to_block(state)?;
    let meta = blocks::block_meta(bid)?;
    match meta.name {
        "blast_furnace" => Some(VillagerProfession::Armorer),
        "smoker" => Some(VillagerProfession::Butcher),
        "cartography_table" => Some(VillagerProfession::Cartographer),
        "brewing_stand" => Some(VillagerProfession::Cleric),
        "composter" => Some(VillagerProfession::Farmer),
        "barrel" => Some(VillagerProfession::Fisherman),
        "fletching_table" => Some(VillagerProfession::Fletcher),
        "cauldron" | "water_cauldron" | "lava_cauldron" | "powder_snow_cauldron" => {
            Some(VillagerProfession::Leatherworker)
        }
        "lectern" => Some(VillagerProfession::Librarian),
        "stonecutter" => Some(VillagerProfession::Mason),
        "loom" => Some(VillagerProfession::Shepherd),
        "smithing_table" => Some(VillagerProfession::Toolsmith),
        "grindstone" => Some(VillagerProfession::Weaponsmith),
        _ => None,
    }
}

fn trade_matches_biome(def: &VillagerTradeDef, biome: VillagerBiomeType) -> bool {
    (def.biome_mask & biome.bit()) != 0
}

fn build_offer_from_def(trade_index: u16, def: &VillagerTradeDef, seed: u64) -> VillagerOffer {
    let rng = splitmix64(seed ^ (u64::from(trade_index) << 16));
    let mut base_cost_a_count = def.wants_count;
    let mut enchantment_id = None;
    let mut enchantment_level = 0_u8;
    let mut potion_id = None;
    let mut exploration_decoration = None;

    match def.modifier {
        TradeModifier::None => {}
        TradeModifier::EnchantWithLevels {
            min_level,
            max_level,
        } => {
            let span = u64::from(max_level.saturating_sub(min_level)) + 1;
            let lvl_roll = min_level + (rng % span) as u8;
            enchantment_id = Some((rng >> 16) as u16 % 43);
            enchantment_level = 1 + (lvl_roll / 7).min(3);
        }
        TradeModifier::EnchantBookRandomly => {
            let ench = ((rng >> 8) % 43) as u16;
            let max_lvl: u8 = match ench {
                0..=7 => 4,
                _ => 3,
            };
            let lvl = 1 + ((rng >> 20) % u64::from(max_lvl)) as u8;
            enchantment_id = Some(ench);
            enchantment_level = lvl;
            // MC 26.3 Emerald + Book enchanted book pricing formula (`2 + rand(5..=19) + 3*lvl`, x2 for treasure).
            let raw_cost = 2_u16 + (5 + ((rng >> 28) % 15) as u16) + 3 * u16::from(lvl);
            let doubled = if def.double_price_enchantments && ench.is_multiple_of(7) {
                raw_cost * 2
            } else {
                raw_cost
            };
            base_cost_a_count = doubled.min(64) as u8;
        }
        TradeModifier::ExplorationMap(dec) => {
            exploration_decoration = Some(dec);
        }
        TradeModifier::SetPotion(p) => {
            potion_id = Some(p);
        }
        TradeModifier::SetRandomPotion => {
            const TRADEABLE_POTIONS: [&str; 8] = [
                "night_vision",
                "invisibility",
                "leaping",
                "fire_resistance",
                "swiftness",
                "water_breathing",
                "healing",
                "regeneration",
            ];
            potion_id = Some(TRADEABLE_POTIONS[(rng >> 12) as usize % TRADEABLE_POTIONS.len()]);
        }
        TradeModifier::SetRandomDyes | TradeModifier::SetStewEffect => {}
    }

    VillagerOffer {
        trade_index,
        base_cost_a_item: def.wants_item,
        base_cost_a_count,
        cost_b_item: def.additional_wants_item,
        cost_b_count: def.additional_wants_count,
        result_item: def.gives_item,
        result_count: def.gives_count,
        uses: 0,
        max_uses: i32::from(def.max_uses),
        xp: i32::from(def.xp),
        special_price_diff: 0,
        price_multiplier: def.reputation_discount,
        demand: 0,
        enchantment_id,
        enchantment_level,
        potion_id,
        exploration_decoration,
    }
}

pub fn generate_level_trades(villager: &mut VillagerState, level: u8, seed: u64) -> usize {
    if villager.is_wandering_trader || !villager.profession.has_trades() {
        return 0;
    }
    let Some(ts) = profession_level_trade_set(villager.profession, level) else {
        return 0;
    };
    let mut eligible: Vec<u16> = ts
        .trade_indices
        .iter()
        .copied()
        .filter(|&idx| {
            VILLAGER_TRADES
                .get(usize::from(idx))
                .is_some_and(|def| trade_matches_biome(def, villager.biome_type))
        })
        .collect();

    let mut added = 0_usize;
    let mut state = splitmix64(seed ^ (u64::from(level) << 24) ^ (villager.profession as u64));
    let target_count = usize::from(ts.amount).min(eligible.len());
    for _ in 0..target_count {
        if eligible.is_empty() {
            break;
        }
        state = splitmix64(state);
        let pick = (state as usize) % eligible.len();
        let trade_idx = eligible.swap_remove(pick);
        if let Some(def) = VILLAGER_TRADES.get(usize::from(trade_idx)) {
            villager
                .offers
                .push(build_offer_from_def(trade_idx, def, state));
            added += 1;
        }
    }
    added
}

pub fn generate_wandering_trader_offers(seed: u64) -> Vec<VillagerOffer> {
    let mut offers = Vec::new();
    let mut rng = splitmix64(seed ^ 0x5741_4E44);
    let sets = [
        ("wandering_trader/common", 5_usize),
        ("wandering_trader/uncommon", 1_usize),
        ("wandering_trader/buying", 2_usize),
    ];
    for (key, default_amt) in sets {
        let Some(ts) = trade_set_by_key(key) else {
            continue;
        };
        let mut pool: Vec<u16> = ts.trade_indices.to_vec();
        let count = usize::from(ts.amount).max(default_amt).min(pool.len());
        for _ in 0..count {
            if pool.is_empty() {
                break;
            }
            rng = splitmix64(rng);
            let pick = (rng as usize) % pool.len();
            let tidx = pool.swap_remove(pick);
            if let Some(def) = VILLAGER_TRADES.get(usize::from(tidx)) {
                offers.push(build_offer_from_def(tidx, def, rng));
            }
        }
    }
    offers
}

pub fn claim_workstation(
    entity: &mut EntityInstance,
    pos: BlockPos,
    block_state: VanillaBlockState,
    seed: u64,
) -> Option<VillagerProfession> {
    let prof = profession_for_workstation(block_state)?;
    let EntityKindState::Mob(ref mut brain) = entity.kind else {
        return None;
    };
    let villager = brain.villager.as_mut()?;
    if villager.is_wandering_trader
        || brain.is_baby
        || villager.profession == VillagerProfession::Nitwit
    {
        return None;
    }
    if villager.profession == VillagerProfession::None {
        villager.profession = prof;
        villager.workstation_pos = Some(pos);
        villager.level = 1;
        let _ = generate_level_trades(villager, 1, seed);
        entity
            .data
            .set_villager_data(villager.biome_type, villager.profession, villager.level);
        return Some(prof);
    }
    if villager.profession == prof && villager.workstation_pos.is_none() {
        villager.workstation_pos = Some(pos);
        return Some(prof);
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeError {
    NotAVillager,
    InvalidOfferIndex,
    OutOfStock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TradeResult {
    pub cost_a_item: VanillaItemId,
    pub cost_a_count: u8,
    pub cost_b_item: Option<VanillaItemId>,
    pub cost_b_count: u8,
    pub result_item: VanillaItemId,
    pub result_count: u8,
    pub villager_xp_gained: i32,
    pub leveled_up_to: Option<u8>,
}

pub fn execute_villager_trade(
    entity: &mut EntityInstance,
    offer_idx: usize,
    player_uuid: [u8; 16],
    seed: u64,
) -> Result<TradeResult, TradeError> {
    let EntityKindState::Mob(ref mut brain) = entity.kind else {
        return Err(TradeError::NotAVillager);
    };
    let Some(ref mut villager) = brain.villager else {
        return Err(TradeError::NotAVillager);
    };
    let offer = villager
        .offers
        .get_mut(offer_idx)
        .ok_or(TradeError::InvalidOfferIndex)?;
    if offer.is_out_of_stock() {
        return Err(TradeError::OutOfStock);
    }
    let cost_a_item = offer.base_cost_a_item;
    let cost_a_count = offer.effective_cost_a();
    let cost_b_item = offer.cost_b_item;
    let cost_b_count = offer.cost_b_count;
    let result_item = offer.result_item;
    let result_count = offer.result_count;
    let xp_gain = offer.xp;
    offer.uses += 1;

    let mut leveled_up_to = None;
    if !villager.is_wandering_trader {
        villager.xp = villager.xp.saturating_add(xp_gain);
        record_gossip(villager, player_uuid, GossipKind::Trading, 2);
        while villager.level < 5 {
            let next_lvl = villager.level + 1;
            let threshold = VILLAGER_LEVEL_XP_THRESHOLDS[usize::from(next_lvl - 1)];
            if villager.xp >= threshold {
                villager.level = next_lvl;
                let _ = generate_level_trades(villager, next_lvl, seed ^ (villager.xp as u64));
                leveled_up_to = Some(next_lvl);
            } else {
                break;
            }
        }
        entity
            .data
            .set_villager_data(villager.biome_type, villager.profession, villager.level);
    }

    Ok(TradeResult {
        cost_a_item,
        cost_a_count,
        cost_b_item,
        cost_b_count,
        result_item,
        result_count,
        villager_xp_gained: xp_gain,
        leveled_up_to,
    })
}

pub fn restock_villager(villager: &mut VillagerState, day: u64) -> bool {
    if villager.is_wandering_trader || villager.workstation_pos.is_none() {
        return false;
    }
    if villager.last_restock_day != day {
        villager.last_restock_day = day;
        villager.restocks_today = 0;
    }
    if villager.restocks_today >= VILLAGER_MAX_RESTOCKS_PER_DAY {
        return false;
    }
    for offer in &mut villager.offers {
        offer.demand = offer.demand + 2 * offer.uses - offer.max_uses;
        offer.uses = 0;
    }
    villager.restocks_today += 1;
    true
}

pub fn record_gossip(
    villager: &mut VillagerState,
    target_uuid: [u8; 16],
    kind: GossipKind,
    delta: i32,
) {
    if let Some(idx) = villager
        .gossips
        .iter()
        .position(|g| g.target_uuid == target_uuid && g.kind == kind)
    {
        let old = villager.gossips[idx].value;
        let sum = old.saturating_add(delta);
        let merged = if sum > kind.max_value() {
            kind.max_value().max(old)
        } else {
            sum
        };
        if merged < GOSSIP_DISCARD_THRESHOLD {
            villager.gossips.remove(idx);
        } else {
            villager.gossips[idx].value = merged.min(kind.max_value());
        }
    } else if villager.gossips.len() < 64 {
        let clamped = delta.min(kind.max_value());
        if clamped >= GOSSIP_DISCARD_THRESHOLD {
            villager.gossips.push(GossipRecord {
                target_uuid,
                kind,
                value: clamped,
            });
        }
    }
}

/// Vanilla `GossipContainer.decay()` (`24000`t daily decay, discarding entries `< 2`).
pub fn decay_villager_gossips(villager: &mut VillagerState) {
    for g in &mut villager.gossips {
        g.value -= g.kind.decay_per_day();
    }
    villager
        .gossips
        .retain(|g| g.value >= GOSSIP_DISCARD_THRESHOLD);
}

pub fn update_special_prices(villager: &mut VillagerState, player_uuid: [u8; 16]) {
    update_special_prices_with_effects(villager, player_uuid, None);
}

/// Vanilla `Villager.updateSpecialPrices(Player)` including `Hero of the Village` discount.
pub fn update_special_prices_with_effects(
    villager: &mut VillagerState,
    player_uuid: [u8; 16],
    player_effects: Option<&EffectSet>,
) {
    let rep = villager.player_reputation(player_uuid);
    let has_hero = player_effects.is_some_and(|e| e.has(EffectId::HERO_OF_THE_VILLAGE));
    for offer in &mut villager.offers {
        let mut diff = if rep != 0 {
            -((rep as f32 * offer.price_multiplier).floor() as i32)
        } else {
            0
        };
        if has_hero && let Some(effects) = player_effects {
            let discounted = effects.villager_trade_discount(u32::from(offer.base_cost_a_count));
            let reduction = i32::from(offer.base_cost_a_count)
                .saturating_sub(discounted as i32)
                .max(1);
            diff -= reduction;
        }
        offer.special_price_diff = diff;
    }
}

/// Updates special prices for a villager using the player's UUID and active `EffectSet` in `shard`.
pub fn update_villager_special_prices_for_player(
    shard: &mut EntityShardManager,
    villager_id: i32,
    player_id: i32,
) -> bool {
    let Some(player_uuid) = shard.get(player_id).map(|p| p.uuid) else {
        return false;
    };
    let effects = shard.entity_effects(player_id).cloned();
    let Some(vent) = shard.get_mut(villager_id) else {
        return false;
    };
    let EntityKindState::Mob(ref mut brain) = vent.kind else {
        return false;
    };
    let Some(ref mut villager) = brain.villager else {
        return false;
    };
    update_special_prices_with_effects(villager, player_uuid, effects.as_ref());
    true
}

pub const IRON_GOLEM_SPAWN_COOLDOWN_TICKS: u64 = 600;

pub fn try_spawn_iron_golem(
    shard: &mut EntityShardManager,
    villager_id: i32,
    world_tick: u64,
) -> Result<Option<i32>, EntityManagerError> {
    let Some(center_ent) = shard.get(villager_id) else {
        return Ok(None);
    };
    if center_ent.type_id != EntityTypeId::VILLAGER {
        return Ok(None);
    }
    let EntityKindState::Mob(ref center_brain) = center_ent.kind else {
        return Ok(None);
    };
    let Some(ref center_villager) = center_brain.villager else {
        return Ok(None);
    };
    if center_brain.is_baby || center_villager.is_wandering_trader {
        return Ok(None);
    }
    if center_villager.last_golem_detect_tick > 0
        && world_tick.saturating_sub(center_villager.last_golem_detect_tick)
            < IRON_GOLEM_SPAWN_COOLDOWN_TICKS
    {
        return Ok(None);
    }

    let center_pos = center_ent.pos;
    let dim = center_ent.dimension;
    let mut nearby_claimed_villagers = 0_usize;
    let mut has_gossip_or_panic = false;
    let mut cluster_on_cooldown = false;

    for e in shard.entities() {
        if e.removed
            || e.type_id != EntityTypeId::VILLAGER
            || dist_sq_3d(e.pos, center_pos) > 10.0 * 10.0
        {
            continue;
        }
        let EntityKindState::Mob(ref b) = e.kind else {
            continue;
        };
        let Some(ref v) = b.villager else {
            continue;
        };
        if b.is_baby || v.is_wandering_trader {
            continue;
        }
        if v.last_golem_detect_tick > 0
            && world_tick.saturating_sub(v.last_golem_detect_tick) < IRON_GOLEM_SPAWN_COOLDOWN_TICKS
        {
            cluster_on_cooldown = true;
        }
        if v.bed_pos.is_some() || v.workstation_pos.is_some() {
            nearby_claimed_villagers += 1;
        }
        if b.panic_ticks > 0 || !v.gossips.is_empty() || v.last_gossip_tick > 0 {
            has_gossip_or_panic = true;
        }
    }

    if cluster_on_cooldown || nearby_claimed_villagers < 3 || !has_gossip_or_panic {
        return Ok(None);
    }

    let has_nearby_golem = shard.entities().iter().any(|e| {
        !e.removed
            && e.type_id == EntityTypeId::IRON_GOLEM
            && dist_sq_3d(e.pos, center_pos) <= 16.0 * 16.0
    });
    if has_nearby_golem {
        return Ok(None);
    }

    let stamp_tick = world_tick.max(1);
    let golem_id = shard.spawn_entity(
        EntityTypeId::IRON_GOLEM,
        dim,
        [center_pos[0] + 1.0, center_pos[1], center_pos[2]],
    )?;
    for e in shard.entities_mut() {
        if !e.removed
            && e.type_id == EntityTypeId::VILLAGER
            && dist_sq_3d(e.pos, center_pos) <= 10.0 * 10.0
            && let EntityKindState::Mob(ref mut b) = e.kind
            && let Some(ref mut v) = b.villager
        {
            v.last_golem_detect_tick = stamp_tick;
        }
    }
    Ok(Some(golem_id))
}

// ---------------------------------------------------------------------------
// Passive, Mount, Boat, Aquatic, Villager, and Hostile Interaction Helpers
// ---------------------------------------------------------------------------

pub fn shear_sheep(
    sheep: &mut EntityInstance,
    item: VanillaItemId,
    events: &mut dyn EntityWorldAccess,
    seed: u64,
) -> bool {
    if sheep.type_id != EntityTypeId::SHEEP {
        return false;
    }
    if items::item_from_name("shears") != Some(item) {
        return false;
    }
    let EntityKindState::Mob(ref mut brain) = sheep.kind else {
        return false;
    };
    if brain.sheared || brain.is_baby {
        return false;
    }
    brain.sheared = true;
    let color = brain.wool_color & 0x0F;
    sheep.data.set_sheep_wool(color, true);
    let drop_count = 1 + (splitmix64(seed) % 3) as u8;
    if let Some(wool_item) = wool_item_for_color(color) {
        let _ = events.spawn_item(sheep.pos, wool_item, drop_count);
    }
    true
}

fn wool_item_for_color(color: u8) -> Option<VanillaItemId> {
    let name = match color & 0x0F {
        0 => "white_wool",
        1 => "orange_wool",
        2 => "magenta_wool",
        3 => "light_blue_wool",
        4 => "yellow_wool",
        5 => "lime_wool",
        6 => "pink_wool",
        7 => "gray_wool",
        8 => "light_gray_wool",
        9 => "cyan_wool",
        10 => "purple_wool",
        11 => "blue_wool",
        12 => "brown_wool",
        13 => "green_wool",
        14 => "red_wool",
        _ => "black_wool",
    };
    items::item_from_name(name)
}

pub fn sheep_eat_grass_tick(
    sheep: &mut EntityInstance,
    world: &mut dyn WorldAccess,
    seed: u64,
) -> bool {
    if sheep.type_id != EntityTypeId::SHEEP {
        return false;
    }
    let below = BlockPos {
        x: sheep.pos[0].floor() as i32,
        y: (sheep.pos[1] - 0.1).floor() as i32,
        z: sheep.pos[2].floor() as i32,
    };
    let grass_block = blocks::block_from_name("grass_block");
    let dirt_state = blocks::default_state_by_name("dirt");
    let Ok(st) = world.get_block(below) else {
        return false;
    };
    if state_to_block(st) == grass_block
        && let Some(dirt) = dirt_state
    {
        let EntityKindState::Mob(ref mut brain) = sheep.kind else {
            return false;
        };
        if brain.sheared || splitmix64(seed).is_multiple_of(50) {
            let _ = world.set_block(below, dirt);
            brain.sheared = false;
            sheep.data.set_sheep_wool(brain.wool_color, false);
            return true;
        }
    }
    false
}

pub fn tame_wolf(
    wolf: &mut EntityInstance,
    player_uuid: [u8; 16],
    item: VanillaItemId,
    seed: u64,
) -> bool {
    if wolf.type_id != EntityTypeId::WOLF {
        return false;
    }
    let Some(bone) = items::item_from_name("bone") else {
        return false;
    };
    if item != bone {
        return false;
    }
    let EntityKindState::Mob(ref mut brain) = wolf.kind else {
        return false;
    };
    if brain.tamed_owner.is_some() {
        return false;
    }
    if splitmix64(seed).is_multiple_of(3) {
        brain.tamed_owner = Some(player_uuid);
        brain.sitting = true;
        brain.collar_color = 14; // red
        wolf.max_health = 40.0;
        wolf.health = 40.0;
        wolf.data.set_health(40.0);
        wolf.data
            .set_wolf_state(true, true, Some(player_uuid), brain.collar_color, 0);
        return true;
    }
    false
}

pub fn toggle_pet_sitting(pet: &mut EntityInstance, player_uuid: [u8; 16]) -> bool {
    let EntityKindState::Mob(ref mut brain) = pet.kind else {
        return false;
    };
    if brain.tamed_owner != Some(player_uuid) {
        return false;
    }
    brain.sitting = !brain.sitting;
    if pet.type_id == EntityTypeId::WOLF {
        pet.data.set_wolf_state(
            true,
            brain.sitting,
            brain.tamed_owner,
            brain.collar_color,
            0,
        );
    }
    true
}

pub fn dye_wolf_collar(wolf: &mut EntityInstance, player_uuid: [u8; 16], dye_color: u8) -> bool {
    if wolf.type_id != EntityTypeId::WOLF {
        return false;
    }
    let EntityKindState::Mob(ref mut brain) = wolf.kind else {
        return false;
    };
    if brain.tamed_owner != Some(player_uuid) {
        return false;
    }
    brain.collar_color = dye_color & 0x0F;
    wolf.data.set_wolf_state(
        true,
        brain.sitting,
        brain.tamed_owner,
        brain.collar_color,
        0,
    );
    true
}

pub fn tame_cat(
    cat: &mut EntityInstance,
    player_uuid: [u8; 16],
    item: VanillaItemId,
    seed: u64,
) -> bool {
    if cat.type_id != EntityTypeId::CAT {
        return false;
    }
    let is_fish =
        items::item_from_name("cod") == Some(item) || items::item_from_name("salmon") == Some(item);
    if !is_fish {
        return false;
    }
    let EntityKindState::Mob(ref mut brain) = cat.kind else {
        return false;
    };
    if brain.tamed_owner.is_some() {
        return false;
    }
    if splitmix64(seed).is_multiple_of(3) {
        brain.tamed_owner = Some(player_uuid);
        brain.sitting = true;
        cat.data
            .set(data_idx::TAMEABLE_FLAGS, EntityDataValue::Byte(5));
        cat.data.set(
            data_idx::TAMEABLE_OWNER,
            EntityDataValue::OptionalLivingEntityRef(Some(player_uuid)),
        );
        return true;
    }
    false
}

pub fn interact_mount(
    mount: &mut EntityInstance,
    player_uuid: [u8; 16],
    item: Option<VanillaItemId>,
    seed: u64,
) -> bool {
    let type_id = mount.type_id;
    let EntityKindState::Mount(ref mut m) = mount.kind else {
        return false;
    };
    if let Some(it) = item {
        if items::item_from_name("saddle") == Some(it) && m.tamed && !m.saddled {
            m.saddled = true;
            sync_horse_data(mount.type_id, m, &mut mount.data);
            return true;
        }
        if items::item_from_name("chest") == Some(it)
            && matches!(type_id, EntityTypeId::DONKEY | EntityTypeId::MULE)
            && m.tamed
            && !m.has_chest
        {
            m.has_chest = true;
            mount.data.set(
                data_idx::CHESTED_HORSE_HAS_CHEST,
                EntityDataValue::Boolean(true),
            );
            return true;
        }
    }
    if !m.tamed {
        let gain = 15 + (splitmix64(seed) % 20) as u8;
        m.temper = m.temper.saturating_add(gain);
        if m.temper >= m.max_temper {
            m.tamed = true;
            m.owner_uuid = Some(player_uuid);
            sync_horse_data(type_id, m, &mut mount.data);
            return true;
        }
    }
    false
}

fn sync_horse_data(type_id: EntityTypeId, m: &MountState, data: &mut entities::EntityData) {
    if type_id == EntityTypeId::STRIDER {
        return;
    }
    let mut flags = 0_u8;
    if m.tamed {
        flags |= HORSE_FLAG_TAME;
    }
    if m.saddled {
        flags |= HORSE_FLAG_SADDLED;
    }
    data.set_horse_flags(flags);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RiderVehicleInput {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub jump_charge: u8,
}

pub fn step_mount_control(mount: &mut EntityInstance, input: RiderVehicleInput) -> bool {
    let EntityKindState::Mount(ref mut m) = mount.kind else {
        return false;
    };
    if !m.tamed || !m.saddled {
        return false;
    }
    m.dash_cooldown = m.dash_cooldown.saturating_sub(1);
    let forward_sign = f64::from(i8::from(input.forward) - i8::from(input.backward));
    let strafe_sign = f64::from(i8::from(input.left) - i8::from(input.right));
    let rad = f64::from(mount.yaw).to_radians();
    let dir_x = -rad.sin();
    let dir_z = rad.cos();
    let right_x = rad.cos();
    let right_z = rad.sin();
    let speed = m.speed_bonus;
    mount.vel[0] += (dir_x * forward_sign + right_x * strafe_sign * 0.5) * speed;
    mount.vel[2] += (dir_z * forward_sign + right_z * strafe_sign * 0.5) * speed;
    if input.jump && mount.on_ground && input.jump_charge > 0 {
        let charge = f64::from(input.jump_charge.min(100)) / 100.0;
        mount.vel[1] = m.jump_strength * (0.4 + 0.6 * charge);
        mount.on_ground = false;
    }
    true
}

pub fn apply_paddle_boat(boat: &mut EntityInstance, left: bool, right: bool) -> bool {
    let EntityKindState::Boat(ref mut b) = boat.kind else {
        return false;
    };
    b.paddle_left = left;
    b.paddle_right = right;
    boat.data.set_boat_paddles(left, right);
    entities::vehicles::apply_boat_thrust(
        boat,
        RiderVehicleInput {
            left,
            right,
            forward: left && right,
            ..Default::default()
        },
    );
    true
}

pub struct PiglinBarterEntry {
    pub item_name: &'static str,
    pub weight: u32,
    pub min_count: u8,
    pub max_count: u8,
}

/// Vanilla `gameplay/piglin_bartering.json` (`469` total weight across `19` entries, incl. `dried_ghast`).
pub const PIGLIN_BARTER_TOTAL_WEIGHT: u32 = 469;
pub const PIGLIN_BARTER_TABLE: [PiglinBarterEntry; 19] = [
    PiglinBarterEntry {
        item_name: "enchanted_book",
        weight: 5,
        min_count: 1,
        max_count: 1,
    },
    PiglinBarterEntry {
        item_name: "iron_boots",
        weight: 8,
        min_count: 1,
        max_count: 1,
    },
    PiglinBarterEntry {
        item_name: "potion",
        weight: 8,
        min_count: 1,
        max_count: 1,
    },
    PiglinBarterEntry {
        item_name: "splash_potion",
        weight: 8,
        min_count: 1,
        max_count: 1,
    },
    PiglinBarterEntry {
        item_name: "potion",
        weight: 10,
        min_count: 1,
        max_count: 1,
    },
    PiglinBarterEntry {
        item_name: "iron_nugget",
        weight: 10,
        min_count: 10,
        max_count: 36,
    },
    PiglinBarterEntry {
        item_name: "ender_pearl",
        weight: 10,
        min_count: 2,
        max_count: 4,
    },
    PiglinBarterEntry {
        item_name: "dried_ghast",
        weight: 10,
        min_count: 1,
        max_count: 1,
    },
    PiglinBarterEntry {
        item_name: "string",
        weight: 20,
        min_count: 3,
        max_count: 9,
    },
    PiglinBarterEntry {
        item_name: "quartz",
        weight: 20,
        min_count: 5,
        max_count: 12,
    },
    PiglinBarterEntry {
        item_name: "obsidian",
        weight: 40,
        min_count: 1,
        max_count: 1,
    },
    PiglinBarterEntry {
        item_name: "crying_obsidian",
        weight: 40,
        min_count: 1,
        max_count: 3,
    },
    PiglinBarterEntry {
        item_name: "fire_charge",
        weight: 40,
        min_count: 1,
        max_count: 1,
    },
    PiglinBarterEntry {
        item_name: "leather",
        weight: 40,
        min_count: 2,
        max_count: 4,
    },
    PiglinBarterEntry {
        item_name: "soul_sand",
        weight: 40,
        min_count: 2,
        max_count: 8,
    },
    PiglinBarterEntry {
        item_name: "nether_brick",
        weight: 40,
        min_count: 2,
        max_count: 8,
    },
    PiglinBarterEntry {
        item_name: "spectral_arrow",
        weight: 40,
        min_count: 6,
        max_count: 12,
    },
    PiglinBarterEntry {
        item_name: "gravel",
        weight: 40,
        min_count: 8,
        max_count: 16,
    },
    PiglinBarterEntry {
        item_name: "blackstone",
        weight: 40,
        min_count: 8,
        max_count: 16,
    },
];

pub fn barter_piglin_gold(
    piglin: &mut EntityInstance,
    item: VanillaItemId,
    events: &mut dyn EntityWorldAccess,
    seed: u64,
) -> Option<VanillaItemId> {
    if piglin.type_id != EntityTypeId::PIGLIN {
        return None;
    }
    if items::item_from_name("gold_ingot") != Some(item) {
        return None;
    }
    let EntityKindState::Mob(ref mut brain) = piglin.kind else {
        return None;
    };
    if brain.is_baby || brain.piglin_barter_ticks > 0 {
        return None;
    }
    let roll = (splitmix64(seed) % u64::from(PIGLIN_BARTER_TOTAL_WEIGHT)) as u32;
    let mut acc = 0_u32;
    let mut chosen = &PIGLIN_BARTER_TABLE[PIGLIN_BARTER_TABLE.len() - 1];
    for entry in &PIGLIN_BARTER_TABLE {
        acc += entry.weight;
        if roll < acc {
            chosen = entry;
            break;
        }
    }
    let span = u64::from(chosen.max_count - chosen.min_count) + 1;
    let count = chosen.min_count + (splitmix64(seed ^ 0xA5A5_5A5A) % span) as u8;
    let drop_id = items::item_from_name(chosen.item_name)?;
    brain.piglin_admiring_item = Some(item);
    brain.piglin_barter_ticks = 120;
    let _ = events.spawn_item(piglin.pos, drop_id, count);
    Some(drop_id)
}

// ---------------------------------------------------------------------------
// World Tick AI Dispatch Across All Mob Archetypes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct MobAiStepReport {
    pub entity_id: i32,
    pub attacked_target_id: Option<i32>,
    pub damage_dealt: f32,
    pub explosion_triggered: bool,
    pub spawned_children: Vec<i32>,
}

fn is_player_looking_at(viewer: &EntityInstance, target: &EntityInstance, threshold: f64) -> bool {
    let v_eye = viewer.eye_pos();
    let t_eye = target.eye_pos();
    let dx = t_eye[0] - v_eye[0];
    let dy = t_eye[1] - v_eye[1];
    let dz = t_eye[2] - v_eye[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    if dist < 1.0e-4 || dist > 64.0 {
        return false;
    }
    let yaw_r = f64::from(viewer.yaw).to_radians();
    let pitch_r = f64::from(viewer.pitch).to_radians();
    let look_x = -yaw_r.sin() * pitch_r.cos();
    let look_y = -pitch_r.sin();
    let look_z = yaw_r.cos() * pitch_r.cos();
    let dot = (dx * look_x + dy * look_y + dz * look_z) / dist;
    dot > 1.0 - threshold / dist
}

fn try_random_teleport(ent: &mut EntityInstance, world: &dyn WorldAccess, seed: u64) -> bool {
    let mut rng = splitmix64(seed ^ (ent.id as u64));
    for _ in 0..16 {
        rng = splitmix64(rng);
        let dx = ((rng & 0x3F) as i32) - 32;
        let dz = (((rng >> 8) & 0x3F) as i32) - 32;
        let dy = (((rng >> 16) & 0x0F) as i32) - 8;
        let cand = BlockPos {
            x: ent.pos[0].floor() as i32 + dx,
            y: ent.pos[1].floor() as i32 + dy,
            z: ent.pos[2].floor() as i32 + dz,
        };
        let below = BlockPos {
            x: cand.x,
            y: cand.y - 1,
            z: cand.z,
        };
        let Ok(st) = world.get_block(cand) else {
            continue;
        };
        let Ok(below_st) = world.get_block(below) else {
            continue;
        };
        if !blocks_motion(st) && fluid_at(st).is_none() && blocks_motion(below_st) {
            ent.pos = [
                f64::from(cand.x) + 0.5,
                f64::from(cand.y),
                f64::from(cand.z) + 0.5,
            ];
            ent.vel = [0.0; 3];
            return true;
        }
    }
    false
}

pub fn is_breeding_item(type_id: EntityTypeId, item: VanillaItemId) -> bool {
    let matches_any = |names: &[&str]| names.iter().any(|n| items::item_from_name(n) == Some(item));
    match type_id {
        EntityTypeId::COW | EntityTypeId::MOOSHROOM | EntityTypeId::SHEEP | EntityTypeId::GOAT => {
            matches_any(&["wheat"])
        }
        EntityTypeId::PIG => matches_any(&["carrot", "potato", "beetroot"]),
        EntityTypeId::CHICKEN => matches_any(&[
            "wheat_seeds",
            "melon_seeds",
            "pumpkin_seeds",
            "beetroot_seeds",
            "torchflower_seeds",
            "pitcher_pod",
        ]),
        EntityTypeId::WOLF => matches_any(&[
            "beef",
            "cooked_beef",
            "porkchop",
            "cooked_porkchop",
            "mutton",
            "cooked_mutton",
            "chicken",
            "cooked_chicken",
            "rabbit",
            "cooked_rabbit",
            "rotten_flesh",
        ]),
        EntityTypeId::CAT | EntityTypeId::OCELOT => matches_any(&["cod", "salmon"]),
        EntityTypeId::HORSE | EntityTypeId::DONKEY => {
            matches_any(&["golden_apple", "enchanted_golden_apple", "golden_carrot"])
        }
        EntityTypeId::LLAMA | EntityTypeId::TRADER_LLAMA => matches_any(&["hay_block"]),
        EntityTypeId::RABBIT => matches_any(&["carrot", "golden_carrot", "dandelion"]),
        EntityTypeId::FOX => matches_any(&["sweet_berries", "glow_berries"]),
        EntityTypeId::BEE => matches_any(&[
            "dandelion",
            "poppy",
            "blue_orchid",
            "allium",
            "azure_bluet",
            "oxeye_daisy",
            "cornflower",
            "lily_of_the_valley",
            "sunflower",
            "lilac",
            "rose_bush",
            "peony",
        ]),
        EntityTypeId::TURTLE => matches_any(&["seagrass"]),
        EntityTypeId::PANDA => matches_any(&["bamboo"]),
        EntityTypeId::AXOLOTL => matches_any(&["tropical_fish_bucket"]),
        EntityTypeId::FROG => matches_any(&["slime_ball"]),
        EntityTypeId::STRIDER => matches_any(&["warped_fungus"]),
        EntityTypeId::CAMEL => matches_any(&["cactus"]),
        EntityTypeId::ARMADILLO => matches_any(&["spider_eye"]),
        EntityTypeId::SNIFFER => matches_any(&["torchflower_seeds"]),
        _ => false,
    }
}

pub fn set_mob_baby(entity: &mut EntityInstance, is_baby: bool) {
    if matches!(entity.kind, EntityKindState::Mount(_)) {
        entity.data.set_baby(is_baby);
    }
    if let EntityKindState::Mob(ref mut brain) = entity.kind {
        brain.is_baby = is_baby;
        brain.age_ticks = if is_baby { -24_000 } else { 0 };
        entity.data.set_baby_for(entity.type_id, is_baby);
    }
}

/// Feeds an animal to enter MC 26.3 love mode (600 ticks) or accelerate baby growth by 10%.
pub fn feed_animal_love(
    shard: &mut EntityShardManager,
    animal_id: i32,
    player_uuid: [u8; 16],
    item: VanillaItemId,
) -> bool {
    let Some((type_id, is_baby, age_ticks)) = shard.get(animal_id).and_then(|e| {
        let EntityKindState::Mob(ref b) = e.kind else {
            return None;
        };
        Some((e.type_id, b.is_baby, b.age_ticks))
    }) else {
        return false;
    };
    if !is_breeding_item(type_id, item) {
        return false;
    }
    if is_baby {
        if let Some(ent) = shard.get_mut(animal_id)
            && let EntityKindState::Mob(ref mut b) = ent.kind
        {
            if age_ticks < 0 {
                b.age_ticks = (b.age_ticks + (-b.age_ticks / 10).max(1)).min(0);
                if b.age_ticks >= 0 {
                    b.is_baby = false;
                    ent.data.set_baby_for(ent.type_id, false);
                }
            } else {
                b.is_baby = false;
                b.age_ticks = 0;
                ent.data.set_baby_for(ent.type_id, false);
            }
            return true;
        }
        return false;
    }
    let extra = shard.mob_extra.entry(animal_id).or_default();
    if extra.breed_cooldown > 0 || extra.love_ticks > 0 {
        return false;
    }
    extra.love_ticks = 600;
    extra.love_cause_uuid = Some(player_uuid);
    true
}

pub fn set_wither_invulnerable(shard: &mut EntityShardManager, wither_id: i32, ticks: u16) {
    shard
        .mob_extra
        .entry(wither_id)
        .or_default()
        .wither_invulnerable_ticks = ticks;
}

pub fn add_warden_anger(
    shard: &mut EntityShardManager,
    warden_id: i32,
    target_id: i32,
    amount: u8,
) {
    let extra = shard.mob_extra.entry(warden_id).or_default();
    if let Some((_, cur)) = extra
        .warden_anger_map
        .iter_mut()
        .find(|(id, _)| *id == target_id)
    {
        *cur = cur.saturating_add(amount).min(150);
    } else if extra.warden_anger_map.len() < 32 {
        extra.warden_anger_map.push((target_id, amount.min(150)));
    }
    let max_anger = extra
        .warden_anger_map
        .iter()
        .map(|&(_, a)| a)
        .max()
        .unwrap_or(0);
    if let Some(w) = shard.get_mut(warden_id) {
        if let EntityKindState::Mob(ref mut b) = w.kind {
            b.warden_anger = max_anger;
        }
        w.data.set(
            data_idx::WARDEN_ANGER,
            EntityDataValue::Int(i32::from(max_anger)),
        );
    }
}

pub fn propagate_villager_gossip(from: &VillagerState, to: &mut VillagerState) {
    let seed = from.last_gossip_tick ^ to.last_gossip_tick.rotate_left(17) ^ 0x9E37_79B9_7F4A_7C15;
    propagate_villager_gossip_seeded(from, to, 5, seed);
}

/// Vanilla `GossipContainer.transferFrom(source, random, maxCount)` with weighted selection,
/// `decayPerTransfer`, `DISCARD_THRESHOLD = 2`, and `max(old, decayed)` merge.
pub fn propagate_villager_gossip_seeded(
    from: &VillagerState,
    to: &mut VillagerState,
    max_count: usize,
    seed: u64,
) {
    if from.gossips.is_empty() || max_count == 0 {
        return;
    }
    let mut ranges: Vec<u64> = Vec::with_capacity(from.gossips.len());
    let mut total_weight = 0_u64;
    for g in &from.gossips {
        let w = (g.value * g.kind.weight()).unsigned_abs() as u64;
        if w > 0 {
            total_weight += w;
        }
        ranges.push(total_weight);
    }
    if total_weight == 0 {
        return;
    }
    let mut selected_indices: Vec<usize> = Vec::new();
    for i in 0..max_count {
        let choice =
            splitmix64(seed ^ ((i as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9))) % total_weight;
        let idx = ranges.partition_point(|&end| end <= choice);
        if idx < from.gossips.len() && !selected_indices.contains(&idx) {
            selected_indices.push(idx);
        }
    }
    for idx in selected_indices {
        let g = from.gossips[idx];
        let decayed = g.value - g.kind.decay_per_transfer();
        if decayed < GOSSIP_DISCARD_THRESHOLD {
            continue;
        }
        let capped = decayed.min(g.kind.max_value());
        if let Some(existing) = to
            .gossips
            .iter_mut()
            .find(|e| e.target_uuid == g.target_uuid && e.kind == g.kind)
        {
            existing.value = existing.value.max(capped);
        } else if to.gossips.len() < 64 {
            to.gossips.push(GossipRecord {
                target_uuid: g.target_uuid,
                kind: g.kind,
                value: capped,
            });
        }
    }
}

#[derive(Clone, Copy)]
struct TargetSnap {
    id: i32,
    uuid: [u8; 16],
    type_id: EntityTypeId,
    category: EntityCategory,
    pos: [f64; 3],
    eye: [f64; 3],
    vel: [f64; 3],
    yaw: f32,
    pitch: f32,
    health: f32,
    is_undead: bool,
    crouching: bool,
    wearing_gold: bool,
    in_love: bool,
    is_baby: bool,
    has_slowness: bool,
    has_poison: bool,
    in_water: bool,
    alive: bool,
}

/// On a new swim heading, prefer a nearby dry bank. Never request terrain
/// from AI or search beyond the small area immediately around the animal.
fn nearby_bank(world: &dyn WorldAccess, pos: [f64; 3]) -> Option<[f64; 2]> {
    let y = pos[1].floor() as i32;
    for distance in 1..=4 {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let p = BlockPos {
                x: pos[0].floor() as i32 + dx * distance,
                y,
                z: pos[2].floor() as i32 + dz * distance,
            };
            if !world.is_position_loaded(p) {
                continue;
            }
            let Ok(base) = world.get_block(p) else {
                continue;
            };
            if fluid_at(base).is_some() {
                continue;
            }
            let feet = if blocks_motion(base) {
                BlockPos { y: y + 1, ..p }
            } else if world
                .get_block(BlockPos { y: y - 1, ..p })
                .is_ok_and(blocks_motion)
            {
                p
            } else {
                continue;
            };
            if [
                feet,
                BlockPos {
                    y: feet.y + 1,
                    ..feet
                },
            ]
            .into_iter()
            .all(|b| {
                world
                    .get_block(b)
                    .is_ok_and(|s| !blocks_motion(s) && fluid_at(s).is_none())
            }) {
                return Some([f64::from(dx), f64::from(dz)]);
            }
        }
    }
    None
}

// Inspect only the next loaded column, including up to two safe blocks
// down. A cave entrance is not a path. This changes voluntary steering
// only, leaving pushes, rider control, gravity and actual fall damage alone.
fn dry_footing(world: &dyn WorldAccess, next: BlockPos) -> bool {
    if !world.is_position_loaded(next) {
        return false;
    }
    for depth in 0..=3 {
        let Ok(state) = world.get_block(BlockPos {
            y: next.y - depth,
            ..next
        }) else {
            return false;
        };
        if fluid_at(state).is_some() {
            return false;
        }
        if blocks_motion(state) {
            return true;
        }
    }
    false
}

fn daylight(world: &dyn WorldAccess) -> bool {
    world.dimension() == DimensionId::Overworld
        && !(12_500..23_500).contains(&(world.day_time() % 24_000))
        && !world.is_thundering()
}

fn in_water(world: &dyn WorldAccess, pos: [f64; 3]) -> bool {
    let [x, y, z] = pos.map(|v| v.floor() as i32);
    let p = BlockPos { x, y, z };
    world.is_position_loaded(p)
        && world
            .get_block(p)
            .is_ok_and(|s| fluid_at(s).is_some_and(|(f, _, _)| f.is_water()))
}

// Sample only loaded columns when choosing a new idle heading.
fn toward_water(world: &dyn WorldAccess, pos: [f64; 3]) -> Option<[f64; 2]> {
    for distance in 1..=6 {
        for [dx, dz] in [[1., 0.], [-1., 0.], [0., 1.], [0., -1.]] {
            let x = pos[0] + dx * f64::from(distance);
            let z = pos[2] + dz * f64::from(distance);
            if in_water(world, [x, pos[1], z]) || in_water(world, [x, pos[1] - 1.0, z]) {
                return Some([dx, dz]);
            }
        }
    }
    None
}

/// Steering for idle mobs and free mounts. Physics still runs exactly once
/// per entity. In particular a mount is stepped by tick_non_mob_entities.
fn idle_wander(ent: &mut EntityInstance, world: &dyn WorldAccess, speed: f64, looking: bool) {
    let walker = ent.walks_on_land();
    let paddling = walker && ent.in_water;
    let seeks_air = paddling && !ent.meta().can_breathe_underwater;
    let animal = walker
        && (ent.meta().category == EntityCategory::Creature
            || matches!(ent.kind, EntityKindState::Mount(_)));
    let aquatic = ent.meta().is_aquatic;
    let (timer, dir, panic) = match &mut ent.kind {
        EntityKindState::Mob(b) => (&mut b.wander_timer, &mut b.wander_dir, b.panic_ticks > 0),
        EntityKindState::Mount(m) if !m.is_sitting && !m.is_rearing => {
            (&mut m.wander_timer, &mut m.wander_dir, false)
        }
        _ => return,
    };
    let strolling = walker && !ent.in_water && !panic;
    // Let a walker resume after one rest. Repeated random rests can leave
    // a perfectly healthy animal standing still for minutes.
    let rested = strolling && *timer == 1 && *dir == [0.0; 2];
    if *timer == 0 || rested || ((seeks_air || panic) && *dir == [0.0; 2]) {
        let s = splitmix64(world.world_tick() ^ (ent.id as u64).wrapping_mul(0x517C_C1B7));
        if ent.type_id == EntityTypeId::DROWNED
            && !ent.in_water
            && daylight(world)
            && let Some(water) = toward_water(world, ent.pos)
        {
            *dir = water;
            *timer = 30;
        } else if seeks_air && let Some(bank) = nearby_bank(world, ent.pos) {
            *dir = bank;
            *timer = 45;
        } else if !rested && strolling && !s.is_multiple_of(4) {
            *dir = [0.0, 0.0];
            *timer = 36 + ((s >> 4) % 50) as u16;
        } else if !walker && s.is_multiple_of(4) && !ent.in_water {
            *dir = [0.0, 0.0];
            *timer = 20 + ((s >> 4) % 40) as u16;
        } else {
            let angle = ((s >> 8) % 16) as f64 * (core::f64::consts::TAU / 16.0);
            *dir = [angle.cos(), angle.sin()];
            *timer = if strolling {
                20 + ((s >> 16) % 36) as u16
            } else {
                30 + ((s >> 16) % 50) as u16
            };
        }
    } else {
        *timer -= 1;
    }
    if *dir == [0.0, 0.0] {
        return;
    }
    if walker && !ent.in_water && !ent.on_ground {
        return;
    }
    if ent.type_id == EntityTypeId::DROWNED
        && ent.in_water
        && daylight(world)
        && !in_water(
            world,
            [ent.pos[0] + dir[0], ent.pos[1], ent.pos[2] + dir[1]],
        )
    {
        *dir = [0.0; 2];
        *timer = 4;
        return;
    }
    if animal && !ent.in_water {
        // Avoid walking straight into a lake, over an unloaded edge or
        // into a wall. A blocked animal can pick another heading shortly.
        let next = BlockPos {
            x: (ent.pos[0] + dir[0]).floor() as i32,
            y: ent.pos[1].floor() as i32,
            z: (ent.pos[2] + dir[1]).floor() as i32,
        };
        if ent.horizontal_collision || !dry_footing(world, next) {
            *dir = [0.0, 0.0];
            *timer = 4;
            return;
        }
    }
    let impulse = if paddling {
        // Water drag retains 80% of the previous horizontal velocity.
        // This keeps sustained paddling at or below 0.06 blocks/tick.
        0.012
    } else if aquatic && ent.in_water {
        // Limit only idle swimming. A pursuing aquatic mob retains its
        // species-specific navigation and attack speeds.
        (speed * 0.06).clamp(0.012, 0.04)
    } else if walker {
        // Ground drag retains 0.546 of the last tick on grass. Apply a
        // walking impulse, not a full movement attribute every tick.
        speed.min(0.30) * if panic { 0.38 } else { 0.14 }
    } else if panic {
        speed * 0.85
    } else {
        speed * 0.3
    };
    ent.vel[0] += dir[0] * impulse;
    ent.vel[2] += dir[1] * impulse;
    ent.yaw = yaw_from_delta(dir[0], dir[1]);
    if !looking {
        ent.head_yaw = ent.yaw;
    }
}

// Mob explosions already send their own knockback packet. Sample three
// heights before the world processes block changes so solid cover still
// counts. A missing chunk cannot provide an unobstructed path.
/// Check the short eye-to-eye segment against actual collision boxes.
/// A missing chunk cannot grant contact. Include the row below the ray
/// because walls and fences can extend above their block.
fn melee_clear(world: &dyn WorldAccess, start: [f64; 3], end: [f64; 3]) -> bool {
    if !start.into_iter().chain(end).all(f64::is_finite) || dist_sq_3d(start, end) > 64. {
        return false;
    }
    let cells = |axis: usize, below: i32| {
        (start[axis].min(end[axis]).floor() as i32).saturating_sub(below)
            ..=end[axis].max(start[axis]).floor() as i32
    };
    for x in cells(0, 0) {
        for z in cells(2, 0) {
            for y in cells(1, 1) {
                let pos = BlockPos { x, y, z };
                if !world.geometry().contains_y(y) {
                    continue;
                }
                if !world.is_position_loaded(pos) {
                    return false;
                }
                let Ok(state) = world.get_block(pos) else {
                    return false;
                };
                let origin = [f64::from(x), f64::from(y), f64::from(z)];
                for shape in blocks::collision_shapes(state)
                    .iter()
                    .filter_map(|&i| blocks::shape_box(i))
                {
                    let bounds = entities::EntityAabb {
                        min: std::array::from_fn(|i| origin[i] + f64::from(shape.min[i])),
                        max: std::array::from_fn(|i| origin[i] + f64::from(shape.max[i])),
                    };
                    if entities::ray_intersect_aabb(start, end, &bounds).is_some() {
                        return false;
                    }
                }
            }
        }
    }
    true
}

fn mob_blast_damage(world: &dyn WorldAccess, origin: [f64; 3], power: f32, feet: [f64; 3]) -> f32 {
    let radius = f64::from(power) * 2.0;
    let distance = dist_sq_3d(origin, feet).sqrt();
    if !radius.is_finite() || radius <= 0.0 || !distance.is_finite() || distance >= radius {
        return 0.0;
    }
    let steps = (((distance + 2.0) * 3.0).ceil() as u32).clamp(2, 64);
    let visible = [0.15, 0.9, 1.65]
        .into_iter()
        .filter(|height| {
            (1..steps).all(|step| {
                let fraction = f64::from(step) / f64::from(steps);
                let pos = BlockPos {
                    x: (origin[0] + (feet[0] - origin[0]) * fraction).floor() as i32,
                    y: (origin[1] + 0.1 + (feet[1] + height - origin[1] - 0.1) * fraction).floor()
                        as i32,
                    z: (origin[2] + (feet[2] - origin[2]) * fraction).floor() as i32,
                };
                world.is_position_loaded(pos)
                    && world.get_block(pos).is_ok_and(|s| !blocks_motion(s))
            })
        })
        .count();
    if visible == 0 {
        return 0.0;
    }
    let impact = (1.0 - distance / radius) * visible as f64 / 3.0;
    (3.5 * radius * impact * (1.0 + impact) + 1.0).floor() as f32
}

/// Step all mobs, mounts, boats, and non-mob entities in the shard for 1 tick.
pub fn tick_shard_entities(
    shard: &mut EntityShardManager,
    world: &mut dyn WorldAccess,
    events: &mut dyn EntityWorldAccess,
) -> Vec<MobAiStepReport> {
    let world_tick = world.world_tick();
    let is_daylight = daylight(world);
    let mut reports = Vec::new();
    // Players do not run non-player physics, which normally counts down
    // hit immunity. Tick them once before both melee and projectile hits.
    for e in shard.entities_mut() {
        if !e.removed && e.type_id == EntityTypeId::PLAYER {
            e.invulnerable_ticks = e.invulnerable_ticks.saturating_sub(1);
            e.pending_player_hit = None;
        }
    }
    village::tick_cures(shard, world);
    PoiManager::reconcile(shard, world);
    let mut mob_extra = core::mem::take(&mut shard.mob_extra);

    // Snapshot lightweight entity summaries for target acquisition without borrow conflicts.
    let snaps: Vec<TargetSnap> = shard
        .entities()
        .iter()
        .filter(|e| !e.removed && e.dimension == world.dimension() && e.can_tick(world))
        .map(|e| {
            let effs = shard.entity_effects(e.id);
            let in_love = mob_extra.get(&e.id).is_some_and(|ex| ex.love_ticks > 0);
            let is_baby = matches!(&e.kind, EntityKindState::Mob(b) if b.is_baby);
            let crouching = matches!(
                e.kind,
                EntityKindState::Player {
                    crouching: true,
                    ..
                }
            );
            TargetSnap {
                id: e.id,
                uuid: e.uuid,
                type_id: e.type_id,
                category: e.meta().category,
                pos: e.pos,
                eye: e.eye_pos(),
                vel: e.vel,
                yaw: e.yaw,
                pitch: e.pitch,
                health: e.health,
                is_undead: e.meta().is_undead,
                // Player bodies bypass non-player fluid physics.
                in_water: if e.type_id == EntityTypeId::PLAYER {
                    in_water(world, e.pos)
                } else {
                    e.in_water
                },
                crouching,
                wearing_gold: matches!(
                    e.kind,
                    EntityKindState::Player {
                        wearing_gold_armor: true,
                        ..
                    }
                ),
                in_love,
                is_baby,
                has_slowness: effs.is_some_and(|s| s.has(EffectId::SLOWNESS)),
                has_poison: effs.is_some_and(|s| s.has(EffectId::POISON)),
                alive: e.is_alive(),
            }
        })
        .collect();

    // The player sensor fires for a whole newly loaded herd on the same
    // tick. Preserve scan order and ties without scanning every animal for
    // each sensor. Reuse one scratch list for the eight possible goals.
    let players: Vec<_> = snaps
        .iter()
        .filter(|s| s.alive && s.type_id == EntityTypeId::PLAYER)
        .collect();
    let mut specs = Vec::with_capacity(8);

    struct PendingMobDamage {
        target_id: i32,
        damage: f32,
        src_pos: [f64; 3],
        extra_vel: Option<[f64; 3]>,
        effect: Option<ActiveEffect>,
    }
    struct PendingProjectileSpawn {
        proj_type: EntityTypeId,
        pos: [f64; 3],
        vel: [f64; 3],
        owner: i32,
        target_id: Option<i32>,
        potion_effect_id: Option<u16>,
        effect_duration_ticks: u32,
        effect_amplifier: u8,
        explosion_power: f32,
        base_damage: f64,
        no_gravity: bool,
    }
    let mut pending_damage: Vec<PendingMobDamage> = Vec::new();
    let mut pending_projectiles: Vec<PendingProjectileSpawn> = Vec::new();
    let mut pending_slimes: Vec<(EntityTypeId, DimensionId, [f64; 3], u8)> = Vec::new();
    let mut pending_explosions: Vec<([f64; 3], f32, bool, bool)> = Vec::new();
    let mut pending_golem_checks: Vec<i32> = Vec::new();
    let mut pending_babies: Vec<(EntityTypeId, DimensionId, [f64; 3], i32, i32)> = Vec::new();
    let mut pending_summon_vex: Vec<(DimensionId, [f64; 3], i32)> = Vec::new();
    let mut pending_fangs: Vec<(DimensionId, [f64; 3], i32)> = Vec::new();
    let mut pending_zpiglin_aggro: Vec<([f64; 3], [u8; 16])> = Vec::new();
    let mut pending_gossip_pairs: Vec<(i32, i32)> = Vec::new();

    let mut paired_breeders: Vec<i32> = Vec::new();

    let hard = entities::hard_colliders(shard, world);
    let count = shard.entities().len();
    for idx in 0..count {
        let ent = &mut shard.entities_mut()[idx];
        if ent.removed {
            continue;
        }
        let type_id = ent.type_id;
        let meta = ent.meta();

        if matches!(ent.kind, EntityKindState::Player { .. }) {
            continue;
        }
        if !ent.can_tick(world) {
            continue;
        }
        if let EntityKindState::Mount(m) = &ent.kind {
            if ent.dimension == world.dimension()
                && ent.is_alive()
                && ent.passenger_ids.is_empty()
                && ent.riding_entity_id.is_none()
                && ent.walks_on_land()
            {
                idle_wander(ent, world, m.speed_bonus, false);
            }
            continue;
        }
        if !matches!(ent.kind, EntityKindState::Mob(_)) {
            continue;
        }

        // Arena physics is owned by EndDragonFight.
        if type_id == EntityTypeId::ENDER_DRAGON || ent.dimension != world.dimension() {
            continue;
        }
        // Physics step first.
        let phys = entities::step_entity_physics_inner(
            ent,
            world,
            events,
            entities::BoatStatus::InAir,
            &hard,
            |_, _| {},
        )
        .0;
        if phys.died || ent.removed || ent.health <= 0.0 {
            if matches!(type_id, EntityTypeId::SLIME | EntityTypeId::MAGMA_CUBE)
                && let EntityKindState::Mob(ref b) = ent.kind
                && b.slime_size > 1
            {
                let child_size = b.slime_size / 2;
                let split_cnt = 2 + (splitmix64(world_tick ^ ent.id as u64) % 3) as usize;
                for s_idx in 0..split_cnt {
                    pending_slimes.push((
                        type_id,
                        ent.dimension,
                        [
                            ent.pos[0] + (s_idx as f64 - 0.5) * 0.5,
                            ent.pos[1],
                            ent.pos[2] + (s_idx as f64 - 0.5) * 0.5,
                        ],
                        child_size,
                    ));
                }
            }
            ent.removed = true;
            continue;
        }

        // Baby -> Adult growth & love-mode cooldowns.
        let ent_id = ent.id;
        let extra = mob_extra.entry(ent_id).or_default();
        extra.love_ticks = extra.love_ticks.saturating_sub(1);
        extra.breed_cooldown = extra.breed_cooldown.saturating_sub(1);
        extra.wither_head_cooldowns[0] = extra.wither_head_cooldowns[0].saturating_sub(1);
        extra.wither_head_cooldowns[1] = extra.wither_head_cooldowns[1].saturating_sub(1);
        extra.warden_sonic_cooldown = extra.warden_sonic_cooldown.saturating_sub(1);
        extra.warden_darkness_cooldown = extra.warden_darkness_cooldown.saturating_sub(1);
        extra.evoker_spell_cooldown = extra.evoker_spell_cooldown.saturating_sub(1);
        extra.elder_fatigue_cooldown = extra.elder_fatigue_cooldown.saturating_sub(1);
        extra.shulker_teleport_cooldown = extra.shulker_teleport_cooldown.saturating_sub(1);

        if let EntityKindState::Mob(ref mut b) = ent.kind
            && b.is_baby
            && b.age_ticks < 0
        {
            b.age_ticks += 1;
            if b.age_ticks >= 0 {
                b.is_baby = false;
                ent.data.set_baby_for(ent.type_id, false);
            }
        }

        // Vex lifetime countdown.
        if type_id == EntityTypeId::VEX {
            ent.no_gravity = true;
            if extra.vex_life_ticks > 0 {
                extra.vex_life_ticks -= 1;
                if extra.vex_life_ticks == 0 && world_tick.is_multiple_of(20) {
                    let _ = ent.apply_damage(1.0, None, world_tick);
                }
            }
        }

        // Flying mobs keep no_gravity enabled.
        if matches!(
            type_id,
            EntityTypeId::WITHER
                | EntityTypeId::PHANTOM
                | EntityTypeId::GHAST
                | EntityTypeId::BLAZE
                | EntityTypeId::ALLAY
        ) {
            ent.no_gravity = true;
        }
        if type_id == EntityTypeId::SHULKER {
            ent.no_gravity = true;
            ent.vel = [0.0; 3];
        }

        // Physics decrements before checking for a damage pulse. Topping
        // up 159 to 160 every tick used to prevent *every* pulse.
        if meta.burns_in_daylight
            && !meta.fire_immune
            && is_daylight
            && !ent.in_water
            && (ent.fire_ticks <= 140 || world.is_raining())
        {
            let [x, y, z] = ent.eye_pos().map(|v| v.floor() as i32);
            let head = BlockPos { x, y, z };
            if exposed_to_sky(world, head) {
                let burning = !world.is_raining();
                ent.fire_ticks = if burning { 160 } else { 0 };
                ent.data
                    .set_shared_flag(entities::SHARED_FLAG_ON_FIRE, burning);
            }
        }

        // Enderman water/rain damage, projectile dodge, & random teleport.
        if type_id == EntityTypeId::ENDERMAN {
            let projectile_near = snaps.iter().any(|s| {
                matches!(
                    s.type_id,
                    EntityTypeId::ARROW
                        | EntityTypeId::SPECTRAL_ARROW
                        | EntityTypeId::TRIDENT
                        | EntityTypeId::SNOWBALL
                ) && dist_sq_3d(s.pos, ent.pos) <= 9.0
            });
            let e_bpos = BlockPos {
                x: ent.pos[0].floor() as i32,
                y: ent.pos[1].floor() as i32,
                z: ent.pos[2].floor() as i32,
            };
            let in_rain = world.is_raining() && can_see_sky(world, e_bpos);
            if ent.in_water || in_rain {
                let _ = ent.apply_damage(1.0, None, world_tick);
                let _ = try_random_teleport(ent, world, world_tick);
            } else if projectile_near {
                let _ = try_random_teleport(ent, world, world_tick ^ 0x5A5A);
            }
        }

        // Hoglin Overworld zombification.
        if type_id == EntityTypeId::HOGLIN
            && ent.dimension == DimensionId::Overworld
            && let EntityKindState::Mob(ref mut b) = ent.kind
        {
            b.hoglin_conversion_ticks += 1;
            if b.hoglin_conversion_ticks >= 300 {
                ent.type_id = EntityTypeId::ZOGLIN;
            }
        }

        // Chicken egg lay timer.
        if type_id == EntityTypeId::CHICKEN
            && let EntityKindState::Mob(ref mut b) = ent.kind
            && !b.is_baby
        {
            if b.egg_lay_timer == 0 {
                b.egg_lay_timer = 6000 + (splitmix64(world_tick) % 6000) as u16;
                if let Some(egg) = items::item_from_name("egg") {
                    let _ = events.spawn_item(ent.pos, egg, 1);
                }
            } else {
                b.egg_lay_timer -= 1;
            }
        }

        // Sheep grass eating -> wool regrowth.
        if type_id == EntityTypeId::SHEEP {
            let _ = sheep_eat_grass_tick(ent, world, world_tick ^ (ent.id as u64));
        }

        // Spider climbing when horizontally collided.
        if matches!(type_id, EntityTypeId::SPIDER | EntityTypeId::CAVE_SPIDER)
            && ent.horizontal_collision
        {
            ent.vel[1] = 0.2;
        }

        // Pufferfish puff state check.
        if type_id == EntityTypeId::PUFFERFISH {
            let scary_near = snaps.iter().any(|s| {
                s.alive
                    && s.id != ent.id
                    && (s.type_id == EntityTypeId::PLAYER
                        || s.category != EntityCategory::WaterAmbient)
                    && dist_sq_3d(s.pos, ent.pos) <= 9.0
            });
            if let EntityKindState::Mob(ref mut b) = ent.kind {
                let next_puff = if scary_near {
                    (b.puff_state + 1).min(2)
                } else {
                    b.puff_state.saturating_sub(1)
                };
                if next_puff != b.puff_state {
                    b.puff_state = next_puff;
                    ent.data.set(
                        data_idx::PUFFERFISH_PUFF_STATE,
                        EntityDataValue::Int(i32::from(next_puff)),
                    );
                }
            }
        }

        if matches!(ent.data.get(data_idx::MOB_FLAGS),Some(EntityDataValue::Byte(flags)) if *flags as u8 & entities::MOB_FLAG_NO_AI != 0)
        {
            extra.brain = brain::Brain::default();
            continue;
        }

        // Extract state for target selection & movement.
        let ent_pos = ent.pos;
        let ent_eye = ent.eye_pos();
        let ent_follow = if meta.follow_range > 0.0 {
            meta.follow_range
        } else {
            16.0
        };
        let follow_sq = ent_follow * ent_follow;

        extra.brain.sense(Sensor::Players, world_tick, || {
            players
                .iter()
                .filter(|p| dist_sq_3d(p.pos, ent_pos) <= follow_sq)
                .min_by(|a, b| dist_sq_3d(a.pos, ent_pos).total_cmp(&dist_sq_3d(b.pos, ent_pos)))
                .map(|p| p.id)
        });
        let mut desired_target: Option<TargetSnap> = None;
        let mut flee_from: Option<[f64; 3]> = None;
        let mut breed_partner: Option<TargetSnap> = None;

        // Love-mode breeding partner search & spawn.
        if extra.love_ticks > 0
            && !matches!(&ent.kind, EntityKindState::Mob(b) if b.is_baby)
            && let Some(partner) = snaps
                .iter()
                .filter(|s| {
                    s.alive
                        && s.id != ent_id
                        && s.type_id == type_id
                        && s.in_love
                        && !s.is_baby
                        && dist_sq_3d(s.pos, ent_pos) <= 64.0
                })
                .min_by(|a, b| dist_sq_3d(a.pos, ent_pos).total_cmp(&dist_sq_3d(b.pos, ent_pos)))
                .copied()
        {
            if dist_sq_3d(partner.pos, ent_pos) <= 4.0
                && !paired_breeders.contains(&ent_id)
                && !paired_breeders.contains(&partner.id)
            {
                paired_breeders.push(ent_id);
                paired_breeders.push(partner.id);
                pending_babies.push((
                    type_id,
                    ent.dimension,
                    [
                        (ent_pos[0] + partner.pos[0]) * 0.5,
                        ent_pos[1],
                        (ent_pos[2] + partner.pos[2]) * 0.5,
                    ],
                    ent_id,
                    partner.id,
                ));
            } else {
                breed_partner = Some(partner);
            }
        }

        // Creeper cat/ocelot flee check.
        if type_id == EntityTypeId::CREEPER
            && let Some(cat) = snaps.iter().find(|s| {
                s.alive
                    && matches!(s.type_id, EntityTypeId::CAT | EntityTypeId::OCELOT)
                    && dist_sq_3d(s.pos, ent_pos) <= 36.0
            })
        {
            flee_from = Some(cat.pos);
        }

        // Enderman stare aggro check.
        if type_id == EntityTypeId::ENDERMAN {
            for p in snaps
                .iter()
                .filter(|s| s.alive && s.type_id == EntityTypeId::PLAYER)
            {
                let fake_viewer = EntityInstance {
                    id: p.id,
                    uuid: p.uuid,
                    type_id: p.type_id,
                    dimension: ent.dimension,
                    pos: p.pos,
                    vel: [0.0; 3],
                    yaw: p.yaw,
                    pitch: p.pitch,
                    head_yaw: p.yaw,
                    on_ground: true,
                    horizontal_collision: false,
                    vertical_collision: false,
                    in_water: false,
                    in_lava: false,
                    health: 20.0,
                    max_health: 20.0,
                    air_ticks: 300,
                    fire_ticks: 0,
                    frozen_ticks: 0,
                    invulnerable_ticks: 0,
                    pending_player_hit: None,
                    fall_distance: 0.0,
                    age_ticks: 0,
                    no_gravity: false,
                    silent: false,
                    removed: false,
                    riding_entity_id: None,
                    passenger_ids: Vec::new(),
                    pose: entities::EntityPose::Standing,
                    custom_name: None,
                    data: entities::EntityData::new(),
                    kind: EntityKindState::GenericMisc,
                };
                if is_player_looking_at(&fake_viewer, ent, 0.025) {
                    desired_target = Some(*p);
                    if let EntityKindState::Mob(ref mut b) = ent.kind {
                        b.target_entity_id = Some(p.id);
                    }
                    break;
                }
            }
        }

        // Creaking freeze if player is looking at it.
        let mut creaking_frozen = false;
        if type_id == EntityTypeId::CREAKING {
            for p in snaps
                .iter()
                .filter(|s| s.alive && s.type_id == EntityTypeId::PLAYER)
            {
                let dx = ent_eye[0] - p.eye[0];
                let dz = ent_eye[2] - p.eye[2];
                let d2 = dx * dx + dz * dz;
                if d2 <= 1024.0 {
                    let yaw_r = f64::from(p.yaw).to_radians();
                    let look_x = -yaw_r.sin();
                    let look_z = yaw_r.cos();
                    let len = d2.sqrt().max(1.0e-4);
                    if (dx * look_x + dz * look_z) / len > 0.5 {
                        creaking_frozen = true;
                        break;
                    }
                }
            }
        }

        // General target selection by archetype.
        if flee_from.is_none()
            && desired_target.is_none()
            && let EntityKindState::Mob(ref mut brain) = ent.kind
        {
            brain.attack_cooldown = brain.attack_cooldown.saturating_sub(1);
            brain.ranged_cooldown = brain.ranged_cooldown.saturating_sub(1);
            brain.panic_ticks = brain.panic_ticks.saturating_sub(1);
            brain.path_recalc_cooldown = brain.path_recalc_cooldown.saturating_sub(1);
            if brain.anger_ticks > 0 {
                brain.anger_ticks -= 1;
            }

            // Piglin bartering countdown.
            if brain.piglin_barter_ticks > 0 {
                brain.piglin_barter_ticks -= 1;
                if brain.piglin_barter_ticks == 0 {
                    brain.piglin_admiring_item = None;
                }
            }

            // Wither invulnerable spawn charge & passive regeneration.
            if type_id == EntityTypeId::WITHER {
                if extra.wither_invulnerable_ticks > 0 {
                    extra.wither_invulnerable_ticks -= 1;
                    if extra.wither_invulnerable_ticks.is_multiple_of(10)
                        && ent.health < ent.max_health
                    {
                        ent.health = (ent.health + 10.0).min(ent.max_health);
                        ent.data.set_health(ent.health);
                    }
                    if extra.wither_invulnerable_ticks == 0 {
                        pending_explosions.push((ent_pos, 7.0, false, true));
                    }
                } else {
                    if world_tick.is_multiple_of(20) && ent.health < ent.max_health {
                        ent.health = (ent.health + 1.0).min(ent.max_health);
                        ent.data.set_health(ent.health);
                    }
                    desired_target = snaps
                        .iter()
                        .filter(|s| {
                            s.alive
                                && s.id != ent_id
                                && !s.is_undead
                                && !matches!(
                                    s.type_id,
                                    EntityTypeId::WITHER | EntityTypeId::ENDER_DRAGON
                                )
                                && matches!(
                                    s.type_id,
                                    EntityTypeId::PLAYER
                                        | EntityTypeId::VILLAGER
                                        | EntityTypeId::IRON_GOLEM
                                        | EntityTypeId::SNOW_GOLEM
                                        | EntityTypeId::COW
                                        | EntityTypeId::SHEEP
                                        | EntityTypeId::PIG
                                        | EntityTypeId::WOLF
                                )
                                && dist_sq_3d(s.pos, ent_pos) <= follow_sq
                        })
                        .min_by(|a, b| {
                            dist_sq_3d(a.pos, ent_pos).total_cmp(&dist_sq_3d(b.pos, ent_pos))
                        })
                        .copied();
                }
            } else if type_id == EntityTypeId::WARDEN {
                // Vibration sensing & anger decay.
                if world_tick.is_multiple_of(20) {
                    for (_, ang) in &mut extra.warden_anger_map {
                        *ang = ang.saturating_sub(1);
                    }
                    extra.warden_anger_map.retain(|&(_, a)| a > 0);
                }
                for s in &snaps {
                    if !s.alive || s.id == ent_id || s.type_id == EntityTypeId::WARDEN {
                        continue;
                    }
                    let d2 = dist_sq_3d(s.pos, ent_pos);
                    if d2 <= 256.0 && !s.crouching {
                        let v2 = s.vel[0] * s.vel[0] + s.vel[1] * s.vel[1] + s.vel[2] * s.vel[2];
                        if v2 > 0.0025 || d2 <= 9.0 {
                            let boost = if d2 <= 9.0 { 35 } else { 15 };
                            if let Some((_, a)) = extra
                                .warden_anger_map
                                .iter_mut()
                                .find(|(id, _)| *id == s.id)
                            {
                                *a = a.saturating_add(boost).min(150);
                            } else if extra.warden_anger_map.len() < 32 {
                                extra.warden_anger_map.push((s.id, boost));
                            }
                        }
                    }
                }
                // Sniffing when calm near player.
                let max_anger = extra
                    .warden_anger_map
                    .iter()
                    .map(|&(_, a)| a)
                    .max()
                    .unwrap_or(0);
                if max_anger < 80
                    && let Some(near_p) = snaps
                        .iter()
                        .filter(|s| {
                            s.alive
                                && s.type_id == EntityTypeId::PLAYER
                                && dist_sq_3d(s.pos, ent_pos) <= 400.0
                        })
                        .min_by(|a, b| {
                            dist_sq_3d(a.pos, ent_pos).total_cmp(&dist_sq_3d(b.pos, ent_pos))
                        })
                {
                    extra.warden_sniff_ticks += 1;
                    ent.pose = EntityPose::Sniffing;
                    ent.data
                        .set(data_idx::POSE, EntityDataValue::Pose(EntityPose::Sniffing));
                    if extra.warden_sniff_ticks >= 84 {
                        extra.warden_sniff_ticks = 0;
                        if let Some((_, a)) = extra
                            .warden_anger_map
                            .iter_mut()
                            .find(|(id, _)| *id == near_p.id)
                        {
                            *a = a.saturating_add(35).min(150);
                        } else if extra.warden_anger_map.len() < 32 {
                            extra.warden_anger_map.push((near_p.id, 35));
                        }
                    }
                } else {
                    extra.warden_sniff_ticks = 0;
                    if ent.pose == EntityPose::Sniffing {
                        ent.pose = EntityPose::Standing;
                        ent.data
                            .set(data_idx::POSE, EntityDataValue::Pose(EntityPose::Standing));
                    }
                }
                let final_max_anger = extra
                    .warden_anger_map
                    .iter()
                    .map(|&(_, a)| a)
                    .max()
                    .unwrap_or(0);
                if brain.warden_anger != final_max_anger {
                    brain.warden_anger = final_max_anger;
                    ent.data.set(
                        data_idx::WARDEN_ANGER,
                        EntityDataValue::Int(i32::from(final_max_anger)),
                    );
                }
                // Darkness aura within 20 blocks.
                if (final_max_anger >= 40 || brain.target_entity_id.is_some())
                    && extra.warden_darkness_cooldown == 0
                {
                    extra.warden_darkness_cooldown = 120;
                    for p in snaps.iter().filter(|s| {
                        s.alive
                            && s.type_id == EntityTypeId::PLAYER
                            && dist_sq_3d(s.pos, ent_pos) <= 400.0
                    }) {
                        pending_damage.push(PendingMobDamage {
                            target_id: p.id,
                            damage: 0.0,
                            src_pos: ent_pos,
                            extra_vel: None,
                            effect: Some(ActiveEffect::new(EffectId::DARKNESS, 260, 0)),
                        });
                    }
                }
                // Pick angriest target (anger >= 80, or >= 40 if already tracking).
                let best_angry = extra
                    .warden_anger_map
                    .iter()
                    .filter(|&&(_, a)| a >= 80)
                    .max_by_key(|&&(_, a)| a)
                    .and_then(|&(tid, _)| snaps.iter().find(|s| s.alive && s.id == tid).copied());
                desired_target = best_angry.or_else(|| {
                    snaps
                        .iter()
                        .filter(|s| {
                            s.alive
                                && s.type_id == EntityTypeId::PLAYER
                                && !s.crouching
                                && dist_sq_3d(s.pos, ent_pos) <= follow_sq
                        })
                        .min_by(|a, b| {
                            dist_sq_3d(a.pos, ent_pos).total_cmp(&dist_sq_3d(b.pos, ent_pos))
                        })
                        .copied()
                });
            } else if matches!(
                type_id,
                EntityTypeId::GUARDIAN | EntityTypeId::ELDER_GUARDIAN
            ) {
                if !ent.in_water && ent.on_ground && world_tick.is_multiple_of(10) {
                    ent.vel[1] = 0.4;
                    ent.on_ground = false;
                }
                if type_id == EntityTypeId::ELDER_GUARDIAN && extra.elder_fatigue_cooldown == 0 {
                    extra.elder_fatigue_cooldown = 1200;
                    for p in snaps.iter().filter(|s| {
                        s.alive
                            && s.type_id == EntityTypeId::PLAYER
                            && dist_sq_3d(s.pos, ent_pos) <= 2500.0
                    }) {
                        pending_damage.push(PendingMobDamage {
                            target_id: p.id,
                            damage: 0.0,
                            src_pos: ent_pos,
                            extra_vel: None,
                            effect: Some(ActiveEffect::new(EffectId::MINING_FATIGUE, 6000, 2)),
                        });
                    }
                }
                // Thorns reflection when struck.
                if ent.invulnerable_ticks == entities::DEFAULT_IFRAME_TICKS
                    && let Some(attacker) = snaps
                        .iter()
                        .filter(|s| s.alive && s.id != ent_id && dist_sq_3d(s.pos, ent_pos) <= 16.0)
                        .min_by(|a, b| {
                            dist_sq_3d(a.pos, ent_pos).total_cmp(&dist_sq_3d(b.pos, ent_pos))
                        })
                {
                    pending_damage.push(PendingMobDamage {
                        target_id: attacker.id,
                        damage: 2.0,
                        src_pos: ent_pos,
                        extra_vel: None,
                        effect: None,
                    });
                }
                desired_target = snaps
                    .iter()
                    .filter(|s| {
                        s.alive
                            && matches!(
                                s.type_id,
                                EntityTypeId::PLAYER
                                    | EntityTypeId::SQUID
                                    | EntityTypeId::GLOW_SQUID
                                    | EntityTypeId::AXOLOTL
                            )
                            && dist_sq_3d(s.pos, ent_pos) <= follow_sq
                    })
                    .min_by(|a, b| {
                        dist_sq_3d(a.pos, ent_pos).total_cmp(&dist_sq_3d(b.pos, ent_pos))
                    })
                    .copied();
            } else {
                if type_id == EntityTypeId::ZOMBIFIED_PIGLIN
                    && brain.anger_ticks > 0
                    && let Some(uuid) = brain.anger_target_uuid
                {
                    pending_zpiglin_aggro.push((ent_pos, uuid));
                }
                let spider = matches!(type_id, EntityTypeId::SPIDER | EntityTypeId::CAVE_SPIDER);
                let bright = if spider {
                    let [x, y, z] = ent_eye.map(|v| v.floor() as i32);
                    let pos = BlockPos { x, y, z };
                    world.local_light().map_or_else(
                        || is_daylight && can_see_sky(world, pos),
                        |l| l.raw_brightness(pos, sky_dimming(world)) >= 8,
                    )
                } else {
                    is_daylight
                };
                desired_target = brain::select_target(
                    type_id, ent_id, ent_pos, brain, &snaps, follow_sq, bright,
                );
            }
        }

        if type_id == EntityTypeId::VILLAGER {
            flee_from = village::tick_villager(
                ent,
                extra,
                &snaps,
                world,
                &mut pending_gossip_pairs,
                &mut pending_golem_checks,
            );
        }

        // Creeper swell / explode logic.
        if type_id == EntityTypeId::CREEPER {
            let mut exploded = false;
            if let EntityKindState::Mob(ref mut brain) = ent.kind {
                let in_fuse_range = desired_target
                    .is_some_and(|t| dist_sq_3d(t.pos, ent_pos) <= 9.0)
                    || brain.creeper_ignited;
                let cancel_range = desired_target.is_none_or(|t| dist_sq_3d(t.pos, ent_pos) > 49.0)
                    && !brain.creeper_ignited;
                let prev_swell = brain.creeper_swell;
                if in_fuse_range {
                    brain.creeper_swell = (brain.creeper_swell + 1).min(brain.creeper_max_swell);
                    if brain.creeper_swell >= brain.creeper_max_swell {
                        let power = if brain.creeper_powered { 6.0 } else { 3.0 };
                        pending_explosions.push((ent_pos, power, false, true));
                        ent.removed = true;
                        exploded = true;
                    }
                } else if cancel_range {
                    brain.creeper_swell = (brain.creeper_swell - 1).max(0);
                }
                if !exploded && brain.creeper_swell != prev_swell {
                    let dir = if brain.creeper_swell > prev_swell {
                        1
                    } else {
                        -1
                    };
                    ent.data
                        .set_creeper_state(dir, brain.creeper_powered, brain.creeper_ignited);
                }
            }
            if exploded {
                reports.push(MobAiStepReport {
                    entity_id: ent_id,
                    attacked_target_id: None,
                    damage_dealt: 0.0,
                    explosion_triggered: true,
                    spawned_children: Vec::new(),
                });
                continue;
            }
        }

        let EntityKindState::Mob(b) = &ent.kind else {
            continue;
        };
        let visit = b
            .villager
            .as_ref()
            .and_then(|v| match extra.brain.activity {
                Activity::Rest => v.bed_pos,
                Activity::Work => v.workstation_pos,
                Activity::Meet => v.meeting_pos,
                _ => None,
            })
            .map(site_center);
        let hold =
            b.sitting || creaking_frozen || b.villager.as_ref().is_some_and(|v| v.is_sleeping);
        let mind = &mut extra.brain;
        mind.remember(
            MemoryModuleType::AttackTarget,
            desired_target.map(|e| e.id),
            world_tick,
            20,
        );
        mind.remember(
            MemoryModuleType::BreedTarget,
            breed_partner.map(|e| e.id),
            world_tick,
            20,
        );
        let eligible = [
            (Goal::Hold, hold),
            (
                Goal::Float,
                ent.in_water
                    && type_id != EntityTypeId::DROWNED
                    && !meta.is_aquatic
                    && !ent.no_gravity,
            ),
            (Goal::Flee, flee_from.is_some()),
            (
                Goal::Attack,
                mind.recall(MemoryModuleType::AttackTarget, world_tick)
                    .is_some(),
            ),
            (
                Goal::Breed,
                mind.recall(MemoryModuleType::BreedTarget, world_tick)
                    .is_some(),
            ),
            (Goal::Visit, visit.is_some()),
            (
                Goal::Look,
                mind.recall(MemoryModuleType::NearestPlayer, world_tick)
                    .is_some(),
            ),
            (Goal::Wander, true),
        ];
        specs.clear();
        for (goal, enabled) in eligible {
            if enabled {
                specs.push(goal.spec());
            }
        }
        mind.goals.tick(&specs, 0);
        if mind.goals.active(Goal::Hold) {
            continue;
        }
        if mind.goals.active(Goal::Float) && !ent.walks_on_land() {
            ent.vel[1] = (ent.vel[1] + 0.04).min(0.3);
        }
        if !mind.goals.active(Goal::Attack) {
            desired_target = None;
        }
        if !mind.goals.active(Goal::Breed) {
            breed_partner = None;
        }
        if let EntityKindState::Mob(b) = &mut ent.kind {
            b.target_entity_id = desired_target.map(|e| e.id);
        }
        if mind.goals.active(Goal::Look)
            && let Some(id) = mind.recall(MemoryModuleType::NearestPlayer, world_tick)
            && let Some(p) = players.iter().find(|p| p.id == id)
        {
            ent.head_yaw = yaw_from_delta(p.pos[0] - ent_pos[0], p.pos[2] - ent_pos[2]);
        }
        // Movement via bounded A* or wander.
        let mut attacked_target_id = None;
        let mut damage_dealt = 0.0_f32;
        let eval_kind = if matches!(
            type_id,
            EntityTypeId::AXOLOTL
                | EntityTypeId::FROG
                | EntityTypeId::DROWNED
                | EntityTypeId::TURTLE
        ) {
            NodeEvaluatorKind::Amphibious
        } else if meta.is_aquatic && ent.in_water {
            NodeEvaluatorKind::Swim
        } else if matches!(
            type_id,
            EntityTypeId::BEE
                | EntityTypeId::BAT
                | EntityTypeId::PHANTOM
                | EntityTypeId::GHAST
                | EntityTypeId::BLAZE
                | EntityTypeId::VEX
                | EntityTypeId::ALLAY
        ) {
            NodeEvaluatorKind::Fly
        } else {
            NodeEvaluatorKind::Walk
        };

        let base_speed = meta.movement_speed.max(0.15);
        // Limit the AI's acceleration only. External impulses, mount
        // controls, and the vertical component of jumps remain independent.
        let speed = if !ent.walks_on_land() {
            base_speed
        } else if ent.in_water {
            0.03
        } else if ent.on_ground {
            base_speed.min(0.35) * 0.5
        } else {
            // Air has much less drag than grass.
            base_speed.min(0.35) * 0.1
        };
        if mind.goals.active(Goal::Visit)
            && let Some(site) = visit
        {
            let size = ent.dimensions();
            if dist_sq_3d(site, ent_pos) > 2.25
                && let EntityKindState::Mob(b) = &mut ent.kind
                && let Some(next) = PathNavigation::steer(world, b, ent_pos, site, size, eval_kind)
            {
                let dx = next[0] - ent_pos[0];
                let dz = next[2] - ent_pos[2];
                let mult = speed * 0.35 / dx.hypot(dz).max(0.1);
                ent.vel[0] += mult * dx;
                ent.vel[2] += mult * dz;
                if next[1] > ent_pos[1] + 0.5 && ent.on_ground {
                    ent.vel[1] = 0.42;
                }
            }
        } else if mind.goals.active(Goal::Flee)
            && let Some(flee) = flee_from
        {
            let dx = ent_pos[0] - flee[0];
            let dz = ent_pos[2] - flee[2];
            let len = (dx * dx + dz * dz).sqrt().max(1.0e-4);
            ent.vel[0] += (dx / len) * speed * 0.45;
            ent.vel[2] += (dz / len) * speed * 0.45;
            ent.yaw = yaw_from_delta(dx, dz);
            ent.head_yaw = ent.yaw;
        } else if let Some(partner) = breed_partner {
            let dx = partner.pos[0] - ent_pos[0];
            let dz = partner.pos[2] - ent_pos[2];
            let len = (dx * dx + dz * dz).sqrt().max(1.0e-4);
            ent.vel[0] += (dx / len) * speed * 0.5;
            ent.vel[2] += (dz / len) * speed * 0.5;
            ent.yaw = yaw_from_delta(dx, dz);
            ent.head_yaw = ent.yaw;
        } else if let Some(target) = desired_target {
            let d2 = dist_sq_3d(target.pos, ent_pos);
            let dist = d2.sqrt().max(1.0e-4);
            let dx = target.pos[0] - ent_pos[0];
            let dy = target.pos[1] - ent_pos[1];
            let dz = target.pos[2] - ent_pos[2];
            ent.yaw = yaw_from_delta(dx, dz);
            ent.head_yaw = ent.yaw;

            // Counter the bottom walker's downward drift while pursuing a
            // swimmer. Night pursuit can also lead up to a dry bank.
            let swimming = type_id == EntityTypeId::DROWNED && ent.in_water;
            if swimming {
                ent.vel[1] += 0.025 + dy.clamp(-1.0, 1.0) * 0.035;
                if d2 > 2.25 {
                    ent.vel[0] += dx / dist * 0.018;
                    ent.vel[2] += dz / dist * 0.018;
                }
            }

            // Shulker peek, homing bullet, and hurt teleport.
            if type_id == EntityTypeId::SHULKER {
                if ent.invulnerable_ticks == entities::DEFAULT_IFRAME_TICKS
                    && extra.shulker_teleport_cooldown == 0
                {
                    extra.shulker_teleport_cooldown = 40;
                    let _ = try_random_teleport(ent, world, world_tick ^ (ent_id as u64));
                }
                if let EntityKindState::Mob(ref mut b) = ent.kind {
                    if b.shulker_peek != 30 {
                        b.shulker_peek = 30;
                        ent.data
                            .set(data_idx::SHULKER_PEEK, EntityDataValue::Byte(30));
                    }
                    if d2 <= 256.0 && b.ranged_cooldown == 0 {
                        b.ranged_cooldown = 50;
                        let bullet_vel = [dx / dist * 0.45, dy / dist * 0.45, dz / dist * 0.45];
                        pending_projectiles.push(PendingProjectileSpawn {
                            proj_type: EntityTypeId::SHULKER_BULLET,
                            pos: ent_eye,
                            vel: bullet_vel,
                            owner: ent_id,
                            target_id: Some(target.id),
                            potion_effect_id: None,
                            effect_duration_ticks: 0,
                            effect_amplifier: 0,
                            explosion_power: 0.0,
                            base_damage: 4.0,
                            no_gravity: true,
                        });
                    }
                }
            } else if matches!(
                type_id,
                EntityTypeId::GUARDIAN | EntityTypeId::ELDER_GUARDIAN
            ) {
                let charge_dur: u8 = if type_id == EntityTypeId::ELDER_GUARDIAN {
                    60
                } else {
                    80
                };
                if ent.in_water && d2 > 9.0 {
                    ent.vel[0] += (dx / dist) * speed * 0.4;
                    ent.vel[1] += (dy / dist) * speed * 0.3;
                    ent.vel[2] += (dz / dist) * speed * 0.4;
                }
                if let EntityKindState::Mob(ref mut b) = ent.kind {
                    if d2 <= 256.0 {
                        ent.data.set(
                            data_idx::GUARDIAN_ATTACK_TARGET,
                            EntityDataValue::Int(target.id),
                        );
                        b.guardian_beam_ticks = b.guardian_beam_ticks.saturating_add(1);
                        if b.guardian_beam_ticks >= charge_dur {
                            b.guardian_beam_ticks = 0;
                            let dmg = if type_id == EntityTypeId::ELDER_GUARDIAN {
                                8.0
                            } else {
                                6.0
                            };
                            pending_damage.push(PendingMobDamage {
                                target_id: target.id,
                                damage: dmg,
                                src_pos: ent_pos,
                                extra_vel: None,
                                effect: None,
                            });
                            attacked_target_id = Some(target.id);
                            damage_dealt = dmg;
                        }
                    } else {
                        b.guardian_beam_ticks = 0;
                        ent.data
                            .set(data_idx::GUARDIAN_ATTACK_TARGET, EntityDataValue::Int(0));
                    }
                }
            } else if type_id == EntityTypeId::WITHER {
                // Hover above target and fire black/blue Wither skulls from 3 heads.
                let hover_y = target.pos[1] + 5.0;
                let h_dy = hover_y - ent_pos[1];
                ent.vel[0] += (dx / dist) * speed * 0.35;
                ent.vel[1] += (h_dy.clamp(-1.0, 1.0)) * 0.08;
                ent.vel[2] += (dz / dist) * speed * 0.35;
                if let EntityKindState::Mob(ref mut b) = ent.kind
                    && extra.wither_invulnerable_ticks == 0
                    && d2 <= 1024.0
                {
                    if b.ranged_cooldown == 0 {
                        b.ranged_cooldown = 40;
                        let skull_vel = [
                            dx / dist * 1.3,
                            (target.eye[1] - ent_eye[1]) / dist * 1.3,
                            dz / dist * 1.3,
                        ];
                        let is_blue = splitmix64(world_tick ^ (ent_id as u64)).is_multiple_of(10);
                        pending_projectiles.push(PendingProjectileSpawn {
                            proj_type: EntityTypeId::WITHER_SKULL,
                            pos: ent_eye,
                            vel: skull_vel,
                            owner: ent_id,
                            target_id: Some(target.id),
                            potion_effect_id: None,
                            effect_duration_ticks: 0,
                            effect_amplifier: 0,
                            explosion_power: if is_blue { 2.0 } else { 1.0 },
                            base_damage: 8.0,
                            no_gravity: true,
                        });
                    }
                    for head_i in 0..2 {
                        if extra.wither_head_cooldowns[head_i] == 0 {
                            extra.wither_head_cooldowns[head_i] = 20 + (head_i as u16) * 5;
                            let side_off = if head_i == 0 { 0.8 } else { -0.8 };
                            let origin = [ent_eye[0] + side_off, ent_eye[1] - 0.3, ent_eye[2]];
                            let skull_vel = [
                                dx / dist * 1.15,
                                (target.eye[1] - origin[1]) / dist * 1.15,
                                dz / dist * 1.15,
                            ];
                            pending_projectiles.push(PendingProjectileSpawn {
                                proj_type: EntityTypeId::WITHER_SKULL,
                                pos: origin,
                                vel: skull_vel,
                                owner: ent_id,
                                target_id: Some(target.id),
                                potion_effect_id: None,
                                effect_duration_ticks: 0,
                                effect_amplifier: 0,
                                explosion_power: 1.0,
                                base_damage: 8.0,
                                no_gravity: true,
                            });
                        }
                    }
                }
            } else if type_id == EntityTypeId::EVOKER {
                if d2 < 16.0 {
                    ent.vel[0] -= (dx / dist) * speed * 0.4;
                    ent.vel[2] -= (dz / dist) * speed * 0.4;
                } else if d2 > 144.0 {
                    ent.vel[0] += (dx / dist) * speed * 0.35;
                    ent.vel[2] += (dz / dist) * speed * 0.35;
                }
                if extra.evoker_spell_cooldown == 0 && d2 <= 256.0 {
                    extra.evoker_spell_cooldown = 80;
                    extra.evoker_spell_kind = (extra.evoker_spell_kind + 1) % 2;
                    let existing_vexes = snaps
                        .iter()
                        .filter(|s| {
                            s.alive
                                && s.type_id == EntityTypeId::VEX
                                && dist_sq_3d(s.pos, ent_pos) <= 1024.0
                        })
                        .count();
                    if extra.evoker_spell_kind == 0 && existing_vexes < 6 {
                        for v_i in 0..2 {
                            let s = splitmix64(world_tick ^ (ent_id as u64) ^ (v_i as u64));
                            let ox = ((s & 3) as f64) - 1.5;
                            let oz = (((s >> 4) & 3) as f64) - 1.5;
                            pending_summon_vex.push((
                                ent.dimension,
                                [ent_pos[0] + ox, ent_pos[1] + 1.0, ent_pos[2] + oz],
                                ent_id,
                            ));
                        }
                    } else {
                        let steps = 5;
                        for step in 1..=steps {
                            let frac = f64::from(step) * 1.4;
                            pending_fangs.push((
                                ent.dimension,
                                [
                                    ent_pos[0] + (dx / dist) * frac,
                                    ent_pos[1],
                                    ent_pos[2] + (dz / dist) * frac,
                                ],
                                ent_id,
                            ));
                        }
                    }
                }
            } else if type_id == EntityTypeId::PHANTOM {
                // Orbit high above player then swoop in.
                extra.phantom_circle_angle =
                    (extra.phantom_circle_angle + 0.08) % core::f32::consts::TAU;
                if extra.phantom_swoop_ticks > 0 {
                    extra.phantom_swoop_ticks -= 1;
                    ent.vel[0] += (dx / dist) * speed * 0.55;
                    ent.vel[1] += (dy / dist) * speed * 0.55;
                    ent.vel[2] += (dz / dist) * speed * 0.55;
                    if d2 <= 4.0
                        && let EntityKindState::Mob(ref mut b) = ent.kind
                        && b.attack_cooldown == 0
                        && melee_clear(world, ent_eye, target.eye)
                    {
                        b.attack_cooldown = 20;
                        let dmg = meta.attack_damage.max(2.0) as f32;
                        pending_damage.push(PendingMobDamage {
                            target_id: target.id,
                            damage: dmg,
                            src_pos: ent_pos,
                            extra_vel: None,
                            effect: None,
                        });
                        attacked_target_id = Some(target.id);
                        damage_dealt = dmg;
                        extra.phantom_swoop_ticks = 0;
                    }
                } else {
                    let orbit_x = target.pos[0] + f64::from(extra.phantom_circle_angle.cos()) * 8.0;
                    let orbit_y = target.pos[1] + 12.0;
                    let orbit_z = target.pos[2] + f64::from(extra.phantom_circle_angle.sin()) * 8.0;
                    let odx = orbit_x - ent_pos[0];
                    let ody = orbit_y - ent_pos[1];
                    let odz = orbit_z - ent_pos[2];
                    let olen = (odx * odx + ody * ody + odz * odz).sqrt().max(1.0e-4);
                    ent.vel[0] += (odx / olen) * speed * 0.35;
                    ent.vel[1] += (ody / olen) * speed * 0.35;
                    ent.vel[2] += (odz / olen) * speed * 0.35;
                    if (world_tick + (ent_id as u64)).is_multiple_of(120) {
                        extra.phantom_swoop_ticks = 60;
                    }
                }
            } else if type_id == EntityTypeId::WARDEN {
                // Chase target; use Sonic Boom at range (3..=15 blocks) or 30 dmg melee up close.
                if d2 > 6.25 {
                    ent.vel[0] += (dx / dist) * speed * 0.45;
                    ent.vel[2] += (dz / dist) * speed * 0.45;
                }
                if d2 <= 6.25
                    && let EntityKindState::Mob(ref mut b) = ent.kind
                    && b.attack_cooldown == 0
                    && melee_clear(world, ent_eye, target.eye)
                {
                    b.attack_cooldown = 20;
                    pending_damage.push(PendingMobDamage {
                        target_id: target.id,
                        damage: 30.0,
                        src_pos: ent_pos,
                        extra_vel: Some([0.0, 0.5, 0.0]),
                        effect: None,
                    });
                    attacked_target_id = Some(target.id);
                    damage_dealt = 30.0;
                } else if d2 > 6.25 && d2 <= 225.0 && extra.warden_sonic_cooldown == 0 {
                    extra.warden_sonic_cooldown = 80;
                    ent.pose = EntityPose::Roaring;
                    ent.data
                        .set(data_idx::POSE, EntityDataValue::Pose(EntityPose::Roaring));
                    pending_damage.push(PendingMobDamage {
                        target_id: target.id,
                        damage: 10.0,
                        src_pos: ent_pos,
                        extra_vel: Some([dx / dist * 2.5, 0.5, dz / dist * 2.5]),
                        effect: None,
                    });
                    attacked_target_id = Some(target.id);
                    damage_dealt = 10.0;
                }
            } else {
                // Standard ranged & melee archetypes (Skeleton variants, Drowned, Pillager, Ghast, Blaze, Witch, Breeze, SnowGolem, Slime, Melee).
                let is_trident_drowned =
                    type_id == EntityTypeId::DROWNED && (ent_id % 3 == 0) && d2 > 12.25;
                let is_ranged = is_trident_drowned
                    || matches!(
                        type_id,
                        EntityTypeId::SKELETON
                            | EntityTypeId::STRAY
                            | EntityTypeId::BOGGED
                            | EntityTypeId::PARCHED
                            | EntityTypeId::PILLAGER
                            | EntityTypeId::GHAST
                            | EntityTypeId::BLAZE
                            | EntityTypeId::WITCH
                            | EntityTypeId::BREEZE
                            | EntityTypeId::SNOW_GOLEM
                    );

                // Ranged strafing / altitude hover.
                if is_ranged {
                    if type_id == EntityTypeId::GHAST {
                        let hover_dy = (target.pos[1] + 6.0) - ent_pos[1];
                        ent.vel[1] += hover_dy.clamp(-1.0, 1.0) * 0.05;
                        if d2 < 144.0 {
                            ent.vel[0] -= (dx / dist) * speed * 0.3;
                            ent.vel[2] -= (dz / dist) * speed * 0.3;
                        } else if d2 > 1024.0 {
                            ent.vel[0] += (dx / dist) * speed * 0.3;
                            ent.vel[2] += (dz / dist) * speed * 0.3;
                        }
                    } else if type_id == EntityTypeId::BLAZE {
                        let hover_dy = (target.pos[1] + 1.5) - ent_pos[1];
                        ent.vel[1] += hover_dy.clamp(-1.0, 1.0) * 0.06;
                        if d2 > 100.0 {
                            ent.vel[0] += (dx / dist) * speed * 0.35;
                            ent.vel[2] += (dz / dist) * speed * 0.35;
                        }
                    } else if matches!(
                        type_id,
                        EntityTypeId::SKELETON
                            | EntityTypeId::STRAY
                            | EntityTypeId::BOGGED
                            | EntityTypeId::PARCHED
                            | EntityTypeId::PILLAGER
                    ) {
                        if d2 < 16.0 {
                            ent.vel[0] -= (dx / dist) * speed * 0.35;
                            ent.vel[2] -= (dz / dist) * speed * 0.35;
                        } else if d2 <= 225.0 {
                            let strafe_sign = if (world_tick / 40).is_multiple_of(2) {
                                1.0
                            } else {
                                -1.0
                            };
                            ent.vel[0] += (-dz / dist) * strafe_sign * speed * 0.25;
                            ent.vel[2] += (dx / dist) * strafe_sign * speed * 0.25;
                        } else {
                            ent.vel[0] += (dx / dist) * speed * 0.4;
                            ent.vel[2] += (dz / dist) * speed * 0.4;
                        }
                    }
                }

                // Witch self-healing potion below 50% HP.
                if type_id == EntityTypeId::WITCH
                    && ent.health < ent.max_health * 0.5
                    && let EntityKindState::Mob(ref mut b) = ent.kind
                    && b.ranged_cooldown == 0
                {
                    b.ranged_cooldown = 60;
                    ent.health = (ent.health + 4.0).min(ent.max_health);
                    ent.data.set_health(ent.health);
                }

                // Ghast / Blaze charging flags & projectile firing.
                let max_ranged_sq = if type_id == EntityTypeId::GHAST {
                    4096.0
                } else {
                    256.0
                };
                if is_ranged
                    && d2 <= max_ranged_sq
                    && let EntityKindState::Mob(ref mut b) = ent.kind
                {
                    if type_id == EntityTypeId::GHAST {
                        let charging = b.ranged_cooldown > 0 && b.ranged_cooldown <= 20;
                        ent.data
                            .set(data_idx::GHAST_CHARGING, EntityDataValue::Boolean(charging));
                    } else if type_id == EntityTypeId::BLAZE {
                        let on_fire_flag = if b.ranged_cooldown <= 20 { 1_i8 } else { 0_i8 };
                        ent.data
                            .set(data_idx::BLAZE_FLAGS, EntityDataValue::Byte(on_fire_flag));
                    }
                    if b.ranged_cooldown == 0 {
                        b.ranged_cooldown = match type_id {
                            EntityTypeId::GHAST => 60,
                            EntityTypeId::BLAZE => 50,
                            EntityTypeId::BOGGED => 70,
                            EntityTypeId::WITCH => 60,
                            EntityTypeId::SNOW_GOLEM => 20,
                            _ => 40,
                        };
                        let proj_type = match type_id {
                            EntityTypeId::GHAST => EntityTypeId::FIREBALL,
                            EntityTypeId::BLAZE => EntityTypeId::SMALL_FIREBALL,
                            EntityTypeId::WITCH => EntityTypeId::SPLASH_POTION,
                            EntityTypeId::BREEZE => EntityTypeId::BREEZE_WIND_CHARGE,
                            EntityTypeId::SNOW_GOLEM => EntityTypeId::SNOWBALL,
                            EntityTypeId::DROWNED => EntityTypeId::TRIDENT,
                            _ => EntityTypeId::ARROW,
                        };
                        let (potion_effect_id, effect_duration_ticks, effect_amplifier) =
                            match type_id {
                                EntityTypeId::STRAY => {
                                    (Some(u16::from(EffectId::SLOWNESS.0)), 600, 0)
                                }
                                EntityTypeId::BOGGED => {
                                    (Some(u16::from(EffectId::POISON.0)), 80, 0)
                                }
                                EntityTypeId::WITCH => {
                                    if d2 > 64.0 && !target.has_slowness {
                                        (Some(u16::from(EffectId::SLOWNESS.0)), 1800, 0)
                                    } else if target.health >= 8.0 && !target.has_poison {
                                        (Some(u16::from(EffectId::POISON.0)), 900, 0)
                                    } else if d2 <= 9.0
                                        && splitmix64(world_tick ^ (ent_id as u64))
                                            .is_multiple_of(4)
                                    {
                                        (Some(u16::from(EffectId::WEAKNESS.0)), 1800, 0)
                                    } else {
                                        (Some(u16::from(EffectId::INSTANT_DAMAGE.0)), 1, 0)
                                    }
                                }
                                _ => (None, 0, 0),
                            };
                        let no_gravity = matches!(
                            proj_type,
                            EntityTypeId::FIREBALL
                                | EntityTypeId::SMALL_FIREBALL
                                | EntityTypeId::BREEZE_WIND_CHARGE
                        );
                        let proj_vel = if no_gravity {
                            [
                                dx / dist * 1.2,
                                (target.eye[1] - ent_eye[1]) / dist * 1.2,
                                dz / dist * 1.2,
                            ]
                        } else {
                            [
                                dx / dist * 1.4,
                                (target.eye[1] - ent_eye[1]) / dist * 1.4 + 0.1,
                                dz / dist * 1.4,
                            ]
                        };
                        pending_projectiles.push(PendingProjectileSpawn {
                            proj_type,
                            pos: ent_eye,
                            vel: proj_vel,
                            owner: ent_id,
                            target_id: Some(target.id),
                            potion_effect_id,
                            effect_duration_ticks,
                            effect_amplifier,
                            explosion_power: if proj_type == EntityTypeId::FIREBALL {
                                1.0
                            } else {
                                0.0
                            },
                            base_damage: if proj_type == EntityTypeId::TRIDENT {
                                8.0
                            } else {
                                2.0
                            },
                            no_gravity,
                        });
                    }
                } else if matches!(type_id, EntityTypeId::SLIME | EntityTypeId::MAGMA_CUBE) {
                    if let EntityKindState::Mob(ref mut b) = ent.kind {
                        if ent.on_ground {
                            if b.jump_delay == 0 {
                                b.jump_delay =
                                    10 + (splitmix64(world_tick ^ ent_id as u64) % 20) as u8;
                                let hlen = (dx * dx + dz * dz).sqrt().max(1.0e-4);
                                ent.vel[0] += (dx / hlen) * speed * 0.6;
                                ent.vel[1] = 0.42;
                                ent.vel[2] += (dz / hlen) * speed * 0.6;
                                ent.on_ground = false;
                            } else {
                                b.jump_delay -= 1;
                            }
                        }
                        if d2 <= 3.0
                            && b.attack_cooldown == 0
                            && b.slime_size >= 2
                            && melee_clear(world, ent_eye, target.eye)
                        {
                            b.attack_cooldown = 20;
                            let dmg = f32::from(b.slime_size)
                                + if type_id == EntityTypeId::MAGMA_CUBE {
                                    2.0
                                } else {
                                    0.0
                                };
                            pending_damage.push(PendingMobDamage {
                                target_id: target.id,
                                damage: dmg,
                                src_pos: ent_pos,
                                extra_vel: None,
                                effect: None,
                            });
                            attacked_target_id = Some(target.id);
                            damage_dealt = dmg;
                        }
                    }
                } else if d2 > 2.25 && !is_ranged && !swimming {
                    let size = ent.dimensions();
                    if let EntityKindState::Mob(ref mut b) = ent.kind
                        && let Some(steer) =
                            PathNavigation::steer(world, b, ent_pos, target.pos, size, eval_kind)
                    {
                        let sdx = steer[0] - ent_pos[0];
                        let sdz = steer[2] - ent_pos[2];
                        let slen = sdx.hypot(sdz);
                        if steer[1] > ent_pos[1] + 0.5 && ent.on_ground {
                            ent.vel[1] = 0.42;
                        }
                        if slen > 1.0e-4 {
                            ent.vel[0] += (sdx / slen) * speed * 0.45;
                            ent.vel[2] += (sdz / slen) * speed * 0.45;
                        }
                        if eval_kind != NodeEvaluatorKind::Walk {
                            let sdy = steer[1] - ent_pos[1];
                            ent.vel[1] += sdy.clamp(-1.0, 1.0) * 0.05;
                        }
                    }
                }

                // Melee hit check.
                let reach = if type_id == EntityTypeId::IRON_GOLEM {
                    3.0
                } else {
                    2.0
                };
                if !is_ranged
                    && !matches!(
                        type_id,
                        EntityTypeId::CREEPER | EntityTypeId::SLIME | EntityTypeId::MAGMA_CUBE
                    )
                    && d2 <= reach * reach
                    && let EntityKindState::Mob(ref mut b) = ent.kind
                    && b.attack_cooldown == 0
                    && melee_clear(world, ent_eye, target.eye)
                {
                    b.attack_cooldown = 20;
                    let dmg = if type_id == EntityTypeId::IRON_GOLEM {
                        7.0 + (splitmix64(world_tick ^ ent_id as u64) % 15) as f32
                    } else if type_id == EntityTypeId::VEX {
                        9.0
                    } else if type_id == EntityTypeId::PIGLIN_BRUTE {
                        13.0
                    } else if meta.attack_damage > 0.0 {
                        meta.attack_damage as f32
                    } else {
                        2.0
                    };
                    let extra_vel = if matches!(
                        type_id,
                        EntityTypeId::IRON_GOLEM | EntityTypeId::HOGLIN | EntityTypeId::RAVAGER
                    ) {
                        Some([0.0, 0.45, 0.0])
                    } else {
                        None
                    };
                    let melee_effect = match type_id {
                        EntityTypeId::WITHER_SKELETON => {
                            Some(ActiveEffect::new(EffectId::WITHER, 200, 0))
                        }
                        EntityTypeId::CAVE_SPIDER => {
                            Some(ActiveEffect::new(EffectId::POISON, 140, 0))
                        }
                        EntityTypeId::HUSK => Some(ActiveEffect::new(EffectId::HUNGER, 140, 0)),
                        _ => None,
                    };
                    pending_damage.push(PendingMobDamage {
                        target_id: target.id,
                        damage: dmg,
                        src_pos: ent_pos,
                        extra_vel,
                        effect: melee_effect,
                    });
                    attacked_target_id = Some(target.id);
                    damage_dealt = dmg;
                }
            }
        } else {
            if type_id == EntityTypeId::SHULKER
                && let EntityKindState::Mob(ref mut b) = ent.kind
                && b.shulker_peek != 0
            {
                b.shulker_peek = 0;
                ent.data
                    .set(data_idx::SHULKER_PEEK, EntityDataValue::Byte(0));
            }
            idle_wander(ent, world, base_speed, mind.goals.active(Goal::Look));
        }

        if attacked_target_id.is_some() {
            reports.push(MobAiStepReport {
                entity_id: ent_id,
                attacked_target_id,
                damage_dealt,
                explosion_triggered: false,
                spawned_children: Vec::new(),
            });
        }
    }

    // Apply deferred damage & melee/aura status effects.
    for item in pending_damage {
        if item.damage > 0.0
            && let Some(target) = shard.get_mut(item.target_id)
        {
            let applied = target.apply_damage_kind(
                item.damage,
                Some(item.src_pos),
                world_tick,
                crate::combat_effects::DamageKind::Melee,
            );
            if applied > 0.0
                && let Some(ev) = item.extra_vel
            {
                target.vel[0] += ev[0];
                target.vel[1] += ev[1];
                target.vel[2] += ev[2];
                target.on_ground = false;
            }
        }
        if let Some(eff) = item.effect {
            shard.apply_effect(item.target_id, eff);
        }
    }

    for sp in pending_projectiles {
        if let Ok(pid) = shard.spawn_entity(sp.proj_type, world.dimension(), sp.pos)
            && let Some(p) = shard.get_mut(pid)
        {
            p.vel = sp.vel;
            p.no_gravity = sp.no_gravity;
            if let EntityKindState::Projectile(ref mut ps) = p.kind {
                ps.owner_id = Some(sp.owner);
                ps.target_id = sp.target_id;
                ps.potion_effect_id = sp.potion_effect_id;
                ps.effect_duration_ticks = sp.effect_duration_ticks;
                ps.effect_amplifier = sp.effect_amplifier;
                ps.explosion_power = sp.explosion_power;
                ps.base_damage = sp.base_damage;
            }
        }
    }

    for (slime_type, dim, pos, size) in pending_slimes {
        if let Ok(sid) = shard.spawn_entity(slime_type, dim, pos)
            && let Some(s) = shard.get_mut(sid)
            && let EntityKindState::Mob(ref mut b) = s.kind
        {
            b.slime_size = size;
            s.max_health = f32::from(size * size);
            s.health = s.max_health;
        }
    }

    for (dim, pos, owner_id) in pending_summon_vex {
        if let Ok(vid) = shard.spawn_entity(EntityTypeId::VEX, dim, pos) {
            if let Some(v) = shard.get_mut(vid) {
                v.no_gravity = true;
            }
            let ex = mob_extra.entry(vid).or_default();
            ex.vex_owner_id = Some(owner_id);
            ex.vex_life_ticks = 800;
        }
    }

    for (dim, pos, owner_id) in pending_fangs {
        if let Ok(fid) = shard.spawn_entity(EntityTypeId::EVOKER_FANGS, dim, pos) {
            if let Some(f) = shard.get_mut(fid) {
                f.no_gravity = true;
            }
            let ex = mob_extra.entry(fid).or_default();
            ex.vex_owner_id = Some(owner_id);
        }
    }

    for (src_pos, target_uuid) in pending_zpiglin_aggro {
        for ent in shard.entities_mut() {
            if !ent.removed
                && ent.type_id == EntityTypeId::ZOMBIFIED_PIGLIN
                && dist_sq_3d(ent.pos, src_pos) <= 1024.0
                && let EntityKindState::Mob(ref mut b) = ent.kind
                && b.anger_ticks == 0
            {
                b.anger_ticks = 400;
                b.anger_target_uuid = Some(target_uuid);
            }
        }
    }

    for (a_id, b_id) in pending_gossip_pairs {
        let a_state = shard.get(a_id).and_then(|e| {
            let EntityKindState::Mob(ref br) = e.kind else {
                return None;
            };
            br.villager.as_deref().cloned()
        });
        if let Some(va) = a_state
            && let Some(eb) = shard.get_mut(b_id)
            && let EntityKindState::Mob(ref mut br) = eb.kind
            && let Some(ref mut vb) = br.villager
        {
            propagate_villager_gossip(&va, vb);
        }
    }

    for (baby_type, dim, pos, p1, p2) in pending_babies {
        if let Ok(cid) = shard.spawn_entity(baby_type, dim, pos) {
            if let Some(baby) = shard.get_mut(cid) {
                set_mob_baby(baby, true);
            }
            for pid in [p1, p2] {
                let ex = mob_extra.entry(pid).or_default();
                ex.love_ticks = 0;
                ex.breed_cooldown = 6000;
            }
            let xp = 1 + (splitmix64(world_tick ^ (cid as u64)) % 7) as u32;
            let _ = events.spawn_xp_orb(pos, xp);
            reports.push(MobAiStepReport {
                entity_id: p1,
                attacked_target_id: None,
                damage_dealt: 0.0,
                explosion_triggered: false,
                spawned_children: vec![cid],
            });
        }
    }

    for (pos, power, fire, break_blocks) in pending_explosions {
        if events
            .trigger_explosion(pos, power, fire, break_blocks)
            .is_err()
        {
            continue;
        }
        for p in shard.entities_mut().iter_mut().filter(|e| {
            e.type_id == EntityTypeId::PLAYER
                && e.dimension == world.dimension()
                && e.is_alive()
                && e.invulnerable_ticks == 0
        }) {
            let damage = mob_blast_damage(world, pos, power, p.pos);
            if damage > 0.0 {
                p.apply_damage_kind(
                    damage,
                    None,
                    world_tick,
                    crate::combat_effects::DamageKind::Explosion,
                );
            }
        }
    }

    for vid in pending_golem_checks {
        let _ = try_spawn_iron_golem(shard, vid, world_tick);
    }

    shard.mob_extra = mob_extra;
    let _ = check_mob_despawns(shard, world_tick);
    shard.tick_non_mob_entities(world, events);
    reports
}

// ---------------------------------------------------------------------------
// MC 26.3 Natural Mob Spawning & Despawning (`NaturalSpawner` + `Mob.checkDespawn`)
// ---------------------------------------------------------------------------

pub const NATURAL_SPAWN_MAGIC_NUMBER: usize = 289; // 17 * 17
const CREATURE_SPAWN_INTERVAL: u64 = 400;
pub const SPAWN_MIN_PLAYER_DIST_SQ: f64 = 24.0 * 24.0; // 576.0
pub const SPAWN_NO_DESPAWN_DIST_SQ: f64 = 32.0 * 32.0; // 1024.0

#[inline]
pub const fn category_index(cat: EntityCategory) -> usize {
    match cat {
        EntityCategory::Monster => 0,
        EntityCategory::Creature => 1,
        EntityCategory::Ambient => 2,
        EntityCategory::Axolotls => 3,
        EntityCategory::UndergroundWaterCreature => 4,
        EntityCategory::WaterCreature => 5,
        EntityCategory::WaterAmbient => 6,
        EntityCategory::Misc => 7,
    }
}

#[inline]
pub const fn category_mob_cap(cat: EntityCategory) -> Option<usize> {
    match cat {
        EntityCategory::Monster => Some(70),
        EntityCategory::Creature => Some(10),
        EntityCategory::Ambient => Some(15),
        EntityCategory::Axolotls => Some(5),
        EntityCategory::UndergroundWaterCreature => Some(5),
        EntityCategory::WaterCreature => Some(5),
        EntityCategory::WaterAmbient => Some(20),
        EntityCategory::Misc => None,
    }
}

#[inline]
pub const fn category_despawn_distance(cat: EntityCategory) -> f64 {
    match cat {
        EntityCategory::WaterAmbient => 64.0,
        _ => 128.0,
    }
}

#[inline]
pub const fn category_is_persistent(cat: EntityCategory) -> bool {
    matches!(cat, EntityCategory::Creature | EntityCategory::Misc)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BiomeSpawnEntry {
    pub entity: EntityTypeId,
    pub weight: u16,
    pub min_count: u8,
    pub max_count: u8,
}

const fn se(entity: EntityTypeId, weight: u16, min_count: u8, max_count: u8) -> BiomeSpawnEntry {
    BiomeSpawnEntry {
        entity,
        weight,
        min_count,
        max_count,
    }
}

static OVERWORLD_MONSTERS_STANDARD: [BiomeSpawnEntry; 8] = [
    se(EntityTypeId::SPIDER, 100, 4, 4),
    se(EntityTypeId::ZOMBIE, 95, 4, 4),
    se(EntityTypeId::ZOMBIE_VILLAGER, 5, 1, 1),
    se(EntityTypeId::SKELETON, 100, 4, 4),
    se(EntityTypeId::CREEPER, 100, 4, 4),
    se(EntityTypeId::SLIME, 100, 4, 4),
    se(EntityTypeId::ENDERMAN, 10, 1, 4),
    se(EntityTypeId::WITCH, 5, 1, 1),
];

static OVERWORLD_MONSTERS_DESERT: [BiomeSpawnEntry; 8] = [
    se(EntityTypeId::SPIDER, 100, 4, 4),
    se(EntityTypeId::ZOMBIE, 19, 4, 4),
    se(EntityTypeId::ZOMBIE_VILLAGER, 1, 1, 1),
    se(EntityTypeId::HUSK, 80, 4, 4),
    se(EntityTypeId::SKELETON, 100, 4, 4),
    se(EntityTypeId::CREEPER, 100, 4, 4),
    se(EntityTypeId::ENDERMAN, 10, 1, 4),
    se(EntityTypeId::WITCH, 5, 1, 1),
];

static OVERWORLD_MONSTERS_SNOWY: [BiomeSpawnEntry; 8] = [
    se(EntityTypeId::SPIDER, 100, 4, 4),
    se(EntityTypeId::ZOMBIE, 95, 4, 4),
    se(EntityTypeId::ZOMBIE_VILLAGER, 5, 1, 1),
    se(EntityTypeId::SKELETON, 20, 4, 4),
    se(EntityTypeId::STRAY, 80, 4, 4),
    se(EntityTypeId::CREEPER, 100, 4, 4),
    se(EntityTypeId::ENDERMAN, 10, 1, 4),
    se(EntityTypeId::WITCH, 5, 1, 1),
];

static OVERWORLD_MONSTERS_SWAMP: [BiomeSpawnEntry; 9] = [
    se(EntityTypeId::SPIDER, 100, 4, 4),
    se(EntityTypeId::ZOMBIE, 95, 4, 4),
    se(EntityTypeId::ZOMBIE_VILLAGER, 5, 1, 1),
    se(EntityTypeId::SKELETON, 100, 4, 4),
    se(EntityTypeId::BOGGED, 50, 4, 4),
    se(EntityTypeId::CREEPER, 100, 4, 4),
    se(EntityTypeId::SLIME, 100, 1, 1),
    se(EntityTypeId::ENDERMAN, 10, 1, 4),
    se(EntityTypeId::WITCH, 5, 1, 1),
];

static OVERWORLD_MONSTERS_OCEAN: [BiomeSpawnEntry; 8] = [
    se(EntityTypeId::SPIDER, 100, 4, 4),
    se(EntityTypeId::ZOMBIE, 95, 4, 4),
    se(EntityTypeId::DROWNED, 5, 1, 1),
    se(EntityTypeId::SKELETON, 100, 4, 4),
    se(EntityTypeId::CREEPER, 100, 4, 4),
    se(EntityTypeId::SLIME, 100, 4, 4),
    se(EntityTypeId::ENDERMAN, 10, 1, 4),
    se(EntityTypeId::WITCH, 5, 1, 1),
];

static OVERWORLD_MONSTERS_RIVER: [BiomeSpawnEntry; 2] = [
    se(EntityTypeId::DROWNED, 100, 1, 1),
    se(EntityTypeId::ZOMBIE, 1, 1, 1),
];

static OVERWORLD_MONSTERS_DRIPSTONE: [BiomeSpawnEntry; 8] = [
    se(EntityTypeId::SPIDER, 100, 4, 4),
    se(EntityTypeId::ZOMBIE, 95, 4, 4),
    se(EntityTypeId::DROWNED, 95, 4, 4),
    se(EntityTypeId::SKELETON, 100, 4, 4),
    se(EntityTypeId::CREEPER, 100, 4, 4),
    se(EntityTypeId::SLIME, 100, 4, 4),
    se(EntityTypeId::ENDERMAN, 10, 1, 4),
    se(EntityTypeId::WITCH, 5, 1, 1),
];

static OVERWORLD_CREATURES_STANDARD: [BiomeSpawnEntry; 4] = [
    se(EntityTypeId::SHEEP, 12, 4, 4),
    se(EntityTypeId::PIG, 10, 4, 4),
    se(EntityTypeId::CHICKEN, 10, 4, 4),
    se(EntityTypeId::COW, 8, 4, 4),
];

static OVERWORLD_CREATURES_PLAINS: [BiomeSpawnEntry; 6] = [
    se(EntityTypeId::SHEEP, 12, 4, 4),
    se(EntityTypeId::PIG, 10, 4, 4),
    se(EntityTypeId::CHICKEN, 10, 4, 4),
    se(EntityTypeId::COW, 8, 4, 4),
    se(EntityTypeId::HORSE, 5, 2, 6),
    se(EntityTypeId::DONKEY, 1, 1, 3),
];

static OVERWORLD_CREATURES_FOREST: [BiomeSpawnEntry; 5] = [
    se(EntityTypeId::SHEEP, 12, 4, 4),
    se(EntityTypeId::PIG, 10, 4, 4),
    se(EntityTypeId::CHICKEN, 10, 4, 4),
    se(EntityTypeId::COW, 8, 4, 4),
    se(EntityTypeId::WOLF, 5, 4, 4),
];

static OVERWORLD_CREATURES_TAIGA: [BiomeSpawnEntry; 6] = [
    se(EntityTypeId::SHEEP, 12, 4, 4),
    se(EntityTypeId::PIG, 10, 4, 4),
    se(EntityTypeId::CHICKEN, 10, 4, 4),
    se(EntityTypeId::COW, 8, 4, 4),
    se(EntityTypeId::WOLF, 8, 4, 4),
    se(EntityTypeId::FOX, 8, 2, 4),
];

static OVERWORLD_CREATURES_SAVANNA: [BiomeSpawnEntry; 6] = [
    se(EntityTypeId::SHEEP, 12, 4, 4),
    se(EntityTypeId::PIG, 10, 4, 4),
    se(EntityTypeId::CHICKEN, 10, 4, 4),
    se(EntityTypeId::COW, 8, 4, 4),
    se(EntityTypeId::HORSE, 1, 2, 6),
    se(EntityTypeId::ARMADILLO, 10, 2, 3),
];

static OVERWORLD_CREATURES_JUNGLE: [BiomeSpawnEntry; 6] = [
    se(EntityTypeId::SHEEP, 12, 4, 4),
    se(EntityTypeId::PIG, 10, 4, 4),
    se(EntityTypeId::CHICKEN, 10, 4, 4),
    se(EntityTypeId::COW, 8, 4, 4),
    se(EntityTypeId::PARROT, 40, 1, 2),
    se(EntityTypeId::OCELOT, 2, 1, 3),
];

static OVERWORLD_CREATURES_SNOWY: [BiomeSpawnEntry; 2] = [
    se(EntityTypeId::RABBIT, 10, 2, 3),
    se(EntityTypeId::POLAR_BEAR, 1, 1, 2),
];

static OVERWORLD_CREATURES_DESERT: [BiomeSpawnEntry; 1] = [se(EntityTypeId::RABBIT, 4, 2, 3)];

static OVERWORLD_CREATURES_SWAMP: [BiomeSpawnEntry; 5] = [
    se(EntityTypeId::SHEEP, 12, 4, 4),
    se(EntityTypeId::PIG, 10, 4, 4),
    se(EntityTypeId::CHICKEN, 10, 4, 4),
    se(EntityTypeId::COW, 8, 4, 4),
    se(EntityTypeId::FROG, 10, 2, 5),
];

static OVERWORLD_CREATURES_MUSHROOM: [BiomeSpawnEntry; 1] = [se(EntityTypeId::MOOSHROOM, 8, 4, 8)];

static OVERWORLD_CREATURES_MEADOW: [BiomeSpawnEntry; 3] = [
    se(EntityTypeId::DONKEY, 1, 1, 2),
    se(EntityTypeId::RABBIT, 2, 2, 6),
    se(EntityTypeId::SHEEP, 2, 2, 4),
];

static OVERWORLD_CREATURES_PEAKS: [BiomeSpawnEntry; 1] = [se(EntityTypeId::GOAT, 5, 1, 3)];

static OVERWORLD_WATER_CREATURES_OCEAN: [BiomeSpawnEntry; 2] = [
    se(EntityTypeId::SQUID, 1, 1, 4),
    se(EntityTypeId::DOLPHIN, 1, 1, 2),
];

static OVERWORLD_WATER_CREATURES_RIVER: [BiomeSpawnEntry; 1] = [se(EntityTypeId::SQUID, 2, 1, 4)];

static OVERWORLD_WATER_AMBIENT_OCEAN: [BiomeSpawnEntry; 3] = [
    se(EntityTypeId::COD, 10, 3, 6),
    se(EntityTypeId::PUFFERFISH, 5, 1, 3),
    se(EntityTypeId::TROPICAL_FISH, 15, 4, 8),
];

static OVERWORLD_WATER_AMBIENT_RIVER: [BiomeSpawnEntry; 1] = [se(EntityTypeId::SALMON, 5, 1, 5)];

static OVERWORLD_AXOLOTL_LUSH: [BiomeSpawnEntry; 1] = [se(EntityTypeId::AXOLOTL, 10, 4, 6)];

static OVERWORLD_UNDERGROUND_WATER: [BiomeSpawnEntry; 1] = [se(EntityTypeId::GLOW_SQUID, 10, 4, 6)];

static OVERWORLD_AMBIENT_BAT: [BiomeSpawnEntry; 1] = [se(EntityTypeId::BAT, 10, 8, 8)];

static NETHER_WASTES_MONSTERS: [BiomeSpawnEntry; 5] = [
    se(EntityTypeId::GHAST, 50, 4, 4),
    se(EntityTypeId::ZOMBIFIED_PIGLIN, 100, 4, 4),
    se(EntityTypeId::MAGMA_CUBE, 2, 4, 4),
    se(EntityTypeId::ENDERMAN, 1, 4, 4),
    se(EntityTypeId::PIGLIN, 15, 4, 4),
];

static SOUL_SAND_VALLEY_MONSTERS: [BiomeSpawnEntry; 3] = [
    se(EntityTypeId::SKELETON, 20, 5, 5),
    se(EntityTypeId::GHAST, 50, 4, 4),
    se(EntityTypeId::ENDERMAN, 1, 4, 4),
];

static CRIMSON_FOREST_MONSTERS: [BiomeSpawnEntry; 3] = [
    se(EntityTypeId::ZOMBIFIED_PIGLIN, 1, 2, 4),
    se(EntityTypeId::HOGLIN, 9, 3, 4),
    se(EntityTypeId::PIGLIN, 5, 3, 4),
];

static WARPED_FOREST_MONSTERS: [BiomeSpawnEntry; 1] = [se(EntityTypeId::ENDERMAN, 1, 4, 4)];

static BASALT_DELTAS_MONSTERS: [BiomeSpawnEntry; 2] = [
    se(EntityTypeId::GHAST, 40, 1, 1),
    se(EntityTypeId::MAGMA_CUBE, 100, 2, 5),
];

static NETHER_CREATURES_STRIDER: [BiomeSpawnEntry; 1] = [se(EntityTypeId::STRIDER, 60, 1, 2)];

static END_MONSTERS: [BiomeSpawnEntry; 1] = [se(EntityTypeId::ENDERMAN, 10, 4, 4)];

static SULFUR_CAVES_MONSTERS: [BiomeSpawnEntry; 2] = [
    se(EntityTypeId::SULFUR_CUBE, 80, 2, 4),
    se(EntityTypeId::SKELETON, 40, 2, 4),
];

/// MC 26.3 biome spawn weight tables for all 67 biomes (`BiomeId(0..=66)`).
pub fn biome_spawn_entries(biome: BiomeId, category: EntityCategory) -> &'static [BiomeSpawnEntry] {
    match biome.0 {
        // Deep Dark (54) & The Void (66) & Mushroom Fields (51) block normal monsters.
        54 | 66 => &[],
        51 => match category {
            EntityCategory::Creature => &OVERWORLD_CREATURES_MUSHROOM,
            _ => &[],
        },
        // Nether biomes (56..=60)
        56 => match category {
            EntityCategory::Monster => &NETHER_WASTES_MONSTERS,
            EntityCategory::Creature => &NETHER_CREATURES_STRIDER,
            _ => &[],
        },
        57 => match category {
            EntityCategory::Monster => &SOUL_SAND_VALLEY_MONSTERS,
            EntityCategory::Creature => &NETHER_CREATURES_STRIDER,
            _ => &[],
        },
        58 => match category {
            EntityCategory::Monster => &CRIMSON_FOREST_MONSTERS,
            EntityCategory::Creature => &NETHER_CREATURES_STRIDER,
            _ => &[],
        },
        59 => match category {
            EntityCategory::Monster => &WARPED_FOREST_MONSTERS,
            EntityCategory::Creature => &NETHER_CREATURES_STRIDER,
            _ => &[],
        },
        60 => match category {
            EntityCategory::Monster => &BASALT_DELTAS_MONSTERS,
            EntityCategory::Creature => &NETHER_CREATURES_STRIDER,
            _ => &[],
        },
        // End biomes (61..=65)
        61..=65 => match category {
            EntityCategory::Monster => &END_MONSTERS,
            _ => &[],
        },
        // Pale Garden (12): monsters only, no passive creatures
        12 => match category {
            EntityCategory::Monster => &OVERWORLD_MONSTERS_STANDARD,
            EntityCategory::Ambient => &OVERWORLD_AMBIENT_BAT,
            _ => &[],
        },
        // Overworld biomes (0..=55)
        id => match category {
            EntityCategory::Monster => match id {
                4 | 27..=29 => &OVERWORLD_MONSTERS_DESERT,
                2 | 3 | 17 | 32..=34 | 38 | 40 | 49 | 50 => &OVERWORLD_MONSTERS_SNOWY,
                5 | 6 => &OVERWORLD_MONSTERS_SWAMP,
                37 => &OVERWORLD_MONSTERS_RIVER,
                42..=48 => &OVERWORLD_MONSTERS_OCEAN,
                52 => &OVERWORLD_MONSTERS_DRIPSTONE,
                55 => &SULFUR_CAVES_MONSTERS,
                _ => &OVERWORLD_MONSTERS_STANDARD,
            },
            EntityCategory::Creature => match id {
                0 | 1 => &OVERWORLD_CREATURES_PLAINS,
                4 => &OVERWORLD_CREATURES_DESERT,
                2 | 3 | 32 => &OVERWORLD_CREATURES_SNOWY,
                5 | 6 => &OVERWORLD_CREATURES_SWAMP,
                7..=11 | 13 => &OVERWORLD_CREATURES_FOREST,
                14..=17 => &OVERWORLD_CREATURES_TAIGA,
                18 | 19 | 23 => &OVERWORLD_CREATURES_SAVANNA,
                24..=26 => &OVERWORLD_CREATURES_JUNGLE,
                30 | 31 => &OVERWORLD_CREATURES_MEADOW,
                33..=35 => &OVERWORLD_CREATURES_PEAKS,
                37..=50 => &[],
                _ => &OVERWORLD_CREATURES_STANDARD,
            },
            EntityCategory::WaterCreature => match id {
                37 | 38 => &OVERWORLD_WATER_CREATURES_RIVER,
                42..=50 => &OVERWORLD_WATER_CREATURES_OCEAN,
                _ => &[],
            },
            EntityCategory::WaterAmbient => match id {
                37 | 38 => &OVERWORLD_WATER_AMBIENT_RIVER,
                42..=50 => &OVERWORLD_WATER_AMBIENT_OCEAN,
                _ => &[],
            },
            EntityCategory::Axolotls => match id {
                53 => &OVERWORLD_AXOLOTL_LUSH,
                _ => &[],
            },
            EntityCategory::UndergroundWaterCreature => &OVERWORLD_UNDERGROUND_WATER,
            EntityCategory::Ambient => &OVERWORLD_AMBIENT_BAT,
            EntityCategory::Misc => &[],
        },
    }
}

fn exposed_to_sky(world: &dyn WorldAccess, pos: BlockPos) -> bool {
    world.is_position_loaded(pos)
        && world
            .local_light()
            .map_or_else(|| can_see_sky(world, pos), |l| l.sky_light(pos) == 15)
}

fn sky_dimming(world: &dyn WorldAccess) -> u8 {
    let night = if world.dimension() == DimensionId::Overworld
        && (12_500..23_500).contains(&(world.day_time() % 24_000))
    {
        11
    } else {
        0
    };
    let storm = if world.is_thundering() { 10 } else { 0 };
    world.sky_darkness().max(night).max(storm)
}

#[inline]
pub fn can_see_sky(world: &dyn WorldAccess, pos: BlockPos) -> bool {
    let geom = world.geometry();
    let max_y = geom.min_y + i32::from(geom.height);
    for y in (pos.y + 1)..max_y {
        if world
            .get_block(BlockPos {
                x: pos.x,
                y,
                z: pos.z,
            })
            .is_ok_and(|s| blocks_motion(s) || fluid_at(s).is_some())
        {
            return false;
        }
    }
    true
}

pub fn is_dark_enough_to_spawn(
    world: &dyn WorldAccess,
    light: Option<&dyn LightLookup>,
    pos: BlockPos,
    seed: u64,
) -> bool {
    let dim = world.dimension();
    if let Some(ll) = light {
        let sky_l = ll.sky_light(pos);
        if u64::from(sky_l) > (splitmix64(seed) % 32) {
            return false;
        }
        let block_l = ll.block_light(pos);
        let max_block = match dim {
            DimensionId::Nether => 11,
            DimensionId::Overworld | DimensionId::End => 0,
        };
        if block_l > max_block {
            return false;
        }
        let raw = ll.raw_brightness(pos, sky_dimming(world));
        return match dim {
            DimensionId::Nether => raw <= 11,
            DimensionId::Overworld | DimensionId::End => {
                let threshold = (splitmix64(seed ^ 0x9E37_79B9_7F4A_7C15) % 8) as u8;
                raw <= threshold
            }
        };
    }

    if matches!(dim, DimensionId::Nether | DimensionId::End) {
        return true;
    }
    if !daylight(world) || world.sky_darkness() >= 10 {
        return true;
    }
    !can_see_sky(world, pos)
}

/// Checks placement, block solidity, fluid, and light rules for spawning `type_id` at `pos`.
pub fn can_spawn_at_pos(
    world: &dyn WorldAccess,
    light: Option<&dyn LightLookup>,
    type_id: EntityTypeId,
    pos: BlockPos,
    seed: u64,
) -> bool {
    let Some(meta) = type_id.meta() else {
        return false;
    };
    if !world.is_position_loaded(pos)
        || !meta.summonable
        || !meta.mob
        || meta.category == EntityCategory::Misc
    {
        return false;
    }
    let Ok(cur) = world.get_block(pos) else {
        return false;
    };
    let below_pos = BlockPos {
        x: pos.x,
        y: pos.y - 1,
        z: pos.z,
    };
    let Ok(below) = world.get_block(below_pos) else {
        return false;
    };

    match meta.spawn_location {
        SpawnRestrictionLocation::OnGround => {
            if !blocks_motion(below) || blocks_motion(cur) || fluid_at(cur).is_some() {
                return false;
            }
            if meta.height > 1.0 {
                let above = BlockPos {
                    x: pos.x,
                    y: pos.y + 1,
                    z: pos.z,
                };
                let Ok(state) = world.get_block(above) else {
                    return false;
                };
                if blocks_motion(state) || fluid_at(state).is_some() {
                    return false;
                }
            }
        }
        SpawnRestrictionLocation::InWater => {
            if !fluid_at(cur).is_some_and(|(f, _, _)| f.is_water()) {
                return false;
            }
        }
        SpawnRestrictionLocation::InLava => {
            if !fluid_at(cur).is_some_and(|(f, _, _)| f.is_lava()) {
                return false;
            }
        }
        SpawnRestrictionLocation::Unrestricted => {
            if blocks_motion(cur) {
                return false;
            }
        }
    }

    match meta.category {
        EntityCategory::Monster => {
            if matches!(
                type_id,
                EntityTypeId::HUSK
                    | EntityTypeId::STRAY
                    | EntityTypeId::PARCHED
                    | EntityTypeId::CAMEL_HUSK
            ) && !can_see_sky(world, pos)
            {
                return false;
            }
            is_dark_enough_to_spawn(world, light, pos, seed)
        }
        EntityCategory::Creature => {
            if type_id == EntityTypeId::STRIDER {
                return fluid_at(cur).is_some_and(|(f, _, _)| f.is_lava());
            }
            let bright_ok = if let Some(ll) = light {
                ll.raw_brightness(pos, sky_dimming(world)) > 8
            } else {
                daylight(world) && can_see_sky(world, pos)
            };
            if !bright_ok {
                return false;
            }
            let below_name = state_to_block(below)
                .and_then(blocks::block_meta)
                .map(|m| m.name);
            matches!(
                below_name,
                Some("grass_block" | "mycelium" | "sand" | "snow_block" | "podzol" | "coarse_dirt")
            )
        }
        EntityCategory::Ambient => {
            pos.y <= 63 && light.is_none_or(|ll| ll.raw_brightness(pos, world.sky_darkness()) <= 3)
        }
        EntityCategory::UndergroundWaterCreature => {
            pos.y <= 30 && light.is_none_or(|ll| ll.block_light(pos) == 0)
        }
        EntityCategory::WaterCreature | EntityCategory::WaterAmbient | EntityCategory::Axolotls => {
            true
        }
        EntityCategory::Misc => false,
    }
}

/// Returns `true` if `ent` is exempt from distance-based natural despawning.
#[inline]
pub fn is_mob_persistent(ent: &EntityInstance) -> bool {
    category_is_persistent(ent.meta().category) || exempt_from_spawn_cap(ent)
}

// Ordinary animals stay in the world when a player walks away, but they
// still occupy the creature cap. Only individually protected mobs and
// special types should be omitted when counting the population.
fn exempt_from_spawn_cap(ent: &EntityInstance) -> bool {
    if let EntityKindState::Mount(m) = &ent.kind
        && (m.owner_uuid.is_some() || m.saddled || m.has_chest)
    {
        return true;
    }
    if ent.custom_name.is_some() || ent.riding_entity_id.is_some() || !ent.passenger_ids.is_empty()
    {
        return true;
    }
    if matches!(
        ent.type_id,
        EntityTypeId::VILLAGER
            | EntityTypeId::IRON_GOLEM
            | EntityTypeId::SNOW_GOLEM
            | EntityTypeId::ENDER_DRAGON
            | EntityTypeId::WITHER
            | EntityTypeId::WARDEN
            | EntityTypeId::ELDER_GUARDIAN
            | EntityTypeId::SHULKER
            | EntityTypeId::ALLAY
            | EntityTypeId::PIGLIN_BRUTE
            | EntityTypeId::WANDERING_TRADER
    ) {
        return true;
    }
    if let EntityKindState::Mob(ref brain) = ent.kind
        && (brain.persistent || brain.tamed_owner.is_some() || brain.player_created)
    {
        return true;
    }
    false
}

/// MC 26.3 `Mob.checkDespawn` across all mobs in `shard` for a single tick.
/// Returns entity IDs of despawned mobs.
pub fn check_mob_despawns(shard: &mut EntityShardManager, world_tick: u64) -> Vec<i32> {
    let players: Vec<(DimensionId, [f64; 3])> = shard
        .entities()
        .iter()
        .filter(|e| !e.removed && e.type_id == EntityTypeId::PLAYER && e.is_alive())
        .map(|e| (e.dimension, e.pos))
        .collect();
    if players.is_empty() {
        return Vec::new();
    }

    let mut despawned = Vec::new();
    let len = shard.entities().len();
    for idx in 0..len {
        let (eid, dim, pos, cat, persistent) = {
            let ent = &shard.entities()[idx];
            if ent.removed || !matches!(ent.kind, EntityKindState::Mob(_)) {
                continue;
            }
            (
                ent.id,
                ent.dimension,
                ent.pos,
                ent.meta().category,
                is_mob_persistent(ent),
            )
        };
        if persistent {
            continue;
        }
        let nearest_d2 = players
            .iter()
            .filter(|(pdim, _)| *pdim == dim)
            .map(|(_, ppos)| dist_sq_3d(pos, *ppos))
            .min_by(|a, b| a.total_cmp(b));
        let Some(d2) = nearest_d2 else {
            continue;
        };
        let instant_dist = category_despawn_distance(cat);
        if d2 > instant_dist * instant_dist {
            shard.entities_mut()[idx].removed = true;
            despawned.push(eid);
            continue;
        }
        let extra = shard.mob_extra.entry(eid).or_default();
        if d2 <= SPAWN_NO_DESPAWN_DIST_SQ {
            extra.no_action_ticks = 0;
        } else {
            extra.no_action_ticks = extra.no_action_ticks.saturating_add(1);
            if extra.no_action_ticks > 600
                && splitmix64(world_tick ^ (eid as u64).wrapping_mul(0x9E37_79B9))
                    .is_multiple_of(800)
            {
                shard.entities_mut()[idx].removed = true;
                despawned.push(eid);
            }
        }
    }
    // Leave actual deaths for the physics purge and its one-tick reports.
    for &id in &despawned {
        let _ = shard.remove_entity(id);
    }
    despawned
}

mod spawning;
pub use spawning::{LocalMobCapCalculator, PotentialCalculator};

/// Automatic spawns must leave room for immediate drops, orbs, breeding
/// and other gameplay. These are admission limits, never eviction targets.
/// Explicit spawns and checkpoint restores still use the full shard.
pub const NATURAL_SPAWN_LIMIT: usize = MAX_NON_PLAYER_ENTITIES_PER_SHARD - 64;
/// Persistent herds must not crowd all temporary mobs out of a dimension.
pub const NATURAL_CREATURE_LIMIT: usize = MAX_NON_PLAYER_ENTITIES_PER_SHARD / 2;

pub struct NaturalSpawner;

/// Scope of this dimension's natural spawning pass. The global entity
/// storage limit is independent and includes dormant saved animals.
#[derive(Clone, Copy)]
pub struct NaturalSpawnRules {
    pub spawnable_chunks: usize,
    pub allow_monsters: bool,
}

impl NaturalSpawner {
    /// Counts the same loaded, nearby population as a real spawn pass.
    /// A shared animal spends one global slot and a slot near each player.
    pub fn category_counts(shard: &EntityShardManager, world: &dyn WorldAccess) -> [usize; 8] {
        let players = Self::player_positions(shard, world.dimension());
        Self::active_population(shard, world, None, &players).0
    }

    fn player_positions(shard: &EntityShardManager, dim: DimensionId) -> Vec<[f64; 3]> {
        shard
            .entities()
            .iter()
            .filter(|e| e.is_alive() && e.type_id == EntityTypeId::PLAYER && e.dimension == dim)
            .map(|e| e.pos)
            .collect()
    }

    fn active_population(
        shard: &EntityShardManager,
        world: &dyn WorldAccess,
        biomes: Option<&dyn BiomeLookup>,
        players: &[[f64; 3]],
    ) -> ([usize; 8], LocalMobCapCalculator, PotentialCalculator) {
        let dim = world.dimension();
        let mut counts = [0; 8];
        let mut local = LocalMobCapCalculator::new(players);
        let mut potential = PotentialCalculator::default();
        for e in shard.entities().iter().filter(|e| {
            !e.removed && e.dimension == dim && e.meta().mob && !exempt_from_spawn_cap(e)
        }) {
            let cat = e.meta().category;
            let [x, y, z] = e.pos.map(|c| c.floor() as i32);
            if !world.is_mob_ticking(BlockPos { x, y, z }) || !local.track_nearby(e.pos, cat) {
                continue;
            }
            counts[category_index(cat)] += 1;
            if matches!(
                e.type_id,
                EntityTypeId::SKELETON
                    | EntityTypeId::GHAST
                    | EntityTypeId::ENDERMAN
                    | EntityTypeId::STRIDER
            ) && let Some((charge, _)) = biomes
                .and_then(|b| b.biome_at(BlockPos { x, y, z }))
                .and_then(|b| PotentialCalculator::cost(b, e.type_id))
            {
                potential.add(e.pos, charge);
            }
        }
        (counts, local, potential)
    }

    /// Checks whether `category` is below its scaled MC 26.3 global cap (`cap * chunks / 289`).
    #[inline]
    pub fn can_spawn_for_category(
        counts: &[usize; 8],
        category: EntityCategory,
        spawnable_chunk_count: usize,
    ) -> bool {
        let Some(max) = category_mob_cap(category) else {
            return false;
        };
        let scaled_cap = max.saturating_mul(spawnable_chunk_count) / NATURAL_SPAWN_MAGIC_NUMBER;
        counts[category_index(category)] < scaled_cap
    }

    fn pick_weighted_entry(entries: &[BiomeSpawnEntry], seed: u64) -> Option<BiomeSpawnEntry> {
        let total_weight: u64 = entries.iter().map(|e| u64::from(e.weight)).sum();
        if total_weight == 0 {
            return None;
        }
        let mut roll = splitmix64(seed) % total_weight;
        for &entry in entries {
            let w = u64::from(entry.weight);
            if roll < w {
                return Some(entry);
            }
            roll -= w;
        }
        None
    }

    /// Attempts natural mob spawning across explicit `candidate_positions`, obeying MC 26.3
    /// category caps, 24–128 block player distances, world spawn exclusion, biome weights,
    /// and light/block placement rules. Returns newly spawned entity IDs.
    pub fn spawn_for_positions(
        shard: &mut EntityShardManager,
        world: &dyn WorldAccess,
        biomes: Option<&dyn BiomeLookup>,
        light: Option<&dyn LightLookup>,
        candidate_positions: &[BlockPos],
        spawnable_chunk_count: usize,
        seed: u64,
    ) -> Vec<i32> {
        Self::spawn_for_positions_with_rules(
            shard,
            world,
            biomes,
            light,
            candidate_positions,
            NaturalSpawnRules {
                spawnable_chunks: spawnable_chunk_count,
                allow_monsters: true,
            },
            seed,
        )
    }

    pub fn spawn_for_positions_with_rules(
        shard: &mut EntityShardManager,
        world: &dyn WorldAccess,
        biomes: Option<&dyn BiomeLookup>,
        light: Option<&dyn LightLookup>,
        candidate_positions: &[BlockPos],
        rules: NaturalSpawnRules,
        seed: u64,
    ) -> Vec<i32> {
        let spawnable_chunk_count = rules.spawnable_chunks;
        let dim = world.dimension();
        let players = Self::player_positions(shard, dim);
        if players.is_empty()
            || candidate_positions.is_empty()
            || shard.non_player_count() >= NATURAL_SPAWN_LIMIT
        {
            return Vec::new();
        }
        let spawnable_chunk_count =
            spawnable_chunk_count.min(players.len().saturating_mul(NATURAL_SPAWN_MAGIC_NUMBER));
        // Local caps deliberately omit dormant and individually protected
        // animals. Count them here, but only on a creature spawning tick.
        let mut creature_slots = if world.world_tick().is_multiple_of(CREATURE_SPAWN_INTERVAL) {
            let stored = shard
                .entities()
                .iter()
                .filter(|e| {
                    !e.removed
                        && e.dimension == dim
                        && e.meta().category == EntityCategory::Creature
                })
                .count();
            NATURAL_CREATURE_LIMIT.saturating_sub(stored)
        } else {
            0
        };
        let spawn_origin = world.spawn_pos();
        let spawn_center = [
            f64::from(spawn_origin.x) + 0.5,
            f64::from(spawn_origin.y),
            f64::from(spawn_origin.z) + 0.5,
        ];
        let default_biome = match dim {
            DimensionId::Overworld => BiomeId(0),
            DimensionId::Nether => BiomeId(56),
            DimensionId::End => BiomeId(61),
        };

        const CATEGORIES: [EntityCategory; 7] = [
            EntityCategory::Monster,
            EntityCategory::Creature,
            EntityCategory::Ambient,
            EntityCategory::Axolotls,
            EntityCategory::UndergroundWaterCreature,
            EntityCategory::WaterCreature,
            EntityCategory::WaterAmbient,
        ];

        let (mut counts, mut local, mut potential) =
            Self::active_population(shard, world, biomes, &players);
        let mut spawned = Vec::new();

        for (c_idx, &anchor) in candidate_positions.iter().take(289).enumerate() {
            let anchor_center = [
                f64::from(anchor.x) + 0.5,
                f64::from(anchor.y),
                f64::from(anchor.z) + 0.5,
            ];
            let Some(nearest_d2) = players
                .iter()
                .map(|p| dist_sq_3d(anchor_center, *p))
                .min_by(|a, b| a.total_cmp(b))
            else {
                continue;
            };
            if nearest_d2 <= SPAWN_MIN_PLAYER_DIST_SQ {
                continue;
            }
            if dist_sq_3d(anchor_center, spawn_center) <= SPAWN_MIN_PLAYER_DIST_SQ {
                continue;
            }

            let biome = biomes
                .and_then(|b| b.biome_at(anchor))
                .unwrap_or(default_biome);

            for (cat_ord, &cat) in CATEGORIES.iter().enumerate() {
                if (cat == EntityCategory::Monster && !rules.allow_monsters)
                    || (cat == EntityCategory::Creature && creature_slots == 0)
                {
                    continue;
                }
                if !Self::can_spawn_for_category(&counts, cat, spawnable_chunk_count) {
                    continue;
                }
                let despawn_dist = category_despawn_distance(cat);
                let entries = biome_spawn_entries(biome, cat);
                if entries.is_empty() {
                    continue;
                }
                let mut group_total = 0;
                'packs: for group in 0..3_u64 {
                    let step_seed = splitmix64(
                        seed ^ group.wrapping_mul(0xa076_1d64_78bd_642f)
                            ^ (c_idx as u64).wrapping_mul(0x9E37_79B9)
                            ^ (cat_ord as u64),
                    );
                    let Some(picked) = Self::pick_weighted_entry(entries, step_seed) else {
                        continue;
                    };
                    let Some(meta) = picked.entity.meta() else {
                        continue;
                    };
                    if meta.category != cat || group_total >= meta.limit_per_chunk {
                        continue;
                    }
                    if !meta.spawnable_far_from_player && nearest_d2 > despawn_dist * despawn_dist {
                        continue;
                    }
                    let pack_span =
                        u64::from(picked.max_count.saturating_sub(picked.min_count)) + 1;
                    let pack_size =
                        picked.min_count + (splitmix64(step_seed ^ 0xA5A5_5A5A) % pack_span) as u8;

                    let mut pos = anchor;
                    for p_idx in 0..pack_size {
                        let p_seed =
                            splitmix64(step_seed ^ u64::from(p_idx).wrapping_mul(0x517C_C1B7));
                        pos.x = pos
                            .x
                            .saturating_add((p_seed % 6) as i32 - ((p_seed >> 8) % 6) as i32);
                        pos.z = pos.z.saturating_add(
                            ((p_seed >> 16) % 6) as i32 - ((p_seed >> 24) % 6) as i32,
                        );
                        let p_center = [
                            f64::from(pos.x) + 0.5,
                            f64::from(pos.y),
                            f64::from(pos.z) + 0.5,
                        ];
                        // Most pack offsets miss the terrain or light requirement.
                        // Reject those before scanning players and live hitboxes.
                        // The seed and the order of accepted spawns stay unchanged.
                        if !world.is_spawnable_chunk(pos)
                            || dist_sq_3d(p_center, spawn_center) <= SPAWN_MIN_PLAYER_DIST_SQ
                            || !can_spawn_at_pos(world, light, picked.entity, pos, p_seed)
                        {
                            continue;
                        }
                        let p_d2 = players
                            .iter()
                            .map(|p| dist_sq_3d(p_center, *p))
                            .min_by(|a, b| a.total_cmp(b))
                            .unwrap_or(0.0);
                        if p_d2 <= SPAWN_MIN_PLAYER_DIST_SQ
                            || (!meta.spawnable_far_from_player
                                && p_d2 > despawn_dist * despawn_dist)
                        {
                            continue;
                        }
                        let actual = biomes.and_then(|b| b.biome_at(pos)).unwrap_or(biome);
                        if picked.entity == EntityTypeId::DROWNED {
                            // Rivers and dripstone caves permit shallower water.
                            let shallow = matches!(actual.0, 37 | 52);
                            if (!shallow && pos.y >= 58)
                                || !splitmix64(p_seed).is_multiple_of(if shallow { 15 } else { 40 })
                                || !in_water(world, [p_center[0], p_center[1] + 1.0, p_center[2]])
                            {
                                continue;
                            }
                        }
                        let (charge, budget) =
                            PotentialCalculator::cost(actual, picked.entity).unwrap_or((0.0, 0.0));
                        let bounds = entities::EntityAabb::from_pos_size(
                            p_center,
                            f64::from(meta.width),
                            f64::from(meta.height),
                        );
                        if !local.permits(p_center, cat)
                            || !biome_spawn_entries(actual, cat)
                                .iter()
                                .any(|entry| entry.entity == picked.entity)
                            || potential.energy(p_center, charge) > budget
                            || shard.entities().iter().any(|e| {
                                !e.removed && e.dimension == dim && bounds.intersects(&e.aabb())
                            })
                        {
                            continue;
                        }
                        let Ok(eid) = shard.spawn_entity(picked.entity, dim, p_center) else {
                            break;
                        };
                        spawned.push(eid);
                        group_total += 1;
                        // Packs may cross either boundary on their first member.
                        if shard.non_player_count() >= NATURAL_SPAWN_LIMIT {
                            return spawned;
                        }
                        if cat == EntityCategory::Creature {
                            creature_slots -= 1;
                        }
                        counts[category_index(cat)] += 1;
                        local.add(p_center, cat);
                        potential.add(p_center, charge);
                        if group_total >= meta.limit_per_chunk
                            || (cat == EntityCategory::Creature && creature_slots == 0)
                            || !Self::can_spawn_for_category(&counts, cat, spawnable_chunk_count)
                        {
                            break 'packs;
                        }
                    }
                }
            }
        }

        spawned
    }

    /// Generates deterministic candidate positions in the 24..128 block annulus around active
    /// players in `world.dimension()` and delegates to `spawn_for_positions`.
    pub fn spawn_around_players(
        shard: &mut EntityShardManager,
        world: &dyn WorldAccess,
        biomes: Option<&dyn BiomeLookup>,
        light: Option<&dyn LightLookup>,
        spawnable_chunk_count: usize,
        seed: u64,
    ) -> Vec<i32> {
        Self::spawn_around_players_with_rules(
            shard,
            world,
            biomes,
            light,
            NaturalSpawnRules {
                spawnable_chunks: spawnable_chunk_count,
                allow_monsters: true,
            },
            seed,
        )
    }

    pub fn spawn_around_players_with_rules(
        shard: &mut EntityShardManager,
        world: &dyn WorldAccess,
        biomes: Option<&dyn BiomeLookup>,
        light: Option<&dyn LightLookup>,
        rules: NaturalSpawnRules,
        seed: u64,
    ) -> Vec<i32> {
        let dim = world.dimension();
        // Skip candidate terrain scans entirely when no pack can start.
        if shard.non_player_count() >= NATURAL_SPAWN_LIMIT {
            return Vec::new();
        }
        let player_positions = Self::player_positions(shard, dim);
        if player_positions.is_empty() {
            return Vec::new();
        }
        let geom = world.geometry();
        // Sample one height instead of searching every column for ground
        // near the player, which concentrated entire caps on the surface.
        // At most 288 probes and two block reads per probe across all viewers.
        let viewers = player_positions.len().min(36);
        let probes = (288 / viewers).min(32);
        let height = (geom.max_y() - geom.min_y - 2).max(1) as u64;
        let mut candidates = Vec::with_capacity(viewers * probes);
        // Rotate the bounded window so every active player gets spawn attempts.
        let offset = world.world_tick() as usize % player_positions.len();
        for (pi, ppos) in player_positions
            .iter()
            .cycle()
            .skip(offset)
            .take(viewers)
            .enumerate()
        {
            for attempt in 0..probes as u64 {
                let s = splitmix64(
                    seed ^ (pi as u64).wrapping_mul(0xD1B5_4A32)
                        ^ attempt.wrapping_mul(0x94D0_49BB),
                );
                let dist = 26.0 + ((s & 0x7F) as f64) * (96.0 / 127.0);
                let angle = (((s >> 8) & 0xFF) as f64) * (core::f64::consts::TAU / 256.0);
                let wx = (ppos[0] + dist * angle.cos()).floor() as i32;
                let wz = (ppos[2] + dist * angle.sin()).floor() as i32;
                let y = geom.min_y + 1 + ((s >> 16) % height) as i32;
                let pos = BlockPos { x: wx, y, z: wz };
                if !world.is_spawnable_chunk(pos) {
                    continue;
                }
                let below = BlockPos { y: y - 1, ..pos };
                if let Ok(st) = world.get_block(pos)
                    && !blocks_motion(st)
                    && (fluid_at(st).is_some() || world.get_block(below).is_ok_and(blocks_motion))
                {
                    candidates.push(pos);
                }
            }
        }
        Self::spawn_for_positions_with_rules(shard, world, biomes, light, &candidates, rules, seed)
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::villager_trades::{TRADE_SETS, VILLAGER_TRADE_COUNT};
    use ironleaf_model::{BlockEntityRecord, WorldError};
    use std::collections::HashMap;

    struct TestWorld {
        blocks: HashMap<BlockPos, VanillaBlockState>,
        world_tick: u64,
        day_time: u64,
        unloaded_from_x: Option<i32>,
    }

    impl TestWorld {
        fn flat() -> Self {
            Self {
                blocks: HashMap::new(),
                world_tick: 0,
                day_time: 14_000, // night default so hostiles don't burn unexpectedly
                unloaded_from_x: None,
            }
        }
    }

    #[derive(Default)]
    struct MockEntityOps {
        explosions: Vec<([f64; 3], f32, bool, bool)>,
        spawned_items: Vec<(VanillaItemId, u8)>,
    }

    impl WorldAccess for TestWorld {
        fn dimension(&self) -> DimensionId {
            DimensionId::Overworld
        }

        fn is_position_loaded(&self, pos: BlockPos) -> bool {
            self.geometry().contains_y(pos.y) && self.unloaded_from_x.is_none_or(|x| pos.x < x)
        }

        fn get_block(&self, pos: BlockPos) -> Result<VanillaBlockState, WorldError> {
            if let Some(&s) = self.blocks.get(&pos) {
                return Ok(s);
            }
            if pos.y <= 63 {
                Ok(VanillaBlockState(1))
            } else {
                Ok(VanillaBlockState::AIR)
            }
        }

        fn set_block(
            &mut self,
            pos: BlockPos,
            state: VanillaBlockState,
        ) -> Result<VanillaBlockState, WorldError> {
            let prev = self.get_block(pos)?;
            self.blocks.insert(pos, state);
            Ok(prev)
        }

        fn get_block_entity(&self, _pos: BlockPos) -> Option<&BlockEntityRecord> {
            None
        }

        fn set_block_entity(&mut self, _record: BlockEntityRecord) -> Result<(), WorldError> {
            Ok(())
        }

        fn remove_block_entity(&mut self, _pos: BlockPos) -> Option<BlockEntityRecord> {
            None
        }

        fn world_tick(&self) -> u64 {
            self.world_tick
        }

        fn day_time(&self) -> u64 {
            self.day_time
        }
    }

    impl EntityWorldAccess for MockEntityOps {
        fn spawn_item(
            &mut self,
            _pos: [f64; 3],
            item: VanillaItemId,
            count: u8,
        ) -> Result<u64, WorldError> {
            self.spawned_items.push((item, count));
            Ok(self.spawned_items.len() as u64)
        }

        fn spawn_xp_orb(&mut self, _pos: [f64; 3], _amount: u32) -> Result<u64, WorldError> {
            Ok(1)
        }

        fn spawn_falling_block(
            &mut self,
            _pos: BlockPos,
            _state: VanillaBlockState,
        ) -> Result<u64, WorldError> {
            Ok(1)
        }

        fn trigger_explosion(
            &mut self,
            pos: [f64; 3],
            power: f32,
            fire: bool,
            break_blocks: bool,
        ) -> Result<(), WorldError> {
            self.explosions.push((pos, power, fire, break_blocks));
            Ok(())
        }

        fn emit_block_event(&mut self, _pos: BlockPos, _event_id: u8, _param: u8) {}
        fn emit_sound(&mut self, _pos: [f64; 3], _sound_id: u16, _volume: f32, _pitch: f32) {}
        fn emit_level_event(&mut self, _pos: BlockPos, _event_id: u32, _data: i32) {}
    }

    #[test]
    fn astar_pathfinder_navigates_around_wall_within_200_nodes() -> Result<(), String> {
        let mut world = TestWorld::flat();
        // Build a 2-high stone wall along x=3 from z=-2..=2.
        for z in -2..=2 {
            for y in 64..=65 {
                world
                    .set_block(BlockPos { x: 3, y, z }, VanillaBlockState(1))
                    .map_err(|e| format!("{e:?}"))?;
            }
        }
        let start = BlockPos { x: 0, y: 64, z: 0 };
        let target = BlockPos { x: 6, y: 64, z: 0 };
        let path = PathFinder::find_path(
            &world,
            start,
            target,
            0.6,
            1.95,
            NodeEvaluatorKind::Walk,
            MAX_PATHFIND_NODES_PER_MOB_PER_TICK,
        )
        .ok_or("expected path around wall")?;

        if !path.reached_target {
            return Err("path did not reach target".to_string());
        }
        if path.nodes_expanded > MAX_PATHFIND_NODES_PER_MOB_PER_TICK {
            return Err(format!("exceeded 200 node cap: {}", path.nodes_expanded));
        }
        if path
            .nodes
            .iter()
            .any(|p| p.x == 3 && (-2..=2).contains(&p.z))
        {
            return Err("path clipped through wall".to_string());
        }
        Ok(())
    }

    #[test]
    fn villager_391_trades_generation_leveling_and_restock() -> Result<(), String> {
        if VILLAGER_TRADES.len() != VILLAGER_TRADE_COUNT || VILLAGER_TRADE_COUNT != 391 {
            return Err(format!(
                "expected 391 trades, got {}",
                VILLAGER_TRADES.len()
            ));
        }
        if TRADE_SETS.len() != 68 {
            return Err(format!("expected 68 trade sets, got {}", TRADE_SETS.len()));
        }

        let mut shard = EntityShardManager::new();
        let vid = shard
            .spawn_entity(
                EntityTypeId::VILLAGER,
                DimensionId::Overworld,
                [0.5, 64.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        let lectern = blocks::default_state_by_name("lectern").ok_or("missing lectern")?;
        let villager = shard.get_mut(vid).ok_or("missing villager")?;
        let prof = claim_workstation(villager, BlockPos { x: 1, y: 64, z: 0 }, lectern, 42)
            .ok_or("failed to claim lectern")?;
        if prof != VillagerProfession::Librarian {
            return Err(format!("expected Librarian, got {prof:?}"));
        }

        let player_uuid = [11_u8; 16];
        // Exhaust initial offers and verify XP leveling & restock.
        let mut total_trades = 0_i32;
        for offer_idx in 0..2 {
            for _ in 0..16 {
                let v = shard.get_mut(vid).ok_or("missing villager")?;
                match execute_villager_trade(v, offer_idx, player_uuid, 99) {
                    Ok(_) => total_trades += 1,
                    Err(TradeError::OutOfStock) => break,
                    Err(e) => return Err(format!("unexpected trade error: {e:?}")),
                }
            }
        }
        if total_trades == 0 {
            return Err("expected at least 1 successful trade".to_string());
        }
        let v = shard.get_mut(vid).ok_or("missing villager")?;
        let EntityKindState::Mob(ref mut brain) = v.kind else {
            return Err("expected mob brain".to_string());
        };
        let vs = brain.villager.as_mut().ok_or("expected villager state")?;
        if vs.level < 2 {
            return Err(format!(
                "expected level >= 2 after trades, got {}",
                vs.level
            ));
        }
        if !restock_villager(vs, 1) {
            return Err("expected first restock on day 1 to succeed".to_string());
        }
        if vs.offers[0].is_out_of_stock() {
            return Err("offer 0 should be restocked".to_string());
        }
        // Wandering trader check.
        let wt_offers = generate_wandering_trader_offers(12345);
        if wt_offers.len() < 6 {
            return Err(format!(
                "expected >= 6 wandering trader offers, got {}",
                wt_offers.len()
            ));
        }
        Ok(())
    }

    #[test]
    fn herd_senses_the_nearest_player_without_selecting_an_attack() -> Result<(), String> {
        let mut world = TestWorld::flat();
        let mut shard = EntityShardManager::new();
        let dim = DimensionId::Overworld;
        shard.spawn_player([1; 16], dim, [7.5, 64.0, 0.5]);
        let mut herd = Vec::new();
        for ty in [EntityTypeId::COW, EntityTypeId::PIG, EntityTypeId::CHICKEN] {
            let pos = [0.5, 64.0, 0.5 + herd.len() as f64];
            let id = shard
                .spawn_entity(ty, dim, pos)
                .map_err(|e| format!("{e:?}"))?;
            herd.push(id);
        }
        let near = shard.spawn_player([2; 16], dim, [2.5, 64.0, 0.5]);
        tick_shard_entities(&mut shard, &mut world, &mut MockEntityOps::default());
        for id in herd {
            let mind = &shard.mob_extra.get(&id).ok_or("brain")?.brain;
            assert_eq!(mind.recall(MemoryModuleType::NearestPlayer, 0), Some(near));
            assert_eq!(mind.recall(MemoryModuleType::AttackTarget, 0), None);
        }
        Ok(())
    }

    #[test]
    fn iron_golem_targets_hostile_and_flings_target() -> Result<(), String> {
        let mut world = TestWorld::flat();
        let mut ops = MockEntityOps::default();
        let mut shard = EntityShardManager::new();
        let gid = shard
            .spawn_entity(
                EntityTypeId::IRON_GOLEM,
                DimensionId::Overworld,
                [0.5, 64.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        let zid = shard
            .spawn_entity(
                EntityTypeId::ZOMBIE,
                DimensionId::Overworld,
                [2.0, 64.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;

        let mut hit = false;
        for t in 0..10_u64 {
            world.world_tick = t;
            let reports = tick_shard_entities(&mut shard, &mut world, &mut ops);
            if reports
                .iter()
                .any(|r| r.entity_id == gid && r.attacked_target_id == Some(zid))
            {
                hit = true;
                break;
            }
        }
        if !hit {
            return Err("expected iron golem to attack zombie".to_string());
        }
        let zombie = shard.get(zid).ok_or("missing zombie")?;
        if zombie.health >= 20.0 || zombie.vel[1] <= 0.3 {
            return Err(format!(
                "expected zombie damaged & flung, hp={}, vy={}",
                zombie.health, zombie.vel[1]
            ));
        }
        Ok(())
    }

    #[test]
    fn mob_blast_respects_distance_and_solid_cover() {
        let mut world = TestWorld::flat();
        let center = [0.5, 64.0, 0.5];
        let target = [2.9, 64.0, 0.5];
        let exposed = mob_blast_damage(&world, center, 3.0, target);
        assert!(exposed > 0.0);
        assert_eq!(mob_blast_damage(&world, center, 3.0, [6.5, 64.0, 0.5]), 0.0);
        for y in 64..=66 {
            world
                .blocks
                .insert(BlockPos { x: 2, y, z: 0 }, VanillaBlockState(1));
        }
        assert_eq!(mob_blast_damage(&world, center, 3.0, target), 0.0);
        world.blocks.remove(&BlockPos { x: 2, y: 65, z: 0 });
        let partial = mob_blast_damage(&world, center, 3.0, target);
        assert!(partial > 0.0 && partial < exposed, "{partial} vs {exposed}");
    }

    #[test]
    fn creeper_swells_cancels_out_of_range_and_explodes() -> Result<(), String> {
        let mut world = TestWorld::flat();
        let mut ops = MockEntityOps::default();
        let mut shard = EntityShardManager::new();
        let cid = shard
            .spawn_entity(
                EntityTypeId::CREEPER,
                DimensionId::Overworld,
                [0.5, 64.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        let pid = shard.spawn_player([22; 16], DimensionId::Overworld, [2.0, 64.0, 0.5]);

        // Swell for 10 ticks.
        for t in 0..10_u64 {
            world.world_tick = t;
            let _ = tick_shard_entities(&mut shard, &mut world, &mut ops);
        }
        let swell_after_10 = match &shard.get(cid).ok_or("missing creeper")?.kind {
            EntityKindState::Mob(b) => b.creeper_swell,
            _ => return Err("not a mob".to_string()),
        };
        if swell_after_10 <= 0 {
            return Err("expected creeper swell to increase".to_string());
        }

        // Move player out of 7-block range -> swell cancels down.
        shard.get_mut(pid).ok_or("missing player")?.pos = [12.0, 64.0, 0.5];
        for t in 10..25_u64 {
            world.world_tick = t;
            let _ = tick_shard_entities(&mut shard, &mut world, &mut ops);
        }
        let swell_canceled = match &shard.get(cid).ok_or("missing creeper")?.kind {
            EntityKindState::Mob(b) => b.creeper_swell,
            _ => return Err("not a mob".to_string()),
        };
        if swell_canceled != 0 {
            return Err(format!(
                "expected swell canceled to 0, got {swell_canceled}"
            ));
        }

        // Move player back within 3 blocks -> explodes at 30 ticks.
        shard.get_mut(pid).ok_or("missing player")?.pos = [1.5, 64.0, 0.5];
        for t in 25..65_u64 {
            world.world_tick = t;
            let _ = tick_shard_entities(&mut shard, &mut world, &mut ops);
            if !ops.explosions.is_empty() {
                break;
            }
        }
        if ops.explosions.is_empty() {
            return Err("expected creeper explosion".to_string());
        }
        Ok(())
    }

    #[test]
    fn idle_walkers_avoid_a_deep_drop_but_can_descend_a_slope() -> Result<(), String> {
        let mut world = TestWorld::flat();
        let mut shard = EntityShardManager::new();
        let pos = [0.5, 64.0, 0.5];
        let id = shard
            .spawn_entity(EntityTypeId::HORSE, DimensionId::Overworld, pos)
            .map_err(|e| format!("{e:?}"))?;
        let horse = shard.get_mut(id).ok_or("horse")?;
        horse.on_ground = true;
        for depth in [1, 2, 3, 20] {
            world.blocks.clear();
            for y in (64 - depth)..64 {
                world
                    .blocks
                    .insert(BlockPos { x: 1, y, z: 0 }, VanillaBlockState::AIR);
            }
            let EntityKindState::Mount(m) = &mut horse.kind else {
                return Err("not a horse".into());
            };
            m.wander_dir = [1.0, 0.0];
            m.wander_timer = 20;
            horse.vel = [0.0; 3];
            idle_wander(horse, &world, 0.2, false);
            assert_eq!(horse.vel[0] > 0.0, depth <= 2);
        }
        Ok(())
    }

    #[test]
    fn dry_walkers_rest_and_chase_at_sustained_ground_speeds() -> Result<(), String> {
        let mut world = TestWorld::flat();
        let mut ops = MockEntityOps::default();
        let dim = DimensionId::Overworld;
        for (ty, chase, min_bps, max_bps) in [
            (EntityTypeId::COW, false, 1.1, 1.4),
            (EntityTypeId::HORSE, false, 1.2, 1.6),
            (EntityTypeId::VILLAGER, false, 1.6, 2.0),
            (EntityTypeId::ZOMBIE, true, 2.1, 2.5),
            (EntityTypeId::SPIDER, true, 2.7, 3.2),
            (EntityTypeId::CREEPER, true, 2.3, 2.7),
        ] {
            let mut shard = EntityShardManager::new();
            let mut last = [0.5, 64.0, 0.5];
            let id = shard
                .spawn_entity(ty, dim, last)
                .map_err(|e| format!("{e:?}"))?;
            let target = chase.then(|| shard.spawn_player([1; 16], dim, [9.5, 64.0, 0.5]));
            let mut resting = 0;
            let mut top = 0.0_f64;
            for tick in 1..=300 {
                world.world_tick = tick;
                if let Some(target) = target {
                    shard.get_mut(target).ok_or("target")?.pos[0] = last[0] + 9.0;
                }
                tick_shard_entities(&mut shard, &mut world, &mut ops);
                let next = shard.get(id).ok_or("walker")?.pos;
                let speed = 20.0 * (next[0] - last[0]).hypot(next[2] - last[2]);
                top = top.max(speed);
                resting += usize::from(speed < 0.2);
                last = next;
            }
            assert!((min_bps..=max_bps).contains(&top), "{ty:?} speed {top}");
            if chase {
                assert!(resting < 10, "{ty:?} stalled for {resting} ticks");
            } else {
                assert!(
                    (40..260).contains(&resting),
                    "{ty:?} rested {resting} ticks"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn free_horse_walks_but_rider_controls_the_mount() -> Result<(), String> {
        let mut world = TestWorld::flat();
        let mut ops = MockEntityOps::default();
        let mut shard = EntityShardManager::new();
        let dim = DimensionId::Overworld;
        let start = [0.5, 64.0, 0.5];
        let id = shard
            .spawn_entity(EntityTypeId::HORSE, dim, start)
            .map_err(|e| format!("{e:?}"))?;
        let mut traveled = 0.0_f64;
        for tick in 1..=120 {
            world.world_tick = tick;
            tick_shard_entities(&mut shard, &mut world, &mut ops);
            let h = shard.get(id).ok_or("lost horse")?;
            traveled = traveled.max(dist_sq_3d(start, h.pos));
            assert_eq!(h.age_ticks, tick as u32);
        }
        assert!(traveled > 1.0);
        let horse = shard.get_mut(id).ok_or("missing horse")?;
        let pos = horse.pos;
        horse.vel = [0.0; 3];
        let EntityKindState::Mount(m) = &mut horse.kind else {
            return Err("not mount".into());
        };
        m.tamed = true;
        m.saddled = true;
        m.wander_timer = 50;
        m.wander_dir = [1.0, 0.0];
        let rider = shard.spawn_player([2; 16], dim, pos);
        shard
            .mount_entity(rider, id)
            .map_err(|e| format!("{e:?}"))?;
        world.world_tick += 1;
        tick_shard_entities(&mut shard, &mut world, &mut ops);
        let horse = shard.get_mut(id).ok_or("horse")?;
        assert_eq!(horse.pos, pos);
        assert!(step_mount_control(
            horse,
            RiderVehicleInput {
                forward: true,
                ..Default::default()
            }
        ));
        world.world_tick += 1;
        tick_shard_entities(&mut shard, &mut world, &mut ops);
        assert!(dist_sq_3d(shard.get(id).ok_or("mount")?.pos, pos) > 0.01);
        Ok(())
    }

    #[test]
    fn swimming_animal_can_climb_a_dry_bank() -> Result<(), String> {
        let mut world = TestWorld::flat();
        let mut ops = MockEntityOps::default();
        let mut shard = EntityShardManager::new();
        let water = blocks::fluid_to_block_state(ironleaf_model::FluidId::WATER, 8, false);
        for x in -6..=6 {
            for z in -6..=6 {
                for y in 62..=64 {
                    world.blocks.insert(
                        BlockPos { x, y, z },
                        if x < 0 { VanillaBlockState(1) } else { water },
                    );
                }
            }
        }
        let pig = shard
            .spawn_entity(EntityTypeId::PIG, DimensionId::Overworld, [1.5, 64.3, 0.5])
            .map_err(|e| format!("{e:?}"))?;
        for tick in 1..=45 {
            world.world_tick = tick;
            tick_shard_entities(&mut shard, &mut world, &mut ops);
        }
        let e = shard.get(pig).ok_or("lost swimmer")?;
        assert!(
            !e.in_water && e.on_ground && e.pos[0] < 0.0 && e.pos[1] == 65.0,
            "position {:?}",
            e.pos
        );
        Ok(())
    }

    #[test]
    fn unloaded_animals_do_not_accumulate_pushes_or_cramming_damage() -> Result<(), String> {
        let mut world = TestWorld::flat();
        world.unloaded_from_x = Some(16);
        let mut ops = MockEntityOps::default();
        let mut shard = EntityShardManager::new();
        let dim = DimensionId::Overworld;
        // The left cow is active. Neither half of a contact with an
        // inactive entity may produce a push, even across a chunk edge.
        let mut spawn = |kind, x, z| {
            shard
                .spawn_entity(kind, dim, [x, 64.0, z])
                .map_err(|e| format!("{e:?}"))
        };
        let left = spawn(EntityTypeId::COW, 15.9, 0.5)?;
        let right = spawn(EntityTypeId::COW, 16.2, 0.5)?;
        let horse = spawn(EntityTypeId::HORSE, 19.5, 0.5)?;
        let pig = spawn(EntityTypeId::PIG, 19.8, 0.5)?;
        for _ in 0..25 {
            spawn(EntityTypeId::PIG, 24.5, 5.5)?;
        }
        shard.apply_effect(horse, ActiveEffect::new(EffectId::LEVITATION, 10, 0));
        for tick in 1..=200 {
            world.world_tick = tick;
            shard.tick_non_mob_entities(&mut world, &mut ops);
        }
        assert_eq!(shard.non_player_count(), 29);
        for e in shard.entities() {
            assert_eq!(e.vel, [0.0; 3]);
            assert_eq!(e.health, e.max_health);
        }
        assert!(
            shard
                .entity_effects(horse)
                .is_some_and(|e| e.has(EffectId::LEVITATION))
        );
        world.unloaded_from_x = None;
        world.world_tick += 1;
        tick_shard_entities(&mut shard, &mut world, &mut ops);
        for (id, x) in [(left, 15.9), (right, 16.2), (horse, 19.5), (pig, 19.8)] {
            let e = shard.get(id).ok_or("missing animal")?;
            assert!((e.pos[0] - x).abs() < 0.1);
        }
        assert!(shard.get(horse).ok_or("horse")?.vel[0] < 0.0);
        assert!(shard.get(pig).ok_or("pig")?.vel[0] > 0.0);
        Ok(())
    }

    #[test]
    fn entering_water_replaces_a_land_heading_away_from_shore() -> Result<(), String> {
        let mut world = TestWorld::flat();
        let mut ops = MockEntityOps::default();
        let water = blocks::fluid_to_block_state(ironleaf_model::FluidId::WATER, 8, false);
        for x in -8..=12 {
            for z in -8..=8 {
                for y in 62..=64 {
                    let state = if x < 0 { VanillaBlockState(1) } else { water };
                    world.blocks.insert(BlockPos { x, y, z }, state);
                }
            }
        }
        for kind in [
            EntityTypeId::HORSE,
            EntityTypeId::COW,
            EntityTypeId::CHICKEN,
            EntityTypeId::PIG,
        ] {
            let mut shard = EntityShardManager::new();
            let id = shard
                .spawn_entity(kind, DimensionId::Overworld, [3.5, 64.3, 0.5])
                .map_err(|e| format!("{e:?}"))?;
            let entity = shard.get_mut(id).ok_or("missing swimmer")?;
            let (timer, dir) = match &mut entity.kind {
                EntityKindState::Mount(m) => (&mut m.wander_timer, &mut m.wander_dir),
                EntityKindState::Mob(m) => (&mut m.wander_timer, &mut m.wander_dir),
                _ => return Err("expected an animal".into()),
            };
            *timer = 100;
            *dir = [1.0, 0.0];
            let mut reached_land = false;
            for tick in 1..=80 {
                world.world_tick = tick;
                tick_shard_entities(&mut shard, &mut world, &mut ops);
                let e = shard.get(id).ok_or("lost swimmer")?;
                if e.pos[0] < 0.0 && e.pos[1] == 65.0 && e.on_ground && !e.in_water {
                    reached_land = true;
                    break;
                }
            }
            assert!(reached_land, "{kind:?} followed the old land heading");
        }
        Ok(())
    }

    #[test]
    fn farm_animals_avoid_the_bank_and_paddle_in_deep_water() -> Result<(), String> {
        let mut world = TestWorld::flat();
        let mut ops = MockEntityOps::default();
        let mut shard = EntityShardManager::new();
        let water = blocks::fluid_to_block_state(ironleaf_model::FluidId::WATER, 8, false);
        for x in 0..=30 {
            for z in -16..=16 {
                for y in 62..=64 {
                    world.blocks.insert(BlockPos { x, y, z }, water);
                }
            }
        }
        let dim = DimensionId::Overworld;
        let pig = shard
            .spawn_entity(EntityTypeId::PIG, dim, [-0.5, 64.0, 0.5])
            .map_err(|e| format!("{e:?}"))?;
        let p = shard.get_mut(pig).ok_or("pig")?;
        let (timer, dir) = match &mut p.kind {
            EntityKindState::Mob(b) => (&mut b.wander_timer, &mut b.wander_dir),
            EntityKindState::Mount(m) => (&mut m.wander_timer, &mut m.wander_dir),
            _ => return Err("unexpected pig state".into()),
        };
        *timer = 100;
        *dir = [1.0, 0.0];
        let mut ids = Vec::new();
        for (i, kind) in [
            EntityTypeId::COW,
            EntityTypeId::CHICKEN,
            EntityTypeId::HORSE,
        ]
        .into_iter()
        .enumerate()
        {
            ids.push(
                shard
                    .spawn_entity(kind, dim, [15.0, 64.2, i as f64 * 8.0 - 8.0])
                    .map_err(|e| format!("{e:?}"))?,
            );
        }
        for tick in 1..=80 {
            world.world_tick = tick;
            tick_shard_entities(&mut shard, &mut world, &mut ops);
            assert!(shard.get(pig).ok_or("pig gone")?.pos[0] < 0.0);
            for &id in &ids {
                let e = shard.get(id).ok_or("missing swimmer")?;
                assert!(
                    e.in_water && e.pos[1] < 64.89,
                    "animal above water: {:?}",
                    e.pos
                );
                assert!(
                    e.vel[0].hypot(e.vel[2]) <= 0.061,
                    "animal running: {:?}",
                    e.vel
                );
                if tick > 20 {
                    assert!(e.eye_pos()[1] > 64.89);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn ground_mobs_do_not_run_on_water_and_aquatic_mobs_stay_submerged() -> Result<(), String> {
        let mut world = TestWorld::flat();
        let mut ops = MockEntityOps::default();
        let water = blocks::fluid_to_block_state(ironleaf_model::FluidId::WATER, 8, false);
        for x in -24..=24 {
            for z in -24..=24 {
                for y in 61..=64 {
                    world.blocks.insert(BlockPos { x, y, z }, water);
                }
            }
        }
        for kind in [
            EntityTypeId::VILLAGER,
            EntityTypeId::PILLAGER,
            EntityTypeId::CREEPER,
            EntityTypeId::SKELETON,
            EntityTypeId::ZOMBIE,
            EntityTypeId::DROWNED,
            EntityTypeId::SQUID,
        ] {
            let mut shard = EntityShardManager::new();
            let mut previous = [0.5, 64.2, 0.5];
            let id = shard
                .spawn_entity(kind, DimensionId::Overworld, previous)
                .map_err(|e| format!("{e:?}"))?;
            let mut distance = 0.0;
            for tick in 1..=100 {
                world.world_tick = tick;
                tick_shard_entities(&mut shard, &mut world, &mut ops);
                let e = shard.get(id).ok_or("lost swimmer")?;
                let moved = (e.pos[0] - previous[0]).hypot(e.pos[2] - previous[2]);
                previous = e.pos;
                distance += moved;
                assert!(e.in_water && e.pos[1] < 64.89, "{kind:?} above water");
                if e.meta().is_aquatic {
                    assert!(moved <= 0.201 && e.eye_pos()[1] < 64.89);
                } else {
                    assert!(moved <= 0.061, "{kind:?} moved {moved}");
                    if tick > 60 {
                        if e.meta().can_breathe_underwater {
                            assert!(e.eye_pos()[1] < 64.89, "{kind:?} should sink");
                        } else {
                            assert!(e.eye_pos()[1] > 64.89, "{kind:?} should surface");
                        }
                    }
                }
            }
            assert!(distance > 1.0, "{kind:?} remained stationary");
        }
        Ok(())
    }

    #[test]
    fn sunlight_pulses_until_death_but_respects_night_water_roofs_and_immunity()
    -> Result<(), String> {
        let dim = DimensionId::Overworld;
        let mut ops = MockEntityOps::default();
        for (kind, time, roof, wet, burns) in [
            (EntityTypeId::ZOMBIE, 6000, false, false, true),
            (EntityTypeId::SKELETON, 6000, false, false, true),
            (EntityTypeId::DROWNED, 6000, false, false, true),
            (EntityTypeId::DROWNED, 6000, false, true, false),
            (EntityTypeId::SKELETON, 6000, true, false, false),
            (EntityTypeId::ZOMBIE, 18000, false, false, false),
            (EntityTypeId::HUSK, 6000, false, false, false),
            (EntityTypeId::WITHER_SKELETON, 6000, false, false, false),
        ] {
            let mut world = TestWorld::flat();
            world.day_time = time;
            let water = blocks::fluid_to_block_state(ironleaf_model::FluidId::WATER, 8, false);
            if roof || wet {
                for x in -4..=4 {
                    for z in -4..=4 {
                        if roof {
                            world
                                .blocks
                                .insert(BlockPos { x, y: 100, z }, VanillaBlockState(1));
                        } else {
                            world.blocks.insert(BlockPos { x, y: 64, z }, water);
                        }
                    }
                }
            }
            let mut shard = EntityShardManager::new();
            let id = shard
                .spawn_entity(kind, dim, [0.5, 64., 0.5])
                .map_err(|e| format!("{e:?}"))?;
            for tick in 1..=41 {
                world.world_tick = tick;
                tick_shard_entities(&mut shard, &mut world, &mut ops);
            }
            let e = shard.get(id).ok_or("early death")?;
            let damage = e.max_health - e.health;
            assert_eq!(damage, if burns { 2.0 } else { 0.0 }, "{kind:?}");
            assert_eq!(e.fire_ticks > 0, burns, "{kind:?}");
            if burns {
                for tick in 42..=401 {
                    world.world_tick = tick;
                    tick_shard_entities(&mut shard, &mut world, &mut ops);
                }
                assert!(shard.get(id).is_none(), "{kind:?}");
            }
        }
        Ok(())
    }

    #[test]
    fn drowned_prefers_swimmers_by_day_and_can_hunt_on_land_at_night() -> Result<(), String> {
        let dim = DimensionId::Overworld;
        let mut world = TestWorld::flat();
        world.day_time = 6000;
        let mut ops = MockEntityOps::default();
        let mut shard = EntityShardManager::new();
        let id = shard
            .spawn_entity(EntityTypeId::DROWNED, dim, [0.5, 64., 0.5])
            .map_err(|e| format!("{e:?}"))?;
        let dry = shard.spawn_player([1; 16], dim, [-3.5, 64., 0.5]);
        let wet = shard.spawn_player([2; 16], dim, [7.5, 65., 0.5]);
        let water = blocks::fluid_to_block_state(ironleaf_model::FluidId::WATER, 8, false);
        for x in 0..=8 {
            for y in 64..=66 {
                world.blocks.insert(BlockPos { x, y, z: 0 }, water);
            }
        }
        let target = |shard: &EntityShardManager| {
            shard.get(id).and_then(|e| match &e.kind {
                EntityKindState::Mob(b) => b.target_entity_id,
                _ => None,
            })
        };
        for tick in 1..=10 {
            world.world_tick = tick;
            tick_shard_entities(&mut shard, &mut world, &mut ops);
            assert_eq!(target(&shard), Some(wet));
        }
        let e = shard.get(id).ok_or("drowned")?;
        assert!(e.in_water && e.pos[0] > 0.5 && e.pos[1] > 64.);
        shard.get_mut(wet).ok_or("swimmer")?.pos = [10., 64., 0.5];
        world.world_tick += 1;
        tick_shard_entities(&mut shard, &mut world, &mut ops);
        assert_eq!(target(&shard), None);
        world.day_time = 18000;
        world.world_tick += 1;
        tick_shard_entities(&mut shard, &mut world, &mut ops);
        assert_eq!(target(&shard), Some(dry));
        Ok(())
    }

    #[test]
    fn night_reduces_passive_spawn_light_even_with_full_raw_sky() -> Result<(), String> {
        struct Sky;
        impl LightLookup for Sky {
            fn sky_light(&self, _: BlockPos) -> u8 {
                15
            }
            fn block_light(&self, _: BlockPos) -> u8 {
                0
            }
        }
        let mut world = TestWorld::flat();
        let pos = BlockPos { x: 0, y: 64, z: 0 };
        let grass = blocks::default_state_by_name("grass_block").ok_or("grass")?;
        world.blocks.insert(BlockPos { y: 63, ..pos }, grass);
        let cow = |w: &TestWorld| can_spawn_at_pos(w, Some(&Sky), EntityTypeId::COW, pos, 42);
        assert!(!cow(&world));
        world.day_time = 6000;
        assert!(cow(&world));
        Ok(())
    }

    #[test]
    fn boat_paddling_and_water_buoyancy() -> Result<(), String> {
        let mut world = TestWorld::flat();
        let mut ops = MockEntityOps::default();
        // Water pool at y=64.
        for x in -4..=4 {
            for z in -4..=4 {
                world
                    .set_block(BlockPos { x, y: 64, z }, VanillaBlockState(89))
                    .map_err(|e| format!("{e:?}"))?;
            }
        }
        let mut shard = EntityShardManager::new();
        let bid = shard
            .spawn_entity(
                EntityTypeId::OAK_BOAT,
                DimensionId::Overworld,
                [0.5, 64.1, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        for t in 0..10_u64 {
            world.world_tick = t;
            let boat = shard.get_mut(bid).ok_or("missing boat")?;
            assert!(apply_paddle_boat(boat, true, true));
            let _ = tick_shard_entities(&mut shard, &mut world, &mut ops);
        }
        let boat = shard.get(bid).ok_or("missing boat after ticks")?;
        if boat.pos[2] <= 0.6 || !boat.in_water {
            return Err(format!(
                "expected boat to paddle forward in water, pos={:?}, in_water={}",
                boat.pos, boat.in_water
            ));
        }
        Ok(())
    }

    #[test]
    fn wolf_taming_and_sheep_shear_regrow() -> Result<(), String> {
        let mut world = TestWorld::flat();
        let mut ops = MockEntityOps::default();
        let grass = blocks::default_state_by_name("grass_block").ok_or("missing grass_block")?;
        world
            .set_block(BlockPos { x: 0, y: 63, z: 0 }, grass)
            .map_err(|e| format!("{e:?}"))?;

        let mut shard = EntityShardManager::new();
        let wid = shard
            .spawn_entity(EntityTypeId::WOLF, DimensionId::Overworld, [2.5, 64.0, 0.5])
            .map_err(|e| format!("{e:?}"))?;
        let sid = shard
            .spawn_entity(
                EntityTypeId::SHEEP,
                DimensionId::Overworld,
                [0.5, 64.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;

        let bone = items::item_from_name("bone").ok_or("missing bone")?;
        let owner = [33_u8; 16];
        let mut tamed = false;
        for s in 0..30_u64 {
            let wolf = shard.get_mut(wid).ok_or("missing wolf")?;
            if tame_wolf(wolf, owner, bone, s) {
                tamed = true;
                break;
            }
        }
        if !tamed {
            return Err("wolf did not tame".to_string());
        }
        let wolf = shard.get_mut(wid).ok_or("missing wolf")?;
        assert!(dye_wolf_collar(wolf, owner, 11));
        assert!(toggle_pet_sitting(wolf, owner));

        let shears = items::item_from_name("shears").ok_or("missing shears")?;
        let sheep = shard.get_mut(sid).ok_or("missing sheep")?;
        if !shear_sheep(sheep, shears, &mut ops, 7) {
            return Err("expected sheep shear".to_string());
        }
        if ops.spawned_items.is_empty() {
            return Err("expected wool item drop".to_string());
        }
        if !sheep_eat_grass_tick(sheep, &mut world, 1) {
            return Err("expected sheep to eat grass and regrow wool".to_string());
        }
        let EntityKindState::Mob(ref b) = sheep.kind else {
            return Err("not a mob".to_string());
        };
        if b.sheared {
            return Err("expected sheep wool regrown".to_string());
        }
        Ok(())
    }

    #[test]
    fn mount_taming_piglin_barter_slime_split_and_enderman_water() -> Result<(), String> {
        let mut world = TestWorld::flat();
        let mut ops = MockEntityOps::default();
        let mut shard = EntityShardManager::new();

        // Horse taming, saddle, and jump bar control.
        let hid = shard
            .spawn_entity(
                EntityTypeId::HORSE,
                DimensionId::Overworld,
                [0.5, 64.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        let owner = [44_u8; 16];
        let mut tamed = false;
        for s in 0..20_u64 {
            let horse = shard.get_mut(hid).ok_or("missing horse")?;
            if interact_mount(horse, owner, None, s) {
                tamed = true;
                break;
            }
        }
        if !tamed {
            return Err("horse did not tame".to_string());
        }
        let saddle = items::item_from_name("saddle").ok_or("missing saddle")?;
        let horse = shard.get_mut(hid).ok_or("missing horse")?;
        if !interact_mount(horse, owner, Some(saddle), 0) {
            return Err("expected saddle equip".to_string());
        }
        horse.on_ground = true;
        assert!(step_mount_control(
            horse,
            RiderVehicleInput {
                forward: true,
                jump: true,
                jump_charge: 100,
                ..RiderVehicleInput::default()
            }
        ));
        if horse.vel[1] <= 0.5 {
            return Err(format!(
                "expected horse jump velocity, got {}",
                horse.vel[1]
            ));
        }

        // Piglin gold bartering.
        let pid = shard
            .spawn_entity(EntityTypeId::PIGLIN, DimensionId::Nether, [3.5, 64.0, 0.5])
            .map_err(|e| format!("{e:?}"))?;
        let gold = items::item_from_name("gold_ingot").ok_or("missing gold_ingot")?;
        let piglin = shard.get_mut(pid).ok_or("missing piglin")?;
        if barter_piglin_gold(piglin, gold, &mut ops, 77).is_none() {
            return Err("expected piglin gold barter drop".to_string());
        }

        // Slime split 4 -> 2 on death.
        let slime_id = shard
            .spawn_entity(
                EntityTypeId::SLIME,
                DimensionId::Overworld,
                [6.5, 64.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        let slime = shard.get_mut(slime_id).ok_or("missing slime")?;
        slime.health = 0.0;
        let _ = tick_shard_entities(&mut shard, &mut world, &mut ops);
        let small_slimes = shard
            .entities()
            .iter()
            .filter(|e| {
                !e.removed
                    && e.type_id == EntityTypeId::SLIME
                    && matches!(&e.kind, EntityKindState::Mob(b) if b.slime_size == 2)
            })
            .count();
        if small_slimes < 2 {
            return Err(format!(
                "expected >= 2 split slimes of size 2, got {small_slimes}"
            ));
        }

        // Enderman takes water damage and teleports.
        world
            .set_block(BlockPos { x: 10, y: 64, z: 0 }, VanillaBlockState(89))
            .map_err(|e| format!("{e:?}"))?;
        let eid = shard
            .spawn_entity(
                EntityTypeId::ENDERMAN,
                DimensionId::Overworld,
                [10.5, 64.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        let _ = tick_shard_entities(&mut shard, &mut world, &mut ops);
        let enderman = shard.get(eid).ok_or("missing enderman")?;
        if enderman.health >= 40.0 {
            return Err("expected enderman to take water damage".to_string());
        }
        Ok(())
    }

    #[test]
    fn village_auto_spawns_iron_golem_with_gossip_panic_and_600t_cooldown() -> Result<(), String> {
        let mut world = TestWorld::flat();
        let mut ops = MockEntityOps::default();
        let mut shard = EntityShardManager::new();

        for i in 0..3_i32 {
            let vid = shard
                .spawn_entity(
                    EntityTypeId::VILLAGER,
                    DimensionId::Overworld,
                    [f64::from(i) * 2.0, 64.0, 0.5],
                )
                .map_err(|e| format!("{e:?}"))?;
            let ent = shard.get_mut(vid).ok_or("missing villager")?;
            if let EntityKindState::Mob(ref mut brain) = ent.kind
                && let Some(ref mut v) = brain.villager
            {
                let bed = blocks::block_from_name("white_bed")
                    .and_then(blocks::default_state)
                    .and_then(|s| blocks::with_property(s, "part", "head"))
                    .ok_or("bed")?;
                let pos = BlockPos { x: i, y: 64, z: 2 };
                world.set_block(pos, bed).map_err(|e| format!("{e:?}"))?;
                v.bed_pos = Some(pos);
            }
        }

        // Without gossip or panic, no golem spawns on early ticks.
        world.world_tick = 1;
        let _ = tick_shard_entities(&mut shard, &mut world, &mut ops);
        let golems_before = shard
            .entities()
            .iter()
            .filter(|e| !e.removed && e.type_id == EntityTypeId::IRON_GOLEM)
            .count();
        if golems_before != 0 {
            return Err("expected 0 golems before gossip/panic".to_string());
        }

        // Spawn a nearby zombie so villagers panic -> auto-spawns 1 Iron Golem on tick.
        let zid = shard
            .spawn_entity(
                EntityTypeId::ZOMBIE,
                DimensionId::Overworld,
                [1.0, 64.0, 3.0],
            )
            .map_err(|e| format!("{e:?}"))?;
        world.world_tick = 11; // Next hostile sensor scan.
        let _ = tick_shard_entities(&mut shard, &mut world, &mut ops);
        let golem_ids: Vec<i32> = shard
            .entities()
            .iter()
            .filter(|e| !e.removed && e.type_id == EntityTypeId::IRON_GOLEM)
            .map(|e| e.id)
            .collect();
        if golem_ids.len() != 1 {
            return Err(format!(
                "expected exactly 1 auto-spawned golem, got {}",
                golem_ids.len()
            ));
        }

        // Remove the golem and zombie -> 600-tick cluster cooldown prevents immediate respawn.
        let _ = shard.remove_entity(golem_ids[0]);
        let _ = shard.remove_entity(zid);
        // Trigger gossip on villager 0 while within 600 ticks.
        let first_vid = shard
            .entities()
            .iter()
            .find(|e| e.type_id == EntityTypeId::VILLAGER)
            .map(|e| e.id)
            .ok_or("missing villager")?;
        if let Some(ent) = shard.get_mut(first_vid)
            && let EntityKindState::Mob(ref mut brain) = ent.kind
            && let Some(ref mut v) = brain.villager
        {
            record_gossip(v, [55_u8; 16], GossipKind::MinorPositive, 10);
        }

        world.world_tick = 300;
        let _ = tick_shard_entities(&mut shard, &mut world, &mut ops);
        let golems_during_cd = shard
            .entities()
            .iter()
            .filter(|e| !e.removed && e.type_id == EntityTypeId::IRON_GOLEM)
            .count();
        if golems_during_cd != 0 {
            return Err("expected 0 golems during 600-tick cooldown".to_string());
        }

        // After >= 600 ticks, village auto-spawns a replacement Iron Golem.
        world.world_tick = 611;
        let _ = tick_shard_entities(&mut shard, &mut world, &mut ops);
        let golems_after_cd = shard
            .entities()
            .iter()
            .filter(|e| !e.removed && e.type_id == EntityTypeId::IRON_GOLEM)
            .count();
        if golems_after_cd != 1 {
            return Err(format!(
                "expected 1 replacement golem after 600t cooldown, got {golems_after_cd}"
            ));
        }

        // Cap enforcement: fill shard to 512 non-player entities, remove golem, ensure no overflow.
        let cur_golem = shard
            .entities()
            .iter()
            .find(|e| !e.removed && e.type_id == EntityTypeId::IRON_GOLEM)
            .map(|e| e.id)
            .ok_or("missing replacement golem")?;
        let _ = shard.remove_entity(cur_golem);
        while shard.non_player_count() < entities::MAX_NON_PLAYER_ENTITIES_PER_SHARD {
            let _ = shard
                .spawn_entity(
                    EntityTypeId::PIG,
                    DimensionId::Overworld,
                    [50.0, 64.0, 50.0],
                )
                .map_err(|e| format!("{e:?}"))?;
        }
        world.world_tick = 1300;
        let _ = tick_shard_entities(&mut shard, &mut world, &mut ops);
        if shard.non_player_count() > entities::MAX_NON_PLAYER_ENTITIES_PER_SHARD {
            return Err("exceeded 512 non-player entity cap".to_string());
        }
        Ok(())
    }

    fn exploration_pass(
        shard: &mut EntityShardManager,
        world: &mut TestWorld,
        x: i32,
        cycle: u64,
        monsters: bool,
    ) -> Result<Vec<i32>, String> {
        world.world_tick = cycle * CREATURE_SPAWN_INTERVAL;
        world.day_time = if monsters { 14_000 } else { 6_000 };
        let grass = blocks::default_state_by_name("grass_block").ok_or("grass")?;
        world.blocks.clear();
        for dx in 28..83 {
            for z in -21..22 {
                world.blocks.insert(
                    BlockPos {
                        x: x + dx,
                        y: 63,
                        z,
                    },
                    grass,
                );
            }
        }
        let points: Vec<_> = (40..70)
            .step_by(5)
            .map(|dx| BlockPos {
                x: x + dx,
                y: 64,
                z: 0,
            })
            .collect();
        Ok(NaturalSpawner::spawn_for_positions_with_rules(
            shard,
            world,
            None,
            None,
            &points,
            NaturalSpawnRules {
                spawnable_chunks: NATURAL_SPAWN_MAGIC_NUMBER,
                allow_monsters: monsters,
            },
            cycle,
        ))
    }

    #[test]
    fn exploration_stops_new_herds_without_evicting_existing_animals() -> Result<(), String> {
        let dim = DimensionId::Overworld;
        let mut shard = EntityShardManager::new();
        let mut world = TestWorld::flat();
        let player = shard.spawn_player([1; 16], dim, [0., 64., 0.]);
        // The local count resets on every move. Named and ordinary animals
        // both use storage, even outside the next player's spawn radius.
        let mut original = Vec::new();
        for i in 0..238 {
            let id = shard
                .spawn_entity(EntityTypeId::COW, dim, [-500. - f64::from(i), 64., 0.])
                .map_err(|e| format!("{e:?}"))?;
            let e = shard.get_mut(id).ok_or("cow")?;
            if i % 2 == 0 {
                e.custom_name = Some("Daisy".into());
            }
            original.push((id, e.uuid, e.pos, e.custom_name.clone()));
        }
        for step in 1..=100 {
            let x = step * 512;
            shard.get_mut(player).ok_or("player")?.pos[0] = f64::from(x);
            exploration_pass(&mut shard, &mut world, x, step as u64, false)?;
            check_mob_despawns(&mut shard, world.world_tick);
        }
        assert_eq!(
            shard
                .entities()
                .iter()
                .filter(|e| e.meta().category == EntityCategory::Creature)
                .count(),
            256
        );
        // Explicit additions can exceed the natural limit without blocking
        // monsters or allowing another daytime pack.
        let extra = shard
            .spawn_entity(EntityTypeId::COW, dim, [-800., 64., 0.])
            .map_err(|e| format!("{e:?}"))?;
        shard.get_mut(player).ok_or("player")?.pos[0] = 51_712.;
        let _ = exploration_pass(&mut shard, &mut world, 51_712, 101, false)?;
        let night = exploration_pass(&mut shard, &mut world, 51_712, 102, true)?;
        assert!(night.iter().any(|id| {
            shard
                .get(*id)
                .is_some_and(|e| e.meta().category == EntityCategory::Monster)
        }));
        assert_eq!(
            shard
                .entities()
                .iter()
                .filter(|e| e.meta().category == EntityCategory::Creature)
                .count(),
            257
        );
        assert!(shard.get(extra).is_some());
        for (id, uuid, pos, name) in original {
            let e = shard.get(id).ok_or("missing original")?;
            assert_eq!((e.uuid, e.pos, &e.custom_name), (uuid, pos, &name));
        }
        Ok(())
    }

    #[test]
    fn natural_packs_leave_active_slots_for_items_and_xp() -> Result<(), String> {
        let dim = DimensionId::Overworld;
        let mut shard = EntityShardManager::new();
        let mut world = TestWorld::flat();
        shard.spawn_player([1; 16], dim, [0., 64., 0.]);
        let pos = [500., 64., 0.];
        for _ in 0..447 {
            shard
                .spawn_entity(EntityTypeId::ITEM, dim, pos)
                .map_err(|e| format!("{e:?}"))?;
        }
        for cycle in 1..=9 {
            exploration_pass(&mut shard, &mut world, 0, cycle, true)?;
        }
        assert_eq!(shard.non_player_count(), 448);
        for kind in [EntityTypeId::ITEM, EntityTypeId::EXPERIENCE_ORB]
            .into_iter()
            .cycle()
            .take(64)
        {
            let id = shard
                .spawn_loot(kind, dim, pos)
                .map_err(|e| format!("{e:?}"))?;
            assert_eq!(shard.get(id).ok_or("unexpected overflow")?.type_id, kind);
        }
        assert_eq!(shard.loot_capacity(), entities::MAX_PENDING_LOOT_PER_SHARD);
        Ok(())
    }

    #[test]
    fn dormant_animals_keep_their_identity_without_using_active_spawn_slots() -> Result<(), String>
    {
        for scenario in ["control", "dormant", "active"] {
            let mut world = TestWorld::flat();
            world.day_time = 6_000;
            world.unloaded_from_x = Some(96);
            let grass = blocks::default_state_by_name("grass_block").ok_or("grass")?;
            for x in 28..83 {
                for z in -21..22 {
                    world.blocks.insert(BlockPos { x, y: 63, z }, grass);
                }
            }
            let points: Vec<_> = (40..70)
                .step_by(5)
                .map(|x| BlockPos { x, y: 64, z: 0 })
                .collect();
            let mut shard = EntityShardManager::new();
            let dim = DimensionId::Overworld;
            shard.spawn_player([1; 16], dim, [0.0, 64.0, 0.0]);
            let mut cows = Vec::new();
            if scenario != "control" {
                let x = if scenario == "dormant" { 800.0 } else { 32.0 };
                for i in 0..10 {
                    let eid = shard
                        .spawn_entity(EntityTypeId::COW, dim, [x + f64::from(i), 64.0, 0.0])
                        .map_err(|e| format!("{e:?}"))?;
                    cows.push(eid);
                    assert_eq!(
                        shard.get(eid).ok_or("missing cow")?.can_tick(&world),
                        scenario == "active"
                    );
                }
            }
            let mut created = 0;
            for cycle in 1..=9 {
                world.world_tick = cycle * CREATURE_SPAWN_INTERVAL;
                let new_ids = NaturalSpawner::spawn_for_positions_with_rules(
                    &mut shard,
                    &world,
                    None,
                    None,
                    &points,
                    NaturalSpawnRules {
                        spawnable_chunks: 1024,
                        allow_monsters: false,
                    },
                    cycle,
                );
                created += new_ids
                    .iter()
                    .filter(|&&id| {
                        shard
                            .get(id)
                            .is_some_and(|e| e.meta().category == EntityCategory::Creature)
                    })
                    .count();
            }
            let expected = if scenario == "active" { 0 } else { 10 };
            assert_eq!(created, expected, "{scenario}");
            assert_eq!(
                NaturalSpawner::category_counts(&shard, &world)
                    [category_index(EntityCategory::Creature)],
                10
            );
            for eid in cows {
                let cow = shard.get(eid).ok_or("cow disappeared")?;
                assert!(!cow.removed);
                assert_eq!(cow.type_id, EntityTypeId::COW);
            }
        }
        Ok(())
    }

    #[test]
    fn wild_animals_count_across_spawn_cycles_without_despawning() -> Result<(), String> {
        let mut world = TestWorld::flat();
        world.day_time = 6000;
        let dim = DimensionId::Overworld;
        let mut shard = EntityShardManager::new();
        shard.spawn_player([9; 16], dim, [0.0, 64.0, 0.0]);
        let named = shard
            .spawn_entity(EntityTypeId::COW, dim, [35.0, 64.0, 0.0])
            .map_err(|e| format!("{e:?}"))?;
        shard.get_mut(named).ok_or("cow")?.custom_name = Some("Daisy".into());
        let grass = blocks::default_state_by_name("grass_block").ok_or("grass")?;
        for x in 30..80 {
            for z in -20..=20 {
                world.blocks.insert(BlockPos { x, y: 63, z }, grass);
            }
        }
        let anchors: Vec<_> = (40..70)
            .step_by(5)
            .map(|x| BlockPos { x, y: 64, z: 0 })
            .collect();
        let count = |s: &EntityShardManager, world: &TestWorld| {
            NaturalSpawner::category_counts(s, world)[category_index(EntityCategory::Creature)]
        };
        for cycle in 0..10 {
            world.world_tick = if cycle == 0 {
                1
            } else {
                cycle * CREATURE_SPAWN_INTERVAL
            };
            NaturalSpawner::spawn_for_positions(
                &mut shard, &world, None, None, &anchors, 1024, cycle,
            );
            if cycle == 0 {
                assert_eq!(count(&shard, &world), 0);
            }
            assert!(count(&shard, &world) <= 10);
        }
        assert_eq!(count(&shard, &world), 10);
        assert_eq!(
            shard
                .entities()
                .iter()
                .filter(|e| e.meta().category == EntityCategory::Creature)
                .count(),
            11
        );
        let far = shard
            .spawn_entity(EntityTypeId::PIG, dim, [300.0, 64.0, 0.0])
            .map_err(|e| format!("{e:?}"))?;
        check_mob_despawns(&mut shard, world.world_tick);
        assert!(shard.get(far).is_some());
        assert!(shard.get(named).is_some());
        Ok(())
    }

    #[test]
    fn natural_spawner_caps_distance_and_despawn_rules() -> Result<(), String> {
        let mut world = TestWorld::flat();
        world.day_time = 18_000; // night
        let mut shard = EntityShardManager::new();
        let _pid = shard.spawn_player([9_u8; 16], DimensionId::Overworld, [0.0, 64.0, 0.0]);

        // Too close (< 24 blocks) should spawn 0; 40 blocks away at night should spawn Monsters.
        let near = [BlockPos { x: 10, y: 64, z: 0 }];
        assert!(
            NaturalSpawner::spawn_for_positions(&mut shard, &world, None, None, &near, 289, 42)
                .is_empty()
        );

        let far = [BlockPos { x: 45, y: 64, z: 0 }];
        let spawned =
            NaturalSpawner::spawn_for_positions(&mut shard, &world, None, None, &far, 289, 42);
        assert!(
            !spawned.is_empty(),
            "expected monster pack to spawn at 45 blocks in dark"
        );

        let monsters = NaturalSpawner::category_counts(&shard, &world);
        assert!(monsters[category_index(EntityCategory::Monster)] <= 4);

        // Instant despawn beyond 128 blocks, while named/persistent mob is exempt.
        let named_id = shard
            .spawn_entity(
                EntityTypeId::ZOMBIE,
                DimensionId::Overworld,
                [200.0, 64.0, 0.0],
            )
            .map_err(|e| format!("{e:?}"))?;
        if let Some(nz) = shard.get_mut(named_id) {
            nz.custom_name = Some("Bob".to_string());
        }
        let unnamed_id = shard
            .spawn_entity(
                EntityTypeId::ZOMBIE,
                DimensionId::Overworld,
                [200.0, 64.0, 0.0],
            )
            .map_err(|e| format!("{e:?}"))?;
        let despawned = check_mob_despawns(&mut shard, 1);
        assert!(despawned.contains(&unnamed_id));
        assert!(!despawned.contains(&named_id));
        Ok(())
    }

    #[test]
    fn special_mob_ais_breeding_and_villager_mechanics() -> Result<(), String> {
        let mut world = TestWorld::flat();
        world.day_time = 14_000;
        let mut ops = MockEntityOps::default();
        let mut shard = EntityShardManager::new();
        let player_uuid = [0xAA_u8; 16];
        let pid = shard.spawn_player(player_uuid, DimensionId::Overworld, [0.0, 64.0, 0.0]);

        // Breeding love mode -> baby spawn + XP, plus baby->adult growth.
        let c1 = shard
            .spawn_entity(
                EntityTypeId::COW,
                DimensionId::Overworld,
                [10.0, 64.0, 10.0],
            )
            .map_err(|e| format!("{e:?}"))?;
        let c2 = shard
            .spawn_entity(
                EntityTypeId::COW,
                DimensionId::Overworld,
                [11.0, 64.0, 10.0],
            )
            .map_err(|e| format!("{e:?}"))?;
        let wheat = items::item_from_name("wheat").ok_or("wheat")?;
        assert!(feed_animal_love(&mut shard, c1, player_uuid, wheat));
        assert!(feed_animal_love(&mut shard, c2, player_uuid, wheat));
        let reps = tick_shard_entities(&mut shard, &mut world, &mut ops);
        let baby_id = reps
            .iter()
            .flat_map(|r| r.spawned_children.iter().copied())
            .next()
            .ok_or("expected baby cow spawned from breeding")?;
        assert!(matches!(
            shard.get(baby_id).map(|b| &b.kind),
            Some(EntityKindState::Mob(br)) if br.is_baby
        ));
        if let Some(baby) = shard.get_mut(baby_id)
            && let EntityKindState::Mob(ref mut br) = baby.kind
        {
            br.age_ticks = -1;
        }
        world.world_tick = 1;
        let _ = tick_shard_entities(&mut shard, &mut world, &mut ops);
        assert!(matches!(
            shard.get(baby_id).map(|b| &b.kind),
            Some(EntityKindState::Mob(br)) if !br.is_baby
        ));

        // Elder Guardian Mining Fatigue aura + Warden Sonic Boom + Evoker Fangs/Vex.
        let _eg = shard
            .spawn_entity(
                EntityTypeId::ELDER_GUARDIAN,
                DimensionId::Overworld,
                [8.0, 64.0, 0.0],
            )
            .map_err(|e| format!("{e:?}"))?;
        let wid = shard
            .spawn_entity(
                EntityTypeId::WARDEN,
                DimensionId::Overworld,
                [6.0, 64.0, 0.0],
            )
            .map_err(|e| format!("{e:?}"))?;
        add_warden_anger(&mut shard, wid, pid, 100);
        let _evk = shard
            .spawn_entity(
                EntityTypeId::EVOKER,
                DimensionId::Overworld,
                [-6.0, 64.0, 0.0],
            )
            .map_err(|e| format!("{e:?}"))?;
        world.world_tick = 2;
        let _ = tick_shard_entities(&mut shard, &mut world, &mut ops);
        assert!(
            shard
                .entity_effects(pid)
                .is_some_and(|s| s.has(EffectId::MINING_FATIGUE)),
            "elder guardian should apply mining fatigue to nearby player"
        );
        let pl = shard.get(pid).ok_or("player missing")?;
        assert!(pl.health < 20.0, "warden sonic boom should damage player");

        // Piglin 459-weight barter table check
        assert_eq!(
            PIGLIN_BARTER_TABLE.iter().map(|e| e.weight).sum::<u32>(),
            PIGLIN_BARTER_TOTAL_WEIGHT
        );

        // Villager gossip caps (MinorPositive=25, MajorPositive=20), daily decay, negative demand & Hero discount
        assert_eq!(GossipKind::MinorPositive.max_value(), 25);
        assert_eq!(GossipKind::MajorPositive.max_value(), 20);
        let mut vstate = VillagerState::new(VillagerBiomeType::Plains, VillagerProfession::Farmer);
        let puuid = [9_u8; 16];
        record_gossip(&mut vstate, puuid, GossipKind::MinorPositive, 50);
        record_gossip(&mut vstate, puuid, GossipKind::MajorPositive, 50);
        assert_eq!(
            vstate
                .gossips
                .iter()
                .find(|g| g.kind == GossipKind::MinorPositive)
                .map(|g| g.value),
            Some(25)
        );
        assert_eq!(
            vstate
                .gossips
                .iter()
                .find(|g| g.kind == GossipKind::MajorPositive)
                .map(|g| g.value),
            Some(20)
        );
        decay_villager_gossips(&mut vstate);
        assert_eq!(
            vstate
                .gossips
                .iter()
                .find(|g| g.kind == GossipKind::MinorPositive)
                .map(|g| g.value),
            Some(24)
        );
        vstate.workstation_pos = Some(BlockPos { x: 0, y: 64, z: 0 });
        vstate.offers.push(VillagerOffer {
            trade_index: 0,
            base_cost_a_item: items::item_from_name("emerald").ok_or("emerald")?,
            base_cost_a_count: 10,
            cost_b_item: None,
            cost_b_count: 0,
            result_item: items::item_from_name("bread").ok_or("bread")?,
            result_count: 6,
            uses: 0,
            max_uses: 16,
            xp: 1,
            special_price_diff: 0,
            price_multiplier: 0.2,
            demand: 0,
            enchantment_id: None,
            enchantment_level: 0,
            potion_id: None,
            exploration_decoration: None,
        });
        assert!(restock_villager(&mut vstate, 1));
        assert_eq!(vstate.offers[0].demand, -16);
        assert_eq!(vstate.offers[0].effective_cost_a(), 10); // max(0, demand) clamps negative demand at price calc
        let mut hero_eff = EffectSet::new();
        hero_eff.apply(ActiveEffect::new(EffectId::HERO_OF_THE_VILLAGE, 100, 0));
        update_special_prices_with_effects(&mut vstate, puuid, Some(&hero_eff));
        assert!(vstate.offers[0].special_price_diff < 0);
        Ok(())
    }

    #[test]
    fn arbitration_memory_expiry_and_villager_schedule() {
        use brain::*;
        let mut mind = Brain::default();
        let mut goals = vec![Goal::Wander.spec(), Goal::Look.spec(), Goal::Float.spec()];
        mind.goals.tick(&goals, 0);
        assert!(mind.goals.active(Goal::Wander) && mind.goals.active(Goal::Look));
        goals.push(Goal::Attack.spec());
        mind.goals.tick(&goals, 0);
        assert!(
            mind.goals.active(Goal::Attack)
                && mind.goals.active(Goal::Float)
                && !mind.goals.active(Goal::Look)
        );
        goals.push(Goal::Flee.spec());
        mind.goals.tick(&goals, JUMP);
        assert!(
            mind.goals.active(Goal::Flee)
                && !mind.goals.active(Goal::Attack)
                && !mind.goals.active(Goal::Float)
        );
        mind.sense(Sensor::Players, 0, || Some(8));
        mind.sense(Sensor::Players, 1, || Some(9));
        assert_eq!(mind.recall(MemoryModuleType::NearestPlayer, 19), Some(8));
        assert_eq!(mind.recall(MemoryModuleType::NearestPlayer, 20), None);
        assert_eq!(Brain::schedule(5000, true), Activity::Play);
        assert_eq!(Brain::schedule(5000, false), Activity::Work);
        assert_eq!(Brain::schedule(9500, false), Activity::Meet);
        assert_eq!(Brain::schedule(12000, false), Activity::Rest);
    }

    #[test]
    fn poi_release_and_weakness_cure_gossip() -> Result<(), String> {
        let mut world = TestWorld::flat();
        let mut shard = EntityShardManager::new();
        let dim = DimensionId::Overworld;
        let pos = BlockPos { x: 2, y: 64, z: 1 };
        let bell = BlockPos { x: 0, ..pos };
        for (p, name) in [(pos, "lectern"), (bell, "bell")] {
            world.blocks.insert(
                p,
                blocks::block_from_name(name)
                    .and_then(blocks::default_state)
                    .ok_or("site")?,
            );
        }
        let mut villagers = Vec::new();
        for i in 0..2 {
            villagers.push(
                shard
                    .spawn_entity(EntityTypeId::VILLAGER, dim, [f64::from(i), 64.0, 0.5])
                    .map_err(|e| format!("{e:?}"))?,
            );
        }
        let sites = |s: &EntityShardManager, id| {
            s.get(id).and_then(|e| match &e.kind {
                EntityKindState::Mob(b) => b
                    .villager
                    .as_ref()
                    .map(|v| (v.workstation_pos, v.meeting_pos)),
                _ => None,
            })
        };
        PoiManager::reconcile(&mut shard, &world);
        assert_eq!(sites(&shard, villagers[0]), Some((Some(pos), Some(bell))));
        assert_eq!(sites(&shard, villagers[1]), Some((None, Some(bell))));
        shard.remove_entity(villagers[0]);
        world.blocks.remove(&bell);
        PoiManager::reconcile(&mut shard, &world);
        assert_eq!(sites(&shard, villagers[1]), Some((Some(pos), None)));
        let mut tickets = PoiManager::default();
        for id in 0..32 {
            assert!(tickets.claim(bell, PoiKind::Meeting, id));
        }
        assert!(!tickets.claim(bell, PoiKind::Meeting, 32));
        let z = shard
            .spawn_entity(EntityTypeId::ZOMBIE_VILLAGER, dim, [7.0, 64.0, 0.5])
            .map_err(|e| format!("{e:?}"))?;
        let apple = items::item_from_name("golden_apple").ok_or("apple")?;
        let player = [4; 16];
        assert!(!start_cure(&mut shard, z, player, apple, 4));
        shard.apply_effect(z, ActiveEffect::new(EffectId::WEAKNESS, 30, 0));
        assert!(start_cure(&mut shard, z, player, apple, 4));
        // Villager curing and zombie drowning use separate conversion flags.
        let zombie = shard.get_mut(z).ok_or("zombie villager")?;
        zombie.sync_kind_metadata();
        assert_eq!(
            zombie.data.get(data_idx::ZOMBIE_CONVERTING),
            Some(&EntityDataValue::Boolean(false))
        );
        assert_eq!(
            zombie.data.get(data_idx::ZOMBIE_VILLAGER_CONVERTING),
            Some(&EntityDataValue::Boolean(true))
        );
        assert!(!start_cure(&mut shard, z, player, apple, 4));
        let cure = shard
            .mob_extra
            .get_mut(&z)
            .and_then(|ex| ex.cure.as_mut())
            .ok_or("timer")?;
        assert!((3600..=6000).contains(&cure.remaining));
        cure.remaining = 1;
        tick_shard_entities(&mut shard, &mut world, &mut MockEntityOps::default());
        assert!(shard.get(z).is_none());
        let rep = shard.entities().iter().find_map(|e| {
            if e.id == villagers[1] {
                return None;
            }
            let EntityKindState::Mob(b) = &e.kind else {
                return None;
            };
            Some(b.villager.as_ref()?.player_reputation(player))
        });
        assert_eq!(rep, Some(125));
        Ok(())
    }

    #[test]
    fn amphibious_navigation_and_density_limits() -> Result<(), String> {
        let mut world = TestWorld::flat();
        let water = blocks::fluid_to_block_state(ironleaf_model::FluidId::WATER, 8, false);
        for y in 64..=67 {
            world.blocks.insert(BlockPos { x: 1, y, z: 0 }, water);
        }
        let start = BlockPos { x: 0, y: 64, z: 0 };
        let target = BlockPos { x: 1, y: 67, z: 0 };
        let path = PathFinder::find_path(
            &world,
            start,
            target,
            0.6,
            0.7,
            NodeEvaluatorKind::Amphibious,
            200,
        )
        .ok_or("path")?;
        assert!(path.reached_target && path.nodes_expanded <= 200);
        assert!(
            PathFinder::find_path(&world, start, target, 0.6, 0.7, NodeEvaluatorKind::Walk, 0)
                .is_none()
        );
        assert!(
            PathType::Water.malus(NodeEvaluatorKind::Walk)
                > PathType::Water.malus(NodeEvaluatorKind::Amphibious)
        );
        let mut caps = LocalMobCapCalculator::new(&[[0.0; 3], [500.0; 3]]);
        for _ in 0..70 {
            caps.add([0.0; 3], EntityCategory::Monster);
        }
        assert!(!caps.permits([5.0; 3], EntityCategory::Monster));
        assert!(caps.permits([505.0; 3], EntityCategory::Monster));
        let mut potential = PotentialCalculator::default();
        potential.add([0.0; 3], 1.0);
        assert!(potential.energy([0.0; 3], 1.0).is_infinite());
        assert_eq!(potential.energy([0.0, 0.0, 10.0], 1.0), 0.1);
        Ok(())
    }
}
