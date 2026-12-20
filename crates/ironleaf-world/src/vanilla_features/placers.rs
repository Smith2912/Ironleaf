//! Clean-room MC 26.3 (`70d65961` / `2b0e90a6`) implementations for all 58 `StaticFeature`
//! variants, 10 trunk placers, 12 foliage placers, mangrove root placer, 10 tree decorators,
//! and fallen trees against a bounded `WorldGenRegion`.

use std::sync::OnceLock;

use ironleaf_model::{
    BlockEntityRecord, BlockEntityTypeId, BlockId, BlockPos, FluidId, VanillaBlockState, blocks,
};

use crate::positional_random::coordinate_seed;
use crate::vanilla_noise_defs::{LegacyRandomSource, SimplexNoise, VanillaRandom};
use crate::vanilla_structures::{
    Mirror, ProcessedCell, Rotation, apply_feature_processor_list, decode_template_rle,
    processor_list_from_name, rotate_state, template_bounding_box, template_from_name,
    template_shard_data, template_size, transform_relative_pos,
};

use super::data_features::{
    BLOCK_COLUMNS, ConfiguredFeatureId, ORE_TARGETS, PLACED_REF_LISTS, STATE_LISTS,
    STATIC_FEATURES, StaticFeature, SurfaceDir, TEMPLATE_ENTRIES, WEIGHTED_FEATURE_ENTRIES,
};
use super::data_trees::{
    BlockSetSpec, FALLEN_TREE_CONFIGS, FeatureSizeSpec, FoliagePlacerSpec, MangroveRootPlacerSpec,
    TREE_CONFIGS, TREE_DEC_LISTS, TREE_DECORATORS, TreeConfig, TreeDecoratorSpec, TrunkPlacerSpec,
};
use super::tags_and_bsps::{
    BSP_RULES, BSPS, BlockTagId, FloatDist, NAMED_BSP_ROOTS, StaticBsp, block_in_tag, tag_block_ids,
};
use super::{
    Direction, FeatureEvalContext, HeightmapType, LootTableId, PlacedEntityMeta, SpawnerEntity,
    WorldGenRegion, WorldgenRandom, block_id_list_slice, eval_block_predicate, eval_bsp,
    eval_float_dist, eval_int_dist, eval_rule_test, eval_would_survive, place_placed_ref,
};

#[inline]
fn def_state(name: &str) -> Option<VanillaBlockState> {
    blocks::default_state_by_name(name)
}

#[inline]
fn block_set_contains(state: VanillaBlockState, set: BlockSetSpec) -> bool {
    match set {
        BlockSetSpec::Tag(tag) => block_in_tag(state, tag),
        BlockSetSpec::Blocks { start, len } => {
            let Some(bid) = blocks::state_to_block(state) else {
                return false;
            };
            block_id_list_slice(start, len).contains(&bid.0)
        }
    }
}

#[inline]
fn is_empty_or_water(state: VanillaBlockState) -> bool {
    blocks::is_air(state) || blocks::has_fluid_flag(state)
}

#[inline]
fn is_stone_or_base(state: VanillaBlockState, base: VanillaBlockState, repl: BlockSetSpec) -> bool {
    blocks::state_to_block(state) == blocks::state_to_block(base) || block_set_contains(state, repl)
}

#[inline]
fn is_source_water(state: VanillaBlockState) -> bool {
    matches!(blocks::fluid_at(state), Some((FluidId::WATER, 8, false)))
}

#[inline]
fn is_water_fluid(state: VanillaBlockState) -> bool {
    matches!(
        blocks::fluid_at(state),
        Some((FluidId::WATER | FluidId::FLOWING_WATER, _, _))
    )
}

#[inline]
fn is_lava_fluid(state: VanillaBlockState) -> bool {
    matches!(
        blocks::fluid_at(state),
        Some((FluidId::LAVA | FluidId::FLOWING_LAVA, _, _))
    )
}

#[inline]
fn state_block_name(state: VanillaBlockState) -> Option<&'static str> {
    blocks::state_to_block(state)
        .and_then(blocks::block_meta)
        .map(|m| m.name)
}

/// Exact Java `Util.shuffle(List, RandomSource)` Fisher-Yates order.
fn shuffle_slice<T>(items: &mut [T], rng: &mut WorldgenRandom) {
    let mut i = items.len();
    while i > 1 {
        let swap_to = rng.next_int_bound(i as i32) as usize;
        items.swap(i - 1, swap_to);
        i -= 1;
    }
}

/// 16x16 face coverage test matching Java `Block.isFaceFull(VoxelShape, Direction)`.
fn face_covers_full(shapes: &[u16], dir: Direction) -> bool {
    if shapes.is_empty() {
        return false;
    }
    let mut rows = [0_u16; 16];
    const EPS: f32 = 1e-4;
    for &idx in shapes {
        let Some(b) = blocks::shape_box(idx) else {
            continue;
        };
        let (touches, u0, u1, v0, v1) = match dir {
            Direction::Down => (b.min[1] <= EPS, b.min[0], b.max[0], b.min[2], b.max[2]),
            Direction::Up => (
                b.max[1] >= 1.0 - EPS,
                b.min[0],
                b.max[0],
                b.min[2],
                b.max[2],
            ),
            Direction::North => (b.min[2] <= EPS, b.min[0], b.max[0], b.min[1], b.max[1]),
            Direction::South => (
                b.max[2] >= 1.0 - EPS,
                b.min[0],
                b.max[0],
                b.min[1],
                b.max[1],
            ),
            Direction::West => (b.min[0] <= EPS, b.min[2], b.max[2], b.min[1], b.max[1]),
            Direction::East => (
                b.max[0] >= 1.0 - EPS,
                b.min[2],
                b.max[2],
                b.min[1],
                b.max[1],
            ),
        };
        if !touches {
            continue;
        }
        let x0 = (u0 * 16.0).round().clamp(0.0, 16.0) as usize;
        let x1 = (u1 * 16.0).round().clamp(0.0, 16.0) as usize;
        let y0 = (v0 * 16.0).round().clamp(0.0, 16.0) as usize;
        let y1 = (v1 * 16.0).round().clamp(0.0, 16.0) as usize;
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let mask = if x1 - x0 >= 16 {
            u16::MAX
        } else {
            (((1_u32 << (x1 - x0)) - 1) << x0) as u16
        };
        for row in &mut rows[y0..y1] {
            *row |= mask;
        }
    }
    rows.iter().all(|&r| r == u16::MAX)
}

#[inline]
fn is_collision_shape_full_block(state: VanillaBlockState) -> bool {
    let shapes = blocks::collision_shapes(state);
    if shapes.len() == 1
        && let Some(b) = blocks::shape_box(shapes[0])
    {
        return b.min == [0.0, 0.0, 0.0] && b.max == [1.0, 1.0, 1.0];
    }
    false
}

#[inline]
fn is_face_sturdy(state: VanillaBlockState, dir: Direction) -> bool {
    if block_in_tag(state, BlockTagId::Leaves) {
        return false;
    }
    face_covers_full(blocks::collision_shapes(state), dir)
}

#[inline]
fn is_face_occlusion_full(state: VanillaBlockState, dir: Direction) -> bool {
    if !blocks::is_solid(state)
        || block_in_tag(state, BlockTagId::Leaves)
        || blocks::propagates_skylight(state)
        || blocks::opacity(state) == 0
    {
        return false;
    }
    face_covers_full(blocks::outline_shapes(state), dir)
}

#[inline]
fn is_solid_render(state: VanillaBlockState) -> bool {
    blocks::opacity(state) >= 15
        && !blocks::propagates_skylight(state)
        && is_collision_shape_full_block(state)
}

/// `BlockStateProvider.getOptionalState` semantics (returns `None` when a `RuleBased`
/// provider with `fallback: None` matches no rule).
fn eval_bsp_optional(
    idx: usize,
    region: &dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    pos: [i32; 3],
) -> Option<VanillaBlockState> {
    match BSPS[idx] {
        StaticBsp::NamedRef(id) => {
            eval_bsp_optional(NAMED_BSP_ROOTS[id as usize], region, rng, eval, pos)
        }
        StaticBsp::RuleBased {
            fallback,
            rules_start,
            rules_len,
        } => {
            for &(pred, then_bsp) in &BSP_RULES[rules_start..rules_start + rules_len] {
                if eval_block_predicate(pred, region, eval, pos)
                    && let Some(st) = eval_bsp_optional(then_bsp, region, rng, eval, pos)
                {
                    return Some(st);
                }
            }
            fallback.and_then(|fb| eval_bsp_optional(fb, region, rng, eval, pos))
        }
        _ => Some(eval_bsp(idx, region, rng, eval, pos)),
    }
}

/// Deterministic `java.util.HashSet<BlockPos>` matching OpenJDK bucket layout and iteration order
/// (`BlockPos.hashCode = (y + z * 31) * 31 + x`, `spread = h ^ (h >>> 16)`).
struct JavaBlockPosSet {
    buckets: Vec<Vec<[i32; 3]>>,
    len: usize,
}

impl JavaBlockPosSet {
    fn new() -> Self {
        Self {
            buckets: vec![Vec::new(); 16],
            len: 0,
        }
    }

    #[inline]
    fn java_hash(p: [i32; 3]) -> u32 {
        let h = p[1]
            .wrapping_add(p[2].wrapping_mul(31))
            .wrapping_mul(31)
            .wrapping_add(p[0]) as u32;
        h ^ (h >> 16)
    }

    fn insert(&mut self, p: [i32; 3]) -> bool {
        let cap = self.buckets.len();
        let idx = (Self::java_hash(p) as usize) & (cap - 1);
        if self.buckets[idx].contains(&p) {
            return false;
        }
        self.buckets[idx].push(p);
        self.len += 1;
        if self.len > (cap * 3) / 4 {
            let new_cap = cap * 2;
            let mut new_buckets = vec![Vec::new(); new_cap];
            for bucket in &self.buckets {
                for &item in bucket {
                    let ni = (Self::java_hash(item) as usize) & (new_cap - 1);
                    new_buckets[ni].push(item);
                }
            }
            self.buckets = new_buckets;
        }
        true
    }

    #[inline]
    fn contains(&self, p: &[i32; 3]) -> bool {
        let idx = (Self::java_hash(*p) as usize) & (self.buckets.len() - 1);
        self.buckets[idx].contains(p)
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn iter(&self) -> impl Iterator<Item = [i32; 3]> + '_ {
        self.buckets.iter().flat_map(|b| b.iter().copied())
    }

    fn into_vec(self) -> Vec<[i32; 3]> {
        let mut out = Vec::with_capacity(self.len);
        for bucket in self.buckets {
            out.extend(bucket);
        }
        out
    }

    fn pop_first(&mut self) -> Option<[i32; 3]> {
        for bucket in &mut self.buckets {
            if !bucket.is_empty() {
                self.len -= 1;
                return Some(bucket.remove(0));
            }
        }
        None
    }
}

fn biome_temperature_noise() -> Option<&'static SimplexNoise> {
    static NOISE: OnceLock<Option<SimplexNoise>> = OnceLock::new();
    NOISE
        .get_or_init(|| {
            let mut rng = VanillaRandom::Legacy(LegacyRandomSource::new(1234));
            SimplexNoise::new(&mut rng, true).ok()
        })
        .as_ref()
}

fn frozen_ocean_noises() -> Option<&'static [SimplexNoise; 3]> {
    static NOISES: OnceLock<Option<[SimplexNoise; 3]>> = OnceLock::new();
    NOISES
        .get_or_init(|| {
            let mut rng = VanillaRandom::Legacy(LegacyRandomSource::new(3456));
            let n0 = SimplexNoise::new(&mut rng, true).ok()?;
            let n1 = SimplexNoise::new(&mut rng, true).ok()?;
            let n2 = SimplexNoise::new(&mut rng, true).ok()?;
            Some([n0, n1, n2])
        })
        .as_ref()
}

fn biome_should_freeze(
    region: &dyn WorldGenRegion,
    eval: &FeatureEvalContext,
    pos: [i32; 3],
) -> bool {
    let biome = region.get_biome(pos[0], pos[1], pos[2]);
    let Some(meta) = crate::vanilla_biomes::biome_meta(biome) else {
        return false;
    };
    let mut adjusted_temp = meta.temperature;
    if meta.temperature_modifier == crate::vanilla_biomes::TemperatureModifier::Frozen {
        let fx = f64::from(pos[0]) * 0.05;
        let fz = f64::from(pos[2]) * 0.05;
        let large = frozen_ocean_noises().map_or(0.0, |ns| {
            let v0 = f64::from(ns[0].get_2d(fx * 0.14285715, fz * 0.14285715)) * 1.0;
            let v1 = f64::from(ns[1].get_2d(fx * 0.2857143, fz * 0.2857143)) * 0.5;
            let v2 = f64::from(ns[2].get_2d(fx * 0.5714286, fz * 0.5714286)) * 0.25;
            ((v0 + v1 + v2) as f32 * 7.0) as f64
        });
        let edge = eval.biome_info_noise_2d(f64::from(pos[0]) * 0.2, f64::from(pos[2]) * 0.2);
        if large + edge < 0.3 {
            let small =
                eval.biome_info_noise_2d(f64::from(pos[0]) * 0.09, f64::from(pos[2]) * 0.09);
            if small < 0.8 {
                adjusted_temp = 0.2;
            }
        }
    }
    let snow_level = region.sea_level() + 17;
    let temp = if pos[1] > snow_level {
        let v = biome_temperature_noise().map_or(0.0, |n| {
            n.get_2d(
                f64::from(pos[0] as f32 / 8.0),
                f64::from(pos[2] as f32 / 8.0),
            ) * 8.0
        });
        adjusted_temp - (v + (pos[1] - snow_level) as f32) * 0.05 / 40.0
    } else {
        adjusted_temp
    };
    if temp >= 0.15 {
        return false;
    }
    if pos[1] < region.min_y() || pos[1] > region.max_y() {
        return false;
    }
    is_source_water(region.get_block(pos[0], pos[1], pos[2]))
}

pub(crate) fn place_configured_feature(
    id: ConfiguredFeatureId,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
) -> bool {
    let idx = data_root_idx(id);
    place_static_feature(idx, region, rng, eval, origin)
}

#[inline]
fn data_root_idx(id: ConfiguredFeatureId) -> usize {
    super::data_features::CONFIGURED_FEATURE_ROOTS[id as usize]
}

pub(crate) fn place_static_feature(
    idx: usize,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
) -> bool {
    let feat = STATIC_FEATURES[idx];
    match feat {
        StaticFeature::NoOp => true,
        StaticFeature::Bamboo { probability } => place_bamboo(region, rng, origin, probability),
        StaticFeature::BlockBlob {
            state,
            can_place_on,
        } => place_block_blob(region, rng, eval, origin, state, can_place_on),
        StaticFeature::BlockColumn {
            direction,
            allowed_placement,
            prioritize_tip,
            layers_start,
            layers_len,
        } => place_block_column(
            region,
            rng,
            eval,
            origin,
            direction,
            allowed_placement,
            prioritize_tip,
            layers_start,
            layers_len,
        ),
        StaticFeature::BlockPile { state_provider } => {
            place_block_pile(region, rng, eval, origin, state_provider)
        }
        StaticFeature::BlueIce => place_blue_ice(region, rng, origin),
        StaticFeature::BonusChest => place_bonus_chest(region, rng, origin),
        StaticFeature::ChorusPlant => place_chorus_plant(region, rng, origin),
        StaticFeature::CoralClaw { decor_feature } => {
            place_coral_claw(region, rng, eval, origin, Some(decor_feature))
        }
        StaticFeature::CoralClawSimple => place_coral_claw(region, rng, eval, origin, None),
        StaticFeature::CoralTree { decor_feature } => {
            place_coral_tree(region, rng, eval, origin, Some(decor_feature))
        }
        StaticFeature::CoralTreeSimple => place_coral_tree(region, rng, eval, origin, None),
        StaticFeature::DeltaFeature {
            contents,
            rim,
            size,
            rim_size,
        } => place_delta(region, rng, origin, contents, rim, size, rim_size),
        StaticFeature::Disk {
            state_provider,
            target,
            radius,
            half_height,
        } => place_disk(
            region,
            rng,
            eval,
            origin,
            state_provider,
            target,
            radius,
            half_height,
        ),
        StaticFeature::EndGateway { exact, exit } => place_end_gateway(region, origin, exact, exit),
        StaticFeature::EndIsland => place_end_island(region, rng, origin),
        StaticFeature::EndPlatform => place_end_platform(region, origin),
        StaticFeature::EndPodium { active } => place_end_podium(region, origin, active),
        StaticFeature::EndSpike => place_end_spike(region, rng, origin),
        StaticFeature::FallenTree(tree_idx) => {
            place_fallen_tree(region, rng, eval, origin, tree_idx)
        }
        StaticFeature::Fossil {
            fossil_start,
            fossil_len,
            max_empty_corners,
            is_diamond,
            ..
        } => place_fossil(
            region,
            rng,
            origin,
            fossil_start,
            fossil_len,
            max_empty_corners,
            is_diamond,
        ),
        StaticFeature::FreezeTopLayer => place_freeze_top_layer(region, origin),
        StaticFeature::Geode {
            filling,
            inner,
            alt_inner,
            middle,
            outer,
            inner_place_start,
            inner_place_len,
            cannot_replace,
            invalid_blocks,
            filling_r,
            inner_r,
            middle_r,
            outer_r,
            crack_chance,
            base_crack,
            crack_off,
            potential_chance,
            alt_layer0_chance,
            req_alt,
            outer_wall_dist,
            dist_points,
            point_offset,
            min_gen_off,
            max_gen_off,
            noise_mult,
            invalid_thresh,
        } => place_geode(
            region,
            rng,
            eval,
            origin,
            GeodeParams {
                filling,
                inner,
                alt_inner,
                middle,
                outer,
                inner_place_start,
                inner_place_len,
                cannot_replace,
                invalid_blocks,
                filling_r,
                inner_r,
                middle_r,
                outer_r,
                crack_chance,
                base_crack,
                crack_off,
                potential_chance,
                alt_layer0_chance,
                req_alt,
                outer_wall_dist,
                dist_points,
                point_offset,
                min_gen_off,
                max_gen_off,
                noise_mult,
                invalid_thresh,
            },
        ),
        StaticFeature::HugeBrownMushroom {
            cap_provider,
            stem_provider,
            foliage_radius,
            can_place_on,
        } => place_huge_mushroom(
            region,
            rng,
            eval,
            origin,
            cap_provider,
            stem_provider,
            foliage_radius,
            can_place_on,
            false,
        ),
        StaticFeature::HugeRedMushroom {
            cap_provider,
            stem_provider,
            foliage_radius,
            can_place_on,
        } => place_huge_mushroom(
            region,
            rng,
            eval,
            origin,
            cap_provider,
            stem_provider,
            foliage_radius,
            can_place_on,
            true,
        ),
        StaticFeature::HugeFungus {
            valid_base,
            stem,
            hat,
            decor,
            replaceable,
            planted,
        } => place_huge_fungus(
            region,
            rng,
            eval,
            origin,
            valid_base,
            stem,
            hat,
            decor,
            replaceable,
            planted,
        ),
        StaticFeature::Iceberg { state } => place_iceberg(region, rng, origin, state),
        StaticFeature::Lake {
            fluid,
            barrier,
            can_place_feature,
            can_replace_air_or_fluid,
            can_replace_barrier,
        } => place_lake(
            region,
            rng,
            eval,
            origin,
            fluid,
            barrier,
            can_place_feature,
            can_replace_air_or_fluid,
            can_replace_barrier,
        ),
        StaticFeature::LargeDripstone {
            floor_to_ceiling_search_range,
            column_radius,
            height_scale,
            max_radius_ratio,
            stalactite_bluntness,
            stalagmite_bluntness,
            wind_speed,
            min_radius_for_wind,
            min_bluntness_for_wind,
            replaceable_blocks,
        } => place_large_dripstone(
            region,
            rng,
            origin,
            floor_to_ceiling_search_range,
            column_radius,
            height_scale,
            max_radius_ratio,
            stalactite_bluntness,
            stalagmite_bluntness,
            wind_speed,
            min_radius_for_wind,
            min_bluntness_for_wind,
            replaceable_blocks,
        ),
        StaticFeature::MonsterRoom => place_monster_room(region, rng, origin),
        StaticFeature::MultifaceGrowth {
            block,
            search_range,
            on_floor,
            on_ceiling,
            on_wall,
            spread_chance,
            can_place_on,
        } => place_multiface_growth(
            region,
            rng,
            origin,
            block,
            search_range,
            on_floor,
            on_ceiling,
            on_wall,
            spread_chance,
            can_place_on,
        ),
        StaticFeature::ReplaceBlobs {
            target,
            state,
            radius,
        } => place_replace_blobs(region, rng, origin, target, state, radius),
        StaticFeature::Ore {
            size,
            discard_chance_on_air_exposure,
            targets_start,
            targets_len,
        } => {
            let settings = OreSettings {
                size,
                discard_air: discard_chance_on_air_exposure,
                targets_start,
                targets_len,
            };
            if let Some(window) = region.staged_window() {
                place_ore(window, rng, origin, settings, false)
            } else {
                place_ore(region, rng, origin, settings, false)
            }
        }
        StaticFeature::ScatteredOre {
            size,
            discard_chance_on_air_exposure,
            targets_start,
            targets_len,
        } => place_ore(
            region,
            rng,
            origin,
            OreSettings {
                size,
                discard_air: discard_chance_on_air_exposure,
                targets_start,
                targets_len,
            },
            true,
        ),
        StaticFeature::Overlay { start, len } => {
            let mut any = false;
            for &pr in &PLACED_REF_LISTS[start..start + len] {
                if place_placed_ref(pr, region, rng, eval, origin) {
                    any = true;
                }
            }
            any
        }
        StaticFeature::Sequence { start, len } => {
            let mut placed = false;
            for &pr in &PLACED_REF_LISTS[start..start + len] {
                if place_placed_ref(pr, region, rng, eval, origin) {
                    placed = true;
                } else {
                    break;
                }
            }
            placed
        }
        StaticFeature::ProjectedRandomPatchySquare {
            block,
            project_through,
            size,
            max_projection_height,
        } => place_projected_patch(
            region,
            rng,
            eval,
            origin,
            block,
            project_through,
            size,
            max_projection_height,
        ),
        StaticFeature::RandomBooleanSelector {
            feature_true,
            feature_false,
        } => {
            let target = if rng.next_bool() {
                feature_true
            } else {
                feature_false
            };
            place_placed_ref(target, region, rng, eval, origin)
        }
        StaticFeature::RandomNeighborSpread {
            block,
            accepted_start,
            accepted_len,
            can_replace,
            attempts,
            xz_offset,
            y_offset,
        } => place_random_neighbor_spread(
            region,
            rng,
            eval,
            origin,
            block,
            accepted_start,
            accepted_len,
            can_replace,
            attempts,
            xz_offset,
            y_offset,
        ),
        StaticFeature::RandomSelector {
            start,
            len,
            default_feature,
        } => {
            for entry in &WEIGHTED_FEATURE_ENTRIES[start..start + len] {
                if rng.next_float() < entry.chance {
                    return place_placed_ref(entry.feature, region, rng, eval, origin);
                }
            }
            place_placed_ref(default_feature, region, rng, eval, origin)
        }
        StaticFeature::RootSystem {
            feature,
            req_v_space,
            level_test_dist,
            max_level_dev,
            root_radius,
            root_replaceable,
            root_provider,
            root_attempts,
            root_col_max_h,
            hang_radius,
            hang_v_span,
            hang_provider,
            hang_attempts,
            allowed_v_water,
            allowed_tree_pos,
        } => place_root_system(
            region,
            rng,
            eval,
            origin,
            feature,
            req_v_space,
            level_test_dist,
            max_level_dev,
            root_radius,
            root_replaceable,
            root_provider,
            root_attempts,
            root_col_max_h,
            hang_radius,
            hang_v_span,
            hang_provider,
            hang_attempts,
            allowed_v_water,
            allowed_tree_pos,
        ),
        StaticFeature::SculkPatch {
            charge_count,
            amount_per_charge,
            spread_attempts,
            growth_rounds,
            spread_rounds,
        } => place_sculk_patch(
            region,
            rng,
            origin,
            charge_count,
            amount_per_charge,
            spread_attempts,
            growth_rounds,
            spread_rounds,
        ),
        StaticFeature::SimpleBlock {
            to_place,
            schedule_tick,
        } => place_simple_block(region, rng, eval, origin, to_place, schedule_tick),
        StaticFeature::SimpleRandomSelector { start, len } => {
            if len == 0 {
                return false;
            }
            let pick = rng.next_int_bound(len as i32) as usize;
            place_placed_ref(PLACED_REF_LISTS[start + pick], region, rng, eval, origin)
        }
        StaticFeature::SingleBlockPillar {
            block,
            can_replace,
            direction,
            chance_to_continue,
            cap_feature,
        } => place_single_block_pillar(
            region,
            rng,
            eval,
            origin,
            block,
            can_replace,
            direction,
            chance_to_continue,
            cap_feature,
        ),
        StaticFeature::Speleothem {
            base_block,
            pointed_block,
            replaceable,
        } => place_speleothem(region, rng, origin, base_block, pointed_block, replaceable),
        StaticFeature::SpeleothemCluster {
            base_block,
            pointed_block,
            replaceable,
            floor_to_ceiling_range,
            height,
            radius,
            max_height_diff,
            height_dev,
            layer_thickness,
            density,
            wetness,
            max_dist_chance,
            max_edge_dist,
            max_center_dist,
        } => place_speleothem_cluster(
            region,
            rng,
            origin,
            base_block,
            pointed_block,
            replaceable,
            floor_to_ceiling_range,
            height,
            radius,
            max_height_diff,
            height_dev,
            layer_thickness,
            density,
            wetness,
            max_dist_chance,
            max_edge_dist,
            max_center_dist,
        ),
        StaticFeature::Spike {
            state,
            can_place_on,
            can_replace,
        } => place_spike(region, rng, origin, state, can_place_on, can_replace),
        StaticFeature::SpringFeature {
            state,
            requires_block_below,
            rock_count,
            hole_count,
            valid_blocks,
        } => place_spring(
            region,
            origin,
            state,
            requires_block_below,
            rock_count,
            hole_count,
            valid_blocks,
        ),
        StaticFeature::SteppedColumnCluster {
            block,
            continue_through,
            can_replace,
            cannot_place_on,
            cluster_reach,
            column_count,
            column_reach,
            height,
        } => place_stepped_column_cluster(
            region,
            rng,
            eval,
            origin,
            block,
            continue_through,
            can_replace,
            cannot_place_on,
            cluster_reach,
            column_count,
            column_reach,
            height,
        ),
        StaticFeature::Template {
            start,
            len,
            has_processors,
        } => place_template(region, rng, origin, start, len, has_processors),
        StaticFeature::Tree(tree_idx) => place_tree(region, rng, eval, origin, tree_idx),
        StaticFeature::UnderwaterMagma {
            floor_search_range,
            placement_radius,
            placement_prob,
        } => place_underwater_magma(
            region,
            rng,
            origin,
            floor_search_range,
            placement_radius,
            placement_prob,
        ),
        StaticFeature::VegetationPatch {
            replaceable,
            ground_state,
            vegetation_feature,
            surface,
            depth,
            extra_bottom_chance,
            vertical_range,
            vegetation_chance,
            xz_radius,
            extra_edge_chance,
        } => place_vegetation_patch(
            region,
            rng,
            eval,
            origin,
            replaceable,
            ground_state,
            vegetation_feature,
            surface,
            depth,
            extra_bottom_chance,
            vertical_range,
            vegetation_chance,
            xz_radius,
            extra_edge_chance,
            false,
        ),
        StaticFeature::WaterloggedVegetationPatch {
            replaceable,
            ground_state,
            vegetation_feature,
            surface,
            depth,
            extra_bottom_chance,
            vertical_range,
            vegetation_chance,
            xz_radius,
            extra_edge_chance,
        } => place_vegetation_patch(
            region,
            rng,
            eval,
            origin,
            replaceable,
            ground_state,
            vegetation_feature,
            surface,
            depth,
            extra_bottom_chance,
            vertical_range,
            vegetation_chance,
            xz_radius,
            extra_edge_chance,
            true,
        ),
        StaticFeature::Vines => place_vines(region, rng, origin),
        StaticFeature::VoidStartPlatform => place_void_start_platform(region, origin),
        StaticFeature::WeightedRandomSelector { start, len } => {
            place_weighted_random_selector(region, rng, eval, origin, start, len)
        }
    }
}

// ---------------------------------------------------------------------------
// Simple & Patch Features
// ---------------------------------------------------------------------------

fn place_simple_block(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    to_place: usize,
    schedule_tick: bool,
) -> bool {
    let state = eval_bsp(to_place, region, rng, eval, origin);
    if blocks::is_air(state) {
        return false;
    }
    if !eval_would_survive(state, region, origin[0], origin[1], origin[2]) {
        return false;
    }
    let placed = if blocks::get_property(state, "half").is_some()
        && blocks::get_property(state, "half") == Some("lower")
    {
        let above = region.get_block(origin[0], origin[1] + 1, origin[2]);
        let fits = if state_block_name(state) == Some("tall_seagrass") {
            state_block_name(above) == Some("water")
        } else {
            blocks::is_air(above)
        };
        if !region.in_bounds(origin[0], origin[1] + 1, origin[2]) || !fits {
            return false;
        }
        let ok = region.set_block(origin[0], origin[1], origin[2], state);
        if ok && let Some(upper) = blocks::with_property(state, "half", "upper") {
            let _ = region.set_block(origin[0], origin[1] + 1, origin[2], upper);
        }
        ok
    } else {
        region.set_block(origin[0], origin[1], origin[2], state)
    };
    if placed && schedule_tick {
        region.schedule_tick(origin[0], origin[1], origin[2], state);
    }
    placed
}

fn place_weighted_random_selector(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    start: usize,
    len: usize,
) -> bool {
    let entries = &WEIGHTED_FEATURE_ENTRIES[start..start + len];
    let total: i32 = entries.iter().map(|e| e.weight.max(0)).sum();
    if total <= 0 {
        return false;
    }
    let mut pick = rng.next_int_bound(total);
    for entry in entries {
        pick -= entry.weight.max(0);
        if pick < 0 {
            return place_placed_ref(entry.feature, region, rng, eval, origin);
        }
    }
    false
}

fn place_bamboo(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
    probability: f32,
) -> bool {
    let Some(bamboo) = def_state("bamboo") else {
        return false;
    };
    let Some(bamboo_sapling) = def_state("bamboo_sapling") else {
        return false;
    };
    let Some(podzol) = def_state("podzol") else {
        return false;
    };
    let mut placed = 0_i32;
    let [ox, oy, oz] = origin;
    if blocks::is_air(region.get_block(ox, oy, oz))
        && block_in_tag(region.get_block(ox, oy - 1, oz), BlockTagId::Dirt)
    {
        if rng.next_float() < probability {
            let rad = rng.next_int_bound(4) + 1;
            for x in (ox - rad)..=(ox + rad) {
                for z in (oz - rad)..=(oz + rad) {
                    let dx = x - ox;
                    let dz = z - oz;
                    if dx * dx + dz * dz <= rad * rad {
                        let y = region.get_height(HeightmapType::WorldSurfaceWg, x, z) - 1;
                        if block_in_tag(region.get_block(x, y, z), BlockTagId::Dirt) {
                            let _ = region.set_block(x, y, z, podzol);
                        }
                    }
                }
            }
        }
        let h = rng.next_int_bound(12) + 5;
        let small_leaves = blocks::with_property(bamboo, "leaves", "small").unwrap_or(bamboo);
        let large_leaves = blocks::with_property(bamboo, "leaves", "large").unwrap_or(bamboo);
        let age1 = blocks::with_property(large_leaves, "age", "1").unwrap_or(large_leaves);
        if h == 1 {
            let _ = region.set_block(ox, oy, oz, bamboo_sapling);
        } else {
            for y_off in 0..h {
                let y = oy + y_off;
                if !blocks::is_air(region.get_block(ox, y, oz)) {
                    break;
                }
                let st = if y_off >= h - 2 {
                    age1
                } else if y_off >= h - 3 {
                    small_leaves
                } else {
                    bamboo
                };
                let _ = region.set_block(ox, y, oz, st);
                placed += 1;
            }
        }
    }
    placed > 0
}

fn place_block_blob(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    mut origin: [i32; 3],
    state: VanillaBlockState,
    can_place_on: Option<usize>,
) -> bool {
    let min_y = region.min_y();
    while origin[1] > min_y + 3 {
        let below = [origin[0], origin[1] - 1, origin[2]];
        if !blocks::is_air(region.get_block(below[0], below[1], below[2])) {
            let ok = match can_place_on {
                Some(pred) => eval_block_predicate(pred, region, eval, below),
                None => block_in_tag(
                    region.get_block(below[0], below[1], below[2]),
                    BlockTagId::ForestRockCanPlaceOn,
                ),
            };
            if ok {
                break;
            }
        }
        origin[1] -= 1;
    }
    if origin[1] <= min_y + 3 {
        return false;
    }
    for _ in 0..3 {
        let rx = rng.next_int_bound(2);
        let ry = rng.next_int_bound(2);
        let rz = rng.next_int_bound(2);
        let dist = ((rx + ry + rz) as f32) * 0.333 + 0.5;
        let r2 = dist * dist;
        for x in (origin[0] - rx)..=(origin[0] + rx) {
            for y in (origin[1] - ry)..=(origin[1] + ry) {
                for z in (origin[2] - rz)..=(origin[2] + rz) {
                    let dx = (x - origin[0]) as f32;
                    let dy = (y - origin[1]) as f32;
                    let dz = (z - origin[2]) as f32;
                    if dx * dx + dy * dy + dz * dz <= r2 {
                        let _ = region.set_block(x, y, z, state);
                    }
                }
            }
        }
        origin[0] += -1 + rng.next_int_bound(2);
        origin[1] -= rng.next_int_bound(2);
        origin[2] += -1 + rng.next_int_bound(2);
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn place_block_column(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    direction: Direction,
    allowed_placement: usize,
    prioritize_tip: bool,
    layers_start: usize,
    layers_len: usize,
) -> bool {
    let layers = &BLOCK_COLUMNS[layers_start..layers_start + layers_len];
    let mut heights: Vec<i32> = layers
        .iter()
        .map(|l| eval_int_dist(l.height, rng))
        .collect();
    let total_h: i32 = heights.iter().sum();
    if total_h <= 0 {
        return false;
    }
    let step = direction.step();
    let mut tip = origin;
    let mut allowed_len = 0_i32;
    // Keep one position free beyond the tip. The placement modifiers
    // already validated the origin.
    let mut probe = [
        origin[0] + step[0],
        origin[1] + step[1],
        origin[2] + step[2],
    ];
    for _ in 0..total_h {
        if !eval_block_predicate(allowed_placement, region, eval, probe) {
            break;
        }
        allowed_len += 1;
        probe = [probe[0] + step[0], probe[1] + step[1], probe[2] + step[2]];
    }
    if allowed_len <= 0 {
        return false;
    }
    let mut trim = total_h - allowed_len;
    if trim > 0 {
        if prioritize_tip {
            for h in &mut heights {
                let d = (*h).min(trim);
                *h -= d;
                trim -= d;
            }
        } else {
            for h in heights.iter_mut().rev() {
                let d = (*h).min(trim);
                *h -= d;
                trim -= d;
            }
        }
    }
    let mut placed = false;
    for (lay, &h) in layers.iter().zip(heights.iter()) {
        for _ in 0..h {
            let st = eval_bsp(lay.provider, region, rng, eval, tip);
            if region.set_block(tip[0], tip[1], tip[2], st) {
                placed = true;
            }
            tip = [tip[0] + step[0], tip[1] + step[1], tip[2] + step[2]];
        }
    }
    placed
}

fn place_block_pile(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    state_provider: usize,
) -> bool {
    if origin[1] < region.min_y() + 5 {
        return false;
    }
    let x_rad = 2 + rng.next_int_bound(2);
    let z_rad = 2 + rng.next_int_bound(2);
    for dx in -x_rad..=x_rad {
        for dz in -z_rad..=z_rad {
            for dy in 0..=1 {
                let pos = [origin[0] + dx, origin[1] + dy, origin[2] + dz];
                let d = (dx.abs() + dz.abs()) as f32;
                let chance = if dx.abs() == x_rad || dz.abs() == z_rad {
                    0.02
                } else {
                    1.0 / (1.0 + d * 0.4)
                };
                if rng.next_float() < chance {
                    let cur = region.get_block(pos[0], pos[1], pos[2]);
                    let below = region.get_block(pos[0], pos[1] - 1, pos[2]);
                    if blocks::is_air(cur) && !blocks::is_air(below) && blocks::is_solid(below) {
                        let st = eval_bsp(state_provider, region, rng, eval, pos);
                        let _ = region.set_block(pos[0], pos[1], pos[2], st);
                    }
                }
            }
        }
    }
    true
}

fn place_blue_ice(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
) -> bool {
    if origin[1] > region.sea_level() - 1 {
        return false;
    }
    let Some(blue_ice) = def_state("blue_ice") else {
        return false;
    };
    let Some(packed_ice) = def_state("packed_ice") else {
        return false;
    };
    let Some(ice) = def_state("ice") else {
        return false;
    };
    let Some(water) = def_state("water") else {
        return false;
    };
    let mut found_packed = false;
    for d in Direction::ALL {
        let s = d.step();
        let adj = region.get_block(origin[0] + s[0], origin[1] + s[1], origin[2] + s[2]);
        if adj == packed_ice {
            found_packed = true;
            break;
        }
    }
    if !found_packed && region.get_block(origin[0], origin[1] + 1, origin[2]) != water {
        return false;
    }
    let _ = region.set_block(origin[0], origin[1], origin[2], blue_ice);
    for _ in 0..200 {
        let mut dy = rng.next_int_bound(5) - rng.next_int_bound(6);
        let mut rad = 3_i32;
        if dy < 2 {
            rad += dy / 2;
        }
        if rad < 1 {
            continue;
        }
        let pos = [
            origin[0] + rng.next_int_bound(rad) - rng.next_int_bound(rad),
            origin[1] + dy,
            origin[2] + rng.next_int_bound(rad) - rng.next_int_bound(rad),
        ];
        dy = pos[1];
        let cur = region.get_block(pos[0], dy, pos[2]);
        if !blocks::is_air(cur) && cur != water && cur != packed_ice && cur != ice {
            continue;
        }
        for d in Direction::ALL {
            let s = d.step();
            if region.get_block(pos[0] + s[0], dy + s[1], pos[2] + s[2]) == blue_ice {
                let _ = region.set_block(pos[0], dy, pos[2], blue_ice);
                break;
            }
        }
    }
    true
}

fn place_bonus_chest(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
) -> bool {
    let Some(chest) = def_state("chest") else {
        return false;
    };
    let Some(torch) = def_state("torch") else {
        return false;
    };
    let base_x = (origin[0] >> 4) << 4;
    let base_z = (origin[2] >> 4) << 4;
    let mut xs: Vec<i32> = (base_x..base_x + 16).collect();
    let mut zs: Vec<i32> = (base_z..base_z + 16).collect();
    shuffle_i32(&mut xs, rng);
    shuffle_i32(&mut zs, rng);
    for &x in &xs {
        for &z in &zs {
            let y = region.get_height(HeightmapType::MotionBlockingNoLeaves, x, z);
            let cur = region.get_block(x, y, z);
            if blocks::is_air(cur) || !blocks::blocks_motion(cur) {
                let _ = region.set_block(x, y, z, chest);
                let loot_seed = rng.next_long();
                region.set_loot_chest(x, y, z, LootTableId::SpawnBonusChest, loot_seed);
                for d in Direction::HORIZONTAL {
                    let s = d.step();
                    let tx = x + s[0];
                    let tz = z + s[2];
                    if blocks::is_air(region.get_block(tx, y, tz))
                        && blocks::is_solid(region.get_block(tx, y - 1, tz))
                    {
                        let _ = region.set_block(tx, y, tz, torch);
                    }
                }
                return true;
            }
        }
    }
    false
}

fn shuffle_i32(items: &mut [i32], rng: &mut WorldgenRandom) {
    for i in (1..items.len()).rev() {
        let j = rng.next_int_bound((i + 1) as i32) as usize;
        items.swap(i, j);
    }
}

fn place_chorus_plant(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
) -> bool {
    let Some(plant) = def_state("chorus_plant") else {
        return false;
    };
    let Some(flower) = def_state("chorus_flower") else {
        return false;
    };
    if !blocks::is_air(region.get_block(origin[0], origin[1], origin[2]))
        || !block_in_tag(
            region.get_block(origin[0], origin[1] - 1, origin[2]),
            BlockTagId::SupportsChorusPlant,
        )
    {
        return false;
    }
    let _ = region.set_block(origin[0], origin[1], origin[2], plant);
    grow_chorus_recursive(region, rng, origin, origin, plant, flower, 8, 0);
    true
}

#[allow(clippy::too_many_arguments)]
fn grow_chorus_recursive(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    pos: [i32; 3],
    origin: [i32; 3],
    plant: VanillaBlockState,
    flower: VanillaBlockState,
    max_horiz_dist: i32,
    depth: i32,
) {
    let mut height = rng.next_int_bound(4) + 1;
    if depth == 0 {
        height += 1;
    }
    let mut cur_y = pos[1];
    for i in 0..height {
        let p = [pos[0], pos[1] + i + 1, pos[2]];
        if !blocks::is_air(region.get_block(p[0], p[1], p[2])) {
            return;
        }
        let _ = region.set_block(p[0], p[1], p[2], plant);
        cur_y = p[1];
    }
    let mut branched = false;
    if depth < 4 {
        let mut branches = rng.next_int_bound(4);
        if depth == 0 {
            branches += 1;
        }
        for _ in 0..branches {
            let dir = Direction::random_horizontal(rng);
            let s = dir.step();
            let np = [pos[0] + s[0], cur_y + 1, pos[2] + s[2]];
            if (np[0] - origin[0]).abs() < max_horiz_dist
                && (np[2] - origin[2]).abs() < max_horiz_dist
                && blocks::is_air(region.get_block(np[0], np[1] - 1, np[2]))
                && blocks::is_air(region.get_block(np[0], np[1], np[2]))
            {
                branched = true;
                let _ = region.set_block(np[0], np[1] - 1, np[2], plant);
                let _ = region.set_block(np[0], np[1], np[2], plant);
                grow_chorus_recursive(
                    region,
                    rng,
                    np,
                    origin,
                    plant,
                    flower,
                    max_horiz_dist,
                    depth + 1,
                );
            }
        }
    }
    if !branched {
        let aged = blocks::with_property(flower, "age", "5").unwrap_or(flower);
        let _ = region.set_block(pos[0], cur_y, pos[2], aged);
    }
}

fn place_coral_claw(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    decor: Option<super::data_placed::PlacedRef>,
) -> bool {
    let coral = coral_block_pick(rng);
    let Some(coral) = coral else { return false };
    let place_at = |r: &mut dyn WorldGenRegion,
                    rng: &mut WorldgenRandom,
                    ev: &mut FeatureEvalContext,
                    p: [i32; 3]|
     -> bool {
        if let Some(d) = decor {
            place_placed_ref(d, r, rng, ev, p)
        } else {
            place_coral_block(r, rng, p, coral)
        }
    };
    if !place_at(region, rng, eval, origin) {
        return false;
    }
    let claw_dir = Direction::random_horizontal(rng);
    let n_branches = rng.next_int_bound(2) + 2;
    let mut dirs = [claw_dir, claw_dir.clockwise(), claw_dir.counter_clockwise()];
    for i in (1..dirs.len()).rev() {
        let j = rng.next_int_bound((i + 1) as i32) as usize;
        dirs.swap(i, j);
    }
    for &bdir in &dirs[..n_branches as usize] {
        let bs = bdir.step();
        let mut p = [origin[0] + bs[0], origin[1] + bs[1], origin[2] + bs[2]];
        let side_len = rng.next_int_bound(2) + 1;
        let (seg_dir, in_len) = if bdir == claw_dir {
            (claw_dir, rng.next_int_bound(3) + 2)
        } else {
            p[1] += 1;
            let sd = if rng.next_bool() { bdir } else { Direction::Up };
            (sd, rng.next_int_bound(3) + 3)
        };
        let ss = seg_dir.step();
        for _ in 0..side_len {
            if !place_at(region, rng, eval, p) {
                break;
            }
            p = [p[0] + ss[0], p[1] + ss[1], p[2] + ss[2]];
        }
        p = [p[0] - ss[0], p[1] - ss[1] + 1, p[2] - ss[2]];
        let cs = claw_dir.step();
        for _ in 0..in_len {
            p = [p[0] + cs[0], p[1] + cs[1], p[2] + cs[2]];
            if !place_at(region, rng, eval, p) {
                break;
            }
            if rng.next_float() < 0.25 {
                p[1] += 1;
            }
        }
    }
    true
}

fn place_coral_tree(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    decor: Option<super::data_placed::PlacedRef>,
) -> bool {
    let Some(coral) = coral_block_pick(rng) else {
        return false;
    };
    let place_at = |r: &mut dyn WorldGenRegion,
                    rng: &mut WorldgenRandom,
                    ev: &mut FeatureEvalContext,
                    p: [i32; 3]|
     -> bool {
        if let Some(d) = decor {
            place_placed_ref(d, r, rng, ev, p)
        } else {
            place_coral_block(r, rng, p, coral)
        }
    };
    let mut p = origin;
    let trunk_h = rng.next_int_bound(3) + 1;
    for _ in 0..trunk_h {
        if !place_at(region, rng, eval, p) {
            return true;
        }
        p[1] += 1;
    }
    let trunk_top = p;
    let n_branches = rng.next_int_bound(3) + 2;
    let mut dirs = Direction::HORIZONTAL;
    for i in (1..dirs.len()).rev() {
        let j = rng.next_int_bound((i + 1) as i32) as usize;
        dirs.swap(i, j);
    }
    for &bdir in &dirs[..n_branches as usize] {
        let bs = bdir.step();
        p = [
            trunk_top[0] + bs[0],
            trunk_top[1] + bs[1],
            trunk_top[2] + bs[2],
        ];
        let branch_h = rng.next_int_bound(5) + 2;
        let mut seg = 0_i32;
        for j in 0..branch_h {
            if !place_at(region, rng, eval, p) {
                break;
            }
            seg += 1;
            p[1] += 1;
            if j == 0 || (seg >= 2 && rng.next_float() < 0.25) {
                p[0] += bs[0];
                p[2] += bs[2];
                seg = 0;
            }
        }
    }
    true
}

fn coral_block_pick(rng: &mut WorldgenRandom) -> Option<VanillaBlockState> {
    let ids = tag_block_ids(BlockTagId::CoralBlocks);
    if ids.is_empty() {
        return None;
    }
    let pick = ids[rng.next_int_bound(ids.len() as i32) as usize];
    blocks::default_state(BlockId(pick))
}

fn place_coral_block(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    pos: [i32; 3],
    state: VanillaBlockState,
) -> bool {
    let Some(water) = def_state("water") else {
        return false;
    };
    let cur = region.get_block(pos[0], pos[1], pos[2]);
    let above = region.get_block(pos[0], pos[1] + 1, pos[2]);
    if (cur != water && !block_in_tag(cur, BlockTagId::Corals)) || above != water {
        return false;
    }
    if !region.set_block(pos[0], pos[1], pos[2], state) {
        return false;
    }
    if rng.next_float() < 0.25 {
        let coral_ids = tag_block_ids(BlockTagId::Corals);
        if !coral_ids.is_empty() {
            let pick = coral_ids[rng.next_int_bound(coral_ids.len() as i32) as usize];
            if let Some(c) = blocks::default_state(BlockId(pick)) {
                let wl = blocks::with_waterlogged(c, true).unwrap_or(c);
                let _ = region.set_block(pos[0], pos[1] + 1, pos[2], wl);
            }
        }
    }
    true
}

fn place_delta(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
    contents: VanillaBlockState,
    rim: VanillaBlockState,
    size_dist: usize,
    rim_size_dist: usize,
) -> bool {
    let mut any = false;
    let has_rim = rng.next_double() < 0.9;
    let rx = if has_rim {
        eval_int_dist(rim_size_dist, rng)
    } else {
        0
    };
    let rz = if has_rim {
        eval_int_dist(rim_size_dist, rng)
    } else {
        0
    };
    let sx = eval_int_dist(size_dist, rng);
    let sz = eval_int_dist(size_dist, rng);
    // Walk the footprint from the center out. Rim sizes offset the lava
    // pool from the rim, they do not extend the pool into a rectangle.
    for distance in 0..=sx.max(sz) {
        for dx in -sx.min(distance)..=sx.min(distance) {
            let dz = distance - dx.abs();
            if dz > sz {
                continue;
            }
            for z in [dz, -dz].into_iter().take(if dz == 0 { 1 } else { 2 }) {
                let p = [origin[0] + dx, origin[1], origin[2] + z];
                if !delta_clear_sides(region, p, contents) {
                    continue;
                }
                if rx != 0 && rz != 0 {
                    any |= region.set_block(p[0], p[1], p[2], rim);
                }
                let pool = [p[0] + rx, p[1], p[2] + rz];
                if delta_clear_sides(region, pool, contents) {
                    any |= region.set_block(pool[0], pool[1], pool[2], contents);
                }
            }
        }
    }
    any
}

fn delta_clear_sides(
    region: &dyn WorldGenRegion,
    p: [i32; 3],
    contents: VanillaBlockState,
) -> bool {
    let cur = region.get_block(p[0], p[1], p[2]);
    // A delta needs an exposed upper face and a closed floor. In particular
    // never replace a buried slice of basalt or the bedrock boundary.
    if cur == contents
        || matches!(
            state_block_name(cur),
            Some(
                "bedrock"
                    | "nether_bricks"
                    | "nether_brick_fence"
                    | "nether_brick_stairs"
                    | "nether_wart"
                    | "spawner"
                    | "chest"
            )
        )
        || !blocks::is_air(region.get_block(p[0], p[1] + 1, p[2]))
        || blocks::is_air(region.get_block(p[0], p[1] - 1, p[2]))
    {
        return false;
    }
    for d in Direction::HORIZONTAL {
        let s = d.step();
        let adj = region.get_block(p[0] + s[0], p[1] + s[1], p[2] + s[2]);
        if blocks::is_air(adj) {
            return false;
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn place_disk(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    state_provider: usize,
    target: usize,
    radius_dist: usize,
    half_height: i32,
) -> bool {
    let rad = eval_int_dist(radius_dist, rng);
    let min_y = origin[1] - half_height;
    let max_y = origin[1] + half_height;
    let mut placed = false;
    for dx in -rad..=rad {
        for dz in -rad..=rad {
            if dx * dx + dz * dz > rad * rad {
                continue;
            }
            let x = origin[0] + dx;
            let z = origin[2] + dz;
            let mut changed = false;
            for y in (min_y..=max_y).rev() {
                let p = [x, y, z];
                if eval_block_predicate(target, region, eval, p) {
                    let st = eval_bsp(state_provider, region, rng, eval, p);
                    if region.set_block(x, y, z, st) {
                        placed = true;
                        changed = true;
                    }
                } else if changed {
                    break;
                }
            }
        }
    }
    placed
}

// ---------------------------------------------------------------------------
// End Features
// ---------------------------------------------------------------------------

fn build_end_gateway_nbt(pos: [i32; 3], exact: bool, exit: Option<[i32; 3]>) -> Vec<u8> {
    let mut nbt = Vec::with_capacity(96);
    nbt.push(0x0a);
    nbt.push(8);
    push_nbt_str(&mut nbt, "id");
    push_nbt_str(&mut nbt, "minecraft:end_gateway");
    for (k, v) in [("x", pos[0]), ("y", pos[1]), ("z", pos[2])] {
        nbt.push(3);
        push_nbt_str(&mut nbt, k);
        nbt.extend_from_slice(&v.to_be_bytes());
    }
    nbt.push(4);
    push_nbt_str(&mut nbt, "Age");
    nbt.extend_from_slice(&0_i64.to_be_bytes());
    if let Some(ex) = exit {
        nbt.push(1);
        push_nbt_str(&mut nbt, "ExactTeleport");
        nbt.push(if exact { 1 } else { 0 });
        nbt.push(11);
        push_nbt_str(&mut nbt, "exit_portal");
        nbt.extend_from_slice(&3_i32.to_be_bytes());
        for coord in ex {
            nbt.extend_from_slice(&coord.to_be_bytes());
        }
    }
    nbt.push(0x00);
    nbt
}

fn place_end_gateway(
    region: &mut dyn WorldGenRegion,
    origin: [i32; 3],
    exact: bool,
    exit: Option<[i32; 3]>,
) -> bool {
    let Some(bedrock) = def_state("bedrock") else {
        return false;
    };
    let Some(gateway) = def_state("end_gateway") else {
        return false;
    };
    let Some(air) = def_state("air") else {
        return false;
    };
    for dx in -1..=1 {
        for dy in -2..=2 {
            for dz in -1..=1 {
                let x = origin[0] + dx;
                let y = origin[1] + dy;
                let z = origin[2] + dz;
                let is_x = x == origin[0];
                let is_y = y == origin[1];
                let is_z = z == origin[2];
                let end_y = dy.abs() == 2;
                let st = if is_x && is_y && is_z {
                    gateway
                } else if is_y {
                    air
                } else if (end_y && is_x && is_z) || ((is_x || is_z) && !end_y) {
                    bedrock
                } else {
                    air
                };
                let _ = region.set_block(x, y, z, st);
            }
        }
    }
    if let Some(be_type) = blocks::block_entity_type_from_name("end_gateway") {
        region.set_block_entity(BlockEntityRecord {
            pos: BlockPos {
                x: origin[0],
                y: origin[1],
                z: origin[2],
            },
            be_type,
            nbt_payload: build_end_gateway_nbt(origin, exact, exit),
        });
    }
    true
}

fn place_end_island(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
) -> bool {
    let Some(end_stone) = def_state("end_stone") else {
        return false;
    };
    let mut radius = (rng.next_int_bound(3) + 4) as f32;
    let mut y = 0_i32;
    while radius > 0.5 {
        let ir = radius.floor() as i32;
        for dx in -ir..=ir {
            for dz in -ir..=ir {
                if ((dx * dx + dz * dz) as f32) <= (radius + 1.0) * (radius + 1.0) {
                    let _ =
                        region.set_block(origin[0] + dx, origin[1] + y, origin[2] + dz, end_stone);
                }
            }
        }
        radius -= rng.next_int_bound(2) as f32 + 0.5;
        y -= 1;
    }
    true
}

fn place_end_platform(region: &mut dyn WorldGenRegion, origin: [i32; 3]) -> bool {
    let Some(obsidian) = def_state("obsidian") else {
        return false;
    };
    let Some(air) = def_state("air") else {
        return false;
    };
    for dx in -2..=2 {
        for dz in -2..=2 {
            for dy in -1..=2 {
                let st = if dy == -1 { obsidian } else { air };
                let _ = region.set_block(origin[0] + dx, origin[1] + dy, origin[2] + dz, st);
            }
        }
    }
    true
}

fn place_end_podium(region: &mut dyn WorldGenRegion, origin: [i32; 3], active: bool) -> bool {
    let Some(bedrock) = def_state("bedrock") else {
        return false;
    };
    let Some(end_stone) = def_state("end_stone") else {
        return false;
    };
    let Some(air) = def_state("air") else {
        return false;
    };
    let portal = def_state("end_portal").unwrap_or(air);
    for x in (origin[0] - 4)..=(origin[0] + 4) {
        for z in (origin[2] - 4)..=(origin[2] + 4) {
            for y in (origin[1] - 1)..=(origin[1] + 32) {
                let d2 = ((x - origin[0]).pow(2) + (y - origin[1]).pow(2) + (z - origin[2]).pow(2))
                    as f64;
                let inside_rim = d2 < 2.5 * 2.5;
                if inside_rim || d2 < 3.5 * 3.5 {
                    let st = if y < origin[1] {
                        if inside_rim { bedrock } else { end_stone }
                    } else if y > origin[1] {
                        air
                    } else if !inside_rim {
                        bedrock
                    } else if active {
                        portal
                    } else {
                        air
                    };
                    let _ = region.set_block(x, y, z, st);
                }
            }
        }
    }
    for y in 0..4 {
        let _ = region.set_block(origin[0], origin[1] + y, origin[2], bedrock);
    }
    if let Some(wall_torch) = def_state("wall_torch") {
        let ty = origin[1] + 2;
        for d in Direction::HORIZONTAL {
            let s = d.step();
            let st = blocks::with_property(wall_torch, "facing", d.as_str()).unwrap_or(wall_torch);
            let _ = region.set_block(origin[0] + s[0], ty, origin[2] + s[2], st);
        }
    }
    true
}

fn place_end_spike(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
) -> bool {
    let Some(obsidian) = def_state("obsidian") else {
        return false;
    };
    let Some(bedrock) = def_state("bedrock") else {
        return false;
    };
    let Some(iron_bars) = def_state("iron_bars") else {
        return false;
    };
    let Some(air) = def_state("air") else {
        return false;
    };

    // The spike layout uses two legacy streams, independent of feature decoration.
    let mut seed_rng = WorldgenRandom::new_legacy(region.world_seed());
    let key = seed_rng.next_long() & 65535;
    let mut spike_rng = WorldgenRandom::new_legacy(key);
    let mut indices = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
    shuffle_slice(&mut indices, &mut spike_rng);

    let cx = origin[0] >> 4;
    let cz = origin[2] >> 4;
    let min_y = region.min_y();
    let mut any = false;

    for (i, &size_idx) in indices.iter().enumerate() {
        let angle = 2.0 * (-std::f64::consts::PI + (std::f64::consts::PI / 10.0) * (i as f64));
        let sx = (42.0 * angle.cos()).floor() as i32;
        let sz = (42.0 * angle.sin()).floor() as i32;
        if (sx >> 4) != cx || (sz >> 4) != cz {
            continue;
        }
        any = true;
        let radius = 2 + size_idx / 3;
        let height = 76 + size_idx * 3;
        let guarded = size_idx == 1 || size_idx == 2;
        for x in (sx - radius)..=(sx + radius) {
            for z in (sz - radius)..=(sz + radius) {
                let d2 = (x - sx) * (x - sx) + (z - sz) * (z - sz);
                for y in min_y..(height + 10) {
                    if d2 <= radius * radius + 1 && y < height {
                        let _ = region.set_block(x, y, z, obsidian);
                    } else if y > 65 {
                        let _ = region.set_block(x, y, z, air);
                    }
                }
            }
        }
        if guarded {
            let is_cage = |cx: i32, cy: i32, cz: i32| {
                cx.abs() <= 2
                    && cz.abs() <= 2
                    && (0..=3).contains(&cy)
                    && (cx.abs() == 2 || cz.abs() == 2 || cy == 3)
            };
            for xo in -2..=2_i32 {
                for zo in -2..=2_i32 {
                    for yo in 0..=3_i32 {
                        if is_cage(xo, yo, zo) {
                            let mut st = iron_bars;
                            for (prop, dx, dz) in [
                                ("north", 0, -1),
                                ("south", 0, 1),
                                ("west", -1, 0),
                                ("east", 1, 0),
                            ] {
                                if is_cage(xo + dx, yo, zo + dz) {
                                    st = blocks::with_property(st, prop, "true").unwrap_or(st);
                                }
                            }
                            let _ = region.set_block(sx + xo, height + yo, sz + zo, st);
                        }
                    }
                }
            }
        }
        let _ = region.set_block(sx, height, sz, bedrock);
        if let Some(fire) = def_state("fire") {
            let _ = region.set_block(sx, height + 1, sz, fire);
        }
        region.add_entity(PlacedEntityMeta {
            pos: [
                f64::from(sx) + 0.5,
                f64::from(height + 1),
                f64::from(sz) + 0.5,
            ],
            entity_id: "minecraft:end_crystal",
            yaw: rng.next_float() * 360.0,
            pitch: 0.0,
            item: None,
            persistent: true,
        });
    }
    any
}

// ---------------------------------------------------------------------------
// Fossil, FreezeTopLayer, Geode, Huge Mushrooms, Huge Fungus, Iceberg, Lake
// ---------------------------------------------------------------------------

fn decode_template_cells(
    template_id: crate::vanilla_structures::TemplateId,
    target_pos: [i32; 3],
    rotation: Rotation,
) -> Option<Vec<ProcessedCell>> {
    let slice = template_shard_data(template_id)?;
    let mut rle_buf = Vec::new();
    decode_template_rle(&slice, &mut rle_buf);
    let sx = usize::from(slice.entry.size[0]);
    let sy = usize::from(slice.entry.size[1]);
    let sz = usize::from(slice.entry.size[2]);
    let pal_len = usize::from(slice.entry.palette_len());
    let structure_void = def_state("structure_void");
    let structure_block_id = blocks::block_from_name("structure_block");
    let mut cells = Vec::new();
    // Integrity draws follow template order (Y, X, Z), independent of
    // rotation and the X-fast packed storage order.
    for ly in 0..sy {
        for lx in 0..sx {
            for lz in 0..sz {
                let val = rle_buf[(ly * sz + lz) * sx + lx];
                if val == 0 {
                    continue;
                }
                let raw_state = slice
                    .palettes
                    .get(usize::from(val - 1).min(pal_len.saturating_sub(1)))
                    .copied()
                    .unwrap_or(0);
                let st = VanillaBlockState(u32::from(raw_state));
                if Some(st) == structure_void {
                    continue;
                }
                if blocks::state_to_block(st) == structure_block_id {
                    continue;
                }
                let rel = transform_relative_pos(
                    [lx as i32, ly as i32, lz as i32],
                    Mirror::None,
                    rotation,
                    [0, 0, 0],
                );
                let final_st = rotate_state(st, rotation, Mirror::None);
                cells.push(ProcessedCell {
                    pos: [
                        target_pos[0] + rel[0],
                        target_pos[1] + rel[1],
                        target_pos[2] + rel[2],
                    ],
                    state: final_st,
                    loot_table: None,
                });
            }
        }
    }
    Some(cells)
}

fn push_nbt_str(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len = bytes.len().min(u16::MAX as usize) as u16;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&bytes[..usize::from(len)]);
}

fn build_brushable_loot_nbt(pos: [i32; 3], loot_table: &str, seed: i64) -> Vec<u8> {
    let mut nbt = Vec::with_capacity(96);
    nbt.push(0x0a);
    // String "id"
    nbt.push(8);
    push_nbt_str(&mut nbt, "id");
    push_nbt_str(&mut nbt, "minecraft:brushable_block");
    // Int x, y, z
    for (k, v) in [("x", pos[0]), ("y", pos[1]), ("z", pos[2])] {
        nbt.push(3);
        push_nbt_str(&mut nbt, k);
        nbt.extend_from_slice(&v.to_be_bytes());
    }
    // String LootTable
    nbt.push(8);
    push_nbt_str(&mut nbt, "LootTable");
    push_nbt_str(&mut nbt, loot_table);
    // Long LootTableSeed
    nbt.push(4);
    push_nbt_str(&mut nbt, "LootTableSeed");
    nbt.extend_from_slice(&seed.to_be_bytes());
    nbt.push(0x00);
    nbt
}

fn place_fossil(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
    fossil_start: usize,
    fossil_len: usize,
    max_empty_corners: i32,
    is_diamond: bool,
) -> bool {
    let rotation = Rotation::ALL[rng.next_int_bound(4) as usize];
    let idx = rng.next_int_bound(fossil_len.max(1) as i32) as usize;
    let base_name = super::data_features::STRING_LISTS
        .get(fossil_start + idx)
        .copied()
        .unwrap_or("minecraft:fossil/spine_1");
    let overlay_name = format!("{base_name}_coal");
    let Some(base_tid) = template_from_name(base_name) else {
        return false;
    };
    let Some(overlay_tid) = template_from_name(&overlay_name) else {
        return false;
    };

    let size = template_size(base_tid, rotation);
    let low_corner = [origin[0] - size[0] / 2, origin[1], origin[2] - size[2] / 2];
    let mut lowest_y = origin[1];
    for xs in 0..size[0] {
        for zs in 0..size[2] {
            lowest_y = lowest_y.min(region.get_height(
                HeightmapType::OceanFloorWg,
                low_corner[0] + xs,
                low_corner[2] + zs,
            ));
        }
    }
    let base_y = (lowest_y - 15 - rng.next_int_bound(10)).max(region.min_y() + 10);
    let raw_bb = template_bounding_box(base_tid, [0, 0, 0], rotation, Mirror::None, [0, 0, 0]);
    let target_pos = [
        low_corner[0] - raw_bb.min_x,
        base_y - raw_bb.min_y,
        low_corner[2] - raw_bb.min_z,
    ];
    let bb = template_bounding_box(base_tid, target_pos, rotation, Mirror::None, [0, 0, 0]);

    let mut empty_corners = 0_i32;
    for &cx in &[bb.min_x, bb.max_x] {
        for &cy in &[bb.min_y, bb.max_y] {
            for &cz in &[bb.min_z, bb.max_z] {
                if blocks::is_air(region.get_block(cx, cy, cz)) {
                    empty_corners += 1;
                }
            }
        }
    }
    if empty_corners > max_empty_corners {
        return false;
    }

    // Both fossil layers select a palette before their integrity rolls,
    // including templates with a single palette.
    rng.next_int_bound(1);
    let Some(mut base_cells) = decode_template_cells(base_tid, target_pos, rotation) else {
        return false;
    };
    if let Some(proc_rot) = processor_list_from_name("minecraft:fossil_rot") {
        apply_feature_processor_list(
            proc_rot,
            region.world_seed(),
            rng,
            target_pos,
            &mut base_cells,
            |x, y, z| region.get_block(x, y, z),
        );
    }
    let mut placed = false;
    for cell in base_cells {
        if region.in_bounds(cell.pos[0], cell.pos[1], cell.pos[2])
            && !block_in_tag(
                region.get_block(cell.pos[0], cell.pos[1], cell.pos[2]),
                BlockTagId::FeaturesCannotReplace,
            )
            && region.set_block(cell.pos[0], cell.pos[1], cell.pos[2], cell.state)
        {
            placed = true;
        }
    }

    rng.next_int_bound(1);
    if let Some(mut overlay_cells) = decode_template_cells(overlay_tid, target_pos, rotation) {
        let overlay_proc_name = if is_diamond {
            "minecraft:fossil_diamonds"
        } else {
            "minecraft:fossil_coal"
        };
        if let Some(proc_ov) = processor_list_from_name(overlay_proc_name) {
            apply_feature_processor_list(
                proc_ov,
                region.world_seed(),
                rng,
                target_pos,
                &mut overlay_cells,
                |x, y, z| region.get_block(x, y, z),
            );
        }
        for cell in overlay_cells {
            if region.in_bounds(cell.pos[0], cell.pos[1], cell.pos[2])
                && !block_in_tag(
                    region.get_block(cell.pos[0], cell.pos[1], cell.pos[2]),
                    BlockTagId::FeaturesCannotReplace,
                )
                && region.set_block(cell.pos[0], cell.pos[1], cell.pos[2], cell.state)
            {
                placed = true;
            }
        }
    }
    placed
}

fn place_freeze_top_layer(region: &mut dyn WorldGenRegion, origin: [i32; 3]) -> bool {
    let Some(ice) = def_state("ice") else {
        return false;
    };
    let Some(snow) = def_state("snow") else {
        return false;
    };
    let Some(water) = def_state("water") else {
        return false;
    };
    let base_x = (origin[0] >> 4) << 4;
    let base_z = (origin[2] >> 4) << 4;
    for dx in 0..16 {
        for dz in 0..16 {
            let x = base_x + dx;
            let z = base_z + dz;
            let y = region.get_height(HeightmapType::MotionBlocking, x, z);
            let biome = region.get_biome(x, y, z);
            let below_y = y - 1;
            let meta = crate::vanilla_biomes::biome_meta(biome);
            let cold = meta.is_some_and(|m| m.temperature < 0.15);
            let cold_at_y =
                cold || (meta.is_some_and(|m| m.temperature < 0.4) && y >= region.sea_level() + 60);
            if cold_at_y && region.get_block(x, below_y, z) == water && below_y >= region.min_y() {
                let _ = region.set_block(x, below_y, z, ice);
            }
            if cold_at_y && blocks::is_air(region.get_block(x, y, z)) {
                let below = region.get_block(x, below_y, z);
                if blocks::is_solid(below) && below != ice {
                    let _ = region.set_block(x, y, z, snow);
                    if let Some(snowy) = blocks::with_property(below, "snowy", "true") {
                        let _ = region.set_block(x, below_y, z, snowy);
                    }
                }
            }
        }
    }
    true
}

struct GeodeParams {
    filling: usize,
    inner: usize,
    alt_inner: usize,
    middle: usize,
    outer: usize,
    inner_place_start: usize,
    inner_place_len: usize,
    cannot_replace: BlockTagId,
    invalid_blocks: BlockTagId,
    filling_r: f64,
    inner_r: f64,
    middle_r: f64,
    outer_r: f64,
    crack_chance: f64,
    base_crack: f64,
    crack_off: i32,
    potential_chance: f64,
    alt_layer0_chance: f64,
    req_alt: bool,
    outer_wall_dist: usize,
    dist_points: usize,
    point_offset: usize,
    min_gen_off: i32,
    max_gen_off: i32,
    noise_mult: f64,
    invalid_thresh: i32,
}

fn place_geode(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    p: GeodeParams,
) -> bool {
    let num_points = eval_int_dist(p.dist_points, rng).max(1);
    let wall_limit = match super::tags_and_bsps::INT_DISTS[p.outer_wall_dist] {
        super::tags_and_bsps::IntDist::Uniform { max, .. } => max,
        super::tags_and_bsps::IntDist::Constant(value) => value,
        _ => return false,
    };
    let crack_size_adj = f64::from(num_points) / f64::from(wall_limit.max(1));
    let inner_air = 1.0 / p.filling_r.sqrt();
    let innermost = 1.0 / (p.inner_r + crack_size_adj).sqrt();
    let inner_crust = 1.0 / (p.middle_r + crack_size_adj).sqrt();
    let outer_crust = 1.0 / (p.outer_r + crack_size_adj).sqrt();
    let crack_size = 1.0
        / (p.base_crack
            + rng.next_double() / 2.0
            + if num_points > 3 { crack_size_adj } else { 0.0 })
        .sqrt();
    let gen_crack = f64::from(rng.next_float()) < p.crack_chance;
    let mut invalid = 0_i32;
    let mut points: Vec<([i32; 3], i32)> = Vec::with_capacity(num_points as usize);
    for _ in 0..num_points {
        let px = origin[0] + eval_int_dist(p.outer_wall_dist, rng);
        let py = origin[1] + eval_int_dist(p.outer_wall_dist, rng);
        let pz = origin[2] + eval_int_dist(p.outer_wall_dist, rng);
        let st = region.get_block(px, py, pz);
        if blocks::is_air(st) || block_in_tag(st, p.invalid_blocks) {
            invalid += 1;
            if invalid > p.invalid_thresh {
                return false;
            }
        }
        points.push(([px, py, pz], eval_int_dist(p.point_offset, rng)));
    }
    let mut crack_pts: Vec<[i32; 3]> = Vec::new();
    if gen_crack {
        let idx = rng.next_int_bound(4);
        let off = num_points * 2 + 1;
        for &cy in &[7_i32, 5, 1] {
            let pt = match idx {
                0 => [origin[0] + off, origin[1] + cy, origin[2]],
                1 => [origin[0], origin[1] + cy, origin[2] + off],
                2 => [origin[0] + off, origin[1] + cy, origin[2] + off],
                _ => [origin[0], origin[1] + cy, origin[2]],
            };
            crack_pts.push(pt);
        }
    }
    let mut crystal_cands: Vec<[i32; 3]> = Vec::new();
    let air = def_state("air").unwrap_or(VanillaBlockState(0));
    let mut geode_noise_rng = super::WorldgenRandom::new_legacy(region.world_seed());
    let geode_noise = crate::vanilla_noise_defs::NormalNoiseDef {
        key: crate::vanilla_noise_defs::NoiseKey::Surface,
        name: "minecraft:geode",
        base_octave: -4,
        base_amplitude: 0.955_388_882_960_065,
        octave_count: 1,
        normalize: false,
        amplitude_modifiers: &[],
    }
    .create(&mut geode_noise_rng.as_vanilla())
    .ok();

    let min_x = origin[0] + p.min_gen_off;
    let max_x = origin[0] + p.max_gen_off;
    let min_y = origin[1] + p.min_gen_off;
    let max_y = origin[1] + p.max_gen_off;
    let min_z = origin[2] + p.min_gen_off;
    let max_z = origin[2] + p.max_gen_off;

    // The current geode is a 33³ cube. Share lattice work across its
    // planes, then consume samples in the original Z/Y/X feature order.
    // Fall back per point for other sizes or out-of-range coordinates.
    let planes = geode_noise.as_ref().and_then(|sampler| {
        if max_x - min_x != 32 {
            return None;
        }
        let mut values = vec![[[0.0; 33]; 33]; 33];
        for layer in sampler.layers() {
            layer
                .noise
                .add_block_planes(
                    [min_x, min_y, min_z],
                    1.0,
                    layer.frequency,
                    layer.amplitude,
                    &mut values,
                )
                .ok()?;
        }
        Some(values)
    });
    // Both fields use exact inverse distances from integer squared
    // offsets. The table occupies 16 KiB across all workers.
    static DISTANCES: OnceLock<[f64; 2048]> = OnceLock::new();
    let table = DISTANCES.get_or_init(|| std::array::from_fn(|i| 1.0 / (i as f64).sqrt()));
    let distance = |d2: i32| {
        table
            .get(d2 as usize)
            .copied()
            .unwrap_or_else(|| 1.0 / f64::from(d2).sqrt())
    };

    for z in min_z..=max_z {
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let pos = [x, y, z];
                let noise = match &planes {
                    Some(data) => {
                        data[(y - min_y) as usize][(z - min_z) as usize][(x - min_x) as usize]
                    }
                    None => geode_noise
                        .as_ref()
                        .map_or(0.0, |n| n.sample(f64::from(x), f64::from(y), f64::from(z))),
                };
                let n_off = f64::from(noise) * p.noise_mult;
                let mut dist_shell = 0.0_f64;
                for &(pt, po) in &points {
                    let d2 = (x - pt[0]).pow(2) + (y - pt[1]).pow(2) + (z - pt[2]).pow(2) + po;
                    dist_shell += distance(d2) + n_off;
                }
                if dist_shell.is_nan() || dist_shell < outer_crust {
                    continue;
                }
                if block_in_tag(region.get_block(x, y, z), p.cannot_replace) {
                    continue;
                }
                if dist_shell >= inner_air {
                    let st = eval_bsp(p.filling, region, rng, eval, pos);
                    let _ = region.set_block(x, y, z, st);
                } else {
                    let mut dist_crack = 0.0_f64;
                    for &cp in &crack_pts {
                        let d2 = (x - cp[0]).pow(2)
                            + (y - cp[1]).pow(2)
                            + (z - cp[2]).pow(2)
                            + p.crack_off;
                        dist_crack += distance(d2) + n_off;
                    }
                    if gen_crack && dist_crack >= crack_size {
                        let _ = region.set_block(x, y, z, air);
                        for d in Direction::ALL {
                            let s = d.step();
                            let np = [x + s[0], y + s[1], z + s[2]];
                            let adj = region.get_block(np[0], np[1], np[2]);
                            if blocks::fluid_at(adj).is_some() {
                                region.schedule_tick(np[0], np[1], np[2], adj);
                            }
                        }
                    } else if dist_shell >= innermost {
                        let alt = f64::from(rng.next_float()) < p.alt_layer0_chance;
                        let st = if alt {
                            eval_bsp(p.alt_inner, region, rng, eval, pos)
                        } else {
                            eval_bsp(p.inner, region, rng, eval, pos)
                        };
                        let _ = region.set_block(x, y, z, st);
                        if (!p.req_alt || alt) && f64::from(rng.next_float()) < p.potential_chance {
                            crystal_cands.push(pos);
                        }
                    } else if dist_shell >= inner_crust {
                        let st = eval_bsp(p.middle, region, rng, eval, pos);
                        let _ = region.set_block(x, y, z, st);
                    } else {
                        let st = eval_bsp(p.outer, region, rng, eval, pos);
                        let _ = region.set_block(x, y, z, st);
                    }
                }
            }
        }
    }
    let inner_placements =
        &STATE_LISTS[p.inner_place_start..p.inner_place_start + p.inner_place_len];
    if !inner_placements.is_empty() {
        for pos in crystal_cands {
            let crystal =
                inner_placements[rng.next_int_bound(inner_placements.len() as i32) as usize];
            for d in Direction::ALL {
                let s = d.step();
                let np = [pos[0] + s[0], pos[1] + s[1], pos[2] + s[2]];
                let place_st = region.get_block(np[0], np[1], np[2]);
                let is_water_source =
                    blocks::fluid_at(place_st).is_some_and(|(fid, lvl, falling)| {
                        fid == FluidId::WATER && lvl == 8 && !falling
                    });
                let can_grow = blocks::is_air(place_st)
                    || (blocks::state_to_block(place_st) == blocks::block_from_name("water")
                        && is_water_source);
                if can_grow && !block_in_tag(place_st, p.cannot_replace) {
                    let mut oriented =
                        blocks::with_property(crystal, "facing", d.as_str()).unwrap_or(crystal);
                    oriented = blocks::with_property(
                        oriented,
                        "waterlogged",
                        if is_water_source { "true" } else { "false" },
                    )
                    .unwrap_or(oriented);
                    let _ = region.set_block(np[0], np[1], np[2], oriented);
                    break;
                }
            }
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn place_huge_mushroom(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    cap_provider: usize,
    stem_provider: usize,
    foliage_radius: i32,
    can_place_on: usize,
    is_red: bool,
) -> bool {
    let mut height = rng.next_int_bound(3) + 4;
    if rng.next_int_bound(12) == 0 {
        height *= 2;
    }
    if origin[1] <= region.min_y() || origin[1] + height + 1 >= region.max_y() {
        return false;
    }
    let below = [origin[0], origin[1] - 1, origin[2]];
    if !block_in_tag(
        region.get_block(below[0], below[1], below[2]),
        BlockTagId::Dirt,
    ) && !eval_block_predicate(can_place_on, region, eval, below)
    {
        return false;
    }
    for y_off in 0..=height {
        let r = if y_off <= 3 { 0 } else { foliage_radius };
        for dx in -r..=r {
            for dz in -r..=r {
                let cur = region.get_block(origin[0] + dx, origin[1] + y_off, origin[2] + dz);
                if !blocks::is_air(cur) && !block_in_tag(cur, BlockTagId::Leaves) {
                    return false;
                }
            }
        }
    }
    let stem = eval_bsp(stem_provider, region, rng, eval, origin);
    for y_off in 0..height {
        let p = [origin[0], origin[1] + y_off, origin[2]];
        if !blocks::is_solid(region.get_block(p[0], p[1], p[2])) {
            let _ = region.set_block(p[0], p[1], p[2], stem);
        }
    }
    if is_red {
        for y_off in (height - 3)..=height {
            let r = if y_off < height {
                foliage_radius
            } else {
                foliage_radius - 1
            };
            for dx in -r..=r {
                for dz in -r..=r {
                    if (y_off < height && (dx.abs() != r || dz.abs() != r))
                        || (y_off == height && dx.abs() < r && dz.abs() < r)
                        || (dx.abs() == r && dz.abs() == r && y_off == height)
                    {
                        let p = [origin[0] + dx, origin[1] + y_off, origin[2] + dz];
                        if !blocks::is_solid(region.get_block(p[0], p[1], p[2])) {
                            let st = eval_bsp(cap_provider, region, rng, eval, p);
                            let _ = region.set_block(p[0], p[1], p[2], st);
                        }
                    }
                }
            }
        }
    } else {
        for dx in -foliage_radius..=foliage_radius {
            for dz in -foliage_radius..=foliage_radius {
                if dx.abs() == foliage_radius && dz.abs() == foliage_radius {
                    continue;
                }
                let p = [origin[0] + dx, origin[1] + height, origin[2] + dz];
                if !blocks::is_solid(region.get_block(p[0], p[1], p[2])) {
                    let st = eval_bsp(cap_provider, region, rng, eval, p);
                    let _ = region.set_block(p[0], p[1], p[2], st);
                }
            }
        }
    }
    true
}

#[inline]
fn is_fungus_replaceable(
    region: &dyn WorldGenRegion,
    eval: &mut FeatureEvalContext,
    replaceable_pred: usize,
    pos: [i32; 3],
    check_non_replaceable_plants: bool,
) -> bool {
    let cur = region.get_block(pos[0], pos[1], pos[2]);
    let bedrock_id = def_state("bedrock").and_then(blocks::state_to_block);
    if pos[1] >= 127 && blocks::state_to_block(cur) == bedrock_id {
        return false;
    }
    if blocks::state_to_block(cur) == bedrock_id
        || block_in_tag(cur, BlockTagId::FeaturesCannotReplace)
    {
        return false;
    }
    if blocks::is_replaceable(cur) {
        return true;
    }
    check_non_replaceable_plants && eval_block_predicate(replaceable_pred, region, eval, pos)
}

fn try_place_weeping_vines(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    hat_pos: [i32; 3],
    weeping_vines: VanillaBlockState,
    weeping_vines_plant: VanillaBlockState,
) {
    let mut cur = [hat_pos[0], hat_pos[1] - 1, hat_pos[2]];
    if !blocks::is_air(region.get_block(cur[0], cur[1], cur[2])) {
        return;
    }
    let mut goal_height = rng.next_int_between_inclusive(1, 5);
    if rng.next_int_bound(7) == 0 {
        goal_height *= 2;
    }
    for h in 0..=goal_height {
        if blocks::is_air(region.get_block(cur[0], cur[1], cur[2])) {
            if h == goal_height || !blocks::is_air(region.get_block(cur[0], cur[1] - 1, cur[2])) {
                let age = rng.next_int_between_inclusive(23, 25);
                let age_str = age.to_string();
                let st =
                    blocks::with_property(weeping_vines, "age", &age_str).unwrap_or(weeping_vines);
                let _ = region.set_block(cur[0], cur[1], cur[2], st);
                break;
            }
            let _ = region.set_block(cur[0], cur[1], cur[2], weeping_vines_plant);
        }
        cur[1] -= 1;
    }
}

#[allow(clippy::too_many_arguments)]
fn place_hat_block(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    pos: [i32; 3],
    hat: VanillaBlockState,
    decor: VanillaBlockState,
    decor_prob: f32,
    hat_prob: f32,
    vines_prob: f32,
    weeping_vines: Option<(VanillaBlockState, VanillaBlockState)>,
) {
    if rng.next_float() < decor_prob {
        let _ = region.set_block(pos[0], pos[1], pos[2], decor);
    } else if rng.next_float() < hat_prob {
        let _ = region.set_block(pos[0], pos[1], pos[2], hat);
        if rng.next_float() < vines_prob
            && let Some((wv, wvp)) = weeping_vines
        {
            try_place_weeping_vines(region, rng, pos, wv, wvp);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn place_huge_fungus(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    valid_base: VanillaBlockState,
    stem: VanillaBlockState,
    hat: VanillaBlockState,
    decor: VanillaBlockState,
    replaceable: usize,
    planted: bool,
) -> bool {
    let below = region.get_block(origin[0], origin[1] - 1, origin[2]);
    if blocks::state_to_block(below) != blocks::state_to_block(valid_base) {
        return false;
    }
    let mut total_height = rng.next_int_between_inclusive(4, 13);
    if rng.next_int_bound(12) == 0 {
        total_height *= 2;
    }
    if !planted && origin[1] + total_height + 1 >= (region.height() as i32) {
        return false;
    }
    let is_huge = !planted && rng.next_float() < 0.06;
    let air = def_state("air").unwrap_or(VanillaBlockState(0));
    let _ = region.set_block(origin[0], origin[1], origin[2], air);

    let stem_radius = i32::from(is_huge);
    for dx in -stem_radius..=stem_radius {
        for dz in -stem_radius..=stem_radius {
            let corner_of_huge_stem = is_huge && dx.abs() == stem_radius && dz.abs() == stem_radius;
            for dy in 0..total_height {
                let p = [origin[0] + dx, origin[1] + dy, origin[2] + dz];
                if is_fungus_replaceable(region, eval, replaceable, p, true) {
                    if planted {
                        let _ = region.set_block(p[0], p[1], p[2], stem);
                    } else if corner_of_huge_stem {
                        if rng.next_float() < 0.1 {
                            let _ = region.set_block(p[0], p[1], p[2], stem);
                        }
                    } else {
                        let _ = region.set_block(p[0], p[1], p[2], stem);
                    }
                }
            }
        }
    }

    let place_vines = blocks::state_to_block(hat)
        == def_state("nether_wart_block").and_then(blocks::state_to_block);
    let weeping_vines = if place_vines {
        def_state("weeping_vines").zip(def_state("weeping_vines_plant"))
    } else {
        None
    };
    let hat_height = (rng.next_int_bound(1 + total_height / 3) + 5).min(total_height);
    let hat_start_y = total_height - hat_height;
    let hat_block_id = blocks::state_to_block(hat);

    for dy in hat_start_y..=total_height {
        let mut radius = if dy < total_height - rng.next_int_bound(3) {
            2
        } else {
            1
        };
        if hat_height > 8 && dy < hat_start_y + 4 {
            radius = 3;
        }
        if is_huge {
            radius += 1;
        }
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let is_edge_x = dx == -radius || dx == radius;
                let is_edge_z = dz == -radius || dz == radius;
                let inside = !is_edge_x && !is_edge_z && dy != total_height;
                let corner = is_edge_x && is_edge_z;
                let is_hat_bottom = dy < hat_start_y + 3;
                let p = [origin[0] + dx, origin[1] + dy, origin[2] + dz];
                if is_fungus_replaceable(region, eval, replaceable, p, false) {
                    if is_hat_bottom {
                        if !inside {
                            if blocks::state_to_block(region.get_block(p[0], p[1] - 1, p[2]))
                                == hat_block_id
                            {
                                let _ = region.set_block(p[0], p[1], p[2], hat);
                            } else if rng.next_float() < 0.15 {
                                let _ = region.set_block(p[0], p[1], p[2], hat);
                                if place_vines
                                    && rng.next_int_bound(11) == 0
                                    && let Some((wv, wvp)) = weeping_vines
                                {
                                    try_place_weeping_vines(region, rng, p, wv, wvp);
                                }
                            }
                        }
                    } else if inside {
                        place_hat_block(
                            region,
                            rng,
                            p,
                            hat,
                            decor,
                            0.1,
                            0.2,
                            if place_vines { 0.1 } else { 0.0 },
                            weeping_vines,
                        );
                    } else if corner {
                        place_hat_block(
                            region,
                            rng,
                            p,
                            hat,
                            decor,
                            0.01,
                            0.7,
                            if place_vines { 0.083 } else { 0.0 },
                            weeping_vines,
                        );
                    } else {
                        place_hat_block(
                            region,
                            rng,
                            p,
                            hat,
                            decor,
                            5.0e-4,
                            0.98,
                            if place_vines { 0.07 } else { 0.0 },
                            weeping_vines,
                        );
                    }
                }
            }
        }
    }
    true
}

fn place_iceberg(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
    state: VanillaBlockState,
) -> bool {
    let sea_y = region.sea_level();
    let y = sea_y;
    let snow = def_state("snow_block").unwrap_or(state);
    let water = def_state("water");
    let over_snow = rng.next_double() > 0.7;
    let h = if over_snow {
        rng.next_int_bound(18) + 22
    } else {
        rng.next_int_bound(11) + 7
    };
    let rx = rng.next_int_bound(4) + 6;
    let rz = rng.next_int_bound(4) + 6;
    let depth = (h / 2).max(5);
    for dy in -depth..=h {
        let t = if dy < 0 {
            1.0 - f64::from(-dy) / f64::from(depth + 1)
        } else {
            1.0 - f64::from(dy) / f64::from(h + 1)
        };
        if t <= 0.0 {
            continue;
        }
        let lx = (f64::from(rx) * t).ceil() as i32;
        let lz = (f64::from(rz) * t).ceil() as i32;
        for dx in -lx..=lx {
            for dz in -lz..=lz {
                let n = f64::from(dx * dx) / f64::from((lx + 1).max(1).pow(2))
                    + f64::from(dz * dz) / f64::from((lz + 1).max(1).pow(2));
                if n <= 1.0 {
                    let py = y + dy;
                    let cur = region.get_block(origin[0] + dx, py, origin[2] + dz);
                    if blocks::is_air(cur) || Some(cur) == water || blocks::is_replaceable(cur) {
                        let st = if dy > h - 3 && over_snow { snow } else { state };
                        let _ = region.set_block(origin[0] + dx, py, origin[2] + dz, st);
                    }
                }
            }
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn place_lake(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    fluid_bsp: usize,
    barrier_bsp: usize,
    can_place_feature: usize,
    can_replace_air_or_fluid: usize,
    can_replace_barrier: usize,
) -> bool {
    if origin[1] <= region.min_y() + 4 {
        return false;
    }
    let origin = [origin[0] - 8, origin[1] - 4, origin[2] - 8];
    let mut grid = [false; 2048];
    let spots = rng.next_int_bound(4) + 4;
    for _ in 0..spots {
        let xr = rng.next_double() * 6.0 + 3.0;
        let yr = rng.next_double() * 4.0 + 2.0;
        let zr = rng.next_double() * 6.0 + 3.0;
        let xp = rng.next_double() * (16.0 - xr - 2.0) + 1.0 + xr / 2.0;
        let yp = rng.next_double() * (8.0 - yr - 4.0) + 2.0 + yr / 2.0;
        let zp = rng.next_double() * (16.0 - zr - 2.0) + 1.0 + zr / 2.0;
        for xx in 1..15_usize {
            for zz in 1..15_usize {
                for yy in 1..7_usize {
                    let xd = (xx as f64 - xp) / (xr / 2.0);
                    let yd = (yy as f64 - yp) / (yr / 2.0);
                    let zd = (zz as f64 - zp) / (zr / 2.0);
                    if xd * xd + yd * yd + zd * zd < 1.0 {
                        grid[(xx * 16 + zz) * 8 + yy] = true;
                    }
                }
            }
        }
    }
    let fluid = eval_bsp(fluid_bsp, region, rng, eval, origin);
    for xx in 0..16_usize {
        for zz in 0..16_usize {
            for yy in 0..8_usize {
                let adj = !grid[(xx * 16 + zz) * 8 + yy]
                    && ((xx < 15 && grid[((xx + 1) * 16 + zz) * 8 + yy])
                        || (xx > 0 && grid[((xx - 1) * 16 + zz) * 8 + yy])
                        || (zz < 15 && grid[(xx * 16 + zz + 1) * 8 + yy])
                        || (zz > 0 && grid[(xx * 16 + zz - 1) * 8 + yy])
                        || (yy < 7 && grid[(xx * 16 + zz) * 8 + yy + 1])
                        || (yy > 0 && grid[(xx * 16 + zz) * 8 + yy - 1]));
                if adj {
                    let off = [
                        origin[0] + xx as i32,
                        origin[1] + yy as i32,
                        origin[2] + zz as i32,
                    ];
                    let st = region.get_block(off[0], off[1], off[2]);
                    if yy >= 4 && blocks::has_fluid_flag(st) {
                        return false;
                    }
                    if yy < 4 && !blocks::is_solid(st) && st != fluid {
                        return false;
                    }
                    if !eval_block_predicate(can_place_feature, region, eval, off) {
                        return false;
                    }
                }
            }
        }
    }
    let cave_air = def_state("cave_air")
        .or_else(|| def_state("air"))
        .unwrap_or(VanillaBlockState(0));
    for xx in 0..16_usize {
        for zz in 0..16_usize {
            for yy in 0..8_usize {
                if grid[(xx * 16 + zz) * 8 + yy] {
                    let off = [
                        origin[0] + xx as i32,
                        origin[1] + yy as i32,
                        origin[2] + zz as i32,
                    ];
                    if eval_block_predicate(can_replace_air_or_fluid, region, eval, off) {
                        let check = yy >= 4;
                        let st = if check { cave_air } else { fluid };
                        let _ = region.set_block(off[0], off[1], off[2], st);
                        if check {
                            region.schedule_tick(off[0], off[1], off[2], cave_air);
                        }
                    }
                }
            }
        }
    }
    let barrier = eval_bsp(barrier_bsp, region, rng, eval, origin);
    if !blocks::is_air(barrier) {
        for xx in 0..16_usize {
            for zz in 0..16_usize {
                for yy in 0..8_usize {
                    let adj = !grid[(xx * 16 + zz) * 8 + yy]
                        && ((xx < 15 && grid[((xx + 1) * 16 + zz) * 8 + yy])
                            || (xx > 0 && grid[((xx - 1) * 16 + zz) * 8 + yy])
                            || (zz < 15 && grid[(xx * 16 + zz + 1) * 8 + yy])
                            || (zz > 0 && grid[(xx * 16 + zz - 1) * 8 + yy])
                            || (yy < 7 && grid[(xx * 16 + zz) * 8 + yy + 1])
                            || (yy > 0 && grid[(xx * 16 + zz) * 8 + yy - 1]));
                    if adj && (yy < 4 || rng.next_int_bound(2) != 0) {
                        let off = [
                            origin[0] + xx as i32,
                            origin[1] + yy as i32,
                            origin[2] + zz as i32,
                        ];
                        let st = region.get_block(off[0], off[1], off[2]);
                        if blocks::is_solid(st)
                            && eval_block_predicate(can_replace_barrier, region, eval, off)
                        {
                            let _ = region.set_block(off[0], off[1], off[2], barrier);
                        }
                    }
                }
            }
        }
    }
    if is_water_fluid(fluid)
        && let Some(ice) = def_state("ice")
    {
        for xx in 0..16_i32 {
            for zz in 0..16_i32 {
                let off = [origin[0] + xx, origin[1] + 4, origin[2] + zz];
                if biome_should_freeze(region, eval, off)
                    && eval_block_predicate(can_replace_air_or_fluid, region, eval, off)
                {
                    let _ = region.set_block(off[0], off[1], off[2], ice);
                }
            }
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Dripstone / Speleothems, Monster Room, Multiface, Ores, Sculk, Springs, Templates
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn place_large_dripstone(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
    search_range: i32,
    col_radius_dist: usize,
    height_scale: FloatDist,
    max_radius_ratio: f32,
    stalactite_blunt: FloatDist,
    stalagmite_blunt: FloatDist,
    wind_speed: FloatDist,
    min_radius_wind: i32,
    min_blunt_wind: f32,
    replaceable: BlockSetSpec,
) -> bool {
    let Some((floor_y, ceil_y)) = scan_cave_column(region, origin, search_range) else {
        return false;
    };
    let Some(dripstone) = def_state("dripstone_block") else {
        return false;
    };
    let cave_h = ceil_y - floor_y - 1;
    let max_rad = ((cave_h as f32) * max_radius_ratio) as i32;
    let col_max_rad = eval_int_dist(col_radius_dist, rng).max(1);
    let rad = rng.next_int_between_inclusive(1, max_rad.max(1).min(col_max_rad));
    let h_scale = eval_float_dist(height_scale, rng) as f64;
    let st_blunt = eval_float_dist(stalactite_blunt, rng) as f64;
    let sg_blunt = eval_float_dist(stalagmite_blunt, rng) as f64;
    let wind_spd = if rad >= min_radius_wind && st_blunt >= f64::from(min_blunt_wind) {
        eval_float_dist(wind_speed, rng)
    } else {
        0.0
    };
    let wind_dir = rng.next_float() * std::f32::consts::PI;
    let _ = replaceable;

    let mut placed = false;
    for &(root_y, up, blunt) in &[(ceil_y, false, st_blunt), (floor_y, true, sg_blunt)] {
        for dx in -rad..=rad {
            for dz in -rad..=rad {
                let r = ((dx * dx + dz * dz) as f64).sqrt();
                if r <= f64::from(rad) {
                    let h = (((f64::from(rad) - r) * h_scale) / (blunt.max(0.1))).floor() as i32;
                    for i in 0..h {
                        let y = if up { root_y + i } else { root_y - i };
                        let dy = origin[1] - y;
                        let wx = ((dy as f32) * wind_spd * wind_dir.cos()) as i32;
                        let wz = ((dy as f32) * wind_spd * wind_dir.sin()) as i32;
                        let px = origin[0] + dx + wx.clamp(-4, 4);
                        let pz = origin[2] + dz + wz.clamp(-4, 4);
                        let cur = region.get_block(px, y, pz);
                        if (is_empty_or_water(cur) || block_set_contains(cur, replaceable))
                            && region.set_block(px, y, pz, dripstone)
                        {
                            placed = true;
                        }
                    }
                }
            }
        }
    }
    placed
}

fn scan_cave_column(
    region: &dyn WorldGenRegion,
    origin: [i32; 3],
    range: i32,
) -> Option<(i32, i32)> {
    if !is_empty_or_water(region.get_block(origin[0], origin[1], origin[2])) {
        return None;
    }
    let mut floor_y = None;
    let mut ceil_y = None;
    for dy in 1..=range {
        if floor_y.is_none()
            && !is_empty_or_water(region.get_block(origin[0], origin[1] - dy, origin[2]))
        {
            floor_y = Some(origin[1] - dy);
        }
        if ceil_y.is_none()
            && !is_empty_or_water(region.get_block(origin[0], origin[1] + dy, origin[2]))
        {
            ceil_y = Some(origin[1] + dy);
        }
        if floor_y.is_some() && ceil_y.is_some() {
            break;
        }
    }
    match (floor_y, ceil_y) {
        (Some(f), Some(c)) if c - f > 2 => Some((f, c)),
        _ => None,
    }
}

fn reorient_chest(
    region: &dyn WorldGenRegion,
    pos: [i32; 3],
    chest_state: VanillaBlockState,
) -> VanillaBlockState {
    let chest_bid = blocks::state_to_block(chest_state);
    let mut solid_neighbor: Option<Direction> = None;
    for dir in Direction::HORIZONTAL {
        let s = dir.step();
        let nb = region.get_block(pos[0] + s[0], pos[1], pos[2] + s[2]);
        if blocks::state_to_block(nb) == chest_bid {
            return chest_state;
        }
        if is_solid_render(nb) {
            if solid_neighbor.is_some() {
                solid_neighbor = None;
                break;
            }
            solid_neighbor = Some(dir);
        }
    }
    if let Some(sn) = solid_neighbor {
        return blocks::with_property(chest_state, "facing", sn.opposite().as_str())
            .unwrap_or(chest_state);
    }
    let mut lock_dir = match blocks::get_property(chest_state, "facing") {
        Some("south") => Direction::South,
        Some("west") => Direction::West,
        Some("east") => Direction::East,
        _ => Direction::North,
    };
    let s1 = lock_dir.step();
    if is_solid_render(region.get_block(pos[0] + s1[0], pos[1], pos[2] + s1[2])) {
        lock_dir = lock_dir.opposite();
        let s2 = lock_dir.step();
        if is_solid_render(region.get_block(pos[0] + s2[0], pos[1], pos[2] + s2[2])) {
            lock_dir = lock_dir.clockwise();
            let s3 = lock_dir.step();
            if is_solid_render(region.get_block(pos[0] + s3[0], pos[1], pos[2] + s3[2])) {
                lock_dir = lock_dir.opposite();
            }
        }
    }
    blocks::with_property(chest_state, "facing", lock_dir.as_str()).unwrap_or(chest_state)
}

#[inline]
fn safe_set_block_replaceable(
    region: &mut dyn WorldGenRegion,
    x: i32,
    y: i32,
    z: i32,
    state: VanillaBlockState,
) {
    if !block_in_tag(region.get_block(x, y, z), BlockTagId::FeaturesCannotReplace) {
        let _ = region.set_block(x, y, z, state);
    }
}

fn place_monster_room(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
) -> bool {
    let Some(cobble) = def_state("cobblestone") else {
        return false;
    };
    let Some(mossy) = def_state("mossy_cobblestone") else {
        return false;
    };
    let Some(cave_air) = def_state("cave_air").or_else(|| def_state("air")) else {
        return false;
    };
    let Some(spawner) = def_state("spawner") else {
        return false;
    };
    let Some(chest) = def_state("chest") else {
        return false;
    };
    let chest_bid = blocks::state_to_block(chest);
    let spawner_bid = blocks::state_to_block(spawner);

    let xr = rng.next_int_bound(2) + 2;
    let min_x = -xr - 1;
    let max_x = xr + 1;
    let zr = rng.next_int_bound(2) + 2;
    let min_z = -zr - 1;
    let max_z = zr + 1;
    let mut holes = 0_i32;

    for dx in min_x..=max_x {
        for dy in -1..=4 {
            for dz in min_z..=max_z {
                let wx = origin[0] + dx;
                let wy = origin[1] + dy;
                let wz = origin[2] + dz;
                let st = region.get_block(wx, wy, wz);
                let solid = blocks::is_solid(st);
                if (dy == -1 || dy == 4) && !solid {
                    return false;
                }
                if (dx == min_x || dx == max_x || dz == min_z || dz == max_z)
                    && dy == 0
                    && blocks::is_air(st)
                    && blocks::is_air(region.get_block(wx, wy + 1, wz))
                {
                    holes += 1;
                }
            }
        }
    }
    if !(1..=5).contains(&holes) {
        return false;
    }

    for dx in min_x..=max_x {
        for dy in (-1..=3).rev() {
            for dz in min_z..=max_z {
                let wx = origin[0] + dx;
                let wy = origin[1] + dy;
                let wz = origin[2] + dz;
                let cur = region.get_block(wx, wy, wz);
                if dx != min_x && dy != -1 && dz != min_z && dx != max_x && dz != max_z {
                    if blocks::state_to_block(cur) != chest_bid
                        && blocks::state_to_block(cur) != spawner_bid
                    {
                        safe_set_block_replaceable(region, wx, wy, wz, cave_air);
                    }
                } else if wy >= region.min_y()
                    && !blocks::is_solid(region.get_block(wx, wy - 1, wz))
                {
                    let _ = region.set_block(wx, wy, wz, cave_air);
                } else if blocks::is_solid(cur) && blocks::state_to_block(cur) != chest_bid {
                    let wall_st = if dy == -1 && rng.next_int_bound(4) != 0 {
                        mossy
                    } else {
                        cobble
                    };
                    safe_set_block_replaceable(region, wx, wy, wz, wall_st);
                }
            }
        }
    }

    for _ in 0..2 {
        for _ in 0..3 {
            let cx = origin[0] + rng.next_int_bound(xr * 2 + 1) - xr;
            let cy = origin[1];
            let cz = origin[2] + rng.next_int_bound(zr * 2 + 1) - zr;
            if blocks::is_air(region.get_block(cx, cy, cz)) {
                let wall_count = Direction::HORIZONTAL
                    .iter()
                    .filter(|d| {
                        let s = d.step();
                        blocks::is_solid(region.get_block(cx + s[0], cy, cz + s[2]))
                    })
                    .count();
                if wall_count == 1 {
                    let oriented_chest = reorient_chest(region, [cx, cy, cz], chest);
                    safe_set_block_replaceable(region, cx, cy, cz, oriented_chest);
                    if blocks::state_to_block(region.get_block(cx, cy, cz)) == chest_bid {
                        let loot_seed = rng.next_long();
                        region.set_loot_chest(cx, cy, cz, LootTableId::SimpleDungeon, loot_seed);
                    }
                    break;
                }
            }
        }
    }

    safe_set_block_replaceable(region, origin[0], origin[1], origin[2], spawner);
    let mobs = [
        SpawnerEntity::Skeleton,
        SpawnerEntity::Zombie,
        SpawnerEntity::Zombie,
        SpawnerEntity::Spider,
    ];
    let mob = mobs[rng.next_int_bound(mobs.len() as i32) as usize];
    if blocks::state_to_block(region.get_block(origin[0], origin[1], origin[2])) == spawner_bid {
        region.set_spawner(origin[0], origin[1], origin[2], mob);
    }
    true
}

#[inline]
fn multiface_has_face(state: VanillaBlockState, dir: Direction) -> bool {
    blocks::get_property(state, dir.as_str()) == Some("true")
}

fn multiface_state_for_placement(
    region: &dyn WorldGenRegion,
    base_block: VanillaBlockState,
    old_state: VanillaBlockState,
    pos: [i32; 3],
    dir: Direction,
) -> Option<VanillaBlockState> {
    let base_bid = blocks::state_to_block(base_block);
    let old_is_same = blocks::state_to_block(old_state) == base_bid;
    if old_is_same && multiface_has_face(old_state, dir) {
        return None;
    }
    let s = dir.step();
    let nb = region.get_block(pos[0] + s[0], pos[1] + s[1], pos[2] + s[2]);
    if !is_face_sturdy(nb, dir.opposite()) {
        return None;
    }
    let mut new_state = if old_is_same {
        old_state
    } else if is_source_water(old_state) {
        blocks::with_waterlogged(base_block, true).unwrap_or(base_block)
    } else {
        base_block
    };
    new_state = blocks::with_property(new_state, dir.as_str(), "true").unwrap_or(new_state);
    Some(new_state)
}

fn multiface_spread_from_face_toward_random_direction(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    base_block: VanillaBlockState,
    state: VanillaBlockState,
    pos: [i32; 3],
    starting_face: Direction,
) -> bool {
    let base_bid = blocks::state_to_block(base_block);
    let mut spread_dirs = Direction::ALL;
    shuffle_slice(&mut spread_dirs, rng);
    for spread_dir in spread_dirs {
        if spread_dir.axis_str() == starting_face.axis_str() {
            continue;
        }
        if !multiface_has_face(state, starting_face) || multiface_has_face(state, spread_dir) {
            continue;
        }
        let sd = spread_dir.step();
        let sf = starting_face.step();
        let candidates = [
            (pos, spread_dir),
            (
                [pos[0] + sd[0], pos[1] + sd[1], pos[2] + sd[2]],
                starting_face,
            ),
            (
                [
                    pos[0] + sd[0] + sf[0],
                    pos[1] + sd[1] + sf[1],
                    pos[2] + sd[2] + sf[2],
                ],
                spread_dir.opposite(),
            ),
        ];
        for (spread_pos, spread_face) in candidates {
            let existing = region.get_block(spread_pos[0], spread_pos[1], spread_pos[2]);
            let can_replace = blocks::is_air(existing)
                || blocks::state_to_block(existing) == base_bid
                || is_source_water(existing);
            if can_replace
                && let Some(spread_st) = multiface_state_for_placement(
                    region,
                    base_block,
                    existing,
                    spread_pos,
                    spread_face,
                )
            {
                let _ = region.set_block(spread_pos[0], spread_pos[1], spread_pos[2], spread_st);
                return true;
            }
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn multiface_place_growth_if_possible(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    base_block: VanillaBlockState,
    pos: [i32; 3],
    old_state: VanillaBlockState,
    placement_directions: &[Direction],
    spread_chance: f32,
    can_place_on: BlockSetSpec,
) -> bool {
    let mut chosen: Option<Direction> = None;
    for &dir in placement_directions {
        let s = dir.step();
        let nb = region.get_block(pos[0] + s[0], pos[1] + s[1], pos[2] + s[2]);
        if block_set_contains(nb, can_place_on) {
            chosen = Some(dir);
            break;
        }
    }
    let Some(placement_dir) = chosen else {
        return false;
    };
    let Some(new_state) =
        multiface_state_for_placement(region, base_block, old_state, pos, placement_dir)
    else {
        return false;
    };
    let _ = region.set_block(pos[0], pos[1], pos[2], new_state);
    if rng.next_float() < spread_chance {
        multiface_spread_from_face_toward_random_direction(
            region,
            rng,
            base_block,
            new_state,
            pos,
            placement_dir,
        );
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn place_multiface_growth(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
    block: VanillaBlockState,
    search_range: i32,
    on_floor: bool,
    on_ceiling: bool,
    on_wall: bool,
    spread_chance: f32,
    can_place_on: BlockSetSpec,
) -> bool {
    let water_bid = def_state("water").and_then(blocks::state_to_block);
    let is_air_or_water_block = |st: VanillaBlockState| -> bool {
        blocks::is_air(st) || blocks::state_to_block(st) == water_bid
    };
    let origin_state = region.get_block(origin[0], origin[1], origin[2]);
    if !is_air_or_water_block(origin_state) {
        return false;
    }

    let mut valid_dirs = Vec::with_capacity(6);
    if on_ceiling {
        valid_dirs.push(Direction::Up);
    }
    if on_floor {
        valid_dirs.push(Direction::Down);
    }
    if on_wall {
        valid_dirs.extend_from_slice(&Direction::HORIZONTAL);
    }
    if valid_dirs.is_empty() {
        return false;
    }

    let mut search_directions = valid_dirs.clone();
    shuffle_slice(&mut search_directions, rng);

    if multiface_place_growth_if_possible(
        region,
        rng,
        block,
        origin,
        origin_state,
        &search_directions,
        spread_chance,
        can_place_on,
    ) {
        return true;
    }

    let place_bid = blocks::state_to_block(block);
    for search_dir in search_directions {
        let excluded = search_dir.opposite();
        let mut placement_dirs: Vec<Direction> = valid_dirs
            .iter()
            .copied()
            .filter(|&d| d != excluded)
            .collect();
        shuffle_slice(&mut placement_dirs, rng);
        let s = search_dir.step();
        let pos = [origin[0] + s[0], origin[1] + s[1], origin[2] + s[2]];
        for _ in 0..search_range {
            let st = region.get_block(pos[0], pos[1], pos[2]);
            if !is_air_or_water_block(st) && blocks::state_to_block(st) != place_bid {
                break;
            }
            if multiface_place_growth_if_possible(
                region,
                rng,
                block,
                pos,
                st,
                &placement_dirs,
                spread_chance,
                can_place_on,
            ) {
                return true;
            }
        }
    }
    false
}

fn place_replace_blobs(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
    target: VanillaBlockState,
    state: VanillaBlockState,
    radius_dist: usize,
) -> bool {
    let min_y = region.min_y();
    let mut y = origin[1];
    while y > min_y + 1 {
        let cur = region.get_block(origin[0], y, origin[2]);
        if blocks::state_to_block(cur) == blocks::state_to_block(target) {
            break;
        }
        y -= 1;
    }
    if y <= min_y + 1 {
        return false;
    }
    let rx = eval_int_dist(radius_dist, rng);
    let ry = eval_int_dist(radius_dist, rng);
    let rz = eval_int_dist(radius_dist, rng);
    let max_d = rx.max(ry).max(rz);
    let mut any = false;
    for dx in -rx..=rx {
        for dy in -ry..=ry {
            for dz in -rz..=rz {
                if dx.abs() + dy.abs() + dz.abs() <= max_d
                    && blocks::state_to_block(region.get_block(
                        origin[0] + dx,
                        y + dy,
                        origin[2] + dz,
                    )) == blocks::state_to_block(target)
                    && region.set_block(origin[0] + dx, y + dy, origin[2] + dz, state)
                {
                    any = true;
                }
            }
        }
    }
    any
}

// The current ore predicates depend only on the block ID and three
// height bands. Compile the original tests, including their precedence,
// once per encountered block. Fall back if new rules split a band or
// use individual block states. Slot order is the original target order.
const ORE_BANDS: [(i32, i32); 3] = [(-64, -1), (0, 8), (9, 319)];

fn ore_masks() -> &'static [[u64; 3]] {
    use super::tags_and_bsps::{RULE_TESTS, StaticRuleTest};
    static MASKS: OnceLock<Vec<[u64; 3]>> = OnceLock::new();
    MASKS.get_or_init(|| {
        let compatible = RULE_TESTS.iter().all(|test| match *test {
            StaticRuleTest::BlockStateMatch(_) => false,
            StaticRuleTest::HeightMatch {
                min_inclusive,
                max_inclusive,
            } => {
                let lo = min_inclusive.resolve_y(-64, 384, 63);
                let hi = max_inclusive.resolve_y(-64, 384, 63);
                ORE_BANDS
                    .iter()
                    .all(|&(a, b)| b < lo || a > hi || (lo <= a && b <= hi))
            }
            StaticRuleTest::AlwaysTrue
            | StaticRuleTest::BlockMatch(_)
            | StaticRuleTest::TagMatch(_)
            | StaticRuleTest::MatchingBlocks { .. }
            | StaticRuleTest::AllOf { .. }
            | StaticRuleTest::AnyOf { .. }
            | StaticRuleTest::Not(_) => true,
        });
        if !compatible || ORE_TARGETS.len() > 64 {
            return Vec::new();
        }
        // Block state and horizontal location cannot affect these rules.
        // Resolve the three masks per block once, outside every vein walk.
        blocks::BLOCKS
            .iter()
            .map(|block| {
                ORE_BANDS.map(|(height, _)| {
                    let mut mask = 0;
                    for (i, target) in ORE_TARGETS.iter().enumerate() {
                        if eval_rule_test(target.target, block.default_state, [0, height, 0]) {
                            mask |= 1_u64 << i;
                        }
                    }
                    mask
                })
            })
            .collect()
    })
}

#[inline]
fn ore_target(
    table: &[[u64; 3]],
    start: usize,
    len: usize,
    current: VanillaBlockState,
    pos: [i32; 3],
) -> Option<VanillaBlockState> {
    if len == 0 {
        return None;
    }
    let y = pos[1];
    if (-64..=319).contains(&y)
        && let Some(id) = blocks::state_to_block(current)
        && let Some(masks) = table.get(usize::from(id.0))
    {
        let band = usize::from(y >= 0) + usize::from(y > 8);
        let offset = (masks[band] >> start).trailing_zeros() as usize;
        return (offset < len).then(|| ORE_TARGETS[start + offset].state);
    }
    ORE_TARGETS[start..start + len]
        .iter()
        .find(|tg| eval_rule_test(tg.target, current, pos))
        .map(|tg| tg.state)
}

// Keep the original sphere and X/Y/Z order. The current largest ore
// feature has 64 spheres, radius <= 4.5 and a 26×14×26 search volume.
// One word per X/Y row lets overlapping spheres skip whole spans of
// already tested Z coordinates without changing the random stream.
// Vein centers follow a single line segment, monotonically along each
// axis. Radii are in [0.5, 0.5 + size / 16]. Once the squared distance
// reaches the greatest possible squared radius difference, no later
// sphere can contain this one or be contained by it.
fn prune_ore_spheres(spheres: &mut [(f64, f64, f64, f64)]) {
    let largest = 0.5 + spheres.len() as f64 / 16.0;
    for i in 0..spheres.len().saturating_sub(1) {
        let (a, rest) = spheres.split_at_mut(i + 1);
        let (x, y, z, r) = a[i];
        if r <= 0.0 {
            continue;
        }
        let bound = (largest - r).max(r - 0.5);
        for other in rest {
            if other.3 <= 0.0 {
                continue;
            }
            let dx = x - other.0;
            let dy = y - other.1;
            let dz = z - other.2;
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 >= bound * bound {
                break;
            }
            let dr = r - other.3;
            if dr * dr > d2 {
                if dr > 0.0 {
                    other.3 = -1.0;
                } else {
                    a[i].3 = -1.0;
                    break;
                }
            }
        }
    }
}

fn visit_ore_cells(
    spheres: &[(f64, f64, f64, f64)],
    start: [i32; 3],
    shape: [i32; 2],
    world_y: std::ops::Range<i32>,
    grouped: bool,
    mut visit: impl FnMut(i32, i32, i32),
) {
    let [x_start, y_start, z_start] = start;
    let [width, height] = shape;
    if spheres.len() > 64 || width > 26 || height > 14 {
        visit_ore_cells_general(spheres, start, shape, world_y, visit);
        return;
    }
    let mut tested = [0_u32; 26 * 14];
    let mut columns = [[0_u16; 26]; 26];
    for &(sx, sy, sz, r) in spheres {
        if r < 0.0 {
            continue;
        }
        // A sphere with radius at most one can reach only the two
        // block centers bracketing its center on each axis. Test those
        // eight points directly, retaining X, Y, Z order and the same
        // divisions as the full walk. A point exactly on a face is out.
        if r <= 1.0 && !grouped {
            let pair = |s: f64| {
                let k = s.floor() as i32;
                let lo = k - i32::from(s < f64::from(k) + 0.5);
                let square = |b| {
                    let d = (f64::from(b) + 0.5 - s) / r;
                    d * d
                };
                (lo, [square(lo), square(lo + 1)])
            };
            let (x, xs) = pair(sx);
            let (y, ys) = pair(sy);
            let (z, zs) = pair(sz);
            let shift = z - z_start;
            if shift >= 0
                && shift + 1 < width
                && x >= x_start
                && x + 1 < x_start + width
                && y >= y_start
                && y + 1 < y_start + height
                && y >= world_y.start
                && y + 1 < world_y.end
            {
                let first = (x - x_start + (y - y_start) * width) as usize;
                for (dx, x2) in xs.into_iter().enumerate() {
                    for (dy, y2) in ys.into_iter().enumerate() {
                        let xy = x2 + y2;
                        let hits = u32::from(xy + zs[0] < 1.0) | (u32::from(xy + zs[1] < 1.0) << 1);
                        let row = &mut tested[first + dx + dy * width as usize];
                        let mut bits = (hits << shift) & !*row;
                        *row |= bits;
                        while bits != 0 {
                            let bz = z_start + bits.trailing_zeros() as i32;
                            bits &= bits - 1;
                            visit(x + dx as i32, y + dy as i32, bz);
                        }
                    }
                }
                continue;
            }
        }
        // Only centers at k + 0.5 can be inside. Keep both endpoints
        // inclusive even when rounding lands on a half-integer. The
        // normalized distance test below still decides membership.
        let lower = |s: f64| {
            let v = s - r - 0.5;
            let k = v as i32;
            k.saturating_add(i32::from(f64::from(k) < v))
        };
        let upper = |s: f64| {
            let v = s + r - 0.5;
            let k = v as i32;
            k.saturating_sub(i32::from(f64::from(k) > v))
        };
        let min_bx = lower(sx).max(x_start);
        let min_by = lower(sy).max(y_start).max(world_y.start);
        let min_bz = lower(sz).max(z_start);
        let max_bx = upper(sx).min(x_start + width - 1);
        let max_by = upper(sy).min(world_y.end - 1);
        let max_bz = upper(sz).min(z_start + width - 1);
        if max_bx < min_bx || max_by < min_by || max_bz < min_bz {
            continue;
        }
        // The 64-step limit gives a maximum diameter of nine blocks.
        // Evaluate each normalized displacement only once per sphere.
        // The bounded vein has a radius of at most 4.5. Evaluate distances
        // in fixed groups so pairs of divisions can share a vector instruction.
        // Unused lanes are clipped by the ranges and the Z span below.
        let squared = |lo: i32, hi: i32, center: f64| {
            let mut out = [0.0; 12];
            let first = f64::from(lo) + 0.5;
            let mut group = |base: usize| {
                for i in 0..4 {
                    let d = (first + (base + i) as f64 - center) / r;
                    out[base + i] = d * d;
                }
            };
            group(0);
            if hi - lo >= 4 {
                group(4);
            }
            if hi - lo >= 8 {
                group(8);
            }
            out
        };
        let x_squared = squared(min_bx, max_bx, sx);
        let y_squared = squared(min_by, max_by, sy);
        let z_squared = squared(min_bz, max_bz, sz);
        if grouped {
            // Unconditional replacement inspects only the current cell.
            // Union the spheres into Y masks so each touched column is
            // visited once. Keep (x² + y²) + z² in the exact original order.
            let count = max_by - min_by + 1;
            let span = (1_u16 << count) - 1;
            for (&x2, bx) in x_squared.iter().zip(min_bx..=max_bx) {
                let row = &mut columns[(bx - x_start) as usize];
                let xy = y_squared.map(|y2| x2 + y2);
                for (&z2, bz) in z_squared.iter().zip(min_bz..=max_bz) {
                    let group = |i: usize| {
                        u16::from(xy[i] + z2 < 1.0)
                            | (u16::from(xy[i + 1] + z2 < 1.0) << 1)
                            | (u16::from(xy[i + 2] + z2 < 1.0) << 2)
                            | (u16::from(xy[i + 3] + z2 < 1.0) << 3)
                    };
                    let mut mask = group(0);
                    if count > 4 {
                        mask |= group(4) << 4;
                    }
                    if count > 8 {
                        mask |= group(8) << 8;
                    }
                    row[(bz - z_start) as usize] |= (mask & span) << (min_by - y_start);
                }
            }
            continue;
        }
        let shift = min_bz - z_start;
        let width_z = max_bz - min_bz + 1;
        let span = ((1_u32 << width_z) - 1) << shift;
        for (&x2, bx) in x_squared.iter().zip(min_bx..=max_bx) {
            for (&y2, by) in y_squared.iter().zip(min_by..=max_by) {
                let row = ((bx - x_start) + (by - y_start) * width) as usize;
                let mut remaining = span & !tested[row];
                if remaining == 0 {
                    continue;
                }
                let xy = x2 + y2;
                // Form masks in fours, then visit only new cells in the
                // original order. The span clips all padding in the last lane.
                let group = |i: usize| {
                    u32::from(xy + z_squared[i] < 1.0)
                        | (u32::from(xy + z_squared[i + 1] < 1.0) << 1)
                        | (u32::from(xy + z_squared[i + 2] < 1.0) << 2)
                        | (u32::from(xy + z_squared[i + 3] < 1.0) << 3)
                };
                let mut mask = group(0);
                if width_z > 4 {
                    mask |= group(4) << 4;
                }
                if width_z > 8 {
                    mask |= group(8) << 8;
                }
                remaining &= mask << shift;
                tested[row] |= remaining;
                while remaining != 0 {
                    let bit = remaining.trailing_zeros() as i32;
                    remaining &= remaining - 1;
                    visit(bx, by, z_start + bit);
                }
            }
        }
    }
    if grouped {
        for (row, x) in columns.iter().zip(0..width) {
            for (&mask, z) in row.iter().zip(0..width) {
                let mut bits = mask;
                while bits != 0 {
                    let y = bits.trailing_zeros() as i32;
                    bits &= bits - 1;
                    visit(x_start + x, y_start + y, z_start + z);
                }
            }
        }
    }
}

fn visit_ore_cells_general(
    spheres: &[(f64, f64, f64, f64)],
    [x_start, y_start, z_start]: [i32; 3],
    [size_xz, size_y]: [i32; 2],
    world_y: std::ops::Range<i32>,
    mut visit: impl FnMut(i32, i32, i32),
) {
    let bitset_len = (size_xz.max(1) * size_y.max(1) * size_xz.max(1)) as usize;
    let mut tested = vec![false; bitset_len];
    for &(sx, sy, sz, r) in spheres {
        if r < 0.0 {
            continue;
        }
        let min_bx = ((sx - r).floor() as i32).max(x_start);
        let min_by = ((sy - r).floor() as i32).max(y_start);
        let min_bz = ((sz - r).floor() as i32).max(z_start);
        let max_bx = ((sx + r).floor() as i32).max(min_bx);
        let max_by = ((sy + r).floor() as i32).max(min_by);
        let max_bz = ((sz + r).floor() as i32).max(min_bz);
        for bx in min_bx..=max_bx {
            let dx = (f64::from(bx) + 0.5 - sx) / r;
            if dx * dx >= 1.0 {
                continue;
            }
            for by in min_by..=max_by {
                let dy = (f64::from(by) + 0.5 - sy) / r;
                if dx * dx + dy * dy >= 1.0 {
                    continue;
                }
                for bz in min_bz..=max_bz {
                    let dz = (f64::from(bz) + 0.5 - sz) / r;
                    if dx * dx + dy * dy + dz * dz < 1.0 && world_y.contains(&by) {
                        let bit_idx = ((bx - x_start)
                            + (by - y_start) * size_xz
                            + (bz - z_start) * size_xz * size_y)
                            as usize;
                        if bit_idx >= tested.len() {
                            tested.resize(bit_idx + 1, false);
                        }
                        if tested[bit_idx] {
                            continue;
                        }
                        tested[bit_idx] = true;
                        visit(bx, by, bz);
                    }
                }
            }
        }
    }
}

// Each bounded vein uses the same sequence of interpolation fractions
// and radius weights for its size. No random values enter this table.
fn ore_step(i: i32, size: i32) -> (f64, f64) {
    let step = i as f32 / size as f32;
    let weight = (std::f32::consts::PI * step).sin() + 1.0;
    (f64::from(step), f64::from(weight))
}

fn vein_profile(size: i32) -> Option<&'static [(f64, f64)]> {
    type Steps = OnceLock<Box<[(f64, f64)]>>;
    static PROFILES: [Steps; 64] = [const { OnceLock::new() }; 64];
    let slot = PROFILES.get(usize::try_from(size).ok()?.checked_sub(1)?)?;
    Some(slot.get_or_init(|| (0..size).map(|i| ore_step(i, size)).collect()))
}

struct OreSettings {
    size: i32,
    discard_air: f32,
    targets_start: usize,
    targets_len: usize,
}

fn place_ore<R: WorldGenRegion + ?Sized>(
    region: &mut R,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
    settings: OreSettings,
    scattered: bool,
) -> bool {
    let OreSettings {
        size,
        discard_air,
        targets_start,
        targets_len,
    } = settings;
    let targets = &ORE_TARGETS[targets_start..targets_start + targets_len];
    if targets.is_empty() || size <= 0 {
        return false;
    }
    if scattered {
        let count = rng.next_int_bound(size + 1);
        let mut any = false;
        for i in 0..count {
            let spread = i.min(7);
            let px = origin[0] + tri_offset(rng, spread);
            let py = origin[1] + tri_offset(rng, spread);
            let pz = origin[2] + tri_offset(rng, spread);
            let cur = region.get_block(px, py, pz);
            for tg in targets {
                if eval_rule_test(tg.target, cur, [px, py, pz]) {
                    if (discard_air == 0.0
                        || !is_air_adjacent(region, px, py, pz)
                        || rng.next_float() >= discard_air)
                        && region.set_block(px, py, pz, tg.state)
                    {
                        any = true;
                    }
                    break;
                }
            }
        }
        return any;
    }

    let dir = rng.next_float() * std::f32::consts::PI;
    let spread_xy = (size as f32) / 8.0;
    let max_rad = ((((size as f32) / 16.0 * 2.0 + 1.0) / 2.0).ceil()) as i32;
    let x0 = f64::from(origin[0]) + f64::from(dir.sin()) * f64::from(spread_xy);
    let x1 = f64::from(origin[0]) - f64::from(dir.sin()) * f64::from(spread_xy);
    let z0 = f64::from(origin[2]) + f64::from(dir.cos()) * f64::from(spread_xy);
    let z1 = f64::from(origin[2]) - f64::from(dir.cos()) * f64::from(spread_xy);
    let y0 = f64::from(origin[1] + rng.next_int_bound(3) - 2);
    let y1 = f64::from(origin[1] + rng.next_int_bound(3) - 2);
    let x_start = origin[0] - spread_xy.ceil() as i32 - max_rad;
    let y_start = origin[1] - 2 - max_rad;
    let z_start = origin[2] - spread_xy.ceil() as i32 - max_rad;
    let size_xz = 2 * (spread_xy.ceil() as i32 + max_rad);
    let size_y = 2 * (2 + max_rad);

    if y_start > region.ocean_floor_ceiling() {
        return false;
    }
    let mut ok = false;
    'probe: for xp in x_start..=(x_start + size_xz) {
        for zp in z_start..=(z_start + size_xz) {
            if y_start <= region.get_height(HeightmapType::OceanFloorWg, xp, zp) {
                ok = true;
                break 'probe;
            }
        }
    }
    if !ok {
        return false;
    }

    let steps = vein_profile(size);
    let mut spheres = Vec::with_capacity(size as usize);
    for i in 0..size {
        let (step, weight) = steps.map_or_else(|| ore_step(i, size), |s| s[i as usize]);
        let sx = x0 + (x1 - x0) * step;
        let sy = y0 + (y1 - y0) * step;
        let sz = z0 + (z1 - z0) * step;
        let rnd = rng.next_double() * f64::from(size) / 16.0;
        let r = (weight * rnd + 1.0) / 2.0;
        spheres.push((sx, sy, sz, r));
    }

    prune_ore_spheres(&mut spheres);

    let min_world_y = region.min_y();
    let max_world_y = min_world_y + (region.height() as i32);
    let mut placed = false;
    let table = ore_masks();
    let grouped = size >= 32 && discard_air == 0.0 && region.staged_window().is_some();
    visit_ore_cells(
        &spheres,
        [x_start, y_start, z_start],
        [size_xz, size_y],
        min_world_y..max_world_y,
        grouped,
        |bx, by, bz| {
            let Some(cur) = region.block_in_bounds(bx, by, bz) else {
                return;
            };
            if let Some(state) = ore_target(table, targets_start, targets_len, cur, [bx, by, bz]) {
                let skip = discard_air > 0.0
                    && (discard_air >= 1.0 || rng.next_float() < discard_air)
                    && is_air_adjacent(region, bx, by, bz);
                if !skip && region.set_block(bx, by, bz, state) {
                    placed = true;
                }
            }
        },
    );
    placed
}

#[inline]
fn tri_offset(rng: &mut WorldgenRandom, spread: i32) -> i32 {
    // A zero-width first attempt still consumes both draws. Java rounds
    // a negative half toward positive infinity.
    let offset = (rng.next_float() - rng.next_float()) * (spread as f32);
    (f64::from(offset) + 0.5).floor() as i32
}

#[inline]
fn is_air_adjacent<R: WorldGenRegion + ?Sized>(region: &R, x: i32, y: i32, z: i32) -> bool {
    Direction::ALL.iter().any(|d| {
        let s = d.step();
        blocks::is_air(region.get_block(x + s[0], y + s[1], z + s[2]))
    })
}

#[allow(clippy::too_many_arguments)]
fn place_projected_patch(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    block: usize,
    project_through: usize,
    size_dist: usize,
    max_proj_h: i32,
) -> bool {
    let rad = eval_int_dist(size_dist, rng);
    let mut placed = false;
    for dx in -rad..=rad {
        for dz in -rad..=rad {
            if dx * dx + dz * dz > rad * rad {
                continue;
            }
            if rng.next_float() < 0.35 {
                continue;
            }
            let x = origin[0] + dx;
            let z = origin[2] + dz;
            let mut y = origin[1];
            for _ in 0..max_proj_h {
                if !eval_block_predicate(project_through, region, eval, [x, y, z]) {
                    break;
                }
                y -= 1;
            }
            let target = [x, y + 1, z];
            if blocks::is_air(region.get_block(target[0], target[1], target[2]))
                && blocks::is_solid(region.get_block(target[0], target[1] - 1, target[2]))
            {
                let st = eval_bsp(block, region, rng, eval, target);
                if eval_would_survive(st, region, target[0], target[1], target[2])
                    && region.set_block(target[0], target[1], target[2], st)
                {
                    placed = true;
                }
            }
        }
    }
    placed
}

#[allow(clippy::too_many_arguments)]
fn place_random_neighbor_spread(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    block: usize,
    accepted_start: usize,
    accepted_len: usize,
    can_replace: usize,
    attempts_dist: usize,
    xz_off_dist: usize,
    y_off_dist: usize,
) -> bool {
    let attempts = eval_int_dist(attempts_dist, rng).max(1);
    let accepted = block_id_list_slice(accepted_start, accepted_len);
    let seed = eval_bsp(block, region, rng, eval, origin);
    let mut placed = region.set_block(origin[0], origin[1], origin[2], seed);
    for _ in 0..attempts {
        let p = [
            origin[0] + eval_int_dist(xz_off_dist, rng),
            origin[1] + eval_int_dist(y_off_dist, rng),
            origin[2] + eval_int_dist(xz_off_dist, rng),
        ];
        if !eval_block_predicate(can_replace, region, eval, p) {
            continue;
        }
        let neighbors = Direction::ALL.iter().filter(|d| {
            let s = d.step();
            blocks::state_to_block(region.get_block(p[0] + s[0], p[1] + s[1], p[2] + s[2]))
                .is_some_and(|b| accepted.contains(&b.0))
        });
        // Keep branches connected to exactly one existing block.
        if neighbors.take(2).count() == 1 {
            let st = eval_bsp(block, region, rng, eval, p);
            if region.set_block(p[0], p[1], p[2], st) {
                placed = true;
            }
        }
    }
    placed
}

#[allow(clippy::too_many_arguments)]
fn place_root_system(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    tree_feature: super::data_placed::PlacedRef,
    req_v_space: i32,
    level_test_dist: i32,
    max_level_dev: i32,
    root_radius: i32,
    root_replaceable: BlockTagId,
    root_provider: usize,
    root_attempts: i32,
    root_col_max_h: i32,
    hang_radius: i32,
    hang_v_span: i32,
    hang_provider: usize,
    hang_attempts: i32,
    allowed_v_water: i32,
    allowed_tree_pos: usize,
) -> bool {
    if !blocks::is_air(region.get_block(origin[0], origin[1], origin[2])) {
        return false;
    }
    let mut working_pos = origin;
    let mut placed_tree = false;
    let horiz_2d = [
        Direction::South,
        Direction::West,
        Direction::North,
        Direction::East,
    ];
    for y_step in 0..root_col_max_h {
        working_pos[1] += 1;
        if region.get_height(HeightmapType::WorldSurface, working_pos[0], working_pos[2])
            < working_pos[1]
        {
            break;
        }
        if eval_block_predicate(allowed_tree_pos, region, eval, working_pos) {
            let space_ok = (1..=req_v_space).all(|dy| {
                let st = region.get_block(working_pos[0], working_pos[1] + dy, working_pos[2]);
                blocks::is_air(st) || (dy < allowed_v_water && is_water_fluid(st))
            });
            let level_ok = if space_ok && level_test_dist > 0 {
                horiz_2d.iter().all(|d| {
                    let s = d.step();
                    let cx = working_pos[0] + s[0] * level_test_dist;
                    let cz = working_pos[2] + s[2] * level_test_dist;
                    !blocks::is_air(region.get_block(cx, working_pos[1] - max_level_dev, cz))
                        && blocks::is_air(region.get_block(cx, working_pos[1] + max_level_dev, cz))
                })
            } else {
                space_ok
            };
            if level_ok {
                let below = region.get_block(working_pos[0], working_pos[1] - 1, working_pos[2]);
                if is_lava_fluid(below) || !blocks::is_solid(below) {
                    break;
                }
                if place_placed_ref(tree_feature, region, rng, eval, working_pos) {
                    let target_height = origin[1] + y_step;
                    for y in origin[1]..target_height {
                        for _ in 0..root_attempts {
                            let rx = origin[0] + rng.next_int_bound(root_radius)
                                - rng.next_int_bound(root_radius);
                            let rz = origin[2] + rng.next_int_bound(root_radius)
                                - rng.next_int_bound(root_radius);
                            if block_in_tag(region.get_block(rx, y, rz), root_replaceable) {
                                let st = eval_bsp(root_provider, region, rng, eval, [rx, y, rz]);
                                let _ = region.set_block(rx, y, rz, st);
                            }
                        }
                    }
                    placed_tree = true;
                    break;
                }
            }
        }
    }
    if placed_tree {
        for _ in 0..hang_attempts {
            let rx = origin[0] + rng.next_int_bound(hang_radius) - rng.next_int_bound(hang_radius);
            let ry = origin[1] + rng.next_int_bound(hang_v_span) - rng.next_int_bound(hang_v_span);
            let rz = origin[2] + rng.next_int_bound(hang_radius) - rng.next_int_bound(hang_radius);
            if blocks::is_air(region.get_block(rx, ry, rz)) {
                let target_state = eval_bsp(hang_provider, region, rng, eval, [rx, ry, rz]);
                if eval_would_survive(target_state, region, rx, ry, rz)
                    && is_face_sturdy(region.get_block(rx, ry + 1, rz), Direction::Down)
                {
                    let _ = region.set_block(rx, ry, rz, target_state);
                }
            }
        }
    }
    true
}

fn build_named_pos_nbt(id: &str, pos: [i32; 3]) -> Vec<u8> {
    let mut nbt = Vec::with_capacity(64);
    nbt.push(0x0a);
    nbt.push(8);
    push_nbt_str(&mut nbt, "id");
    push_nbt_str(&mut nbt, id);
    for (k, v) in [("x", pos[0]), ("y", pos[1]), ("z", pos[2])] {
        nbt.push(3);
        push_nbt_str(&mut nbt, k);
        nbt.extend_from_slice(&v.to_be_bytes());
    }
    nbt.push(0x00);
    nbt
}

#[inline]
fn is_sculk_replaceable_block(state: VanillaBlockState) -> bool {
    block_in_tag(state, BlockTagId::BaseStoneOverworld)
        || block_in_tag(state, BlockTagId::Dirt)
        || block_in_tag(state, BlockTagId::Terracotta)
        || block_in_tag(state, BlockTagId::Nylium)
        || block_in_tag(state, BlockTagId::BaseStoneNether)
        || matches!(
            state_block_name(state),
            Some(
                "sand"
                    | "red_sand"
                    | "gravel"
                    | "soul_sand"
                    | "soul_soil"
                    | "calcite"
                    | "smooth_basalt"
                    | "clay"
                    | "dripstone_block"
                    | "end_stone"
                    | "red_sandstone"
                    | "sandstone"
                    | "sulfur"
                    | "cinnabar"
            )
        )
}

#[inline]
fn is_sculk_replaceable_world_gen(state: VanillaBlockState) -> bool {
    is_sculk_replaceable_block(state)
        || matches!(
            state_block_name(state),
            Some(
                "deepslate_bricks"
                    | "deepslate_tiles"
                    | "cobbled_deepslate"
                    | "cracked_deepslate_bricks"
                    | "cracked_deepslate_tiles"
                    | "polished_deepslate"
            )
        )
}

#[derive(Clone, Copy)]
struct SculkBlocks {
    sculk: VanillaBlockState,
    sculk_bid: Option<BlockId>,
    vein: VanillaBlockState,
    vein_bid: Option<BlockId>,
    catalyst_bid: Option<BlockId>,
    moving_piston_bid: Option<BlockId>,
    shrieker: VanillaBlockState,
    shrieker_bid: Option<BlockId>,
    sensor: VanillaBlockState,
    sensor_bid: Option<BlockId>,
    water: VanillaBlockState,
    air: VanillaBlockState,
}

impl SculkBlocks {
    fn load() -> Option<Self> {
        let sculk = def_state("sculk")?;
        let vein = def_state("sculk_vein")?;
        let raw_shrieker = def_state("sculk_shrieker")?;
        let shrieker =
            blocks::with_property(raw_shrieker, "can_summon", "true").unwrap_or(raw_shrieker);
        let sensor = def_state("sculk_sensor")?;
        let water = def_state("water")?;
        let air = def_state("air")?;
        Some(Self {
            sculk,
            sculk_bid: blocks::state_to_block(sculk),
            vein,
            vein_bid: blocks::state_to_block(vein),
            catalyst_bid: blocks::block_from_name("sculk_catalyst"),
            moving_piston_bid: blocks::block_from_name("moving_piston"),
            shrieker,
            shrieker_bid: blocks::state_to_block(shrieker),
            sensor,
            sensor_bid: blocks::state_to_block(sensor),
            water,
            air,
        })
    }

    #[inline]
    fn is_sculk(&self, st: VanillaBlockState) -> bool {
        blocks::state_to_block(st) == self.sculk_bid
    }

    #[inline]
    fn is_vein(&self, st: VanillaBlockState) -> bool {
        blocks::state_to_block(st) == self.vein_bid
    }

    #[inline]
    fn is_sculk_behaviour(&self, st: VanillaBlockState) -> bool {
        self.is_sculk(st) || self.is_vein(st)
    }
}

#[inline]
fn sculk_available_faces(sb: &SculkBlocks, st: VanillaBlockState) -> u8 {
    if !sb.is_vein(st) {
        return 0;
    }
    let mut mask = 0_u8;
    for (i, d) in Direction::ALL.iter().enumerate() {
        if multiface_has_face(st, *d) {
            mask |= 1 << i;
        }
    }
    mask
}

fn sculk_vein_state_for_placement(
    region: &dyn WorldGenRegion,
    sb: &SculkBlocks,
    old_state: VanillaBlockState,
    pos: [i32; 3],
    dir: Direction,
) -> Option<VanillaBlockState> {
    let old_is_vein = sb.is_vein(old_state);
    if old_is_vein && multiface_has_face(old_state, dir) {
        return None;
    }
    let s = dir.step();
    let nb = region.get_block(pos[0] + s[0], pos[1] + s[1], pos[2] + s[2]);
    if !is_face_sturdy(nb, dir.opposite()) {
        return None;
    }
    let mut new_st = if old_is_vein {
        old_state
    } else if is_source_water(old_state) {
        blocks::with_waterlogged(sb.vein, true).unwrap_or(sb.vein)
    } else {
        sb.vein
    };
    new_st = blocks::with_property(new_st, dir.as_str(), "true").unwrap_or(new_st);
    Some(new_st)
}

fn sculk_vein_can_spread_into(
    region: &dyn WorldGenRegion,
    sb: &SculkBlocks,
    source_pos: [i32; 3],
    placement_pos: [i32; 3],
    placement_dir: Direction,
) -> Option<VanillaBlockState> {
    let s = placement_dir.step();
    let against_state = region.get_block(
        placement_pos[0] + s[0],
        placement_pos[1] + s[1],
        placement_pos[2] + s[2],
    );
    let against_bid = blocks::state_to_block(against_state);
    if against_bid == sb.sculk_bid
        || against_bid == sb.catalyst_bid
        || against_bid == sb.moving_piston_bid
    {
        return None;
    }
    let manhattan = (source_pos[0] - placement_pos[0]).abs()
        + (source_pos[1] - placement_pos[1]).abs()
        + (source_pos[2] - placement_pos[2]).abs();
    if manhattan == 2 {
        let opp = placement_dir.opposite().step();
        let nb_pos = [
            source_pos[0] + opp[0],
            source_pos[1] + opp[1],
            source_pos[2] + opp[2],
        ];
        if is_face_sturdy(
            region.get_block(nb_pos[0], nb_pos[1], nb_pos[2]),
            placement_dir,
        ) {
            return None;
        }
    }
    let existing = region.get_block(placement_pos[0], placement_pos[1], placement_pos[2]);
    if blocks::fluid_at(existing).is_some() && !is_water_fluid(existing) {
        return None;
    }
    if matches!(state_block_name(existing), Some("fire" | "soul_fire")) {
        return None;
    }
    let replaceable = blocks::is_replaceable(existing)
        || blocks::is_air(existing)
        || sb.is_vein(existing)
        || is_source_water(existing);
    if !replaceable {
        return None;
    }
    sculk_vein_state_for_placement(region, sb, existing, placement_pos, placement_dir)
}

fn sculk_vein_spread_all(
    region: &mut dyn WorldGenRegion,
    sb: &SculkBlocks,
    state: VanillaBlockState,
    pos: [i32; 3],
    same_position_only: bool,
) -> bool {
    let mut spread_any = false;
    let is_other_valid = !sb.is_vein(state);
    for from_face in Direction::ALL {
        if !(is_other_valid || multiface_has_face(state, from_face)) {
            continue;
        }
        let sf = from_face.step();
        for spread_dir in Direction::ALL {
            if spread_dir.axis_str() == from_face.axis_str() {
                continue;
            }
            if !is_other_valid
                && (!multiface_has_face(state, from_face) || multiface_has_face(state, spread_dir))
            {
                continue;
            }
            let sd = spread_dir.step();
            if same_position_only {
                if let Some(nst) = sculk_vein_can_spread_into(region, sb, pos, pos, spread_dir)
                    && region.set_block(pos[0], pos[1], pos[2], nst)
                {
                    spread_any = true;
                }
            } else {
                let candidates = [
                    (pos, spread_dir),
                    ([pos[0] + sd[0], pos[1] + sd[1], pos[2] + sd[2]], from_face),
                    (
                        [
                            pos[0] + sd[0] + sf[0],
                            pos[1] + sd[1] + sf[1],
                            pos[2] + sd[2] + sf[2],
                        ],
                        spread_dir.opposite(),
                    ),
                ];
                for (p_pos, p_face) in candidates {
                    if let Some(nst) = sculk_vein_can_spread_into(region, sb, pos, p_pos, p_face) {
                        if region.set_block(p_pos[0], p_pos[1], p_pos[2], nst) {
                            spread_any = true;
                        }
                        break;
                    }
                }
            }
        }
    }
    spread_any
}

fn sculk_vein_regrow(
    region: &mut dyn WorldGenRegion,
    sb: &SculkBlocks,
    pos: [i32; 3],
    existing: VanillaBlockState,
    facings_mask: u8,
) -> bool {
    let mut new_st = sb.vein;
    let mut has_face = false;
    for (i, d) in Direction::ALL.iter().enumerate() {
        if (facings_mask & (1 << i)) == 0 {
            continue;
        }
        let s = d.step();
        let nb = region.get_block(pos[0] + s[0], pos[1] + s[1], pos[2] + s[2]);
        if is_face_sturdy(nb, d.opposite()) {
            new_st = blocks::with_property(new_st, d.as_str(), "true").unwrap_or(new_st);
            has_face = true;
        }
    }
    if !has_face {
        return false;
    }
    if blocks::fluid_at(existing).is_some() {
        new_st = blocks::with_waterlogged(new_st, true).unwrap_or(new_st);
    }
    region.set_block(pos[0], pos[1], pos[2], new_st)
}

fn sculk_vein_on_discharged(
    region: &mut dyn WorldGenRegion,
    sb: &SculkBlocks,
    mut state: VanillaBlockState,
    pos: [i32; 3],
) {
    if !sb.is_vein(state) {
        return;
    }
    for d in Direction::ALL {
        if multiface_has_face(state, d) {
            let s = d.step();
            let nb = region.get_block(pos[0] + s[0], pos[1] + s[1], pos[2] + s[2]);
            if sb.is_sculk(nb) {
                state = blocks::with_property(state, d.as_str(), "false").unwrap_or(state);
            }
        }
    }
    let any_face = Direction::ALL.iter().any(|d| multiface_has_face(state, *d));
    if !any_face {
        let cur = region.get_block(pos[0], pos[1], pos[2]);
        state = if blocks::fluid_at(cur).is_some() {
            sb.water
        } else {
            sb.air
        };
    }
    let _ = region.set_block(pos[0], pos[1], pos[2], state);
}

fn sculk_vein_has_substrate_access(
    region: &dyn WorldGenRegion,
    sb: &SculkBlocks,
    state: VanillaBlockState,
    pos: [i32; 3],
) -> bool {
    if !sb.is_vein(state) {
        return false;
    }
    for d in Direction::ALL {
        if multiface_has_face(state, d) {
            let s = d.step();
            let nb = region.get_block(pos[0] + s[0], pos[1] + s[1], pos[2] + s[2]);
            if is_sculk_replaceable_block(nb) {
                return true;
            }
        }
    }
    false
}

fn sculk_can_place_growth(region: &dyn WorldGenRegion, sb: &SculkBlocks, pos: [i32; 3]) -> bool {
    let above = region.get_block(pos[0], pos[1] + 1, pos[2]);
    if !blocks::is_air(above) && !is_source_water(above) {
        return false;
    }
    let mut inhibitors = 0_i32;
    for dx in -4..=4 {
        for dy in 0..=2 {
            for dz in -4..=4 {
                let st = region.get_block(pos[0] + dx, pos[1] + dy, pos[2] + dz);
                let bid = blocks::state_to_block(st);
                if bid == sb.sensor_bid || bid == sb.shrieker_bid {
                    inhibitors += 1;
                    if inhibitors > 2 {
                        return false;
                    }
                }
            }
        }
    }
    true
}

fn sculk_block_attempt_use_charge(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    sb: &SculkBlocks,
    pos: [i32; 3],
    charge: i32,
    origin_pos: [i32; 3],
) -> i32 {
    const GROWTH_SPAWN_COST: i32 = 50;
    const NO_GROWTH_RADIUS: i32 = 1;
    const CHARGE_DECAY_RATE: i32 = 5;
    const ADDITIONAL_DECAY_RATE: i32 = 10;

    if charge == 0 || rng.next_int_bound(CHARGE_DECAY_RATE) != 0 {
        return charge;
    }
    let dx = pos[0] - origin_pos[0];
    let dy = pos[1] - origin_pos[1];
    let dz = pos[2] - origin_pos[2];
    let dist_sq = dx * dx + dy * dy + dz * dz;
    let is_close = dist_sq < NO_GROWTH_RADIUS * NO_GROWTH_RADIUS;
    if !is_close && sculk_can_place_growth(region, sb, pos) {
        if rng.next_int_bound(GROWTH_SPAWN_COST) < charge {
            let gp = [pos[0], pos[1] + 1, pos[2]];
            let is_shrieker = rng.next_int_bound(11) == 0;
            let mut growth_st = if is_shrieker { sb.shrieker } else { sb.sensor };
            if blocks::fluid_at(region.get_block(gp[0], gp[1], gp[2])).is_some() {
                growth_st = blocks::with_waterlogged(growth_st, true).unwrap_or(growth_st);
            }
            if region.set_block(gp[0], gp[1], gp[2], growth_st) {
                let (be_key, be_id) = if is_shrieker {
                    ("sculk_shrieker", "minecraft:sculk_shrieker")
                } else {
                    ("sculk_sensor", "minecraft:sculk_sensor")
                };
                if let Some(be_type) = blocks::block_entity_type_from_name(be_key) {
                    region.set_block_entity(BlockEntityRecord {
                        pos: BlockPos {
                            x: gp[0],
                            y: gp[1],
                            z: gp[2],
                        },
                        be_type,
                        nbt_payload: build_named_pos_nbt(be_id, gp),
                    });
                }
            }
        }
        (charge - GROWTH_SPAWN_COST).max(0)
    } else if rng.next_int_bound(ADDITIONAL_DECAY_RATE) != 0 {
        charge
    } else {
        let penalty = if is_close {
            1
        } else {
            let outer = ((dist_sq as f32).sqrt() - NO_GROWTH_RADIUS as f32).powi(2);
            let max_reach = ((24 - NO_GROWTH_RADIUS) * (24 - NO_GROWTH_RADIUS)) as f32;
            let dist_factor = (outer / max_reach).min(1.0);
            ((charge as f32) * dist_factor * 0.5).max(1.0) as i32
        };
        charge - penalty
    }
}

fn sculk_vein_attempt_place_sculk(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    sb: &SculkBlocks,
    pos: [i32; 3],
) -> bool {
    let state = region.get_block(pos[0], pos[1], pos[2]);
    let mut dirs = Direction::ALL;
    shuffle_slice(&mut dirs, rng);
    for support in dirs {
        if !multiface_has_face(state, support) {
            continue;
        }
        let s = support.step();
        let support_pos = [pos[0] + s[0], pos[1] + s[1], pos[2] + s[2]];
        let support_state = region.get_block(support_pos[0], support_pos[1], support_pos[2]);
        if is_sculk_replaceable_world_gen(support_state) {
            let _ = region.set_block(support_pos[0], support_pos[1], support_pos[2], sb.sculk);
            let _ = sculk_vein_spread_all(region, sb, sb.sculk, support_pos, false);
            let skip = support.opposite();
            for dir in Direction::ALL {
                if dir == skip {
                    continue;
                }
                let ds = dir.step();
                let vp = [
                    support_pos[0] + ds[0],
                    support_pos[1] + ds[1],
                    support_pos[2] + ds[2],
                ];
                let v_st = region.get_block(vp[0], vp[1], vp[2]);
                if sb.is_vein(v_st) {
                    sculk_vein_on_discharged(region, sb, v_st, vp);
                }
            }
            return true;
        }
    }
    false
}

fn sculk_non_corner_neighbours() -> [[i32; 3]; 18] {
    let mut out = [[0_i32; 3]; 18];
    let mut idx = 0_usize;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                if (dx == 0 || dy == 0 || dz == 0) && !(dx == 0 && dy == 0 && dz == 0) {
                    out[idx] = [dx, dy, dz];
                    idx += 1;
                }
            }
        }
    }
    out
}

fn sculk_is_movement_unobstructed(
    region: &dyn WorldGenRegion,
    from: [i32; 3],
    to: [i32; 3],
) -> bool {
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let dz = to[2] - from[2];
    if dx.abs() + dy.abs() + dz.abs() == 1 {
        return true;
    }
    let dir_x = if dx < 0 {
        Direction::West
    } else {
        Direction::East
    };
    let dir_y = if dy < 0 {
        Direction::Down
    } else {
        Direction::Up
    };
    let dir_z = if dz < 0 {
        Direction::North
    } else {
        Direction::South
    };
    let is_unobstructed = |dir: Direction| -> bool {
        let s = dir.step();
        let tp = [from[0] + s[0], from[1] + s[1], from[2] + s[2]];
        !is_face_sturdy(region.get_block(tp[0], tp[1], tp[2]), dir.opposite())
    };
    if dx == 0 {
        is_unobstructed(dir_y) || is_unobstructed(dir_z)
    } else if dy == 0 {
        is_unobstructed(dir_x) || is_unobstructed(dir_z)
    } else {
        is_unobstructed(dir_x) || is_unobstructed(dir_y)
    }
}

fn sculk_valid_movement_pos(
    region: &dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    sb: &SculkBlocks,
    pos: [i32; 3],
    origin_pos: [i32; 3],
) -> Option<[i32; 3]> {
    let mut offsets = sculk_non_corner_neighbours();
    shuffle_slice(&mut offsets, rng);
    let mut chosen: Option<[i32; 3]> = None;
    for off in offsets {
        let nb = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
        let dx = origin_pos[0] - nb[0];
        let dz = origin_pos[2] - nb[2];
        if dx * dx + dz * dz <= 144 {
            let transferee = region.get_block(nb[0], nb[1], nb[2]);
            if sb.is_sculk_behaviour(transferee) && sculk_is_movement_unobstructed(region, pos, nb)
            {
                chosen = Some(nb);
                if sculk_vein_has_substrate_access(region, sb, transferee, nb) {
                    break;
                }
            }
        }
    }
    chosen
}

#[allow(clippy::too_many_arguments)]
fn place_sculk_patch(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
    charge_count: i32,
    amount_per_charge: i32,
    spread_attempts: i32,
    growth_rounds: i32,
    spread_rounds: i32,
) -> bool {
    let Some(sb) = SculkBlocks::load() else {
        return false;
    };

    let start = region.get_block(origin[0], origin[1], origin[2]);
    let can_spread = if sb.is_sculk_behaviour(start) {
        true
    } else if !blocks::is_air(start) && !is_source_water(start) {
        false
    } else {
        Direction::ALL.iter().any(|d| {
            let s = d.step();
            is_collision_shape_full_block(region.get_block(
                origin[0] + s[0],
                origin[1] + s[1],
                origin[2] + s[2],
            ))
        })
    };
    if !can_spread {
        return false;
    }

    #[derive(Clone, Copy)]
    struct ChargeCursor {
        pos: [i32; 3],
        charge: i32,
        update_delay: i32,
        decay_delay: i32,
        facings: Option<u8>,
    }

    let mut cursors: Vec<ChargeCursor> = Vec::with_capacity(32);
    let total_rounds = spread_rounds + growth_rounds;
    for round in 0..total_rounds {
        for _ in 0..charge_count {
            let mut rem = amount_per_charge;
            while rem > 0 {
                let c = rem.min(1000);
                if cursors.len() < 32 {
                    cursors.push(ChargeCursor {
                        pos: origin,
                        charge: c,
                        update_delay: 0,
                        decay_delay: 1,
                        facings: None,
                    });
                }
                rem -= c;
            }
        }
        let spread_veins = round < spread_rounds;
        for _ in 0..spread_attempts {
            if cursors.is_empty() {
                break;
            }
            let mut processed: Vec<ChargeCursor> = Vec::with_capacity(cursors.len());
            for mut cursor in cursors {
                let chessboard = (cursor.pos[0] - origin[0])
                    .abs()
                    .max((cursor.pos[1] - origin[1]).abs())
                    .max((cursor.pos[2] - origin[2]).abs());
                if chessboard > 1024 {
                    continue;
                }
                if cursor.charge > 0 {
                    if cursor.update_delay > 0 {
                        cursor.update_delay -= 1;
                    } else {
                        let mut cur_st =
                            region.get_block(cursor.pos[0], cursor.pos[1], cursor.pos[2]);
                        enum BehaviourKind {
                            Sculk,
                            Vein,
                            Default,
                        }
                        let mut kind = if sb.is_sculk(cur_st) {
                            BehaviourKind::Sculk
                        } else if sb.is_vein(cur_st) {
                            BehaviourKind::Vein
                        } else {
                            BehaviourKind::Default
                        };

                        if spread_veins {
                            match kind {
                                BehaviourKind::Sculk | BehaviourKind::Vein => {
                                    let _ = sculk_vein_spread_all(
                                        region, &sb, cur_st, cursor.pos, false,
                                    );
                                    if matches!(kind, BehaviourKind::Vein) {
                                        cur_st = region.get_block(
                                            cursor.pos[0],
                                            cursor.pos[1],
                                            cursor.pos[2],
                                        );
                                        kind = if sb.is_sculk(cur_st) {
                                            BehaviourKind::Sculk
                                        } else if sb.is_vein(cur_st) {
                                            BehaviourKind::Vein
                                        } else {
                                            BehaviourKind::Default
                                        };
                                    }
                                }
                                BehaviourKind::Default => match cursor.facings {
                                    None => {
                                        let cur_fresh = region.get_block(
                                            cursor.pos[0],
                                            cursor.pos[1],
                                            cursor.pos[2],
                                        );
                                        let _ = sculk_vein_spread_all(
                                            region, &sb, cur_fresh, cursor.pos, true,
                                        );
                                    }
                                    Some(mask)
                                        if mask != 0
                                            && (blocks::is_air(cur_st)
                                                || is_source_water(cur_st)) =>
                                    {
                                        let _ = sculk_vein_regrow(
                                            region, &sb, cursor.pos, cur_st, mask,
                                        );
                                    }
                                    _ => {}
                                },
                            }
                        }

                        cursor.charge = match kind {
                            BehaviourKind::Sculk => sculk_block_attempt_use_charge(
                                region,
                                rng,
                                &sb,
                                cursor.pos,
                                cursor.charge,
                                origin,
                            ),
                            BehaviourKind::Vein => {
                                if spread_veins
                                    && sculk_vein_attempt_place_sculk(region, rng, &sb, cursor.pos)
                                {
                                    cursor.charge - 1
                                } else if rng.next_int_bound(5) == 0 {
                                    (cursor.charge as f32 * 0.5).floor() as i32
                                } else {
                                    cursor.charge
                                }
                            }
                            BehaviourKind::Default => {
                                if cursor.decay_delay > 0 {
                                    cursor.charge
                                } else {
                                    0
                                }
                            }
                        };

                        if cursor.charge <= 0 {
                            if matches!(kind, BehaviourKind::Vein) {
                                sculk_vein_on_discharged(region, &sb, cur_st, cursor.pos);
                            }
                        } else {
                            let transfer =
                                sculk_valid_movement_pos(region, rng, &sb, cursor.pos, origin);
                            if let Some(tp) = transfer {
                                if matches!(kind, BehaviourKind::Vein) {
                                    sculk_vein_on_discharged(region, &sb, cur_st, cursor.pos);
                                }
                                cursor.pos = tp;
                                cur_st = region.get_block(tp[0], tp[1], tp[2]);
                            } else {
                                if matches!(kind, BehaviourKind::Vein) {
                                    sculk_vein_on_discharged(region, &sb, cur_st, cursor.pos);
                                }
                                continue;
                            }
                            if sb.is_sculk_behaviour(cur_st) {
                                cursor.facings = Some(sculk_available_faces(&sb, cur_st));
                            }
                            cursor.decay_delay = match kind {
                                BehaviourKind::Sculk | BehaviourKind::Vein => 1,
                                BehaviourKind::Default => (cursor.decay_delay - 1).max(0),
                            };
                            cursor.update_delay = 1;
                        }
                    }
                }
                if cursor.charge > 0 {
                    processed.push(cursor);
                }
            }
            cursors = processed;
        }
        cursors.clear();
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn place_single_block_pillar(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    block: usize,
    can_replace: usize,
    direction: Direction,
    chance_to_continue: f32,
    cap_feature: Option<super::data_placed::PlacedRef>,
) -> bool {
    let step = direction.step();
    let mut p = origin;
    let mut placed = false;
    for _ in 0..64 {
        if !eval_block_predicate(can_replace, region, eval, p) {
            break;
        }
        let st = eval_bsp(block, region, rng, eval, p);
        if !region.set_block(p[0], p[1], p[2], st) {
            break;
        }
        placed = true;
        p = [p[0] + step[0], p[1] + step[1], p[2] + step[2]];
        if rng.next_float() >= chance_to_continue {
            break;
        }
    }
    if placed && let Some(cap) = cap_feature {
        let _ = place_placed_ref(cap, region, rng, eval, p);
    }
    placed
}

fn place_speleothem(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
    base_block: VanillaBlockState,
    pointed_block: VanillaBlockState,
    replaceable: BlockSetSpec,
) -> bool {
    let above_ok = is_stone_or_base(
        region.get_block(origin[0], origin[1] + 1, origin[2]),
        base_block,
        replaceable,
    );
    let below_ok = is_stone_or_base(
        region.get_block(origin[0], origin[1] - 1, origin[2]),
        base_block,
        replaceable,
    );
    let tip_dir = match (above_ok, below_ok) {
        (true, true) => {
            if rng.next_bool() {
                Direction::Down
            } else {
                Direction::Up
            }
        }
        (true, false) => Direction::Down,
        (false, true) => Direction::Up,
        (false, false) => return false,
    };
    let opp = tip_dir.opposite().step();
    let root = [origin[0] + opp[0], origin[1] + opp[1], origin[2] + opp[2]];
    if block_set_contains(region.get_block(root[0], root[1], root[2]), replaceable) {
        let _ = region.set_block(root[0], root[1], root[2], base_block);
    }
    let dir_str = match tip_dir {
        Direction::Up => "up",
        _ => "down",
    };
    let st = blocks::with_property(pointed_block, "vertical_direction", dir_str)
        .unwrap_or(pointed_block);
    let h = if rng.next_float() < 0.2 { 2 } else { 1 };
    let step = tip_dir.step();
    for i in 0..h {
        let p = [
            origin[0] + step[0] * i,
            origin[1] + step[1] * i,
            origin[2] + step[2] * i,
        ];
        if !is_empty_or_water(region.get_block(p[0], p[1], p[2])) {
            break;
        }
        let thickness = if i == h - 1 { "tip" } else { "frustum" };
        let pst = blocks::with_property(st, "thickness", thickness).unwrap_or(st);
        let _ = region.set_block(p[0], p[1], p[2], pst);
    }
    true
}

fn can_place_dripstone_pool(
    region: &dyn WorldGenRegion,
    base_block: VanillaBlockState,
    pointed_block: VanillaBlockState,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let cur = region.get_block(x, y, z);
    let cur_bid = blocks::state_to_block(cur);
    let water_bid = def_state("water").and_then(blocks::state_to_block);
    if cur_bid == water_bid
        || cur_bid == blocks::state_to_block(base_block)
        || cur_bid == blocks::state_to_block(pointed_block)
    {
        return false;
    }
    if is_water_fluid(region.get_block(x, y + 1, z)) {
        return false;
    }
    let can_adj_water = |px: i32, py: i32, pz: i32| -> bool {
        let st = region.get_block(px, py, pz);
        block_in_tag(st, BlockTagId::BaseStoneOverworld) || is_water_fluid(st)
    };
    Direction::HORIZONTAL.iter().all(|dir| {
        let s = dir.step();
        can_adj_water(x + s[0], y, z + s[2])
    }) && can_adj_water(x, y - 1, z)
}

#[allow(clippy::too_many_arguments)]
fn build_pointed_dripstone_column(
    region: &mut dyn WorldGenRegion,
    base_block: VanillaBlockState,
    pointed_block: VanillaBlockState,
    replaceable: BlockSetSpec,
    start_pos: [i32; 3],
    dir: Direction,
    len: i32,
    merge_tip: bool,
) {
    if len <= 0 {
        return;
    }
    let opp = dir.opposite().step();
    let support = region.get_block(
        start_pos[0] + opp[0],
        start_pos[1] + opp[1],
        start_pos[2] + opp[2],
    );
    if !is_stone_or_base(support, base_block, replaceable) {
        return;
    }
    let dir_str = match dir {
        Direction::Up => "up",
        _ => "down",
    };
    let step_y = dir.step()[1];
    let base_st = blocks::with_property(pointed_block, "vertical_direction", dir_str)
        .unwrap_or(pointed_block);
    let pointed_bid = blocks::state_to_block(pointed_block);
    for i in 0..len {
        let y = start_pos[1] + step_y * i;
        let thickness = if len >= 3 && i == 0 {
            "base"
        } else if i == len - 1 {
            if merge_tip { "tip_merge" } else { "tip" }
        } else if len >= 2 && i == len - 2 {
            "frustum"
        } else {
            "middle"
        };
        let mut st = blocks::with_property(base_st, "thickness", thickness).unwrap_or(base_st);
        if blocks::state_to_block(st) == pointed_bid
            && is_water_fluid(region.get_block(start_pos[0], y, start_pos[2]))
        {
            st = blocks::with_waterlogged(st, true).unwrap_or(st);
        }
        let _ = region.set_block(start_pos[0], y, start_pos[2], st);
    }
}

fn scan_speleothem_column(
    region: &dyn WorldGenRegion,
    pos: [i32; 3],
    search_range: i32,
) -> Option<(Option<i32>, Option<i32>)> {
    let water_bid = def_state("water").and_then(blocks::state_to_block);
    let is_empty_or_w = |st: VanillaBlockState| -> bool {
        blocks::is_air(st) || blocks::state_to_block(st) == water_bid
    };
    if !is_empty_or_w(region.get_block(pos[0], pos[1], pos[2])) {
        return None;
    }
    let scan_dir = |step_y: i32| -> Option<i32> {
        let mut y = pos[1];
        for _ in 1..search_range {
            if !is_empty_or_w(region.get_block(pos[0], y, pos[2])) {
                break;
            }
            y += step_y;
        }
        let st = region.get_block(pos[0], y, pos[2]);
        if !is_empty_or_w(st) { Some(y) } else { None }
    };
    let ceiling = scan_dir(1);
    let floor = scan_dir(-1);
    Some((floor, ceiling))
}

#[allow(clippy::too_many_arguments)]
fn speleothem_cluster_height(
    rng: &mut WorldgenRandom,
    dx: i32,
    dz: i32,
    density: f32,
    max_height: i32,
    max_center_dist: i32,
    height_dev: i32,
) -> i32 {
    if rng.next_float() > density {
        return 0;
    }
    let dist = dx.abs() + dz.abs();
    let t = (f64::from(dist) / f64::from(max_center_dist.max(1))).clamp(0.0, 1.0);
    let height_mean = ((1.0 - t) * (f64::from(max_height) / 2.0)) as f32;
    let raw = f64::from(height_mean) + rng.next_gaussian() * f64::from(height_dev);
    (raw as f32).clamp(0.0, max_height as f32) as i32
}

#[allow(clippy::too_many_arguments)]
fn place_speleothem_cluster(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
    base_block: VanillaBlockState,
    pointed_block: VanillaBlockState,
    replaceable: BlockSetSpec,
    search_range: i32,
    height_dist: usize,
    radius_dist: usize,
    max_height_diff: i32,
    height_dev: i32,
    layer_thickness_dist: usize,
    density: FloatDist,
    wetness: FloatDist,
    max_dist_chance: f32,
    max_edge_dist: i32,
    max_center_dist: i32,
) -> bool {
    let water_bid = def_state("water").and_then(blocks::state_to_block);
    let lava_bid = def_state("lava").and_then(blocks::state_to_block);
    let is_empty_or_w = |st: VanillaBlockState| -> bool {
        blocks::is_air(st) || blocks::state_to_block(st) == water_bid
    };
    if !is_empty_or_w(region.get_block(origin[0], origin[1], origin[2])) {
        return false;
    }
    let cluster_height = eval_int_dist(height_dist, rng);
    let wet = eval_float_dist(wetness, rng);
    let dens = eval_float_dist(density, rng);
    let rx = eval_int_dist(radius_dist, rng);
    let rz = eval_int_dist(radius_dist, rng);
    let water = def_state("water");

    for dx in -rx..=rx {
        for dz in -rz..=rz {
            let x_dist_edge = rx - dx.abs();
            let z_dist_edge = rz - dz.abs();
            let dist_from_edge = x_dist_edge.min(z_dist_edge);
            let edge_t = (dist_from_edge as f32 / max_edge_dist.max(1) as f32).clamp(0.0, 1.0);
            let chance_stal = f64::from(max_dist_chance + (1.0 - max_dist_chance) * edge_t);

            let p = [origin[0] + dx, origin[1], origin[2] + dz];
            let Some((base_floor, ceiling)) = scan_speleothem_column(region, p, search_range)
            else {
                continue;
            };
            if ceiling.is_none() && base_floor.is_none() {
                continue;
            }
            let want_pool = rng.next_float() < wet;
            let floor = match base_floor {
                Some(bf)
                    if want_pool
                        && can_place_dripstone_pool(
                            region,
                            base_block,
                            pointed_block,
                            p[0],
                            bf,
                            p[2],
                        ) =>
                {
                    if let Some(w) = water {
                        let _ = region.set_block(p[0], bf, p[2], w);
                    }
                    Some(bf - 1)
                }
                _ => base_floor,
            };

            let want_stalactite = rng.next_double() < chance_stal;
            let stalactite_height = match ceiling {
                Some(cy)
                    if want_stalactite
                        && blocks::state_to_block(region.get_block(p[0], cy, p[2])) != lava_bid =>
                {
                    let thickness = eval_int_dist(layer_thickness_dist, rng);
                    for t in 0..thickness {
                        let cur = region.get_block(p[0], cy + t, p[2]);
                        if !block_set_contains(cur, replaceable) {
                            break;
                        }
                        let _ = region.set_block(p[0], cy + t, p[2], base_block);
                    }
                    let max_h = if let Some(fy) = floor {
                        cluster_height.min(cy - fy)
                    } else {
                        cluster_height
                    };
                    speleothem_cluster_height(rng, dx, dz, dens, max_h, max_center_dist, height_dev)
                }
                _ => 0,
            };

            let want_stalagmite = rng.next_double() < chance_stal;
            let stalagmite_height = match floor {
                Some(fy)
                    if want_stalagmite
                        && blocks::state_to_block(region.get_block(p[0], fy, p[2])) != lava_bid =>
                {
                    let thickness = eval_int_dist(layer_thickness_dist, rng);
                    for t in 0..thickness {
                        let cur = region.get_block(p[0], fy - t, p[2]);
                        if !block_set_contains(cur, replaceable) {
                            break;
                        }
                        let _ = region.set_block(p[0], fy - t, p[2], base_block);
                    }
                    if ceiling.is_some() {
                        (stalactite_height
                            + rng.next_int_between_inclusive(-max_height_diff, max_height_diff))
                        .max(0)
                    } else {
                        speleothem_cluster_height(
                            rng,
                            dx,
                            dz,
                            dens,
                            cluster_height,
                            max_center_dist,
                            height_dev,
                        )
                    }
                }
                _ => 0,
            };

            let (actual_stalactite_h, actual_stalagmite_h) = match (ceiling, floor) {
                (Some(cy), Some(fy)) if cy - stalactite_height <= fy + stalagmite_height => {
                    let lowest_bottom = (cy - stalactite_height).max(fy + 1);
                    let highest_top = (fy + stalagmite_height).min(cy - 1);
                    let actual_bottom =
                        rng.next_int_between_inclusive(lowest_bottom, highest_top + 1);
                    let actual_top = actual_bottom - 1;
                    (cy - actual_bottom, actual_top - fy)
                }
                _ => (stalactite_height, stalagmite_height),
            };

            let col_height = match (ceiling, floor) {
                (Some(cy), Some(fy)) => Some(cy - fy - 1),
                _ => None,
            };
            let merge_tips = rng.next_bool()
                && actual_stalactite_h > 0
                && actual_stalagmite_h > 0
                && col_height == Some(actual_stalactite_h + actual_stalagmite_h);

            if let Some(cy) = ceiling {
                build_pointed_dripstone_column(
                    region,
                    base_block,
                    pointed_block,
                    replaceable,
                    [p[0], cy - 1, p[2]],
                    Direction::Down,
                    actual_stalactite_h,
                    merge_tips,
                );
            }
            if let Some(fy) = floor {
                build_pointed_dripstone_column(
                    region,
                    base_block,
                    pointed_block,
                    replaceable,
                    [p[0], fy + 1, p[2]],
                    Direction::Up,
                    actual_stalagmite_h,
                    merge_tips,
                );
            }
        }
    }
    true
}

fn place_spike(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    mut origin: [i32; 3],
    state: VanillaBlockState,
    can_place_on: usize,
    can_replace: usize,
) -> bool {
    let mut eval = FeatureEvalContext::default();
    let min_y = region.min_y();
    while blocks::is_air(region.get_block(origin[0], origin[1], origin[2])) && origin[1] > min_y + 2
    {
        origin[1] -= 1;
    }
    if !eval_block_predicate(can_place_on, region, &mut eval, origin) {
        return false;
    }
    origin[1] += rng.next_int_bound(4);
    let height = rng.next_int_bound(4) + 7;
    let width = height / 4 + rng.next_int_bound(2);
    if width > 1 && rng.next_int_bound(60) == 0 {
        origin[1] += 10 + rng.next_int_bound(30);
    }
    for y_off in 0..height {
        let scale = (1.0 - (y_off as f32) / (height as f32)) * (width as f32);
        let nw = scale.ceil() as i32;
        for xo in -nw..=nw {
            let dx = (xo.abs() as f32) - 0.25;
            for zo in -nw..=nw {
                let dz = (zo.abs() as f32) - 0.25;
                if ((xo == 0 && zo == 0) || dx * dx + dz * dz <= scale * scale)
                    && (xo.abs() != nw && zo.abs() != nw || rng.next_float() <= 0.75)
                {
                    let p_pos = [origin[0] + xo, origin[1] + y_off, origin[2] + zo];
                    if blocks::is_air(region.get_block(p_pos[0], p_pos[1], p_pos[2]))
                        || eval_block_predicate(can_replace, region, &mut eval, p_pos)
                    {
                        let _ = region.set_block(p_pos[0], p_pos[1], p_pos[2], state);
                    }
                    if y_off != 0 && nw > 1 {
                        let p_neg = [origin[0] + xo, origin[1] - y_off, origin[2] + zo];
                        if blocks::is_air(region.get_block(p_neg[0], p_neg[1], p_neg[2]))
                            || eval_block_predicate(can_replace, region, &mut eval, p_neg)
                        {
                            let _ = region.set_block(p_neg[0], p_neg[1], p_neg[2], state);
                        }
                    }
                }
            }
        }
    }
    let cap = (width - 1).clamp(0, 1);
    for xo in -cap..=cap {
        for zo in -cap..=cap {
            let mut cursor_y = origin[1] - 1;
            let mut run = 50_i32;
            if xo.abs() == 1 && zo.abs() == 1 {
                run = rng.next_int_bound(5);
            }
            while cursor_y > 50 {
                let cp = [origin[0] + xo, cursor_y, origin[2] + zo];
                let st = region.get_block(cp[0], cp[1], cp[2]);
                if !blocks::is_air(st)
                    && !eval_block_predicate(can_replace, region, &mut eval, cp)
                    && st != state
                {
                    break;
                }
                let _ = region.set_block(cp[0], cp[1], cp[2], state);
                cursor_y -= 1;
                run -= 1;
                if run <= 0 {
                    cursor_y -= rng.next_int_bound(5) + 1;
                    run = rng.next_int_bound(5);
                }
            }
        }
    }
    true
}

fn place_spring(
    region: &mut dyn WorldGenRegion,
    origin: [i32; 3],
    state: VanillaBlockState,
    requires_below: bool,
    req_rock: i32,
    req_hole: i32,
    valid_blocks: BlockSetSpec,
) -> bool {
    if !block_set_contains(
        region.get_block(origin[0], origin[1] + 1, origin[2]),
        valid_blocks,
    ) {
        return false;
    }
    if requires_below
        && !block_set_contains(
            region.get_block(origin[0], origin[1] - 1, origin[2]),
            valid_blocks,
        )
    {
        return false;
    }
    let cur = region.get_block(origin[0], origin[1], origin[2]);
    if !blocks::is_air(cur) && !block_set_contains(cur, valid_blocks) {
        return false;
    }
    let checks = [
        [origin[0] - 1, origin[1], origin[2]],
        [origin[0] + 1, origin[1], origin[2]],
        [origin[0], origin[1], origin[2] - 1],
        [origin[0], origin[1], origin[2] + 1],
        [origin[0], origin[1] - 1, origin[2]],
    ];
    let rock_count = checks
        .iter()
        .filter(|p| block_set_contains(region.get_block(p[0], p[1], p[2]), valid_blocks))
        .count() as i32;
    let hole_count = checks
        .iter()
        .filter(|p| blocks::is_air(region.get_block(p[0], p[1], p[2])))
        .count() as i32;
    if rock_count == req_rock && hole_count == req_hole {
        let ok = region.set_block(origin[0], origin[1], origin[2], state);
        if ok {
            region.schedule_tick(origin[0], origin[1], origin[2], state);
        }
        return ok;
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn place_stepped_column_cluster(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    block: usize,
    continue_through: usize,
    can_replace: usize,
    cannot_place_on: BlockSetSpec,
    cluster_reach_dist: usize,
    col_count_dist: usize,
    col_reach_dist: usize,
    height_dist: usize,
) -> bool {
    let [ox, oy, oz] = origin;
    let supported = |region: &dyn WorldGenRegion, x, y, z| {
        let below = region.get_block(x, y - 1, z);
        !blocks::is_air(below) && !block_set_contains(below, cannot_place_on)
    };
    if !eval_block_predicate(can_replace, region, eval, origin) || !supported(region, ox, oy, oz) {
        return false;
    }
    let height = eval_int_dist(height_dist, rng);
    let reach = height.min(eval_int_dist(cluster_reach_dist, rng));
    let cols = eval_int_dist(col_count_dist, rng);
    let mut placed = false;
    for _ in 0..cols {
        let x = ox + rng.next_int_between_inclusive(-reach, reach);
        // Sampling a flat box still draws the singleton Y coordinate.
        rng.next_int_bound(1);
        let z = oz + rng.next_int_between_inclusive(-reach, reach);
        let column_height = height - (x - ox).abs() - (z - oz).abs();
        if column_height < 0 {
            continue;
        }
        let radius = eval_int_dist(col_reach_dist, rng);
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let distance = dx.abs() + dz.abs();
                let (px, pz) = (x + dx, z + dz);
                // Follow the slope down through replaceable space or up through
                // terrain. The search budget grows with distance from the axis.
                let down = eval_block_predicate(can_replace, region, eval, [px, oy, pz]);
                let mut y = oy;
                let mut found = false;
                for _ in 0..distance {
                    let state = region.get_block(px, y, pz);
                    if down {
                        if y <= region.min_y() + 1 {
                            break;
                        }
                        if eval_block_predicate(can_replace, region, eval, [px, y, pz])
                            && supported(region, px, y, pz)
                        {
                            found = true;
                            break;
                        }
                        y -= 1;
                    } else {
                        if block_set_contains(state, cannot_place_on) || y > region.max_y() {
                            break;
                        }
                        if blocks::is_air(state) {
                            found = true;
                            break;
                        }
                        y += 1;
                    }
                }
                if !found {
                    continue;
                }
                for _ in 0..=(column_height - distance / 2) {
                    let p = [px, y, pz];
                    if eval_block_predicate(can_replace, region, eval, p) {
                        let state = eval_bsp(block, region, rng, eval, p);
                        placed |= region.set_block(px, y, pz, state);
                    } else if !eval_block_predicate(continue_through, region, eval, p) {
                        break;
                    }
                    y += 1;
                }
            }
        }
    }
    placed
}

#[inline]
fn rotated_axis_neg_half(rotation: Rotation, is_x: bool, half: i32) -> [i32; 3] {
    let base_dir = if is_x {
        Direction::West
    } else {
        Direction::North
    };
    let rotated = match rotation {
        Rotation::None => base_dir,
        Rotation::Clockwise90 => base_dir.clockwise(),
        Rotation::Clockwise180 => base_dir.opposite(),
        Rotation::CounterClockwise90 => base_dir.counter_clockwise(),
    };
    let s = rotated.step();
    [s[0] * half, s[1] * half, s[2] * half]
}

fn place_template(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
    start: usize,
    len: usize,
    has_processors: bool,
) -> bool {
    let entries = &TEMPLATE_ENTRIES[start..start + len];
    if entries.is_empty() {
        return false;
    }
    let total: i32 = entries.iter().map(|e| e.1.max(0)).sum();
    let mut pick_idx = 0_usize;
    if total > 0 {
        let mut w = rng.next_int_bound(total);
        for (i, e) in entries.iter().enumerate() {
            w -= e.1.max(0);
            if w < 0 {
                pick_idx = i;
                break;
            }
        }
    }
    let name = entries[pick_idx].0;
    let rotation = Rotation::ALL[rng.next_int_bound(4) as usize];
    let Some(tid) = template_from_name(name) else {
        return false;
    };
    let Some(slice) = template_shard_data(tid) else {
        return false;
    };
    let off_x = rotated_axis_neg_half(rotation, true, i32::from(slice.entry.size[0]) / 2);
    let off_z = rotated_axis_neg_half(rotation, false, i32::from(slice.entry.size[2]) / 2);
    let place_pos = [
        origin[0] + off_x[0] + off_z[0],
        origin[1] + off_x[1] + off_z[1],
        origin[2] + off_x[2] + off_z[2],
    ];
    // Selecting the only palette still advances the stream used by
    // subsequent overlays, including the two archaeology blocks.
    rng.next_int_bound(1);
    let Some(cells) = decode_template_cells(tid, place_pos, rotation) else {
        return false;
    };
    let brushable_be =
        blocks::block_entity_type_from_name("brushable_block").unwrap_or(BlockEntityTypeId(0));
    let suspicious_sand_id = blocks::block_from_name("suspicious_sand");
    let mut placed = false;
    for cell in cells {
        if !region.in_bounds(cell.pos[0], cell.pos[1], cell.pos[2]) {
            continue;
        }
        if region.set_block(cell.pos[0], cell.pos[1], cell.pos[2], cell.state) {
            placed = true;
            if has_processors && blocks::state_to_block(cell.state) == suspicious_sand_id {
                let mut cell_rng =
                    LegacyRandomSource::new(coordinate_seed(cell.pos[0], cell.pos[1], cell.pos[2]));
                let loot_seed = cell_rng.next_long();
                let nbt_payload = build_brushable_loot_nbt(
                    cell.pos,
                    "minecraft:archaeology/desert_well",
                    loot_seed,
                );
                region.set_block_entity(BlockEntityRecord {
                    pos: BlockPos {
                        x: cell.pos[0],
                        y: cell.pos[1],
                        z: cell.pos[2],
                    },
                    be_type: brushable_be,
                    nbt_payload,
                });
            }
        }
    }
    placed
}

fn place_underwater_magma(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
    search_range: i32,
    rad: i32,
    prob: f32,
) -> bool {
    let Some(water) = def_state("water") else {
        return false;
    };
    let Some(magma) = def_state("magma_block") else {
        return false;
    };
    let water_bid = blocks::state_to_block(water);
    let is_water = |st: VanillaBlockState| -> bool { blocks::state_to_block(st) == water_bid };
    if !is_water(region.get_block(origin[0], origin[1], origin[2])) {
        return false;
    }
    let mut y = origin[1];
    for _ in 1..search_range {
        if !is_water(region.get_block(origin[0], y, origin[2])) {
            break;
        }
        y -= 1;
    }
    if is_water(region.get_block(origin[0], y, origin[2])) {
        return false;
    }
    let floor_pos = [origin[0], y, origin[2]];

    let mut count = 0_i32;
    for dz in -rad..=rad {
        for dy in -rad..=rad {
            for dx in -rad..=rad {
                let p = [floor_pos[0] + dx, floor_pos[1] + dy, floor_pos[2] + dz];
                if rng.next_float() < prob
                    && magma_is_valid_placement(region, p)
                    && region.set_block(p[0], p[1], p[2], magma)
                {
                    count += 1;
                }
            }
        }
    }
    count > 0
}

fn magma_is_valid_placement(region: &dyn WorldGenRegion, pos: [i32; 3]) -> bool {
    let cur = region.get_block(pos[0], pos[1], pos[2]);
    if is_water_fluid(cur) || blocks::is_air(cur) {
        return false;
    }
    if !is_face_occlusion_full(region.get_block(pos[0], pos[1] - 1, pos[2]), Direction::Up) {
        return false;
    }
    for d in Direction::HORIZONTAL {
        let s = d.step();
        if !is_face_occlusion_full(
            region.get_block(pos[0] + s[0], pos[1], pos[2] + s[2]),
            d.opposite(),
        ) {
            return false;
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn place_vegetation_patch(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    replaceable: BlockTagId,
    ground_state: usize,
    veg_feature: super::data_placed::PlacedRef,
    surface: SurfaceDir,
    depth_dist: usize,
    extra_bottom_chance: f32,
    vertical_range: i32,
    veg_chance: f32,
    xz_radius_dist: usize,
    extra_edge_chance: f32,
    waterlogged: bool,
) -> bool {
    let x_radius = eval_int_dist(xz_radius_dist, rng) + 1;
    let z_radius = eval_int_dist(xz_radius_dist, rng) + 1;
    let inwards = match surface {
        SurfaceDir::Floor => Direction::Down,
        SurfaceDir::Ceiling => Direction::Up,
    };
    let outwards = inwards.opposite();
    let in_y = inwards.step()[1];
    let out_y = outwards.step()[1];

    let mut surface_set = JavaBlockPosSet::new();
    for dx in -x_radius..=x_radius {
        let is_x_edge = dx == -x_radius || dx == x_radius;
        for dz in -z_radius..=z_radius {
            let is_z_edge = dz == -z_radius || dz == z_radius;
            let is_edge = is_x_edge || is_z_edge;
            let is_corner = is_x_edge && is_z_edge;
            let is_edge_not_corner = is_edge && !is_corner;
            if is_corner
                || (is_edge_not_corner
                    && (extra_edge_chance == 0.0 || rng.next_float() > extra_edge_chance))
            {
                continue;
            }
            let x = origin[0] + dx;
            let z = origin[2] + dz;
            let mut y = origin[1];
            for _ in 0..vertical_range {
                if !blocks::is_air(region.get_block(x, y, z)) {
                    break;
                }
                y += in_y;
            }
            for _ in 0..vertical_range {
                if blocks::is_air(region.get_block(x, y, z)) {
                    break;
                }
                y += out_y;
            }
            let below_pos = [x, y + in_y, z];
            let below_state = region.get_block(below_pos[0], below_pos[1], below_pos[2]);
            if blocks::is_air(region.get_block(x, y, z)) && is_face_sturdy(below_state, outwards) {
                let d = eval_int_dist(depth_dist, rng)
                    + i32::from(
                        extra_bottom_chance > 0.0 && rng.next_float() < extra_bottom_chance,
                    );
                let mut cur_y = below_pos[1];
                let mut ground_placed = true;
                for i in 0..d {
                    let st_to_place = eval_bsp(ground_state, region, rng, eval, [x, cur_y, z]);
                    let cur_below = region.get_block(x, cur_y, z);
                    if blocks::state_to_block(st_to_place) != blocks::state_to_block(cur_below) {
                        if !block_in_tag(cur_below, replaceable) {
                            ground_placed = i != 0;
                            break;
                        }
                        let _ = region.set_block(x, cur_y, z, st_to_place);
                        cur_y += in_y;
                    }
                }
                if ground_placed {
                    surface_set.insert(below_pos);
                }
            }
        }
    }

    let final_surface = if waterlogged {
        let mut water_surface = JavaBlockPosSet::new();
        let is_exposed_dir = |p: [i32; 3], dir: Direction| -> bool {
            let s = dir.step();
            let nb = region.get_block(p[0] + s[0], p[1] + s[1], p[2] + s[2]);
            !is_face_sturdy(nb, dir.opposite())
        };
        for p in surface_set.iter() {
            let exposed = is_exposed_dir(p, Direction::North)
                || is_exposed_dir(p, Direction::East)
                || is_exposed_dir(p, Direction::South)
                || is_exposed_dir(p, Direction::West)
                || is_exposed_dir(p, Direction::Down);
            if !exposed {
                water_surface.insert(p);
            }
        }
        if let Some(w) = def_state("water") {
            for p in water_surface.iter() {
                let _ = region.set_block(p[0], p[1], p[2], w);
            }
        }
        water_surface
    } else {
        surface_set
    };

    for p in final_surface.iter() {
        if veg_chance > 0.0 && rng.next_float() < veg_chance {
            if waterlogged {
                let placement_pos = p;
                let veg_origin = [placement_pos[0], placement_pos[1], placement_pos[2]];
                if place_placed_ref(veg_feature, region, rng, eval, veg_origin) {
                    let placed_st =
                        region.get_block(placement_pos[0], placement_pos[1], placement_pos[2]);
                    if blocks::get_property(placed_st, "waterlogged") == Some("false")
                        && let Some(wl) = blocks::with_waterlogged(placed_st, true)
                    {
                        let _ = region.set_block(
                            placement_pos[0],
                            placement_pos[1],
                            placement_pos[2],
                            wl,
                        );
                    }
                }
            } else {
                let target = [p[0], p[1] + out_y, p[2]];
                let _ = place_placed_ref(veg_feature, region, rng, eval, target);
            }
        }
    }

    !final_surface.is_empty()
}

fn place_vines(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
) -> bool {
    let Some(vine) = def_state("vine") else {
        return false;
    };
    if !blocks::is_air(region.get_block(origin[0], origin[1], origin[2])) {
        return false;
    }
    for d in Direction::ALL.into_iter().filter(|&d| d != Direction::Down) {
        let s = d.step();
        let adj = region.get_block(origin[0] + s[0], origin[1] + s[1], origin[2] + s[2]);
        if is_face_sturdy(adj, d.opposite()) {
            let st = blocks::with_property(vine, d.as_str(), "true").unwrap_or(vine);
            let _ = region.set_block(origin[0], origin[1], origin[2], st);
            return true;
        }
    }
    let _ = rng;
    false
}

fn place_void_start_platform(region: &mut dyn WorldGenRegion, origin: [i32; 3]) -> bool {
    let Some(stone) = def_state("stone") else {
        return false;
    };
    let Some(cobble) = def_state("cobblestone") else {
        return false;
    };
    let cx = origin[0] >> 4;
    let cz = origin[2] >> 4;
    if cx.abs() > 1 || cz.abs() > 1 {
        return false;
    }
    let mut placed = false;
    for x in (cx << 4)..((cx << 4) + 16) {
        for z in (cz << 4)..((cz << 4) + 16) {
            if x.abs() <= 16 && z.abs() <= 16 {
                let st = if x == 0 && z == 0 { cobble } else { stone };
                if region.set_block(x, 64, z, st) {
                    placed = true;
                }
            }
        }
    }
    placed
}

// ---------------------------------------------------------------------------
// Trees, Fallen Trees, Trunk Placers, Foliage Placers, Roots, Decorators
// ---------------------------------------------------------------------------

#[inline]
fn valid_tree_pos(region: &dyn WorldGenRegion, pos: [i32; 3]) -> bool {
    let cur = region.get_block(pos[0], pos[1], pos[2]);
    blocks::is_air(cur) || block_in_tag(cur, BlockTagId::ReplaceableByTrees)
}

fn place_fallen_tree(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    idx: usize,
) -> bool {
    let cfg = FALLEN_TREE_CONFIGS[idx];

    // 1. Place stump + run stump_decorators first (`FallenTreeFeature.java:48, 73-77`)
    let stump_st = eval_bsp(cfg.trunk_provider, region, rng, eval, origin);
    let _ = region.set_block(origin[0], origin[1], origin[2], stump_st);
    run_decorators(
        cfg.stump_dec_start,
        cfg.stump_dec_len,
        region,
        rng,
        eval,
        &[origin],
        &[],
        &[],
    );

    // 2. Sample direction, log_length - 2, offset 2 + nextInt(2)
    let dir = Direction::random_horizontal(rng);
    let log_len = eval_int_dist(cfg.log_length, rng) - 2;
    let offset = 2 + rng.next_int_bound(2);
    let step = dir.step();
    let mut log_start = [
        origin[0] + step[0] * offset,
        origin[1] + 1,
        origin[2] + step[2] * offset,
    ];

    let may_place_on = |r: &dyn WorldGenRegion, p: [i32; 3]| -> bool {
        valid_tree_pos(r, p) && is_face_sturdy(r.get_block(p[0], p[1] - 1, p[2]), Direction::Up)
    };
    for _ in 0..6 {
        if may_place_on(region, log_start) {
            break;
        }
        log_start[1] -= 1;
    }

    // 3. Check entire fallen log at fixed Y (`gapInGround <= 2`)
    let mut gap_in_ground = 0_i32;
    for i in 0..log_len {
        let lp = [
            log_start[0] + step[0] * i,
            log_start[1],
            log_start[2] + step[2] * i,
        ];
        if !valid_tree_pos(region, lp) {
            return true;
        }
        if !is_face_sturdy(region.get_block(lp[0], lp[1] - 1, lp[2]), Direction::Up) {
            gap_in_ground += 1;
            if gap_in_ground > 2 {
                return true;
            }
        } else {
            gap_in_ground = 0;
        }
    }

    // 4. Place fallen log & run log_decorators
    let axis = dir.axis_str();
    let mut fallen_set = JavaBlockPosSet::new();
    for i in 0..log_len {
        let lp = [
            log_start[0] + step[0] * i,
            log_start[1],
            log_start[2] + step[2] * i,
        ];
        let st = eval_bsp(cfg.trunk_provider, region, rng, eval, lp);
        let rot = blocks::with_property(st, "axis", axis).unwrap_or(st);
        let _ = region.set_block(lp[0], lp[1], lp[2], rot);
        fallen_set.insert(lp);
    }
    let mut fallen_logs = fallen_set.into_vec();
    fallen_logs.sort_by_key(|p| p[1]);
    run_decorators(
        cfg.log_dec_start,
        cfg.log_dec_len,
        region,
        rng,
        eval,
        &fallen_logs,
        &[],
        &[],
    );
    true
}

#[inline]
fn is_vine_block(state: VanillaBlockState) -> bool {
    def_state("vine")
        .and_then(blocks::state_to_block)
        .is_some_and(|vb| blocks::state_to_block(state) == Some(vb))
}

#[inline]
fn is_air_or_leaves(region: &dyn WorldGenRegion, pos: [i32; 3]) -> bool {
    let cur = region.get_block(pos[0], pos[1], pos[2]);
    blocks::is_air(cur) || block_in_tag(cur, BlockTagId::Leaves)
}

#[inline]
fn trunk_valid_tree_pos(cfg: &TreeConfig, region: &dyn WorldGenRegion, pos: [i32; 3]) -> bool {
    if let TrunkPlacerSpec::UpwardsBranching {
        can_grow_through, ..
    } = cfg.trunk_placer
    {
        valid_tree_pos(region, pos)
            || block_set_contains(region.get_block(pos[0], pos[1], pos[2]), can_grow_through)
    } else {
        valid_tree_pos(region, pos)
    }
}

#[inline]
fn trunk_is_free(cfg: &TreeConfig, region: &dyn WorldGenRegion, pos: [i32; 3]) -> bool {
    trunk_valid_tree_pos(cfg, region, pos)
        || block_in_tag(region.get_block(pos[0], pos[1], pos[2]), BlockTagId::Logs)
}

fn foliage_height_sample(
    spec: FoliagePlacerSpec,
    rng: &mut WorldgenRandom,
    tree_height: i32,
) -> i32 {
    match spec {
        FoliagePlacerSpec::Blob { height, .. }
        | FoliagePlacerSpec::Bush { height, .. }
        | FoliagePlacerSpec::Fancy { height, .. }
        | FoliagePlacerSpec::Jungle { height, .. } => height,
        FoliagePlacerSpec::Spruce { trunk_height, .. } => {
            (tree_height - eval_int_dist(trunk_height, rng)).max(4)
        }
        FoliagePlacerSpec::Pine { height, .. }
        | FoliagePlacerSpec::Cherry { height, .. }
        | FoliagePlacerSpec::Poplar { height, .. } => eval_int_dist(height, rng),
        FoliagePlacerSpec::Acacia { .. } => 0,
        FoliagePlacerSpec::MegaPine { crown_height, .. } => eval_int_dist(crown_height, rng),
        FoliagePlacerSpec::DarkOak { .. } => 4,
        FoliagePlacerSpec::RandomSpread { foliage_height, .. } => {
            eval_int_dist(foliage_height, rng)
        }
    }
}

fn foliage_radius_sample(
    spec: FoliagePlacerSpec,
    rng: &mut WorldgenRandom,
    trunk_height: i32,
) -> i32 {
    match spec {
        FoliagePlacerSpec::Pine { radius, .. } => {
            eval_int_dist(radius, rng) + rng.next_int_bound((trunk_height + 1).max(1))
        }
        FoliagePlacerSpec::Blob { radius, .. }
        | FoliagePlacerSpec::Spruce { radius, .. }
        | FoliagePlacerSpec::Acacia { radius, .. }
        | FoliagePlacerSpec::Bush { radius, .. }
        | FoliagePlacerSpec::Fancy { radius, .. }
        | FoliagePlacerSpec::Jungle { radius, .. }
        | FoliagePlacerSpec::MegaPine { radius, .. }
        | FoliagePlacerSpec::DarkOak { radius, .. }
        | FoliagePlacerSpec::RandomSpread { radius, .. }
        | FoliagePlacerSpec::Cherry { radius, .. }
        | FoliagePlacerSpec::Poplar { radius, .. } => eval_int_dist(radius, rng),
    }
}

fn get_max_free_tree_height(
    region: &dyn WorldGenRegion,
    cfg: &TreeConfig,
    max_tree_height: i32,
    tree_pos: [i32; 3],
) -> i32 {
    for y in 0..=(max_tree_height + 1) {
        let r = cfg.minimum_size.radius_at(max_tree_height, y);
        for dx in -r..=r {
            for dz in -r..=r {
                let p = [tree_pos[0] + dx, tree_pos[1] + y, tree_pos[2] + dz];
                if !trunk_is_free(cfg, region, p)
                    || (!cfg.ignore_vines && is_vine_block(region.get_block(p[0], p[1], p[2])))
                {
                    return y - 2;
                }
            }
        }
    }
    max_tree_height
}

fn place_tree(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    tree_idx: usize,
) -> bool {
    let cfg = &TREE_CONFIGS[tree_idx];
    let tree_height = trunk_base_height(cfg.trunk_placer, rng);
    let foliage_height = foliage_height_sample(cfg.foliage_placer, rng, tree_height);
    let trunk_height = tree_height - foliage_height;
    let leaf_radius = foliage_radius_sample(cfg.foliage_placer, rng, trunk_height);

    let trunk_origin = if let Some(rp) = cfg.root_placer {
        [
            origin[0],
            origin[1] + eval_int_dist(rp.trunk_offset_y, rng),
            origin[2],
        ]
    } else {
        origin
    };

    let min_y = origin[1].min(trunk_origin[1]);
    let max_y = origin[1].max(trunk_origin[1]) + tree_height + 1;
    if min_y < region.min_y() + 1 || max_y > region.max_y() + 1 {
        return false;
    }

    let min_clipped = cfg.minimum_size.min_clipped_height();
    let clipped_tree_height = get_max_free_tree_height(region, cfg, tree_height, trunk_origin);
    if clipped_tree_height < tree_height && min_clipped.is_none_or(|m| clipped_tree_height < m) {
        return false;
    }

    let mut root_set = JavaBlockPosSet::new();
    let mut trunk_set = JavaBlockPosSet::new();
    let mut foliage_set = JavaBlockPosSet::new();
    let mut decoration_set = JavaBlockPosSet::new();

    if let Some(rp) = cfg.root_placer
        && !place_mangrove_roots(region, rng, eval, origin, trunk_origin, rp, &mut root_set)
    {
        return false;
    }

    let attachments = place_trunk(
        cfg,
        region,
        rng,
        eval,
        trunk_origin,
        clipped_tree_height,
        &mut trunk_set,
    );

    place_foliage(
        cfg,
        region,
        rng,
        eval,
        clipped_tree_height,
        foliage_height,
        leaf_radius,
        &attachments,
        &mut foliage_set,
    );

    if trunk_set.is_empty() && foliage_set.is_empty() {
        return false;
    }

    if cfg.dec_len > 0 {
        let mut logs_vec: Vec<[i32; 3]> = trunk_set.iter().collect();
        logs_vec.sort_by_key(|p| p[1]);
        let mut leaves_vec: Vec<[i32; 3]> = foliage_set.iter().collect();
        leaves_vec.sort_by_key(|p| p[1]);
        let mut roots_vec: Vec<[i32; 3]> = root_set.iter().collect();
        roots_vec.sort_by_key(|p| p[1]);
        run_decorators_with_set(
            cfg.dec_start,
            cfg.dec_len,
            region,
            rng,
            eval,
            &logs_vec,
            &leaves_vec,
            &roots_vec,
            Some(&mut decoration_set),
        );
    }

    update_leaves_and_edges(region, &root_set, &trunk_set, &foliage_set, &decoration_set)
}

#[derive(Clone, Copy)]
struct TreeBounds {
    min_x: i32,
    min_y: i32,
    min_z: i32,
    max_x: i32,
    max_y: i32,
    max_z: i32,
}

impl TreeBounds {
    fn from_sets(
        roots: &JavaBlockPosSet,
        trunks: &JavaBlockPosSet,
        foliage: &JavaBlockPosSet,
        decorations: &JavaBlockPosSet,
    ) -> Option<Self> {
        let mut it = roots
            .iter()
            .chain(trunks.iter())
            .chain(foliage.iter())
            .chain(decorations.iter());
        let first = it.next()?;
        let mut bb = Self {
            min_x: first[0],
            min_y: first[1],
            min_z: first[2],
            max_x: first[0],
            max_y: first[1],
            max_z: first[2],
        };
        for p in it {
            bb.min_x = bb.min_x.min(p[0]);
            bb.min_y = bb.min_y.min(p[1]);
            bb.min_z = bb.min_z.min(p[2]);
            bb.max_x = bb.max_x.max(p[0]);
            bb.max_y = bb.max_y.max(p[1]);
            bb.max_z = bb.max_z.max(p[2]);
        }
        Some(bb)
    }

    #[inline]
    fn is_inside(&self, p: [i32; 3]) -> bool {
        p[0] >= self.min_x
            && p[0] <= self.max_x
            && p[1] >= self.min_y
            && p[1] <= self.max_y
            && p[2] >= self.min_z
            && p[2] <= self.max_z
    }

    #[inline]
    fn x_span(&self) -> usize {
        (self.max_x - self.min_x + 1).max(0) as usize
    }

    #[inline]
    fn y_span(&self) -> usize {
        (self.max_y - self.min_y + 1).max(0) as usize
    }

    #[inline]
    fn z_span(&self) -> usize {
        (self.max_z - self.min_z + 1).max(0) as usize
    }
}

struct TreeVoxelShape {
    x_size: usize,
    y_size: usize,
    z_size: usize,
    bits: Vec<bool>,
}

impl TreeVoxelShape {
    fn new(x_size: usize, y_size: usize, z_size: usize) -> Self {
        Self {
            x_size,
            y_size,
            z_size,
            bits: vec![false; x_size * y_size * z_size],
        }
    }

    #[inline]
    fn idx(&self, x: usize, y: usize, z: usize) -> usize {
        (x * self.y_size + y) * self.z_size + z
    }

    #[inline]
    fn fill(&mut self, x: usize, y: usize, z: usize) {
        let i = self.idx(x, y, z);
        self.bits[i] = true;
    }

    #[inline]
    fn is_full(&self, x: usize, y: usize, z: usize) -> bool {
        self.bits[self.idx(x, y, z)]
    }

    #[inline]
    fn is_full_signed(&self, x: isize, y: isize, z: isize) -> bool {
        if x < 0
            || y < 0
            || z < 0
            || (x as usize) >= self.x_size
            || (y as usize) >= self.y_size
            || (z as usize) >= self.z_size
        {
            false
        } else {
            self.is_full(x as usize, y as usize, z as usize)
        }
    }
}

fn leaves_optional_distance_at(state: VanillaBlockState) -> Option<i32> {
    if block_in_tag(state, BlockTagId::Logs) {
        Some(0)
    } else {
        blocks::get_property(state, "distance").and_then(|v| v.parse::<i32>().ok())
    }
}

fn update_leaves_and_edges(
    region: &mut dyn WorldGenRegion,
    roots: &JavaBlockPosSet,
    trunks: &JavaBlockPosSet,
    foliage: &JavaBlockPosSet,
    decorations: &JavaBlockPosSet,
) -> bool {
    let Some(bounds) = TreeBounds::from_sets(roots, trunks, foliage, decorations) else {
        return false;
    };

    let mut shape = TreeVoxelShape::new(bounds.x_span(), bounds.y_span(), bounds.z_span());
    for p in decorations.iter().chain(roots.iter()) {
        if bounds.is_inside(p) {
            shape.fill(
                (p[0] - bounds.min_x) as usize,
                (p[1] - bounds.min_y) as usize,
                (p[2] - bounds.min_z) as usize,
            );
        }
    }

    let mut to_check: [JavaBlockPosSet; 7] = std::array::from_fn(|_| JavaBlockPosSet::new());
    for lp in trunks.iter() {
        to_check[0].insert(lp);
    }

    let mut smallest_distance = 0_usize;
    loop {
        while smallest_distance < 7 && to_check[smallest_distance].is_empty() {
            smallest_distance += 1;
        }
        if smallest_distance >= 7 {
            break;
        }
        let Some(pos) = to_check[smallest_distance].pop_first() else {
            continue;
        };
        if !bounds.is_inside(pos) {
            continue;
        }
        let sx = (pos[0] - bounds.min_x) as usize;
        let sy = (pos[1] - bounds.min_y) as usize;
        let sz = (pos[2] - bounds.min_z) as usize;
        if smallest_distance != 0 && shape.is_full(sx, sy, sz) {
            continue;
        }
        if smallest_distance != 0 {
            let st = region.get_block(pos[0], pos[1], pos[2]);
            let dist_str = match smallest_distance {
                1 => "1",
                2 => "2",
                3 => "3",
                4 => "4",
                5 => "5",
                _ => "6",
            };
            if let Some(updated) = blocks::with_property(st, "distance", dist_str) {
                let _ = region.set_block(pos[0], pos[1], pos[2], updated);
            }
        }
        shape.fill(sx, sy, sz);

        for dir in Direction::ALL {
            let step = dir.step();
            let np = [pos[0] + step[0], pos[1] + step[1], pos[2] + step[2]];
            if !bounds.is_inside(np) {
                continue;
            }
            let nx = (np[0] - bounds.min_x) as usize;
            let ny = (np[1] - bounds.min_y) as usize;
            let nz = (np[2] - bounds.min_z) as usize;
            if !shape.is_full(nx, ny, nz) {
                let cur = region.get_block(np[0], np[1], np[2]);
                if let Some(dist) = leaves_optional_distance_at(cur) {
                    let new_dist = dist.min((smallest_distance as i32) + 1);
                    if (0..7).contains(&new_dist) {
                        let nd = new_dist as usize;
                        to_check[nd].insert(np);
                        smallest_distance = smallest_distance.min(nd);
                    }
                }
            }
        }
    }

    update_tree_shape_at_edge(region, bounds, &shape);
    true
}

fn update_tree_block_shape(
    region: &mut dyn WorldGenRegion,
    pos: [i32; 3],
    dir_to_neighbor: Direction,
    neighbor_pos: [i32; 3],
) {
    let state = region.get_block(pos[0], pos[1], pos[2]);
    let neighbor_state = region.get_block(neighbor_pos[0], neighbor_pos[1], neighbor_pos[2]);

    if dir_to_neighbor == Direction::Up
        && matches!(
            state_block_name(state),
            Some("grass_block" | "podzol" | "mycelium")
        )
    {
        let snowy = if matches!(
            state_block_name(neighbor_state),
            Some("snow" | "snow_block" | "powder_snow")
        ) {
            "true"
        } else {
            "false"
        };
        if let Some(new_state) = blocks::with_property(state, "snowy", snowy)
            && new_state != state
        {
            let _ = region.set_block(pos[0], pos[1], pos[2], new_state);
        }
        return;
    }

    if let Some(dist_str) = blocks::get_property(state, "distance") {
        if let Ok(cur_dist) = dist_str.parse::<i32>() {
            let neighbor_dist = leaves_optional_distance_at(neighbor_state).unwrap_or(7);
            let dist_from_neighbor = neighbor_dist + 1;
            if dist_from_neighbor != 1 || cur_dist != dist_from_neighbor {
                region.schedule_tick(pos[0], pos[1], pos[2], state);
            }
        }
        return;
    }

    if state_block_name(state) == Some("creaking_heart") {
        region.schedule_tick(pos[0], pos[1], pos[2], state);
    }
}

fn update_tree_shape_at_edge(
    region: &mut dyn WorldGenRegion,
    bounds: TreeBounds,
    shape: &TreeVoxelShape,
) {
    let xs = shape.x_size as isize;
    let ys = shape.y_size as isize;
    let zs = shape.z_size as isize;

    for x in 0..xs {
        for y in 0..ys {
            for z in 0..zs {
                if !shape.is_full_signed(x, y, z) {
                    continue;
                }
                let pos = [
                    bounds.min_x + x as i32,
                    bounds.min_y + y as i32,
                    bounds.min_z + z as i32,
                ];
                for dir in Direction::ALL {
                    let s = dir.step();
                    if !shape.is_full_signed(
                        x + s[0] as isize,
                        y + s[1] as isize,
                        z + s[2] as isize,
                    ) {
                        let npos = [pos[0] + s[0], pos[1] + s[1], pos[2] + s[2]];
                        update_tree_block_shape(region, pos, dir, npos);
                        update_tree_block_shape(region, npos, dir.opposite(), pos);
                    }
                }
            }
        }
    }
}

impl FeatureSizeSpec {
    fn min_clipped_height(self) -> Option<i32> {
        match self {
            FeatureSizeSpec::TwoLayers {
                min_clipped_height, ..
            }
            | FeatureSizeSpec::ThreeLayers {
                min_clipped_height, ..
            } => min_clipped_height,
        }
    }

    fn radius_at(self, height: i32, y_off: i32) -> i32 {
        match self {
            FeatureSizeSpec::TwoLayers {
                limit,
                lower_size,
                upper_size,
                ..
            } => {
                if y_off < limit {
                    lower_size
                } else {
                    upper_size
                }
            }
            FeatureSizeSpec::ThreeLayers {
                limit,
                upper_limit,
                lower_size,
                middle_size,
                upper_size,
                ..
            } => {
                if y_off < limit {
                    lower_size
                } else if y_off >= height - upper_limit {
                    upper_size
                } else {
                    middle_size
                }
            }
        }
    }
}

fn trunk_base_height(spec: TrunkPlacerSpec, rng: &mut WorldgenRandom) -> i32 {
    let (bh, ra, rb) = match spec {
        TrunkPlacerSpec::Straight {
            base_height,
            rand_a,
            rand_b,
        }
        | TrunkPlacerSpec::Forking {
            base_height,
            rand_a,
            rand_b,
        }
        | TrunkPlacerSpec::Giant {
            base_height,
            rand_a,
            rand_b,
        }
        | TrunkPlacerSpec::MegaJungle {
            base_height,
            rand_a,
            rand_b,
        }
        | TrunkPlacerSpec::DarkOak {
            base_height,
            rand_a,
            rand_b,
        }
        | TrunkPlacerSpec::Fancy {
            base_height,
            rand_a,
            rand_b,
        }
        | TrunkPlacerSpec::Bending {
            base_height,
            rand_a,
            rand_b,
            ..
        }
        | TrunkPlacerSpec::UpwardsBranching {
            base_height,
            rand_a,
            rand_b,
            ..
        }
        | TrunkPlacerSpec::Cherry {
            base_height,
            rand_a,
            rand_b,
            ..
        }
        | TrunkPlacerSpec::Poplar {
            base_height,
            rand_a,
            rand_b,
            ..
        } => (base_height, rand_a, rand_b),
    };
    bh + rng.next_int_bound(ra + 1) + rng.next_int_bound(rb + 1)
}

#[derive(Clone, Copy)]
struct FoliageAttachment {
    pos: [i32; 3],
    radius_offset: i32,
    double_trunk: bool,
}

fn place_below_trunk_block(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    p: [i32; 3],
    trunks: &mut JavaBlockPosSet,
) {
    if let Some(st) = eval_bsp_optional(cfg.below_trunk_provider, region, rng, eval, p) {
        trunks.insert(p);
        let _ = region.set_block(p[0], p[1], p[2], st);
    }
}

fn place_log_with_axis(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    p: [i32; 3],
    axis: Option<&str>,
    trunks: &mut JavaBlockPosSet,
) -> bool {
    if !trunk_valid_tree_pos(cfg, region, p) {
        return false;
    }
    let st = eval_bsp(cfg.trunk_provider, region, rng, eval, p);
    let final_st = match axis {
        Some(ax) => blocks::with_property(st, "axis", ax).unwrap_or(st),
        None => st,
    };
    trunks.insert(p);
    let _ = region.set_block(p[0], p[1], p[2], final_st);
    true
}

fn place_log_if_free(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    p: [i32; 3],
    trunks: &mut JavaBlockPosSet,
) {
    if trunk_is_free(cfg, region, p) {
        let _ = place_log_with_axis(cfg, region, rng, eval, p, None, trunks);
    }
}

fn giant_place_trunk_body(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    height: i32,
    trunks: &mut JavaBlockPosSet,
) -> FoliageAttachment {
    let below = [origin[0], origin[1] - 1, origin[2]];
    place_below_trunk_block(cfg, region, rng, eval, below, trunks);
    place_below_trunk_block(
        cfg,
        region,
        rng,
        eval,
        [below[0] + 1, below[1], below[2]],
        trunks,
    );
    place_below_trunk_block(
        cfg,
        region,
        rng,
        eval,
        [below[0], below[1], below[2] + 1],
        trunks,
    );
    place_below_trunk_block(
        cfg,
        region,
        rng,
        eval,
        [below[0] + 1, below[1], below[2] + 1],
        trunks,
    );

    for hh in 0..height {
        place_log_if_free(
            cfg,
            region,
            rng,
            eval,
            [origin[0], origin[1] + hh, origin[2]],
            trunks,
        );
        if hh < height - 1 {
            place_log_if_free(
                cfg,
                region,
                rng,
                eval,
                [origin[0] + 1, origin[1] + hh, origin[2]],
                trunks,
            );
            place_log_if_free(
                cfg,
                region,
                rng,
                eval,
                [origin[0] + 1, origin[1] + hh, origin[2] + 1],
                trunks,
            );
            place_log_if_free(
                cfg,
                region,
                rng,
                eval,
                [origin[0], origin[1] + hh, origin[2] + 1],
                trunks,
            );
        }
    }

    FoliageAttachment {
        pos: [origin[0], origin[1] + height, origin[2]],
        radius_offset: 0,
        double_trunk: true,
    }
}

fn fancy_tree_shape(height: i32, y: i32) -> f32 {
    if (y as f32) < (height as f32) * 0.3 {
        return -1.0;
    }
    let radius = (height as f32) / 2.0;
    let adjacent = radius - (y as f32);
    let mut distance = (radius * radius - adjacent * adjacent).sqrt();
    if adjacent == 0.0 {
        distance = radius;
    } else if adjacent.abs() >= radius {
        return 0.0;
    }
    distance * 0.5
}

fn fancy_log_axis(start: [i32; 3], pos: [i32; 3]) -> &'static str {
    let xdiff = (pos[0] - start[0]).abs();
    let zdiff = (pos[2] - start[2]).abs();
    let maxdiff = xdiff.max(zdiff);
    if maxdiff > 0 {
        if xdiff == maxdiff { "x" } else { "z" }
    } else {
        "y"
    }
}

#[allow(clippy::too_many_arguments)]
fn fancy_make_limb(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    start: [i32; 3],
    end: [i32; 3],
    do_place: bool,
    trunks: &mut JavaBlockPosSet,
) -> bool {
    if !do_place && start == end {
        return true;
    }
    let delta = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
    let steps = delta[0].abs().max(delta[1].abs()).max(delta[2].abs());
    if steps == 0 {
        if do_place {
            let axis = fancy_log_axis(start, start);
            let _ = place_log_with_axis(cfg, region, rng, eval, start, Some(axis), trunks);
        } else if !trunk_is_free(cfg, region, start) {
            return false;
        }
        return true;
    }

    let dx = (delta[0] as f32) / (steps as f32);
    let dy = (delta[1] as f32) / (steps as f32);
    let dz = (delta[2] as f32) / (steps as f32);
    for i in 0..=steps {
        let bp = [
            start[0] + (0.5_f32 + (i as f32) * dx).floor() as i32,
            start[1] + (0.5_f32 + (i as f32) * dy).floor() as i32,
            start[2] + (0.5_f32 + (i as f32) * dz).floor() as i32,
        ];
        if do_place {
            let axis = fancy_log_axis(start, bp);
            let _ = place_log_with_axis(cfg, region, rng, eval, bp, Some(axis), trunks);
        } else if !trunk_is_free(cfg, region, bp) {
            return false;
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn cherry_generate_branch(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    tree_height: i32,
    origin: [i32; 3],
    branch_horiz_len: usize,
    branch_end_offset: usize,
    branch_dir: Direction,
    offset_from_origin: i32,
    middle_continues_upwards: bool,
    trunks: &mut JavaBlockPosSet,
) -> FoliageAttachment {
    let mut log_pos = [origin[0], origin[1] + offset_from_origin, origin[2]];
    let branch_end_pos_offset = tree_height - 1 + eval_int_dist(branch_end_offset, rng);
    let extend_away = middle_continues_upwards || branch_end_pos_offset < offset_from_origin;
    let dist_to_trunk = eval_int_dist(branch_horiz_len, rng) + i32::from(extend_away);
    let ds = branch_dir.step();
    let branch_end_pos = [
        origin[0] + ds[0] * dist_to_trunk,
        origin[1] + branch_end_pos_offset,
        origin[2] + ds[2] * dist_to_trunk,
    ];
    let steps_horiz = if extend_away { 2 } else { 1 };
    let axis = branch_dir.axis_str();

    for _ in 0..steps_horiz {
        log_pos[0] += ds[0];
        log_pos[2] += ds[2];
        let _ = place_log_with_axis(cfg, region, rng, eval, log_pos, Some(axis), trunks);
    }

    let vert_dir = if branch_end_pos[1] > log_pos[1] {
        Direction::Up
    } else {
        Direction::Down
    };
    let vs = vert_dir.step();

    loop {
        let distance = (log_pos[0] - branch_end_pos[0]).abs()
            + (log_pos[1] - branch_end_pos[1]).abs()
            + (log_pos[2] - branch_end_pos[2]).abs();
        if distance == 0 {
            return FoliageAttachment {
                pos: [branch_end_pos[0], branch_end_pos[1] + 1, branch_end_pos[2]],
                radius_offset: 0,
                double_trunk: false,
            };
        }
        let chance_vert = (branch_end_pos[1] - log_pos[1]).abs() as f32 / (distance as f32);
        let grow_vert = rng.next_float() < chance_vert;
        let ms = if grow_vert { vs } else { ds };
        log_pos = [log_pos[0] + ms[0], log_pos[1] + ms[1], log_pos[2] + ms[2]];
        let _ = place_log_with_axis(
            cfg,
            region,
            rng,
            eval,
            log_pos,
            if grow_vert { None } else { Some(axis) },
            trunks,
        );
    }
}

fn place_trunk(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    height: i32,
    trunks: &mut JavaBlockPosSet,
) -> Vec<FoliageAttachment> {
    let mut out = Vec::new();
    match cfg.trunk_placer {
        TrunkPlacerSpec::Straight { .. } => {
            place_below_trunk_block(
                cfg,
                region,
                rng,
                eval,
                [origin[0], origin[1] - 1, origin[2]],
                trunks,
            );
            for y in 0..height {
                let _ = place_log_with_axis(
                    cfg,
                    region,
                    rng,
                    eval,
                    [origin[0], origin[1] + y, origin[2]],
                    None,
                    trunks,
                );
            }
            out.push(FoliageAttachment {
                pos: [origin[0], origin[1] + height, origin[2]],
                radius_offset: 0,
                double_trunk: false,
            });
        }
        TrunkPlacerSpec::Forking { .. } => {
            place_below_trunk_block(
                cfg,
                region,
                rng,
                eval,
                [origin[0], origin[1] - 1, origin[2]],
                trunks,
            );
            let lean_dir = Direction::random_horizontal(rng);
            let lean_s = lean_dir.step();
            let lean_height = height - rng.next_int_bound(4) - 1;
            let mut lean_steps = 3 - rng.next_int_bound(3);
            let mut tx = origin[0];
            let mut tz = origin[2];
            let mut ey: Option<i32> = None;
            for yo in 0..height {
                let y = origin[1] + yo;
                if yo >= lean_height && lean_steps > 0 {
                    tx += lean_s[0];
                    tz += lean_s[2];
                    lean_steps -= 1;
                }
                if place_log_with_axis(cfg, region, rng, eval, [tx, y, tz], None, trunks) {
                    ey = Some(y + 1);
                }
            }
            if let Some(y_val) = ey {
                out.push(FoliageAttachment {
                    pos: [tx, y_val, tz],
                    radius_offset: 1,
                    double_trunk: false,
                });
            }

            tx = origin[0];
            tz = origin[2];
            let branch_dir = Direction::random_horizontal(rng);
            if branch_dir != lean_dir {
                let bs = branch_dir.step();
                let branch_pos = lean_height - rng.next_int_bound(2) - 1;
                let mut branch_steps = 1 + rng.next_int_bound(3);
                ey = None;
                let mut yo = branch_pos;
                while yo < height && branch_steps > 0 {
                    if yo >= 1 {
                        let yy = origin[1] + yo;
                        tx += bs[0];
                        tz += bs[2];
                        if place_log_with_axis(cfg, region, rng, eval, [tx, yy, tz], None, trunks) {
                            ey = Some(yy + 1);
                        }
                    }
                    yo += 1;
                    branch_steps -= 1;
                }
                if let Some(y_val) = ey {
                    out.push(FoliageAttachment {
                        pos: [tx, y_val, tz],
                        radius_offset: 0,
                        double_trunk: false,
                    });
                }
            }
        }
        TrunkPlacerSpec::Giant { .. } => {
            out.push(giant_place_trunk_body(
                cfg, region, rng, eval, origin, height, trunks,
            ));
        }
        TrunkPlacerSpec::MegaJungle { .. } => {
            out.push(giant_place_trunk_body(
                cfg, region, rng, eval, origin, height, trunks,
            ));
            let mut branch_h = height - 2 - rng.next_int_bound(4);
            while branch_h > height / 2 {
                let ang = rng.next_float() * 6.283_185_5_f32;
                let mut bx = 0_i32;
                let mut bz = 0_i32;
                for b in 0..5 {
                    bx = (1.5_f64 + f64::from(ang).cos() * f64::from(b)) as i32;
                    bz = (1.5_f64 + f64::from(ang).sin() * f64::from(b)) as i32;
                    let _ = place_log_with_axis(
                        cfg,
                        region,
                        rng,
                        eval,
                        [
                            origin[0] + bx,
                            origin[1] + branch_h - 3 + b / 2,
                            origin[2] + bz,
                        ],
                        None,
                        trunks,
                    );
                }
                out.push(FoliageAttachment {
                    pos: [origin[0] + bx, origin[1] + branch_h, origin[2] + bz],
                    radius_offset: -2,
                    double_trunk: false,
                });
                branch_h -= 2 + rng.next_int_bound(4);
            }
        }
        TrunkPlacerSpec::DarkOak { .. } => {
            let below = [origin[0], origin[1] - 1, origin[2]];
            place_below_trunk_block(cfg, region, rng, eval, below, trunks);
            place_below_trunk_block(
                cfg,
                region,
                rng,
                eval,
                [below[0] + 1, below[1], below[2]],
                trunks,
            );
            place_below_trunk_block(
                cfg,
                region,
                rng,
                eval,
                [below[0], below[1], below[2] + 1],
                trunks,
            );
            place_below_trunk_block(
                cfg,
                region,
                rng,
                eval,
                [below[0] + 1, below[1], below[2] + 1],
                trunks,
            );
            let lean_dir = Direction::random_horizontal(rng);
            let ls = lean_dir.step();
            let lean_height = height - rng.next_int_bound(4);
            let mut lean_steps = 2 - rng.next_int_bound(3);
            let x = origin[0];
            let y = origin[1];
            let z = origin[2];
            let mut tx = x;
            let mut tz = z;
            let ey = y + height - 1;
            for ox in 0..height {
                if ox >= lean_height && lean_steps > 0 {
                    tx += ls[0];
                    tz += ls[2];
                    lean_steps -= 1;
                }
                let oz = y + ox;
                if is_air_or_leaves(region, [tx, oz, tz]) {
                    let _ = place_log_with_axis(cfg, region, rng, eval, [tx, oz, tz], None, trunks);
                    let _ =
                        place_log_with_axis(cfg, region, rng, eval, [tx + 1, oz, tz], None, trunks);
                    let _ =
                        place_log_with_axis(cfg, region, rng, eval, [tx, oz, tz + 1], None, trunks);
                    let _ = place_log_with_axis(
                        cfg,
                        region,
                        rng,
                        eval,
                        [tx + 1, oz, tz + 1],
                        None,
                        trunks,
                    );
                }
            }
            out.push(FoliageAttachment {
                pos: [tx, ey, tz],
                radius_offset: 0,
                double_trunk: true,
            });
            for ox in -1..=2_i32 {
                for oz in -1..=2_i32 {
                    if (!(0..=1).contains(&ox) || !(0..=1).contains(&oz))
                        && rng.next_int_bound(3) <= 0
                    {
                        let length = rng.next_int_bound(3) + 2;
                        for branch_y in 0..length {
                            let _ = place_log_with_axis(
                                cfg,
                                region,
                                rng,
                                eval,
                                [x + ox, ey - branch_y - 1, z + oz],
                                None,
                                trunks,
                            );
                        }
                        out.push(FoliageAttachment {
                            pos: [x + ox, ey, z + oz],
                            radius_offset: 0,
                            double_trunk: false,
                        });
                    }
                }
            }
        }
        TrunkPlacerSpec::Fancy { .. } => {
            let f_height = height + 2;
            let trunk_height = (f64::from(f_height) * 0.618).floor() as i32;
            place_below_trunk_block(
                cfg,
                region,
                rng,
                eval,
                [origin[0], origin[1] - 1, origin[2]],
                trunks,
            );
            let clusters_per_y =
                1.min((1.382 + (f64::from(f_height) / 13.0).powi(2)).floor() as i32);
            let trunk_top = origin[1] + trunk_height;
            let mut relative_y = f_height - 5;
            let mut foliage_coords: Vec<(FoliageAttachment, i32)> = Vec::new();
            foliage_coords.push((
                FoliageAttachment {
                    pos: [origin[0], origin[1] + relative_y, origin[2]],
                    radius_offset: 0,
                    double_trunk: false,
                },
                trunk_top,
            ));

            while relative_y >= 0 {
                let shape = fancy_tree_shape(f_height, relative_y);
                if shape >= 0.0 {
                    for _ in 0..clusters_per_y {
                        let radius = f64::from(shape) * (f64::from(rng.next_float()) + 0.328);
                        let angle = f64::from(rng.next_float() * 2.0) * std::f64::consts::PI;
                        let x = (radius * angle.sin() + 0.5).floor() as i32;
                        let z = (radius * angle.cos() + 0.5).floor() as i32;
                        let check_start =
                            [origin[0] + x, origin[1] + relative_y - 1, origin[2] + z];
                        let check_end = [check_start[0], check_start[1] + 5, check_start[2]];
                        if fancy_make_limb(
                            cfg,
                            region,
                            rng,
                            eval,
                            check_start,
                            check_end,
                            false,
                            trunks,
                        ) {
                            let dx = origin[0] - check_start[0];
                            let dz = origin[2] - check_start[2];
                            let branch_height = f64::from(check_start[1])
                                - f64::from(dx * dx + dz * dz).sqrt() * 0.381;
                            let branch_top = if branch_height > f64::from(trunk_top) {
                                trunk_top
                            } else {
                                branch_height as i32
                            };
                            let check_branch_base = [origin[0], branch_top, origin[2]];
                            if fancy_make_limb(
                                cfg,
                                region,
                                rng,
                                eval,
                                check_branch_base,
                                check_start,
                                false,
                                trunks,
                            ) {
                                foliage_coords.push((
                                    FoliageAttachment {
                                        pos: check_start,
                                        radius_offset: 0,
                                        double_trunk: false,
                                    },
                                    branch_top,
                                ));
                            }
                        }
                    }
                }
                relative_y -= 1;
            }

            let _ = fancy_make_limb(
                cfg,
                region,
                rng,
                eval,
                origin,
                [origin[0], origin[1] + trunk_height, origin[2]],
                true,
                trunks,
            );
            for &(att, branch_base) in &foliage_coords {
                let base_coord = [origin[0], branch_base, origin[2]];
                if base_coord != att.pos
                    && f64::from(branch_base - origin[1]) >= f64::from(f_height) * 0.2
                {
                    let _ =
                        fancy_make_limb(cfg, region, rng, eval, base_coord, att.pos, true, trunks);
                }
            }
            for (att, branch_base) in foliage_coords {
                if f64::from(branch_base - origin[1]) >= f64::from(f_height) * 0.2 {
                    out.push(att);
                }
            }
        }
        TrunkPlacerSpec::Bending {
            min_height_for_leaves,
            bend_length,
            ..
        } => {
            let dir = Direction::random_horizontal(rng);
            let s = dir.step();
            let log_height = height - 1;
            let mut pos = origin;
            place_below_trunk_block(
                cfg,
                region,
                rng,
                eval,
                [origin[0], origin[1] - 1, origin[2]],
                trunks,
            );
            for i in 0..=log_height {
                if i + 1 >= log_height + rng.next_int_bound(2) {
                    pos[0] += s[0];
                    pos[2] += s[2];
                }
                if valid_tree_pos(region, pos) {
                    let _ = place_log_with_axis(cfg, region, rng, eval, pos, None, trunks);
                }
                if i >= min_height_for_leaves {
                    out.push(FoliageAttachment {
                        pos,
                        radius_offset: 0,
                        double_trunk: false,
                    });
                }
                pos[1] += 1;
            }
            let bl = eval_int_dist(bend_length, rng);
            for _ in 0..=bl {
                if valid_tree_pos(region, pos) {
                    let _ = place_log_with_axis(cfg, region, rng, eval, pos, None, trunks);
                }
                out.push(FoliageAttachment {
                    pos,
                    radius_offset: 0,
                    double_trunk: false,
                });
                pos[0] += s[0];
                pos[2] += s[2];
            }
        }
        TrunkPlacerSpec::UpwardsBranching {
            extra_branch_steps,
            place_branch_prob,
            extra_branch_length,
            ..
        } => {
            for height_pos in 0..height {
                let cur_y = origin[1] + height_pos;
                let log_p = [origin[0], cur_y, origin[2]];
                if place_log_with_axis(cfg, region, rng, eval, log_p, None, trunks)
                    && height_pos < height - 1
                    && rng.next_float() < place_branch_prob
                {
                    let branch_dir = Direction::random_horizontal(rng);
                    let branch_len = eval_int_dist(extra_branch_length, rng);
                    let branch_pos =
                        (branch_len - eval_int_dist(extra_branch_length, rng) - 1).max(0);
                    let mut branch_steps = eval_int_dist(extra_branch_steps, rng);
                    let bs = branch_dir.step();
                    let mut height_along_branch = cur_y + branch_pos;
                    let mut lx = origin[0];
                    let mut lz = origin[2];
                    let mut idx = branch_pos;
                    while idx < height && branch_steps > 0 {
                        if idx >= 1 {
                            let placement_h = cur_y + idx;
                            lx += bs[0];
                            lz += bs[2];
                            height_along_branch = placement_h;
                            let bp = [lx, placement_h, lz];
                            if place_log_with_axis(cfg, region, rng, eval, bp, None, trunks) {
                                height_along_branch = placement_h + 1;
                            }
                            out.push(FoliageAttachment {
                                pos: bp,
                                radius_offset: 0,
                                double_trunk: false,
                            });
                        }
                        idx += 1;
                        branch_steps -= 1;
                    }
                    if height_along_branch - cur_y > 1 {
                        let foliage_pos = [lx, height_along_branch, lz];
                        out.push(FoliageAttachment {
                            pos: foliage_pos,
                            radius_offset: 0,
                            double_trunk: false,
                        });
                        out.push(FoliageAttachment {
                            pos: [lx, height_along_branch - 2, lz],
                            radius_offset: 0,
                            double_trunk: false,
                        });
                    }
                }
                if height_pos == height - 1 {
                    out.push(FoliageAttachment {
                        pos: [origin[0], cur_y + 1, origin[2]],
                        radius_offset: 0,
                        double_trunk: false,
                    });
                }
            }
        }
        TrunkPlacerSpec::Cherry {
            branch_count,
            branch_horiz_len,
            branch_start_min,
            branch_start_max,
            branch_end_offset,
            ..
        } => {
            place_below_trunk_block(
                cfg,
                region,
                rng,
                eval,
                [origin[0], origin[1] - 1, origin[2]],
                trunks,
            );
            let first_off = (height - 1
                + rng.next_int_between_inclusive(branch_start_min, branch_start_max))
            .max(0);
            let mut second_off = (height - 1
                + rng.next_int_between_inclusive(
                    branch_start_min,
                    (branch_start_max - 1).max(branch_start_min),
                ))
            .max(0);
            if second_off >= first_off {
                second_off += 1;
            }
            let cnt = eval_int_dist(branch_count, rng);
            let has_middle = cnt == 3;
            let has_both_sides = cnt >= 2;
            let trunk_height = if has_middle {
                height
            } else if has_both_sides {
                first_off.max(second_off) + 1
            } else {
                first_off + 1
            };
            for y_off in 0..trunk_height {
                let _ = place_log_with_axis(
                    cfg,
                    region,
                    rng,
                    eval,
                    [origin[0], origin[1] + y_off, origin[2]],
                    None,
                    trunks,
                );
            }
            if has_middle {
                out.push(FoliageAttachment {
                    pos: [origin[0], origin[1] + trunk_height, origin[2]],
                    radius_offset: 0,
                    double_trunk: false,
                });
            }
            let tree_dir = Direction::random_horizontal(rng);
            out.push(cherry_generate_branch(
                cfg,
                region,
                rng,
                eval,
                height,
                origin,
                branch_horiz_len,
                branch_end_offset,
                tree_dir,
                first_off,
                first_off < trunk_height - 1,
                trunks,
            ));
            if has_both_sides {
                out.push(cherry_generate_branch(
                    cfg,
                    region,
                    rng,
                    eval,
                    height,
                    origin,
                    branch_horiz_len,
                    branch_end_offset,
                    tree_dir.opposite(),
                    second_off,
                    second_off < trunk_height - 1,
                    trunks,
                ));
            }
        }
        TrunkPlacerSpec::Poplar {
            trunk_height_above_branches,
            branch_amount,
            ..
        } => {
            place_below_trunk_block(
                cfg,
                region,
                rng,
                eval,
                [origin[0], origin[1] - 1, origin[2]],
                trunks,
            );
            let trunk_height_up_to_branches =
                height - eval_int_dist(trunk_height_above_branches, rng);
            for y_off in 0..height {
                let _ = place_log_with_axis(
                    cfg,
                    region,
                    rng,
                    eval,
                    [origin[0], origin[1] + y_off, origin[2]],
                    None,
                    trunks,
                );
                let mut all_dirs = Direction::ALL;
                shuffle_slice(&mut all_dirs, rng);
                let horiz_dirs: Vec<Direction> = all_dirs
                    .into_iter()
                    .filter(|d| !matches!(d, Direction::Up | Direction::Down))
                    .collect();
                if trunk_height_up_to_branches - 1 == y_off {
                    let branches = eval_int_dist(branch_amount, rng);
                    for &bdir in horiz_dirs
                        .iter()
                        .take((branches.max(0) as usize).min(horiz_dirs.len()))
                    {
                        let bs = bdir.step();
                        let _ = place_log_with_axis(
                            cfg,
                            region,
                            rng,
                            eval,
                            [origin[0] + bs[0], origin[1] + y_off, origin[2] + bs[2]],
                            Some(bdir.axis_str()),
                            trunks,
                        );
                    }
                }
            }
            out.push(FoliageAttachment {
                pos: [
                    origin[0],
                    origin[1] + trunk_height_up_to_branches,
                    origin[2],
                ],
                radius_offset: 0,
                double_trunk: false,
            });
        }
    }
    out
}

fn try_place_leaf(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    p: [i32; 3],
    foliage: &mut JavaBlockPosSet,
) -> bool {
    let cur = region.get_block(p[0], p[1], p[2]);
    let is_persistent = blocks::get_property(cur, "persistent") == Some("true");
    if !is_persistent && valid_tree_pos(region, p) {
        let mut st = eval_bsp(cfg.foliage_provider, region, rng, eval, p);
        if blocks::get_property(st, "waterlogged").is_some() {
            let waterlogged = is_source_water(cur);
            if let Some(wl) = blocks::with_waterlogged(st, waterlogged) {
                st = wl;
            }
        }
        foliage.insert(p);
        let _ = region.set_block(p[0], p[1], p[2], st);
        true
    } else {
        false
    }
}

type SkipLeafFn<'a> = &'a dyn Fn(&mut WorldgenRandom, i32, i32, i32, i32, bool) -> bool;

fn should_skip_location_signed(
    rng: &mut WorldgenRandom,
    dx: i32,
    y: i32,
    dz: i32,
    current_radius: i32,
    double_trunk: bool,
    skip_unsigned: SkipLeafFn<'_>,
) -> bool {
    let (min_dx, min_dz) = if double_trunk {
        (dx.abs().min((dx - 1).abs()), dz.abs().min((dz - 1).abs()))
    } else {
        (dx.abs(), dz.abs())
    };
    skip_unsigned(rng, min_dx, y, min_dz, current_radius, double_trunk)
}

#[allow(clippy::too_many_arguments)]
fn place_leaves_row(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    current_radius: i32,
    y: i32,
    double_trunk: bool,
    foliage: &mut JavaBlockPosSet,
    skip_unsigned: SkipLeafFn<'_>,
) {
    let extra = i32::from(double_trunk);
    for dx in -current_radius..=(current_radius + extra) {
        for dz in -current_radius..=(current_radius + extra) {
            if !should_skip_location_signed(
                rng,
                dx,
                y,
                dz,
                current_radius,
                double_trunk,
                skip_unsigned,
            ) {
                let _ = try_place_leaf(
                    cfg,
                    region,
                    rng,
                    eval,
                    [origin[0] + dx, origin[1] + y, origin[2] + dz],
                    foliage,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn cherry_try_place_extension(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    chance: f32,
    log_pos: [i32; 3],
    pos: [i32; 3],
    foliage: &mut JavaBlockPosSet,
) -> bool {
    let dist =
        (pos[0] - log_pos[0]).abs() + (pos[1] - log_pos[1]).abs() + (pos[2] - log_pos[2]).abs();
    if dist >= 7 || rng.next_float() > chance {
        false
    } else {
        try_place_leaf(cfg, region, rng, eval, pos, foliage)
    }
}

#[allow(clippy::too_many_arguments)]
fn place_leaves_row_with_hanging_leaves_below(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    current_radius: i32,
    y: i32,
    double_trunk: bool,
    hanging_chance: f32,
    hanging_ext_chance: f32,
    foliage: &mut JavaBlockPosSet,
    skip_unsigned: SkipLeafFn<'_>,
) {
    place_leaves_row(
        cfg,
        region,
        rng,
        eval,
        origin,
        current_radius,
        y,
        double_trunk,
        foliage,
        skip_unsigned,
    );
    let extra = i32::from(double_trunk);
    let log_pos = [origin[0], origin[1] - 1, origin[2]];
    for along_edge in Direction::HORIZONTAL {
        let to_edge = along_edge.clockwise();
        let positive_axis = matches!(to_edge, Direction::East | Direction::South);
        let offset_to_edge = if positive_axis {
            current_radius + extra
        } else {
            current_radius
        };
        let ts = to_edge.step();
        let as_step = along_edge.step();
        let mut pos = [
            origin[0] + ts[0] * offset_to_edge - as_step[0] * current_radius,
            origin[1] + y - 1,
            origin[2] + ts[2] * offset_to_edge - as_step[2] * current_radius,
        ];
        let mut offset_along_edge = -current_radius;
        while offset_along_edge < current_radius + extra {
            let above = [pos[0], pos[1] + 1, pos[2]];
            let leaves_above = foliage.contains(&above);
            if leaves_above
                && cherry_try_place_extension(
                    cfg,
                    region,
                    rng,
                    eval,
                    hanging_chance,
                    log_pos,
                    pos,
                    foliage,
                )
            {
                let below = [pos[0], pos[1] - 1, pos[2]];
                let _ = cherry_try_place_extension(
                    cfg,
                    region,
                    rng,
                    eval,
                    hanging_ext_chance,
                    log_pos,
                    below,
                    foliage,
                );
            }
            offset_along_edge += 1;
            pos[0] += as_step[0];
            pos[2] += as_step[2];
        }
    }
}

#[inline]
fn poplar_should_row_be_partial_rhombus(foliage_height: i32, y: i32) -> bool {
    foliage_height - 1 == y || foliage_height - 2 == y
}

#[inline]
fn poplar_corner_blocks_to_cut(
    dx: i32,
    dz: i32,
    current_radius: i32,
    partial_rhombus: bool,
    flip_rhombus_shape: bool,
) -> i32 {
    let small_corner = if flip_rhombus_shape {
        (dx > 0 && dz > 0) || (dz < 0 && dx < 0)
    } else {
        (dx > 0 && dz < 0) || (dz > 0 && dx < 0)
    };
    if small_corner {
        current_radius - 1
    } else if partial_rhombus {
        current_radius + 1
    } else {
        current_radius
    }
}

#[inline]
fn poplar_is_within_rhombus(
    current_radius: i32,
    abs_dx: i32,
    abs_dz: i32,
    corner_cut: i32,
    additional_side_removal: i32,
) -> bool {
    abs_dx + abs_dz <= current_radius * 2 - (corner_cut + additional_side_removal)
}

#[allow(clippy::too_many_arguments)]
fn poplar_place_leaves_row(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    current_radius: i32,
    y: i32,
    double_trunk: bool,
    foliage_height: i32,
    flip_rhombus_shape: bool,
    side_hole_chance: f32,
    foliage: &mut JavaBlockPosSet,
) {
    let extra = i32::from(double_trunk);
    let partial = poplar_should_row_be_partial_rhombus(foliage_height, y);
    for dx in -current_radius..=(current_radius + extra) {
        for dz in -current_radius..=(current_radius + extra) {
            let corner_cut =
                poplar_corner_blocks_to_cut(dx, dz, current_radius, partial, flip_rhombus_shape);
            let abs_dx = dx.abs();
            let abs_dz = dz.abs();
            let is_edge = abs_dx == current_radius || abs_dz == current_radius;
            let skip = if partial && is_edge {
                true
            } else {
                let extra_cut = i32::from(rng.next_float() <= side_hole_chance);
                !poplar_is_within_rhombus(current_radius, abs_dx, abs_dz, corner_cut, extra_cut)
            };
            if !skip {
                let _ = try_place_leaf(
                    cfg,
                    region,
                    rng,
                    eval,
                    [origin[0] + dx, origin[1] + y, origin[2] + dz],
                    foliage,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn poplar_replace_leaves_with_log(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    current_radius: i32,
    y: i32,
    double_trunk: bool,
    foliage_height: i32,
    flip_rhombus_shape: bool,
    foliage: &mut JavaBlockPosSet,
) {
    let extra = i32::from(double_trunk);
    let partial = poplar_should_row_be_partial_rhombus(foliage_height, y);
    for dx in -current_radius..=(current_radius + extra) {
        for dz in -current_radius..=(current_radius + extra) {
            let abs_dz = dz.abs();
            let abs_dx = dx.abs();
            let corner_cut =
                poplar_corner_blocks_to_cut(dx, dz, current_radius, partial, flip_rhombus_shape);
            if poplar_is_within_rhombus(current_radius, abs_dx, abs_dz, corner_cut, 2)
                && ((abs_dz == 0 && current_radius - abs_dx >= 4)
                    || (abs_dx == 0 && current_radius - abs_dz >= 4))
            {
                let pos = [origin[0] + dx, origin[1] + y, origin[2] + dz];
                let expected_leaf = eval_bsp(cfg.foliage_provider, region, rng, eval, pos);
                if region.get_block(pos[0], pos[1], pos[2]) == expected_leaf {
                    let axis = if abs_dz == 0 { "x" } else { "z" };
                    let trunk_st = eval_bsp(cfg.trunk_provider, region, rng, eval, pos);
                    let rot = blocks::with_property(trunk_st, "axis", axis).unwrap_or(trunk_st);
                    foliage.insert(pos);
                    let _ = region.set_block(pos[0], pos[1], pos[2], rot);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn place_foliage(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    tree_height: i32,
    foliage_height: i32,
    leaf_radius: i32,
    attachments: &[FoliageAttachment],
    foliage: &mut JavaBlockPosSet,
) {
    for &att in attachments {
        match cfg.foliage_placer {
            FoliagePlacerSpec::Blob { offset, .. } => {
                let off = eval_int_dist(offset, rng);
                let fh = foliage_height;
                for yo in ((off - fh)..=off).rev() {
                    let cur_r = (leaf_radius + att.radius_offset - 1 - yo / 2).max(0);
                    place_leaves_row(
                        cfg,
                        region,
                        rng,
                        eval,
                        att.pos,
                        cur_r,
                        yo,
                        att.double_trunk,
                        foliage,
                        &|rn, dx, y, dz, cr, _| {
                            dx == cr && dz == cr && (rn.next_int_bound(2) == 0 || y == 0)
                        },
                    );
                }
            }
            FoliagePlacerSpec::Bush { offset, .. } => {
                let off = eval_int_dist(offset, rng);
                let fh = foliage_height;
                for yo in ((off - fh)..=off).rev() {
                    let cur_r = leaf_radius + att.radius_offset - 1 - yo;
                    place_leaves_row(
                        cfg,
                        region,
                        rng,
                        eval,
                        att.pos,
                        cur_r,
                        yo,
                        att.double_trunk,
                        foliage,
                        &|rn, dx, _, dz, cr, _| dx == cr && dz == cr && rn.next_int_bound(2) == 0,
                    );
                }
            }
            FoliagePlacerSpec::Fancy { offset, .. } => {
                let off = eval_int_dist(offset, rng);
                for yo in ((off - foliage_height)..=off).rev() {
                    let cur_r = leaf_radius + i32::from(yo != off && yo != off - foliage_height);
                    place_leaves_row(
                        cfg,
                        region,
                        rng,
                        eval,
                        att.pos,
                        cur_r,
                        yo,
                        att.double_trunk,
                        foliage,
                        &|_, dx, _, dz, cr, _| {
                            let fx = (dx as f32) + 0.5;
                            let fz = (dz as f32) + 0.5;
                            fx * fx + fz * fz > (cr * cr) as f32
                        },
                    );
                }
            }
            FoliagePlacerSpec::Spruce { offset, .. } => {
                let off = eval_int_dist(offset, rng);
                let mut cur_r = rng.next_int_bound(2);
                let mut max_r = 1_i32;
                let mut min_r = 0_i32;
                let fh = foliage_height;
                for yo in (-fh..=off).rev() {
                    place_leaves_row(
                        cfg,
                        region,
                        rng,
                        eval,
                        att.pos,
                        cur_r,
                        yo,
                        att.double_trunk,
                        foliage,
                        &|_, dx, _, dz, cr, _| dx == cr && dz == cr && cr > 0,
                    );
                    if cur_r >= max_r {
                        cur_r = min_r;
                        min_r = 1;
                        max_r = (max_r + 1).min(leaf_radius + att.radius_offset);
                    } else {
                        cur_r += 1;
                    }
                }
            }
            FoliagePlacerSpec::Pine { offset, .. } => {
                let off = eval_int_dist(offset, rng);
                let mut cur_r = 0_i32;
                let fh = foliage_height;
                for yo in ((off - fh)..=off).rev() {
                    place_leaves_row(
                        cfg,
                        region,
                        rng,
                        eval,
                        att.pos,
                        cur_r,
                        yo,
                        att.double_trunk,
                        foliage,
                        &|_, dx, _, dz, cr, _| dx == cr && dz == cr && cr > 0,
                    );
                    if cur_r >= 1 && yo == off - fh + 1 {
                        cur_r -= 1;
                    } else if cur_r < leaf_radius + att.radius_offset {
                        cur_r += 1;
                    }
                }
            }
            FoliagePlacerSpec::Acacia { offset, .. } => {
                let off = eval_int_dist(offset, rng);
                let fpos = [att.pos[0], att.pos[1] + off, att.pos[2]];
                let fh = foliage_height;
                let skip = |_: &mut WorldgenRandom, dx: i32, y: i32, dz: i32, cr: i32, _: bool| {
                    if y == 0 {
                        (dx > 1 || dz > 1) && dx != 0 && dz != 0
                    } else {
                        dx == cr && dz == cr && cr > 0
                    }
                };
                place_leaves_row(
                    cfg,
                    region,
                    rng,
                    eval,
                    fpos,
                    leaf_radius + att.radius_offset,
                    -1 - fh,
                    att.double_trunk,
                    foliage,
                    &skip,
                );
                place_leaves_row(
                    cfg,
                    region,
                    rng,
                    eval,
                    fpos,
                    leaf_radius - 1,
                    -fh,
                    att.double_trunk,
                    foliage,
                    &skip,
                );
                place_leaves_row(
                    cfg,
                    region,
                    rng,
                    eval,
                    fpos,
                    leaf_radius + att.radius_offset - 1,
                    0,
                    att.double_trunk,
                    foliage,
                    &skip,
                );
            }
            FoliagePlacerSpec::Jungle { offset, .. } => {
                let off = eval_int_dist(offset, rng);
                let leaf_h = if att.double_trunk {
                    foliage_height
                } else {
                    1 + rng.next_int_bound(2)
                };
                for yo in ((off - leaf_h)..=off).rev() {
                    let cur_r = leaf_radius + att.radius_offset + 1 - yo;
                    place_leaves_row(
                        cfg,
                        region,
                        rng,
                        eval,
                        att.pos,
                        cur_r,
                        yo,
                        att.double_trunk,
                        foliage,
                        &|_, dx, _, dz, cr, _| dx + dz >= 7 || dx * dx + dz * dz > cr * cr,
                    );
                }
            }
            FoliagePlacerSpec::MegaPine { offset, .. } => {
                let off = eval_int_dist(offset, rng);
                let mut prev_r = 0_i32;
                let fh = foliage_height;
                for yy in (att.pos[1] - fh + off)..=(att.pos[1] + off) {
                    let yo = att.pos[1] - yy;
                    let smooth_r = leaf_radius
                        + att.radius_offset
                        + ((yo as f32 / fh as f32) * 3.5_f32).floor() as i32;
                    let jagged_r = if yo > 0 && smooth_r == prev_r && (yy & 1) == 0 {
                        smooth_r + 1
                    } else {
                        smooth_r
                    };
                    place_leaves_row(
                        cfg,
                        region,
                        rng,
                        eval,
                        [att.pos[0], yy, att.pos[2]],
                        jagged_r,
                        0,
                        att.double_trunk,
                        foliage,
                        &|_, dx, _, dz, cr, _| dx + dz >= 7 || dx * dx + dz * dz > cr * cr,
                    );
                    prev_r = smooth_r;
                }
            }
            FoliagePlacerSpec::DarkOak { offset, .. } => {
                let off = eval_int_dist(offset, rng);
                let pos = [att.pos[0], att.pos[1] + off, att.pos[2]];
                let extra = i32::from(att.double_trunk);
                let place_dark_oak_row =
                    |r: &mut dyn WorldGenRegion,
                     rn: &mut WorldgenRandom,
                     ev: &mut FeatureEvalContext,
                     cur_r: i32,
                     yo: i32,
                     fol: &mut JavaBlockPosSet| {
                        for dx in -cur_r..=(cur_r + extra) {
                            for dz in -cur_r..=(cur_r + extra) {
                                let skip = if yo == 0
                                    && att.double_trunk
                                    && (dx == -cur_r || dx >= cur_r)
                                    && (dz == -cur_r || dz >= cur_r)
                                {
                                    true
                                } else {
                                    let adx = if att.double_trunk {
                                        dx.abs().min((dx - 1).abs())
                                    } else {
                                        dx.abs()
                                    };
                                    let adz = if att.double_trunk {
                                        dz.abs().min((dz - 1).abs())
                                    } else {
                                        dz.abs()
                                    };
                                    if yo == -1 && !att.double_trunk {
                                        adx == cur_r && adz == cur_r
                                    } else if yo == 1 {
                                        adx + adz > cur_r * 2 - 2
                                    } else {
                                        false
                                    }
                                };
                                if !skip {
                                    let _ = try_place_leaf(
                                        cfg,
                                        r,
                                        rn,
                                        ev,
                                        [pos[0] + dx, pos[1] + yo, pos[2] + dz],
                                        fol,
                                    );
                                }
                            }
                        }
                    };
                if att.double_trunk {
                    place_dark_oak_row(region, rng, eval, leaf_radius + 2, -1, foliage);
                    place_dark_oak_row(region, rng, eval, leaf_radius + 3, 0, foliage);
                    place_dark_oak_row(region, rng, eval, leaf_radius + 2, 1, foliage);
                    if rng.next_bool() {
                        place_dark_oak_row(region, rng, eval, leaf_radius, 2, foliage);
                    }
                } else {
                    place_dark_oak_row(region, rng, eval, leaf_radius + 2, -1, foliage);
                    place_dark_oak_row(region, rng, eval, leaf_radius + 1, 0, foliage);
                }
            }
            FoliagePlacerSpec::RandomSpread {
                offset, attempts, ..
            } => {
                let _ = eval_int_dist(offset, rng);
                for _ in 0..attempts {
                    let p = [
                        att.pos[0] + rng.next_int_bound(leaf_radius)
                            - rng.next_int_bound(leaf_radius),
                        att.pos[1] + rng.next_int_bound(foliage_height)
                            - rng.next_int_bound(foliage_height),
                        att.pos[2] + rng.next_int_bound(leaf_radius)
                            - rng.next_int_bound(leaf_radius),
                    ];
                    let _ = try_place_leaf(cfg, region, rng, eval, p, foliage);
                }
            }
            FoliagePlacerSpec::Cherry {
                offset,
                wide_bottom_hole,
                corner_hole,
                hanging_leaves,
                hanging_ext,
                ..
            } => {
                let off = eval_int_dist(offset, rng);
                let fpos = [att.pos[0], att.pos[1] + off, att.pos[2]];
                let cur_r = leaf_radius + att.radius_offset - 1;
                let skip = |rn: &mut WorldgenRandom, dx: i32, y: i32, dz: i32, cr: i32, _: bool| {
                    if y == -1 && (dx == cr || dz == cr) && rn.next_float() < wide_bottom_hole {
                        true
                    } else {
                        let corner = dx == cr && dz == cr;
                        if cr > 2 {
                            corner || (dx + dz > cr * 2 - 2 && rn.next_float() < corner_hole)
                        } else {
                            corner && rn.next_float() < corner_hole
                        }
                    }
                };
                place_leaves_row(
                    cfg,
                    region,
                    rng,
                    eval,
                    fpos,
                    cur_r - 2,
                    foliage_height - 3,
                    att.double_trunk,
                    foliage,
                    &skip,
                );
                place_leaves_row(
                    cfg,
                    region,
                    rng,
                    eval,
                    fpos,
                    cur_r - 1,
                    foliage_height - 4,
                    att.double_trunk,
                    foliage,
                    &skip,
                );
                for y in (0..=(foliage_height - 5)).rev() {
                    place_leaves_row(
                        cfg,
                        region,
                        rng,
                        eval,
                        fpos,
                        cur_r,
                        y,
                        att.double_trunk,
                        foliage,
                        &skip,
                    );
                }
                place_leaves_row_with_hanging_leaves_below(
                    cfg,
                    region,
                    rng,
                    eval,
                    fpos,
                    cur_r,
                    -1,
                    att.double_trunk,
                    hanging_leaves,
                    hanging_ext,
                    foliage,
                    &skip,
                );
                place_leaves_row_with_hanging_leaves_below(
                    cfg,
                    region,
                    rng,
                    eval,
                    fpos,
                    cur_r - 1,
                    -2,
                    att.double_trunk,
                    hanging_leaves,
                    hanging_ext,
                    foliage,
                    &skip,
                );
            }
            FoliagePlacerSpec::Poplar {
                offset,
                side_hole_chance,
                ..
            } => {
                let off = eval_int_dist(offset, rng);
                let fpos = [att.pos[0], att.pos[1] + off, att.pos[2]];
                let cur_r = leaf_radius + att.radius_offset - 1;
                let flip_rhombus = rng.next_bool();
                let fh = foliage_height;
                poplar_place_leaves_row(
                    cfg,
                    region,
                    rng,
                    eval,
                    fpos,
                    cur_r - 2,
                    fh - 1,
                    att.double_trunk,
                    fh,
                    flip_rhombus,
                    side_hole_chance,
                    foliage,
                );
                poplar_place_leaves_row(
                    cfg,
                    region,
                    rng,
                    eval,
                    fpos,
                    cur_r - 1,
                    fh - 2,
                    att.double_trunk,
                    fh,
                    flip_rhombus,
                    side_hole_chance,
                    foliage,
                );
                poplar_place_leaves_row(
                    cfg,
                    region,
                    rng,
                    eval,
                    fpos,
                    cur_r - 1,
                    fh - 3,
                    att.double_trunk,
                    fh,
                    flip_rhombus,
                    side_hole_chance,
                    foliage,
                );
                for y in (1..=(fh - 4)).rev() {
                    poplar_place_leaves_row(
                        cfg,
                        region,
                        rng,
                        eval,
                        fpos,
                        cur_r,
                        y,
                        att.double_trunk,
                        fh,
                        flip_rhombus,
                        side_hole_chance,
                        foliage,
                    );
                }
                poplar_replace_leaves_with_log(
                    cfg,
                    region,
                    rng,
                    eval,
                    fpos,
                    cur_r,
                    fh - 4,
                    att.double_trunk,
                    fh,
                    flip_rhombus,
                    foliage,
                );
                poplar_place_leaves_row(
                    cfg,
                    region,
                    rng,
                    eval,
                    fpos,
                    cur_r - 1,
                    0,
                    att.double_trunk,
                    fh,
                    flip_rhombus,
                    side_hole_chance,
                    foliage,
                );
                poplar_place_leaves_row(
                    cfg,
                    region,
                    rng,
                    eval,
                    fpos,
                    (cur_r - 2).clamp(1, 2),
                    -1,
                    att.double_trunk,
                    fh,
                    flip_rhombus,
                    side_hole_chance,
                    foliage,
                );
            }
        }
        let _ = tree_height;
    }
}

#[inline]
fn can_place_mangrove_root(
    region: &dyn WorldGenRegion,
    rp: MangroveRootPlacerSpec,
    pos: [i32; 3],
) -> bool {
    valid_tree_pos(region, pos)
        || block_set_contains(
            region.get_block(pos[0], pos[1], pos[2]),
            rp.can_grow_through,
        )
}

#[inline]
fn get_potentially_waterlogged_state(
    region: &dyn WorldGenRegion,
    pos: [i32; 3],
    state: VanillaBlockState,
) -> VanillaBlockState {
    if blocks::get_property(state, "waterlogged").is_some() {
        let wl = is_water_fluid(region.get_block(pos[0], pos[1], pos[2]));
        blocks::with_waterlogged(state, wl).unwrap_or(state)
    } else {
        state
    }
}

fn mangrove_potential_root_positions(
    pos: [i32; 3],
    prev_dir: Direction,
    rng: &mut WorldgenRandom,
    root_origin: [i32; 3],
    rp: MangroveRootPlacerSpec,
) -> Vec<[i32; 3]> {
    let below = [pos[0], pos[1] - 1, pos[2]];
    let ds = prev_dir.step();
    let next_to = [pos[0] + ds[0], pos[1], pos[2] + ds[2]];
    let width = (pos[0] - root_origin[0]).abs()
        + (pos[1] - root_origin[1]).abs()
        + (pos[2] - root_origin[2]).abs();
    let max_w = rp.max_root_width;
    let skew = rp.random_skew_chance;
    if width > max_w - 3 && width <= max_w {
        if rng.next_float() < skew {
            vec![below, [next_to[0], next_to[1] - 1, next_to[2]]]
        } else {
            vec![below]
        }
    } else if width > max_w || rng.next_float() < skew {
        vec![below]
    } else if rng.next_bool() {
        vec![next_to]
    } else {
        vec![below]
    }
}

#[allow(clippy::too_many_arguments)]
fn mangrove_simulate_roots(
    region: &dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    rp: MangroveRootPlacerSpec,
    root_pos: [i32; 3],
    dir: Direction,
    root_origin: [i32; 3],
    positions: &mut Vec<[i32; 3]>,
    layer: i32,
) -> bool {
    let max_len = rp.max_root_length;
    if layer == max_len || positions.len() > (max_len.max(0) as usize) {
        return false;
    }
    let potential = mangrove_potential_root_positions(root_pos, dir, rng, root_origin, rp);
    for pos in potential {
        if can_place_mangrove_root(region, rp, pos) {
            positions.push(pos);
            if !mangrove_simulate_roots(
                region,
                rng,
                rp,
                pos,
                dir,
                root_origin,
                positions,
                layer + 1,
            ) {
                return false;
            }
        }
    }
    true
}

fn place_mangrove_roots(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    trunk_origin: [i32; 3],
    rp: MangroveRootPlacerSpec,
    roots: &mut JavaBlockPosSet,
) -> bool {
    let mut root_positions: Vec<[i32; 3]> = Vec::new();
    let mut col = origin;
    while col[1] < trunk_origin[1] {
        if !can_place_mangrove_root(region, rp, col) {
            return false;
        }
        col[1] += 1;
    }
    root_positions.push([trunk_origin[0], trunk_origin[1] - 1, trunk_origin[2]]);

    for dir in Direction::HORIZONTAL {
        let s = dir.step();
        let pos = [
            trunk_origin[0] + s[0],
            trunk_origin[1],
            trunk_origin[2] + s[2],
        ];
        let mut positions_in_dir = Vec::new();
        if !mangrove_simulate_roots(
            region,
            rng,
            rp,
            pos,
            dir,
            trunk_origin,
            &mut positions_in_dir,
            0,
        ) {
            return false;
        }
        root_positions.extend(positions_in_dir);
        root_positions.push(pos);
    }

    for rp_pos in root_positions {
        let cur = region.get_block(rp_pos[0], rp_pos[1], rp_pos[2]);
        if block_set_contains(cur, rp.muddy_roots_in) {
            let muddy = eval_bsp(rp.muddy_roots_provider, region, rng, eval, rp_pos);
            let final_st = get_potentially_waterlogged_state(region, rp_pos, muddy);
            roots.insert(rp_pos);
            let _ = region.set_block(rp_pos[0], rp_pos[1], rp_pos[2], final_st);
        } else if can_place_mangrove_root(region, rp, rp_pos) {
            let root_st = eval_bsp(rp.root_provider, region, rng, eval, rp_pos);
            let final_st = get_potentially_waterlogged_state(region, rp_pos, root_st);
            roots.insert(rp_pos);
            let _ = region.set_block(rp_pos[0], rp_pos[1], rp_pos[2], final_st);
            if let Some(ab) = rp.above_root {
                let above = [rp_pos[0], rp_pos[1] + 1, rp_pos[2]];
                if rng.next_float() < ab.chance
                    && blocks::is_air(region.get_block(above[0], above[1], above[2]))
                {
                    let ast = eval_bsp(ab.provider, region, rng, eval, above);
                    let final_ast = get_potentially_waterlogged_state(region, above, ast);
                    roots.insert(above);
                    let _ = region.set_block(above[0], above[1], above[2], final_ast);
                }
            }
        }
    }
    true
}

fn get_lowest_trunk_or_root_of_tree(logs: &[[i32; 3]], roots: &[[i32; 3]]) -> Vec<[i32; 3]> {
    let mut out = Vec::new();
    if roots.is_empty() {
        out.extend_from_slice(logs);
    } else if !logs.is_empty() && roots[0][1] == logs[0][1] {
        out.extend_from_slice(logs);
        out.extend_from_slice(roots);
    } else {
        out.extend_from_slice(roots);
    }
    out
}

fn build_beehive_nbt(pos: [i32; 3], bee_ticks: &[i32]) -> Vec<u8> {
    let mut nbt = Vec::with_capacity(64 + bee_ticks.len() * 48);
    nbt.push(0x0a);
    nbt.push(8);
    push_nbt_str(&mut nbt, "id");
    push_nbt_str(&mut nbt, "minecraft:beehive");
    for (k, v) in [("x", pos[0]), ("y", pos[1]), ("z", pos[2])] {
        nbt.push(3);
        push_nbt_str(&mut nbt, k);
        nbt.extend_from_slice(&v.to_be_bytes());
    }
    nbt.push(9);
    push_nbt_str(&mut nbt, "bees");
    nbt.push(0x0a);
    nbt.extend_from_slice(&(bee_ticks.len() as i32).to_be_bytes());
    for &ticks in bee_ticks {
        nbt.push(0x0a);
        push_nbt_str(&mut nbt, "entity_data");
        nbt.push(8);
        push_nbt_str(&mut nbt, "id");
        push_nbt_str(&mut nbt, "minecraft:bee");
        nbt.push(0x00);

        nbt.push(3);
        push_nbt_str(&mut nbt, "ticks_in_hive");
        nbt.extend_from_slice(&ticks.to_be_bytes());

        nbt.push(3);
        push_nbt_str(&mut nbt, "min_ticks_in_hive");
        nbt.extend_from_slice(&600_i32.to_be_bytes());

        nbt.push(0x00);
    }
    nbt.push(0x00);
    nbt
}

#[allow(clippy::too_many_arguments)]
fn alter_ground_place_block_at(
    provider: usize,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    pos: [i32; 3],
    decorations: &mut Option<&mut JavaBlockPosSet>,
) {
    for dy in (-3..=2).rev() {
        let cursor = [pos[0], pos[1] + dy, pos[2]];
        if let Some(replace_with) = eval_bsp_optional(provider, region, rng, eval, cursor) {
            if let Some(dec) = decorations.as_deref_mut() {
                dec.insert(cursor);
            }
            let _ = region.set_block(cursor[0], cursor[1], cursor[2], replace_with);
            break;
        }
        if !blocks::is_air(region.get_block(cursor[0], cursor[1], cursor[2])) && dy < 0 {
            break;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn alter_ground_place_circle(
    provider: usize,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    pos: [i32; 3],
    decorations: &mut Option<&mut JavaBlockPosSet>,
) {
    for xx in -2_i32..=2_i32 {
        for zz in -2_i32..=2_i32 {
            if xx.abs() != 2 || zz.abs() != 2 {
                alter_ground_place_block_at(
                    provider,
                    region,
                    rng,
                    eval,
                    [pos[0] + xx, pos[1], pos[2] + zz],
                    decorations,
                );
            }
        }
    }
}

fn pale_moss_add_hanger(
    mut pos: [i32; 3],
    hanging_moss: VanillaBlockState,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    decorations: &mut Option<&mut JavaBlockPosSet>,
) {
    let body = blocks::with_property(hanging_moss, "tip", "false").unwrap_or(hanging_moss);
    let tip = blocks::with_property(hanging_moss, "tip", "true").unwrap_or(hanging_moss);
    while blocks::is_air(region.get_block(pos[0], pos[1] - 1, pos[2])) && rng.next_float() >= 0.5 {
        if let Some(dec) = decorations.as_deref_mut() {
            dec.insert(pos);
        }
        let _ = region.set_block(pos[0], pos[1], pos[2], body);
        pos[1] -= 1;
    }
    if let Some(dec) = decorations.as_deref_mut() {
        dec.insert(pos);
    }
    let _ = region.set_block(pos[0], pos[1], pos[2], tip);
}

#[inline]
fn is_replaceable_with_shelf_mushroom(region: &dyn WorldGenRegion, p: [i32; 3]) -> bool {
    let cur = region.get_block(p[0], p[1], p[2]);
    let replaceable =
        blocks::is_air(cur) || block_in_tag(cur, BlockTagId::Replaceable) || is_vine_block(cur);
    if !replaceable {
        return false;
    }
    let has_water = is_water_fluid(cur)
        || is_water_fluid(region.get_block(p[0] + 1, p[1], p[2]))
        || is_water_fluid(region.get_block(p[0] - 1, p[1], p[2]))
        || is_water_fluid(region.get_block(p[0], p[1], p[2] - 1))
        || is_water_fluid(region.get_block(p[0], p[1], p[2] + 1));
    !has_water
}

#[inline]
fn is_shelf_mushroom_block(state: VanillaBlockState) -> bool {
    state_block_name(state) == Some("shelf_mushroom")
}

fn shelf_mushroom_has_horizontally_adjacent(region: &dyn WorldGenRegion, p: [i32; 3]) -> bool {
    for d in Direction::HORIZONTAL {
        let s = d.step();
        if is_shelf_mushroom_block(region.get_block(p[0] + s[0], p[1], p[2] + s[2])) {
            return true;
        }
    }
    false
}

fn place_shelf_mushroom_block(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    pos: [i32; 3],
    facing: Direction,
    decorations: &mut Option<&mut JavaBlockPosSet>,
) {
    let Some(base) = def_state("shelf_mushroom") else {
        return;
    };
    let age_str = if rng.next_int_bound(2) == 0 { "0" } else { "1" };
    let st = blocks::with_property(base, "age", age_str).unwrap_or(base);
    let st = blocks::with_property(st, "facing", facing.as_str()).unwrap_or(st);
    if let Some(dec) = decorations.as_deref_mut() {
        dec.insert(pos);
    }
    let _ = region.set_block(pos[0], pos[1], pos[2], st);
}

#[allow(clippy::too_many_arguments)]
fn run_decorators(
    start: usize,
    len: usize,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    logs: &[[i32; 3]],
    leaves: &[[i32; 3]],
    roots: &[[i32; 3]],
) {
    run_decorators_with_set(start, len, region, rng, eval, logs, leaves, roots, None);
}

#[allow(clippy::too_many_arguments)]
fn run_decorators_with_set(
    start: usize,
    len: usize,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    logs: &[[i32; 3]],
    leaves: &[[i32; 3]],
    roots: &[[i32; 3]],
    mut decorations: Option<&mut JavaBlockPosSet>,
) {
    let set_dec = |reg: &mut dyn WorldGenRegion,
                   decs: &mut Option<&mut JavaBlockPosSet>,
                   p: [i32; 3],
                   st: VanillaBlockState| {
        if let Some(dec) = decs.as_deref_mut() {
            dec.insert(p);
        }
        let _ = reg.set_block(p[0], p[1], p[2], st);
    };

    for &dec_idx in &TREE_DEC_LISTS[start..start + len] {
        match TREE_DECORATORS[dec_idx] {
            TreeDecoratorSpec::AlterGround { provider } => {
                let positions = get_lowest_trunk_or_root_of_tree(logs, roots);
                if let Some(&first) = positions.first() {
                    let min_y = first[1];
                    for &lp in &positions {
                        if lp[1] == min_y {
                            alter_ground_place_circle(
                                provider,
                                region,
                                rng,
                                eval,
                                [lp[0] - 1, lp[1], lp[2] - 1],
                                &mut decorations,
                            );
                            alter_ground_place_circle(
                                provider,
                                region,
                                rng,
                                eval,
                                [lp[0] + 2, lp[1], lp[2] - 1],
                                &mut decorations,
                            );
                            alter_ground_place_circle(
                                provider,
                                region,
                                rng,
                                eval,
                                [lp[0] - 1, lp[1], lp[2] + 2],
                                &mut decorations,
                            );
                            alter_ground_place_circle(
                                provider,
                                region,
                                rng,
                                eval,
                                [lp[0] + 2, lp[1], lp[2] + 2],
                                &mut decorations,
                            );
                            for _ in 0..5 {
                                let placement = rng.next_int_bound(64);
                                let xx = placement % 8;
                                let zz = placement / 8;
                                if xx == 0 || xx == 7 || zz == 0 || zz == 7 {
                                    alter_ground_place_circle(
                                        provider,
                                        region,
                                        rng,
                                        eval,
                                        [lp[0] - 3 + xx, lp[1], lp[2] - 3 + zz],
                                        &mut decorations,
                                    );
                                }
                            }
                        }
                    }
                }
            }
            TreeDecoratorSpec::AttachedToLeaves {
                probability,
                exclusion_radius_xz,
                exclusion_radius_y,
                block_provider,
                required_empty_blocks,
                dir_mask,
            } => {
                let dirs: Vec<Direction> = Direction::ALL
                    .iter()
                    .enumerate()
                    .filter(|(bit, _)| (dir_mask & (1 << bit)) != 0)
                    .map(|(_, &d)| d)
                    .collect();
                if dirs.is_empty() {
                    continue;
                }
                let mut shuffled_leaves = leaves.to_vec();
                shuffle_slice(&mut shuffled_leaves, rng);
                let mut blacklist = JavaBlockPosSet::new();
                for lp in shuffled_leaves {
                    let dir = dirs[rng.next_int_bound(dirs.len() as i32) as usize];
                    let s = dir.step();
                    let placement_pos = [lp[0] + s[0], lp[1] + s[1], lp[2] + s[2]];
                    if !blacklist.contains(&placement_pos)
                        && rng.next_float() < probability
                        && (1..=required_empty_blocks).all(|k| {
                            blocks::is_air(region.get_block(
                                lp[0] + s[0] * k,
                                lp[1] + s[1] * k,
                                lp[2] + s[2] * k,
                            ))
                        })
                    {
                        for bx in (placement_pos[0] - exclusion_radius_xz)
                            ..=(placement_pos[0] + exclusion_radius_xz)
                        {
                            for by in (placement_pos[1] - exclusion_radius_y)
                                ..=(placement_pos[1] + exclusion_radius_y)
                            {
                                for bz in (placement_pos[2] - exclusion_radius_xz)
                                    ..=(placement_pos[2] + exclusion_radius_xz)
                                {
                                    blacklist.insert([bx, by, bz]);
                                }
                            }
                        }
                        let st = eval_bsp(block_provider, region, rng, eval, placement_pos);
                        set_dec(region, &mut decorations, placement_pos, st);
                    }
                }
            }
            TreeDecoratorSpec::AttachedToLogs {
                probability,
                block_provider,
                dir_mask,
            } => {
                let dirs: Vec<Direction> = Direction::ALL
                    .iter()
                    .enumerate()
                    .filter(|(bit, _)| (dir_mask & (1 << bit)) != 0)
                    .map(|(_, &d)| d)
                    .collect();
                if dirs.is_empty() {
                    continue;
                }
                let mut shuffled_logs = logs.to_vec();
                shuffle_slice(&mut shuffled_logs, rng);
                for lp in shuffled_logs {
                    let dir = dirs[rng.next_int_bound(dirs.len() as i32) as usize];
                    let s = dir.step();
                    let placement_pos = [lp[0] + s[0], lp[1] + s[1], lp[2] + s[2]];
                    if rng.next_float() <= probability
                        && blocks::is_air(region.get_block(
                            placement_pos[0],
                            placement_pos[1],
                            placement_pos[2],
                        ))
                    {
                        let st = eval_bsp(block_provider, region, rng, eval, placement_pos);
                        set_dec(region, &mut decorations, placement_pos, st);
                    }
                }
            }
            TreeDecoratorSpec::Beehive(prob) => {
                let (Some(&first_log), Some(&last_log)) = (logs.first(), logs.last()) else {
                    continue;
                };
                if rng.next_float() >= prob {
                    continue;
                }
                let Some(bee_nest) = def_state("bee_nest") else {
                    continue;
                };
                let hive_y = if let Some(&first_leaf) = leaves.first() {
                    (first_leaf[1] - 1).max(first_log[1] + 1)
                } else {
                    (first_log[1] + 1 + rng.next_int_bound(3)).min(last_log[1])
                };
                const SPAWN_DIRS: [Direction; 3] =
                    [Direction::East, Direction::South, Direction::West];
                let mut hive_placements: Vec<[i32; 3]> = Vec::new();
                for &lp in logs {
                    if lp[1] == hive_y {
                        for d in SPAWN_DIRS {
                            let s = d.step();
                            hive_placements.push([lp[0] + s[0], lp[1], lp[2] + s[2]]);
                        }
                    }
                }
                if hive_placements.is_empty() {
                    continue;
                }
                shuffle_slice(&mut hive_placements, rng);
                let found = hive_placements.into_iter().find(|&p| {
                    blocks::is_air(region.get_block(p[0], p[1], p[2]))
                        && blocks::is_air(region.get_block(p[0], p[1], p[2] + 1))
                });
                if let Some(hive_pos) = found {
                    let st = blocks::with_property(bee_nest, "facing", "south").unwrap_or(bee_nest);
                    set_dec(region, &mut decorations, hive_pos, st);
                    let num_bees = 2 + rng.next_int_bound(2);
                    let mut bee_ticks = Vec::with_capacity(num_bees as usize);
                    for _ in 0..num_bees {
                        bee_ticks.push(rng.next_int_bound(599));
                    }
                    if let Some(be_type) = blocks::block_entity_type_from_name("beehive") {
                        region.set_block_entity(BlockEntityRecord {
                            pos: BlockPos {
                                x: hive_pos[0],
                                y: hive_pos[1],
                                z: hive_pos[2],
                            },
                            be_type,
                            nbt_payload: build_beehive_nbt(hive_pos, &bee_ticks),
                        });
                    }
                }
            }
            TreeDecoratorSpec::Cocoa(prob) => {
                if rng.next_float() >= prob {
                    continue;
                }
                let Some(&first_log) = logs.first() else {
                    continue;
                };
                let Some(cocoa) = def_state("cocoa") else {
                    continue;
                };
                let tree_y = first_log[1];
                for &lp in logs {
                    if lp[1] - tree_y <= 2 {
                        for d in Direction::HORIZONTAL {
                            if rng.next_float() <= 0.25 {
                                let opp = d.opposite().step();
                                let cp = [lp[0] + opp[0], lp[1], lp[2] + opp[2]];
                                if blocks::is_air(region.get_block(cp[0], cp[1], cp[2])) {
                                    let age = match rng.next_int_bound(3) {
                                        0 => "0",
                                        1 => "1",
                                        _ => "2",
                                    };
                                    let st =
                                        blocks::with_property(cocoa, "age", age).unwrap_or(cocoa);
                                    let st = blocks::with_property(st, "facing", d.as_str())
                                        .unwrap_or(st);
                                    set_dec(region, &mut decorations, cp, st);
                                }
                            }
                        }
                    }
                }
            }
            TreeDecoratorSpec::CreakingHeart(prob) => {
                if logs.is_empty() || rng.next_float() >= prob {
                    continue;
                }
                let Some(heart) = def_state("creaking_heart") else {
                    continue;
                };
                let mut heart_placements = logs.to_vec();
                shuffle_slice(&mut heart_placements, rng);
                let target = heart_placements.into_iter().find(|&p| {
                    Direction::ALL.iter().all(|&d| {
                        let s = d.step();
                        block_in_tag(
                            region.get_block(p[0] + s[0], p[1] + s[1], p[2] + s[2]),
                            BlockTagId::Logs,
                        )
                    })
                });
                if let Some(tp) = target {
                    let st = blocks::with_property(heart, "creaking_heart_state", "dormant")
                        .unwrap_or(heart);
                    let st = blocks::with_property(st, "natural", "true").unwrap_or(st);
                    set_dec(region, &mut decorations, tp, st);
                }
            }
            TreeDecoratorSpec::LeaveVine(prob) => {
                let Some(vine) = def_state("vine") else {
                    continue;
                };
                let add_hanging_vine = |reg: &mut dyn WorldGenRegion,
                                        decs: &mut Option<&mut JavaBlockPosSet>,
                                        mut p: [i32; 3],
                                        prop: &str| {
                    let st = blocks::with_property(vine, prop, "true").unwrap_or(vine);
                    set_dec(reg, decs, p, st);
                    let mut max_dir = 4;
                    p[1] -= 1;
                    while blocks::is_air(reg.get_block(p[0], p[1], p[2])) && max_dir > 0 {
                        set_dec(reg, decs, p, st);
                        p[1] -= 1;
                        max_dir -= 1;
                    }
                };
                for &lp in leaves {
                    if rng.next_float() < prob {
                        let w = [lp[0] - 1, lp[1], lp[2]];
                        if blocks::is_air(region.get_block(w[0], w[1], w[2])) {
                            add_hanging_vine(region, &mut decorations, w, "east");
                        }
                    }
                    if rng.next_float() < prob {
                        let e = [lp[0] + 1, lp[1], lp[2]];
                        if blocks::is_air(region.get_block(e[0], e[1], e[2])) {
                            add_hanging_vine(region, &mut decorations, e, "west");
                        }
                    }
                    if rng.next_float() < prob {
                        let n = [lp[0], lp[1], lp[2] - 1];
                        if blocks::is_air(region.get_block(n[0], n[1], n[2])) {
                            add_hanging_vine(region, &mut decorations, n, "south");
                        }
                    }
                    if rng.next_float() < prob {
                        let s = [lp[0], lp[1], lp[2] + 1];
                        if blocks::is_air(region.get_block(s[0], s[1], s[2])) {
                            add_hanging_vine(region, &mut decorations, s, "north");
                        }
                    }
                }
            }
            TreeDecoratorSpec::PaleMoss {
                leaves_prob,
                trunk_prob,
                ground_prob,
            } => {
                if logs.is_empty() {
                    continue;
                }
                let mut shuffled_logs = logs.to_vec();
                shuffle_slice(&mut shuffled_logs, rng);
                let Some(&origin) = shuffled_logs.iter().min_by_key(|p| p[1]) else {
                    continue;
                };
                if rng.next_float() < ground_prob {
                    let _ = place_configured_feature(
                        ConfiguredFeatureId::PaleMossPatch,
                        region,
                        rng,
                        eval,
                        [origin[0], origin[1] + 1, origin[2]],
                    );
                }
                if let Some(hanging_moss) = def_state("pale_hanging_moss") {
                    for &lp in logs {
                        if rng.next_float() < trunk_prob {
                            let down = [lp[0], lp[1] - 1, lp[2]];
                            if blocks::is_air(region.get_block(down[0], down[1], down[2])) {
                                pale_moss_add_hanger(
                                    down,
                                    hanging_moss,
                                    region,
                                    rng,
                                    &mut decorations,
                                );
                            }
                        }
                    }
                    for &lp in leaves {
                        if rng.next_float() < leaves_prob {
                            let down = [lp[0], lp[1] - 1, lp[2]];
                            if blocks::is_air(region.get_block(down[0], down[1], down[2])) {
                                pale_moss_add_hanger(
                                    down,
                                    hanging_moss,
                                    region,
                                    rng,
                                    &mut decorations,
                                );
                            }
                        }
                    }
                }
            }
            TreeDecoratorSpec::PlaceOnGround {
                tries,
                radius,
                height,
                provider,
            } => {
                let positions = get_lowest_trunk_or_root_of_tree(logs, roots);
                let Some(&origin) = positions.first() else {
                    continue;
                };
                let min_y = origin[1];
                let mut min_x = origin[0];
                let mut max_x = origin[0];
                let mut min_z = origin[2];
                let mut max_z = origin[2];
                for &lp in &positions {
                    if lp[1] == min_y {
                        min_x = min_x.min(lp[0]);
                        max_x = max_x.max(lp[0]);
                        min_z = min_z.min(lp[2]);
                        max_z = max_z.max(lp[2]);
                    }
                }
                for _ in 0..tries {
                    let x = rng.next_int_between_inclusive(min_x - radius, max_x + radius);
                    let y = rng.next_int_between_inclusive(min_y - height, min_y + height);
                    let z = rng.next_int_between_inclusive(min_z - radius, max_z + radius);
                    let above = region.get_block(x, y + 1, z);
                    let cur = region.get_block(x, y, z);
                    if (blocks::is_air(above) || is_vine_block(above))
                        && is_solid_render(cur)
                        && region.get_height(HeightmapType::MotionBlockingNoLeaves, x, z) <= y + 1
                    {
                        let st = eval_bsp(provider, region, rng, eval, [x, y + 1, z]);
                        // Preserve `19ec73ea`: avoid floating flora if a provider places on non-supporting ground.
                        if eval_would_survive(st, region, x, y + 1, z) {
                            set_dec(region, &mut decorations, [x, y + 1, z], st);
                        }
                    }
                }
            }
            TreeDecoratorSpec::ShelfMushroom(prob) => {
                if rng.next_float() >= prob || logs.is_empty() {
                    continue;
                }
                let fallen = logs[0][1] == logs[logs.len() - 1][1];
                if fallen {
                    let first = logs[0];
                    let last = logs[logs.len() - 1];
                    let dirs = if first[0] != last[0] {
                        [Direction::North, Direction::South]
                    } else {
                        [Direction::East, Direction::West]
                    };
                    for &lp in logs {
                        for facing in dirs {
                            if rng.next_float() <= 0.25 {
                                let s = facing.step();
                                let mpos = [lp[0] + s[0], lp[1], lp[2] + s[2]];
                                if is_replaceable_with_shelf_mushroom(region, mpos)
                                    && !shelf_mushroom_has_horizontally_adjacent(region, mpos)
                                    && !shelf_mushroom_has_horizontally_adjacent(region, lp)
                                {
                                    place_shelf_mushroom_block(
                                        region,
                                        rng,
                                        mpos,
                                        facing,
                                        &mut decorations,
                                    );
                                }
                            }
                        }
                    }
                } else {
                    let first_dir = Direction::random_horizontal(rng);
                    let dirs = [first_dir, first_dir.clockwise()];
                    let base_y = logs[0][1];
                    for &lp in logs {
                        let dy = lp[1] - base_y;
                        if (1..=4).contains(&dy) {
                            for facing in dirs {
                                if rng.next_float() <= 0.25 {
                                    let s = facing.step();
                                    let mpos = [lp[0] + s[0], lp[1], lp[2] + s[2]];
                                    if is_replaceable_with_shelf_mushroom(region, mpos)
                                        && !is_shelf_mushroom_block(region.get_block(
                                            mpos[0],
                                            mpos[1] - 1,
                                            mpos[2],
                                        ))
                                    {
                                        place_shelf_mushroom_block(
                                            region,
                                            rng,
                                            mpos,
                                            facing,
                                            &mut decorations,
                                        );
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            TreeDecoratorSpec::TrunkVine => {
                let Some(vine) = def_state("vine") else {
                    continue;
                };
                for &lp in logs {
                    if rng.next_int_bound(3) > 0 {
                        let w = [lp[0] - 1, lp[1], lp[2]];
                        if blocks::is_air(region.get_block(w[0], w[1], w[2])) {
                            let st = blocks::with_property(vine, "east", "true").unwrap_or(vine);
                            set_dec(region, &mut decorations, w, st);
                        }
                    }
                    if rng.next_int_bound(3) > 0 {
                        let e = [lp[0] + 1, lp[1], lp[2]];
                        if blocks::is_air(region.get_block(e[0], e[1], e[2])) {
                            let st = blocks::with_property(vine, "west", "true").unwrap_or(vine);
                            set_dec(region, &mut decorations, e, st);
                        }
                    }
                    if rng.next_int_bound(3) > 0 {
                        let n = [lp[0], lp[1], lp[2] - 1];
                        if blocks::is_air(region.get_block(n[0], n[1], n[2])) {
                            let st = blocks::with_property(vine, "south", "true").unwrap_or(vine);
                            set_dec(region, &mut decorations, n, st);
                        }
                    }
                    if rng.next_int_bound(3) > 0 {
                        let s = [lp[0], lp[1], lp[2] + 1];
                        if blocks::is_air(region.get_block(s[0], s[1], s[2])) {
                            let st = blocks::with_property(vine, "north", "true").unwrap_or(vine);
                            set_dec(region, &mut decorations, s, st);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vanilla_biomes::{
        BIOME_CHERRY_GROVE, BIOME_CRIMSON_FOREST, BIOME_DARK_FOREST, BIOME_DEEP_DARK,
        BIOME_DRIPSTONE_CAVES, BIOME_JUNGLE, BIOME_MANGROVE_SWAMP, BIOME_OCEAN,
        BIOME_OLD_GROWTH_PINE_TAIGA, BIOME_PALE_GARDEN, BIOME_PLAINS, BIOME_SNOWY_PLAINS,
    };
    use crate::vanilla_features::{ChunkPos, FeatureError, StagedChunkRegion};
    use ironleaf_model::BiomeId;

    #[test]
    fn bounded_ore_pruning_matches_pairwise_containment() {
        let mut rng = WorldgenRandom::new_xoroshiro(887);
        for size in 1..=64 {
            for [dx, dz] in [[0.0, 1.0], [-0.8, 0.6], [1.0, 0.0], [0.01, -0.99995]] {
                let mut spheres: Vec<_> = (0..size)
                    .map(|i| {
                        let t = f64::from(i as f32 / size as f32);
                        let extent = t * size as f64 * 0.25;
                        let radius = 0.5 + rng.next_double() * size as f64 / 16.0;
                        (29_999_970.0 + dx * extent, 2.0 - t, -dz * extent, radius)
                    })
                    .collect();
                let mut expected = spheres.clone();
                for i in 0..size {
                    for j in i + 1..size {
                        let (x, y, z, r) = expected[i];
                        let (ox, oy, oz, or) = expected[j];
                        if r <= 0.0 || or <= 0.0 {
                            continue;
                        }
                        let d2 = (x - ox) * (x - ox) + (y - oy) * (y - oy) + (z - oz) * (z - oz);
                        if (r - or) * (r - or) > d2 {
                            expected[if r > or { j } else { i }].3 = -1.0;
                        }
                    }
                }
                prune_ore_spheres(&mut spheres);
                assert_eq!(spheres, expected);
            }
        }
    }

    #[test]
    fn ore_span_visits_match_scalar_order_at_every_size() {
        let mut random = WorldgenRandom::new_xoroshiro(6521);
        assert!(vein_profile(0).is_none() && vein_profile(65).is_none());
        for size in 1..=64 {
            let steps = vein_profile(size).unwrap_or_default();
            assert_eq!(steps.len(), size as usize);
            for i in 0..size {
                let step = i as f32 / size as f32;
                let weight = (std::f32::consts::PI * step).sin() + 1.0;
                assert_eq!(steps[i as usize], (f64::from(step), f64::from(weight)));
            }
            let spread = f64::from(size) / 8.0;
            let radius = f64::from(size) / 16.0 + 0.5;
            let h = radius.ceil() as i32;
            let w = spread.ceil() as i32 + h;
            for [x, y, z] in [[0, -65, -1], [-231, 5, 249], [29_999_982, 320, -29_999_985]] {
                let mut spheres = Vec::new();
                for i in 0..size {
                    let r = if i == 0 {
                        radius
                    } else if i % 7 == 0 {
                        -1.0
                    } else {
                        0.5 + (radius - 0.5) * random.next_double()
                    };
                    let t = |d| spread * (2.0 * d - 1.0);
                    spheres.push((
                        f64::from(x) + t(random.next_double()),
                        f64::from(y) - 2.0 * random.next_double(),
                        f64::from(z) + t(random.next_double()),
                        r,
                    ));
                }
                let start = [x - w, y - 2 - h, z - w];
                let shape = [2 * w, 2 * (2 + h)];
                let mut a = Vec::new();
                let mut b = Vec::new();
                visit_ore_cells(&spheres, start, shape, -64..320, false, |x, y, z| {
                    a.push([x, y, z])
                });
                visit_ore_cells_general(&spheres, start, shape, -64..320, |x, y, z| {
                    b.push([x, y, z]);
                });
                assert_eq!(a, b, "size {size}, origin {x},{y},{z}");
                a.clear();
                visit_ore_cells(&spheres, start, shape, -64..320, true, |x, y, z| {
                    a.push([x, y, z])
                });
                a.sort_unstable();
                b.sort_unstable();
                assert_eq!(a, b, "grouped size {size}, origin {x},{y},{z}");
            }
        }
    }

    #[test]
    fn ore_centers_keep_half_integer_boundaries() {
        for p in [-29_999_970, -1, 0, 29_999_970] {
            for r in [0.5_f64, 1.0, 1.5, 2.0, 3.5, 4.5] {
                for radius in [r.next_down(), r, r.next_up()] {
                    let center = f64::from(p) + 0.5 - r;
                    for s in [center.next_down(), center, center.next_up()] {
                        let spheres = [(s, 0.5, s, radius)];
                        let start = [p - 13, -7, p - 13];
                        let shape = [26, 14];
                        let mut a = Vec::new();
                        let mut b = Vec::new();
                        visit_ore_cells(&spheres, start, shape, -64..320, false, |x, y, z| {
                            a.push([x, y, z])
                        });
                        visit_ore_cells_general(&spheres, start, shape, -64..320, |x, y, z| {
                            b.push([x, y, z])
                        });
                        assert_eq!(a, b);
                        a.clear();
                        visit_ore_cells(&spheres, start, shape, -64..320, true, |x, y, z| {
                            a.push([x, y, z])
                        });
                        a.sort_unstable();
                        b.sort_unstable();
                        assert_eq!(a, b);
                    }
                }
            }
        }
    }

    #[test]
    fn ore_masks_match_every_target_and_height_boundary() {
        assert_eq!(ore_masks().len(), blocks::BLOCKS.len());
        for block in blocks::BLOCKS.iter() {
            let state = block.default_state;
            for y in [-65, -64, -1, 0, 8, 9, 319, 320] {
                let pos = [17, y, -19];
                for (start, target) in ORE_TARGETS.iter().enumerate() {
                    let expected =
                        eval_rule_test(target.target, state, pos).then_some(target.state);
                    assert_eq!(ore_target(ore_masks(), start, 1, state, pos), expected);
                    if let Some(next) = ORE_TARGETS.get(start + 1) {
                        let pair = expected.or_else(|| {
                            eval_rule_test(next.target, state, pos).then_some(next.state)
                        });
                        assert_eq!(ore_target(ore_masks(), start, 2, state, pos), pair);
                    }
                }
            }
        }
    }

    fn make_flat_region(
        seed: i64,
        biome: BiomeId,
        ground: VanillaBlockState,
        ground_top_y: i32,
    ) -> Result<StagedChunkRegion, FeatureError> {
        let air = def_state("air").ok_or(FeatureError::EmptyChunkStorage)?;
        let mut reg =
            StagedChunkRegion::new_filled(seed, ChunkPos { x: 0, z: 0 }, -64, 384, 63, air, biome)?;
        for x in -16..32 {
            for z in -16..32 {
                for y in -64..=ground_top_y {
                    let _ = reg.set_block(x, y, z, ground);
                }
            }
        }
        Ok(reg)
    }

    #[test]
    fn glowstone_spread_starts_at_origin_and_branches_without_loops() -> Result<(), FeatureError> {
        let mut region = make_flat_region(7, BIOME_PLAINS, VanillaBlockState::AIR, 0)?;
        let mut rng = WorldgenRandom::new_xoroshiro(89);
        let mut eval = FeatureEvalContext::new();
        assert!(place_configured_feature(
            ConfiguredFeatureId::GlowstoneExtra,
            &mut region,
            &mut rng,
            &mut eval,
            [0, 60, 0]
        ));
        let glow = def_state("glowstone").ok_or(FeatureError::EmptyChunkStorage)?;
        assert_eq!(region.get_block(0, 60, 0), glow);
        let (mut count, mut links) = (0, 0);
        for x in -7..=7 {
            for z in -7..=7 {
                for y in 49..=60 {
                    if region.get_block(x, y, z) == glow {
                        count += 1;
                        for (dx, dy, dz) in [(1, 0, 0), (0, 1, 0), (0, 0, 1)] {
                            links += i32::from(region.get_block(x + dx, y + dy, z + dz) == glow);
                        }
                    }
                }
            }
        }
        assert!(count > 1);
        assert_eq!(links, count - 1);
        Ok(())
    }

    #[test]
    fn spike_caps_follow_observed_legacy_shuffle() -> Result<(), FeatureError> {
        use crate::vanilla_biomes::BIOME_THE_END;
        for (seed, height) in [(12345, 91), (-2026, 76)] {
            let mut region = StagedChunkRegion::new_filled(
                seed,
                ChunkPos { x: 0, z: 2 },
                0,
                128,
                0,
                VanillaBlockState::AIR,
                BIOME_THE_END,
            )?;
            let mut rng = WorldgenRandom::new_xoroshiro(0);
            assert!(place_end_spike(&mut region, &mut rng, [0, 0, 32]));
            assert_eq!(
                state_block_name(region.get_block(12, height, 39)),
                Some("bedrock")
            );
            assert_eq!(
                state_block_name(region.get_block(12, height + 1, 39)),
                Some("fire")
            );
        }
        Ok(())
    }

    #[test]
    fn delta_needs_an_exposed_supported_surface() -> Result<(), FeatureError> {
        use crate::vanilla_biomes::BIOME_BASALT_DELTAS;
        use crate::vanilla_router::BLOCK_LAVA;
        let basalt = def_state("basalt").ok_or(FeatureError::EmptyChunkStorage)?;
        let bedrock = def_state("bedrock").ok_or(FeatureError::EmptyChunkStorage)?;
        let mut region = make_flat_region(0, BIOME_BASALT_DELTAS, basalt, 32)?;
        assert!(delta_clear_sides(&region, [0, 32, 0], BLOCK_LAVA));
        assert!(!delta_clear_sides(&region, [0, 31, 0], BLOCK_LAVA));
        region.set_block(0, 32, 0, bedrock);
        assert!(!delta_clear_sides(&region, [0, 32, 0], BLOCK_LAVA));
        region.set_block(1, 32, 0, VanillaBlockState::AIR);
        assert!(!delta_clear_sides(&region, [2, 32, 0], BLOCK_LAVA));
        Ok(())
    }

    #[test]
    fn non_tree_sculk_monster_room_multiface_and_roots_parity() -> Result<(), FeatureError> {
        let stone = def_state("stone").ok_or(FeatureError::EmptyChunkStorage)?;
        let air = def_state("air").ok_or(FeatureError::EmptyChunkStorage)?;
        let bedrock = def_state("bedrock").ok_or(FeatureError::EmptyChunkStorage)?;
        let sculk_catalyst = def_state("sculk_catalyst").ok_or(FeatureError::EmptyChunkStorage)?;
        let sculk = def_state("sculk").ok_or(FeatureError::EmptyChunkStorage)?;
        let dirt = def_state("dirt").ok_or(FeatureError::EmptyChunkStorage)?;

        // B8: SculkPatchFeature spreads without bogus hardcoded extra catalyst roll
        let mut reg_sculk = make_flat_region(101, BIOME_DEEP_DARK, stone, 60)?;
        let mut eval = FeatureEvalContext::new();
        let mut rng = WorldgenRandom::new_xoroshiro(101);
        let sculk_patch_idx = STATIC_FEATURES
            .iter()
            .position(|f| matches!(f, StaticFeature::SculkPatch { .. }))
            .ok_or(FeatureError::EmptyChunkStorage)?;
        assert!(place_static_feature(
            sculk_patch_idx,
            &mut reg_sculk,
            &mut rng,
            &mut eval,
            [8, 61, 8],
        ));
        let mut sculk_count = 0_usize;
        let mut catalyst_count = 0_usize;
        for x in 0..16 {
            for z in 0..16 {
                for y in 55..65 {
                    let st = reg_sculk.get_block(x, y, z);
                    if st == sculk {
                        sculk_count += 1;
                    } else if st == sculk_catalyst {
                        catalyst_count += 1;
                    }
                }
            }
        }
        assert!(sculk_count > 0, "SculkPatch must spread sculk blocks");
        assert_eq!(
            catalyst_count, 0,
            "SculkPatchFeature has no hardcoded extra catalyst placement"
        );

        // B9: MonsterRoomFeature preserves FEATURES_CANNOT_REPLACE (e.g. bedrock) and places chest + spawner
        let mut reg_mr = make_flat_region(202, BIOME_PLAINS, stone, 40)?;
        for x in 4..=6 {
            for y in 20..=21 {
                let _ = reg_mr.set_block(x, y, 8, air);
            }
        }
        let protected_pos = [7, 20, 8];
        let _ = reg_mr.set_block(
            protected_pos[0],
            protected_pos[1],
            protected_pos[2],
            bedrock,
        );
        let placed_mr = place_monster_room(&mut reg_mr, &mut rng, [8, 20, 8]);
        assert!(placed_mr);
        assert_eq!(
            reg_mr.get_block(protected_pos[0], protected_pos[1], protected_pos[2]),
            bedrock,
            "MonsterRoom must not overwrite #features_cannot_replace"
        );
        assert!(
            !reg_mr.spawners().is_empty(),
            "MonsterRoom must emit spawner metadata"
        );

        // B10: MultifaceGrowthFeature (GlowLichen) places attached to solid adjacent rock
        let mut reg_mf = make_flat_region(303, BIOME_DRIPSTONE_CAVES, stone, 50)?;
        for x in 4..12 {
            for z in 4..12 {
                for y in 30..36 {
                    let _ = reg_mf.set_block(x, y, z, air);
                }
            }
        }
        let placed_mf = place_configured_feature(
            ConfiguredFeatureId::GlowLichen,
            &mut reg_mf,
            &mut rng,
            &mut eval,
            [4, 32, 8],
        );
        assert!(placed_mf);
        let mut found_lichen = false;
        for x in 2..14 {
            for z in 2..14 {
                for y in 28..38 {
                    if state_block_name(reg_mf.get_block(x, y, z)) == Some("glow_lichen") {
                        found_lichen = true;
                    }
                }
            }
        }
        assert!(
            found_lichen,
            "GlowLichen should spread onto nearby stone wall"
        );

        // B11: RootedAzaleaTree places root column and azalea tree
        let mut reg_root = make_flat_region(404, BIOME_PLAINS, stone, 60)?;
        for x in 0..16 {
            for z in 0..16 {
                let _ = reg_root.set_block(x, 60, z, dirt);
                for y in 48..54 {
                    let _ = reg_root.set_block(x, y, z, air);
                }
            }
        }
        assert!(place_configured_feature(
            ConfiguredFeatureId::RootedAzaleaTree,
            &mut reg_root,
            &mut rng,
            &mut eval,
            [8, 53, 8],
        ));
        let mut found_rooted_dirt = false;
        for x in 5..=11 {
            for z in 5..=11 {
                for y in 52..=60 {
                    if state_block_name(reg_root.get_block(x, y, z)) == Some("rooted_dirt") {
                        found_rooted_dirt = true;
                    }
                }
            }
        }
        assert!(
            found_rooted_dirt,
            "RootSystem must place rooted_dirt column"
        );
        Ok(())
    }

    #[test]
    fn non_tree_dripstone_template_magma_patch_fungus_lake_fallen_parity()
    -> Result<(), FeatureError> {
        let stone = def_state("stone").ok_or(FeatureError::EmptyChunkStorage)?;
        let air = def_state("air").ok_or(FeatureError::EmptyChunkStorage)?;
        let water = def_state("water").ok_or(FeatureError::EmptyChunkStorage)?;
        let sand = def_state("sand").ok_or(FeatureError::EmptyChunkStorage)?;
        let sandstone = def_state("sandstone").ok_or(FeatureError::EmptyChunkStorage)?;
        let grass_block = def_state("grass_block").ok_or(FeatureError::EmptyChunkStorage)?;
        let bedrock = def_state("bedrock").ok_or(FeatureError::EmptyChunkStorage)?;
        let netherrack = def_state("netherrack").ok_or(FeatureError::EmptyChunkStorage)?;
        let crimson_nylium = def_state("crimson_nylium").ok_or(FeatureError::EmptyChunkStorage)?;
        let ice = def_state("ice").ok_or(FeatureError::EmptyChunkStorage)?;
        let deepslate = def_state("deepslate").ok_or(FeatureError::EmptyChunkStorage)?;

        let mut eval = FeatureEvalContext::new();
        let mut rng = WorldgenRandom::new_xoroshiro(505);

        // B12: DripstoneCluster handles ceiling-only caves without aborting
        let mut reg_ds = make_flat_region(505, BIOME_DRIPSTONE_CAVES, stone, 60)?;
        for x in 0..16 {
            for z in 0..16 {
                for y in 20..36 {
                    let _ = reg_ds.set_block(x, y, z, air);
                }
            }
        }
        assert!(place_configured_feature(
            ConfiguredFeatureId::DripstoneCluster,
            &mut reg_ds,
            &mut rng,
            &mut eval,
            [8, 30, 8],
        ));

        // B15: TemplateFeature (DesertWell -> uses template + offset/processors without consuming worldgen rng)
        let mut reg_dw = make_flat_region(606, BIOME_PLAINS, sand, 60)?;
        for x in 0..16 {
            for z in 0..16 {
                for y in 54..60 {
                    let _ = reg_dw.set_block(x, y, z, sandstone);
                }
                let _ = reg_dw.set_block(x, 60, z, sand);
            }
        }
        let mut rng_copy = rng;
        let mut reg_dw_b = reg_dw.clone();
        assert!(place_configured_feature(
            ConfiguredFeatureId::DesertWell,
            &mut reg_dw,
            &mut rng,
            &mut eval,
            [8, 61, 8],
        ));
        assert!(place_configured_feature(
            ConfiguredFeatureId::DesertWell,
            &mut reg_dw_b,
            &mut rng_copy,
            &mut eval,
            [8, 61, 8],
        ));
        assert_eq!(reg_dw.center_blocks(), reg_dw_b.center_blocks());
        assert!(
            !reg_dw.block_entities().is_empty(),
            "DesertWell template processors must emit suspicious_sand loot BE"
        );

        // B16: UnderwaterMagmaFeature scans column & replaces non-exposed underwater floor
        let mut reg_um = make_flat_region(707, BIOME_OCEAN, deepslate, 40)?;
        for x in 0..16 {
            for z in 0..16 {
                for y in 41..=62 {
                    let _ = reg_um.set_block(x, y, z, water);
                }
            }
        }
        let _ = place_underwater_magma(&mut reg_um, &mut rng, [8, 45, 8], 10, 2, 1.0);
        assert_eq!(
            state_block_name(reg_um.get_block(8, 39, 8)),
            Some("magma_block"),
            "Fully surrounded underwater block should convert to magma_block"
        );

        // B17: WaterloggedVegetationPatch sets waterlogged property deterministically
        let mut reg_vp = make_flat_region(808, BIOME_PLAINS, stone, 60)?;
        let wl_patch_idx = STATIC_FEATURES
            .iter()
            .position(|f| matches!(f, StaticFeature::WaterloggedVegetationPatch { .. }))
            .ok_or(FeatureError::EmptyChunkStorage)?;
        assert!(place_static_feature(
            wl_patch_idx,
            &mut reg_vp,
            &mut rng,
            &mut eval,
            [8, 61, 8],
        ));
        let mut found_water_patch = false;
        for x in 4..13 {
            for z in 4..13 {
                if reg_vp.get_block(x, 60, z) == water
                    || blocks::get_property(reg_vp.get_block(x, 60, z), "waterlogged")
                        == Some("true")
                {
                    found_water_patch = true;
                }
            }
        }
        assert!(
            found_water_patch,
            "WaterloggedVegetationPatch must place water/waterlogged blocks"
        );

        // B18: HugeFungus preserves y=127 bedrock protection
        let mut reg_hf = StagedChunkRegion::new_filled(
            909,
            ChunkPos { x: 0, z: 0 },
            0,
            128,
            31,
            air,
            BIOME_CRIMSON_FOREST,
        )?;
        for x in 0..16 {
            for z in 0..16 {
                for y in 118..122 {
                    let _ = reg_hf.set_block(x, y, z, netherrack);
                }
                let _ = reg_hf.set_block(x, 122, z, crimson_nylium);
                let _ = reg_hf.set_block(x, 127, z, bedrock);
            }
        }
        assert!(place_configured_feature(
            ConfiguredFeatureId::CrimsonFungusPlanted,
            &mut reg_hf,
            &mut rng,
            &mut eval,
            [8, 123, 8],
        ));
        assert_eq!(
            reg_hf.get_block(8, 127, 8),
            bedrock,
            "HugeFungus must preserve y=127 Nether roof bedrock"
        );

        // B19: LakeFeature freezes water in cold biome and schedules AIR tick
        let mut reg_lake = make_flat_region(1010, BIOME_SNOWY_PLAINS, stone, 65)?;
        for x in 0..16 {
            for z in 0..16 {
                let _ = reg_lake.set_block(x, 65, z, grass_block);
            }
        }
        let lake_idx = STATIC_FEATURES
            .iter()
            .position(|f| matches!(f, StaticFeature::Lake { .. }))
            .ok_or(FeatureError::EmptyChunkStorage)?;
        let _ = place_static_feature(lake_idx, &mut reg_lake, &mut rng, &mut eval, [8, 65, 8]);
        let mut frozen_or_scheduled = !reg_lake.scheduled_ticks().is_empty();
        for x in 2..14 {
            for z in 2..14 {
                if reg_lake.get_block(x, 64, z) == ice || reg_lake.get_block(x, 65, z) == ice {
                    frozen_or_scheduled = true;
                }
            }
        }
        assert!(
            frozen_or_scheduled || reg_lake.get_block(8, 63, 8) != stone,
            "Cold lake should carve/freeze or schedule air tick"
        );

        // B22: FallenOakTree places stump + log at fixed Y
        let mut reg_ft = make_flat_region(1111, BIOME_PLAINS, stone, 60)?;
        for x in 0..16 {
            for z in 0..16 {
                let _ = reg_ft.set_block(x, 60, z, grass_block);
            }
        }
        assert!(place_configured_feature(
            ConfiguredFeatureId::FallenOakTree,
            &mut reg_ft,
            &mut rng,
            &mut eval,
            [8, 61, 8],
        ));
        assert_eq!(
            state_block_name(reg_ft.get_block(8, 61, 8)),
            Some("oak_log"),
            "FallenTreeFeature must place stump at origin"
        );
        Ok(())
    }

    #[test]
    fn tree_pipeline_trunks_foliage_roots_and_decorators_parity() -> Result<(), FeatureError> {
        let dirt = def_state("dirt").ok_or(FeatureError::EmptyChunkStorage)?;
        let grass_block = def_state("grass_block").ok_or(FeatureError::EmptyChunkStorage)?;
        let mud = def_state("mud").ok_or(FeatureError::EmptyChunkStorage)?;
        let water = def_state("water").ok_or(FeatureError::EmptyChunkStorage)?;
        let stone = def_state("stone").ok_or(FeatureError::EmptyChunkStorage)?;

        let mut eval = FeatureEvalContext::new();
        let mut rng = WorldgenRandom::new_xoroshiro(2026);

        // 1. B23: CherryBees005 + update_leaves DISTANCE 1..6
        let mut reg_cherry = make_flat_region(1212, BIOME_CHERRY_GROVE, dirt, 60)?;
        for x in -16..32 {
            for z in -16..32 {
                let _ = reg_cherry.set_block(x, 60, z, grass_block);
            }
        }
        assert!(place_configured_feature(
            ConfiguredFeatureId::CherryBees005,
            &mut reg_cherry,
            &mut rng,
            &mut eval,
            [8, 61, 8],
        ));
        let mut found_leaf_dist = false;
        for x in 0..16 {
            for z in 0..16 {
                for y in 61..85 {
                    let st = reg_cherry.get_block(x, y, z);
                    if state_block_name(st) == Some("cherry_leaves")
                        && let Some(d) = blocks::get_property(st, "distance")
                        && (1..=6).contains(&d.parse::<i32>().unwrap_or(99))
                    {
                        found_leaf_dist = true;
                    }
                }
            }
        }
        assert!(
            found_leaf_dist,
            "update_leaves must populate DISTANCE 1..=6 on cherry leaves"
        );

        // 2. B24-B25: FancyOak, MegaPine, DarkOak, AzaleaTree, JungleTree all place cleanly
        let mut reg_trees = make_flat_region(1313, BIOME_OLD_GROWTH_PINE_TAIGA, dirt, 60)?;
        for x in -16..32 {
            for z in -16..32 {
                let _ = reg_trees.set_block(x, 60, z, grass_block);
            }
        }
        assert!(place_configured_feature(
            ConfiguredFeatureId::FancyOak,
            &mut reg_trees,
            &mut rng,
            &mut eval,
            [4, 61, 4],
        ));
        let mut reg_mp = make_flat_region(1414, BIOME_OLD_GROWTH_PINE_TAIGA, dirt, 60)?;
        assert!(place_configured_feature(
            ConfiguredFeatureId::MegaPine,
            &mut reg_mp,
            &mut rng,
            &mut eval,
            [8, 61, 8],
        ));
        let mut reg_do = make_flat_region(1515, BIOME_DARK_FOREST, dirt, 60)?;
        assert!(place_configured_feature(
            ConfiguredFeatureId::DarkOak,
            &mut reg_do,
            &mut rng,
            &mut eval,
            [8, 61, 8],
        ));
        let mut reg_az = make_flat_region(1616, BIOME_PLAINS, dirt, 60)?;
        assert!(place_configured_feature(
            ConfiguredFeatureId::AzaleaTree,
            &mut reg_az,
            &mut rng,
            &mut eval,
            [8, 61, 8],
        ));
        let mut reg_jg = make_flat_region(1617, BIOME_JUNGLE, dirt, 60)?;
        assert!(place_configured_feature(
            ConfiguredFeatureId::JungleTree,
            &mut reg_jg,
            &mut rng,
            &mut eval,
            [8, 61, 8],
        ));

        // 3. B26: Mangrove places recursive waterlogged roots in shallow water/mud
        let mut reg_mg = make_flat_region(1717, BIOME_MANGROVE_SWAMP, stone, 59)?;
        for x in -8..24 {
            for z in -8..24 {
                let _ = reg_mg.set_block(x, 60, z, mud);
                let _ = reg_mg.set_block(x, 61, z, water);
            }
        }
        assert!(place_configured_feature(
            ConfiguredFeatureId::Mangrove,
            &mut reg_mg,
            &mut rng,
            &mut eval,
            [8, 62, 8],
        ));
        let mut found_wl_root = false;
        let mut found_muddy_root = false;
        for x in 0..16 {
            for z in 0..16 {
                for y in 58..70 {
                    let st = reg_mg.get_block(x, y, z);
                    if state_block_name(st) == Some("mangrove_roots")
                        && blocks::get_property(st, "waterlogged") == Some("true")
                    {
                        found_wl_root = true;
                    } else if state_block_name(st) == Some("muddy_mangrove_roots") {
                        found_muddy_root = true;
                    }
                }
            }
        }
        assert!(
            found_wl_root || found_muddy_root,
            "MangroveRootPlacer must place waterlogged or muddy mangrove roots"
        );

        // 4. B27: PaleOakCreaking places dormant natural CreakingHeart only when 6-surrounded by logs
        let reg_po = make_flat_region(1818, BIOME_PALE_GARDEN, grass_block, 60)?;
        let mut found_heart = false;
        for s in 1..20_i64 {
            let mut r = reg_po.clone();
            let mut trng = WorldgenRandom::new_xoroshiro(1818 + s);
            if place_configured_feature(
                ConfiguredFeatureId::PaleOakCreaking,
                &mut r,
                &mut trng,
                &mut eval,
                [8, 61, 8],
            ) {
                for x in 4..12 {
                    for z in 4..12 {
                        for y in 61..75 {
                            let st = r.get_block(x, y, z);
                            if state_block_name(st) == Some("creaking_heart") {
                                assert_eq!(
                                    blocks::get_property(st, "creaking_heart_state"),
                                    Some("dormant"),
                                    "Worldgen CreakingHeart must start dormant"
                                );
                                assert_eq!(
                                    blocks::get_property(st, "natural"),
                                    Some("true"),
                                    "Worldgen CreakingHeart must have natural=true"
                                );
                                for d in Direction::ALL {
                                    let step = d.step();
                                    let nb = r.get_block(x + step[0], y + step[1], z + step[2]);
                                    assert!(
                                        block_in_tag(nb, BlockTagId::Logs),
                                        "CreakingHeart must be surrounded by #logs on all 6 faces"
                                    );
                                }
                                found_heart = true;
                            }
                        }
                    }
                }
                if found_heart {
                    break;
                }
            }
        }
        assert!(
            found_heart,
            "PaleOakCreaking should place a valid CreakingHeart"
        );

        // 5. B27: BeehiveDecorator sets SOUTH facing + bees NBT & ShelfMushroom places shelf_mushroom
        let shelf_idx = TREE_DECORATORS
            .iter()
            .position(|d| matches!(d, TreeDecoratorSpec::ShelfMushroom(_)))
            .ok_or(FeatureError::EmptyChunkStorage)?;
        let oak_log = def_state("oak_log").ok_or(FeatureError::EmptyChunkStorage)?;
        let oak_leaves = def_state("oak_leaves").ok_or(FeatureError::EmptyChunkStorage)?;
        let mut reg_dec = make_flat_region(1919, BIOME_PLAINS, grass_block, 60)?;
        let dec_logs = [[8, 61, 8], [8, 62, 8], [8, 63, 8], [8, 64, 8], [8, 65, 8]];
        for &lp in &dec_logs {
            let _ = reg_dec.set_block(lp[0], lp[1], lp[2], oak_log);
        }
        let dec_leaves = [[8, 66, 8]];
        let _ = reg_dec.set_block(8, 66, 8, oak_leaves);

        let mut ran_hive = false;
        for (idx, &d) in TREE_DEC_LISTS.iter().enumerate() {
            if matches!(TREE_DECORATORS[d], TreeDecoratorSpec::Beehive(p) if p >= 0.05) {
                for seed_try in 0..80_i64 {
                    let mut r = reg_dec.clone();
                    let mut drng = WorldgenRandom::new_xoroshiro(seed_try + 1);
                    run_decorators(
                        idx,
                        1,
                        &mut r,
                        &mut drng,
                        &mut eval,
                        &dec_logs,
                        &dec_leaves,
                        &[],
                    );
                    if !r.block_entities().is_empty() {
                        let be = &r.block_entities()[0];
                        let st = r.get_block(be.pos.x, be.pos.y, be.pos.z);
                        assert_eq!(state_block_name(st), Some("bee_nest"));
                        assert_eq!(blocks::get_property(st, "facing"), Some("south"));
                        ran_hive = true;
                        break;
                    }
                }
                if ran_hive {
                    break;
                }
            }
        }
        assert!(
            ran_hive,
            "BeehiveDecorator must place SOUTH-facing bee_nest with beehive NBT"
        );

        let mut ran_shelf = false;
        for (idx, &d) in TREE_DEC_LISTS.iter().enumerate() {
            if d == shelf_idx {
                for seed_try in 0..80_i64 {
                    let mut r = reg_dec.clone();
                    let mut drng = WorldgenRandom::new_xoroshiro(seed_try + 100);
                    run_decorators(
                        idx,
                        1,
                        &mut r,
                        &mut drng,
                        &mut eval,
                        &dec_logs,
                        &dec_leaves,
                        &[],
                    );
                    for x in 6..11 {
                        for z in 6..11 {
                            for y in 62..=65 {
                                if state_block_name(r.get_block(x, y, z)) == Some("shelf_mushroom")
                                {
                                    ran_shelf = true;
                                }
                            }
                        }
                    }
                    if ran_shelf {
                        break;
                    }
                }
                if ran_shelf {
                    break;
                }
            }
        }
        assert!(
            ran_shelf,
            "ShelfMushroomDecorator must place shelf_mushroom on standing trunk"
        );

        // 6. B23: getMaxFreeTreeHeight clips height when blocked by stone
        let mut reg_clip = make_flat_region(2121, BIOME_PLAINS, grass_block, 60)?;
        for x in 6..11 {
            for z in 6..11 {
                let _ = reg_clip.set_block(x, 66, z, stone);
            }
        }
        let fancy_tree_idx = STATIC_FEATURES
            .iter()
            .find_map(|f| match f {
                StaticFeature::Tree(ti)
                    if matches!(
                        TREE_CONFIGS[*ti].trunk_placer,
                        TrunkPlacerSpec::Fancy { .. }
                    ) =>
                {
                    Some(*ti)
                }
                _ => None,
            })
            .ok_or(FeatureError::EmptyChunkStorage)?;
        let clipped =
            get_max_free_tree_height(&reg_clip, &TREE_CONFIGS[fancy_tree_idx], 10, [8, 61, 8]);
        assert_eq!(
            clipped, 3,
            "Obstacle at dy=5 must yield max_free_tree_height = y - 2 = 3"
        );
        Ok(())
    }
}
