//! Original motion/record adapter. This does not enable motion in a connection.
//! Actor identity, stable world revisions and coherent publication remain owned
//! by the caller. Legacy consumers must keep refusing motion they cannot retain.
use ironleaf_model::BlockPos;
use ironleaf_sim::{
    ground_locomotion::GroundControls,
    player_motion::{MotionError, MotionProfile, MotionSnapshot, PlayerMotionState},
};
use ironleaf_storage::playable::{
    MotionEntry, PlayableError, PlayableLimits, PlayableRecord, validate_playable_record,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionCheckpointError {
    Record(PlayableError),
    Motion(MotionError),
}

/// Capture exact physical/input bits without advancing time or consuming input.
/// This entry must be validated with its matching actor revision and complete
/// record before publication; the slot/revision arguments grant no authority.
pub fn capture_motion(slot: u32, revision: u64, owner: &PlayerMotionState) -> MotionEntry {
    capture_snapshot(slot, revision, owner.snapshot())
}

/// Capture retained physical/input bits without selecting a profile or checking
/// geometry. Validate the complete actor/identity/motion record before publication.
pub fn capture_snapshot(slot: u32, revision: u64, snapshot: MotionSnapshot) -> MotionEntry {
    MotionEntry {
        slot,
        revision,
        position_bits: snapshot.position.map(f64::to_bits),
        vertical_velocity_bits: snapshot.vertical_velocity.to_bits(),
        jump_delay: snapshot.jump_delay,
        flags: u8::from(snapshot.grounded)
            | (u8::from(snapshot.jump_held) << 1)
            | (u8::from(snapshot.controls.crouching) << 2)
            | (u8::from(snapshot.controls.sprinting) << 3)
            | (u8::from(snapshot.controls.jump_requested) << 4),
    }
}

/// Validate all record associations before unpacking retained motion. No world
/// query, profile selection, grounding inference or tick rebasing occurs here.
/// Missing motion stays explicit, including legacy/subset records.
pub fn retained_motion(
    record: &PlayableRecord,
    limits: PlayableLimits,
    slot: u32,
) -> Result<Option<MotionSnapshot>, MotionCheckpointError> {
    validate_playable_record(record, limits).map_err(MotionCheckpointError::Record)?;
    let Some(entry) = record.motions.iter().find(|entry| entry.slot == slot) else {
        return Ok(None);
    };
    Ok(Some(MotionSnapshot {
        position: entry.position_bits.map(f64::from_bits),
        vertical_velocity: f64::from_bits(entry.vertical_velocity_bits),
        grounded: entry.flags & 1 != 0,
        jump_held: entry.flags & 2 != 0,
        jump_delay: entry.jump_delay,
        controls: GroundControls {
            crouching: entry.flags & 4 != 0,
            sprinting: entry.flags & 8 != 0,
            jump_requested: entry.flags & 16 != 0,
        },
    }))
}

/// Validate the whole record and actor association before consulting the world.
/// Missing motion is explicit (legacy/subset record); this adapter never invents
/// a position, grounded phase, velocity or jump refill for it. Restored time is
/// explicitly rebased to the trusted host's tick, never a packet-provided clock.
pub fn restore_motion(
    record: &PlayableRecord,
    limits: PlayableLimits,
    slot: u32,
    profile: MotionProfile,
    trusted_tick: u64,
    occupied: impl FnMut(BlockPos) -> Option<bool>,
) -> Result<Option<PlayerMotionState>, MotionCheckpointError> {
    let Some(snapshot) = retained_motion(record, limits, slot)? else {
        return Ok(None);
    };
    PlayerMotionState::restore(profile, snapshot, trusted_tick, occupied)
        .map(Some)
        .map_err(MotionCheckpointError::Motion)
}
