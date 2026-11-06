//! Private, single-attempt delivery gate. No frontend is enabled here.
use crate::{
    launch::LaunchError,
    session_pipeline::{
        AdmissionSlot, BoundedEncryptedTransport, ControlledConnectionOutcome,
        ControlledSocketEntryError, ControlledSocketInput,
    },
    survival_session::{
        ConfirmedCheckpoint, ResidentAuthority, ResidentSurvivalSession, SessionError,
    },
};
use ironleaf_attempt_budget_candidate::Cancellation;
use ironleaf_auth_admission_candidate::AdmissionError;
use ironleaf_host::{
    candidate_bootstrap::BootstrapError, diagnostic_connection::BoundedConnection,
    uuid_allowlist::UuidAllowlist,
};
use ironleaf_integration::section_projection::ProjectionCredits;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::Instant,
};

const RESERVED: u8 = 0;
const ATTACHED: u8 = 1;
const ENDING: u8 = 2;
const SAVING: u8 = 3;
const AWAITING_ACK: u8 = 4;
const ACKNOWLEDGED: u8 = 5;
const CANCELLED: u8 = 6;
const FAILED: u8 = 7;
const RETIRING: u8 = 8;

pub(crate) struct DeliveryState(AtomicU8);
pub(crate) fn blocks_user(state: &Arc<DeliveryState>) -> bool {
    !matches!(state.0.load(Ordering::Acquire), ACKNOWLEDGED | CANCELLED)
}
pub(crate) fn authority_allowed(state: &Arc<DeliveryState>) -> bool {
    matches!(state.0.load(Ordering::Acquire), ATTACHED | ENDING)
}
pub(crate) fn saving(state: &Arc<DeliveryState>) -> bool {
    state.0.load(Ordering::Acquire) == SAVING
}
fn abandon(state: &Arc<DeliveryState>) {
    loop {
        let old = state.0.load(Ordering::Acquire);
        let next = match old {
            RESERVED => CANCELLED,
            ATTACHED | ENDING | SAVING | AWAITING_ACK | RETIRING => FAILED,
            _ => return,
        };
        if state
            .0
            .compare_exchange(old, next, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            return;
        }
    }
}
struct Shared {
    state: Arc<DeliveryState>,
    result: RefCell<Option<Result<ConfirmedCheckpoint, SessionError>>>,
    deadline: Instant,
}
pub(crate) struct ReleaseArm(Rc<Shared>);
pub(crate) struct ReleaseReceiver {
    shared: Rc<Shared>,
    transferred: bool,
}
#[must_use]
pub(crate) struct DeliveryTicket {
    state: Arc<DeliveryState>,
    checkpoint: ConfirmedCheckpoint,
    acknowledged: bool,
}
impl Drop for DeliveryTicket {
    fn drop(&mut self) {
        if !self.acknowledged {
            abandon(&self.state);
        }
    }
}
fn same_delivery(
    ticket: &Arc<DeliveryState>,
    resident: &Arc<DeliveryState>,
    admission: &Arc<DeliveryState>,
) -> bool {
    Arc::ptr_eq(ticket, resident) && Arc::ptr_eq(ticket, admission)
}

#[cfg(test)]
mod retirement_identity_tests {
    use super::*;
    #[test]
    fn release_receiver_refuses_cross_pair_without_consuming_either() {
        let (receiver_a, arm_a) = channel(Instant::now());
        let (receiver_b, arm_b) = channel(Instant::now());
        assert!(receiver_a.matches_arm(&arm_a));
        assert!(!receiver_a.matches_arm(&arm_b));
        assert!(receiver_b.matches_arm(&arm_b));
        assert!(arm_a.is_reserved());
        assert!(arm_b.is_reserved());
    }
    #[test]
    fn unattached_cancel_changes_only_reserved_and_refuses_attached() {
        let (_receiver, arm) = channel(Instant::now());
        assert!(arm.is_reserved());
        assert!(arm.cancel_unattached());
        assert!(!blocks_user(arm.state()));
        assert!(!arm.cancel_unattached());
        let (_receiver, arm) = channel(Instant::now());
        assert!(arm.attach());
        assert!(!arm.cancel_unattached());
        assert!(blocks_user(arm.state()));
    }
    #[test]
    fn synthetic_attempt_identity_rejects_cross_resident_and_cross_admission() {
        let a = Arc::new(DeliveryState(AtomicU8::new(AWAITING_ACK)));
        let b = Arc::new(DeliveryState(AtomicU8::new(AWAITING_ACK)));
        assert!(same_delivery(&a, &a, &a));
        assert!(!same_delivery(&a, &b, &a));
        assert!(!same_delivery(&a, &a, &b));
        assert!(blocks_user(&a));
        a.0.store(RETIRING, Ordering::Release);
        assert!(blocks_user(&a));
        abandon(&a);
        assert!(blocks_user(&a));
        assert_eq!(a.0.load(Ordering::Acquire), FAILED);
    }
}
impl DeliveryTicket {
    pub(crate) fn begin_retirement(
        &self,
        resident: &Arc<DeliveryState>,
        admission: &Arc<DeliveryState>,
        generation: Option<u64>,
        _permit: crate::session_pipeline::RetirementPermit,
    ) -> Result<(), SessionError> {
        if self.acknowledged
            || !same_delivery(&self.state, resident, admission)
            || generation != Some(self.checkpoint.generation())
        {
            return Err(SessionError::Policy);
        }
        self.state
            .0
            .compare_exchange(AWAITING_ACK, RETIRING, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| SessionError::Policy)?;
        Ok(())
    }
    pub(crate) fn finish_retirement(
        mut self,
        _permit: crate::session_pipeline::RetirementPermit,
    ) -> Result<ConfirmedCheckpoint, SessionError> {
        self.state
            .0
            .compare_exchange(RETIRING, ACKNOWLEDGED, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| SessionError::Policy)?;
        self.acknowledged = true;
        Ok(self.checkpoint)
    }
}

fn channel(deadline: Instant) -> (ReleaseReceiver, ReleaseArm) {
    let shared = Rc::new(Shared {
        state: Arc::new(DeliveryState(AtomicU8::new(RESERVED))),
        result: RefCell::new(None),
        deadline,
    });
    (
        ReleaseReceiver {
            shared: shared.clone(),
            transferred: false,
        },
        ReleaseArm(shared),
    )
}
#[cfg(test)]
pub(crate) fn test_channel(deadline: Instant) -> (ReleaseReceiver, ReleaseArm) {
    channel(deadline)
}
impl Drop for ReleaseReceiver {
    fn drop(&mut self) {
        if !self.transferred {
            abandon(&self.shared.state);
        }
    }
}
impl ReleaseReceiver {
    fn matches_arm(&self, arm: &ReleaseArm) -> bool {
        Arc::ptr_eq(&self.shared.state, arm.state())
    }
    pub(crate) fn take(mut self) -> Option<Result<DeliveryTicket, SessionError>> {
        let result = self.shared.result.try_borrow_mut().ok()?.take()?;
        match result {
            Ok(checkpoint) => {
                if self.shared.state.0.load(Ordering::Acquire) != AWAITING_ACK {
                    return None;
                }
                self.transferred = true;
                Some(Ok(DeliveryTicket {
                    state: self.shared.state.clone(),
                    checkpoint,
                    acknowledged: false,
                }))
            }
            Err(error) => {
                self.transferred = true;
                Some(Err(error))
            }
        }
    }
}
impl ReleaseArm {
    pub(crate) fn state(&self) -> &Arc<DeliveryState> {
        &self.0.state
    }
    pub(crate) fn is_reserved(&self) -> bool {
        self.0.state.0.load(Ordering::Acquire) == RESERVED
    }
    fn cancel_unattached(&self) -> bool {
        self.0.state.0.compare_exchange(RESERVED, CANCELLED, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }
    pub(crate) fn attach(&self) -> bool {
        self.0
            .state
            .0
            .compare_exchange(RESERVED, ATTACHED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }
    pub(crate) fn begin_end(&self) -> bool {
        self.0
            .state
            .0
            .compare_exchange(ATTACHED, ENDING, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }
    pub(crate) fn end_failed(&self) {
        let _ =
            self.0
                .state
                .0
                .compare_exchange(ENDING, ATTACHED, Ordering::AcqRel, Ordering::Acquire);
    }
    pub(crate) fn begin_save(&self) -> Option<Instant> {
        self.0
            .state
            .0
            .compare_exchange(ENDING, SAVING, Ordering::AcqRel, Ordering::Acquire)
            .ok()?;
        Some(self.0.deadline)
    }
    pub(crate) fn finish(&self, result: Result<ConfirmedCheckpoint, SessionError>) -> bool {
        let Ok(mut slot) = self.0.result.try_borrow_mut() else {
            abandon(&self.0.state);
            return false;
        };
        if slot.is_some() || self.0.state.0.load(Ordering::Acquire) != SAVING {
            abandon(&self.0.state);
            return false;
        }
        let target = if result.is_ok() { AWAITING_ACK } else { FAILED };
        *slot = Some(result);
        if self
            .0
            .state
            .0
            .compare_exchange(SAVING, target, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            abandon(&self.0.state);
            return false;
        }
        true
    }
    pub(crate) fn abandon(&self) {
        abandon(&self.0.state);
    }
}
impl Drop for ReleaseArm {
    fn drop(&mut self) {
        if self.0.state.0.load(Ordering::Acquire) != AWAITING_ACK {
            abandon(&self.0.state);
        }
    }
}

/// Unattached configuration custody. This value grants no Play or release;
/// the admission owner remains borrowed by the actual transport in `core`.
#[must_use = "configuration and native terminal custody remain unresolved"]
pub struct ConfigOnlyPreattached<'r, T: ironleaf_java::driver::BoundedTransport> {
    pub(crate) core: ironleaf_host::diagnostic_connection::ConfigurationOnly<T>,
    pub(crate) native: crate::session_pipeline::TakenNativeCustody,
    pub(crate) arm: ReleaseArm,
    pub(crate) receiver: Option<ReleaseReceiver>,
    pub(crate) pair_conflict: bool,
    pub(crate) resident: &'r mut ResidentSurvivalSession,
}
impl<T: ironleaf_java::driver::BoundedTransport> ConfigOnlyPreattached<'_, T> {
    /// Compare the real native resolver and reserved resident arm. This is
    /// local custody consistency, not authentication or peer delivery.
    pub fn is_consistent(&self) -> bool {
        !self.pair_conflict
            && self.native.matches_configuration(&self.core)
            && self.native.matches_resident(self.resident)
            && self.resident.matches_reserved_release_arm(&self.arm)
            && self.receiver.as_ref().is_some_and(|receiver| receiver.matches_arm(&self.arm))
    }
    /// Cancel only the original RESERVED arm and stop local transport. The
    /// retained core and receiver remain unresolved; this is not Released.
    pub fn cancel_unattached(&mut self) -> bool {
        if !self.is_consistent() || !self.arm.cancel_unattached() {
            return false;
        }
        self.core.stop_local();
        true
    }
}

#[must_use]
#[allow(dead_code, clippy::large_enum_variant)]
pub(crate) enum ControlledResidentAttempt<'a, 'r> {
    AdmissionRefused(AdmissionError),
    Unstarted {
        custody: crate::session_pipeline::NativeCustodySlot<
            crate::session_pipeline::UnstartedNativeCustody<ResidentAuthority<'r>>,
        >,
        receiver: ReleaseReceiver,
    },
    BootstrapRefused {
        custody: crate::session_pipeline::NativeCustodySlot<
            crate::session_pipeline::ControlledBootstrapCustody<ResidentAuthority<'r>>,
        >,
        receiver: ReleaseReceiver,
    },
    PreAuthority {
        custody: crate::session_pipeline::NativeCustodySlot<
            crate::session_pipeline::ControlledPreAuthorityCustody,
        >,
        receiver: ReleaseReceiver,
    },
    ArmBorrow {
        custody: crate::session_pipeline::NativeCustodySlot<
            crate::session_pipeline::ControlledArmBorrowCustody<'r>,
        >,
        receiver: ReleaseReceiver,
    },
    ConfigurationRetained {
        state: Box<ConfigOnlyPreattached<'r, BoundedEncryptedTransport<'a>>>,
        extra_receiver: Option<ReleaseReceiver>,
    },
    NativeBlocked {
        connection: BoundedConnection<BoundedEncryptedTransport<'a>, ResidentAuthority<'r>>,
        taken: Option<crate::session_pipeline::TakenNativeCustody>,
        receiver: ReleaseReceiver,
        session_result: Result<(), LaunchError>,
    },
    Released {
        session_result: Result<(), LaunchError>,
        checkpoint: Option<Result<DeliveryTicket, SessionError>>,
    },
    Blocked(Blocked<'a, 'r>),
}

#[allow(dead_code)]
pub(crate) enum ControlledResidentEntryError {
    Resident {
        custody: crate::session_pipeline::NativeCustodySlot<ResidentEntryCustody>,
    },
    Socket {
        error: ControlledSocketEntryError,
        receiver: ReleaseReceiver,
    },
}
pub(crate) struct ResidentEntryCustody {
    purpose: crate::session_pipeline::ControlledPurpose,
    error: SessionError,
    _input: ControlledSocketInput,
    _arm: ReleaseArm,
    _receiver: ReleaseReceiver,
}
impl std::fmt::Debug for ControlledResidentEntryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Resident { custody } => f
                .debug_struct("Resident")
                .field("error", &custody.retained().map(|value| &value.error))
                .field("purpose", &custody.retained().map(|value| value.purpose))
                .field("input_arm_receiver_retained", &true)
                .finish(),
            Self::Socket { error, .. } => f
                .debug_struct("Socket")
                .field("error", error)
                .field("receiver_retained", &true)
                .finish(),
        }
    }
}
/// Connection and receiver remain together and cannot be separately extracted.
#[allow(dead_code)]
pub(crate) struct Blocked<'a, 'r> {
    connection: BoundedConnection<BoundedEncryptedTransport<'a>, ResidentAuthority<'r>>,
    receiver: ReleaseReceiver,
    error: Option<BootstrapError>,
    session_result: Result<(), LaunchError>,
}
impl<'a, 'r> Blocked<'a, 'r> {
    /// Retry only the original closed-release operation, preserving all owned
    /// connection and receiver state if the release is still blocked.
    #[allow(dead_code)]
    pub(crate) fn retry(self) -> ControlledResidentAttempt<'a, 'r> {
        let Self {
            connection,
            receiver,
            session_result,
            ..
        } = self;
        match connection.release_closed() {
            Ok(()) => ControlledResidentAttempt::Released {
                session_result,
                checkpoint: receiver.take(),
            },
            Err((connection, error)) => ControlledResidentAttempt::Blocked(Self {
                connection,
                receiver,
                error,
                session_result,
            }),
        }
    }
}
#[allow(dead_code, clippy::too_many_arguments)]
pub(crate) async fn run_one<'a, 'r>(
    slot: &'a mut AdmissionSlot,
    resident: &'r mut ResidentSurvivalSession,
    input: ControlledSocketInput,
    membership: &UuidAllowlist,
    credits: &mut ProjectionCredits,
    stop: Option<&Cancellation>,
) -> Result<ControlledResidentAttempt<'a, 'r>, ControlledResidentEntryError> {
    run_one_requested(slot, resident, input, membership, credits, stop, crate::session_pipeline::ControlledPurpose::Legacy).await
}

pub(crate) async fn run_one_requested<'a, 'r>(
    slot: &'a mut AdmissionSlot,
    resident: &'r mut ResidentSurvivalSession,
    input: ControlledSocketInput,
    membership: &UuidAllowlist,
    credits: &mut ProjectionCredits,
    stop: Option<&Cancellation>,
    purpose: crate::session_pipeline::ControlledPurpose,
) -> Result<ControlledResidentAttempt<'a, 'r>, ControlledResidentEntryError> {
    let resident_custody = crate::session_pipeline::NativeCustodyReservation::reserve();
    let reservations = crate::session_pipeline::ControlledReservations::reserve();
    let (receiver, arm) = channel(input.whole_deadline);
    if let Err(error) = resident.reserve_release_arm(&arm) {
        return Err(ControlledResidentEntryError::Resident {
            custody: resident_custody.retain(ResidentEntryCustody {
                purpose,
                error,
                _input: input,
                _arm: arm,
                _receiver: receiver,
            }),
        });
    }
    let outcome_result = crate::session_pipeline::run_owned_controlled_socket(
        slot,
        resident,
        input,
        membership,
        credits,
        stop,
        (arm, reservations, purpose),
    )
    .await;
    let outcome = match outcome_result {
        Ok(outcome) => outcome,
        Err(error) => return Err(ControlledResidentEntryError::Socket { error, receiver }),
    };
    Ok(match outcome {
        ControlledConnectionOutcome::AdmissionRefused(error) => {
            ControlledResidentAttempt::AdmissionRefused(error)
        }
        ControlledConnectionOutcome::Unstarted(custody) => {
            ControlledResidentAttempt::Unstarted { custody, receiver }
        }
        ControlledConnectionOutcome::BootstrapRefused(custody) => {
            ControlledResidentAttempt::BootstrapRefused { custody, receiver }
        }
        ControlledConnectionOutcome::PreAuthority(custody) => {
            ControlledResidentAttempt::PreAuthority { custody, receiver }
        }
        ControlledConnectionOutcome::ArmBorrow(custody) => {
            ControlledResidentAttempt::ArmBorrow { custody, receiver }
        }
        ControlledConnectionOutcome::ConfigurationRetained(mut state) => {
            // Never replace or drop an existing receiver on an invariant failure.
            let extra_receiver = if state.receiver.is_none() {
                state.receiver = Some(receiver);
                None
            } else {
                state.pair_conflict = true;
                Some(receiver)
            };
            ControlledResidentAttempt::ConfigurationRetained { state, extra_receiver }
        }
        ControlledConnectionOutcome::NativeBlocked {
            connection,
            taken,
            result,
        } => ControlledResidentAttempt::NativeBlocked {
            connection,
            taken,
            receiver,
            session_result: result,
        },
        ControlledConnectionOutcome::Released { result } => ControlledResidentAttempt::Released {
            session_result: result,
            checkpoint: receiver.take(),
        },
        ControlledConnectionOutcome::ReleaseBlocked {
            connection,
            error,
            result,
        } => ControlledResidentAttempt::Blocked(Blocked {
            connection,
            receiver,
            error,
            session_result: result,
        }),
    })
}
