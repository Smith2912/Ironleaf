//! Fixed original trusted-host teleport custody, not delivery or authentication.
//! Coordinates remain authoritative pending data. Physical bounds and model
//! acceptance belong to the host; client acknowledgement coordinates confer no
//! authority here. Staging must precede encoding and any host model mutation.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PendingTeleport {
    id: i32,
    position: [f64; 3],
    rotation: [f32; 2],
    actor_revision: u64,
    world_revision: u64,
}
impl PendingTeleport {
    pub fn id(self) -> i32 {
        self.id
    }
    pub fn position(self) -> [f64; 3] {
        self.position
    }
    pub fn rotation(self) -> [f32; 2] {
        self.rotation
    }
    pub fn actor_revision(self) -> u64 {
        self.actor_revision
    }
    pub fn world_revision(self) -> u64 {
        self.world_revision
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeleportPendingError {
    ExistingPending,
    MissingPending,
    InvalidPosition,
    InvalidRotation,
    IdExhausted,
    IdMismatch,
    RevisionMismatch,
}

/// One pending correction and a committed nonwrapping high-water ID. No queue,
/// timer, allocation, packet delivery receipt or authentication evidence.
#[derive(Debug, Default)]
pub struct TeleportPending {
    last_id: i32,
    pending: Option<PendingTeleport>,
}

#[must_use = "encode and accept host handling before commit, or discard unchanged"]
#[derive(Debug)]
pub struct PreparedTeleport<'a> {
    owner: &'a mut TeleportPending,
    candidate: PendingTeleport,
}
impl PreparedTeleport<'_> {
    /// Immutable values for bounded packet encoding before commit.
    pub fn pending(&self) -> PendingTeleport {
        self.candidate
    }
    /// Infallible publication. This proves neither a write nor network delivery.
    pub fn commit(self) -> PendingTeleport {
        self.owner.last_id = self.candidate.id;
        self.owner.pending = Some(self.candidate);
        self.candidate
    }
}

#[must_use = "accept the authoritative pending model state before commit, or discard unchanged"]
#[derive(Debug)]
pub struct PreparedAck<'a> {
    owner: &'a mut TeleportPending,
    pending: PendingTeleport,
}
impl PreparedAck<'_> {
    pub fn pending(&self) -> PendingTeleport {
        self.pending
    }
    /// Clear only after a matching acknowledgement passes ordinary host model
    /// validation. Pending metadata does not authorize acknowledgement coordinates.
    /// No allocation, callback or returned error follows that model mutation.
    pub fn commit(self) -> PendingTeleport {
        self.owner.pending = None;
        self.pending
    }
}

impl TeleportPending {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn pending(&self) -> Option<PendingTeleport> {
        self.pending
    }
    pub fn last_id(&self) -> i32 {
        self.last_id
    }
    pub fn stage_new(
        &mut self,
        position: [f64; 3],
        rotation: [f32; 2],
        actor_revision: u64,
        world_revision: u64,
    ) -> Result<PreparedTeleport<'_>, TeleportPendingError> {
        if self.pending.is_some() {
            return Err(TeleportPendingError::ExistingPending);
        }
        self.stage(position, rotation, actor_revision, world_revision)
    }
    /// Retry with a fresh ID after invalid host acknowledgement handling. The
    /// old pending correction survives all errors and a dropped candidate.
    pub fn stage_replacement(
        &mut self,
        position: [f64; 3],
        rotation: [f32; 2],
        actor_revision: u64,
        world_revision: u64,
    ) -> Result<PreparedTeleport<'_>, TeleportPendingError> {
        if self.pending.is_none() {
            return Err(TeleportPendingError::MissingPending);
        }
        self.stage(position, rotation, actor_revision, world_revision)
    }
    fn stage(
        &mut self,
        position: [f64; 3],
        rotation: [f32; 2],
        actor_revision: u64,
        world_revision: u64,
    ) -> Result<PreparedTeleport<'_>, TeleportPendingError> {
        if position.iter().any(|value| !value.is_finite()) {
            return Err(TeleportPendingError::InvalidPosition);
        }
        if rotation.iter().any(|value| !value.is_finite()) {
            return Err(TeleportPendingError::InvalidRotation);
        }
        let id = self
            .last_id
            .checked_add(1)
            .ok_or(TeleportPendingError::IdExhausted)?;
        Ok(PreparedTeleport {
            owner: self,
            candidate: PendingTeleport {
                id,
                position,
                rotation,
                actor_revision,
                world_revision,
            },
        })
    }
    pub fn stage_ack(
        &mut self,
        id: i32,
        actor_revision: u64,
        world_revision: u64,
    ) -> Result<PreparedAck<'_>, TeleportPendingError> {
        let pending = self.pending.ok_or(TeleportPendingError::MissingPending)?;
        if id != pending.id {
            return Err(TeleportPendingError::IdMismatch);
        }
        if actor_revision != pending.actor_revision || world_revision != pending.world_revision {
            return Err(TeleportPendingError::RevisionMismatch);
        }
        Ok(PreparedAck {
            owner: self,
            pending,
        })
    }
}
const _: () = assert!(core::mem::size_of::<TeleportPending>() <= 80);
const _: () = assert!(core::mem::size_of::<PreparedTeleport<'static>>() <= 80);
const _: () = assert!(core::mem::size_of::<PreparedAck<'static>>() <= 80);

#[cfg(test)]
mod tests {
    use super::{TeleportPending, TeleportPendingError};

    #[test]
    fn private_maximum_id_is_last_usable_then_new_and_retry_refuse_unchanged()
    -> Result<(), TeleportPendingError> {
        let mut owner = TeleportPending {
            last_id: i32::MAX - 1,
            pending: None,
        };
        let last = owner.stage_new([0.0; 3], [0.0; 2], 1, 2)?.commit();
        assert_eq!(last.id(), i32::MAX);
        assert_eq!(
            owner.stage_replacement([1.0; 3], [1.0; 2], 1, 2).err(),
            Some(TeleportPendingError::IdExhausted)
        );
        assert_eq!(owner.pending(), Some(last));
        assert_eq!(owner.last_id(), i32::MAX);
        owner.stage_ack(i32::MAX, 1, 2)?.commit();
        assert_eq!(
            owner.stage_new([0.0; 3], [0.0; 2], 1, 2).err(),
            Some(TeleportPendingError::IdExhausted)
        );
        assert_eq!(owner.pending(), None);
        assert_eq!(owner.last_id(), i32::MAX);
        Ok(())
    }
}
