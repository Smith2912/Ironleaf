//! Original paired snapshot custody for trusted host identity assertions.
//!
//! This has no codec or identity file owner. A caller-provided actor commit report
//! does not prove that identity associations were saved, or establish authentication.
use crate::{
    actors::{ActorCheckpointError, ActorError, ActorHandle, ActorLimits, Actors},
    bindings::{BindingError, BindingToken, Bindings, HostPlayerKey},
};
use ironleaf_storage::{
    actors::ActorRecordLimits,
    host::{CommitReport, Durability, StoredActors},
};

const MAXIMUM_ASSOCIATIONS: usize = 256;
const ASSOCIATION_BYTES: usize = 28;
const SNAPSHOT_HEADER_BYTES: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdentityLimits {
    pub maximum_associations: usize,
    /// Logical association bytes only; actor record bytes have independent limits.
    pub maximum_bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityError {
    InvalidLimits,
    Capacity,
    ByteLimit,
    AllocationCapacity,
    DirtyActors,
    UnknownGeneration,
    GenerationMismatch,
    UncertainSave,
    IncompleteAssociations,
    DuplicateIdentity,
    DuplicateActor,
    UnknownIdentity,
    StaleAssociation,
    Actor(ActorError),
    Checkpoint(ActorCheckpointError),
    Binding(BindingError),
}

#[derive(Debug)]
struct StoredAssociation {
    key: HostPlayerKey,
    slot: u32,
    revision: u64,
}

/// Private paired original data, without live handles, grants or auth verdicts.
#[derive(Debug)]
pub struct PlayerSnapshot {
    stored: StoredActors,
    associations: Vec<StoredAssociation>,
}

#[derive(Debug)]
struct LiveAssociation {
    key: HostPlayerKey,
    handle: ActorHandle,
    revision: u64,
}

/// Restored actors and associations share one owner and exact saved generation.
#[derive(Debug)]
pub struct PlayerActors {
    actors: Actors,
    generation: u64,
    associations: Vec<LiveAssociation>,
}

fn check_limits(count: usize, limits: IdentityLimits) -> Result<(), IdentityError> {
    if limits.maximum_associations > MAXIMUM_ASSOCIATIONS {
        return Err(IdentityError::InvalidLimits);
    }
    if count > limits.maximum_associations {
        return Err(IdentityError::Capacity);
    }
    let bytes = count
        .checked_mul(ASSOCIATION_BYTES)
        .and_then(|bytes| bytes.checked_add(SNAPSHOT_HEADER_BYTES))
        .ok_or(IdentityError::ByteLimit)?;
    if bytes > limits.maximum_bytes {
        return Err(IdentityError::ByteLimit);
    }
    Ok(())
}

fn clean_generation(actors: &Actors) -> Result<u64, IdentityError> {
    if actors.is_dirty() {
        return Err(IdentityError::DirtyActors);
    }
    actors
        .persisted_generation()
        .filter(|generation| *generation != 0)
        .ok_or(IdentityError::UnknownGeneration)
}

impl PlayerSnapshot {
    /// Caller establishes identity authority and truth of the actor save receipt.
    /// The receipt establishes no durable identity-file or cross-record commit.
    /// Capture reuses checkpoint staging and conservatively refuses u64::MAX
    /// saved generations, although this operation itself writes no record.
    pub fn capture(
        actors: &Actors,
        associations: &[(HostPlayerKey, ActorHandle)],
        report: CommitReport,
        limits: IdentityLimits,
        record_limits: ActorRecordLimits,
    ) -> Result<Self, IdentityError> {
        check_limits(associations.len(), limits)?;
        let generation = clean_generation(actors)?;
        if report.generation != generation {
            return Err(IdentityError::GenerationMismatch);
        }
        if report.durability != Durability::FileAndDirectorySynced {
            return Err(IdentityError::UncertainSave);
        }
        if associations.len() != actors.count() {
            return Err(IdentityError::IncompleteAssociations);
        }
        // At most 256 associations; pairwise validation has at most 32640 pairs.
        for (index, (key, handle)) in associations.iter().enumerate() {
            actors.view(*handle).map_err(IdentityError::Actor)?;
            for (previous_key, previous_handle) in &associations[..index] {
                if key == previous_key {
                    return Err(IdentityError::DuplicateIdentity);
                }
                if handle == previous_handle {
                    return Err(IdentityError::DuplicateActor);
                }
            }
        }
        let prepared = actors
            .prepare_checkpoint(record_limits)
            .map_err(IdentityError::Checkpoint)?;
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(associations.len())
            .map_err(|_| IdentityError::AllocationCapacity)?;
        for (key, handle) in associations {
            let slot = u32::try_from(handle.slot()).map_err(|_| IdentityError::Capacity)?;
            let revision = actors.view(*handle).map_err(IdentityError::Actor)?.revision;
            entries.push(StoredAssociation {
                key: *key,
                slot,
                revision,
            });
        }
        entries.sort_unstable_by_key(|entry| entry.key.0);
        // Move the already fallibly copied record instead of cloning inventories.
        Ok(Self {
            stored: StoredActors {
                generation,
                record: prepared.record,
            },
            associations: entries,
        })
    }

    pub fn generation(&self) -> u64 {
        self.stored.generation
    }

    /// Errors preserve borrowed snapshot custody; no existing owner is replaced.
    pub fn restore(
        &self,
        actor_limits: ActorLimits,
        limits: IdentityLimits,
        record_limits: ActorRecordLimits,
    ) -> Result<PlayerActors, IdentityError> {
        check_limits(self.associations.len(), limits)?;
        if self.stored.generation == 0 {
            return Err(IdentityError::UnknownGeneration);
        }
        if self.associations.len() != self.stored.record.entries.len() {
            return Err(IdentityError::IncompleteAssociations);
        }
        for (index, association) in self.associations.iter().enumerate() {
            if index > 0 && self.associations[index - 1].key.0 >= association.key.0 {
                return Err(IdentityError::DuplicateIdentity);
            }
            if self.associations[..index]
                .iter()
                .any(|previous| previous.slot == association.slot)
            {
                return Err(IdentityError::DuplicateActor);
            }
            if !self.stored.record.entries.iter().any(|actor| {
                actor.slot == association.slot && actor.revision == association.revision
            }) {
                return Err(IdentityError::StaleAssociation);
            }
        }
        let actors = Actors::from_stored(&self.stored, actor_limits, record_limits)
            .map_err(IdentityError::Checkpoint)?;
        let mut associations = Vec::new();
        associations
            .try_reserve_exact(self.associations.len())
            .map_err(|_| IdentityError::AllocationCapacity)?;
        for association in &self.associations {
            let slot = usize::try_from(association.slot).map_err(|_| IdentityError::Capacity)?;
            let handle = actors
                .handle_at_slot(slot)
                .ok_or(IdentityError::StaleAssociation)?;
            associations.push(LiveAssociation {
                key: association.key,
                handle,
                revision: association.revision,
            });
        }
        Ok(PlayerActors {
            actors,
            generation: self.stored.generation,
            associations,
        })
    }
}

impl PlayerActors {
    pub fn actors(&self) -> &Actors {
        &self.actors
    }
    /// Mutations dirty the owner and block reconnect until a new paired capture.
    pub fn actors_mut(&mut self) -> &mut Actors {
        &mut self.actors
    }
    /// Trusted host assertion only; no authentication or LoginGate promotion.
    pub fn reconnect(
        &self,
        key: HostPlayerKey,
        bindings: &mut Bindings,
    ) -> Result<BindingToken, IdentityError> {
        if clean_generation(&self.actors)? != self.generation {
            return Err(IdentityError::GenerationMismatch);
        }
        let association = self
            .associations
            .iter()
            .find(|association| association.key == key)
            .ok_or(IdentityError::UnknownIdentity)?;
        let view = self
            .actors
            .view(association.handle)
            .map_err(IdentityError::Actor)?;
        if view.revision != association.revision {
            return Err(IdentityError::StaleAssociation);
        }
        bindings
            .grant(&self.actors, key, association.handle)
            .map_err(IdentityError::Binding)
    }
}
