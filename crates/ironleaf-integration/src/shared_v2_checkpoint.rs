//! Coherent full-V2 capture is separate from ROOT's actual retirement proof.
//! Reuses the complete storage failure carrier and existing durable publisher.
use super::*;
use ironleaf_storage::{
    host::shared_alpha::shared_alpha_v2::SharedV2Error,
    shared_alpha_v2::{AlphaV2Error, ResidentTickV2, SharedAlphaRecordV2, encode_v2, validate_v2},
};

#[derive(Debug)]
pub enum SharedV2CheckpointError {
    Owner(SharedCheckpointError),
    Codec(AlphaV2Error),
    Persist(SharedV2Error),
}

/// Holds one actual owner through capture, eligibility and publication. Drop
/// discards this detached proposal without closing or retiring anything.
#[must_use = "retain capture until actual retirement is proved, or discard unchanged"]
pub struct PreparedSharedV2Checkpoint<'a> {
    owner: &'a mut SharedAlphaOwner,
    epoch: SharedCommittedEpoch,
    proposed: SharedAlphaRecordV2,
}

impl PreparedSharedV2Checkpoint<'_> {
    pub fn proposed(&self) -> &SharedAlphaRecordV2 {
        &self.proposed
    }

    pub fn epoch(&self) -> SharedCommittedEpoch {
        self.epoch
    }

    /// Actual closed-release/output-retirement remains mandatory. A captured
    /// value, absence of a process, dropped guard or mode flag cannot supply it.
    pub fn commit(self) -> Result<SharedReceipt, SharedV2CheckpointError> {
        self.owner
            .validate_committed_epoch(&self.epoch)
            .map_err(SharedV2CheckpointError::Owner)?;
        self.owner
            .validate_v2_retired()
            .map_err(SharedV2CheckpointError::Owner)?;
        self.owner
            .validate_committed_epoch(&self.epoch)
            .map_err(SharedV2CheckpointError::Owner)?;
        self.epoch
            .generation()
            .checked_add(1)
            .ok_or(SharedV2CheckpointError::Owner(
                SharedCheckpointError::Generation,
            ))?;
        validate_v2(&self.proposed, checkpoint_limits()).map_err(SharedV2CheckpointError::Codec)?;
        let SharedOwnerBundle::V2(bundle) = &mut self.owner.bundle else {
            return Err(SharedV2CheckpointError::Owner(
                SharedCheckpointError::Frozen,
            ));
        };
        match bundle.persist(self.proposed, self.epoch.generation()) {
            Ok(receipt) => {
                // Storage returns a receipt only for its checked next generation,
                // exact named complete proposal and confirmed durable publication.
                // ROOT's hook is allocation-free and cannot refuse after success.
                self.owner
                    .commit_v2_checkpoint_generation(receipt.generation());
                Ok(receipt)
            }
            Err(failure) => {
                self.owner.retain_failed_v2(failure.proposed);
                Err(SharedV2CheckpointError::Persist(failure.error))
            }
        }
    }
}

impl SharedAlphaOwner {
    /// Capture one immutable complete proposal from current components and
    /// actual resident motion owners. This grants no persistence permission.
    pub fn prepare_v2_checkpoint_capture(
        &mut self,
    ) -> Result<PreparedSharedV2Checkpoint<'_>, SharedV2CheckpointError> {
        let epoch = self
            .committed_epoch()
            .map_err(SharedV2CheckpointError::Owner)?;
        epoch
            .generation()
            .checked_add(1)
            .ok_or(SharedV2CheckpointError::Owner(
                SharedCheckpointError::Generation,
            ))?;
        let record = self.snapshot().map_err(SharedV2CheckpointError::Owner)?;
        let SharedOwnerBundle::V2(bundle) = &self.bundle else {
            return Err(SharedV2CheckpointError::Owner(
                SharedCheckpointError::Frozen,
            ));
        };
        let policy = bundle.record().policy.clone();
        let state = self
            .v2_motion
            .as_ref()
            .ok_or(SharedV2CheckpointError::Owner(SharedCheckpointError::Stale))?;
        let mut resident_ticks = Vec::new();
        resident_ticks
            .try_reserve_exact(self.players.len())
            .map_err(|_| SharedV2CheckpointError::Owner(SharedCheckpointError::Allocation))?;
        for (index, player) in self.players.iter().enumerate() {
            let resident = state.residents[index]
                .as_ref()
                .ok_or(SharedV2CheckpointError::Owner(SharedCheckpointError::Shape))?;
            if resident.player != player.identity || resident.actor != player.actor {
                return Err(SharedV2CheckpointError::Owner(SharedCheckpointError::Stale));
            }
            resident_ticks.push(ResidentTickV2 {
                identity: player.identity.0,
                actor_slot: u32::try_from(player.actor.slot())
                    .map_err(|_| SharedV2CheckpointError::Owner(SharedCheckpointError::Shape))?,
                tick: resident.motion.tick(),
            });
        }
        let proposed = SharedAlphaRecordV2 {
            policy,
            resident_ticks,
            record,
        };
        validate_v2(&proposed, checkpoint_limits()).map_err(SharedV2CheckpointError::Codec)?;
        // Check the entire V2 encoding budget before eligibility/publication.
        // The temporary encoded bytes are never a second storage write.
        let _encoded =
            encode_v2(&proposed, checkpoint_limits()).map_err(SharedV2CheckpointError::Codec)?;
        self.validate_committed_epoch(&epoch)
            .map_err(SharedV2CheckpointError::Owner)?;
        Ok(PreparedSharedV2Checkpoint {
            owner: self,
            epoch,
            proposed,
        })
    }
}
