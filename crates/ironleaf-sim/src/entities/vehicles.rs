use super::*;
use crate::mob_behaviors::RiderVehicleInput;

#[derive(Default, Clone, Debug)]
pub(super) struct VehicleState {
    input: Option<RiderVehicleInput>,
    submerged: u8,
    hopper_disabled: bool,
    protected_slots: [bool; 5],
    activation_delay: u8,
    spawner_delay: u16,
    command: Option<(String, bool)>,
}

impl EntityShardManager {
    /// The simulation only transfers plain items. Patched stacks are owned by
    /// the runtime and must never gain items through an ID-only merge.
    pub fn set_hopper_protected_slots(&mut self, id: i32, slots: [bool; 5]) {
        if self
            .get(id)
            .is_some_and(|e| e.type_id == EntityTypeId::HOPPER_MINECART)
        {
            self.vehicles.entry(id).or_default().protected_slots = slots;
        }
    }

    /// Called after the host checks permissions, game mode and interaction range.
    pub fn configure_command_cart(&mut self, id: i32, command: String, track_output: bool) -> bool {
        if command.len() > 32500
            || !self
                .get(id)
                .is_some_and(|e| !e.removed && e.type_id == EntityTypeId::COMMAND_BLOCK_MINECART)
        {
            return false;
        }
        self.vehicles.entry(id).or_default().command =
            (!command.is_empty()).then_some((command, track_output));
        true
    }

    pub fn cart_command(&self, id: i32) -> Option<(&str, bool)> {
        let (command, track) = self.vehicles.get(&id)?.command.as_ref()?;
        Some((command, *track))
    }

    /// Rider packets update intent. Apply it only once per authoritative tick.
    pub fn boat_input(
        &mut self,
        id: i32,
        rider: i32,
        input: RiderVehicleInput,
        paddles: Option<(bool, bool)>,
    ) -> bool {
        let Some(e) = self.get_mut(id) else {
            return false;
        };
        if e.passenger_ids.first() != Some(&rider) {
            return false;
        }
        let EntityKindState::Boat(b) = &mut e.kind else {
            return false;
        };
        if let Some((l, r)) = paddles {
            b.paddle_left = l;
            b.paddle_right = r;
            e.data.set_boat_paddles(l, r);
        } else {
            self.vehicles.entry(id).or_default().input = Some(input);
        }
        true
    }

    pub(super) fn tick_cart_variant(
        &mut self,
        idx: usize,
        world: &dyn WorldAccess,
        events: &mut dyn EntityWorldAccess,
    ) {
        let cart = &self.entities[idx];
        let EntityKindState::Minecart(mc) = &cart.kind else {
            return;
        };
        let (id, pos, dim) = (cart.id, cart.pos, cart.dimension);
        let state = self.vehicles.entry(id).or_default();
        state.activation_delay = state.activation_delay.saturating_sub(1);
        if let Some((rail, block, "activator_rail")) = find_rail_pos(world, pos) {
            let powered = get_property(block, "powered") == Some("true");
            match mc.kind {
                MinecartKind::Hopper => state.hopper_disabled = powered,
                MinecartKind::CommandBlock if powered && state.activation_delay == 0 => {
                    state.activation_delay = 4;
                    events.activate_command_minecart(id, rail);
                }
                _ => {}
            }
        }
        match mc.kind {
            MinecartKind::Hopper if !state.hopper_disabled => {
                let Some((item_index, item)) =
                    self.entities.iter().enumerate().find_map(|(i, e)| {
                        if let EntityKindState::Item(item) = e.kind
                            && !e.removed
                            && e.dimension == dim
                            && item.count > 0
                            && (e.pos[0] - pos[0]).abs() < 0.75
                            && (e.pos[2] - pos[2]).abs() < 0.75
                            && (-0.25..1.5).contains(&(e.pos[1] - pos[1]))
                            && !self.protected_items.contains(&e.id)
                        {
                            Some((i, item))
                        } else {
                            None
                        }
                    })
                else {
                    return;
                };
                let EntityKindState::Minecart(cart) = &mut self.entities[idx].kind else {
                    return;
                };
                let Some(slots) = cart.chest_slots.as_mut() else {
                    return;
                };
                let mut left = item.count;
                for (slot, protected) in slots.iter_mut().zip(state.protected_slots) {
                    if protected || slot.is_some_and(|(it, _)| it != item.item) {
                        continue;
                    }
                    let (_, count) = slot.get_or_insert((item.item, 0));
                    let moved = left.min(items::max_stack_size(item.item).saturating_sub(*count));
                    *count += moved;
                    left -= moved;
                    if left == 0 {
                        break;
                    }
                }
                if let EntityKindState::Item(stack) = &mut self.entities[item_index].kind {
                    stack.count = left;
                }
                if left == 0 {
                    self.entities[item_index].removed = true;
                }
            }
            MinecartKind::Spawner => {
                if !self.entities.iter().any(|e| {
                    e.dimension == dim
                        && e.type_id == EntityTypeId::PLAYER
                        && e.is_alive()
                        && distance_sq(e.pos, pos) <= 256.0
                }) {
                    return;
                }
                if state.spawner_delay > 0 {
                    state.spawner_delay -= 1;
                    return;
                }
                let seed = splitmix64_local(world.world_tick() ^ id as u64);
                state.spawner_delay = 200 + (seed % 600) as u16;
                // Default spawner payload is a pig. Never create a mob inside a block.
                let mut nearby = self
                    .entities
                    .iter()
                    .filter(|e| {
                        !e.removed
                            && e.type_id == EntityTypeId::PIG
                            && distance_sq(e.pos, pos) < 81.0
                    })
                    .count();
                for i in 0..4 {
                    if nearby >= 6 {
                        break;
                    }
                    let roll = splitmix64_local(seed.wrapping_add(i));
                    let at = [
                        pos[0] + (roll % 9) as f64 - 4.0,
                        pos[1],
                        pos[2] + ((roll >> 8) % 9) as f64 - 4.0,
                    ];
                    let bounds = EntityAabb::from_pos_size(at, 0.9, 0.9);
                    let mut shapes = Vec::new();
                    if collect_block_colliders(world, &bounds, &mut shapes)
                        && shapes.is_empty()
                        && !self
                            .entities
                            .iter()
                            .any(|e| !e.removed && e.aabb().intersects(&bounds))
                        && self.spawn_entity(EntityTypeId::PIG, dim, at).is_ok()
                    {
                        nearby += 1;
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn boat_control(
        e: &mut EntityInstance,
        state: &mut VehicleState,
        status: BoatStatus,
    ) -> bool {
        let EntityKindState::Boat(b) = &mut e.kind else {
            return false;
        };
        if matches!(
            status,
            BoatStatus::UnderWater | BoatStatus::UnderFlowingWater
        ) {
            state.submerged = state.submerged.saturating_add(1);
        } else {
            state.submerged = 0;
        }
        if e.passenger_ids.is_empty() || state.submerged >= 60 {
            state.input = None;
            b.paddle_left = false;
            b.paddle_right = false;
            e.data.set_boat_paddles(false, false);
            return state.submerged >= 60;
        }
        let input = state.input.unwrap_or(RiderVehicleInput {
            left: b.paddle_left && !b.paddle_right,
            right: b.paddle_right && !b.paddle_left,
            forward: b.paddle_right && b.paddle_left,
            ..Default::default()
        });
        apply_boat_thrust(e, input);
        false
    }
}

fn distance_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

pub(crate) fn apply_boat_thrust(e: &mut EntityInstance, input: RiderVehicleInput) {
    let EntityKindState::Boat(b) = &mut e.kind else {
        return;
    };
    b.delta_rotation += f32::from(i8::from(input.right) - i8::from(input.left));
    e.yaw = (e.yaw + b.delta_rotation).rem_euclid(360.0);
    let accel = if input.forward {
        0.04
    } else if input.backward {
        -0.005
    } else if input.left != input.right {
        0.005
    } else {
        0.0
    };
    let yaw = f64::from(e.yaw).to_radians();
    e.vel[0] -= yaw.sin() * accel;
    e.vel[2] += yaw.cos() * accel;
}

/// Follow successive rail segments and spend the tick's distance budget at
/// each exit, including bends and gradients. At 1000 blocks/s, even diagonal
/// half-block segments fit in the 80 iteration limit.
pub(super) struct NewMinecartBehavior;
impl NewMinecartBehavior {
    pub(super) fn travel(
        e: &mut EntityInstance,
        world: &mut dyn WorldAccess,
        hard: &[HardCollider],
        limit: f64,
    ) -> bool {
        let mut remaining = 0.0;
        let mut eject = false;
        let mut speed = e.vel[0].hypot(e.vel[2]).min(limit);
        let mut last = None;
        let (w, h) = e.dimensions();
        e.fall_distance = 0.0;
        e.on_ground = true;
        e.horizontal_collision = false;
        for _ in 0..80 {
            let Some((rail, block, name)) = find_rail_pos(world, e.pos) else {
                break;
            };
            if last == Some(rail) {
                break;
            }
            let first = last.is_none();
            last = Some(rail);
            let shape = get_property(block, "shape").unwrap_or("north_south");
            let (a, b) = rail_exits(shape);
            let slope = a[1] != b[1];
            let point = |exit: [i32; 3]| {
                [
                    f64::from(rail.x) + 0.5 + f64::from(exit[0]) * 0.5,
                    f64::from(rail.y) + 0.1 + f64::from(exit[1] + i32::from(slope)),
                    f64::from(rail.z) + 0.5 + f64::from(exit[2]) * 0.5,
                ]
            };
            let (mut from, mut to) = (point(a), point(b));
            let dot = e.vel[0] * (to[0] - from[0]) + e.vel[2] * (to[2] - from[2]);
            if dot < 0.0 || (dot == 0.0 && from[1] < to[1]) {
                std::mem::swap(&mut from, &mut to);
            }
            let powered = get_property(block, "powered") == Some("true");
            match name {
                "powered_rail" if powered => {
                    if speed > 0.01 {
                        speed = (speed + 0.06).min(limit);
                    } else {
                        for exit in [a, b] {
                            let adjacent = BlockPos {
                                x: rail.x + exit[0],
                                y: rail.y,
                                z: rail.z + exit[2],
                            };
                            if world.get_block(adjacent).is_ok_and(blocks_motion) {
                                if point(exit) == to {
                                    std::mem::swap(&mut from, &mut to);
                                }
                                speed = 0.02;
                                break;
                            }
                        }
                    }
                }
                "powered_rail" => speed = if speed < 0.03 { 0.0 } else { speed * 0.5 },
                "detector_rail" if !powered => {
                    if let Some(on) = with_property(block, "powered", "true") {
                        let _ = world.set_block(rail, on);
                        world.schedule_block_tick(rail, 20, 0);
                    }
                }
                "activator_rail" if powered => {
                    if let EntityKindState::Minecart(mc) = &mut e.kind {
                        match mc.kind {
                            MinecartKind::Tnt if mc.tnt_fuse < 0 => mc.tnt_fuse = 80,
                            MinecartKind::Rideable => eject = true,
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            if slope {
                speed += (from[1] - to[1]) * if e.in_water { 0.0078125 } else { 0.04 };
                if speed < 0.0 {
                    speed = -speed;
                    std::mem::swap(&mut from, &mut to);
                }
            }
            speed = speed.min(limit);
            if first {
                remaining = speed;
            }
            let len = (to[0] - from[0]).hypot(to[2] - from[2]);
            let dir = [
                (to[0] - from[0]) / len,
                (to[1] - from[1]) / len,
                (to[2] - from[2]) / len,
            ];
            let along =
                ((e.pos[0] - from[0]) * dir[0] + (e.pos[2] - from[2]) * dir[2]).clamp(0.0, len);
            e.pos = std::array::from_fn(|i| from[i] + dir[i] * along);
            let step = remaining.min(len - along);
            let delta = dir.map(|v| v * step);
            let (next, _, _, blocked, vertical) =
                move_with_collision(e.pos, delta, w, h, 0.0, world, Some((e, hard)));
            e.pos = next;
            e.yaw = (-dir[0]).atan2(dir[2]).to_degrees() as f32;
            e.pitch = (-dir[1].atan().to_degrees()) as f32;
            if blocked || vertical {
                e.horizontal_collision = true;
                speed = 0.0;
            }
            e.vel = dir.map(|v| v * speed);
            remaining -= step;
            if remaining < 1e-7 || speed == 0.0 {
                break;
            }
            // Cross the boundary even when exiting toward negative coordinates.
            for i in [0, 2] {
                e.pos[i] += dir[i] * 1e-6;
            }
        }
        let drag = if e.passenger_ids.is_empty() {
            0.96
        } else {
            0.997
        };
        for v in &mut e.vel {
            *v *= if e.in_water { drag * 0.95 } else { drag };
        }
        eject
    }
}
