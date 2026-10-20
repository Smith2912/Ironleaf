//! Fixed original trusted-host teleport custody, not delivery or authentication.
//! Coordinates remain authoritative pending data. Physical bounds and model
//! acceptance belong to the host; client acknowledgement coordinates confer no
//! authority here. Staging must precede encoding and any host model mutation.

use ironleaf_sim::player_motion::MotionSnapshot;

/// Exact trusted-host physical/input custody, never a packet-supplied clock.
#[derive(Debug, Clone, Copy)]
pub struct MotionStamp {
    pub snapshot: MotionSnapshot,
    pub tick: u64,
}
impl PartialEq for MotionStamp {
    fn eq(&self, other: &Self) -> bool {
        self.tick == other.tick
            && self.snapshot.position.map(f64::to_bits) == other.snapshot.position.map(f64::to_bits)
            && self.snapshot.vertical_velocity.to_bits()
                == other.snapshot.vertical_velocity.to_bits()
            && self.snapshot.grounded == other.snapshot.grounded
            && self.snapshot.jump_delay == other.snapshot.jump_delay
            && self.snapshot.jump_held == other.snapshot.jump_held
            && self.snapshot.controls == other.snapshot.controls
    }
}
impl Eq for MotionStamp {}
impl MotionStamp {
    fn validate(self) -> Result<(), TeleportPendingError> {
        let snapshot = self.snapshot;
        if snapshot.jump_delay > 10
            || snapshot.position.iter().any(|value| !value.is_finite())
            || !snapshot.vertical_velocity.is_finite()
            || snapshot.vertical_velocity.abs() > 4.0
            || snapshot.grounded
                && (snapshot.vertical_velocity != 0.0
                    || snapshot.position[1] != snapshot.position[1].floor())
        {
            return Err(TeleportPendingError::InvalidMotion);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PendingTeleport {
    id: i32,
    position: [f64; 3],
    rotation: [f32; 2],
    actor_revision: u64,
    world_revision: u64,
    motion: Option<MotionStamp>,
}
impl PendingTeleport {
    pub fn id(self) -> i32 {
        self.id
    }
    pub fn position(self) -> [f64; 3] {
        self.position
    }
    pub fn motion_stamp(self) -> Option<MotionStamp> {
        self.motion
    }
    /// Absolute correction velocity; legacy corrections retain their zero delta.
    pub fn velocity(self) -> [f64; 3] {
        [
            0.0,
            self.motion
                .map_or(0.0, |stamp| stamp.snapshot.vertical_velocity),
            0.0,
        ]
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
    MotionRequired,
    InvalidMotion,
    MotionMismatch,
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
        self.stage(position, rotation, actor_revision, world_revision, None)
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
        let pending = self.pending.ok_or(TeleportPendingError::MissingPending)?;
        if pending.motion.is_some() {
            return Err(TeleportPendingError::MotionRequired);
        }
        self.stage(position, rotation, actor_revision, world_revision, None)
    }
    /// Stage a correction directly from complete physical state. Geometry and
    /// profile qualification remain with the caller; this never advances a tick.
    pub fn stage_motion_new(
        &mut self,
        stamp: MotionStamp,
        rotation: [f32; 2],
        actor_revision: u64,
        world_revision: u64,
    ) -> Result<PreparedTeleport<'_>, TeleportPendingError> {
        if self.pending.is_some() {
            return Err(TeleportPendingError::ExistingPending);
        }
        stamp.validate()?;
        self.stage(
            stamp.snapshot.position,
            rotation,
            actor_revision,
            world_revision,
            Some(stamp),
        )
    }
    /// A fresh ID replaces the whole stamp atomically, or leaves its predecessor
    /// untouched on error/drop. Explicit motion replacement may upgrade legacy custody.
    pub fn stage_motion_replacement(
        &mut self,
        stamp: MotionStamp,
        rotation: [f32; 2],
        actor_revision: u64,
        world_revision: u64,
    ) -> Result<PreparedTeleport<'_>, TeleportPendingError> {
        if self.pending.is_none() {
            return Err(TeleportPendingError::MissingPending);
        }
        stamp.validate()?;
        self.stage(
            stamp.snapshot.position,
            rotation,
            actor_revision,
            world_revision,
            Some(stamp),
        )
    }
    fn stage(
        &mut self,
        position: [f64; 3],
        rotation: [f32; 2],
        actor_revision: u64,
        world_revision: u64,
        motion: Option<MotionStamp>,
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
                motion,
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
        if pending.motion.is_some() {
            return Err(TeleportPendingError::MotionRequired);
        }
        let pending = self.match_pending(id, actor_revision, world_revision)?;
        Ok(PreparedAck {
            owner: self,
            pending,
        })
    }
    /// Acknowledgement confirms the exact authoritative stamp and consumes no
    /// simulation step or jump edge. Drop preserves pending custody and high water.
    pub fn stage_motion_ack(
        &mut self,
        id: i32,
        actor_revision: u64,
        world_revision: u64,
        stamp: MotionStamp,
    ) -> Result<PreparedAck<'_>, TeleportPendingError> {
        let pending = self.match_pending(id, actor_revision, world_revision)?;
        stamp.validate()?;
        if pending.motion != Some(stamp) {
            return Err(TeleportPendingError::MotionMismatch);
        }
        Ok(PreparedAck {
            owner: self,
            pending,
        })
    }
    fn match_pending(
        &self,
        id: i32,
        actor_revision: u64,
        world_revision: u64,
    ) -> Result<PendingTeleport, TeleportPendingError> {
        let pending = self.pending.ok_or(TeleportPendingError::MissingPending)?;
        if id != pending.id {
            return Err(TeleportPendingError::IdMismatch);
        }
        if actor_revision != pending.actor_revision || world_revision != pending.world_revision {
            return Err(TeleportPendingError::RevisionMismatch);
        }
        Ok(pending)
    }
}
// One inline motion snapshot; no queue, allocation or variable-sized custody.
const _: () = assert!(core::mem::size_of::<MotionStamp>() <= 64);
const _: () = assert!(core::mem::size_of::<PendingTeleport>() <= 128);
const _: () = assert!(core::mem::size_of::<TeleportPending>() <= 128);
const _: () = assert!(core::mem::size_of::<PreparedTeleport<'static>>() <= 128);
const _: () = assert!(core::mem::size_of::<PreparedAck<'static>>() <= 128);

#[cfg(test)]
mod tests {
    use super::{TeleportPending, TeleportPendingError};

    #[test]
    fn stamped_final_id_and_retained_sizes_are_finite() -> Result<(), TeleportPendingError> {
        use super::{MotionStamp, PendingTeleport, PreparedAck, PreparedTeleport};
        use ironleaf_sim::{ground_locomotion::GroundControls, player_motion::MotionSnapshot};
        let stamp = MotionStamp {
            snapshot: MotionSnapshot {
                position: [0.0, 1.5, 0.0],
                vertical_velocity: -0.25,
                grounded: false,
                jump_held: true,
                jump_delay: 0,
                controls: GroundControls::default(),
            },
            tick: u64::MAX,
        };
        let mut owner = TeleportPending {
            last_id: i32::MAX - 1,
            pending: None,
        };
        let last = owner.stage_motion_new(stamp, [0.0; 2], 1, 2)?.commit();
        assert_eq!(last.id(), i32::MAX);
        assert_eq!(
            owner.stage_motion_replacement(stamp, [0.0; 2], 1, 2).err(),
            Some(TeleportPendingError::IdExhausted)
        );
        assert_eq!(owner.pending(), Some(last));
        assert_eq!(owner.last_id(), i32::MAX);
        drop(owner.stage_motion_ack(i32::MAX, 1, 2, stamp)?);
        assert_eq!(owner.pending(), Some(last));
        owner.stage_motion_ack(i32::MAX, 1, 2, stamp)?.commit();
        assert_eq!(
            owner.stage_motion_new(stamp, [0.0; 2], 1, 2).err(),
            Some(TeleportPendingError::IdExhausted)
        );
        assert_eq!(owner.pending(), None);
        assert_eq!(owner.last_id(), i32::MAX);
        let sizes = [
            core::mem::size_of::<MotionStamp>(),
            core::mem::size_of::<PendingTeleport>(),
            core::mem::size_of::<TeleportPending>(),
            core::mem::size_of::<PreparedTeleport<'static>>(),
            core::mem::size_of::<PreparedAck<'static>>(),
        ];
        println!(
            "MotionStamp/PendingTeleport/TeleportPending/PreparedTeleport/PreparedAck bytes={sizes:?}"
        );
        assert!(sizes.into_iter().all(|size| size <= 128));
        Ok(())
    }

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
