use super::*;
use combat_effects::TridentOutcome;

pub(super) fn set_enchantments(projectile: &mut ProjectileState, stack: &RuntimeItemStack) {
    // Channeling is tested against the weather at impact, not at release.
    for (id, level) in stack.enchantments() {
        match id {
            EnchantmentId::IMPALING => projectile.impaling = level,
            EnchantmentId::CHANNELING => projectile.channeling = level > 0,
            EnchantmentId::LOYALTY => projectile.loyalty = level,
            _ => {}
        }
    }
}

impl WorldRuntime {
    // Sweep the spinning player's 0.6-block box along accepted movement.
    // The launch stack determines damage even after a hotbar change.
    pub(super) fn check_spin_impact(&mut self, uuid: [u8; 16], start: [f64; 3]) {
        let Some(p) = self.players.get(&uuid) else {
            return;
        };
        if p.riptide_ticks == 0 || p.riptide_stack.is_none() || p.spectator || p.health <= 0.0 {
            return;
        }
        let dim = p.dimension;
        let owner = p.entity_id;
        let target = self
            .dim_runtime(dim)
            .entities
            .entities()
            .iter()
            .filter(|e| e.id != owner && e.max_health > 0.0 && e.is_alive())
            .filter(|e| {
                e.type_id != EntityTypeId::PLAYER
                    || (self.gamerules.rule_bool("pvp")
                        && self.players.values().any(|other| {
                            other.entity_id == e.id
                                && other.dimension == dim
                                && !other.creative
                                && !other.spectator
                        }))
            })
            .filter_map(|e| {
                let mut bounds = e.aabb();
                bounds.min[0] -= 0.3;
                bounds.min[1] -= 0.6;
                bounds.min[2] -= 0.3;
                bounds.max[0] += 0.3;
                bounds.max[2] += 0.3;
                ironleaf_sim::entities::ray_intersect_aabb(start, p.position, &bounds)
                    .map(|t| (t, e.id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, id)) = target
            && self
                .attack_entity_inner(uuid, id, None, true)
                .unwrap_or(false)
            && let Some(p) = self.players.get_mut(&uuid)
        {
            p.riptide_ticks = 0;
            p.riptide_stack = None;
            p.pose = resolve_player_pose(p.sleeping, p.fall_flying, p.crouching, false);
            p.eye_height = eye_height_for_pose(p.pose);
            p.velocity = p.velocity.map(|v| -0.2 * v);
            self.pending_events.push(RuntimeEvent::PlayerImpulse {
                player_uuid: uuid,
                velocity: p.velocity,
            });
            self.sync_player_entity_metadata(uuid);
        }
    }

    fn raining_at(&self, dim: DimensionId, pos: [f64; 3]) -> bool {
        if dim != DimensionId::Overworld || !self.weather.is_raining() {
            return false;
        }
        let feet = BlockPos {
            x: pos[0].floor() as i32,
            y: pos[1].floor() as i32,
            z: pos[2].floor() as i32,
        };
        let state = self.dimensions.dimension(dim);
        if state
            .biome_at(feet)
            .and_then(ironleaf_world::vanilla_biomes::biome_meta)
            .is_some_and(|b| !b.has_precipitation || b.temperature < 0.15)
        {
            return false;
        }
        dim.geometry().contains_y(feet.y)
            && (feet.y + 1..dim.geometry().max_y()).all(|y| {
                self.get_block(dim, BlockPos { y, ..feet })
                    .is_ok_and(|b| blocks::is_air(b) || blocks::propagates_skylight(b))
            })
    }

    pub fn release_trident(&mut self, uuid: [u8; 16], slot: usize, ticks: u32) -> bool {
        self.try_release_trident(uuid, slot, ticks).unwrap_or(false)
    }

    /// Transfer a single stack only once a projectile can be allocated.
    fn try_release_trident(
        &mut self,
        uuid: [u8; 16],
        slot: usize,
        ticks: u32,
    ) -> Result<bool, WorldRuntimeError> {
        let player = self
            .players
            .get(&uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        if player.riptide_ticks > 0
            || player.spectator
            || player.health <= 0.0
            || (slot != 40 && slot != usize::from(player.selected_slot))
        {
            return Ok(false);
        }
        let Some(mut stack) = player.slots.get(slot).cloned().flatten() else {
            return Ok(false);
        };
        if items::item_name(stack.item) != Some("trident")
            || stack.count != 1
            || stack.damage.saturating_add(1) >= stack.max_damage()
        {
            return Ok(false);
        }
        let (dim, owner, pos, creative) = (
            player.dimension,
            player.entity_id,
            player.position,
            player.creative,
        );
        let wet = self.is_in_water_at(dim, pos, owner) || self.raining_at(dim, pos);
        let enchants = stack.enchantments();
        let action =
            combat_effects::trident_action(ticks, wet, self.weather.is_thundering(), &enchants);
        if matches!(
            action,
            TridentOutcome::NotReady | TridentOutcome::RiptideRequiresWater
        ) {
            return Ok(false);
        }
        let yaw = f64::from(player.yaw).to_radians();
        let pitch = f64::from(player.pitch).to_radians();
        let look = [
            -yaw.sin() * pitch.cos(),
            -pitch.sin(),
            yaw.cos() * pitch.cos(),
        ];
        let unbreaking = enchants
            .iter()
            .find(|pair| pair.0 == EnchantmentId::UNBREAKING)
            .map_or(0, |pair| pair.1);
        let next = mob_behaviors::splitmix64(self.rng_seed);
        if !creative
            && should_consume_durability(false, unbreaking, (next >> 40) as f32 / 16777216.0)
        {
            stack.damage += 1;
        }
        match action {
            TridentOutcome::RiptideLaunch {
                speed,
                riptide_ticks,
            } => {
                let p = self
                    .players
                    .get_mut(&uuid)
                    .ok_or(WorldRuntimeError::PlayerNotFound)?;
                p.riptide_stack = Some(stack.clone());
                p.slots[slot] = Some(stack);
                for (v, dir) in p.velocity.iter_mut().zip(look) {
                    *v += dir * f64::from(speed);
                }
                p.riptide_ticks = riptide_ticks;
                p.pose = EntityPose::SpinAttack;
                p.eye_height = eye_height_for_pose(p.pose);
                p.fall_distance = 0.0;
                p.on_ground = false;
                self.pending_events.push(RuntimeEvent::PlayerImpulse {
                    player_uuid: uuid,
                    velocity: p.velocity,
                });
            }
            TridentOutcome::Throw { base_damage, .. } => {
                let eye_height = player.eye_height;
                let rt = self.dim_runtime_mut(dim);
                let id = rt.entities.spawn_entity(
                    EntityTypeId::TRIDENT,
                    dim,
                    [pos[0], pos[1] + f64::from(eye_height) - 0.1, pos[2]],
                )?;
                if let Some(ent) = rt.entities.get_mut(id)
                    && let EntityKindState::Projectile(proj) = &mut ent.kind
                {
                    ent.vel = look.map(|v| v * 2.5);
                    proj.owner_id = Some(owner);
                    proj.base_damage = base_damage.into();
                    proj.pickup_allowed = !creative;
                    set_enchantments(proj, &stack);
                }
                rt.dropped_stacks.insert(id, stack);
                if !creative && let Some(p) = self.players.get_mut(&uuid) {
                    p.slots[slot] = None;
                }
                self.pending_events.push(RuntimeEvent::EntitySpawned {
                    dimension: dim,
                    entity_id: id,
                });
            }
            _ => return Ok(false),
        }
        self.rng_seed = next;
        self.pending_events
            .push(RuntimeEvent::PlayerInventoryChanged { player_uuid: uuid });
        Ok(true)
    }
}

// Route the original stack back through normal item pickup, preserving its
// damage, name and enchantments. Creative throws must never mint an item.
pub(super) fn recover_landed(
    entities: &mut EntityShardManager,
    stacks: &mut BTreeMap<i32, RuntimeItemStack>,
) {
    let landed: Vec<_> = entities
        .entities()
        .iter()
        .filter_map(|e| {
            let EntityKindState::Projectile(p) = &e.kind else {
                return None;
            };
            if e.removed
                || p.kind != ProjectileKind::Trident
                || !p.in_ground
                || !stacks.contains_key(&e.id)
            {
                return None;
            }
            // The simulation flies Loyalty tridents home and queues their return.
            (p.loyalty == 0).then_some((e.id, e.dimension, e.pos, p.pickup_allowed))
        })
        .collect();
    for (id, dim, pos, pickup) in landed {
        let Some(stack) = stacks.remove(&id) else {
            continue;
        };
        entities.remove_entity(id);
        if pickup
            && let Ok(new_id) = entities.spawn_entity(EntityTypeId::ITEM, dim, pos)
            && let Some(ent) = entities.get_mut(new_id)
        {
            ent.kind = EntityKindState::Item(ironleaf_sim::entities::ItemEntityState {
                item: stack.item,
                count: 1,
                pickup_delay: 7,
            });
            ent.data.set(
                data_idx::ITEM_STACK,
                EntityDataValue::ItemStack {
                    item: Some(stack.item),
                    count: 1,
                },
            );
            stacks.insert(new_id, stack);
        }
    }
}
