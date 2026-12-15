//! Slot-aware interactions. Only the selected stack or the offhand can pay
//! for an action. Components travel with the item through the regular codec.
use super::*;
use ironleaf_java::{
    core_profile::CandidateCoreProfile,
    gameplay_inventory::{DATA_COMPONENT_LODESTONE_TRACKER, LodestoneTarget, LodestoneTrackerData},
    packed_position,
};

fn charge(state: VanillaBlockState) -> u8 {
    get_property(state, "charges")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}
fn water(state: VanillaBlockState) -> bool {
    matches!(
        fluid_at(state),
        Some((FluidId::WATER | FluidId::FLOWING_WATER, _, _))
    ) || blocks::is_waterlogged(state)
}
fn shifted(p: BlockPos, x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos {
        x: p.x.saturating_add(x),
        y: p.y.saturating_add(y),
        z: p.z.saturating_add(z),
    }
}
impl WorldRuntime {
    pub fn interact_with_slot(
        &mut self,
        uuid: [u8; 16],
        pos: BlockPos,
        slot: usize,
        face: CardinalDirection,
    ) -> Result<bool, WorldRuntimeError> {
        let p = self
            .players
            .get(&uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        if p.spectator || p.health <= 0. || !(slot < 9 || slot == 40) {
            return Ok(false);
        }
        let dim = p.dimension;
        let creative = p.creative;
        let stack = p.slots[slot].clone();
        let item = stack.as_ref().map(|s| s.item);
        let held = item.and_then(items::item_name);
        let state = self.get_block(dim, pos)?;
        match block_name(state) {
            Some("vault") => self.unlock_vault(uuid, dim, pos, slot, state),
            Some("respawn_anchor") => {
                let count = charge(state);
                if held == Some("glowstone") && count < 4 {
                    let Some(next) = with_property(state, "charges", &(count + 1).to_string())
                    else {
                        return Ok(false);
                    };
                    self.set_block(dim, pos, next)?;
                    if !creative {
                        self.consume_player_slot_one(uuid, slot);
                    }
                    return Ok(true);
                }
                if count == 0 {
                    return Ok(false);
                }
                if dim == DimensionId::Nether {
                    self.set_player_spawnpoint(uuid, dim, pos, false)?;
                } else {
                    self.set_block(dim, pos, VanillaBlockState::AIR)?;
                    self.apply_explosion(
                        dim,
                        [pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5],
                        5.,
                        true,
                        true,
                    )?;
                }
                Ok(true)
            }
            Some("lodestone") if held == Some("compass") => {
                let Some(mut bound) = stack else {
                    return Ok(false);
                };
                let Ok(packed) = packed_position::pack(pos.x, pos.y, pos.z) else {
                    return Ok(false);
                };
                bound.count = 1;
                let mut java = bound.to_java_stack();
                java.added_components
                    .retain(|c| c.component_id() != DATA_COMPONENT_LODESTONE_TRACKER);
                java.removed_components
                    .retain(|&id| id != DATA_COMPONENT_LODESTONE_TRACKER);
                java.added_components
                    .push(ItemDataComponent::LodestoneTracker(LodestoneTrackerData {
                        target: Some(LodestoneTarget {
                            dimension: dim.as_str().to_owned(),
                            packed_position: packed.to_be_bytes(),
                        }),
                        tracked: true,
                    }));
                bound.apply_java_components(&java);
                if bound.components_nbt.is_empty() {
                    return Ok(false);
                }
                self.exchange_one(uuid, slot, bound)
            }
            Some("jukebox") => {
                if let Some(disc) = self
                    .dim_runtime(dim)
                    .small_containers
                    .get(&pos)
                    .and_then(|v| v.first())
                    .and_then(Clone::clone)
                {
                    let Some(empty) = with_property(state, "has_record", "false") else {
                        return Ok(false);
                    };
                    self.set_block(dim, pos, empty)?;
                    self.dim_runtime_mut(dim).small_containers.remove(&pos);
                    if let Some(rest) = self.players.get_mut(&uuid).and_then(|p| p.give_stack(disc))
                    {
                        self.spawn_item_stack_entity(
                            dim,
                            [pos.x as f64 + 0.5, pos.y as f64 + 1.1, pos.z as f64 + 0.5],
                            rest,
                        )?;
                    }
                    self.pending_events
                        .push(RuntimeEvent::PlayerInventoryChanged { player_uuid: uuid });
                    self.pending_events.push(RuntimeEvent::LevelEvent {
                        dimension: dim,
                        pos,
                        event_id: 1011,
                        data: 0,
                    });
                    return Ok(true);
                }
                let Some(song) = held.and_then(|s| s.strip_prefix("music_disc_")) else {
                    return Ok(false);
                };
                let Some(song_id) = CandidateCoreProfile::new().ok().and_then(|profile| {
                    profile
                        .id("minecraft:jukebox_song", &format!("minecraft:{song}"))
                        .ok()
                }) else {
                    return Ok(false);
                };
                let Some(mut disc) = stack else {
                    return Ok(false);
                };
                let Some(full) = with_property(state, "has_record", "true") else {
                    return Ok(false);
                };
                if self.dim_runtime(dim).small_containers.len() >= 4096 {
                    return Ok(false);
                }
                self.set_block(dim, pos, full)?;
                disc.count = 1;
                self.dim_runtime_mut(dim)
                    .small_containers
                    .insert(pos, vec![Some(disc)]);
                if !creative {
                    self.consume_player_slot_one(uuid, slot);
                }
                self.pending_events.push(RuntimeEvent::LevelEvent {
                    dimension: dim,
                    pos,
                    event_id: 1010,
                    data: song_id.wire_id(),
                });
                Ok(true)
            }
            _ => self.interact_block_in_hand(uuid, pos, item, face, slot),
        }
    }

    /// Do not consume a source item if no slot can accept the result.
    pub fn exchange_one(
        &mut self,
        uuid: [u8; 16],
        slot: usize,
        result: RuntimeItemStack,
    ) -> Result<bool, WorldRuntimeError> {
        let p = self
            .players
            .get_mut(&uuid)
            .ok_or(WorldRuntimeError::PlayerNotFound)?;
        if result.count != 1 || !result.item.is_valid() || p.spectator || !(slot < 9 || slot == 40)
        {
            return Ok(false);
        }
        let Some(source) = p.slots[slot].as_ref() else {
            return Ok(false);
        };
        if source.count == 1 && !p.creative {
            p.slots[slot] = Some(result);
        } else {
            if p.give_stack(result).is_some() {
                return Ok(false);
            }
            if !p.creative {
                self.consume_player_slot_one(uuid, slot);
                return Ok(true);
            }
        }
        self.pending_events
            .push(RuntimeEvent::PlayerInventoryChanged { player_uuid: uuid });
        Ok(true)
    }

    pub(super) fn anchor_respawn(
        &mut self,
        dim: DimensionId,
        pos: BlockPos,
        state: VanillaBlockState,
    ) -> Result<Option<BlockPos>, WorldRuntimeError> {
        let count = charge(state);
        if count == 0 || dim != DimensionId::Nether {
            return Ok(None);
        }
        let Some(next) = with_property(state, "charges", &(count - 1).to_string()) else {
            return Ok(None);
        };
        let clear = |p| self.get_block(dim, p).is_ok_and(blocks::is_air);
        for dy in [0, -1, 1] {
            for (x, z) in [
                (0, -1),
                (1, 0),
                (0, 1),
                (-1, 0),
                (1, 1),
                (1, -1),
                (-1, 1),
                (-1, -1),
                (0, 0),
            ] {
                let feet = shifted(pos, x, dy, z);
                if clear(feet)
                    && clear(shifted(feet, 0, 1, 0))
                    && self
                        .get_block(dim, shifted(feet, 0, -1, 0))
                        .is_ok_and(blocks::is_solid)
                {
                    self.set_block(dim, pos, next)?;
                    return Ok(Some(feet));
                }
            }
        }
        Ok(None)
    }

    fn conduit_range(&self, dim: DimensionId, pos: BlockPos) -> i32 {
        let mut frame = 0;
        for x in -2i32..=2 {
            for y in -2i32..=2 {
                for z in -2i32..=2 {
                    let p = shifted(pos, x, y, z);
                    if x.abs().max(y.abs()).max(z.abs()) < 2 {
                        if !self.get_block(dim, p).is_ok_and(water) {
                            return 0;
                        }
                    } else if (x == 0 || y == 0 || z == 0)
                        && matches!(
                            self.get_block(dim, p).ok().and_then(block_name),
                            Some(
                                "prismarine"
                                    | "dark_prismarine"
                                    | "prismarine_bricks"
                                    | "sea_lantern"
                            )
                        )
                    {
                        frame += 1;
                    }
                }
            }
        }
        if frame < 16 { 0 } else { frame / 7 * 16 }
    }
    pub(super) fn pulse_conduits(&mut self) {
        let Some(kind) = blocks::block_entity_type_from_name("conduit") else {
            return;
        };
        let mut affected = BTreeSet::new();
        for dim in [
            DimensionId::Overworld,
            DimensionId::Nether,
            DimensionId::End,
        ] {
            for (&pos, _) in self
                .dim_runtime(dim)
                .block_entities
                .iter()
                .filter(|(_, r)| r.be_type == kind)
                .take(128)
            {
                if self.get_block(dim, pos).ok().and_then(block_name) != Some("conduit") {
                    continue;
                }
                let range = self.conduit_range(dim, pos);
                if range == 0 {
                    continue;
                }
                for (&uuid, p) in &self.players {
                    let [x, y, z] = p.position;
                    let dist = (x - pos.x as f64 - 0.5).powi(2)
                        + (y - pos.y as f64 - 0.5).powi(2)
                        + (z - pos.z as f64 - 0.5).powi(2);
                    if dim == p.dimension
                        && p.health > 0.
                        && dist <= f64::from(range * range)
                        && self
                            .get_block(
                                dim,
                                BlockPos {
                                    x: x.floor() as i32,
                                    y: y.floor() as i32,
                                    z: z.floor() as i32,
                                },
                            )
                            .is_ok_and(water)
                    {
                        affected.insert(uuid);
                    }
                }
            }
        }
        for uuid in affected {
            let _ = self.apply_status_effect_by_name(uuid, "conduit_power", 260, 0, true, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paid_beacon_resumes_both_choices_after_repairs_and_forgets_on_removal()
    -> Result<(), Box<dyn std::error::Error>> {
        let dim = DimensionId::Overworld;
        let pos = BlockPos { x: 6, y: 106, z: 6 };
        let uuid = [9; 16];
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            seed: 903,
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })?;
        rt.admit_or_get_player(uuid, "Builder".into());
        for layer in 1..=4 {
            rt.fill_blocks_by_name(
                dim,
                shifted(pos, -layer, -layer, -layer),
                shifted(pos, layer, -layer, layer),
                "iron_block",
            )?;
        }
        rt.set_block_by_name(dim, pos, "beacon")?;
        let player = rt.players.get_mut(&uuid).ok_or("player")?;
        player.position = [6.5, 107., 6.5];
        let menu = rt.open_block_container(uuid, pos)?.ok_or("beacon")?;
        let diamond = items::item_from_name("diamond").ok_or("diamond")?;
        rt.players.get_mut(&uuid).ok_or("player")?.cursor = Some(RuntimeItemStack::new(diamond, 1));
        assert!(
            rt.click_container(
                uuid,
                menu.container_id,
                0,
                0,
                ContainerClickMode::Pickup,
                false
            )?
            .accepted
        );
        let primary = Some(EffectId::STRENGTH);
        let secondary = Some(EffectId::REGENERATION);
        // Inactive choices must count toward the cap. A refusal leaves
        // the payment available to the player for a later valid purchase.
        for n in 0..MAX_TRACKED_BEACONS_PER_DIM {
            rt.overworld.beacon_selections.insert(
                shifted(pos, 128 + n as i32, 0, 0),
                BeaconSelection {
                    primary: EffectId::HASTE,
                    secondary: None,
                },
            );
        }
        assert!(!rt.purchase_beacon_effects(uuid, pos, primary, secondary)?);
        rt.overworld.beacon_selections.clear();
        assert!(!rt.purchase_beacon_effects(uuid, pos, primary, Some(EffectId::SPEED))?);
        assert_eq!(
            rt.player_menus[&uuid].temp_slots[0]
                .as_ref()
                .map(|stack| (stack.item, stack.count)),
            Some((diamond, 1))
        );
        assert!(rt.purchase_beacon_effects(uuid, pos, primary, secondary)?);
        assert!(!rt.purchase_beacon_effects(uuid, pos, primary, secondary)?);
        assert!(rt.players[&uuid].cursor.is_none());
        assert!(rt.player_menus[&uuid].temp_slots[0].is_none());
        rt.close_container(uuid);
        for (layer, material, levels) in [
            (4, "air", 3),
            (4, "iron_block", 4),
            (1, "air", 0),
            (1, "iron_block", 4),
        ] {
            rt.set_block_by_name(dim, shifted(pos, layer, -layer, layer), material)?;
            // Run five normal pulse intervals. Any earlier timed
            // benefit has expired unless a valid pulse refreshed it.
            for _ in 0..5 {
                let effects = &mut rt.players.get_mut(&uuid).ok_or("player")?.effects;
                for _ in 0..80 {
                    effects.tick(20., 20., 20);
                }
                rt.apply_active_beacon_pulses();
            }
            let fx = &rt.players[&uuid].effects;
            assert_eq!(fx.has(EffectId::STRENGTH), levels >= 3);
            assert_eq!(fx.has(EffectId::REGENERATION), levels >= 4);
            assert_eq!(
                rt.overworld.beacons.get(&pos).map_or(0, |s| s.levels),
                levels
            );
            assert_eq!(rt.overworld.beacon_selections.len(), 1);
        }
        // The former selection must not attach to a new block in the
        // same position, even when both writes occur between pulses.
        rt.set_block(dim, pos, VanillaBlockState::AIR)?;
        rt.set_block_by_name(dim, pos, "beacon")?;
        rt.players.get_mut(&uuid).ok_or("player")?.effects = EffectSet::new();
        rt.apply_active_beacon_pulses();
        assert!(!rt.players[&uuid].effects.has(EffectId::STRENGTH));
        assert!(rt.overworld.beacon_selections.is_empty());
        assert!(rt.set_beacon_effects(uuid, pos, primary, primary)?);
        assert_eq!(
            rt.players[&uuid].effects.amplifier(EffectId::STRENGTH),
            Some(1)
        );
        rt.set_block(dim, shifted(pos, 1, -1, 1), VanillaBlockState::AIR)?;
        assert!(rt.set_beacon_effects(uuid, pos, None, None)?);
        assert!(rt.overworld.beacon_selections.is_empty());
        assert!(rt.overworld.beacons.is_empty());
        Ok(())
    }

    #[test]
    fn slot_interactions_and_anchor_respawn() -> Result<(), Box<dyn std::error::Error>> {
        let mut rt = WorldRuntime::new(WorldRuntimeConfig {
            overworld_radius: 1,
            secondary_radius: 1,
            ..WorldRuntimeConfig::default()
        })?;
        let uuid = [7; 16];
        let dim = DimensionId::Overworld;
        let pos = BlockPos { x: 4, y: 105, z: 4 };
        rt.admit_or_get_player(uuid, "Builder".into());
        let compass = items::item_from_name("compass").ok_or("compass")?;
        let disc = items::item_from_name("music_disc_cat").ok_or("disc")?;
        let glowstone = items::item_from_name("glowstone").ok_or("glowstone")?;
        let p = rt.players.get_mut(&uuid).ok_or("missing player")?;
        p.slots[40] = Some(RuntimeItemStack::new(compass, 2));
        p.slots[1] = Some(RuntimeItemStack::new(disc, 1));
        p.slots[2] = Some(RuntimeItemStack::new(glowstone, 2));
        rt.set_block_by_name(dim, pos, "lodestone")?;
        assert!(rt.interact_with_slot(uuid, pos, 40, CardinalDirection::Up)?);
        assert_eq!(
            rt.players[&uuid].slots[40].as_ref().map(|s| s.count),
            Some(1)
        );
        let bound = rt.players[&uuid].slots[0]
            .as_ref()
            .ok_or("missing bound compass")?
            .to_java_stack();
        assert!(
            bound
                .added_components
                .iter()
                .any(|c| c.component_id() == DATA_COMPONENT_LODESTONE_TRACKER)
        );
        rt.set_block_by_name(dim, pos, "jukebox")?;
        assert!(rt.interact_with_slot(uuid, pos, 1, CardinalDirection::Up)?);
        assert!(rt.players[&uuid].slots[1].is_none());
        assert!(rt.overworld.small_containers.contains_key(&pos));
        assert!(rt.interact_with_slot(uuid, pos, 1, CardinalDirection::Up)?);
        assert!(!rt.overworld.small_containers.contains_key(&pos));
        assert_eq!(
            rt.players[&uuid].slots[1].as_ref().map(|s| s.item),
            Some(disc)
        );
        rt.set_block(dim, pos, VanillaBlockState::AIR)?;
        for x in -1..=1 {
            for z in -1..=1 {
                rt.set_block_by_name(dim, shifted(pos, x, -1, z), "iron_block")?;
            }
        }
        rt.set_block_by_name(dim, pos, "beacon")?;
        rt.players.get_mut(&uuid).ok_or("player")?.position = [4.5, 106., 4.5];
        let menu = rt.open_block_container(uuid, pos)?.ok_or("beacon menu")?;
        assert_eq!(menu.menu_type, 9);
        assert_eq!(menu.container_data[0], (0, 1));
        assert!(!rt.purchase_beacon_effects(uuid, pos, Some(EffectId::SPEED), None)?);
        let diamond = items::item_from_name("diamond").ok_or("diamond")?;
        rt.players.get_mut(&uuid).ok_or("player")?.slots[3] =
            Some(RuntimeItemStack::new(diamond, 5));
        assert!(
            !rt.click_container(
                uuid,
                menu.container_id,
                0,
                3,
                ContainerClickMode::Swap,
                false
            )?
            .accepted
        );
        assert_eq!(
            rt.players[&uuid].slots[3].as_ref().map(|stack| stack.count),
            Some(5)
        );
        rt.players.get_mut(&uuid).ok_or("player")?.cursor = Some(RuntimeItemStack::new(diamond, 3));
        for (slot, phase) in [(-999, 0), (0, 1), (-999, 2)] {
            rt.click_container(
                uuid,
                menu.container_id,
                slot,
                phase,
                ContainerClickMode::QuickCraft,
                false,
            )?;
        }
        assert_eq!(
            rt.players[&uuid].cursor.as_ref().map(|stack| stack.count),
            Some(2)
        );
        assert!(!rt.purchase_beacon_effects(uuid, pos, Some(EffectId::STRENGTH), None)?);
        assert!(rt.purchase_beacon_effects(uuid, pos, Some(EffectId::SPEED), None)?);
        assert!(!rt.purchase_beacon_effects(uuid, pos, Some(EffectId::SPEED), None)?);
        assert!(rt.players[&uuid].effects.has(EffectId::SPEED));
        rt.close_container(uuid);
        let dim = DimensionId::Nether;
        rt.players.get_mut(&uuid).ok_or("player")?.dimension = dim;
        rt.set_block_by_name(dim, pos, "respawn_anchor")?;
        for dy in [1, 2] {
            rt.set_block(dim, shifted(pos, 0, dy, 0), VanillaBlockState::AIR)?;
        }
        assert!(rt.interact_with_slot(uuid, pos, 2, CardinalDirection::Up)?);
        assert_eq!(charge(rt.get_block(dim, pos)?), 1);
        assert!(rt.interact_with_slot(uuid, pos, 3, CardinalDirection::Up)?);
        assert_eq!(rt.players[&uuid].respawn, Some((dim, pos, false)));
        let respawn = rt.respawn_player(uuid)?;
        assert_eq!(respawn.dimension, dim);
        assert_eq!(charge(rt.get_block(dim, pos)?), 0);
        assert_eq!(rt.respawn_player(uuid)?.dimension, DimensionId::Overworld);
        Ok(())
    }
}
