use super::*;

#[derive(Clone, Debug)]
pub(super) struct EyeFlight {
    target: [f64; 3],
    survives: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct BulletFlight {
    direction: [f64; 3],
    remaining: u8,
}

impl EntityShardManager {
    pub fn signal_eye(&mut self, id: i32, target: BlockPos, seed: u64) -> bool {
        let Some(e) = self.get_mut(id) else {
            return false;
        };
        if e.type_id != EntityTypeId::EYE_OF_ENDER {
            return false;
        }
        let dx = f64::from(target.x) - e.pos[0];
        let dz = f64::from(target.z) - e.pos[2];
        let dist = dx.hypot(dz);
        let dest = if dist > 12.0 {
            [
                e.pos[0] + 12.0 * dx / dist,
                e.pos[1] + 8.0,
                e.pos[2] + 12.0 * dz / dist,
            ]
        } else {
            [
                f64::from(target.x),
                f64::from(target.y),
                f64::from(target.z),
            ]
        };
        e.no_gravity = true;
        e.age_ticks = 0;
        self.eyes.insert(
            id,
            EyeFlight {
                target: dest,
                survives: !splitmix64_local(seed).is_multiple_of(5),
            },
        );
        true
    }

    pub(super) fn step_eye(&mut self, idx: usize, events: &mut dyn EntityWorldAccess) {
        let e = &mut self.entities[idx];
        e.age_ticks = e.age_ticks.saturating_add(1);
        for a in 0..3 {
            e.pos[a] += e.vel[a];
        }
        if let Some(f) = self.eyes.get(&e.id) {
            let dx = f.target[0] - e.pos[0];
            let dz = f.target[2] - e.pos[2];
            let dist = dx.hypot(dz);
            let mut speed = e.vel[0].hypot(e.vel[2]);
            speed += (dist - speed) * 0.0025;
            if dist < 1.0 {
                speed *= 0.8;
                e.vel[1] *= 0.8;
            }
            e.vel[0] = dx * speed / dist.max(1e-8);
            e.vel[2] = dz * speed / dist.max(1e-8);
            e.vel[1] += ((f.target[1] - e.pos[1]).signum() - e.vel[1]) * 0.015;
            update_projectile_rotation(e);
        }
        if e.age_ticks > 80 {
            e.removed = true;
            if self.eyes.get(&e.id).is_some_and(|f| f.survives)
                && let Some(item) = items::item_from_name("ender_eye")
            {
                let _ = events.spawn_item(e.pos, item, 1);
            } else {
                let [x, y, z] = e.pos.map(|v| v.floor() as i32);
                events.emit_level_event(BlockPos { x, y, z }, 2003, 0);
            }
        }
    }

    pub(super) fn steer_bullet(
        &mut self,
        idx: usize,
        world: &dyn WorldAccess,
        target: Option<i32>,
    ) {
        let e = &self.entities[idx];
        let dest = target
            .and_then(|id| self.get(id))
            .filter(|t| t.dimension == e.dimension && t.is_alive())
            .map(|t| [t.pos[0], t.pos[1] + t.dimensions().1 * 0.5, t.pos[2]]);
        let e = &mut self.entities[idx];
        let Some(goal) = dest else {
            e.vel[1] -= 0.04;
            return;
        };
        let flight = self.bullets.entry(e.id).or_default();
        let delta: [f64; 3] = std::array::from_fn(|a| goal[a] - e.pos[a]);
        let clear = |axis: usize, dir: f64| {
            let mut probe = e.pos;
            probe[axis] += dir.signum();
            let [x, y, z] = probe.map(|v| v.floor() as i32);
            world
                .get_block(BlockPos { x, y, z })
                .is_ok_and(|s| !blocks_motion(s))
        };
        let previous = flight.direction.iter().position(|v| *v != 0.0);
        if flight.remaining == 0
            || previous.is_some_and(|a| {
                !clear(a, flight.direction[a]) || delta[a] * flight.direction[a] <= 0.0
            })
        {
            let seed = splitmix64_local(e.age_ticks as u64 ^ e.id as u64);
            let mut options = Vec::new();
            for (a, &offset) in delta.iter().enumerate() {
                if previous != Some(a) && offset.abs() > 0.25 && clear(a, offset) {
                    options.push((a, offset.signum()));
                }
            }
            if options.is_empty() {
                for a in 0..3 {
                    for sign in [-1.0, 1.0] {
                        if clear(a, sign) {
                            options.push((a, sign));
                        }
                    }
                }
            }
            flight.direction = [0.0; 3];
            if let Some(&(axis, sign)) = options.get(seed as usize % options.len().max(1)) {
                flight.direction[axis] = sign * 0.15;
            }
            flight.remaining = 10 + 10 * ((seed >> 8) % 5) as u8;
        }
        flight.remaining -= 1;
        for a in 0..3 {
            flight.direction[a] = (flight.direction[a] * 1.025).clamp(-1.0, 1.0);
            e.vel[a] += (flight.direction[a] - e.vel[a]) * 0.2;
        }
    }

    /// Embedded arrows stay fixed. Returning tridents ignore block clipping
    /// and cannot deal a second hit on the way back.
    pub(super) fn tick_embedded_or_returning(&mut self, idx: usize) -> bool {
        let e = &self.entities[idx];
        let EntityKindState::Projectile(p) = &e.kind else {
            return false;
        };
        let trident = p.kind == ProjectileKind::Trident;
        let loyalty = if trident { p.loyalty.min(3) } else { 0 };
        let returning = loyalty > 0 && self.pierced_entities.contains_key(&e.id);
        if !p.in_ground && !returning {
            return false;
        }
        let pickup = p.pickup_allowed;
        let owner = p
            .owner_id
            .and_then(|id| self.get(id))
            .filter(|o| o.is_alive() && o.dimension == e.dimension)
            .map(|o| (o.id, o.eye_pos()));
        let e = &mut self.entities[idx];
        e.age_ticks = e.age_ticks.saturating_add(1);
        if let EntityKindState::Projectile(p) = &mut e.kind {
            p.shake_ticks = p.shake_ticks.saturating_sub(1);
            if p.shake_ticks > 0 {
                return true;
            }
        }
        if let Some((id, target)) = owner {
            let delta: [f64; 3] = std::array::from_fn(|a| target[a] - e.pos[a]);
            let dist = delta[0].hypot(delta[1]).hypot(delta[2]);
            if dist <= 1.8 && trident {
                if pickup {
                    self.returned_tridents.push((e.id, id, e.pos));
                }
                e.removed = true;
                return true;
            }
            if loyalty > 0 {
                let level = f64::from(loyalty);
                e.pos[1] += delta[1] * level * 0.015;
                for (a, d) in delta.into_iter().enumerate() {
                    e.vel[a] = e.vel[a] * 0.95 + d / dist * level * 0.05;
                    e.pos[a] += e.vel[a];
                }
                update_projectile_rotation(e);
                return true;
            }
        } else if trident && loyalty > 0 {
            if pickup {
                self.returned_tridents.push((e.id, -1, e.pos));
            }
            e.removed = true;
            return true;
        }
        e.removed = e.age_ticks >= 1200;
        true
    }

    pub fn take_returned_tridents(&mut self) -> Vec<(i32, i32, [f64; 3])> {
        std::mem::take(&mut self.returned_tridents)
    }
    pub fn take_pearl_teleports(&mut self) -> Vec<(i32, [f64; 3])> {
        std::mem::take(&mut self.pearl_teleports)
    }
}
