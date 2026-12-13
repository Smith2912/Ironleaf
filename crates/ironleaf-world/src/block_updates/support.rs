//! Support checks shared by neighbor propagation and delayed block ticks.
use super::*;
use crate::vanilla_features::{BlockTagId as Tag, block_in_tag};

fn leaf_distance(backend: &dyn UpdateBackend, pos: BlockPos) -> u8 {
    Direction::UPDATE_ORDER
        .into_iter()
        .filter_map(|d| {
            let neighbor = backend.get(d.offset(pos)).ok()?;
            if block_in_tag(neighbor, Tag::Logs) {
                Some(1)
            } else if block_in_tag(neighbor, Tag::Leaves) {
                get_property(neighbor, "distance")?
                    .parse::<u8>()
                    .ok()
                    .map(|n| n + 1)
            } else {
                None
            }
        })
        .min()
        .unwrap_or(7)
        .min(7)
}

fn deferred(state: VanillaBlockState) -> bool {
    matches!(
        block_name_of(state),
        Some(
            "scaffolding"
                | "farmland"
                | "dirt_path"
                | "bamboo"
                | "bamboo_sapling"
                | "big_dripleaf"
                | "big_dripleaf_stem"
                | "kelp"
                | "kelp_plant"
                | "weeping_vines"
                | "weeping_vines_plant"
                | "twisting_vines"
                | "twisting_vines_plant"
                | "cave_vines"
                | "cave_vines_plant"
                | "chorus_flower"
                | "chorus_plant"
                | "cactus"
                | "sugar_cane"
        )
    ) || block_in_tag(state, Tag::Leaves)
}

fn live_coral(state: VanillaBlockState) -> bool {
    [Tag::Corals, Tag::WallCorals, Tag::CoralBlocks]
        .into_iter()
        .any(|tag| block_in_tag(state, tag))
}
fn wet(backend: &dyn UpdateBackend, pos: BlockPos, state: VanillaBlockState) -> bool {
    is_waterlogged(state)
        || Direction::UPDATE_ORDER.into_iter().any(|d| {
            backend
                .get(d.offset(pos))
                .is_ok_and(|n| fluid_at(n).is_some_and(|(f, _, _)| f.is_water()))
        })
}

pub(super) fn neighbor_state(
    backend: &mut dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
    summary: &mut UpdateSummary,
) -> Option<VanillaBlockState> {
    if is_air(state) {
        return None;
    }
    let next = compute_updated_state(backend, pos, state).filter(|&n| n != state);
    let name = block_name_of(state)?;
    let delay = if deferred(state)
        && next.is_some_and(|n| {
            is_air(n)
                || block_name_of(n) == Some("water")
                || block_in_tag(state, Tag::Leaves)
                || matches!(name, "scaffolding" | "farmland" | "dirt_path")
        }) {
        Some(1)
    } else if live_coral(state) && !wet(backend, pos, state) && next.is_none() {
        let seed = backend.time()
            ^ (pos.x as u64).rotate_left(32)
            ^ (pos.z as u64).rotate_left(16)
            ^ pos.y as u64;
        Some(60 + (ironleaf_model::xoroshiro::mix_stafford13(seed) % 40) as u32)
    } else if name == "water"
        && get_property(state, "level") == Some("0")
        && matches!(
            backend
                .get(Direction::Down.offset(pos))
                .ok()
                .and_then(block_name_of),
            Some("soul_sand" | "magma_block" | "bubble_column")
        )
    {
        Some(20)
    } else if name == "bubble_column" {
        Some(5)
    } else if name == "dried_ghast"
        && (is_waterlogged(state) || get_property(state, "hydration") != Some("0"))
    {
        Some(6000)
    } else {
        None
    };
    if let Some(delay) = delay {
        summary.block_ticks.push((pos, delay));
        backend.schedule_block_tick(pos, delay, 0);
        None
    } else {
        next
    }
}

/// Re-read the current support at execution. A restored support cancels the break.
pub fn tick_support(
    world: &mut dyn WorldAccess,
    pos: BlockPos,
) -> Result<Option<VanillaBlockState>, WorldError> {
    let state = world.get_block(pos)?;
    let mut backend = WorldAccessBackend(world);
    let next = if deferred(state) {
        compute_updated_state(&backend, pos, state)
    } else if live_coral(state) && !wet(&backend, pos, state) {
        block_name_of(state)
            .and_then(|n| default_state_by_name(&format!("dead_{n}")))
            .map(|mut dead| {
                for prop in ["facing", "waterlogged"] {
                    if let Some(v) = get_property(state, prop) {
                        dead = with_property(dead, prop, v).unwrap_or(dead);
                    }
                }
                dead
            })
    } else {
        None
    };
    if let Some(next) = next.filter(|&n| n != state) {
        backend.set(pos, next)?;
        if is_air(next) || block_name_of(next) == Some("water") {
            return Ok(Some(state));
        }
    }
    Ok(None)
}

pub(super) fn leaves(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    with_property(state, "distance", power_str(leaf_distance(backend, pos)))
}

// Center attachments require a 2x2 patch on the supporting face.
pub(super) fn center(backend: &dyn UpdateBackend, pos: BlockPos, face: Direction) -> bool {
    let Ok(s) = backend.get(pos) else {
        return false;
    };
    is_face_sturdy(s, face)
        || collision_shapes(s)
            .iter()
            .filter_map(|&i| shape_box(i))
            .any(|b| {
                let axis = match face {
                    Direction::Down | Direction::Up => 1,
                    Direction::East | Direction::West => 0,
                    _ => 2,
                };
                let edge = if matches!(face, Direction::Up | Direction::East | Direction::South) {
                    b.max[axis] >= 1.0
                } else {
                    b.min[axis] <= 0.0
                };
                edge && (0..3).all(|i| i == axis || (b.min[i] <= 7. / 16. && b.max[i] >= 9. / 16.))
            })
}

pub(super) fn bell(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
) -> Option<VanillaBlockState> {
    let facing = Direction::from_name(get_property(state, "facing")?)?;
    let holds = |d: Direction| has_sturdy_support(backend, d.offset(pos), d.opposite());
    let broken = Some(replacement_for_broken(state));
    match get_property(state, "attachment")? {
        "floor" if !holds(Direction::Down) => broken,
        "ceiling" if !center(backend, Direction::Up.offset(pos), Direction::Down) => broken,
        "single_wall" | "double_wall" => match (holds(facing), holds(facing.opposite())) {
            (false, false) => broken,
            (true, true) => with_property(state, "attachment", "double_wall"),
            (front, _) => with_property(
                with_property(state, "attachment", "single_wall")?,
                "facing",
                if front { facing } else { facing.opposite() }.as_str(),
            ),
        },
        _ => None,
    }
}

pub(super) fn growing(
    backend: &dyn UpdateBackend,
    pos: BlockPos,
    state: VanillaBlockState,
    name: &str,
) -> Option<VanillaBlockState> {
    let (head, body, d) = match name {
        "cave_vines" | "cave_vines_plant" => ("cave_vines", "cave_vines_plant", Direction::Down),
        "weeping_vines" | "weeping_vines_plant" => {
            ("weeping_vines", "weeping_vines_plant", Direction::Down)
        }
        "kelp" | "kelp_plant" => ("kelp", "kelp_plant", Direction::Up),
        "twisting_vines" | "twisting_vines_plant" => {
            ("twisting_vines", "twisting_vines_plant", Direction::Up)
        }
        _ => return None,
    };
    let continues = backend
        .get(d.offset(pos))
        .ok()
        .and_then(block_name_of)
        .is_some_and(|n| n == head || n == body);
    let mut next = default_state_by_name(if continues { body } else { head })?;
    if state_to_block(state) == state_to_block(next) {
        return None;
    }
    if let Some(berries) = get_property(state, "berries") {
        next = with_property(next, "berries", berries)?;
    }
    Some(next)
}
