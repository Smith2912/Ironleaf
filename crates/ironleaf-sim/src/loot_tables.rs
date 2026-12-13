//! Clean-room MC 26.3 loot table registry (1,447 loot tables) and deterministic evaluator.

pub mod data_0;
pub mod data_1;

use crate::combat_effects::{
    ENCHANTMENTS, EffectId, EnchantmentId, PotionId, item_supports_enchantment, select_enchantments,
};
use crate::vanilla_recipes::{find_smelting, item_in_tag, tag_items};
use ironleaf_model::{
    BlockId, VanillaBlockState, VanillaItemId,
    blocks::{block_meta, get_property, state_to_block, unpack_properties},
    items,
};

pub use data_0::{BonusFormula, CHANCES, CONDITIONS, CondNode, MODIFIERS, ModNode, NumProvider};
pub use data_1::{
    ENTRIES, EntryNode, INLINE_LOOT_TABLES, InlineLootTableData, LOOT_TABLES, LootTableData,
    LootTableKind, POOLS, PoolData,
};

pub const LOOT_TABLE_COUNT: usize = 1447;
const MAX_LOOT_DEPTH: usize = 16;
const MAX_LOOT_STACKS: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LootTableId(pub u16);

impl LootTableId {
    #[inline]
    pub const fn is_valid(self) -> bool {
        (self.0 as usize) < LOOT_TABLE_COUNT
    }

    #[inline]
    pub fn data(self) -> Option<&'static LootTableData> {
        LOOT_TABLES.get(usize::from(self.0))
    }
}

pub fn loot_table_by_name(name: &str) -> Option<LootTableId> {
    let key = name.strip_prefix("minecraft:").unwrap_or(name);
    let idx = LOOT_TABLES.binary_search_by(|t| t.name.cmp(key)).ok()?;
    Some(LootTableId(idx as u16))
}

// ---------------------------------------------------------------------------
// Deterministic Loot RNG
// ---------------------------------------------------------------------------

pub trait LootRng {
    fn next_u64(&mut self) -> u64;

    #[inline]
    fn next_f32(&mut self) -> f32 {
        let bits = (self.next_u64() >> 40) as u32;
        (bits as f32) / ((1_u32 << 24) as f32)
    }

    #[inline]
    fn next_int(&mut self, bound: u32) -> u32 {
        if bound <= 1 {
            return 0;
        }
        ((self.next_u64() >> 16) % u64::from(bound)) as u32
    }

    #[inline]
    fn next_int_range(&mut self, min: i32, max: i32) -> i32 {
        if max <= min {
            return min;
        }
        let span = (max - min) as u32 + 1;
        min + (self.next_int(span) as i32)
    }
}

#[derive(Debug, Clone)]
pub struct SplitMixLootRng {
    state: u64,
}

impl SplitMixLootRng {
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }
}

impl LootRng for SplitMixLootRng {
    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

// ---------------------------------------------------------------------------
// Loot Context & Drops
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct LootContext {
    pub tool: Option<VanillaItemId>,
    pub tool_enchantments: Vec<(EnchantmentId, u8)>,
    pub killed_by_player: bool,
    pub looting_level: u8,
    pub luck: f32,
    pub explosion_radius: Option<f32>,
    pub block_state: Option<VanillaBlockState>,
    pub above_block_state: Option<VanillaBlockState>,
    pub below_block_state: Option<VanillaBlockState>,
    pub biome_name: Option<&'static str>,
    pub entity_type: Option<&'static str>,
    pub entity_on_fire: bool,
    pub entity_variant: Option<&'static str>,
    pub sheep_color: Option<&'static str>,
    pub sheep_sheared: bool,
    pub cube_mob_size: u8,
    pub raider_is_captain: bool,
    pub in_open_water: bool,
    pub entity_vehicle: Option<&'static str>,
    pub entity_is_baby: bool,
    pub attacker_is_skeleton: bool,
    pub attacker_smelts_loot: bool,
    pub damage_is_fireball_projectile: bool,
    pub damage_is_lightning: bool,
    pub damage_frog_variant: Option<&'static str>,
    pub dynamic_contents: Vec<LootDrop>,
    pub slots: Vec<Option<LootDrop>>,
    pub block_entity_custom_name: Option<&'static str>,
    pub block_entity_components: Vec<(String, String)>,
    pub suppress_exploration_maps: bool,
    pub filter_item_predicate_override: Option<bool>,
}

impl LootContext {
    pub fn tool_enchantment_level(&self, ench: EnchantmentId) -> u8 {
        self.tool_enchantments
            .iter()
            .filter(|&&(e, _)| e == ench)
            .map(|&(_, lvl)| lvl)
            .max()
            .unwrap_or(0)
    }

    pub fn enchantment_level(&self, ench: EnchantmentId) -> u8 {
        if ench == EnchantmentId::LOOTING {
            return self
                .looting_level
                .max(self.tool_enchantment_level(EnchantmentId::LOOTING));
        }
        self.tool_enchantment_level(ench)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LootDrop {
    pub item: VanillaItemId,
    pub count: u8,
    pub damage: u16,
    pub potion: Option<PotionId>,
    pub enchantments: Vec<(EnchantmentId, u8)>,
    pub stew_effect: Option<(EffectId, u16)>,
    pub ominous_amplifier: Option<u8>,
    pub trim: Option<(&'static str, &'static str)>,
    pub custom_name: Option<&'static str>,
    pub exploration_map: Option<(&'static str, &'static str)>,
    pub instrument_tag: Option<&'static str>,
    pub block_state_properties: Vec<(&'static str, &'static str)>,
    pub copied_components: Vec<(String, String)>,
}

impl LootDrop {
    pub const fn new(item: VanillaItemId, count: u8) -> Self {
        Self {
            item,
            count,
            damage: 0,
            potion: None,
            enchantments: Vec::new(),
            stew_effect: None,
            ominous_amplifier: None,
            trim: None,
            custom_name: None,
            exploration_map: None,
            instrument_tag: None,
            block_state_properties: Vec::new(),
            copied_components: Vec::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Evaluator
// ---------------------------------------------------------------------------

fn sample_num_int<R: LootRng + ?Sized>(prov: NumProvider, rng: &mut R) -> i32 {
    match prov {
        NumProvider::Constant(v) => v.floor() as i32,
        NumProvider::Uniform { min, max } => {
            rng.next_int_range(min.floor() as i32, max.floor() as i32)
        }
        NumProvider::Binomial { n, p } => {
            let mut hits = 0_i32;
            for _ in 0..n {
                if rng.next_f32() < p {
                    hits += 1;
                }
            }
            hits
        }
    }
}

fn match_block_state(
    state: Option<VanillaBlockState>,
    block: u16,
    prop_start: u16,
    prop_len: u8,
) -> bool {
    let Some(bs) = state else {
        return false;
    };
    let Some(bid) = state_to_block(bs) else {
        return false;
    };
    if bid.0 != block {
        return false;
    }
    let start = usize::from(prop_start);
    let end = start + usize::from(prop_len);
    let Some(pairs) = data_0::PROP_PAIRS.get(start..end) else {
        return false;
    };
    pairs.iter().all(|&(k, v)| get_property(bs, k) == Some(v))
}

fn local_name(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

fn eval_cond<R: LootRng + ?Sized>(cond_idx: u16, ctx: &LootContext, rng: &mut R) -> bool {
    if cond_idx == u16::MAX {
        return true;
    }
    let Some(&node) = CONDITIONS.get(usize::from(cond_idx)) else {
        return false;
    };
    match node {
        CondNode::AlwaysTrue => true,
        CondNode::SurvivesExplosion => {
            let Some(radius) = ctx.explosion_radius else {
                return true;
            };
            if radius <= 0.0 {
                return true;
            }
            rng.next_f32() <= 1.0 / radius
        }
        CondNode::CanShear => ctx
            .tool
            .and_then(items::item_name)
            .is_some_and(|n| n == "shears"),
        CondNode::CanSilkTouch => ctx.tool_enchantment_level(EnchantmentId::SILK_TOUCH) > 0,
        CondNode::KilledByPlayer => ctx.killed_by_player,
        CondNode::MatchToolClusterMaxHarvestables => ctx
            .tool
            .is_some_and(|t| item_in_tag(t, "cluster_max_harvestables")),
        CondNode::MatchBlock {
            block,
            prop_start,
            prop_len,
        } => match_block_state(ctx.block_state, block, prop_start, prop_len),
        CondNode::TableBonus {
            enchantment,
            chance_start,
            chance_len,
        } => {
            let start = usize::from(chance_start);
            let end = start + usize::from(chance_len);
            let Some(slice) = CHANCES.get(start..end) else {
                return false;
            };
            if slice.is_empty() {
                return false;
            }
            let lvl = usize::from(ctx.enchantment_level(EnchantmentId(enchantment)));
            let p = slice[lvl.min(slice.len() - 1)];
            rng.next_f32() < p
        }
        CondNode::RandomChance(p) => rng.next_f32() < p,
        CondNode::RandomChanceWithEnchantedBonus {
            unenchanted,
            base,
            per_level,
            enchantment,
        } => {
            let lvl = ctx.enchantment_level(EnchantmentId(enchantment));
            let p = if lvl == 0 {
                unenchanted
            } else {
                base + f32::from(lvl - 1) * per_level
            };
            rng.next_f32() < p
        }
        CondNode::AnyOf { start, len } => {
            let s = usize::from(start);
            let e = s + usize::from(len);
            data_0::COND_INDICES
                .get(s..e)
                .is_some_and(|ids| ids.iter().any(|&id| eval_cond(id, ctx, rng)))
        }
        CondNode::AllOf { start, len } => {
            let s = usize::from(start);
            let e = s + usize::from(len);
            data_0::COND_INDICES
                .get(s..e)
                .is_some_and(|ids| ids.iter().all(|&id| eval_cond(id, ctx, rng)))
        }
        CondNode::Inverted(sub) => !eval_cond(sub, ctx, rng),
        CondNode::LocationCheckBlock {
            offset_y,
            block,
            prop_start,
            prop_len,
        } => {
            let state = if offset_y > 0 {
                ctx.above_block_state
            } else if offset_y < 0 {
                ctx.below_block_state
            } else {
                ctx.block_state
            };
            match_block_state(state, block, prop_start, prop_len)
        }
        CondNode::LocationCheckBiome {
            biome_start,
            biome_len,
        } => {
            let Some(cur) = ctx
                .biome_name
                .map(|b| b.strip_prefix("minecraft:").unwrap_or(b))
            else {
                return false;
            };
            let s = usize::from(biome_start);
            let e = s + usize::from(biome_len);
            data_0::BIOME_REFS
                .get(s..e)
                .is_some_and(|bs| bs.contains(&cur))
        }
        CondNode::EntityOnFire => ctx.entity_on_fire,
        CondNode::EntitySmeltsLoot => ctx.attacker_smelts_loot,
        CondNode::AttackerSkeleton => ctx.attacker_is_skeleton,
        CondNode::EntitySheepColor(col) => {
            !ctx.sheep_sheared && ctx.sheep_color.map(local_name) == Some(col)
        }
        CondNode::EntityVariant(var) => ctx.entity_variant.map(local_name) == Some(var),
        CondNode::EntityType(et) => {
            ctx.entity_type
                .map(|t| t.strip_prefix("minecraft:").unwrap_or(t))
                == Some(et)
        }
        CondNode::EntityVehicle(vt) => {
            ctx.entity_is_baby && ctx.entity_vehicle.map(local_name) == Some(vt)
        }
        CondNode::CubeMobSizeEq1 => ctx.cube_mob_size == 1,
        CondNode::CubeMobSizeGe2 => ctx.cube_mob_size >= 2,
        CondNode::FishingOpenWater => ctx.in_open_water,
        CondNode::RaiderCaptain => ctx.raider_is_captain,
        CondNode::DamageFireballProjectile => ctx.damage_is_fireball_projectile,
        CondNode::DamageByFrog(fv) => match ctx.damage_frog_variant {
            Some(actual) => fv == "any" || local_name(actual) == fv,
            None => false,
        },
        CondNode::DamageLightning => ctx.damage_is_lightning,
    }
}

fn bonus_count<R: LootRng + ?Sized>(
    formula: BonusFormula,
    count: u32,
    level: u8,
    extra: u8,
    param: f32,
    rng: &mut R,
) -> u32 {
    let level = u32::from(level);
    match formula {
        BonusFormula::OreDrops if level > 0 => count.saturating_mul(rng.next_int(level + 2).max(1)),
        BonusFormula::OreDrops => count,
        BonusFormula::BinomialWithBonusCount => {
            let successes = (0..level + u32::from(extra))
                .filter(|_| rng.next_f32() < param)
                .count();
            count.saturating_add(successes as u32)
        }
        BonusFormula::UniformBonusCount => {
            let bound = level.saturating_mul(param as u32).saturating_add(1);
            count.saturating_add(rng.next_int(bound))
        }
    }
}

fn apply_modifiers<R: LootRng + ?Sized>(
    mod_start: u16,
    mod_len: u8,
    drops: &mut Vec<LootDrop>,
    ctx: &LootContext,
    rng: &mut R,
) {
    let s = usize::from(mod_start);
    let e = s + usize::from(mod_len);
    let Some(mods) = MODIFIERS.get(s..e) else {
        return;
    };
    // Conditions and random rolls are evaluated for each emitted stack,
    // including stacks from a referenced table or a slot range.
    if mods.is_empty() {
        return;
    }
    let mut processed = Vec::with_capacity(drops.len().min(MAX_LOOT_STACKS));
    for mut drop in drops.drain(..) {
        if processed.len() >= MAX_LOOT_STACKS {
            break;
        }
        // Keep counts wide through all functions (including limit_count and
        // explosion_decay). Fortune 255 can yield 256 items from a single ore.
        let mut amount = i32::from(drop.count);
        for &m in mods {
            let cond = match m {
                ModNode::SetCount { cond, .. }
                | ModNode::ApplyBonus { cond, .. }
                | ModNode::EnchantedCountIncrease { cond, .. }
                | ModNode::ExplosionDecay { cond }
                | ModNode::FurnaceSmelt { cond }
                | ModNode::SetPotion { cond, .. }
                | ModNode::SetDamage { cond, .. }
                | ModNode::LimitCount { cond, .. }
                | ModNode::EnchantRandomly { cond, .. }
                | ModNode::EnchantWithLevels { cond, .. }
                | ModNode::SetEnchantments { cond, .. }
                | ModNode::SetStewEffect { cond, .. }
                | ModNode::SetOminousBottleAmplifier { cond, .. }
                | ModNode::SetInstrument { cond, .. }
                | ModNode::SetName { cond, .. }
                | ModNode::CopyState { cond, .. }
                | ModNode::CopyComponents { cond }
                | ModNode::SetComponents { cond, .. }
                | ModNode::ExplorationMap { cond, .. }
                | ModNode::Filtered { cond } => cond,
            };
            if !eval_cond(cond, ctx, rng) {
                continue;
            }
            match m {
                ModNode::SetCount { count, add, .. } => {
                    let v = sample_num_int(count, rng);
                    if add {
                        amount = amount.saturating_add(v).clamp(0, 65535);
                    } else {
                        amount = v.clamp(0, 65535);
                    }
                }
                ModNode::ApplyBonus {
                    enchantment,
                    formula,
                    extra,
                    param,
                    ..
                } => {
                    if ctx.tool.is_none() {
                        continue;
                    }
                    let level = ctx.tool_enchantment_level(EnchantmentId(enchantment));
                    let count = bonus_count(formula, amount as u32, level, extra, param, rng);
                    amount = count.min(65535) as i32;
                }
                ModNode::EnchantedCountIncrease {
                    enchantment,
                    min,
                    max,
                    limit,
                    ..
                } => {
                    let lvl = ctx.enchantment_level(EnchantmentId(enchantment));
                    if lvl > 0 {
                        let extra = (min + rng.next_f32() * (max - min)) * f32::from(lvl);
                        let mut next = amount.saturating_add(extra.round() as i32);
                        if limit > 0 {
                            next = next.min(i32::from(limit));
                        }
                        amount = next.clamp(0, 65535);
                    }
                }
                ModNode::ExplosionDecay { .. } => {
                    if let Some(radius) = ctx.explosion_radius
                        && radius > 0.0
                    {
                        let p = 1.0 / radius;
                        let mut kept = 0;
                        for _ in 0..amount {
                            if rng.next_f32() <= p {
                                kept += 1;
                            }
                        }
                        amount = kept;
                    }
                }
                ModNode::FurnaceSmelt { .. } => {
                    if let Some(smelt) = find_smelting(drop.item) {
                        drop.item = VanillaItemId(u32::from(smelt.result_item));
                    }
                }
                ModNode::SetPotion { potion, .. } => {
                    drop.potion = Some(PotionId(potion));
                }
                ModNode::SetDamage { min, max, .. } => {
                    let max_dmg = items::max_damage(drop.item);
                    if max_dmg > 0 {
                        let frac = if max <= min {
                            min
                        } else {
                            min + rng.next_f32() * (max - min)
                        };
                        drop.damage =
                            (f32::from(max_dmg) * (1.0 - frac.clamp(0.0, 1.0))).floor() as u16;
                    }
                }
                ModNode::LimitCount { min, max, .. } => {
                    let mut c = amount;
                    if let Some(mn) = min {
                        c = c.max(mn);
                    }
                    if let Some(mx) = max {
                        c = c.min(mx);
                    }
                    amount = c.clamp(0, 65535);
                }
                ModNode::EnchantRandomly {
                    opt_start,
                    opt_len,
                    random_loot_tag,
                    ..
                } => {
                    let is_book = items::item_name(drop.item) == Some("book");
                    let mut candidates: Vec<EnchantmentId> = Vec::new();
                    if random_loot_tag {
                        for meta in &ENCHANTMENTS {
                            if meta.on_random_loot
                                && (is_book || item_supports_enchantment(drop.item, meta.id))
                            {
                                candidates.push(meta.id);
                            }
                        }
                    } else {
                        let os = usize::from(opt_start);
                        let oe = os + usize::from(opt_len);
                        if let Some(opts) = data_0::ENCH_OPTS.get(os..oe) {
                            for &eid in opts {
                                let id = EnchantmentId(eid);
                                if is_book || item_supports_enchantment(drop.item, id) {
                                    candidates.push(id);
                                }
                            }
                        }
                    }
                    if !candidates.is_empty() {
                        let pick = candidates[rng.next_int(candidates.len() as u32) as usize];
                        if let Some(meta) = pick.meta() {
                            let lvl = rng.next_int_range(1, i32::from(meta.max_level)) as u8;
                            drop.enchantments.push((pick, lvl));
                            if is_book && let Some(eb) = items::item_from_name("enchanted_book") {
                                drop.item = eb;
                            }
                        }
                    }
                }
                ModNode::EnchantWithLevels {
                    min_lvl, max_lvl, ..
                } => {
                    let lvl = rng.next_int_range(i32::from(min_lvl), i32::from(max_lvl)) as u32;
                    let seed = rng.next_u64() as i64;
                    let is_book = items::item_name(drop.item) == Some("book");
                    let chosen = select_enchantments(seed, drop.item, lvl, true);
                    drop.enchantments.extend(chosen);
                    if is_book
                        && !drop.enchantments.is_empty()
                        && let Some(eb) = items::item_from_name("enchanted_book")
                    {
                        drop.item = eb;
                    }
                }
                ModNode::SetEnchantments { start, len, .. } => {
                    let es = usize::from(start);
                    let ee = es + usize::from(len);
                    if let Some(slice) = data_0::SET_ENCHS.get(es..ee) {
                        for &(eid, lvl) in slice {
                            drop.enchantments.push((EnchantmentId(eid), lvl));
                        }
                    }
                }
                ModNode::SetStewEffect { start, len, .. } => {
                    let ss = usize::from(start);
                    let se = ss + usize::from(len);
                    if let Some(slice) = data_0::STEW_EFFECTS.get(ss..se)
                        && !slice.is_empty()
                    {
                        let (eid, mn, mx) = slice[rng.next_int(slice.len() as u32) as usize];
                        let duration = rng.next_int_range(i32::from(mn), i32::from(mx)) as u16;
                        let dur = if matches!(
                            EffectId(eid),
                            EffectId::INSTANT_HEALTH | EffectId::INSTANT_DAMAGE
                        ) {
                            duration
                        } else {
                            duration * 20
                        };
                        drop.stew_effect = Some((EffectId(eid), dur));
                    }
                }
                ModNode::SetOminousBottleAmplifier { min, max, .. } => {
                    let amp = rng.next_int_range(i32::from(min), i32::from(max)) as u8;
                    drop.ominous_amplifier = Some(amp);
                }
                ModNode::SetInstrument { tag, .. } => {
                    drop.instrument_tag = Some(tag);
                }
                ModNode::SetName { name, .. } => {
                    drop.custom_name = Some(name);
                }
                ModNode::SetComponents {
                    trim_pattern,
                    trim_material,
                    ..
                } => {
                    if !trim_pattern.is_empty() && !trim_material.is_empty() {
                        drop.trim = Some((trim_pattern, trim_material));
                    }
                }
                ModNode::ExplorationMap {
                    destination,
                    decoration,
                    ..
                } => {
                    if !ctx.suppress_exploration_maps {
                        if let Some(fmap) = items::item_from_name("filled_map") {
                            drop.item = fmap;
                        }
                        drop.exploration_map = Some((destination, decoration));
                    }
                }
                ModNode::CopyState { block, .. } => {
                    if let Some(bs) = ctx.block_state
                        && state_to_block(bs) == Some(BlockId(block))
                    {
                        let block_name = block_meta(BlockId(block)).map_or("", |m| m.name);
                        let mut copied: Vec<(&'static str, &'static str)> = Vec::new();
                        if matches!(block_name, "bee_nest" | "beehive") {
                            if let Some(val) = get_property(bs, "honey_level") {
                                copied.push(("honey_level", val));
                            }
                        } else if block_name.ends_with("copper_golem_statue") {
                            if let Some(val) = get_property(bs, "copper_golem_pose") {
                                copied.push(("copper_golem_pose", val));
                            }
                        } else if let Some(pairs) = unpack_properties(bs) {
                            copied = pairs;
                        }
                        for (k, v) in copied {
                            if let Some(existing) = drop
                                .block_state_properties
                                .iter_mut()
                                .find(|(ek, _)| *ek == k)
                            {
                                existing.1 = v;
                            } else {
                                drop.block_state_properties.push((k, v));
                            }
                        }
                    }
                }
                ModNode::CopyComponents { .. } => {
                    if let Some(name) = ctx.block_entity_custom_name {
                        drop.custom_name = Some(name);
                        if !drop
                            .copied_components
                            .iter()
                            .any(|(k, _)| k == "minecraft:custom_name")
                        {
                            drop.copied_components
                                .push(("minecraft:custom_name".to_owned(), name.to_owned()));
                        }
                    }
                    for (k, v) in &ctx.block_entity_components {
                        if let Some(existing) =
                            drop.copied_components.iter_mut().find(|(ek, _)| ek == k)
                        {
                            existing.1 = v.clone();
                        } else {
                            drop.copied_components.push((k.clone(), v.clone()));
                        }
                    }
                }
                ModNode::Filtered { .. } => {
                    let passes = ctx.filter_item_predicate_override.unwrap_or_else(|| {
                        drop.exploration_map.is_some()
                            || items::item_name(drop.item) == Some("filled_map")
                    });
                    if !passes {
                        amount = 0;
                    }
                }
            }
        }
        if amount > 0 {
            let max = i32::from(items::max_stack_size(drop.item).max(1));
            while amount > i32::from(u8::MAX) && processed.len() + 1 < MAX_LOOT_STACKS {
                let chunk = (255 / max) * max;
                drop.count = chunk as u8;
                processed.push(drop.clone());
                amount -= chunk;
            }
            drop.count = amount.min(255) as u8;
            processed.push(drop);
        }
    }
    *drops = processed;
}

enum ResolvedChoice {
    Item {
        item: VanillaItemId,
        weight: i32,
        mod_start: u16,
        mod_len: u8,
    },
    Empty {
        weight: i32,
    },
    LootTable {
        table_id: u16,
        weight: i32,
        mod_start: u16,
        mod_len: u8,
    },
    InlineLootTable {
        inline_id: u16,
        weight: i32,
        mod_start: u16,
        mod_len: u8,
    },
    Slots {
        start: u16,
        len: u16,
        weight: i32,
        mod_start: u16,
        mod_len: u8,
    },
    Tag {
        items: &'static [u16],
    },
    Dynamic {
        weight: i32,
    },
}

impl ResolvedChoice {
    fn weight(&self) -> u32 {
        match *self {
            Self::Tag { .. } => 1,
            Self::Item { weight, .. }
            | Self::Empty { weight }
            | Self::LootTable { weight, .. }
            | Self::InlineLootTable { weight, .. }
            | Self::Slots { weight, .. }
            | Self::Dynamic { weight } => weight.max(0) as u32,
        }
    }
}

fn expand_entry<R: LootRng + ?Sized>(
    entry: &EntryNode,
    ctx: &LootContext,
    rng: &mut R,
    out: &mut Vec<ResolvedChoice>,
    depth: usize,
    budget: &mut usize,
) -> bool {
    if depth >= MAX_LOOT_DEPTH || *budget == 0 {
        return false;
    }
    *budget -= 1;
    match *entry {
        EntryNode::EntryGroup { children, cond }
        | EntryNode::SequentialEntry { children, cond } => {
            if !eval_cond(cond, ctx, rng) {
                return false;
            }
            for child in children {
                if *budget == 0 {
                    return false;
                }
                if !expand_entry(child, ctx, rng, out, depth + 1, budget)
                    && matches!(entry, EntryNode::SequentialEntry { .. })
                {
                    return false;
                }
            }
            true
        }
        EntryNode::SlotLoot {
            start,
            len,
            weight,
            cond,
            mod_start,
            mod_len,
        } => {
            if !eval_cond(cond, ctx, rng) {
                return false;
            }
            out.push(ResolvedChoice::Slots {
                start,
                len,
                weight: weight.into(),
                mod_start,
                mod_len,
            });
            true
        }
        EntryNode::Item {
            item,
            weight,
            cond,
            mod_start,
            mod_len,
        } => {
            if eval_cond(cond, ctx, rng) {
                out.push(ResolvedChoice::Item {
                    item: VanillaItemId(u32::from(item)),
                    weight: i32::from(weight),
                    mod_start,
                    mod_len,
                });
                true
            } else {
                false
            }
        }
        EntryNode::Alternatives {
            child_start,
            child_len,
            cond,
        } => {
            if !eval_cond(cond, ctx, rng) {
                return false;
            }
            let s = usize::from(child_start);
            let e = s + usize::from(child_len);
            if let Some(children) = ENTRIES.get(s..e) {
                for ch in children {
                    if expand_entry(ch, ctx, rng, out, depth + 1, budget) {
                        return true;
                    }
                }
            }
            false
        }
        EntryNode::Empty { weight, cond } => {
            if eval_cond(cond, ctx, rng) {
                out.push(ResolvedChoice::Empty {
                    weight: i32::from(weight),
                });
                true
            } else {
                false
            }
        }
        EntryNode::LootTable {
            table_id,
            weight,
            quality,
            cond,
            mod_start,
            mod_len,
        } => {
            if eval_cond(cond, ctx, rng) {
                let adj = i32::from(weight)
                    .saturating_add((f32::from(quality) * ctx.luck).floor() as i32);
                if adj > 0 {
                    out.push(ResolvedChoice::LootTable {
                        table_id,
                        weight: adj,
                        mod_start,
                        mod_len,
                    });
                }
                true
            } else {
                false
            }
        }
        EntryNode::InlineLootTable {
            inline_id,
            weight,
            quality,
            cond,
            mod_start,
            mod_len,
        } => {
            if eval_cond(cond, ctx, rng) {
                let adj = i32::from(weight)
                    .saturating_add((f32::from(quality) * ctx.luck).floor() as i32);
                if adj > 0 {
                    out.push(ResolvedChoice::InlineLootTable {
                        inline_id,
                        weight: adj,
                        mod_start,
                        mod_len,
                    });
                }
                true
            } else {
                false
            }
        }
        EntryNode::Tag {
            tag_name,
            expand,
            cond,
        } => {
            if !eval_cond(cond, ctx, rng) {
                return false;
            }
            let Some(items_slice) = tag_items(tag_name) else {
                return false;
            };
            if expand {
                for &iid in items_slice {
                    out.push(ResolvedChoice::Item {
                        item: VanillaItemId(u32::from(iid)),
                        weight: 1,
                        mod_start: 0,
                        mod_len: 0,
                    });
                }
            } else {
                out.push(ResolvedChoice::Tag { items: items_slice });
            }
            !items_slice.is_empty()
        }
        EntryNode::Dynamic { cond, .. } => {
            if eval_cond(cond, ctx, rng) {
                out.push(ResolvedChoice::Dynamic { weight: 1 });
                true
            } else {
                false
            }
        }
    }
}

/// Roll one pool from an authored entry tree, using the same evaluator as the registry.
pub fn evaluate_loot_entries<R: LootRng + ?Sized>(
    entries: &[EntryNode],
    ctx: &LootContext,
    rng: &mut R,
) -> Vec<LootDrop> {
    split_stacks(roll_entries(entries, ctx, rng, 0))
}

fn roll_entries<R: LootRng + ?Sized>(
    entries: &[EntryNode],
    ctx: &LootContext,
    rng: &mut R,
    depth: usize,
) -> Vec<LootDrop> {
    let mut choices = Vec::new();
    let mut budget = 4096;
    for entry in entries {
        if budget == 0 {
            break;
        }
        expand_entry(entry, ctx, rng, &mut choices, 0, &mut budget);
    }
    choices.retain(|c| c.weight() > 0);
    let total = choices
        .iter()
        .map(ResolvedChoice::weight)
        .fold(0u32, u32::saturating_add);
    let mut pick = if choices.len() > 1 {
        rng.next_int(total)
    } else {
        0
    };
    let Some(choice) = choices.into_iter().find(|c| {
        if pick < c.weight() {
            true
        } else {
            pick -= c.weight();
            false
        }
    }) else {
        return Vec::new();
    };
    let mut pool_drops = Vec::new();
    match choice {
        ResolvedChoice::Item {
            item,
            mod_start,
            mod_len,
            ..
        } => {
            pool_drops.push(LootDrop::new(item, 1));
            apply_modifiers(mod_start, mod_len, &mut pool_drops, ctx, rng);
        }
        ResolvedChoice::Empty { .. } => {}
        ResolvedChoice::LootTable {
            table_id,
            mod_start,
            mod_len,
            ..
        } => {
            if let Some(sub) = LOOT_TABLES.get(usize::from(table_id)) {
                eval_pools(
                    sub.pool_start,
                    sub.pool_len,
                    ctx,
                    rng,
                    depth + 1,
                    &mut pool_drops,
                );
                apply_modifiers(sub.mod_start, sub.mod_len, &mut pool_drops, ctx, rng);
            }
            apply_modifiers(mod_start, mod_len, &mut pool_drops, ctx, rng);
        }
        ResolvedChoice::InlineLootTable {
            inline_id,
            mod_start,
            mod_len,
            ..
        } => {
            if let Some(sub) = INLINE_LOOT_TABLES.get(usize::from(inline_id)) {
                eval_pools(
                    sub.pool_start,
                    sub.pool_len,
                    ctx,
                    rng,
                    depth + 1,
                    &mut pool_drops,
                );
            }
            apply_modifiers(mod_start, mod_len, &mut pool_drops, ctx, rng);
        }
        ResolvedChoice::Tag { items } => {
            pool_drops.extend(
                items
                    .iter()
                    .map(|&id| LootDrop::new(VanillaItemId(id.into()), 1)),
            );
        }
        ResolvedChoice::Slots {
            start,
            len,
            mod_start,
            mod_len,
            ..
        } => {
            pool_drops.extend(
                ctx.slots
                    .iter()
                    .skip(usize::from(start))
                    .take(usize::from(len).min(256))
                    .flatten()
                    .cloned(),
            );
            apply_modifiers(mod_start, mod_len, &mut pool_drops, ctx, rng);
        }
        ResolvedChoice::Dynamic { .. } => {
            pool_drops.extend(ctx.dynamic_contents.iter().take(256).cloned());
        }
    }

    pool_drops
}

fn split_stacks(drops: Vec<LootDrop>) -> Vec<LootDrop> {
    let mut result = Vec::new();
    for mut drop in drops {
        if drop.item == VanillaItemId::AIR || !drop.item.is_valid() || drop.count == 0 {
            continue;
        }
        let max = items::max_stack_size(drop.item).max(1);
        while drop.count > max {
            if result.len() >= MAX_LOOT_STACKS {
                return result;
            }
            drop.count -= max;
            result.push(LootDrop {
                count: max,
                ..drop.clone()
            });
        }
        if result.len() >= MAX_LOOT_STACKS {
            return result;
        }
        result.push(drop);
    }
    result
}

fn eval_pools<R: LootRng + ?Sized>(
    pool_start: u16,
    pool_len: u8,
    ctx: &LootContext,
    rng: &mut R,
    depth: usize,
    out: &mut Vec<LootDrop>,
) {
    if depth >= MAX_LOOT_DEPTH {
        return;
    }
    let ps = usize::from(pool_start);
    let pe = ps + usize::from(pool_len);
    let Some(pool_slice) = POOLS.get(ps..pe) else {
        return;
    };

    for pool in pool_slice {
        if !eval_cond(pool.cond, ctx, rng) {
            continue;
        }
        let rolls = sample_num_int(pool.rolls, rng).max(0);
        if rolls == 0 {
            continue;
        }
        let es = usize::from(pool.entry_start);
        let ee = es + usize::from(pool.entry_len);
        let Some(entry_slice) = ENTRIES.get(es..ee) else {
            continue;
        };

        for _ in 0..rolls {
            let mut pool_drops = roll_entries(entry_slice, ctx, rng, depth);
            apply_modifiers(pool.mod_start, pool.mod_len, &mut pool_drops, ctx, rng);
            out.extend(
                pool_drops
                    .into_iter()
                    .take(MAX_LOOT_STACKS.saturating_sub(out.len())),
            );
            if out.len() >= MAX_LOOT_STACKS {
                return;
            }
        }
    }
}

pub fn evaluate_loot_table<R: LootRng + ?Sized>(
    table: LootTableId,
    ctx: &LootContext,
    rng: &mut R,
) -> Vec<LootDrop> {
    let Some(data) = table.data() else {
        return Vec::new();
    };
    let mut drops = Vec::new();
    eval_pools(data.pool_start, data.pool_len, ctx, rng, 0, &mut drops);
    apply_modifiers(data.mod_start, data.mod_len, &mut drops, ctx, rng);
    split_stacks(drops)
}

pub fn evaluate_loot_table_by_name<R: LootRng + ?Sized>(
    name: &str,
    ctx: &LootContext,
    rng: &mut R,
) -> Option<Vec<LootDrop>> {
    let id = loot_table_by_name(name)?;
    Some(evaluate_loot_table(id, ctx, rng))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survival_composites_slots_and_bonus_boundaries() -> Result<(), String> {
        const FAIL: EntryNode = EntryNode::Empty {
            weight: 1,
            cond: u16::MAX - 1,
        };
        const SLOTS: EntryNode = EntryNode::SlotLoot {
            start: 1,
            len: 3,
            weight: 1,
            cond: u16::MAX,
            mod_start: 0,
            mod_len: 0,
        };
        let stone = items::item_from_name("stone").ok_or("stone")?;
        let mut named = LootDrop::new(stone, 3);
        named.custom_name = Some("kept");
        let ctx = LootContext {
            slots: vec![Some(LootDrop::new(stone, 2)), None, Some(named.clone())],
            ..Default::default()
        };
        let mut rng = SplitMixLootRng::new(3);
        for (entry, expected) in [
            (
                EntryNode::EntryGroup {
                    children: &[FAIL, SLOTS],
                    cond: u16::MAX,
                },
                vec![named.clone()],
            ),
            (
                EntryNode::SequentialEntry {
                    children: &[FAIL, SLOTS],
                    cond: u16::MAX,
                },
                vec![],
            ),
            (
                EntryNode::SequentialEntry {
                    children: &[SLOTS, FAIL, SLOTS],
                    cond: u16::MAX,
                },
                vec![named],
            ),
        ] {
            assert_eq!(evaluate_loot_entries(&[entry], &ctx, &mut rng), expected);
        }
        struct Max;
        impl LootRng for Max {
            fn next_u64(&mut self) -> u64 {
                u64::MAX
            }
            fn next_int(&mut self, bound: u32) -> u32 {
                bound - 1
            }
        }
        let extreme = LootContext {
            tool: items::item_from_name("iron_pickaxe"),
            tool_enchantments: vec![(EnchantmentId::FORTUNE, 255)],
            ..Default::default()
        };
        let rolled = evaluate_loot_table_by_name("blocks/diamond_ore", &extreme, &mut Max)
            .ok_or("diamond ore")?;
        assert_eq!(
            rolled.iter().map(|d| d.count).collect::<Vec<_>>(),
            vec![64; 4]
        );
        assert_eq!(
            bonus_count(BonusFormula::OreDrops, 2, 0, 0, 0.0, &mut Max),
            2
        );
        assert_eq!(
            bonus_count(BonusFormula::OreDrops, 2, 3, 0, 0.0, &mut Max),
            8
        );
        assert_eq!(
            bonus_count(BonusFormula::UniformBonusCount, 2, 255, 0, 2.0, &mut Max),
            512
        );
        assert_eq!(
            bonus_count(BonusFormula::BinomialWithBonusCount, 1, 0, 3, 1.0, &mut Max),
            4
        );
        Ok(())
    }

    #[test]
    fn loot_table_count_and_diamond_ore_silk_touch_fortune() -> Result<(), String> {
        assert_eq!(LOOT_TABLES.len(), 1447);

        let diamond_ore_item = items::item_from_name("diamond_ore").ok_or("diamond_ore item")?;
        let diamond_item = items::item_from_name("diamond").ok_or("diamond item")?;
        let iron_pick = items::item_from_name("iron_pickaxe").ok_or("iron_pickaxe")?;

        let mut rng = SplitMixLootRng::new(42);
        let silk_ctx = LootContext {
            tool: Some(iron_pick),
            tool_enchantments: vec![(EnchantmentId::SILK_TOUCH, 1)],
            ..LootContext::default()
        };
        let silk_drops = evaluate_loot_table_by_name("blocks/diamond_ore", &silk_ctx, &mut rng)
            .ok_or("missing diamond_ore table")?;
        assert_eq!(silk_drops.len(), 1);
        assert_eq!(silk_drops[0].item, diamond_ore_item);

        let fortune_ctx = LootContext {
            tool: Some(iron_pick),
            tool_enchantments: vec![(EnchantmentId::FORTUNE, 3)],
            ..LootContext::default()
        };
        let mut max_count = 0_u8;
        for seed in 0..50 {
            let mut r = SplitMixLootRng::new(seed);
            let d = evaluate_loot_table_by_name("blocks/diamond_ore", &fortune_ctx, &mut r)
                .ok_or("diamond_ore")?;
            assert_eq!(d[0].item, diamond_item);
            max_count = max_count.max(d[0].count);
        }
        assert!(max_count >= 2);
        Ok(())
    }

    #[test]
    fn entity_smelt_dungeon_chest_and_piglin_barter_work() -> Result<(), String> {
        let cooked_beef = items::item_from_name("cooked_beef").ok_or("cooked_beef")?;
        let leather = items::item_from_name("leather").ok_or("leather")?;
        let fire_ctx = LootContext {
            entity_on_fire: true,
            looting_level: 3,
            ..LootContext::default()
        };
        let mut got_beef = false;
        let mut max_leather = 0_u8;
        for seed in 1..40 {
            let mut rng = SplitMixLootRng::new(seed);
            let drops = evaluate_loot_table_by_name("entities/cow", &fire_ctx, &mut rng)
                .ok_or("cow table")?;
            for d in drops {
                if d.item == cooked_beef {
                    got_beef = true;
                }
                if d.item == leather {
                    max_leather = max_leather.max(d.count);
                }
            }
        }
        assert!(got_beef);
        assert!(max_leather >= 2);

        let mut chest_rng = SplitMixLootRng::new(999);
        let chest_drops = evaluate_loot_table_by_name(
            "chests/simple_dungeon",
            &LootContext::default(),
            &mut chest_rng,
        )
        .ok_or("simple_dungeon")?;
        assert!(!chest_drops.is_empty());

        let mut barter_rng = SplitMixLootRng::new(777);
        let barter = evaluate_loot_table_by_name(
            "gameplay/piglin_bartering",
            &LootContext::default(),
            &mut barter_rng,
        )
        .ok_or("piglin_bartering")?;
        assert_eq!(barter.len(), 1);
        Ok(())
    }

    #[test]
    fn copy_state_copy_components_and_filtered_modifiers_work() -> Result<(), String> {
        use ironleaf_model::blocks::{block_from_name, default_state, with_property};

        let iron_pick = items::item_from_name("iron_pickaxe").ok_or("iron_pickaxe")?;
        let bee_nest_def = block_from_name("bee_nest")
            .and_then(default_state)
            .ok_or("bee_nest")?;
        let bee_nest_honey =
            with_property(bee_nest_def, "honey_level", "5").ok_or("honey_level")?;
        let ctx = LootContext {
            tool: Some(iron_pick),
            tool_enchantments: vec![(EnchantmentId::SILK_TOUCH, 1)],
            block_state: Some(bee_nest_honey),
            block_entity_components: vec![("minecraft:bees".to_owned(), "2".to_owned())],
            ..LootContext::default()
        };
        let mut rng = SplitMixLootRng::new(11);
        let drops = evaluate_loot_table_by_name("blocks/bee_nest", &ctx, &mut rng)
            .ok_or("blocks/bee_nest")?;
        assert_eq!(drops.len(), 1);
        assert!(
            drops[0]
                .block_state_properties
                .contains(&("honey_level", "5"))
        );
        assert!(
            drops[0]
                .copied_components
                .contains(&("minecraft:bees".to_owned(), "2".to_owned()))
        );

        // Copper golem statue CopyState + CopyComponents
        let statue_def = block_from_name("copper_golem_statue")
            .and_then(default_state)
            .ok_or("copper_golem_statue")?;
        let statue_sitting =
            with_property(statue_def, "copper_golem_pose", "sitting").ok_or("pose")?;
        let statue_ctx = LootContext {
            block_state: Some(statue_sitting),
            block_entity_custom_name: Some("Sir Copper"),
            ..LootContext::default()
        };
        let statue_drops =
            evaluate_loot_table_by_name("blocks/copper_golem_statue", &statue_ctx, &mut rng)
                .ok_or("blocks/copper_golem_statue")?;
        assert_eq!(statue_drops.len(), 1);
        assert!(
            statue_drops[0]
                .block_state_properties
                .contains(&("copper_golem_pose", "sitting"))
        );
        assert_eq!(statue_drops[0].custom_name, Some("Sir Copper"));

        // Filtered on chests/shipwreck_map: passes normally, discarded when exploration map fails
        let pass_drops = evaluate_loot_table_by_name(
            "chests/shipwreck_map",
            &LootContext::default(),
            &mut SplitMixLootRng::new(5),
        )
        .ok_or("shipwreck_map")?;
        let filled_map = items::item_from_name("filled_map").ok_or("filled_map")?;
        assert!(pass_drops.iter().any(|d| d.item == filled_map));

        let fail_ctx = LootContext {
            suppress_exploration_maps: true,
            ..LootContext::default()
        };
        let fail_drops = evaluate_loot_table_by_name(
            "chests/shipwreck_map",
            &fail_ctx,
            &mut SplitMixLootRng::new(5),
        )
        .ok_or("shipwreck_map")?;
        assert!(!fail_drops.iter().any(|d| d.item == filled_map));
        assert!(
            !fail_drops
                .iter()
                .any(|d| { items::item_name(d.item) == Some("buried_treasure_map") })
        );
        Ok(())
    }
}
