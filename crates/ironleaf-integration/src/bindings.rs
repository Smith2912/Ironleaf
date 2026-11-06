//! Original host-issued actor associations, not authenticated player identity.
use crate::actors::{ActorError, ActorHandle, Actors};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);

/// Opaque trusted-caller key. Byte shape does not establish UUID or authentication.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostPlayerKey(pub [u8; 16]);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BindingLimits {
    pub maximum_bindings: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BindingToken {
    owner: u64,
    slot: usize,
    generation: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingError {
    InvalidHandle,
    Actor(ActorError),
    DuplicatePlayer,
    DuplicateActor,
    Capacity,
    GenerationExhausted,
    OwnerExhausted,
    AllocationCapacity,
    UnknownPlayer,
}

#[derive(Debug)]
struct Association {
    player: HostPlayerKey,
    actor: ActorHandle,
}
#[derive(Debug)]
struct Slot {
    generation: u64,
    association: Option<Association>,
}

#[derive(Debug)]
pub struct Bindings {
    owner: u64,
    slots: Vec<Slot>,
}

impl Bindings {
    pub(crate) fn owner_identity(&self) -> u64 {
        self.owner
    }
    pub fn new(limits: BindingLimits) -> Result<Self, BindingError> {
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(limits.maximum_bindings)
            .map_err(|_| BindingError::AllocationCapacity)?;
        slots.resize_with(limits.maximum_bindings, || Slot {
            generation: 0,
            association: None,
        });
        #[allow(deprecated, reason = "try_update requires Rust 1.95; retain MSRV 1.85")]
        let owner = NEXT_OWNER
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |owner| {
                owner.checked_add(1)
            })
            .map_err(|_| BindingError::OwnerExhausted)?;
        Ok(Self { owner, slots })
    }

    /// Trusted caller must establish its own authority before granting association.
    pub fn grant(
        &mut self,
        actors: &Actors,
        player: HostPlayerKey,
        actor: ActorHandle,
    ) -> Result<BindingToken, BindingError> {
        actors.view(actor).map_err(BindingError::Actor)?;
        if self.slots.iter().any(|slot| {
            slot.association
                .as_ref()
                .is_some_and(|association| association.player == player)
        }) {
            return Err(BindingError::DuplicatePlayer);
        }
        if self.slots.iter().any(|slot| {
            slot.association
                .as_ref()
                .is_some_and(|association| association.actor == actor)
        }) {
            return Err(BindingError::DuplicateActor);
        }
        let index = match self
            .slots
            .iter()
            .position(|slot| slot.association.is_none() && slot.generation < u64::MAX)
        {
            Some(index) => index,
            None if self.slots.iter().any(|slot| slot.association.is_none()) => {
                return Err(BindingError::GenerationExhausted);
            }
            None => return Err(BindingError::Capacity),
        };
        let generation = self.slots[index]
            .generation
            .checked_add(1)
            .ok_or(BindingError::GenerationExhausted)?;
        self.slots[index].generation = generation;
        self.slots[index].association = Some(Association { player, actor });
        Ok(BindingToken {
            owner: self.owner,
            slot: index,
            generation,
        })
    }

    fn index(&self, token: BindingToken) -> Result<usize, BindingError> {
        if token.owner != self.owner {
            return Err(BindingError::InvalidHandle);
        }
        let slot = self
            .slots
            .get(token.slot)
            .ok_or(BindingError::InvalidHandle)?;
        if slot.generation != token.generation || slot.association.is_none() {
            return Err(BindingError::InvalidHandle);
        }
        Ok(token.slot)
    }

    /// Clear association immediately; queued use must resolve again at dispatch.
    pub fn revoke(&mut self, token: BindingToken) -> Result<(), BindingError> {
        let index = self.index(token)?;
        self.slots[index].association = None;
        Ok(())
    }

    pub fn resolve(
        &self,
        token: BindingToken,
        actors: &Actors,
    ) -> Result<ActorHandle, BindingError> {
        let index = self.index(token)?;
        let association = self.slots[index]
            .association
            .as_ref()
            .ok_or(BindingError::InvalidHandle)?;
        actors
            .view(association.actor)
            .map_err(BindingError::Actor)?;
        Ok(association.actor)
    }

    /// Reports active registry association, not live actor validation or permission.
    pub fn lookup(&self, player: HostPlayerKey) -> Option<BindingToken> {
        let index = self.slots.iter().position(|slot| {
            slot.association
                .as_ref()
                .is_some_and(|association| association.player == player)
        })?;
        Some(BindingToken {
            owner: self.owner,
            slot: index,
            generation: self.slots[index].generation,
        })
    }

    pub fn disconnect(&mut self, player: HostPlayerKey) -> Result<(), BindingError> {
        let token = self.lookup(player).ok_or(BindingError::UnknownPlayer)?;
        self.revoke(token)
    }
}
