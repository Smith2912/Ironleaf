//! Clean-room MC 26.3 (`70d65961` / `2b0e90a6`) implementations for all 58 `StaticFeature`
//! variants, 10 trunk placers, 12 foliage placers, mangrove root placer, 10 tree decorators,
//! and fallen trees against a bounded `WorldGenRegion`.

use ironleaf_model::{
    BlockEntityRecord, BlockEntityTypeId, BlockId, BlockPos, FluidId, VanillaBlockState, blocks,
};

use crate::vanilla_structures::{
    Mirror, ProcessedCell, Rotation, apply_processor_list, decode_template_rle,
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
use super::tags_and_bsps::{BlockTagId, FloatDist, block_in_tag, tag_block_ids};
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
fn set_if_replaceable_for_tree(
    region: &mut dyn WorldGenRegion,
    x: i32,
    y: i32,
    z: i32,
    st: VanillaBlockState,
) -> bool {
    let cur = region.get_block(x, y, z);
    if blocks::is_air(cur)
        || block_in_tag(cur, BlockTagId::ReplaceableByTrees)
        || block_in_tag(cur, BlockTagId::Leaves)
    {
        region.set_block(x, y, z, st)
    } else {
        false
    }
}

#[inline]
fn set_leaves(region: &mut dyn WorldGenRegion, x: i32, y: i32, z: i32, st: VanillaBlockState) {
    let cur = region.get_block(x, y, z);
    if blocks::is_air(cur) || block_in_tag(cur, BlockTagId::ReplaceableByTrees) {
        let mut final_st = st;
        if blocks::fluid_at(cur).is_some() {
            if let Some(wl) = blocks::with_waterlogged(st, true) {
                final_st = wl;
            }
        }
        let _ = region.set_block(x, y, z, final_st);
    }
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
        } => place_ore(
            region,
            rng,
            origin,
            size,
            discard_chance_on_air_exposure,
            targets_start,
            targets_len,
            false,
        ),
        StaticFeature::ScatteredOre {
            size,
            discard_chance_on_air_exposure,
            targets_start,
            targets_len,
        } => place_ore(
            region,
            rng,
            origin,
            size,
            discard_chance_on_air_exposure,
            targets_start,
            targets_len,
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
        StaticFeature::Template { start, len, .. } => {
            place_template(region, rng, origin, start, len)
        }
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
        if !region.in_bounds(origin[0], origin[1] + 1, origin[2])
            || !blocks::is_air(region.get_block(origin[0], origin[1] + 1, origin[2]))
        {
            return false;
        }
        let ok = region.set_block(origin[0], origin[1], origin[2], state);
        if ok {
            if let Some(upper) = blocks::with_property(state, "half", "upper") {
                let _ = region.set_block(origin[0], origin[1] + 1, origin[2], upper);
            }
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
    let mut probe = origin;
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
    let max_x = sx.max(rx);
    let max_z = sz.max(rz);
    for dx in -max_x..=max_x {
        for dz in -max_z..=max_z {
            let p = [origin[0] + dx, origin[1], origin[2] + dz];
            let is_rim = (has_rim && dx.abs() > sx) || (has_rim && dz.abs() > sz);
            if !delta_clear_sides(region, p, contents) {
                continue;
            }
            if is_rim {
                any = true;
                let _ = region.set_block(p[0], p[1], p[2], rim);
            } else {
                let _ = region.set_block(p[0], p[1], p[2], contents);
                any = true;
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
    if cur == contents {
        return false;
    }
    if blocks::is_air(region.get_block(p[0], p[1] - 1, p[2])) {
        return false;
    }
    for d in Direction::HORIZONTAL {
        let s = d.step();
        let adj = region.get_block(p[0] + s[0], p[1] + s[1], p[2] + s[2]);
        if blocks::is_air(adj) || blocks::has_fluid_flag(adj) && adj != contents {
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

    // Exact SpikeCacheLoader order from EndSpikeFeature.java
    let mut seed_rng = WorldgenRandom::new_xoroshiro(region.world_seed());
    let key = seed_rng.next_long() & 65535;
    let mut spike_rng = WorldgenRandom::new_xoroshiro(key);
    let mut indices = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
    for i in (1..10).rev() {
        let j = spike_rng.next_int_bound((i + 1) as i32) as usize;
        indices.swap(i, j);
    }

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
    for ly in 0..sy {
        for lz in 0..sz {
            for lx in 0..sx {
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

    let Some(mut base_cells) = decode_template_cells(base_tid, target_pos, rotation) else {
        return false;
    };
    if let Some(proc_rot) = processor_list_from_name("minecraft:fossil_rot") {
        apply_processor_list(
            proc_rot,
            region.world_seed(),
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

    if let Some(mut overlay_cells) = decode_template_cells(overlay_tid, target_pos, rotation) {
        let overlay_proc_name = if is_diamond {
            "minecraft:fossil_diamonds"
        } else {
            "minecraft:fossil_coal"
        };
        if let Some(proc_ov) = processor_list_from_name(overlay_proc_name) {
            apply_processor_list(
                proc_ov,
                region.world_seed(),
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
    let crack_size_adj = f64::from(num_points) / f64::from(p.outer_wall_dist.max(1) as i32);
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
        base_amplitude: 1.0,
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

    for x in min_x..=max_x {
        for y in min_y..=max_y {
            for z in min_z..=max_z {
                let pos = [x, y, z];
                let n_off = geode_noise.as_ref().map_or(0.0, |n| {
                    f64::from(n.sample(f64::from(x), f64::from(y), f64::from(z))) * p.noise_mult
                });
                let mut dist_shell = 0.0_f64;
                for &(pt, po) in &points {
                    let d2 = f64::from(
                        (x - pt[0]).pow(2) + (y - pt[1]).pow(2) + (z - pt[2]).pow(2) + po,
                    );
                    dist_shell += 1.0 / d2.sqrt() + n_off;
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
                        let d2 = f64::from(
                            (x - cp[0]).pow(2)
                                + (y - cp[1]).pow(2)
                                + (z - cp[2]).pow(2)
                                + p.crack_off,
                        );
                        dist_crack += 1.0 / d2.sqrt() + n_off;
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
    hat: VanillaBlockState,
    decor: VanillaBlockState,
) -> bool {
    let cur = region.get_block(pos[0], pos[1], pos[2]);
    if pos[1] >= 127
        && blocks::state_to_block(cur) == def_state("bedrock").and_then(blocks::state_to_block)
    {
        return false;
    }
    if blocks::state_to_block(cur) == def_state("bedrock").and_then(blocks::state_to_block)
        || block_in_tag(cur, BlockTagId::FeaturesCannotReplace)
    {
        return false;
    }
    blocks::is_air(cur)
        || block_in_tag(cur, BlockTagId::ReplaceableByTrees)
        || blocks::is_replaceable(cur)
        || cur == hat
        || cur == decor
        || eval_block_predicate(replaceable_pred, region, eval, pos)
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
    if !planted && region.get_block(origin[0], origin[1] - 1, origin[2]) != valid_base {
        return false;
    }
    let mut height = rng.next_int_between_inclusive(4, 13);
    if rng.next_int_bound(12) == 0 {
        height *= 2;
    }
    if !planted && origin[1] + height + 1 >= region.max_y() {
        return false;
    }
    let thick_stem = !planted && rng.next_float() < 0.06;
    let trunk_w = if thick_stem { 2 } else { 1 };
    for dx in 0..trunk_w {
        for dz in 0..trunk_w {
            for dy in 0..height {
                let p = [origin[0] + dx, origin[1] + dy, origin[2] + dz];
                if is_fungus_replaceable(region, eval, replaceable, p, hat, decor) {
                    let _ = region.set_block(p[0], p[1], p[2], stem);
                }
            }
        }
    }
    let is_crimson = blocks::state_to_block(hat)
        == def_state("nether_wart_block").and_then(blocks::state_to_block);
    let weeping_vine = if is_crimson {
        def_state("weeping_vines")
    } else {
        None
    };
    let hat_start = (height - 4).max(4);
    let hat_r: i32 = if thick_stem { 3 } else { 2 };
    for dy in hat_start..=height {
        let r = if dy < height - 1 {
            hat_r
        } else if dy == height - 1 {
            hat_r - 1
        } else {
            (hat_r - 2).max(1)
        };
        for dx in -r..=r {
            for dz in -r..=r {
                if dx.abs() == r && dz.abs() == r && dy != hat_start {
                    continue;
                }
                let p = [origin[0] + dx, origin[1] + dy, origin[2] + dz];
                if is_fungus_replaceable(region, eval, replaceable, p, hat, decor) {
                    let cur = region.get_block(p[0], p[1], p[2]);
                    if blocks::is_air(cur) || blocks::is_replaceable(cur) {
                        let st = if rng.next_float() < 0.12 { decor } else { hat };
                        let _ = region.set_block(p[0], p[1], p[2], st);
                        if dy == hat_start
                            && let Some(wv) = weeping_vine
                            && rng.next_float() < 0.08
                        {
                            let v_len = rng.next_int_between_inclusive(1, 3);
                            for vy in 1..=v_len {
                                if blocks::is_air(region.get_block(p[0], p[1] - vy, p[2])) {
                                    let _ = region.set_block(p[0], p[1] - vy, p[2], wv);
                                } else {
                                    break;
                                }
                            }
                        }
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
                        let st = if yy >= 4 { cave_air } else { fluid };
                        let _ = region.set_block(off[0], off[1], off[2], st);
                    }
                }
            }
        }
    }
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
                    if eval_block_predicate(can_replace_barrier, region, eval, off) {
                        let bst = eval_bsp(barrier_bsp, region, rng, eval, off);
                        let _ = region.set_block(off[0], off[1], off[2], bst);
                    }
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

    let xr = rng.next_int_bound(2) + 2;
    let zr = rng.next_int_bound(2) + 2;
    let min_x = -xr - 1;
    let max_x = xr + 1;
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
                if block_in_tag(cur, BlockTagId::FeaturesCannotReplace) {
                    continue;
                }
                if dx != min_x && dy != -1 && dz != min_z && dx != max_x && dz != max_z {
                    if cur != chest && cur != spawner {
                        let _ = region.set_block(wx, wy, wz, cave_air);
                    }
                } else if wy >= region.min_y()
                    && !blocks::is_solid(region.get_block(wx, wy - 1, wz))
                {
                    let _ = region.set_block(wx, wy, wz, cave_air);
                } else if blocks::is_solid(cur) && cur != chest {
                    let wall_st = if dy == -1 && rng.next_int_bound(4) != 0 {
                        mossy
                    } else {
                        cobble
                    };
                    let _ = region.set_block(wx, wy, wz, wall_st);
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
                    let _ = region.set_block(cx, cy, cz, chest);
                    let loot_seed = rng.next_long();
                    region.set_loot_chest(cx, cy, cz, LootTableId::SimpleDungeon, loot_seed);
                    break;
                }
            }
        }
    }

    let _ = region.set_block(origin[0], origin[1], origin[2], spawner);
    let mobs = [
        SpawnerEntity::Skeleton,
        SpawnerEntity::Zombie,
        SpawnerEntity::Zombie,
        SpawnerEntity::Spider,
    ];
    let mob = mobs[rng.next_int_bound(mobs.len() as i32) as usize];
    region.set_spawner(origin[0], origin[1], origin[2], mob);
    true
}

#[allow(clippy::too_many_arguments)]
fn place_multiface_growth(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
    block: VanillaBlockState,
    _search_range: i32,
    on_floor: bool,
    on_ceiling: bool,
    on_wall: bool,
    spread_chance: f32,
    can_place_on: BlockSetSpec,
) -> bool {
    if !is_empty_or_water(region.get_block(origin[0], origin[1], origin[2])) {
        return false;
    }
    let mut placed = false;
    let mut tries = 1_i32;
    let mut cur = origin;
    while tries > 0 {
        tries -= 1;
        let mut attached = block;
        let mut any_face = false;
        for d in Direction::ALL {
            let allow = match d {
                Direction::Down => on_floor,
                Direction::Up => on_ceiling,
                _ => on_wall,
            };
            if !allow {
                continue;
            }
            let s = d.step();
            let adj = region.get_block(cur[0] + s[0], cur[1] + s[1], cur[2] + s[2]);
            if block_set_contains(adj, can_place_on) {
                if let Some(st) = blocks::with_property(attached, d.as_str(), "true") {
                    attached = st;
                }
                any_face = true;
            }
        }
        if any_face && region.set_block(cur[0], cur[1], cur[2], attached) {
            placed = true;
            if rng.next_float() < spread_chance && tries == 0 {
                let d = Direction::random(rng);
                let s = d.step();
                let np = [cur[0] + s[0], cur[1] + s[1], cur[2] + s[2]];
                if is_empty_or_water(region.get_block(np[0], np[1], np[2])) {
                    cur = np;
                    tries = 1;
                }
            }
        }
    }
    placed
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

#[allow(clippy::too_many_arguments)]
fn place_ore(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
    size: i32,
    discard_air: f32,
    targets_start: usize,
    targets_len: usize,
    scattered: bool,
) -> bool {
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

    let mut spheres = Vec::with_capacity(size as usize);
    for i in 0..size {
        let step = (i as f32) / (size as f32);
        let sx = x0 + (x1 - x0) * f64::from(step);
        let sy = y0 + (y1 - y0) * f64::from(step);
        let sz = z0 + (z1 - z0) * f64::from(step);
        let rnd = rng.next_double() * f64::from(size) / 16.0;
        let r = (f64::from((std::f32::consts::PI * step).sin() + 1.0) * rnd + 1.0) / 2.0;
        spheres.push((sx, sy, sz, r));
    }

    for i1 in 0..(size as usize).saturating_sub(1) {
        if spheres[i1].3 > 0.0 {
            for i2 in (i1 + 1)..(size as usize) {
                if spheres[i2].3 > 0.0 {
                    let dx = spheres[i1].0 - spheres[i2].0;
                    let dy = spheres[i1].1 - spheres[i2].1;
                    let dz = spheres[i1].2 - spheres[i2].2;
                    let zz = spheres[i1].3 - spheres[i2].3;
                    if zz * zz > dx * dx + dy * dy + dz * dz {
                        if zz > 0.0 {
                            spheres[i2].3 = -1.0;
                        } else {
                            spheres[i1].3 = -1.0;
                        }
                    }
                }
            }
        }
    }

    let min_world_y = region.min_y();
    let max_world_y = min_world_y + (region.height() as i32);
    let bitset_len = (size_xz.max(1) * size_y.max(1) * size_xz.max(1)) as usize;
    let mut tested = vec![false; bitset_len];
    let mut placed = false;
    for (sx, sy, sz, r) in spheres {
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
                    if dx * dx + dy * dy + dz * dz < 1.0 && by >= min_world_y && by < max_world_y {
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
                        if !region.in_bounds(bx, by, bz) {
                            continue;
                        }
                        let cur = region.get_block(bx, by, bz);
                        for tg in targets {
                            if eval_rule_test(tg.target, cur, [bx, by, bz]) {
                                let skip = discard_air > 0.0
                                    && (discard_air >= 1.0 || rng.next_float() < discard_air)
                                    && is_air_adjacent(region, bx, by, bz);
                                if !skip && region.set_block(bx, by, bz, tg.state) {
                                    placed = true;
                                }
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
    placed
}

#[inline]
fn tri_offset(rng: &mut WorldgenRandom, spread: i32) -> i32 {
    if spread <= 0 {
        0
    } else {
        ((rng.next_float() - rng.next_float()) * (spread as f32)).round() as i32
    }
}

#[inline]
fn is_air_adjacent(region: &dyn WorldGenRegion, x: i32, y: i32, z: i32) -> bool {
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
    let mut placed = false;
    for _ in 0..attempts {
        let p = [
            origin[0] + eval_int_dist(xz_off_dist, rng),
            origin[1] + eval_int_dist(y_off_dist, rng),
            origin[2] + eval_int_dist(xz_off_dist, rng),
        ];
        if !eval_block_predicate(can_replace, region, eval, p) {
            continue;
        }
        let has_neighbor = Direction::ALL.iter().any(|d| {
            let s = d.step();
            blocks::state_to_block(region.get_block(p[0] + s[0], p[1] + s[1], p[2] + s[2]))
                .is_some_and(|b| accepted.contains(&b.0))
        });
        if has_neighbor {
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
    let dirt = def_state("dirt").unwrap_or(VanillaBlockState(0));
    let mut tree_pos = origin;
    let mut placed_tree = false;
    for _ in 0..root_col_max_h {
        tree_pos[1] += 1;
        if region.get_height(HeightmapType::WorldSurface, tree_pos[0], tree_pos[2]) < tree_pos[1] {
            return false;
        }
        if eval_block_predicate(allowed_tree_pos, region, eval, tree_pos) {
            let space_ok = (1..=req_v_space).all(|dy| {
                let st = region.get_block(tree_pos[0], tree_pos[1] + dy, tree_pos[2]);
                blocks::is_air(st) || (dy < allowed_v_water && blocks::has_fluid_flag(st))
            });
            let level_ok = level_test_dist == 0
                || Direction::HORIZONTAL.iter().all(|d| {
                    let s = d.step();
                    let cx = tree_pos[0] + s[0] * level_test_dist;
                    let cz = tree_pos[2] + s[2] * level_test_dist;
                    !blocks::is_air(region.get_block(cx, tree_pos[1] - max_level_dev, cz))
                        && blocks::is_air(region.get_block(cx, tree_pos[1] + max_level_dev, cz))
                });
            if space_ok && level_ok {
                let below = region.get_block(tree_pos[0], tree_pos[1] - 1, tree_pos[2]);
                if blocks::is_solid(below) && !blocks::has_fluid_flag(below) {
                    let _ = region.set_block(tree_pos[0], tree_pos[1] - 1, tree_pos[2], dirt);
                }
                placed_tree = place_placed_ref(tree_feature, region, rng, eval, tree_pos);
                break;
            }
        }
    }
    if !placed_tree {
        return false;
    }
    // Place root column down to origin
    for y in (origin[1] + 1)..tree_pos[1] {
        for _ in 0..root_attempts {
            let rx = origin[0] + rng.next_int_bound(root_radius) - rng.next_int_bound(root_radius);
            let rz = origin[2] + rng.next_int_bound(root_radius) - rng.next_int_bound(root_radius);
            if block_in_tag(region.get_block(rx, y, rz), root_replaceable) {
                let st = eval_bsp(root_provider, region, rng, eval, [rx, y, rz]);
                let _ = region.set_block(rx, y, rz, st);
            }
        }
    }
    for _ in 0..hang_attempts {
        let rx = origin[0] + rng.next_int_bound(hang_radius) - rng.next_int_bound(hang_radius);
        let ry = origin[1] - rng.next_int_bound(hang_v_span);
        let rz = origin[2] + rng.next_int_bound(hang_radius) - rng.next_int_bound(hang_radius);
        if blocks::is_air(region.get_block(rx, ry, rz))
            && blocks::is_solid(region.get_block(rx, ry + 1, rz))
        {
            let st = eval_bsp(hang_provider, region, rng, eval, [rx, ry, rz]);
            let _ = region.set_block(rx, ry, rz, st);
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
fn is_sculk_replaceable(state: VanillaBlockState) -> bool {
    block_in_tag(state, BlockTagId::BaseStoneOverworld)
        || block_in_tag(state, BlockTagId::DeepslateOreReplaceables)
        || block_in_tag(state, BlockTagId::StoneOreReplaceables)
        || block_in_tag(state, BlockTagId::Dirt)
        || block_in_tag(state, BlockTagId::Sand)
        || block_in_tag(state, BlockTagId::Terracotta)
        || block_in_tag(state, BlockTagId::BaseStoneNether)
}

#[inline]
fn is_sculk_empty_or_water(state: VanillaBlockState) -> bool {
    blocks::is_air(state)
        || (blocks::has_fluid_flag(state)
            && !blocks::is_solid(state)
            && blocks::fluid_at(state).is_some_and(|(f, _, _)| {
                matches!(
                    f,
                    ironleaf_model::FluidId::WATER | ironleaf_model::FluidId::FLOWING_WATER
                )
            }))
}

fn build_sculk_vein_at(
    region: &dyn WorldGenRegion,
    sculk_vein: VanillaBlockState,
    x: i32,
    y: i32,
    z: i32,
) -> Option<VanillaBlockState> {
    let cur = region.get_block(x, y, z);
    let existing_vein = blocks::state_to_block(cur) == blocks::state_to_block(sculk_vein);
    if !existing_vein && !is_sculk_empty_or_water(cur) {
        return None;
    }
    let mut st = if existing_vein { cur } else { sculk_vein };
    let mut has_face = false;
    for dir in Direction::ALL {
        let s = dir.step();
        let nb = region.get_block(x + s[0], y + s[1], z + s[2]);
        if blocks::is_solid(nb) && blocks::state_to_block(nb) != blocks::state_to_block(sculk_vein)
        {
            st = blocks::with_property(st, dir.as_str(), "true").unwrap_or(st);
            has_face = true;
        }
    }
    if !has_face {
        return None;
    }
    if blocks::fluid_at(cur).is_some() {
        st = blocks::with_waterlogged(st, true).unwrap_or(st);
    }
    Some(st)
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
    let Some(sculk) = def_state("sculk") else {
        return false;
    };
    let Some(sculk_vein) = def_state("sculk_vein") else {
        return false;
    };
    let Some(catalyst) = def_state("sculk_catalyst") else {
        return false;
    };
    let Some(raw_shrieker) = def_state("sculk_shrieker") else {
        return false;
    };
    let shrieker =
        blocks::with_property(raw_shrieker, "can_summon", "true").unwrap_or(raw_shrieker);
    let Some(sensor) = def_state("sculk_sensor") else {
        return false;
    };

    let mut seed_pos = origin;
    if !is_sculk_empty_or_water(region.get_block(seed_pos[0], seed_pos[1], seed_pos[2])) {
        let mut found = None;
        'scan: for dy in -1..=2 {
            for dx in -2..=2 {
                for dz in -2..=2 {
                    let p = [origin[0] + dx, origin[1] + dy, origin[2] + dz];
                    if is_sculk_empty_or_water(region.get_block(p[0], p[1], p[2]))
                        && Direction::ALL.iter().any(|d| {
                            let s = d.step();
                            blocks::is_solid(region.get_block(
                                p[0] + s[0],
                                p[1] + s[1],
                                p[2] + s[2],
                            ))
                        })
                    {
                        found = Some(p);
                        break 'scan;
                    }
                }
            }
        }
        if let Some(p) = found {
            seed_pos = p;
        }
    }

    #[derive(Clone, Copy)]
    struct ChargeCursor {
        pos: [i32; 3],
        charge: i32,
    }

    let mut cursors: Vec<ChargeCursor> = Vec::with_capacity(32);
    let initial_charges = charge_count.clamp(1, 32);
    for _ in 0..initial_charges {
        cursors.push(ChargeCursor {
            pos: seed_pos,
            charge: amount_per_charge.max(1),
        });
    }

    let mut placed = false;
    let total_rounds = (growth_rounds + spread_rounds).max(1);
    let attempts = spread_attempts.clamp(1, 64);

    for round in 0..total_rounds {
        let mut next_cursors: Vec<ChargeCursor> = Vec::with_capacity(cursors.len());
        for mut c in cursors {
            for _ in 0..attempts {
                if c.charge <= 0 {
                    break;
                }
                let dx = rng.next_int_between_inclusive(-1, 1);
                let dy = rng.next_int_between_inclusive(-1, 1);
                let dz = rng.next_int_between_inclusive(-1, 1);
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                let np = [c.pos[0] + dx, c.pos[1] + dy, c.pos[2] + dz];
                let cur = region.get_block(np[0], np[1], np[2]);

                if is_sculk_replaceable(cur) && is_air_adjacent(region, np[0], np[1], np[2]) {
                    if region.set_block(np[0], np[1], np[2], sculk) {
                        placed = true;
                        c.charge -= 1;
                        c.pos = np;
                        for dir in Direction::ALL {
                            let s = dir.step();
                            let vp = [np[0] + s[0], np[1] + s[1], np[2] + s[2]];
                            if let Some(vst) =
                                build_sculk_vein_at(region, sculk_vein, vp[0], vp[1], vp[2])
                            {
                                let _ = region.set_block(vp[0], vp[1], vp[2], vst);
                            }
                        }
                    }
                } else if round < spread_rounds
                    && is_sculk_empty_or_water(cur)
                    && let Some(vst) = build_sculk_vein_at(region, sculk_vein, np[0], np[1], np[2])
                {
                    if region.set_block(np[0], np[1], np[2], vst) {
                        placed = true;
                    }
                    c.pos = np;
                    c.charge = (c.charge - 1).max(0);
                }

                // Growth placement: natural shrieker (can_summon=true) or sculk_sensor on sculk floor
                if c.charge >= 10
                    && blocks::state_to_block(region.get_block(np[0], np[1] - 1, np[2]))
                        == blocks::state_to_block(sculk)
                    && is_sculk_empty_or_water(region.get_block(np[0], np[1], np[2]))
                    && rng.next_int_bound(11) == 0
                {
                    let is_water =
                        blocks::fluid_at(region.get_block(np[0], np[1], np[2])).is_some();
                    let is_shrieker = rng.next_int_bound(4) == 0;
                    let mut growth_st = if is_shrieker { shrieker } else { sensor };
                    if is_water {
                        growth_st = blocks::with_waterlogged(growth_st, true).unwrap_or(growth_st);
                    }
                    if region.set_block(np[0], np[1], np[2], growth_st) {
                        placed = true;
                        c.charge -= 10;
                        let (be_key, be_id) = if is_shrieker {
                            ("sculk_shrieker", "minecraft:sculk_shrieker")
                        } else {
                            ("sculk_sensor", "minecraft:sculk_sensor")
                        };
                        if let Some(be_type) = blocks::block_entity_type_from_name(be_key) {
                            region.set_block_entity(BlockEntityRecord {
                                pos: BlockPos {
                                    x: np[0],
                                    y: np[1],
                                    z: np[2],
                                },
                                be_type,
                                nbt_payload: build_named_pos_nbt(be_id, np),
                            });
                        }
                    }
                }
            }
            if c.charge > 0 && next_cursors.len() < 32 {
                next_cursors.push(c);
            }
        }
        cursors = next_cursors;
        if cursors.is_empty() {
            break;
        }
    }

    if growth_rounds > 0 && rng.next_float() < 0.75 {
        let cat_pos = if blocks::is_solid(region.get_block(origin[0], origin[1] - 1, origin[2])) {
            [origin[0], origin[1] - 1, origin[2]]
        } else {
            origin
        };
        if region.set_block(cat_pos[0], cat_pos[1], cat_pos[2], catalyst) {
            placed = true;
            if let Some(be_type) = blocks::block_entity_type_from_name("sculk_catalyst") {
                region.set_block_entity(BlockEntityRecord {
                    pos: BlockPos {
                        x: cat_pos[0],
                        y: cat_pos[1],
                        z: cat_pos[2],
                    },
                    be_type,
                    nbt_payload: build_named_pos_nbt("minecraft:sculk_catalyst", cat_pos),
                });
            }
        }
    }
    placed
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
    if placed {
        if let Some(cap) = cap_feature {
            let _ = place_placed_ref(cap, region, rng, eval, p);
        }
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

fn can_place_dripstone_pool(region: &dyn WorldGenRegion, x: i32, y: i32, z: i32) -> bool {
    let cur = region.get_block(x, y, z);
    if !blocks::is_solid(cur) {
        return false;
    }
    Direction::HORIZONTAL.iter().all(|dir| {
        let s = dir.step();
        let nb = region.get_block(x + s[0], y, z + s[2]);
        blocks::is_solid(nb) || blocks::fluid_at(nb).is_some()
    })
}

fn build_pointed_dripstone_column(
    region: &mut dyn WorldGenRegion,
    pointed_block: VanillaBlockState,
    start_pos: [i32; 3],
    dir: Direction,
    len: i32,
    merge_tip: bool,
) {
    if len <= 0 {
        return;
    }
    let dir_str = match dir {
        Direction::Up => "up",
        _ => "down",
    };
    let step_y = dir.step()[1];
    let base_st = blocks::with_property(pointed_block, "vertical_direction", dir_str)
        .unwrap_or(pointed_block);
    for i in 0..len {
        let y = start_pos[1] + step_y * i;
        let cur = region.get_block(start_pos[0], y, start_pos[2]);
        if !is_empty_or_water(cur) {
            break;
        }
        let thickness = if i == len - 1 {
            if merge_tip { "tip_merge" } else { "tip" }
        } else if i == len - 2 {
            "frustum"
        } else if i == 0 {
            "base"
        } else {
            "middle"
        };
        let mut st = blocks::with_property(base_st, "thickness", thickness).unwrap_or(base_st);
        if blocks::fluid_at(cur).is_some() {
            st = blocks::with_waterlogged(st, true).unwrap_or(st);
        }
        let _ = region.set_block(start_pos[0], y, start_pos[2], st);
    }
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
    if !is_empty_or_water(region.get_block(origin[0], origin[1], origin[2])) {
        return false;
    }
    let h = eval_int_dist(height_dist, rng);
    let wet = eval_float_dist(wetness, rng);
    let dens = eval_float_dist(density, rng);
    let rx = eval_int_dist(radius_dist, rng);
    let rz = eval_int_dist(radius_dist, rng);
    let water = def_state("water");
    let mut placed_any = false;

    for dx in -rx..=rx {
        for dz in -rz..=rz {
            let p = [origin[0] + dx, origin[1], origin[2] + dz];
            let Some((floor_y, ceil_y)) = scan_cave_column(region, p, search_range) else {
                continue;
            };
            let ceil_thick = eval_int_dist(layer_thickness_dist, rng);
            for t in 0..ceil_thick {
                if block_set_contains(region.get_block(p[0], ceil_y + t, p[2]), replaceable) {
                    let _ = region.set_block(p[0], ceil_y + t, p[2], base_block);
                    placed_any = true;
                }
            }
            let floor_thick = eval_int_dist(layer_thickness_dist, rng);
            for t in 0..floor_thick {
                if block_set_contains(region.get_block(p[0], floor_y - t, p[2]), replaceable) {
                    let _ = region.set_block(p[0], floor_y - t, p[2], base_block);
                    placed_any = true;
                }
            }

            let is_pool =
                rng.next_float() < wet && can_place_dripstone_pool(region, p[0], floor_y, p[2]);
            if is_pool && let Some(w) = water {
                let _ = region.set_block(p[0], floor_y, p[2], w);
                placed_any = true;
            }

            let edge_dist = (rx - dx.abs()).min(rz - dz.abs());
            let edge_chance = if max_edge_dist > 0 && edge_dist < max_edge_dist {
                let t = (edge_dist as f32) / (max_edge_dist as f32);
                max_dist_chance + (1.0 - max_dist_chance) * t
            } else {
                1.0
            };
            let center_dist = (((dx * dx + dz * dz) as f32).sqrt()).round() as i32;
            let center_boost = if max_center_dist > 0 && center_dist <= max_center_dist {
                1.0
            } else {
                0.75
            };

            if rng.next_float() < dens * edge_chance {
                let gap = (ceil_y - floor_y - 1).max(0);
                if gap <= 0 {
                    continue;
                }
                let dev = if height_dev > 0 {
                    rng.next_int_between_inclusive(-height_dev, height_dev)
                } else {
                    0
                };
                let target_h = (((h + dev) as f32) * center_boost).round() as i32;
                let max_h = target_h.clamp(1, gap);
                let ceiling_h =
                    (max_h / 2 + rng.next_int_bound(max_height_diff.max(1))).clamp(1, gap);
                let avail_floor = (gap - ceiling_h).max(0);
                let floor_h = if is_pool || avail_floor == 0 {
                    0
                } else {
                    (max_h / 2 + rng.next_int_bound(max_height_diff.max(1))).clamp(1, avail_floor)
                };
                let merge_tip = floor_h > 0 && (ceiling_h + floor_h == gap);

                build_pointed_dripstone_column(
                    region,
                    pointed_block,
                    [p[0], ceil_y - 1, p[2]],
                    Direction::Down,
                    ceiling_h,
                    merge_tip,
                );
                if floor_h > 0 {
                    build_pointed_dripstone_column(
                        region,
                        pointed_block,
                        [p[0], floor_y + 1, p[2]],
                        Direction::Up,
                        floor_h,
                        merge_tip,
                    );
                }
                placed_any = true;
            }
        }
    }
    placed_any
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
    let reach = eval_int_dist(cluster_reach_dist, rng);
    let cols = eval_int_dist(col_count_dist, rng);
    let mut placed = false;
    for _ in 0..cols {
        let x = origin[0] + rng.next_int_between_inclusive(-reach, reach);
        let z = origin[2] + rng.next_int_between_inclusive(-reach, reach);
        let mut y = origin[1];
        for _ in 0..16 {
            if !eval_block_predicate(continue_through, region, eval, [x, y, z]) {
                break;
            }
            y -= 1;
        }
        let ground = region.get_block(x, y, z);
        if block_set_contains(ground, cannot_place_on) || blocks::is_air(ground) {
            continue;
        }
        let col_r = eval_int_dist(col_reach_dist, rng).max(0);
        let h = eval_int_dist(height_dist, rng);
        for dx in -col_r..=col_r {
            for dz in -col_r..=col_r {
                let d = dx.abs() + dz.abs();
                let ch = (h - d).max(1);
                for dy in 1..=ch {
                    let p = [x + dx, y + dy, z + dz];
                    if eval_block_predicate(can_replace, region, eval, p) {
                        let st = eval_bsp(block, region, rng, eval, p);
                        if region.set_block(p[0], p[1], p[2], st) {
                            placed = true;
                        }
                    }
                }
            }
        }
    }
    placed
}

fn place_template(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    origin: [i32; 3],
    start: usize,
    len: usize,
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
    let half_x = i32::from(slice.entry.size[0]) / 2;
    let half_z = i32::from(slice.entry.size[2]) / 2;
    let center_off =
        transform_relative_pos([-half_x, 0, -half_z], Mirror::None, rotation, [0, 0, 0]);
    let place_pos = [
        origin[0] + center_off[0],
        origin[1] + center_off[1],
        origin[2] + center_off[2],
    ];
    let Some(cells) = decode_template_cells(tid, place_pos, rotation) else {
        return false;
    };
    let brushable_be =
        blocks::block_entity_type_from_name("brushable_block").unwrap_or(BlockEntityTypeId(0));
    let suspicious_sand_id = blocks::block_from_name("suspicious_sand");
    let is_desert_well_sand = name.contains("desert_well/suspicious_sand");
    let mut placed = false;
    for cell in cells {
        if !region.in_bounds(cell.pos[0], cell.pos[1], cell.pos[2]) {
            continue;
        }
        if region.set_block(cell.pos[0], cell.pos[1], cell.pos[2], cell.state) {
            placed = true;
            if is_desert_well_sand || blocks::state_to_block(cell.state) == suspicious_sand_id {
                let loot_seed = rng.next_long();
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
    let mut floor_y = None;
    for dy in 0..=search_range {
        let y = origin[1] - dy;
        if region.get_block(origin[0], y, origin[2]) == water
            && blocks::is_solid(region.get_block(origin[0], y - 1, origin[2]))
        {
            floor_y = Some(y - 1);
            break;
        }
    }
    let Some(fy) = floor_y else { return false };
    let mut placed = false;
    for dx in -rad..=rad {
        for dz in -rad..=rad {
            if rng.next_float() < prob {
                let p = [origin[0] + dx, fy, origin[2] + dz];
                if !blocks::is_air(region.get_block(p[0], p[1], p[2]))
                    && !Direction::HORIZONTAL.iter().any(|d| {
                        let s = d.step();
                        blocks::is_air(region.get_block(p[0] + s[0], p[1], p[2] + s[2]))
                    })
                    && region.set_block(p[0], p[1], p[2], magma)
                {
                    placed = true;
                }
            }
        }
    }
    placed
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
    let rx = eval_int_dist(xz_radius_dist, rng) + 1;
    let rz = eval_int_dist(xz_radius_dist, rng) + 1;
    let dir_step = match surface {
        SurfaceDir::Floor => -1_i32,
        SurfaceDir::Ceiling => 1_i32,
    };
    let mut surface_positions: Vec<[i32; 3]> = Vec::new();
    for dx in -rx..=rx {
        for dz in -rz..=rz {
            let x_edge = dx.abs() == rx;
            let z_edge = dz.abs() == rz;
            if x_edge && z_edge {
                continue;
            }
            if (x_edge || z_edge)
                && (extra_edge_chance == 0.0 || rng.next_float() > extra_edge_chance)
            {
                continue;
            }
            let x = origin[0] + dx;
            let z = origin[2] + dz;
            let mut y = origin[1];
            let mut found = false;
            for _ in 0..vertical_range {
                if !blocks::is_air(region.get_block(x, y, z))
                    && blocks::is_air(region.get_block(x, y - dir_step, z))
                {
                    found = true;
                    break;
                }
                y += dir_step;
            }
            if !found {
                continue;
            }
            let mut d = eval_int_dist(depth_dist, rng);
            if extra_bottom_chance > 0.0 && rng.next_float() < extra_bottom_chance {
                d += 1;
            }
            let mut placed_top = false;
            for k in 0..d {
                let py = y + dir_step * k;
                if block_in_tag(region.get_block(x, py, z), replaceable) {
                    let st = eval_bsp(ground_state, region, rng, eval, [x, py, z]);
                    let _ = region.set_block(x, py, z, st);
                    if k == 0 {
                        placed_top = true;
                    }
                } else {
                    break;
                }
            }
            if placed_top {
                surface_positions.push([x, y, z]);
            }
        }
    }
    let water = def_state("water");
    for &p in &surface_positions {
        let target = if waterlogged {
            if let Some(w) = water {
                let _ = region.set_block(p[0], p[1], p[2], w);
            }
            p
        } else {
            [p[0], p[1] - dir_step, p[2]]
        };
        if veg_chance > 0.0 && rng.next_float() < veg_chance {
            let _ = place_placed_ref(veg_feature, region, rng, eval, target);
        }
    }
    !surface_positions.is_empty()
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
    for d in Direction::HORIZONTAL {
        let s = d.step();
        let adj = region.get_block(origin[0] + s[0], origin[1], origin[2] + s[2]);
        if blocks::is_solid(adj) {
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

fn place_fallen_tree(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    idx: usize,
) -> bool {
    let cfg = FALLEN_TREE_CONFIGS[idx];
    let log_len = eval_int_dist(cfg.log_length, rng).max(2);
    let mut y = origin[1];
    while y > region.min_y() + 1 && blocks::is_air(region.get_block(origin[0], y - 1, origin[2])) {
        y -= 1;
    }
    let base = [origin[0], y, origin[2]];
    if !block_in_tag(
        region.get_block(base[0], base[1] - 1, base[2]),
        BlockTagId::Dirt,
    ) {
        return false;
    }
    let trunk_st = eval_bsp(cfg.trunk_provider, region, rng, eval, base);
    let _ = region.set_block(base[0], base[1], base[2], trunk_st);
    let dir = Direction::random_horizontal(rng);
    let step = dir.step();
    let axis = match dir {
        Direction::North | Direction::South => "z",
        _ => "x",
    };
    let start_pos = [base[0] + step[0] * 2, base[1], base[2] + step[2] * 2];
    let mut log_positions = Vec::with_capacity(log_len as usize);
    for i in 0..log_len {
        let lp = [
            start_pos[0] + step[0] * i,
            start_pos[1],
            start_pos[2] + step[2] * i,
        ];
        let mut ly = lp[1];
        while ly > region.min_y() + 1 && blocks::is_air(region.get_block(lp[0], ly - 1, lp[2])) {
            ly -= 1;
        }
        if (ly - lp[1]).abs() > 2 || !blocks::is_air(region.get_block(lp[0], ly, lp[2])) {
            break;
        }
        let st = eval_bsp(cfg.trunk_provider, region, rng, eval, [lp[0], ly, lp[2]]);
        let rot = blocks::with_property(st, "axis", axis).unwrap_or(st);
        let _ = region.set_block(lp[0], ly, lp[2], rot);
        log_positions.push([lp[0], ly, lp[2]]);
    }
    run_decorators(
        cfg.stump_dec_start,
        cfg.stump_dec_len,
        region,
        rng,
        eval,
        &[base],
        &[],
    );
    run_decorators(
        cfg.log_dec_start,
        cfg.log_dec_len,
        region,
        rng,
        eval,
        &log_positions,
        &[],
    );
    !log_positions.is_empty()
}

fn place_tree(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    tree_idx: usize,
) -> bool {
    let cfg = &TREE_CONFIGS[tree_idx];
    let trunk_h = trunk_base_height(cfg.trunk_placer, rng);
    let max_h = region.max_y();
    let min_y = region.min_y();
    if origin[1] <= min_y || origin[1] + trunk_h + 4 > max_h {
        return false;
    }

    // Check clearance using minimum_size
    for dy in 0..=trunk_h {
        let r = cfg.minimum_size.radius_at(trunk_h, dy);
        for dx in -r..=r {
            for dz in -r..=r {
                let cur = region.get_block(origin[0] + dx, origin[1] + dy, origin[2] + dz);
                if !blocks::is_air(cur)
                    && !block_in_tag(cur, BlockTagId::ReplaceableByTrees)
                    && !block_in_tag(cur, BlockTagId::Leaves)
                {
                    return false;
                }
            }
        }
    }

    // Root offset if mangrove
    let trunk_origin = if let Some(rp) = cfg.root_placer {
        [
            origin[0],
            origin[1] + eval_int_dist(rp.trunk_offset_y, rng),
            origin[2],
        ]
    } else {
        origin
    };

    // Place below trunk (dirt/podzol) unless ignored
    if cfg.root_placer.is_none() {
        let mut bx = origin[0];
        let mut bz = origin[2];
        let footprint = matches!(
            cfg.trunk_placer,
            TrunkPlacerSpec::Giant { .. }
                | TrunkPlacerSpec::MegaJungle { .. }
                | TrunkPlacerSpec::DarkOak { .. }
        );
        for dx in 0..=i32::from(footprint) {
            for dz in 0..=i32::from(footprint) {
                bx = origin[0] + dx;
                bz = origin[2] + dz;
                let bst = eval_bsp(
                    cfg.below_trunk_provider,
                    region,
                    rng,
                    eval,
                    [bx, origin[1] - 1, bz],
                );
                if !blocks::is_air(bst) {
                    let _ = region.set_block(bx, origin[1] - 1, bz, bst);
                }
            }
        }
        let _ = (bx, bz);
    }

    // Mangrove roots
    let mut root_positions: Vec<[i32; 3]> = Vec::new();
    if let Some(rp) = cfg.root_placer {
        place_mangrove_roots(
            region,
            rng,
            eval,
            origin,
            trunk_origin,
            rp,
            &mut root_positions,
        );
    }

    // Trunk placement -> collect log positions & foliage attachments
    let mut log_positions: Vec<[i32; 3]> = Vec::new();
    let attachments = place_trunk(
        cfg,
        region,
        rng,
        eval,
        trunk_origin,
        trunk_h,
        &mut log_positions,
    );

    // Foliage placement -> collect leaf positions
    let mut leaf_positions: Vec<[i32; 3]> = Vec::new();
    place_foliage(
        cfg,
        region,
        rng,
        eval,
        trunk_h,
        &attachments,
        &mut leaf_positions,
    );

    // Decorators
    run_decorators(
        cfg.dec_start,
        cfg.dec_len,
        region,
        rng,
        eval,
        &log_positions,
        &leaf_positions,
    );

    true
}

impl FeatureSizeSpec {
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

fn place_log(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    p: [i32; 3],
    axis: &str,
    logs: &mut Vec<[i32; 3]>,
) {
    let st = eval_bsp(cfg.trunk_provider, region, rng, eval, p);
    let rot = blocks::with_property(st, "axis", axis).unwrap_or(st);
    if set_if_replaceable_for_tree(region, p[0], p[1], p[2], rot) {
        logs.push(p);
    }
}

fn place_trunk(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    height: i32,
    logs: &mut Vec<[i32; 3]>,
) -> Vec<FoliageAttachment> {
    let mut out = Vec::new();
    match cfg.trunk_placer {
        TrunkPlacerSpec::Straight { .. } => {
            for y in 0..height {
                place_log(
                    cfg,
                    region,
                    rng,
                    eval,
                    [origin[0], origin[1] + y, origin[2]],
                    "y",
                    logs,
                );
            }
            out.push(FoliageAttachment {
                pos: [origin[0], origin[1] + height, origin[2]],
                radius_offset: 0,
                double_trunk: false,
            });
        }
        TrunkPlacerSpec::Forking { .. } => {
            let lean_dir = Direction::random_horizontal(rng);
            let lean_s = lean_dir.step();
            let lean_y = height - rng.next_int_bound(4) - 1;
            let mut lean_steps = 3 - rng.next_int_bound(3);
            let mut cx = origin[0];
            let mut cz = origin[2];
            let mut top_y = origin[1];
            for y_off in 0..height {
                let y = origin[1] + y_off;
                if y_off >= lean_y && lean_steps > 0 {
                    cx += lean_s[0];
                    cz += lean_s[2];
                    lean_steps -= 1;
                }
                place_log(cfg, region, rng, eval, [cx, y, cz], "y", logs);
                top_y = y;
            }
            out.push(FoliageAttachment {
                pos: [cx, top_y + 1, cz],
                radius_offset: 1,
                double_trunk: false,
            });
            let bdir = Direction::random_horizontal(rng);
            if bdir != lean_dir {
                let bs = bdir.step();
                let by = lean_y - rng.next_int_bound(2) - 1;
                let mut bx = origin[0];
                let mut bz = origin[2];
                let mut blen = 1 + rng.next_int_bound(3);
                let mut ey = None;
                for y_off in by..height {
                    if blen <= 0 {
                        break;
                    }
                    bx += bs[0];
                    bz += bs[2];
                    place_log(
                        cfg,
                        region,
                        rng,
                        eval,
                        [bx, origin[1] + y_off, bz],
                        "y",
                        logs,
                    );
                    ey = Some(origin[1] + y_off);
                    blen -= 1;
                }
                if let Some(y_val) = ey {
                    out.push(FoliageAttachment {
                        pos: [bx, y_val + 1, bz],
                        radius_offset: 0,
                        double_trunk: false,
                    });
                }
            }
        }
        TrunkPlacerSpec::Giant { .. } => {
            for y in 0..height {
                for dx in 0..=1 {
                    for dz in 0..=1 {
                        place_log(
                            cfg,
                            region,
                            rng,
                            eval,
                            [origin[0] + dx, origin[1] + y, origin[2] + dz],
                            "y",
                            logs,
                        );
                    }
                }
            }
            out.push(FoliageAttachment {
                pos: [origin[0], origin[1] + height, origin[2]],
                radius_offset: 0,
                double_trunk: true,
            });
        }
        TrunkPlacerSpec::MegaJungle { .. } => {
            for y in 0..height {
                for dx in 0..=1 {
                    for dz in 0..=1 {
                        place_log(
                            cfg,
                            region,
                            rng,
                            eval,
                            [origin[0] + dx, origin[1] + y, origin[2] + dz],
                            "y",
                            logs,
                        );
                    }
                }
            }
            out.push(FoliageAttachment {
                pos: [origin[0], origin[1] + height, origin[2]],
                radius_offset: 0,
                double_trunk: true,
            });
            let mut by = height - 2 - rng.next_int_bound(4);
            while by > height / 2 {
                let ang = rng.next_float() * std::f32::consts::TAU;
                let mut bx = 0_i32;
                let mut bz = 0_i32;
                for b in 0..5 {
                    bx = (1.5 + f64::from(ang.cos()) * f64::from(b)) as i32;
                    bz = (1.5 + f64::from(ang.sin()) * f64::from(b)) as i32;
                    place_log(
                        cfg,
                        region,
                        rng,
                        eval,
                        [origin[0] + bx, origin[1] + by - 3 + b / 2, origin[2] + bz],
                        "y",
                        logs,
                    );
                }
                out.push(FoliageAttachment {
                    pos: [origin[0] + bx, origin[1] + by, origin[2] + bz],
                    radius_offset: -2,
                    double_trunk: false,
                });
                by -= 2 + rng.next_int_bound(4);
            }
        }
        TrunkPlacerSpec::DarkOak { .. } => {
            let dir = Direction::random_horizontal(rng);
            let s = dir.step();
            let lean_start = height - rng.next_int_bound(4);
            let mut lean_steps = 2 - rng.next_int_bound(3);
            let mut cx = origin[0];
            let mut cz = origin[2];
            let eye_y = origin[1] + height - 1;
            for y_off in 0..height {
                if y_off >= lean_start && lean_steps > 0 {
                    cx += s[0];
                    cz += s[2];
                    lean_steps -= 1;
                }
                for dx in 0..=1 {
                    for dz in 0..=1 {
                        place_log(
                            cfg,
                            region,
                            rng,
                            eval,
                            [cx + dx, origin[1] + y_off, cz + dz],
                            "y",
                            logs,
                        );
                    }
                }
            }
            out.push(FoliageAttachment {
                pos: [cx, eye_y + 1, cz],
                radius_offset: 0,
                double_trunk: true,
            });
            for dx in -1..=2_i32 {
                for dz in -1..=2_i32 {
                    if !(0..=1).contains(&dx)
                        && !(0..=1).contains(&dz)
                        && rng.next_int_bound(3) == 0
                    {
                        let bh = rng.next_int_bound(3) + 2;
                        for b in 0..bh {
                            place_log(
                                cfg,
                                region,
                                rng,
                                eval,
                                [origin[0] + dx, eye_y - b - 1, origin[2] + dz],
                                "y",
                                logs,
                            );
                        }
                        out.push(FoliageAttachment {
                            pos: [cx + dx, eye_y + 1, cz + dz],
                            radius_offset: 0,
                            double_trunk: false,
                        });
                    }
                }
            }
        }
        TrunkPlacerSpec::Fancy { .. } => {
            for y in 0..height {
                place_log(
                    cfg,
                    region,
                    rng,
                    eval,
                    [origin[0], origin[1] + y, origin[2]],
                    "y",
                    logs,
                );
            }
            out.push(FoliageAttachment {
                pos: [origin[0], origin[1] + height, origin[2]],
                radius_offset: 0,
                double_trunk: false,
            });
            let n_branches = (height / 3).max(1);
            for _ in 0..n_branches {
                let by = origin[1] + height / 2 + rng.next_int_bound((height / 2).max(1));
                let bd = Direction::random_horizontal(rng);
                let bs = bd.step();
                let blen = rng.next_int_bound(3) + 2;
                let axis = if bs[0] != 0 { "x" } else { "z" };
                for b in 1..=blen {
                    place_log(
                        cfg,
                        region,
                        rng,
                        eval,
                        [origin[0] + bs[0] * b, by + b / 2, origin[2] + bs[2] * b],
                        axis,
                        logs,
                    );
                }
                out.push(FoliageAttachment {
                    pos: [
                        origin[0] + bs[0] * blen,
                        by + blen / 2 + 1,
                        origin[2] + bs[2] * blen,
                    ],
                    radius_offset: 0,
                    double_trunk: false,
                });
            }
        }
        TrunkPlacerSpec::Bending {
            min_height_for_leaves,
            bend_length,
            ..
        } => {
            let dir = Direction::random_horizontal(rng);
            let s = dir.step();
            let mut cx = origin[0];
            let mut cz = origin[2];
            for y_off in 0..(height - 1) {
                place_log(
                    cfg,
                    region,
                    rng,
                    eval,
                    [cx, origin[1] + y_off, cz],
                    "y",
                    logs,
                );
                if y_off >= min_height_for_leaves {
                    out.push(FoliageAttachment {
                        pos: [cx, origin[1] + y_off, cz],
                        radius_offset: 0,
                        double_trunk: false,
                    });
                }
                if y_off > 1 && rng.next_bool() {
                    cx += s[0];
                    cz += s[2];
                }
            }
            let bl = eval_int_dist(bend_length, rng).max(1);
            for _ in 0..bl {
                place_log(
                    cfg,
                    region,
                    rng,
                    eval,
                    [cx, origin[1] + height - 1, cz],
                    "y",
                    logs,
                );
                out.push(FoliageAttachment {
                    pos: [cx, origin[1] + height, cz],
                    radius_offset: 0,
                    double_trunk: false,
                });
                cx += s[0];
                cz += s[2];
            }
        }
        TrunkPlacerSpec::UpwardsBranching {
            extra_branch_steps,
            place_branch_prob,
            extra_branch_length,
            ..
        } => {
            let dir = Direction::random_horizontal(rng);
            let steps = eval_int_dist(extra_branch_steps, rng);
            let mut bdir = dir;
            for y_off in 0..height {
                place_log(
                    cfg,
                    region,
                    rng,
                    eval,
                    [origin[0], origin[1] + y_off, origin[2]],
                    "y",
                    logs,
                );
                if y_off >= height / 2 && rng.next_float() < place_branch_prob {
                    let s = bdir.step();
                    let blen = eval_int_dist(extra_branch_length, rng);
                    for i in 1..=blen {
                        let p = [
                            origin[0] + s[0] * i,
                            origin[1] + y_off + i.min(steps),
                            origin[2] + s[2] * i,
                        ];
                        place_log(cfg, region, rng, eval, p, "y", logs);
                        if i == blen {
                            out.push(FoliageAttachment {
                                pos: p,
                                radius_offset: 0,
                                double_trunk: false,
                            });
                        }
                    }
                    bdir = bdir.clockwise();
                }
            }
            out.push(FoliageAttachment {
                pos: [origin[0], origin[1] + height, origin[2]],
                radius_offset: 0,
                double_trunk: false,
            });
        }
        TrunkPlacerSpec::Cherry {
            branch_count,
            branch_horiz_len,
            branch_start_min,
            branch_start_max,
            branch_end_offset,
            ..
        } => {
            for y_off in 0..height {
                place_log(
                    cfg,
                    region,
                    rng,
                    eval,
                    [origin[0], origin[1] + y_off, origin[2]],
                    "y",
                    logs,
                );
            }
            let cnt = eval_int_dist(branch_count, rng);
            let mut dirs = Direction::HORIZONTAL;
            let base_i = rng.next_int_bound(4) as usize;
            for b in 0..cnt {
                let d = dirs[(base_i + (b as usize) * 2) % 4];
                let s = d.step();
                let start_y = (origin[1]
                    + height
                    + branch_start_min
                    + rng.next_int_bound((branch_start_max - branch_start_min + 1).max(1)))
                .max(origin[1] + 2);
                let h_len = eval_int_dist(branch_horiz_len, rng).max(2);
                let end_off = eval_int_dist(branch_end_offset, rng);
                let axis = if s[0] != 0 { "x" } else { "z" };
                for i in 1..=h_len {
                    let p = [origin[0] + s[0] * i, start_y, origin[2] + s[2] * i];
                    place_log(cfg, region, rng, eval, p, axis, logs);
                }
                let tip_x = origin[0] + s[0] * h_len;
                let tip_z = origin[2] + s[2] * h_len;
                for i in 1..=end_off {
                    place_log(
                        cfg,
                        region,
                        rng,
                        eval,
                        [tip_x, start_y + i, tip_z],
                        "y",
                        logs,
                    );
                }
                out.push(FoliageAttachment {
                    pos: [tip_x, start_y + end_off + 1, tip_z],
                    radius_offset: 0,
                    double_trunk: false,
                });
            }
            let _ = &mut dirs;
            if out.is_empty() {
                out.push(FoliageAttachment {
                    pos: [origin[0], origin[1] + height, origin[2]],
                    radius_offset: 0,
                    double_trunk: false,
                });
            }
        }
        TrunkPlacerSpec::Poplar {
            trunk_height_above_branches,
            branch_amount,
            ..
        } => {
            for y_off in 0..height {
                place_log(
                    cfg,
                    region,
                    rng,
                    eval,
                    [origin[0], origin[1] + y_off, origin[2]],
                    "y",
                    logs,
                );
            }
            let above_b = eval_int_dist(trunk_height_above_branches, rng);
            let b_amt = eval_int_dist(branch_amount, rng);
            let branch_base = (height - above_b - b_amt).max(2);
            for b in 0..b_amt {
                let y = origin[1] + branch_base + b;
                let d = Direction::HORIZONTAL[(b as usize + rng.next_int_bound(4) as usize) % 4];
                let s = d.step();
                let axis = if s[0] != 0 { "x" } else { "z" };
                place_log(
                    cfg,
                    region,
                    rng,
                    eval,
                    [origin[0] + s[0], y, origin[2] + s[2]],
                    axis,
                    logs,
                );
            }
            out.push(FoliageAttachment {
                pos: [origin[0], origin[1] + height, origin[2]],
                radius_offset: 0,
                double_trunk: false,
            });
        }
    }
    out
}

fn place_foliage(
    cfg: &TreeConfig,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    tree_height: i32,
    attachments: &[FoliageAttachment],
    leaves: &mut Vec<[i32; 3]>,
) {
    for &att in attachments {
        let mut emit_leaf = |r: &mut dyn WorldGenRegion,
                             rng: &mut WorldgenRandom,
                             ev: &mut FeatureEvalContext,
                             p: [i32; 3]| {
            let st = eval_bsp(cfg.foliage_provider, r, rng, ev, p);
            set_leaves(r, p[0], p[1], p[2], st);
            leaves.push(p);
        };
        #[allow(clippy::type_complexity)]
        let mut leaf_row =
            |r: &mut dyn WorldGenRegion,
             rng: &mut WorldgenRandom,
             ev: &mut FeatureEvalContext,
             y: i32,
             rad: i32,
             y_off: i32,
             dbl: bool,
             skip: &dyn Fn(&mut WorldgenRandom, i32, i32, i32, i32, bool) -> bool| {
                let extra = i32::from(dbl);
                for dx in -rad..=(rad + extra) {
                    for dz in -rad..=(rad + extra) {
                        if !skip(rng, dx, y_off, dz, rad, dbl) {
                            emit_leaf(r, rng, ev, [att.pos[0] + dx, y, att.pos[2] + dz]);
                        }
                    }
                }
            };

        match cfg.foliage_placer {
            FoliagePlacerSpec::Blob {
                radius,
                offset,
                height,
            }
            | FoliagePlacerSpec::Bush {
                radius,
                offset,
                height,
            }
            | FoliagePlacerSpec::Fancy {
                radius,
                offset,
                height,
            } => {
                let rad = eval_int_dist(radius, rng) + att.radius_offset;
                let off = eval_int_dist(offset, rng);
                for y_off in ((off - height)..=off).rev() {
                    let lr = (rad + att.radius_offset - 1 - y_off / 2).max(0);
                    leaf_row(
                        region,
                        rng,
                        eval,
                        att.pos[1] + y_off,
                        lr,
                        y_off,
                        att.double_trunk,
                        &|rn, dx, _, dz, r, _| {
                            dx.abs() == r && dz.abs() == r && (rn.next_int_bound(2) == 0 || r == 0)
                        },
                    );
                }
            }
            FoliagePlacerSpec::Spruce {
                radius,
                offset,
                trunk_height,
            } => {
                let rad = eval_int_dist(radius, rng) + att.radius_offset;
                let off = eval_int_dist(offset, rng);
                let fh = tree_height - eval_int_dist(trunk_height, rng);
                let mut cur_r = rng.next_int_bound(2);
                let mut max_r = 1_i32;
                let mut min_r = 0_i32;
                for y_off in (0..=fh).rev() {
                    leaf_row(
                        region,
                        rng,
                        eval,
                        att.pos[1] + off - (fh - y_off),
                        cur_r.min(rad),
                        y_off,
                        att.double_trunk,
                        &|_, dx, _, dz, r, _| dx.abs() == r && dz.abs() == r && r > 0,
                    );
                    if cur_r >= max_r {
                        cur_r = min_r;
                        min_r = 1;
                        max_r = (max_r + 1).min(rad);
                    } else {
                        cur_r += 1;
                    }
                }
            }
            FoliagePlacerSpec::Pine {
                radius,
                offset,
                height,
            } => {
                let rad = eval_int_dist(radius, rng) + att.radius_offset;
                let off = eval_int_dist(offset, rng);
                let fh = eval_int_dist(height, rng);
                let mut cur_r = 0_i32;
                for y_off in ((off - fh)..=off).rev() {
                    leaf_row(
                        region,
                        rng,
                        eval,
                        att.pos[1] + y_off,
                        cur_r,
                        y_off,
                        att.double_trunk,
                        &|_, dx, _, dz, r, _| dx.abs() == r && dz.abs() == r && r > 0,
                    );
                    if cur_r >= 1 && y_off == off - fh + 1 {
                        cur_r -= 1;
                    } else if cur_r < rad {
                        cur_r += 1;
                    }
                }
            }
            FoliagePlacerSpec::Acacia { radius, offset } => {
                let rad = eval_int_dist(radius, rng) + att.radius_offset;
                let off = eval_int_dist(offset, rng);
                leaf_row(
                    region,
                    rng,
                    eval,
                    att.pos[1] + off,
                    rad,
                    0,
                    att.double_trunk,
                    &|_, dx, _, dz, r, _| (dx.abs() == r && dz.abs() == r) && r > 0,
                );
                leaf_row(
                    region,
                    rng,
                    eval,
                    att.pos[1] + off - 1,
                    rad + 1,
                    -1,
                    att.double_trunk,
                    &|_, dx, _, dz, r, _| {
                        let f = dx.abs() == r && dz.abs() == r;
                        f && r > 0
                    },
                );
            }
            FoliagePlacerSpec::Jungle {
                radius,
                offset,
                height,
            } => {
                let rad = eval_int_dist(radius, rng) + att.radius_offset;
                let off = eval_int_dist(offset, rng);
                let fh = height + i32::from(att.double_trunk) * 2;
                for y_off in ((off - fh)..=off).rev() {
                    let lr = rad + att.radius_offset + 1 - y_off;
                    leaf_row(
                        region,
                        rng,
                        eval,
                        att.pos[1] + y_off,
                        lr.max(0),
                        y_off,
                        att.double_trunk,
                        &|rn, dx, _, dz, r, dbl| {
                            let ax = if dbl { dx.min(1 - dx) } else { dx.abs() };
                            let az = if dbl { dz.min(1 - dz) } else { dz.abs() };
                            ax + az >= r * 2 - 1
                                && (ax != r || az != r || rn.next_int_bound(2) == 0)
                        },
                    );
                }
            }
            FoliagePlacerSpec::MegaPine {
                radius,
                offset,
                crown_height,
            } => {
                let rad = eval_int_dist(radius, rng) + att.radius_offset;
                let off = eval_int_dist(offset, rng);
                let ch = eval_int_dist(crown_height, rng);
                let mut prev_r = 0_i32;
                for y in (att.pos[1] - ch + off)..=(att.pos[1] + off) {
                    let dist = att.pos[1] + off - y;
                    let r = rad
                        + ((f32::from(dist as i16) / f32::from(ch.max(1) as i16)) * 3.5).floor()
                            as i32;
                    let cur = if dist > 0 && r == prev_r && (y & 1) == 0 {
                        r + 1
                    } else {
                        r
                    };
                    leaf_row(
                        region,
                        rng,
                        eval,
                        y,
                        cur,
                        0,
                        att.double_trunk,
                        &|_, dx, _, dz, cr, _| {
                            dx.abs() + dz.abs() >= 7 || (dx * dx + dz * dz > cr * cr)
                        },
                    );
                    prev_r = r;
                }
            }
            FoliagePlacerSpec::DarkOak { radius, offset } => {
                let rad = eval_int_dist(radius, rng) + att.radius_offset;
                let off = eval_int_dist(offset, rng);
                for y_off in -1..=2 {
                    let r = match y_off {
                        -1 => rad + 2,
                        0 => rad + 2,
                        1 => rad + 1,
                        _ => rad,
                    };
                    leaf_row(
                        region,
                        rng,
                        eval,
                        att.pos[1] + off + y_off,
                        r,
                        y_off,
                        att.double_trunk,
                        &|rn, dx, yo, dz, cr, _| {
                            yo == 0 && (dx.abs() == cr && dz.abs() == cr)
                                || (dx.abs() == cr && dz.abs() == cr && rn.next_int_bound(2) == 0)
                        },
                    );
                }
            }
            FoliagePlacerSpec::RandomSpread {
                radius,
                offset,
                foliage_height,
                attempts,
            } => {
                let rad = eval_int_dist(radius, rng) + att.radius_offset;
                let off = eval_int_dist(offset, rng);
                let fh = eval_int_dist(foliage_height, rng);
                for _ in 0..attempts {
                    let p = [
                        att.pos[0] + rng.next_int_bound(rad * 2 + 1) - rad,
                        att.pos[1] + off + rng.next_int_bound(fh.max(1)) - fh / 2,
                        att.pos[2] + rng.next_int_bound(rad * 2 + 1) - rad,
                    ];
                    emit_leaf(region, rng, eval, p);
                }
            }
            FoliagePlacerSpec::Cherry {
                radius,
                offset,
                height,
                wide_bottom_hole,
                corner_hole,
                hanging_leaves,
                hanging_ext,
            } => {
                let rad = eval_int_dist(radius, rng) + att.radius_offset;
                let off = eval_int_dist(offset, rng);
                let fh = eval_int_dist(height, rng);
                for y_off in 0..fh {
                    let r = if y_off == fh - 1 { rad - 1 } else { rad };
                    leaf_row(
                        region,
                        rng,
                        eval,
                        att.pos[1] + off + y_off,
                        r,
                        y_off,
                        false,
                        &|rn, dx, yo, dz, cr, _| {
                            if yo == 0 && dx.abs() == cr && dz.abs() == cr {
                                rn.next_float() < wide_bottom_hole
                            } else if dx.abs() == cr && dz.abs() == cr {
                                rn.next_float() < corner_hole
                            } else {
                                false
                            }
                        },
                    );
                }
                for dx in -rad..=rad {
                    for dz in -rad..=rad {
                        if rng.next_float() < hanging_leaves {
                            let y = att.pos[1] + off - 1;
                            emit_leaf(region, rng, eval, [att.pos[0] + dx, y, att.pos[2] + dz]);
                            if rng.next_float() < hanging_ext {
                                emit_leaf(
                                    region,
                                    rng,
                                    eval,
                                    [att.pos[0] + dx, y - 1, att.pos[2] + dz],
                                );
                            }
                        }
                    }
                }
            }
            FoliagePlacerSpec::Poplar {
                radius,
                offset,
                height,
                side_hole_chance,
            } => {
                let rad = eval_int_dist(radius, rng) + att.radius_offset;
                let off = eval_int_dist(offset, rng);
                let fh = eval_int_dist(height, rng);
                for y_off in (-fh)..=0 {
                    let r = if y_off == 0 || y_off == -fh {
                        (rad - 1).max(1)
                    } else {
                        rad
                    };
                    leaf_row(
                        region,
                        rng,
                        eval,
                        att.pos[1] + off + y_off,
                        r,
                        y_off,
                        false,
                        &|rn, dx, _, dz, cr, _| {
                            (dx.abs() == cr && dz.abs() == cr) && rn.next_float() < side_hole_chance
                        },
                    );
                }
            }
        }
    }
}

fn place_mangrove_roots(
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    origin: [i32; 3],
    trunk_origin: [i32; 3],
    rp: MangroveRootPlacerSpec,
    roots: &mut Vec<[i32; 3]>,
) {
    let min_y = region.min_y();
    for d in Direction::HORIZONTAL {
        let s = d.step();
        let mut p = [
            trunk_origin[0] + s[0],
            trunk_origin[1],
            trunk_origin[2] + s[2],
        ];
        let mut steps = 0_i32;
        while p[1] >= origin[1] - 2 && p[1] > min_y + 1 && steps < rp.max_root_length {
            let cur = region.get_block(p[0], p[1], p[2]);
            if block_set_contains(cur, rp.muddy_roots_in) {
                let st = eval_bsp(rp.muddy_roots_provider, region, rng, eval, p);
                let _ = region.set_block(p[0], p[1], p[2], st);
                roots.push(p);
                break;
            } else if blocks::is_air(cur) || block_set_contains(cur, rp.can_grow_through) {
                let st = eval_bsp(rp.root_provider, region, rng, eval, p);
                let _ = region.set_block(p[0], p[1], p[2], st);
                roots.push(p);
                if let Some(ab) = rp.above_root {
                    if rng.next_float() < ab.chance
                        && blocks::is_air(region.get_block(p[0], p[1] + 1, p[2]))
                    {
                        let ast = eval_bsp(ab.provider, region, rng, eval, [p[0], p[1] + 1, p[2]]);
                        let _ = region.set_block(p[0], p[1] + 1, p[2], ast);
                    }
                }
            } else {
                break;
            }
            if rng.next_float() < rp.random_skew_chance
                && (p[0] - origin[0]).abs() < rp.max_root_width
            {
                p[0] += s[0];
                p[2] += s[2];
            } else {
                p[1] -= 1;
            }
            steps += 1;
        }
    }
}

fn run_decorators(
    start: usize,
    len: usize,
    region: &mut dyn WorldGenRegion,
    rng: &mut WorldgenRandom,
    eval: &mut FeatureEvalContext,
    logs: &[[i32; 3]],
    leaves: &[[i32; 3]],
) {
    for &dec_idx in &TREE_DEC_LISTS[start..start + len] {
        match TREE_DECORATORS[dec_idx] {
            TreeDecoratorSpec::AlterGround { provider } => {
                let Some(&first) = logs.first() else { continue };
                let min_y = logs.iter().map(|p| p[1]).min().unwrap_or(first[1]);
                for &lp in logs {
                    if lp[1] == min_y {
                        for dx in -2_i32..=2_i32 {
                            for dz in -2_i32..=2_i32 {
                                if dx.abs() == 2 && dz.abs() == 2 {
                                    continue;
                                }
                                let p = [lp[0] + dx, lp[1] - 1, lp[2] + dz];
                                let st = eval_bsp(provider, region, rng, eval, p);
                                if !blocks::is_air(st) {
                                    let _ = region.set_block(p[0], p[1], p[2], st);
                                }
                            }
                        }
                    }
                }
            }
            TreeDecoratorSpec::AttachedToLeaves {
                probability,
                exclusion_radius_xz: exclusion_xz,
                exclusion_radius_y: exclusion_y,
                block_provider,
                required_empty_blocks: req_empty_blocks,
                dir_mask,
            } => {
                for &lp in leaves {
                    if rng.next_float() >= probability {
                        continue;
                    }
                    for (bit, d) in Direction::ALL.iter().enumerate() {
                        if (dir_mask & (1 << bit)) == 0 {
                            continue;
                        }
                        let s = d.step();
                        let ok = (1..=req_empty_blocks).all(|k| {
                            blocks::is_air(region.get_block(
                                lp[0] + s[0] * k,
                                lp[1] + s[1] * k,
                                lp[2] + s[2] * k,
                            ))
                        });
                        if ok {
                            let target = [lp[0] + s[0], lp[1] + s[1], lp[2] + s[2]];
                            let st = eval_bsp(block_provider, region, rng, eval, target);
                            let _ = region.set_block(target[0], target[1], target[2], st);
                            let _ = (exclusion_xz, exclusion_y);
                            break;
                        }
                    }
                }
            }
            TreeDecoratorSpec::AttachedToLogs {
                probability,
                block_provider,
                dir_mask,
            } => {
                for &lp in logs {
                    if rng.next_float() >= probability {
                        continue;
                    }
                    for (bit, d) in Direction::ALL.iter().enumerate() {
                        if (dir_mask & (1 << bit)) == 0 {
                            continue;
                        }
                        let s = d.step();
                        let target = [lp[0] + s[0], lp[1] + s[1], lp[2] + s[2]];
                        if blocks::is_air(region.get_block(target[0], target[1], target[2])) {
                            let st = eval_bsp(block_provider, region, rng, eval, target);
                            let _ = region.set_block(target[0], target[1], target[2], st);
                            break;
                        }
                    }
                }
            }
            TreeDecoratorSpec::Beehive(prob) => {
                if rng.next_float() >= prob || leaves.is_empty() {
                    continue;
                }
                let Some(bee_nest) = def_state("bee_nest") else {
                    continue;
                };
                let nest_y = leaves.iter().map(|p| p[1]).min().unwrap_or(0) - 1;
                for &lp in logs {
                    if lp[1] == nest_y {
                        for d in Direction::HORIZONTAL {
                            let s = d.step();
                            let np = [lp[0] + s[0], lp[1], lp[2] + s[2]];
                            if blocks::is_air(region.get_block(np[0], np[1], np[2])) {
                                let st = blocks::with_property(bee_nest, "facing", d.as_str())
                                    .unwrap_or(bee_nest);
                                let _ = region.set_block(np[0], np[1], np[2], st);
                                break;
                            }
                        }
                        break;
                    }
                }
            }
            TreeDecoratorSpec::Cocoa(prob) => {
                if rng.next_float() >= prob {
                    continue;
                }
                let Some(cocoa) = def_state("cocoa") else {
                    continue;
                };
                let base_y = logs.iter().map(|p| p[1]).min().unwrap_or(0);
                for &lp in logs {
                    if lp[1] - base_y <= 2 {
                        for d in Direction::HORIZONTAL {
                            if rng.next_float() < 0.25 {
                                let s = d.step();
                                let cp = [lp[0] + s[0], lp[1], lp[2] + s[2]];
                                if blocks::is_air(region.get_block(cp[0], cp[1], cp[2])) {
                                    let st = blocks::with_property(
                                        cocoa,
                                        "facing",
                                        d.opposite().as_str(),
                                    )
                                    .unwrap_or(cocoa);
                                    let _ = region.set_block(cp[0], cp[1], cp[2], st);
                                }
                            }
                        }
                    }
                }
            }
            TreeDecoratorSpec::CreakingHeart(prob) => {
                if rng.next_float() >= prob || logs.len() < 3 {
                    continue;
                }
                if let Some(heart) = def_state("creaking_heart") {
                    let mid = logs[logs.len() / 2];
                    let active = blocks::with_property(heart, "creaking_heart_state", "awake")
                        .unwrap_or(heart);
                    let _ = region.set_block(mid[0], mid[1], mid[2], active);
                }
            }
            TreeDecoratorSpec::LeaveVine(prob) => {
                let Some(vine) = def_state("vine") else {
                    continue;
                };
                for &lp in leaves {
                    for d in Direction::HORIZONTAL {
                        if rng.next_float() < prob {
                            let s = d.step();
                            let mut p = [lp[0] + s[0], lp[1], lp[2] + s[2]];
                            let st = blocks::with_property(vine, d.opposite().as_str(), "true")
                                .unwrap_or(vine);
                            for _ in 0..4 {
                                if !blocks::is_air(region.get_block(p[0], p[1], p[2])) {
                                    break;
                                }
                                let _ = region.set_block(p[0], p[1], p[2], st);
                                p[1] -= 1;
                            }
                        }
                    }
                }
            }
            TreeDecoratorSpec::PaleMoss {
                leaves_prob,
                trunk_prob,
                ground_prob,
            } => {
                let moss_block = def_state("pale_moss_block");
                let moss_carpet = def_state("pale_moss_carpet");
                let hanging_moss = def_state("pale_hanging_moss");
                for &lp in logs {
                    if rng.next_float() < trunk_prob {
                        if let Some(m) = moss_carpet {
                            for d in Direction::HORIZONTAL {
                                let s = d.step();
                                let p = [lp[0] + s[0], lp[1], lp[2] + s[2]];
                                if blocks::is_air(region.get_block(p[0], p[1], p[2]))
                                    && eval_would_survive(m, region, p[0], p[1], p[2])
                                {
                                    let _ = region.set_block(p[0], p[1], p[2], m);
                                    break;
                                }
                            }
                        }
                    }
                }
                if let Some(hm) = hanging_moss {
                    for &lp in leaves {
                        if rng.next_float() < leaves_prob
                            && blocks::is_air(region.get_block(lp[0], lp[1] - 1, lp[2]))
                        {
                            let _ = region.set_block(lp[0], lp[1] - 1, lp[2], hm);
                        }
                    }
                }
                if let Some(mb) = moss_block {
                    if let Some(&base) = logs.first() {
                        if rng.next_float() < ground_prob {
                            let _ = region.set_block(base[0] + 1, base[1] - 1, base[2], mb);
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
                let Some(&origin) = logs.first() else {
                    continue;
                };
                let min_y = logs.iter().map(|p| p[1]).min().unwrap_or(origin[1]);
                let mut min_x = origin[0];
                let mut max_x = origin[0];
                let mut min_z = origin[2];
                let mut max_z = origin[2];
                for &lp in logs {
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
                    if (blocks::is_air(above)
                        || blocks::state_to_block(above)
                            == def_state("vine").and_then(blocks::state_to_block))
                        && !blocks::is_air(cur)
                        && blocks::is_solid(cur)
                        && !block_in_tag(cur, BlockTagId::Leaves)
                        && blocks::fluid_at(cur).is_none()
                        && region.get_height(HeightmapType::MotionBlockingNoLeaves, x, z) <= y + 1
                    {
                        let st = eval_bsp(provider, region, rng, eval, [x, y + 1, z]);
                        if eval_would_survive(st, region, x, y + 1, z) {
                            let _ = region.set_block(x, y + 1, z, st);
                        }
                    }
                }
            }
            TreeDecoratorSpec::ShelfMushroom(prob) => {
                if rng.next_float() >= prob {
                    continue;
                }
                if let Some(mush) = def_state("brown_mushroom") {
                    for &lp in logs {
                        if rng.next_float() < 0.25 {
                            for d in Direction::HORIZONTAL {
                                let s = d.step();
                                let p = [lp[0] + s[0], lp[1], lp[2] + s[2]];
                                if blocks::is_air(region.get_block(p[0], p[1], p[2])) {
                                    let _ = region.set_block(p[0], p[1], p[2], mush);
                                    break;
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
                    for d in Direction::HORIZONTAL {
                        if rng.next_int_bound(3) > 0 {
                            let s = d.step();
                            let vp = [lp[0] + s[0], lp[1], lp[2] + s[2]];
                            if blocks::is_air(region.get_block(vp[0], vp[1], vp[2])) {
                                let st = blocks::with_property(vine, d.opposite().as_str(), "true")
                                    .unwrap_or(vine);
                                let _ = region.set_block(vp[0], vp[1], vp[2], st);
                            }
                        }
                    }
                }
            }
        }
    }
}
