//! Local encounters in resident chunks. No chunk generation is initiated
//! to look for villages, patrol destinations or participants.
use super::*;

type Location = (DimensionId, BlockPos);
type PlayerId = [u8; 16];
#[derive(Default)]
pub(super) struct Encounters {
    trials: BTreeMap<Location, Trial>,
    vaults: BTreeMap<Location, BTreeSet<PlayerId>>,
    raids: BTreeMap<BlockPos, Raid>,
}
enum Trial {
    Active {
        mobs: Vec<i32>,
        ominous: bool,
        started: u64,
    },
    Cooldown(u64),
}
struct Raid {
    waves_left: u8,
    mobs: Vec<i32>,
    next_wave: u64,
    deadline: u64,
}
fn near(point: [f64; 3], pos: BlockPos, radius: f64) -> bool {
    (point[0] - f64::from(pos.x) - 0.5).powi(2)
        + (point[1] - f64::from(pos.y) - 0.5).powi(2)
        + (point[2] - f64::from(pos.z) - 0.5).powi(2)
        <= radius * radius
}
impl WorldRuntime {
    pub(super) fn remove_encounter(&mut self, dim: DimensionId, pos: BlockPos) {
        self.encounters.trials.remove(&(dim, pos));
        self.encounters.vaults.remove(&(dim, pos));
        if dim == DimensionId::Overworld {
            self.encounters.raids.remove(&pos);
        }
    }
    pub(super) fn unlock_vault(
        &mut self,
        uuid: PlayerId,
        dim: DimensionId,
        pos: BlockPos,
        slot: usize,
        state: VanillaBlockState,
    ) -> Result<bool, WorldRuntimeError> {
        let ominous = get_property(state, "ominous") == Some("true");
        let (key, table) = if ominous {
            ("ominous_trial_key", "chests/trial_chambers/reward_ominous")
        } else {
            ("trial_key", "chests/trial_chambers/reward")
        };
        let p = self
            .players
            .get(&uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        let creative = p.creative;
        if p.slots
            .get(slot)
            .and_then(Option::as_ref)
            .and_then(|s| items::item_name(s.item))
            != Some(key)
        {
            return Ok(false);
        }
        let location = (dim, pos);
        if let Some(players) = self.encounters.vaults.get(&location) {
            if players.contains(&uuid) || players.len() >= 128 {
                return Ok(false);
            }
        } else if self.encounters.vaults.len() >= 256 {
            return Ok(false);
        }
        let mut rng = SplitMixLootRng::new(
            self.rng_seed ^ self.world_tick ^ (pos.x as u64).rotate_left(18) ^ pos.z as u64,
        );
        let drops = evaluate_loot_table_by_name(table, &LootContext::default(), &mut rng)
            .unwrap_or_default();
        if drops.is_empty() {
            return Ok(false);
        }
        let p = self
            .players
            .get_mut(&uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        // Reserve all inventory space before charging the key or recording the claim.
        let before = p.slots.clone();
        for drop in drops.iter().take(32) {
            if p.give_stack(runtime_stack_from_loot_drop(drop)).is_some() {
                p.slots = before;
                return Ok(false);
            }
        }
        if !creative {
            self.consume_player_slot_one(uuid, slot);
        } else {
            self.pending_events
                .push(RuntimeEvent::PlayerInventoryChanged { player_uuid: uuid });
        }
        self.encounters
            .vaults
            .entry(location)
            .or_default()
            .insert(uuid);
        Ok(true)
    }
    fn participants(&self, dim: DimensionId, pos: BlockPos, range: f64) -> Vec<PlayerId> {
        self.players
            .iter()
            .filter(|(_, p)| {
                p.dimension == dim
                    && !p.spectator
                    && !p.creative
                    && p.health > 0.
                    && near(p.position, pos, range)
            })
            .map(|(&id, _)| id)
            .collect()
    }
    fn sites(&self, dim: DimensionId, kind: &str) -> Vec<BlockPos> {
        let Some(id) = blocks::block_entity_type_from_name(kind) else {
            return Vec::new();
        };
        let store = self.dimensions.dimension(dim).store();
        self.dim_runtime(dim)
            .block_entities
            .iter()
            .filter(|(p, be)| {
                be.be_type == id
                    && store.is_loaded(ironleaf_world::chunk_position(**p))
                    && self.get_block(dim, **p).ok().and_then(block_name) == Some(kind)
            })
            .map(|(&pos, _)| pos)
            .take(64)
            .collect()
    }
    fn spawn_group(
        &mut self,
        dim: DimensionId,
        center: BlockPos,
        kind: EntityTypeId,
        count: usize,
        radius: i32,
    ) -> Vec<i32> {
        let mut group = Vec::new();
        for (dx, dz) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, -1),
            (-1, 1),
            (-1, -1),
            (1, 1),
        ] {
            if group.len() >= count {
                break;
            }
            let x = center.x.saturating_add(dx * radius);
            let z = center.z.saturating_add(dz * radius);
            let chunk = ChunkPos {
                x: x.div_euclid(16),
                z: z.div_euclid(16),
            };
            if !self.dimensions.dimension(dim).store().is_loaded(chunk) {
                continue;
            }
            for y in (center.y.saturating_sub(4)..=center.y.saturating_add(4)).rev() {
                let free = |dy| {
                    self.get_block(dim, BlockPos { x, y: y + dy, z })
                        .is_ok_and(blocks::is_air)
                };
                if free(0)
                    && free(1)
                    && self
                        .get_block(dim, BlockPos { x, y: y - 1, z })
                        .is_ok_and(blocks::is_solid)
                {
                    if let Ok(id) =
                        self.spawn_mob(dim, kind, [x as f64 + 0.5, y as f64, z as f64 + 0.5])
                    {
                        group.push(id);
                    }
                    break;
                }
            }
        }
        group
    }
    fn mark_trial(&mut self, dim: DimensionId, pos: BlockPos, phase: &str, ominous: bool) {
        if let Ok(old) = self.get_block(dim, pos)
            && let Some(new) = with_property(old, "trial_spawner_state", phase)
            && let Some(new) = with_property(new, "ominous", if ominous { "true" } else { "false" })
            && old != new
        {
            let _ = self.set_block(dim, pos, new);
        }
    }
    fn trial_tick(&mut self, dim: DimensionId, pos: BlockPos) {
        let location = (dim, pos);
        let now = self.world_tick;
        match self.encounters.trials.get(&location) {
            Some(Trial::Cooldown(end)) => {
                if now >= *end {
                    self.encounters.trials.remove(&location);
                    self.mark_trial(dim, pos, "waiting_for_players", false);
                }
            }
            Some(Trial::Active {
                mobs,
                ominous,
                started,
            }) => {
                let expired = now.saturating_sub(*started) >= 12_000;
                if !expired
                    && mobs.iter().any(|&id| {
                        self.dim_runtime(dim)
                            .entities
                            .get(id)
                            .is_some_and(EntityInstance::is_alive)
                    })
                {
                    return;
                }
                let ominous = *ominous;
                if !expired
                    && let Some(key) = items::item_from_name(if ominous {
                        "ominous_trial_key"
                    } else {
                        "trial_key"
                    })
                {
                    let _ = self.spawn_item_entity(
                        dim,
                        [pos.x as f64 + 0.5, pos.y as f64 + 1.25, pos.z as f64 + 0.5],
                        key,
                        1,
                    );
                }
                self.encounters
                    .trials
                    .insert(location, Trial::Cooldown(now.saturating_add(36_000)));
                self.mark_trial(dim, pos, "cooldown", ominous);
            }
            None => {
                if self.encounters.trials.len() >= 64 {
                    return;
                }
                let participants = self.participants(dim, pos, 14.);
                if participants.is_empty() {
                    return;
                }
                let mut ominous = false;
                for uuid in &participants {
                    if let Some(p) = self.players.get_mut(uuid) {
                        if p.effects.try_trigger_bad_omen(false, true).is_some() {
                            self.pending_events
                                .push(RuntimeEvent::PlayerEffectsChanged { player_uuid: *uuid });
                        }
                        ominous |= p.effects.has(EffectId::TRIAL_OMEN);
                    }
                }
                let kind = if ominous {
                    EntityTypeId::BREEZE
                } else {
                    EntityTypeId::ZOMBIE
                };
                let mobs = self.spawn_group(dim, pos, kind, (participants.len() + 1).min(6), 2);
                if !mobs.is_empty() {
                    self.encounters.trials.insert(
                        location,
                        Trial::Active {
                            mobs,
                            ominous,
                            started: now,
                        },
                    );
                    self.mark_trial(dim, pos, "active", ominous);
                }
            }
        }
    }
    fn village_tick(&mut self, pos: BlockPos) {
        let dim = DimensionId::Overworld;
        let now = self.world_tick;
        if !self
            .overworld
            .entities
            .entities()
            .iter()
            .any(|e| e.type_id == EntityTypeId::VILLAGER && e.is_alive() && near(e.pos, pos, 48.))
        {
            self.encounters.raids.remove(&pos);
            return;
        }
        if let Some(mut raid) = self.encounters.raids.remove(&pos) {
            if now >= raid.deadline {
                return;
            }
            raid.mobs.retain(|&id| {
                self.overworld
                    .entities
                    .get(id)
                    .is_some_and(EntityInstance::is_alive)
            });
            if raid.mobs.is_empty() && now >= raid.next_wave {
                if raid.waves_left == 0 {
                    for uuid in self.participants(dim, pos, 64.) {
                        let _ = self.apply_status_effect_by_name(
                            uuid,
                            "hero_of_the_village",
                            48_000,
                            0,
                            false,
                            true,
                        );
                    }
                    return;
                }
                let kind = if raid.waves_left % 2 == 0 {
                    EntityTypeId::VINDICATOR
                } else {
                    EntityTypeId::PILLAGER
                };
                raid.mobs = self.spawn_group(dim, pos, kind, 3, 16);
                if !raid.mobs.is_empty() {
                    raid.waves_left -= 1;
                }
                raid.next_wave = now.saturating_add(100);
            }
            self.encounters.raids.insert(pos, raid);
        } else if self.encounters.raids.len() < 8 {
            for uuid in self.participants(dim, pos, 32.) {
                let Some(p) = self.players.get_mut(&uuid) else {
                    continue;
                };
                if p.effects.try_trigger_bad_omen(true, false).is_some() {
                    self.pending_events
                        .push(RuntimeEvent::PlayerEffectsChanged { player_uuid: uuid });
                }
                if let Some(omen) = p.effects.get(EffectId::RAID_OMEN)
                    && omen.duration <= 20
                {
                    p.effects.remove(EffectId::RAID_OMEN);
                    self.pending_events
                        .push(RuntimeEvent::PlayerEffectsChanged { player_uuid: uuid });
                    self.encounters.raids.insert(
                        pos,
                        Raid {
                            waves_left: match self.difficulty {
                                1 => 3,
                                2 => 5,
                                _ => 7,
                            },
                            mobs: Vec::new(),
                            next_wave: now.saturating_add(100),
                            deadline: now.saturating_add(48_000),
                        },
                    );
                    break;
                }
            }
        }
    }
    pub(super) fn tick_encounters(&mut self) {
        if self.difficulty == 0 || !self.rule_bool("spawn_monsters") {
            return;
        }
        if self.rule_bool("spawner_blocks_work") {
            for dim in [
                DimensionId::Overworld,
                DimensionId::Nether,
                DimensionId::End,
            ] {
                for pos in self.sites(dim, "trial_spawner") {
                    self.trial_tick(dim, pos);
                }
            }
        }
        if self.rule_bool("raids") {
            for pos in self.sites(DimensionId::Overworld, "bell") {
                self.village_tick(pos);
            }
        } else {
            self.encounters.raids.clear();
        }
        if self.rule_bool("spawn_mobs")
            && self.rule_bool("spawn_patrols")
            && self.world_tick >= 120_000
            && self.world_tick.is_multiple_of(12_000)
            && self.day_time % 24_000 < 12_000
            && let Some(p) = self.players.values().find(|p| {
                p.dimension == DimensionId::Overworld
                    && !p.creative
                    && !p.spectator
                    && p.health > 0.
            })
        {
            let [x, y, z] = p.position.map(|v| v.floor() as i32);
            let _ = self.spawn_group(
                DimensionId::Overworld,
                BlockPos { x, y, z },
                EntityTypeId::PILLAGER,
                3,
                24,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trial_vault_and_village_lifecycle() -> Result<(), Box<dyn std::error::Error>> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            overworld_radius: 1,
            ..WorldRuntimeConfig::default()
        })?;
        let uuid = [3; 16];
        let dim = DimensionId::Overworld;
        let pos = BlockPos { x: 4, y: 200, z: 4 };
        rt.admit_or_get_player(uuid, "Explorer".into());
        let player = rt.players.get_mut(&uuid).ok_or("missing player")?;
        player.position = [4.5, 201., 4.5];
        player.slots[0] = Some(RuntimeItemStack::new(
            items::item_from_name("trial_key").ok_or("key")?,
            2,
        ));
        rt.set_block_by_name(dim, pos, "vault")?;
        assert!(rt.interact_with_slot(uuid, pos, 0, CardinalDirection::Up)?);
        assert!(!rt.interact_with_slot(uuid, pos, 0, CardinalDirection::Up)?);
        assert_eq!(
            rt.players[&uuid].slots[0].as_ref().map(|s| s.count),
            Some(1)
        );
        // Clear the previous block entity, then supply a landing site for the trial.
        rt.set_block(dim, pos, VanillaBlockState::AIR)?;
        rt.set_block_by_name(dim, BlockPos { x: 6, ..pos }, "stone")?;
        rt.set_block_by_name(dim, pos, "trial_spawner")?;
        rt.set_gamerule("spawner_blocks_work", "false")?;
        rt.tick_encounters();
        assert!(rt.encounters.trials.is_empty());
        rt.set_gamerule("spawner_blocks_work", "true")?;
        rt.tick_encounters();
        let Some(Trial::Active { mobs, .. }) = rt.encounters.trials.get(&(dim, pos)) else {
            return Err("trial not active".into());
        };
        for id in mobs.clone() {
            rt.overworld.entities.remove_entity(id);
        }
        rt.tick_encounters();
        assert!(matches!(
            rt.encounters.trials.get(&(dim, pos)),
            Some(Trial::Cooldown(_))
        ));
        assert!(rt.overworld.entities.entities().iter().any(|e|matches!(&e.kind,EntityKindState::Item(s) if items::item_name(s.item)==Some("trial_key"))));
        rt.set_block(dim, pos, VanillaBlockState::AIR)?;
        assert!(rt.encounters.trials.is_empty());
        // The default bell is floor-mounted. Neighbor updates remove unsupported bells.
        rt.set_block_by_name(
            dim,
            BlockPos {
                y: pos.y - 1,
                ..pos
            },
            "stone",
        )?;
        rt.set_block_by_name(dim, pos, "bell")?;
        assert!(rt.sites(dim, "bell").contains(&pos));
        rt.spawn_mob(dim, EntityTypeId::VILLAGER, [5., 201., 5.])?;
        rt.apply_status_effect_by_name(uuid, "bad_omen", 100, 0, false, false)?;
        rt.tick_encounters();
        assert!(rt.players[&uuid].effects.has(EffectId::RAID_OMEN));
        rt.players
            .get_mut(&uuid)
            .ok_or("missing player")?
            .effects
            .remove(EffectId::RAID_OMEN);
        rt.apply_status_effect_by_name(uuid, "raid_omen", 10, 0, false, false)?;
        rt.tick_encounters();
        assert!(rt.encounters.raids.contains_key(&pos));
        rt.set_gamerule("raids", "false")?;
        rt.tick_encounters();
        assert!(rt.encounters.raids.is_empty());
        Ok(())
    }
}
