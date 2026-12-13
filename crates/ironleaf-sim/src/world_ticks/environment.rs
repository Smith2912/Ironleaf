use super::*;
use crate::entities::EntityTypeId;
use crate::fluids::CardinalDirection as D;

impl RandomTickEngine {
    pub(super) fn lava(
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        if !world.fire_spread_enabled() {
            return;
        }
        let Some(fire) = state_by_name("fire") else {
            return;
        };
        let burnable = |s| Self::flammable_odds(s).0 > 0;
        let steps = rng.next_int(3);
        let mut cursor = pos;
        for _ in 0..if steps == 0 { 3 } else { steps } {
            let base = if steps == 0 { pos } else { cursor };
            cursor = BlockPos {
                x: base.x + rng.next_int_inclusive(-1, 1),
                y: base.y + 1,
                z: base.z + rng.next_int_inclusive(-1, 1),
            };
            let Ok(target) = world.get_block(cursor) else {
                return;
            };
            if !is_air(target) {
                if steps > 0 && ironleaf_model::blocks::blocks_motion(target) {
                    return;
                }
                continue;
            }
            let nearby = if steps == 0 {
                world.get_block(D::Down.offset(cursor)).is_ok_and(burnable)
            } else {
                [D::Down, D::Up, D::North, D::South, D::West, D::East]
                    .into_iter()
                    .any(|d| world.get_block(d.offset(cursor)).is_ok_and(burnable))
            };
            if nearby && world.set_block(cursor, fire).is_ok() {
                summary.blocks_mutated += 1;
                world.schedule_block_tick(cursor, 30 + rng.next_int(10), 0);
                if steps != 0 {
                    return;
                }
            }
        }
    }

    pub(super) fn amethyst(
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        if rng.next_int(5) != 0 {
            return;
        }
        let (dir, facing) = [
            (D::Down, "down"),
            (D::Up, "up"),
            (D::North, "north"),
            (D::South, "south"),
            (D::West, "west"),
            (D::East, "east"),
        ][rng.next_int(6) as usize];
        let target = dir.offset(pos);
        let Ok(old) = world.get_block(target) else {
            return;
        };
        let water = block_name(old) == Some("water") && get_property(old, "level") == Some("0");
        let next = if is_air(old) || water {
            "small_amethyst_bud"
        } else if get_property(old, "facing") == Some(facing) {
            match block_name(old) {
                Some("small_amethyst_bud") => "medium_amethyst_bud",
                Some("medium_amethyst_bud") => "large_amethyst_bud",
                Some("large_amethyst_bud") => "amethyst_cluster",
                _ => return,
            }
        } else {
            return;
        };
        if let Some(bud) = state_by_name(next)
            .and_then(|s| with_property(s, "facing", facing))
            .and_then(|s| {
                with_property(
                    s,
                    "waterlogged",
                    if water || is_waterlogged(old) {
                        "true"
                    } else {
                        "false"
                    },
                )
            })
            && world.set_block(target, bud).is_ok()
        {
            summary.blocks_mutated += 1;
        }
    }

    pub(super) fn egg(
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        rng: &mut TickRng,
        summary: &mut RandomTickSummary,
    ) {
        if !world
            .get_block(D::Down.offset(pos))
            .is_ok_and(|s| ironleaf_model::tags::has_block_tag(s, "sand"))
        {
            return;
        }
        // The hatching window is defined in celestial angle, which advances
        // nonlinearly over the course of the day.
        let phase = (world.day_time() % 24000) as f64 / 24000.;
        let phase = (phase - 0.25).rem_euclid(1.);
        let angle = (2. * phase + (1. - (phase * std::f64::consts::PI).cos()) / 2.) / 3.;
        if !(angle > 0.65 && angle < 0.69) && rng.next_int(500) != 0 {
            return;
        }
        let hatch = get_property(state, "hatch")
            .and_then(|v| v.parse::<u8>().ok())
            .unwrap_or(0);
        let next = if hatch < 2 {
            with_property(state, "hatch", int_str(hatch + 1))
        } else {
            Some(VanillaBlockState::AIR)
        };
        if let Some(next) = next
            && world.set_block(pos, next).is_ok()
        {
            summary.blocks_mutated += 1;
            if hatch == 2 {
                let count = get_property(state, "eggs")
                    .and_then(|v| v.parse::<u8>().ok())
                    .unwrap_or(1);
                summary.hatchlings.push((pos, EntityTypeId::TURTLE, count));
            }
        }
    }

    pub(super) fn blossom(
        world: &mut dyn WorldAccess,
        pos: BlockPos,
        state: VanillaBlockState,
        rng: &mut TickRng,
    ) -> bool {
        if world.dimension() != DimensionId::Overworld {
            return false;
        }
        let open = (12610..23460).contains(&(world.day_time() % 24000)) || world.is_thundering();
        if open == (block_name(state) == Some("open_eyeblossom")) {
            return false;
        }
        let Some(next) = state_by_name(if open {
            "open_eyeblossom"
        } else {
            "closed_eyeblossom"
        }) else {
            return false;
        };
        if world.set_block(pos, next).is_err() {
            return false;
        }
        for x in -3..=3 {
            for z in -3..=3 {
                for y in -2..=2 {
                    let n = BlockPos {
                        x: pos.x + x,
                        y: pos.y + y,
                        z: pos.z + z,
                    };
                    if world.get_block(n) == Ok(state) {
                        let distance = f64::from(x * x + y * y + z * z).sqrt();
                        world.schedule_block_tick(
                            n,
                            rng.next_int_inclusive((distance * 5.) as i32, (distance * 10.) as i32)
                                as u32,
                            0,
                        );
                    }
                }
            }
        }
        true
    }
}

pub(super) fn hydrate(
    world: &mut dyn WorldAccess,
    pos: BlockPos,
    state: VanillaBlockState,
    outcome: &mut ScheduledTickOutcome,
) {
    let wet = is_waterlogged(state);
    let hydration = get_property(state, "hydration")
        .and_then(|v| v.parse::<u8>().ok())
        .unwrap_or(0);
    let next = if wet && hydration == 3 {
        Some(fluid_to_block_state(FluidId::WATER, 8, false))
    } else {
        with_property(
            state,
            "hydration",
            int_str(if wet {
                hydration + 1
            } else {
                hydration.saturating_sub(1)
            }),
        )
    };
    if let Some(next) = next
        && state != next
        && world.set_block(pos, next).is_ok()
    {
        outcome.blocks_mutated += 1;
        if wet && hydration == 3 {
            outcome.hatchlings.push((pos, EntityTypeId::HAPPY_GHAST, 1));
        } else if wet || hydration > 1 {
            world.schedule_block_tick(pos, 6000, 0);
        }
    }
}
