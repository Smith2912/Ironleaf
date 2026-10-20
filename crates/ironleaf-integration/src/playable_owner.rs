//! Original bounded one-chunk host persistence, not game authentication or recovery.
use crate::{
    actors::{
        ActorCheckpointError, ActorError, ActorHandle, ActorLimits, ActorPositionError,
        ActorPositionReport, ActorTransferReport, Actors,
    },
    bindings::{BindingError, BindingToken, Bindings, HostPlayerKey},
    edit_owner::{ChunkEditor, EditError, StagedEditError},
};
use ironleaf_model::BlockPos;
use ironleaf_sim::{BlockCommand, BlockEvent};
use ironleaf_storage::{
    host::{
        Durability, HostStore, StoredActors,
        playable::{PlayableHostError, PlayableReceipt},
    },
    playable::{
        IdentityEntry, PlayableError, PlayableLimits, PlayableRecord, validate_playable_record,
    },
};
use ironleaf_world::chunk_position;

#[derive(Debug)]
pub enum PlayableOwnerError {
    InvalidLimits,
    MixedGeneration,
    IncompleteAssociations,
    InvalidAssociation,
    AllocationCapacity,
    Frozen,
    Unconfirmed,
    GenerationMismatch,
    GenerationOverflow,
    RevisionMismatch,
    UnknownIdentity,
    UnsupportedMotion,
    UnsupportedResources,
    WrongChunk,
    Edit(EditError),
    StagedEdit(StagedEditError),
    Actor(ActorError),
    Checkpoint(ActorCheckpointError),
    Position(ActorPositionError),
    Binding(BindingError),
    Record(PlayableError),
    Host(PlayableHostError),
}
/// Failed initial admission returns all incoming live custody and its writer lock.
#[derive(Debug)]
pub struct PlayableAdmission {
    pub store: HostStore,
    pub editor: ChunkEditor,
    pub actors: Actors,
    pub associations: Vec<(HostPlayerKey, ActorHandle)>,
}
#[must_use]
#[derive(Debug)]
pub struct PlayableAdmissionError {
    pub incoming: PlayableAdmission,
    pub error: PlayableOwnerError,
}

/// Exactly one chunk, complete fixed identity table and actor owner share one file
/// epoch. Mutable child owners and standalone save paths are never exposed.
#[derive(Debug)]
#[must_use = "checkpoint dirty state explicitly before discarding this owner"]
pub struct PlayableOwner {
    store: HostStore,
    editor: ChunkEditor,
    actors: Actors,
    associations: Vec<(HostPlayerKey, ActorHandle)>,
    world_id: [u8; 16],
    limits: PlayableLimits,
    generation: Option<u64>,
    confirmed: bool,
    frozen: bool,
}
impl PlayableOwner {
    #[allow(clippy::result_large_err)]
    pub fn create(
        incoming: PlayableAdmission,
        world_id: [u8; 16],
        limits: PlayableLimits,
    ) -> Result<Self, PlayableAdmissionError> {
        let checked = (|| {
            check_owner_limits(limits, &incoming.actors)?;
            if incoming.editor.persisted_generation().is_some()
                || incoming.actors.persisted_generation().is_some()
            {
                return Err(PlayableOwnerError::MixedGeneration);
            }
            let world = incoming
                .editor
                .prepare_coherent_checkpoint()
                .map_err(PlayableOwnerError::Edit)?;
            let actors = incoming
                .actors
                .prepare_checkpoint(limits.actors)
                .map_err(PlayableOwnerError::Checkpoint)?;
            let identities = capture_identities(&incoming.actors, &incoming.associations, limits)?;
            validate_playable_record(
                &PlayableRecord {
                    world_id,
                    world: world.into_snapshot(),
                    actors: actors.record,
                    identities,
                    resources: None,
                    motions: Vec::new(),
                },
                limits,
            )
            .map_err(PlayableOwnerError::Record)?;
            Ok(())
        })();
        if let Err(error) = checked {
            return Err(PlayableAdmissionError { incoming, error });
        }
        Ok(Self {
            store: incoming.store,
            editor: incoming.editor,
            actors: incoming.actors,
            associations: incoming.associations,
            world_id,
            limits,
            generation: None,
            confirmed: false,
            frozen: false,
        })
    }

    /// Explicit current sync barrier, expected namespace and epoch qualify this
    /// staged load. It does not attest a previous shutdown or crash recovery.
    /// A confirmed final epoch remains readable, but rejects every mutation and
    /// further checkpoint with GenerationOverflow before any live or host effect.
    pub fn load(
        mut store: HostStore,
        world_id: [u8; 16],
        generation: u64,
        limits: PlayableLimits,
        actor_limits: ActorLimits,
    ) -> Result<Self, PlayableOwnerError> {
        if actor_limits.maximum_actors > 256 || actor_limits.maximum_inventory_slots > 4096 {
            return Err(PlayableOwnerError::InvalidLimits);
        }
        let loaded = store
            .load_playable(world_id, generation, limits)
            .map_err(PlayableOwnerError::Host)?;
        let (record, _receipt) = loaded.into_parts();
        if let Err(error) = check_restored_motion(&record) {
            // This owner cannot retain motion or resource custody. Do not strip
            // record sections on checkpoint or permit an automatic retry.
            store.retain_reconciliation_marker();
            return Err(error);
        }
        let actors = Actors::from_stored(
            &StoredActors {
                generation,
                record: record.actors,
            },
            actor_limits,
            limits.actors,
        )
        .map_err(PlayableOwnerError::Checkpoint)?;
        check_owner_limits(limits, &actors)?;
        let mut associations = Vec::new();
        associations
            .try_reserve_exact(record.identities.len())
            .map_err(|_| PlayableOwnerError::AllocationCapacity)?;
        for identity in record.identities {
            let handle = actors
                .handle_at_slot(identity.slot as usize)
                .ok_or(PlayableOwnerError::InvalidAssociation)?;
            associations.push((HostPlayerKey(identity.key), handle));
        }
        let editor =
            ChunkEditor::from_stored(record.world, generation, limits.world.maximum_entries)
                .map_err(PlayableOwnerError::Edit)?;
        Ok(Self {
            store,
            editor,
            actors,
            associations,
            world_id,
            limits,
            generation: Some(generation),
            confirmed: true,
            frozen: false,
        })
    }
    pub fn editor(&self) -> &ChunkEditor {
        &self.editor
    }
    pub fn actors(&self) -> &Actors {
        &self.actors
    }
    pub fn generation(&self) -> Option<u64> {
        self.generation
    }
    pub fn is_frozen(&self) -> bool {
        self.frozen
    }
    pub fn is_confirmed(&self) -> bool {
        self.confirmed && !self.editor.is_dirty() && !self.actors.is_dirty() && !self.frozen
    }
    fn mutable(&self) -> Result<(), PlayableOwnerError> {
        if self.frozen {
            Err(PlayableOwnerError::Frozen)
        } else if self.generation == Some(u64::MAX) {
            // The confirmed terminal snapshot remains readable, but no live
            // mutation may create state that can never receive a new epoch.
            Err(PlayableOwnerError::GenerationOverflow)
        } else {
            Ok(())
        }
    }
    /// Stage a changed block before publishing it to live world custody.
    pub fn edit(&mut self, command: BlockCommand) -> Result<BlockEvent, PlayableOwnerError> {
        self.mutable()?;
        let staged = self
            .editor
            .stage_changed(command, self.limits.world.maximum_entries)
            .map_err(PlayableOwnerError::StagedEdit)?;
        let (editor, event, _, _) = staged.into_parts();
        self.editor = editor;
        Ok(event)
    }
    pub fn transfer(
        &mut self,
        handle: ActorHandle,
        revision: u64,
        source: usize,
        destination: usize,
        count: u32,
    ) -> Result<ActorTransferReport, PlayableOwnerError> {
        self.mutable()?;
        self.actors
            .transfer_actor(handle, revision, source, destination, count)
            .map_err(PlayableOwnerError::Actor)
    }
    pub fn position(
        &mut self,
        handle: ActorHandle,
        revision: u64,
        expected: BlockPos,
        target: BlockPos,
    ) -> Result<ActorPositionReport, PlayableOwnerError> {
        self.mutable()?;
        if chunk_position(target) != self.editor.position() {
            return Err(PlayableOwnerError::WrongChunk);
        }
        self.actors
            .prepare_position(handle, revision, expected, target)
            .map(|prepared| prepared.commit())
            .map_err(PlayableOwnerError::Position)
    }
    /// Owner staging and revalidation precede publication under exclusive custody.
    /// A visible replacement is acknowledged to every child without fallible work.
    pub fn checkpoint(&mut self) -> Result<PlayableReceipt, PlayableOwnerError> {
        self.mutable()?;
        if self.editor.persisted_generation() != self.generation
            || self.actors.persisted_generation() != self.generation
        {
            return Err(PlayableOwnerError::MixedGeneration);
        }
        let world = self
            .editor
            .prepare_coherent_checkpoint()
            .map_err(PlayableOwnerError::Edit)?;
        let actors = self
            .actors
            .prepare_checkpoint(self.limits.actors)
            .map_err(PlayableOwnerError::Checkpoint)?;
        let identities = capture_identities(&self.actors, &self.associations, self.limits)?;
        self.editor
            .validate_coherent_checkpoint(&world)
            .map_err(PlayableOwnerError::Edit)?;
        self.actors
            .validate_checkpoint(&actors, self.limits.actors)
            .map_err(PlayableOwnerError::Checkpoint)?;
        let record = PlayableRecord {
            world_id: self.world_id,
            world: world.into_snapshot(),
            actors: actors.record,
            identities,
            resources: None,
            motions: Vec::new(),
        };
        validate_playable_record(&record, self.limits).map_err(PlayableOwnerError::Record)?;
        match self
            .store
            .commit_playable(&record, self.generation, self.limits)
        {
            Ok(receipt) => {
                self.acknowledge(receipt.generation(), receipt.durability());
                Ok(receipt)
            }
            Err(error) => {
                // A failed write may leave owned partial temp bytes or an uncertain
                // rename. Freeze until an explicit fresh load/barrier reconciles it.
                Err(self.reject_host_outcome(error))
            }
        }
    }
    fn reject_host_outcome(&mut self, error: PlayableHostError) -> PlayableOwnerError {
        self.frozen = true;
        self.confirmed = false;
        PlayableOwnerError::Host(error)
    }

    fn acknowledge(&mut self, generation: u64, durability: Durability) {
        let durable = durability == Durability::FileAndDirectorySynced;
        self.editor
            .acknowledge_coherent_checkpoint(generation, durable);
        self.actors
            .acknowledge_coherent_checkpoint(generation, durable);
        self.generation = Some(generation);
        self.confirmed = durable;
        self.frozen = !durable;
    }
    /// Trusted host identity assertion; byte shape does not authenticate a player.
    /// Dirty/unknown save state cannot create a new grant.
    pub fn reconnect(
        &self,
        key: HostPlayerKey,
        expected_generation: u64,
        expected_revision: u64,
        bindings: &mut Bindings,
    ) -> Result<BindingToken, PlayableOwnerError> {
        if !self.is_confirmed() {
            return Err(PlayableOwnerError::Unconfirmed);
        }
        if self.generation != Some(expected_generation) {
            return Err(PlayableOwnerError::GenerationMismatch);
        }
        let handle = self
            .associations
            .iter()
            .find(|(candidate, _)| *candidate == key)
            .map(|(_, handle)| *handle)
            .ok_or(PlayableOwnerError::UnknownIdentity)?;
        let view = self
            .actors
            .view(handle)
            .map_err(PlayableOwnerError::Actor)?;
        if view.revision != expected_revision {
            return Err(PlayableOwnerError::RevisionMismatch);
        }
        bindings
            .grant(&self.actors, key, handle)
            .map_err(PlayableOwnerError::Binding)
    }
}
fn check_restored_motion(record: &PlayableRecord) -> Result<(), PlayableOwnerError> {
    if record.resources.is_some() {
        return Err(PlayableOwnerError::UnsupportedResources);
    }
    if record.motions.is_empty() {
        Ok(())
    } else {
        Err(PlayableOwnerError::UnsupportedMotion)
    }
}

fn check_owner_limits(limits: PlayableLimits, actors: &Actors) -> Result<(), PlayableOwnerError> {
    if limits.maximum_bytes > 1_048_576
        || limits.maximum_identities > 256
        || limits.world.maximum_entries > 4096
        || limits.world.maximum_bytes > 1_048_576
        || limits.actors.maximum_actors > 256
        || limits.actors.maximum_total_slots > 4096
        || limits.actors.maximum_slots_per_actor > 4096
        || limits.actors.maximum_bytes > 1_048_576
        || actors.slot_count() > 256
    {
        Err(PlayableOwnerError::InvalidLimits)
    } else {
        Ok(())
    }
}
fn capture_identities(
    actors: &Actors,
    associations: &[(HostPlayerKey, ActorHandle)],
    limits: PlayableLimits,
) -> Result<Vec<IdentityEntry>, PlayableOwnerError> {
    check_owner_limits(limits, actors)?;
    if associations.len() != actors.count() || associations.len() > limits.maximum_identities {
        return Err(PlayableOwnerError::IncompleteAssociations);
    }
    for (index, (key, handle)) in associations.iter().enumerate() {
        actors.view(*handle).map_err(PlayableOwnerError::Actor)?;
        if associations[..index]
            .iter()
            .any(|(prior_key, prior_handle)| prior_key == key || prior_handle == handle)
        {
            return Err(PlayableOwnerError::InvalidAssociation);
        }
    }
    let mut identities = Vec::new();
    identities
        .try_reserve_exact(associations.len())
        .map_err(|_| PlayableOwnerError::AllocationCapacity)?;
    for (key, handle) in associations {
        identities.push(IdentityEntry {
            key: key.0,
            slot: u32::try_from(handle.slot())
                .map_err(|_| PlayableOwnerError::InvalidAssociation)?,
            revision: actors
                .view(*handle)
                .map_err(PlayableOwnerError::Actor)?
                .revision,
        });
    }
    identities.sort_unstable_by_key(|entry| entry.key);
    Ok(identities)
}

#[cfg(test)]
mod uncertainty_contract {
    use super::*;
    use crate::actors::ActorState;
    use ironleaf_model::{BlockState, ChunkPos};
    use ironleaf_sim::inventory::Inventory;
    use ironleaf_storage::{RecordLimits, actors::ActorRecordLimits};
    use ironleaf_world::{ChunkSnapshot, snapshot::SnapshotLimits};

    #[test]
    fn motion_custody_cannot_be_restored_into_an_owner_that_cannot_retain_it() -> Result<(), String>
    {
        use ironleaf_storage::{
            actors::{ActorRecord, StoredActor},
            playable::MotionEntry,
        };
        let mut record = PlayableRecord {
            world_id: [2; 16],
            world: ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(0),
                entries: vec![],
            },
            actors: ActorRecord {
                entries: vec![StoredActor {
                    slot: 0,
                    revision: 7,
                    position: BlockPos { x: 0, y: 0, z: 0 },
                    maximum_stack_count: 1,
                    inventory: vec![],
                }],
            },
            identities: vec![IdentityEntry {
                key: [1; 16],
                slot: 0,
                revision: 7,
            }],
            resources: None,
            motions: vec![MotionEntry {
                slot: 0,
                revision: 7,
                position_bits: [0.5f64.to_bits(); 3],
                vertical_velocity_bits: (-0.25f64).to_bits(),
                jump_delay: 0,
                flags: 0x1e,
            }],
        };
        let limits = PlayableLimits {
            maximum_bytes: 512,
            maximum_identities: 1,
            world: SnapshotLimits {
                maximum_entries: 1,
                maximum_bytes: 64,
            },
            actors: ActorRecordLimits {
                maximum_bytes: 64,
                maximum_actors: 1,
                maximum_slots_per_actor: 0,
                maximum_total_slots: 0,
            },
        };
        let bytes = ironleaf_storage::playable::encode_playable_record(&record, limits)
            .map_err(|e| format!("{e:?}"))?;
        let decoded = ironleaf_storage::playable::decode_playable_record(&bytes, limits)
            .map_err(|e| format!("{e:?}"))?;
        assert!(matches!(
            check_restored_motion(&decoded),
            Err(PlayableOwnerError::UnsupportedMotion)
        ));
        assert_eq!(decoded, record);
        record.motions.clear();
        assert!(check_restored_motion(&record).is_ok());
        Ok(())
    }

    #[test]
    fn simulated_directory_uncertainty_advances_both_epochs_dirty_and_blocks_grants()
    -> Result<(), String> {
        // This directly simulates the owner metadata branch. The storage unit
        // fixture independently injects uncertainty after an actual replacement.
        let path =
            std::env::temp_dir().join(format!("ironleaf-owner-uncertainty-{}", std::process::id()));
        std::fs::create_dir(&path).map_err(|error| format!("{error:?}"))?;
        struct Root(std::path::PathBuf);
        impl Drop for Root {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let root = Root(path);
        let store = HostStore::open(
            &root.0,
            RecordLimits {
                maximum_bytes: 256,
                maximum_entries: 1,
            },
        )
        .map_err(|error| format!("{error:?}"))?;
        let editor = ChunkEditor::new(
            ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(0),
                entries: vec![],
            },
            1,
        )
        .map_err(|error| format!("{error:?}"))?;
        let mut actors = Actors::new(ActorLimits {
            maximum_actors: 1,
            maximum_inventory_slots: 0,
            maximum_stack_count: 1,
        })
        .map_err(|error| format!("{error:?}"))?;
        let handle = actors
            .admit(ActorState {
                position: BlockPos { x: 0, y: 0, z: 0 },
                inventory: Inventory::new(0, 0, 1).map_err(|error| format!("{error:?}"))?,
            })
            .map_err(|error| format!("{error:?}"))?;
        let key = HostPlayerKey([1; 16]);
        let limits = PlayableLimits {
            maximum_bytes: 256,
            maximum_identities: 1,
            world: SnapshotLimits {
                maximum_entries: 1,
                maximum_bytes: 64,
            },
            actors: ActorRecordLimits {
                maximum_bytes: 64,
                maximum_actors: 1,
                maximum_slots_per_actor: 0,
                maximum_total_slots: 0,
            },
        };
        let mut owner = PlayableOwner::create(
            PlayableAdmission {
                store,
                editor,
                actors,
                associations: vec![(key, handle)],
            },
            [2; 16],
            limits,
        )
        .map_err(|error| format!("{error:?}"))?;
        owner.acknowledge(1, Durability::DirectoryUnconfirmed);
        assert_eq!(owner.generation(), Some(1));
        assert_eq!(owner.editor.persisted_generation(), Some(1));
        assert_eq!(owner.actors.persisted_generation(), Some(1));
        assert!(owner.editor.is_dirty() && owner.actors.is_dirty());
        assert!(owner.is_frozen() && !owner.is_confirmed());
        let mut grants = Bindings::new(crate::bindings::BindingLimits {
            maximum_bindings: 1,
        })
        .map_err(|error| format!("{error:?}"))?;
        assert!(matches!(
            owner.reconnect(key, 1, 0, &mut grants),
            Err(PlayableOwnerError::Unconfirmed)
        ));
        assert!(grants.lookup(key).is_none());
        assert!(matches!(
            owner.checkpoint(),
            Err(PlayableOwnerError::Frozen)
        ));
        // Simulated failed rename response: the shared prior epoch remains
        // visible in metadata, but no new mutation/grant/save is allowed.
        owner.acknowledge(1, Durability::FileAndDirectorySynced);
        let error = owner.reject_host_outcome(PlayableHostError::OutcomeUncertain(
            std::io::Error::other("simulated rename result"),
        ));
        assert!(matches!(
            error,
            PlayableOwnerError::Host(PlayableHostError::OutcomeUncertain(_))
        ));
        assert_eq!(owner.editor.persisted_generation(), Some(1));
        assert_eq!(owner.actors.persisted_generation(), Some(1));
        assert!(owner.is_frozen() && !owner.is_confirmed());
        assert!(matches!(
            owner.reconnect(key, 1, 0, &mut grants),
            Err(PlayableOwnerError::Unconfirmed)
        ));

        Ok(())
    }
}
