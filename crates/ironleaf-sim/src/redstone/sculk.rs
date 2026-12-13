//! Dimension-local vibration listeners. Events compete for a listener for one
//! game tick, then travel one block per tick. A listener accepts one wave at a time.
use super::*;

pub fn frequency(event: &str) -> Option<u8> {
    let name = event.strip_prefix("minecraft:").unwrap_or(event);
    Some(match name {
        "step" | "swim" | "flap" => 1,
        "projectile_land" | "hit_ground" | "splash" => 2,
        "item_interact_finish" | "projectile_shoot" | "instrument_play" => 3,
        "entity_action" | "elytra_glide" | "unequip" => 4,
        "entity_dismount" | "equip" => 5,
        "entity_interact" | "shear" | "entity_mount" => 6,
        "entity_damage" => 7,
        "drink" | "eat" => 8,
        "container_close" | "block_close" | "block_deactivate" | "block_detach" => 9,
        "container_open" | "block_open" | "block_activate" | "block_attach" | "prime_fuse"
        | "note_block_play" => 10,
        "block_change" => 11,
        "block_destroy" | "fluid_pickup" => 12,
        "block_place" | "fluid_place" => 13,
        "entity_place" | "lightning_strike" | "teleport" => 14,
        "entity_die" | "explode" => 15,
        _ => name
            .strip_prefix("resonate_")?
            .parse::<u8>()
            .ok()
            .filter(|n| (1..=15).contains(n))?,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub sent: u64,
    pub distance: f64,
    pub frequency: u8,
    pub player: bool,
    pub owner: Option<[u8; 16]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Charge {
    pub catalyst: BlockPos,
    pub cursor: BlockPos,
    pub remaining: u16,
    pub first: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vibration {
    pub source: BlockPos,
    pub frequency: u8,
    pub player: bool,
    pub owner: Option<[u8; 16]>,
    pub step: bool,
}

#[derive(Default, Debug, Clone, PartialEq)]
pub struct SculkSnapshot {
    /// Charge movement and dispenser choices share the redstone random stream.
    pub random_state: u64,
    pub pending: BTreeMap<BlockPos, Wave>,
    pub events: Vec<Vibration>,
    pub active: BTreeMap<BlockPos, [u8; 16]>,
    pub charges: VecDeque<Charge>,
}
fn valid_pos(p: BlockPos) -> bool {
    p.x.unsigned_abs() <= 30_000_000
        && p.z.unsigned_abs() <= 30_000_000
        && (-64..320).contains(&p.y)
}
impl SculkSnapshot {
    pub fn valid(&self) -> bool {
        self.pending.len() <= 4096
            && self.events.len() <= 256
            && self.active.len() <= 4096
            && self.active.keys().copied().all(valid_pos)
            && self.charges.len() <= 256
            && self.pending.iter().all(|(&p, w)| {
                valid_pos(p)
                    && (w.player || w.owner.is_none())
                    && (1.0..=16.0).contains(&w.distance)
                    && (1..=15).contains(&w.frequency)
            })
            && self.events.iter().all(|v| {
                valid_pos(v.source)
                    && (1..=15).contains(&v.frequency)
                    && (v.player || v.owner.is_none())
                    && (!v.step || v.frequency == 1)
            })
            && self.charges.iter().all(|c| {
                valid_pos(c.catalyst)
                    && valid_pos(c.cursor)
                    && (1..=1000).contains(&c.remaining)
                    && distance(c.cursor, c.catalyst) <= 24.
            })
    }
}

#[derive(Default)]
pub(super) struct Listeners {
    blocks: BTreeMap<BlockPos, BlockId>,
    pending: BTreeMap<BlockPos, Wave>,
    events: Vec<Vibration>,
    active: BTreeMap<BlockPos, [u8; 16]>,
    warnings: Vec<(BlockPos, Option<[u8; 16]>)>,
    charges: VecDeque<Charge>,
}

fn distance(a: BlockPos, b: BlockPos) -> f64 {
    let d = [a.x.abs_diff(b.x), a.y.abs_diff(b.y), a.z.abs_diff(b.z)];
    d.into_iter()
        .map(|v| f64::from(v).powi(2))
        .sum::<f64>()
        .sqrt()
}
fn occluded(world: &dyn WorldAccess, a: BlockPos, b: BlockPos, d: f64) -> bool {
    let steps = (d * 4.).ceil() as i32;
    (0..steps).any(|i| {
        let coord = |x: i32, y: i32| {
            (f64::from(x) + 0.5 + (f64::from(y) - f64::from(x)) * f64::from(i) / f64::from(steps))
                .floor() as i32
        };
        let p = BlockPos {
            x: coord(a.x, b.x),
            y: coord(a.y, b.y),
            z: coord(a.z, b.z),
        };
        world
            .get_block(p)
            .is_ok_and(|s| ironleaf_model::tags::has_block_tag(s, "occludes_vibration_signals"))
    })
}

impl RedstoneEngine {
    pub fn sculk_snapshot(&self) -> SculkSnapshot {
        SculkSnapshot {
            random_state: self.rng_state,
            pending: self.sculk.pending.clone(),
            active: self.sculk.active.clone(),
            events: self.sculk.events.clone(),
            charges: self.sculk.charges.clone(),
        }
    }
    pub fn restore_sculk(&mut self, snapshot: &SculkSnapshot) -> Result<(), WorldError> {
        if !snapshot.valid() {
            return Err(WorldError::Capacity);
        }
        self.rng_state = snapshot.random_state;
        self.sculk.active.clone_from(&snapshot.active);
        self.sculk.pending.clone_from(&snapshot.pending);
        self.sculk.events.clone_from(&snapshot.events);
        self.sculk.charges.clone_from(&snapshot.charges);
        Ok(())
    }

    pub fn track_sculk(&mut self, pos: BlockPos, state: VanillaBlockState) {
        self.sculk.blocks.remove(&pos);
        self.sculk.active.remove(&pos);
        self.sculk.pending.remove(&pos);
        if valid_pos(pos)
            && let Some(id) = state_to_block(state)
            && matches!(
                block_name(id),
                "sculk_sensor" | "calibrated_sculk_sensor" | "sculk_catalyst" | "sculk_shrieker"
            )
            && self.sculk.blocks.len() < 4096
        {
            self.sculk.blocks.insert(pos, id);
        }
    }

    pub fn game_event(&mut self, source: BlockPos, event: &str, player: bool) {
        self.queue_event(source, event, player, None);
    }

    pub fn player_event(&mut self, source: BlockPos, event: &str, owner: [u8; 16]) {
        self.queue_event(source, event, true, Some(owner));
    }

    pub fn queue_event(
        &mut self,
        source: BlockPos,
        event: &str,
        player: bool,
        owner: Option<[u8; 16]>,
    ) {
        if valid_pos(source)
            && !self.sculk.blocks.is_empty()
            && self.sculk.events.len() < 256
            && let Some(freq) = frequency(event)
        {
            self.sculk.events.push(Vibration {
                source,
                frequency: freq,
                player: player || owner.is_some(),
                owner,
                step: matches!(event, "step" | "minecraft:step"),
            });
        }
    }

    /// Consume the XP reward once, at the nearest catalyst in range.
    pub fn absorb_experience(&mut self, source: BlockPos, xp: u16) -> bool {
        if !valid_pos(source) || xp == 0 {
            return false;
        }
        let closest = self
            .sculk
            .blocks
            .iter()
            .filter(|&(&p, &id)| block_name(id) == "sculk_catalyst" && distance(p, source) <= 8.)
            .min_by(|a, b| distance(*a.0, source).total_cmp(&distance(*b.0, source)));
        let Some((&pos, _)) = closest else {
            return false;
        };
        // A cursor holds at most 1000 XP. Reserve all slots before consuming a reward.
        let mut left = xp;
        let merge = self
            .sculk
            .charges
            .iter_mut()
            .find(|c| c.catalyst == pos && c.cursor == source);
        let added = merge.as_ref().map_or(0, |c| left.min(1000 - c.remaining));
        left -= added;
        let needed = usize::from(left.div_ceil(1000));
        if needed + self.sculk.charges.len() > 256
            || needed
                + self
                    .sculk
                    .charges
                    .iter()
                    .filter(|c| c.catalyst == pos)
                    .count()
                > 32
        {
            return false;
        }
        if added > 0
            && let Some(c) = self
                .sculk
                .charges
                .iter_mut()
                .find(|c| c.catalyst == pos && c.cursor == source)
        {
            c.remaining += added;
            c.first = true;
        }
        while left > 0 {
            let remaining = left.min(1000);
            self.sculk.charges.push_back(Charge {
                catalyst: pos,
                cursor: source,
                remaining,
                first: true,
            });
            left -= remaining;
        }
        true
    }

    /// Naturally generated shriekers can warn nearby players once a shriek finishes.
    pub fn take_shrieker_warnings(&mut self) -> Vec<BlockPos> {
        self.take_attributed_warnings()
            .into_iter()
            .map(|(p, _)| p)
            .collect()
    }
    pub fn take_attributed_warnings(&mut self) -> Vec<(BlockPos, Option<[u8; 16]>)> {
        std::mem::take(&mut self.sculk.warnings)
    }

    fn shriek(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        q: BlockPos,
        owner: Option<[u8; 16]>,
    ) -> Result<(), WorldError> {
        let Ok(state) = world.get_block(q) else {
            return Ok(());
        };
        if let Some(id) = state_to_block(state)
            && block_name(id) == "sculk_shrieker"
            && !get_bool_prop(state, "shrieking")
        {
            world.set_block(q, set_bool_prop(state, "shrieking", true))?;
            if let Some(id) = owner {
                self.sculk.active.insert(q, id);
            }
            entities.emit_level_event(q, 3007, 0);
            self.schedule_tick(q, id, 90, RedstoneTickPriority::Normal);
        }
        Ok(())
    }

    pub(super) fn tick_sculk(
        &mut self,
        world: &mut dyn WorldAccess,
        entities: &mut dyn EntityWorldAccess,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        let now = self.current_tick;
        for Vibration {
            source: src,
            frequency: freq,
            player,
            owner,
            step,
        } in std::mem::take(&mut self.sculk.events)
        {
            if player && step {
                self.shriek(world, entities, src, owner)?;
                self.shriek(world, entities, Direction::Down.offset(src), owner)?;
            }
            if world
                .get_block(src)
                .is_ok_and(|s| ironleaf_model::tags::has_block_tag(s, "dampens_vibrations"))
            {
                continue;
            }
            for (&p, &id) in &self.sculk.blocks {
                let calibrated = id == block_ids().calibrated_sculk_sensor;
                if !(calibrated || id == block_ids().sculk_sensor) || p == src {
                    continue;
                }
                let d = distance(src, p);
                if d > if calibrated { 16. } else { 8. }
                    || self.sculk.pending.get(&p).is_some_and(|w| {
                        w.sent != now || w.distance < d || (w.distance == d && w.frequency >= freq)
                    })
                {
                    continue;
                }
                let Ok(s) = world.get_block(p) else {
                    continue;
                };
                if get_property(s, "sculk_sensor_phase") != Some("inactive")
                    || occluded(world, src, p, d)
                {
                    continue;
                }
                if calibrated && let Some(facing) = state_facing(s) {
                    let back = facing.opposite();
                    let filter = self.get_signal(world, back.offset(p), back);
                    if filter != 0 && filter != freq {
                        continue;
                    }
                }
                self.sculk.pending.insert(
                    p,
                    Wave {
                        sent: now,
                        distance: d,
                        frequency: freq,
                        player,
                        owner,
                    },
                );
            }
        }
        let arrived: Vec<_> = self
            .sculk
            .pending
            .iter()
            .filter(|(pos, w)| {
                let click = self
                    .sculk
                    .blocks
                    .get(pos)
                    .is_some_and(|&id| block_name(id) == "sculk_shrieker");
                now.saturating_sub(w.sent).saturating_add(u64::from(!click))
                    >= w.distance.floor() as u64
            })
            .map(|(&p, &w)| (p, w))
            .collect();
        for (p, wave) in arrived {
            self.sculk.pending.remove(&p);
            let Ok(state) = world.get_block(p) else {
                continue;
            };
            let Some(id) = state_to_block(state) else {
                continue;
            };
            if block_name(id) == "sculk_shrieker" && wave.player {
                self.shriek(world, entities, p, wave.owner)?;
                continue;
            }
            if get_property(state, "sculk_sensor_phase") != Some("inactive") {
                continue;
            }
            let calibrated = id == block_ids().calibrated_sculk_sensor;
            let radius = if calibrated { 16. } else { 8. };
            if wave.distance > radius {
                continue;
            }
            let power = 15 - (wave.distance / radius * 15.).floor() as u8;
            let active = with_property(state, "sculk_sensor_phase", "active").unwrap_or(state);
            world.set_block(p, set_u8_prop(active, "power", power.max(1)))?;
            self.set_comparator_signal(p, wave.frequency);
            self.schedule_tick(
                p,
                id,
                if calibrated { 10 } else { 30 },
                RedstoneTickPriority::Normal,
            );
            Self::enqueue_neighbors(queue, p, None);
            Self::enqueue_neighbors(queue, Direction::Down.offset(p), None);
            for dir in Direction::ALL {
                let q = dir.offset(p);
                if valid_pos(q)
                    && world.get_block(q).is_ok_and(|s| {
                        ironleaf_model::tags::has_block_tag(s, "vibration_resonators")
                    })
                    && self.sculk.events.len() < 256
                {
                    self.sculk.events.push(Vibration {
                        source: q,
                        frequency: wave.frequency,
                        player: wave.player,
                        owner: wave.owner,
                        step: false,
                    });
                }
            }
            if wave.player {
                // A sensor click is itself a travelling vibration. A shrieker
                // accepts the closest same-tick click and keeps its source.
                for (&q, &bid) in &self.sculk.blocks {
                    if block_name(bid) != "sculk_shrieker" {
                        continue;
                    }
                    let d = distance(p, q);
                    if d > 8.
                        || self
                            .sculk
                            .pending
                            .get(&q)
                            .is_some_and(|old| old.sent != now || old.distance <= d)
                        || !world
                            .get_block(q)
                            .is_ok_and(|s| !get_bool_prop(s, "shrieking"))
                        || occluded(world, p, q, d)
                    {
                        continue;
                    }
                    self.sculk.pending.insert(
                        q,
                        Wave {
                            sent: now,
                            distance: d,
                            ..wave
                        },
                    );
                }
            }
        }
        for _ in 0..self.sculk.charges.len().min(16) {
            let Some(mut charge) = self.sculk.charges.pop_front() else {
                break;
            };
            let p = charge.catalyst;
            let Ok(state) = world.get_block(p) else {
                continue;
            };
            let Some(id) = state_to_block(state) else {
                continue;
            };
            if block_name(id) != "sculk_catalyst" {
                continue;
            }
            if charge.first && !get_bool_prop(state, "bloom") {
                world.set_block(p, set_bool_prop(state, "bloom", true))?;
                self.schedule_tick(p, id, 8, RedstoneTickPriority::Normal);
            }
            if self.spread_charge(world, &mut charge)? && charge.remaining > 0 {
                charge.first = false;
                self.sculk.charges.push_back(charge);
            }
        }
        Ok(())
    }

    /// Start at the death site. Each visit consumes charge, and only moves
    /// through the connected substrate. Never scan a whole area per XP point.
    fn spread_charge(
        &mut self,
        world: &mut dyn WorldAccess,
        charge: &mut Charge,
    ) -> Result<bool, WorldError> {
        let mut directions = Direction::ALL;
        for i in (1..directions.len()).rev() {
            let j = self.next_rand_usize(i + 1);
            directions.swap(i, j);
        }
        let cursor = charge.cursor;
        let mut onward = None;
        // A cursor may cross an edge, but never a corner or two solid faces.
        let mut candidates = Vec::with_capacity(19);
        candidates.push(cursor);
        candidates.extend(directions.iter().map(|d| d.offset(cursor)));
        for (i, a) in directions.iter().enumerate() {
            for &b in &directions[i + 1..] {
                if a.opposite() != b
                    && [a.offset(cursor), b.offset(cursor)]
                        .iter()
                        .any(|&p| world.get_block(p).is_ok_and(|s| !blocks::is_solid(s)))
                {
                    candidates.push(a.offset(b.offset(cursor)));
                }
            }
        }
        for target in candidates {
            if !valid_pos(target) || distance(target, charge.catalyst) > 24. {
                continue;
            }
            let Ok(state) = world.get_block(target) else {
                continue;
            };
            if state_to_block(state).is_some_and(|id| block_name(id) == "sculk") {
                if target != cursor && onward.is_none() {
                    onward = Some(target);
                }
                continue;
            }
            if !ironleaf_model::tags::has_block_tag(state, "sculk_replaceable") {
                continue;
            }
            let Some(sculk) = blocks::default_state_by_name("sculk") else {
                return Ok(false);
            };
            world.set_block(target, sculk)?;
            charge.cursor = target;
            charge.remaining -= 1;
            let above = Direction::Up.offset(target);
            if charge.remaining >= 10
                && distance(charge.catalyst, target) > 4.
                && self.next_rand_usize(10) == 0
                && self
                    .sculk
                    .blocks
                    .iter()
                    .filter(|&(&p, &id)| {
                        matches!(block_name(id), "sculk_sensor" | "sculk_shrieker")
                            && p.x.abs_diff(above.x) <= 4
                            && p.z.abs_diff(above.z) <= 4
                            && p.y.abs_diff(above.y) <= 2
                    })
                    .take(3)
                    .count()
                    < 3
                && world.get_block(above).is_ok_and(|s| {
                    is_air(s) || blocks::fluid_at(s).is_some_and(|(f, n, _)| f.is_water() && n == 8)
                })
            {
                let name = if self.next_rand_usize(11) == 0 {
                    "sculk_shrieker"
                } else {
                    "sculk_sensor"
                };
                if let Some(growth) = blocks::default_state_by_name(name) {
                    let growth =
                        set_bool_prop(growth, "waterlogged", !is_air(world.get_block(above)?));
                    world.set_block(above, growth)?;
                    self.track_sculk(above, growth);
                    charge.remaining -= 10;
                }
            }
            // Veins cling to exposed faces of the next replaceable block.
            for dir in directions {
                let substrate = dir.offset(target);
                if !world
                    .get_block(substrate)
                    .is_ok_and(|s| ironleaf_model::tags::has_block_tag(s, "sculk_replaceable"))
                {
                    continue;
                }
                for face in std::iter::once(Direction::Up).chain(directions) {
                    let space = face.offset(substrate);
                    if !valid_pos(space) {
                        continue;
                    }
                    let Ok(old) = world.get_block(space) else {
                        continue;
                    };
                    let water =
                        blocks::fluid_at(old).is_some_and(|(f, n, _)| f.is_water() && n == 8);
                    let vein =
                        if state_to_block(old).is_some_and(|id| block_name(id) == "sculk_vein") {
                            old
                        } else if (is_air(old) || water)
                            && let Some(v) = blocks::default_state_by_name("sculk_vein")
                        {
                            set_bool_prop(v, "waterlogged", water)
                        } else {
                            continue;
                        };
                    let updated = set_bool_prop(vein, face.opposite().as_str(), true);
                    if old != updated {
                        world.set_block(space, updated)?;
                    }
                    break;
                }
            }
            return Ok(true);
        }
        if let Some(next) = onward {
            charge.cursor = next;
            charge.remaining -= 1;
            return Ok(true);
        }
        Ok(false)
    }

    pub(super) fn finish_sculk(
        &mut self,
        world: &mut dyn WorldAccess,
        p: BlockPos,
        s: VanillaBlockState,
        id: BlockId,
        queue: &mut NeighborQueue,
    ) -> Result<(), WorldError> {
        let next = match block_name(id) {
            "sculk_catalyst" => set_bool_prop(s, "bloom", false),
            "sculk_shrieker" => {
                let owner = self.sculk.active.remove(&p);
                if get_bool_prop(s, "can_summon")
                    && get_bool_prop(s, "shrieking")
                    && self.sculk.warnings.len() < 256
                {
                    self.sculk.warnings.push((p, owner));
                }
                set_bool_prop(s, "shrieking", false)
            }
            _ => {
                let active = get_property(s, "sculk_sensor_phase") == Some("active");
                if active {
                    self.schedule_tick(p, id, 10, RedstoneTickPriority::Normal);
                }
                self.set_comparator_signal(p, 0);
                Self::enqueue_neighbors(queue, p, None);
                Self::enqueue_neighbors(queue, Direction::Down.offset(p), None);
                set_u8_prop(
                    with_property(
                        s,
                        "sculk_sensor_phase",
                        if active { "cooldown" } else { "inactive" },
                    )
                    .unwrap_or(s),
                    "power",
                    0,
                )
            }
        };
        world.set_block(p, next)?;
        Ok(())
    }
}
