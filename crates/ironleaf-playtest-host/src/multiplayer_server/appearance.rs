//! A player spawn always carries current flags, including an explicit
//! standing pose. Existing observers only need subsequent changes.
use super::*;
use ironleaf_sim::entities::EntityPose as SimPose;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Appearance {
    flags: u8,
    pose: EntityPose,
    living: u8,
}

impl Appearance {
    fn frame(
        self,
        entity_id: i32,
        initial: Option<&PlayerSessionState>,
    ) -> Result<Vec<u8>, &'static str> {
        let mut entries = vec![
            EntityDataEntry::shared_flags(self.flags),
            EntityDataEntry::pose(self.pose),
            EntityDataEntry::living_flags(self.living),
        ];
        if let Some(p) = initial {
            entries.push(EntityDataEntry::new(
                data_idx::PLAYER_MAIN_HAND,
                EntityDataValue::HumanoidArm(p.main_hand),
            ));
            entries.push(EntityDataEntry::new(
                data_idx::PLAYER_MODE_CUSTOMISATION,
                EntityDataValue::Byte(p.skin_customisation as i8),
            ));
        }
        encode_multiplayer_frame(&ClientboundMultiplayer::SetEntityData { entity_id, entries })
    }
}

pub(super) struct PlayerSpawn {
    pub(super) appearance: Appearance,
    pub(super) frames: [Vec<u8>; 2],
}

impl MultiplayerWorld {
    fn current_appearance(&self, p: &PlayerSessionState) -> Option<Appearance> {
        let rt = self.coordinator.runtime();
        let rp = rt.players.get(&p.uuid)?;
        let on_fire = rt
            .dim_runtime(rp.dimension)
            .entities
            .get(rp.entity_id)
            .is_some_and(|entity| entity.fire_ticks > 0);
        let spinning = rp.riptide_ticks > 0;
        let swimming = rp.pose == SimPose::Swimming;
        let flying = p.fall_flying || rp.fall_flying;
        // Shift and sprint arrive independently of the next movement packet.
        let pose = if p.dead {
            EntityPose::Dying
        } else if rp.sleeping {
            EntityPose::Sleeping
        } else if spinning {
            EntityPose::SpinAttack
        } else if flying {
            EntityPose::FallFlying
        } else if swimming {
            EntityPose::Swimming
        } else if rp.crouching {
            EntityPose::Crouching
        } else {
            EntityPose::Standing
        };
        let flags = EntityDataEntry::entity_flags_byte(
            on_fire,
            rp.crouching,
            rp.sprinting,
            swimming,
            rp.spectator || rp.effects.has(EffectId::INVISIBILITY),
            rp.effects.has(EffectId::GLOWING),
            flying,
        );
        let living = match p.active_use {
            Some(u) if u.hand == Hand::Off => 0x03,
            Some(_) => 0x01,
            None => 0,
        } | (u8::from(spinning) << 2);
        Some(Appearance {
            flags,
            pose,
            living,
        })
    }

    pub(super) fn player_spawn(&self, p: &PlayerSessionState) -> Result<PlayerSpawn, &'static str> {
        let appearance = self.current_appearance(p).ok_or("missing runtime player")?;
        Ok(PlayerSpawn {
            appearance,
            frames: [
                encode_multiplayer_frame(&p.add_entity_packet())?,
                appearance.frame(p.entity_id, Some(p))?,
            ],
        })
    }

    pub(super) fn broadcast_player_arrival(&mut self, id: i32) {
        let Some(p) = self.players.get(&id) else {
            return;
        };
        let dim = p.dimension;
        let Ok(spawn) = self.player_spawn(p) else {
            return;
        };
        let Ok(eq) = encode_multiplayer_frame(&self.equipment_packet_for(p)) else {
            return;
        };
        for (&other_id, other) in &mut self.players {
            if id == other_id {
                other.last_appearance = Some(spawn.appearance);
            } else if other.dimension == dim {
                for frame in &spawn.frames {
                    other.push_frame(frame.clone());
                }
                other.push_frame(eq.clone());
            }
        }
    }

    // A command or effect can change between ticks. Catch existing
    // observers up before the arriving client receives its initial frames.
    // Otherwise the next tick would repeat that snapshot for the newcomer.
    pub(super) fn prepare_player_snapshots(&mut self, dim: VanillaDimensionId, incoming: i32) {
        let ids: Vec<_> = self
            .players
            .iter()
            .filter_map(|(&id, p)| (id != incoming && p.dimension == dim).then_some(id))
            .collect();
        for id in ids {
            self.publish_appearance(id, Some(incoming));
        }
    }

    pub(super) fn broadcast_player_shared_flags_if_changed(&mut self, id: i32) {
        self.publish_appearance(id, None);
    }

    fn publish_appearance(&mut self, id: i32, skip: Option<i32>) {
        let Some(p) = self.players.get(&id) else {
            return;
        };
        let dim = p.dimension;
        let Some(now) = self.current_appearance(p) else {
            return;
        };
        if p.last_appearance == Some(now) {
            return;
        }
        let Ok(frame) = now.frame(id, None) else {
            return;
        };
        for (&other_id, other) in &mut self.players {
            if other_id == id {
                other.last_appearance = Some(now);
            } else if other.dimension == dim && Some(other_id) != skip {
                other.push_frame(frame.clone());
            }
        }
    }
}
