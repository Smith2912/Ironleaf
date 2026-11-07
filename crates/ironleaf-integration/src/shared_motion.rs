//! Owner-bound v2 motion restoration. This does not grant time or activate Play.
use super::*;
use crate::{
    flat_initialization::FlatContext,
    fractional_survival::{ControlledMiningPolicy, motion_cell, shared_controlled_occupancy},
    motion_checkpoint::{MotionCheckpointError, restore_motion},
    survival_resources::SurvivalResourceProfile,
};
use ironleaf_sim::player_motion::{MotionError, MotionProfile, PlayerMotionState};

pub(super) enum SharedMotionRestoreError {
    MissingV2,
    AlreadyRestored,
    ActiveOwner,
    Policy,
    Shape,
    Stale,
    Actor(crate::actors::ActorError),
    Motion(MotionError),
    Checkpoint(MotionCheckpointError),
    Snapshot(SharedCheckpointError),
    Boundary(crate::fractional_survival::FractionalError),
}

impl std::fmt::Debug for SharedMotionRestoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use SharedMotionRestoreError as E;
        match self {
            E::MissingV2 => f.write_str("MissingV2"),
            E::AlreadyRestored => f.write_str("AlreadyRestored"),
            E::ActiveOwner => f.write_str("ActiveOwner"),
            E::Policy => f.write_str("Policy"),
            E::Shape => f.write_str("Shape"),
            E::Stale => f.write_str("Stale"),
            E::Actor(cause) => f.debug_tuple("Actor").field(cause).finish(),
            E::Motion(cause) => f.debug_tuple("Motion").field(cause).finish(),
            E::Checkpoint(cause) => f.debug_tuple("Checkpoint").field(cause).finish(),
            E::Snapshot(cause) => f.debug_tuple("Snapshot").field(cause).finish(),
            E::Boundary(cause) => f.debug_tuple("Boundary").field(cause).finish(),
        }
    }
}

pub(super) struct ResidentMotion {
    pub(super) player: HostPlayerKey,
    pub(super) actor: ActorHandle,
    pub(super) motion: PlayerMotionState,
}

/// Exact owners restored from one retained v2 record. Frozen until a later
/// reviewed cadence/output/persistence transaction is connected.
pub(super) struct SharedV2Motion {
    pub(super) generation: u64,
    pub(super) world_revision: u64,
    pub(super) ground_tick: u64,
    pub(super) context: FlatContext,
    // Retain the restored collision policy for the not-yet-connected shared cadence.
    #[allow(dead_code, reason = "shared cadence is not connected yet")]
    pub(super) geometry: SurvivalResourceProfile,
    pub(super) residents: [Option<ResidentMotion>; MAX_PLAYERS],
}

/// Private observation bound to this owner's actual restored actor and world.
/// This value does not authorize an association, correction or acknowledgement.
pub(super) struct SharedMotionStamp {
    pub(super) stamp: crate::teleport_pending::MotionStamp,
    pub(super) actor_revision: u64,
    pub(super) world_revision: u64,
}

/// A private comparison value, not an authority to advance or publish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code, reason = "preflight awaits reviewed cadence integration")]
struct ResidentPreflight {
    player: HostPlayerKey,
    actor: ActorHandle,
    motion: crate::teleport_pending::MotionStamp,
    actor_revision: u64,
}

/// Motion, world and ground observations from one held owner. Associations,
/// output custody, inventory and readiness require separate validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code, reason = "preflight awaits reviewed cadence integration")]
pub(super) struct SharedV2Preflight {
    owner: u64,
    generation: u64,
    world_revision: u64,
    ground_revision: u64,
    ground_tick: u64,
    residents: [ResidentPreflight; 2],
}

impl SharedAlphaOwner {
    /// Observe an exact pair; the held owner remains unchanged and frozen.
    #[allow(dead_code, reason = "preflight awaits reviewed cadence integration")]
    pub(super) fn preflight_v2_pair(&self) -> Result<SharedV2Preflight, SharedMotionRestoreError> {
        let state = self
            .v2_motion
            .as_ref()
            .ok_or(SharedMotionRestoreError::MissingV2)?;
        let SharedOwnerBundle::V2(bundle) = &self.bundle else {
            return Err(SharedMotionRestoreError::MissingV2);
        };
        if self.players.len() != 2 || bundle.record().resident_ticks.len() != 2 {
            return Err(SharedMotionRestoreError::Shape);
        }
        let [Some(first), Some(second)] = &state.residents else {
            return Err(SharedMotionRestoreError::Shape);
        };
        if first.player == second.player || first.actor.slot() == second.actor.slot() {
            return Err(SharedMotionRestoreError::Shape);
        }
        let ticks = &bundle.record().resident_ticks;
        if ticks[0].identity == ticks[1].identity || ticks[0].actor_slot == ticks[1].actor_slot {
            return Err(SharedMotionRestoreError::Shape);
        }
        let observe =
            |resident: &ResidentMotion| -> Result<ResidentPreflight, SharedMotionRestoreError> {
                let stamp = self.read_v2_motion_stamp(resident.player)?;
                Ok(ResidentPreflight {
                    player: resident.player,
                    actor: resident.actor,
                    motion: stamp.stamp,
                    actor_revision: stamp.actor_revision,
                })
            };
        Ok(SharedV2Preflight {
            owner: self.bindings.owner_identity(),
            generation: state.generation,
            world_revision: state.world_revision,
            ground_revision: self.ground.revision,
            ground_tick: state.ground_tick,
            residents: [observe(first)?, observe(second)?],
        })
    }

    /// Compare a prior observation with a fresh read of the same actual owner.
    #[allow(dead_code, reason = "preflight awaits reviewed cadence integration")]
    pub(super) fn revalidate_v2_pair(
        &self,
        prior: &SharedV2Preflight,
    ) -> Result<(), SharedMotionRestoreError> {
        if self.preflight_v2_pair()? != *prior {
            return Err(SharedMotionRestoreError::Stale);
        }
        Ok(())
    }
    /// Revalidate the owner-held motion before observing it. A future correction
    /// must additionally hold and revalidate the actual peer association; this
    /// read alone does not transfer a pending teleport or output reservation.
    pub(super) fn read_v2_motion_stamp(
        &self,
        player: HostPlayerKey,
    ) -> Result<SharedMotionStamp, SharedMotionRestoreError> {
        let state = self
            .v2_motion
            .as_ref()
            .ok_or(SharedMotionRestoreError::MissingV2)?;
        let SharedOwnerBundle::V2(bundle) = &self.bundle else {
            return Err(SharedMotionRestoreError::MissingV2);
        };
        if self.mode != OwnerMode::V2AdvancementHeld
            || self.unresolved.is_some()
            || bundle.generation() != state.generation
            || self.world.persisted_generation() != Some(state.generation)
            || self.actors.persisted_generation() != Some(state.generation)
            || self.world.revision() != state.world_revision
            || self.ground.tick != state.ground_tick
            || self.ground != bundle.record().record.ground
        {
            return Err(SharedMotionRestoreError::Stale);
        }
        let retained = state
            .residents
            .iter()
            .flatten()
            .find(|entry| entry.player == player)
            .ok_or(SharedMotionRestoreError::Shape)?;
        let live = self
            .players
            .iter()
            .find(|entry| entry.identity == player)
            .ok_or(SharedMotionRestoreError::Shape)?;
        let actor = self
            .actors
            .view(retained.actor)
            .map_err(SharedMotionRestoreError::Actor)?;
        let slot =
            u32::try_from(retained.actor.slot()).map_err(|_| SharedMotionRestoreError::Shape)?;
        let saved = bundle.record();
        let tick = saved
            .resident_ticks
            .iter()
            .find(|entry| entry.identity == player.0 && entry.actor_slot == slot)
            .ok_or(SharedMotionRestoreError::Shape)?;
        if live.actor != retained.actor
            || actor.revision != live.motion.revision
            || retained.motion.tick() != tick.tick
            || saved
                .record
                .playable
                .motions
                .iter()
                .find(|entry| entry.slot == slot)
                != Some(&live.motion)
            || crate::motion_checkpoint::capture_motion(slot, actor.revision, &retained.motion)
                != live.motion
            || motion_cell(
                &self.world,
                state.context,
                retained.motion.snapshot().position,
            )
            .map_err(SharedMotionRestoreError::Boundary)?
                != actor.position
        {
            return Err(SharedMotionRestoreError::Stale);
        }
        Ok(SharedMotionStamp {
            stamp: crate::teleport_pending::MotionStamp {
                snapshot: retained.motion.snapshot(),
                tick: retained.motion.tick(),
            },
            actor_revision: actor.revision,
            world_revision: state.world_revision,
        })
    }
    /// Installs all actual resident motion owners only after geometry and
    /// identity checks. It neither unfreezes v2 nor advances a scheduler.
    pub(super) fn restore_v2_motion(
        &mut self,
        policy: ControlledMiningPolicy,
    ) -> Result<(), SharedMotionRestoreError> {
        if self.v2_motion.is_some() {
            return Err(SharedMotionRestoreError::AlreadyRestored);
        }
        if self.mode != OwnerMode::V2AdvancementHeld
            || self.unresolved.is_some()
            || self.players.iter().any(|player| {
                player.association.is_some()
                    || player.peer.is_some()
                    || player.tracking.is_some()
                    || player.mining_policy.is_some()
                    || player.native_output.is_some()
                    || player.loading_reservation.is_some()
                    || self.bindings.lookup(player.identity).is_some()
            })
        {
            return Err(SharedMotionRestoreError::ActiveOwner);
        }
        let SharedOwnerBundle::V2(bundle) = &self.bundle else {
            return Err(SharedMotionRestoreError::MissingV2);
        };
        let saved = bundle.record();
        if self.world.persisted_generation() != Some(bundle.generation())
            || self.actors.persisted_generation() != Some(bundle.generation())
        {
            return Err(SharedMotionRestoreError::Shape);
        }
        let current = self
            .snapshot()
            .map_err(SharedMotionRestoreError::Snapshot)?;
        if saved.policy.scheduler_version != 1
            || saved.policy.world_id != saved.record.playable.world_id
            || !shared_model_api::policy_matches(policy, &self.profile)
            || saved.record.profile != self.profile
            || self.players.len() != saved.resident_ticks.len()
            || self.players.is_empty()
            || self.players.len() > MAX_PLAYERS
            || current != saved.record
        {
            return Err(SharedMotionRestoreError::Policy);
        }
        let [jump, gravity, drag, fall] = saved.policy.motion_profile_bits.map(f64::from_bits);
        let profile = MotionProfile::new(jump, gravity, drag, fall)
            .map_err(SharedMotionRestoreError::Motion)?;
        let maximum_y = saved
            .policy
            .minimum_y
            .checked_add(i32::from(saved.policy.height))
            .and_then(|end| end.checked_sub(1))
            .ok_or(SharedMotionRestoreError::Shape)?;
        let context = FlatContext {
            dimension_id: saved.policy.dimension_id,
            biome_id: saved.policy.biome_id,
            minimum_y: saved.policy.minimum_y,
            maximum_y,
        };
        let geometry = policy.profile();
        let mut residents: [Option<ResidentMotion>; MAX_PLAYERS] = std::array::from_fn(|_| None);
        for (index, player) in self.players.iter().enumerate() {
            let slot =
                u32::try_from(player.actor.slot()).map_err(|_| SharedMotionRestoreError::Shape)?;
            let tick = saved
                .resident_ticks
                .iter()
                .find(|tick| tick.identity == player.identity.0 && tick.actor_slot == slot)
                .ok_or(SharedMotionRestoreError::Shape)?;
            if tick.tick > self.ground.tick {
                return Err(SharedMotionRestoreError::Shape);
            }
            let actor = self
                .actors
                .view(player.actor)
                .map_err(SharedMotionRestoreError::Actor)?;
            let saved_motion = saved
                .record
                .playable
                .motions
                .iter()
                .find(|entry| entry.slot == slot)
                .ok_or(SharedMotionRestoreError::Shape)?;
            if actor.revision != player.motion.revision
                || player.motion.slot != slot
                || player.motion != *saved_motion
            {
                return Err(SharedMotionRestoreError::Shape);
            }
            let motion = restore_motion(
                &saved.record.playable,
                checkpoint_limits().playable,
                slot,
                profile,
                tick.tick,
                |cell| shared_controlled_occupancy(&self.world, context, geometry, cell),
            )
            .map_err(SharedMotionRestoreError::Checkpoint)?
            .ok_or(SharedMotionRestoreError::Shape)?;
            if motion_cell(&self.world, context, motion.snapshot().position)
                .map_err(SharedMotionRestoreError::Boundary)?
                != actor.position
            {
                return Err(SharedMotionRestoreError::Shape);
            }
            residents[index] = Some(ResidentMotion {
                player: player.identity,
                actor: player.actor,
                motion,
            });
        }
        self.v2_motion = Some(SharedV2Motion {
            generation: bundle.generation(),
            world_revision: self.world.revision(),
            ground_tick: self.ground.tick,
            context,
            geometry,
            residents,
        });
        Ok(())
    }
}
