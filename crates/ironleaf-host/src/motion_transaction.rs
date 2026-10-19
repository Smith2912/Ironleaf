//! Original trusted-host motion/correction transaction. No clock, authenticated
//! admission, socket delivery or active client movement policy is supplied here.
use crate::{
    gameplay_slice::{GameplaySliceError, OutputPacket},
    slice::SliceHost,
};
use ironleaf_integration::{
    fractional_survival::{FractionalError, PreparedSurvivalMotion, SurvivalMotionReport},
    teleport_pending::{
        MotionStamp, PendingTeleport, PreparedAck, PreparedTeleport, TeleportPending,
        TeleportPendingError,
    },
};
use ironleaf_java::teleport::TeleportAccept;

#[derive(Debug)]
pub enum MotionTransactionError {
    Model(FractionalError),
    Pending(TeleportPendingError),
    Output(GameplaySliceError),
    AckPosition,
    AckRotation,
}

/// Validate an actual decoded ACK against current owned state. A matching ID
/// alone cannot accept client coordinates, erase velocity or advance physics.
pub fn prepare_motion_ack<'a>(
    host: &'a SliceHost,
    pending: &'a mut TeleportPending,
    value: TeleportAccept,
) -> Result<PreparedMotionAck<'a>, MotionTransactionError> {
    if !value.yaw.is_finite() || !value.pitch.is_finite() {
        return Err(MotionTransactionError::AckRotation);
    }
    let snapshot = host
        .motion_snapshot()
        .ok_or(MotionTransactionError::Model(FractionalError::Unsupported))?;
    let tick = host
        .motion_tick()
        .ok_or(MotionTransactionError::Model(FractionalError::Unsupported))?;
    let ar = host
        .actor()
        .map_err(|e| MotionTransactionError::Model(FractionalError::Actor(e)))?
        .revision;
    let wr = host.editor().revision();
    let ack = pending
        .stage_motion_ack(value.id, ar, wr, MotionStamp { snapshot, tick })
        .map_err(MotionTransactionError::Pending)?;
    if value.position.map(f64::to_bits) != snapshot.position.map(f64::to_bits) {
        return Err(MotionTransactionError::AckPosition);
    }
    Ok(PreparedMotionAck { _host: host, ack })
}

/// The borrowed live host prevents actor/world/motion mutation between ACK
/// validation and clearing pending custody. View metadata remains caller-owned.
#[must_use = "commit validated ACK or drop to retain pending correction unchanged"]
#[derive(Debug)]
pub struct PreparedMotionAck<'a> {
    _host: &'a SliceHost,
    ack: PreparedAck<'a>,
}
impl PreparedMotionAck<'_> {
    pub fn pending(&self) -> PendingTeleport {
        self.ack.pending()
    }
    pub fn commit(self) -> PendingTeleport {
        self.ack.commit()
    }
}

/// Stage one explicit correction step against the existing world and actor.
/// An existing pending correction refuses without publishing a new physics tick.
/// Caller selects this only when a correction is required, not as a substitute
/// for regular movement. Its scheduler and client-report policy remain external.
pub fn prepare_correction_step<'a>(
    host: &'a mut SliceHost,
    pending: &'a mut TeleportPending,
    trusted_next_tick: u64,
    horizontal: [f64; 2],
    rotation: [f32; 2],
) -> Result<PreparedMotionCorrection<'a>, MotionTransactionError> {
    if pending.pending().is_some() {
        return Err(MotionTransactionError::Pending(
            TeleportPendingError::ExistingPending,
        ));
    }
    let ar = host
        .actor()
        .map_err(|e| MotionTransactionError::Model(FractionalError::Actor(e)))?
        .revision;
    let wr = host.editor().revision();
    let movement = host
        .prepare_motion_step(ar, wr, trusted_next_tick, horizontal, 256)
        .map_err(MotionTransactionError::Model)?;
    let report = movement.preview();
    let correction = pending
        .stage_motion_new(
            MotionStamp {
                snapshot: report.motion.snapshot,
                tick: report.motion.tick,
            },
            rotation,
            report.actor_revision,
            report.world_revision,
        )
        .map_err(MotionTransactionError::Pending)?;
    let packet =
        OutputPacket::correction(correction.pending()).map_err(MotionTransactionError::Output)?;
    Ok(PreparedMotionCorrection {
        movement,
        correction,
        packet,
    })
}

/// Retain every staged owner until the caller reserves fixed output custody.
/// Dropping this guard preserves actor, world, motion, pending ID and jump edge.
#[must_use = "reserve output before commit, or discard all owners unchanged"]
#[derive(Debug)]
pub struct PreparedMotionCorrection<'a> {
    movement: PreparedSurvivalMotion<'a>,
    correction: PreparedTeleport<'a>,
    packet: OutputPacket,
}
impl PreparedMotionCorrection<'_> {
    pub fn packet(&self) -> &OutputPacket {
        &self.packet
    }
    pub fn preview(&self) -> SurvivalMotionReport {
        self.movement.preview()
    }
    /// No callback, allocation or failure follows publication. Returned bytes
    /// must enter the caller's already reserved output custody, even on shutdown.
    pub fn commit(self) -> (OutputPacket, SurvivalMotionReport) {
        let report = self.movement.commit();
        self.correction.commit();
        (self.packet, report)
    }
}
const _: () = assert!(core::mem::size_of::<PreparedMotionCorrection<'static>>() <= 1536);
const _: () = assert!(core::mem::size_of::<PreparedMotionAck<'static>>() <= 160);
