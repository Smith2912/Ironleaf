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
    fn vacant_config_slot_retains_duplicate_receivers_and_never_cancels() -> Result<(), &'static str>
    {
        struct Script;
        impl ironleaf_java::driver::CandidateTransport for Script {
            fn read(
                &mut self,
                _: &mut [u8],
            ) -> Result<ironleaf_java::driver::ReadResult, ironleaf_java::driver::TransportFault>
            {
                Ok(ironleaf_java::driver::ReadResult::Pending)
            }
            fn write(
                &mut self,
                _: &[u8],
            ) -> Result<ironleaf_java::driver::WriteResult, ironleaf_java::driver::TransportFault>
            {
                Ok(ironleaf_java::driver::WriteResult::Pending)
            }
        }
        impl ironleaf_java::driver::BoundedTransport for Script {
            fn begin_play(&mut self) -> Result<(), ironleaf_java::driver::TransportFault> {
                Ok(())
            }
            fn before_action(&mut self) -> Result<(), ironleaf_java::driver::TransportFault> {
                Ok(())
            }
        }
        let (first, arm_a) = channel(Instant::now());
        let (second, arm_b) = channel(Instant::now());
        let slot =
            crate::session_pipeline::ConfigPhaseSlot::try_reserve().map_err(|_| "reserve")?;
        let original_slot = &*slot as *const _;
        let mut owner = ConfigOnlyResultSlot::<Script>::new(slot);
        assert!(std::ptr::eq(original_slot, &*owner.slot));
        assert!(matches!(
            owner.poll_configuration(),
            RetainedConfigPoll::Unavailable
        ));
        assert!(owner.attach_receiver(first).is_ok());
        assert!(matches!(
            owner.poll_configuration(),
            RetainedConfigPoll::Unavailable
        ));
        let second = owner
            .attach_receiver(second)
            .err()
            .ok_or("duplicate receiver accepted")?;
        assert!(owner.pair_conflict);
        assert!(
            owner
                .receiver
                .as_ref()
                .is_some_and(|receiver| receiver.matches_arm(&arm_a))
        );
        assert!(second.matches_arm(&arm_b));
        assert!(!owner.cancel_unattached());
        assert!(arm_a.is_reserved());
        assert!(arm_b.is_reserved());
        Ok(())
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

pub(crate) fn channel(deadline: Instant) -> (ReleaseReceiver, ReleaseArm) {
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
    pub(crate) fn matches_arm(&self, arm: &ReleaseArm) -> bool {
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
        self.0
            .state
            .0
            .compare_exchange(RESERVED, CANCELLED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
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

#[cfg(test)]
pub(crate) use crate::session_loop::ConfigOnlyPreAuthCapsule;

/// Unattached configuration custody. This value grants no Play or release;
/// the admission owner remains borrowed by the actual transport in `core`.
#[must_use = "configuration and native terminal custody remain unresolved"]
pub struct ConfigOnlyPreattached<'r, T: ironleaf_java::driver::BoundedTransport> {
    pub(crate) core: crate::session_pipeline::ConfigCore<T>,
    pub(crate) native: crate::session_pipeline::TakenNativeCustody,
    pub(crate) arm: ReleaseArm,
    pub(crate) resident: &'r mut ResidentSurvivalSession,
    pub(crate) _plan: crate::assembly::ControlledConnectionPlan,
    pub(crate) _login_frame: Vec<u8>,
    pub(crate) _login_written: usize,
    pub(crate) _credits_cells: usize,
    pub(crate) _credits_comparisons: usize,
    pub(crate) poll_error: Option<ironleaf_host::diagnostic_connection::DiagnosticError>,
}

/// The exact preallocated slot carries all phase owners, including on failure.
/// This is not a delivery, authentication, readiness, or release receipt.
#[must_use = "configuration-only custody remains unresolved"]
pub struct ConfigOnlyResultSlot<'r, T: ironleaf_java::driver::BoundedTransport> {
    pub(crate) slot: crate::session_pipeline::ConfigPhaseSlot<'r, T>,
    receiver: Option<ReleaseReceiver>,
    pair_conflict: bool,
}
/// A local configuration poll observation, not Ready or peer receipt.
#[derive(Debug)]
pub enum RetainedConfigPoll {
    Progress(ironleaf_host::diagnostic_connection::ConfigurationOnlyProgress),
    Faulted,
    Unavailable,
}
impl<'r, T: ironleaf_java::driver::BoundedTransport> ConfigOnlyResultSlot<'r, T> {
    pub(crate) fn new(slot: crate::session_pipeline::ConfigPhaseSlot<'r, T>) -> Self {
        Self {
            slot,
            receiver: None,
            pair_conflict: false,
        }
    }
    #[cfg(test)]
    pub(crate) fn new_with_receiver(
        slot: crate::session_pipeline::ConfigPhaseSlot<'r, T>,
        receiver: ReleaseReceiver,
    ) -> Self {
        Self {
            slot,
            receiver: Some(receiver),
            pair_conflict: false,
        }
    }
    fn attach_receiver(&mut self, receiver: ReleaseReceiver) -> Result<(), ReleaseReceiver> {
        if self.receiver.is_none() {
            self.receiver = Some(receiver);
            Ok(())
        } else {
            self.pair_conflict = true;
            Err(receiver)
        }
    }
    /// Poll the same retained core only after the real receiver, native seal,
    /// host fence and reserved resident arm agree. The first poll error remains
    /// in the owner and blocks further polling; it is not a delivery receipt.
    pub fn poll_configuration(&mut self) -> RetainedConfigPoll {
        if self.pair_conflict {
            return RetainedConfigPoll::Unavailable;
        }
        let Some(receiver) = self.receiver.as_ref() else {
            return RetainedConfigPoll::Unavailable;
        };
        let Some(crate::session_pipeline::ConfigOnlyPhase::Prepared(storage)) = self.slot.as_mut()
        else {
            return RetainedConfigPoll::Unavailable;
        };
        let Some(state) = storage.get_mut() else {
            return RetainedConfigPoll::Unavailable;
        };
        if state.poll_error.is_some() {
            return RetainedConfigPoll::Faulted;
        }
        if !state.native.matches_config_core(&state.core)
            || !state.native.matches_resident(state.resident)
            || !state.resident.matches_reserved_release_arm(&state.arm)
            || !receiver.matches_arm(&state.arm)
        {
            return RetainedConfigPoll::Unavailable;
        }
        match state.core.poll() {
            Ok(progress) => RetainedConfigPoll::Progress(progress),
            Err(error) => {
                state.poll_error = Some(error);
                RetainedConfigPoll::Faulted
            }
        }
    }
    /// The exact first core error, if observed; it remains owned here.
    pub fn configuration_error(
        &self,
    ) -> Option<&ironleaf_host::diagnostic_connection::DiagnosticError> {
        match self.slot.as_ref() {
            Some(crate::session_pipeline::ConfigOnlyPhase::Prepared(storage)) => {
                storage.get().and_then(|state| state.poll_error.as_ref())
            }
            _ => None,
        }
    }
    /// Observe a retained preparation refusal without taking transport or terminal custody.
    pub fn host_preparation_error(
        &self,
    ) -> Option<&ironleaf_host::diagnostic_connection::DiagnosticError> {
        match self.slot.as_ref() {
            Some(crate::session_pipeline::ConfigOnlyPhase::HostBuildFailed(failure)) => {
                Some(failure.host.error())
            }
            _ => None,
        }
    }
    /// Only a prepared core with matching retained identities may be cancelled.
    /// A failure, missing or duplicate receiver remains held and unchanged.
    pub fn cancel_unattached(&mut self) -> bool {
        if self.pair_conflict {
            return false;
        }
        let Some(receiver) = self.receiver.as_ref() else {
            return false;
        };
        let Some(crate::session_pipeline::ConfigOnlyPhase::Prepared(storage)) = self.slot.as_mut()
        else {
            return false;
        };
        let Some(state) = storage.get_mut() else {
            return false;
        };
        if !state.native.matches_config_core(&state.core)
            || !state.native.matches_resident(state.resident)
            || !state.resident.matches_reserved_release_arm(&state.arm)
            || !receiver.matches_arm(&state.arm)
            || !state.arm.cancel_unattached()
        {
            return false;
        }
        state.core.stop_local();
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
        state: ConfigOnlyResultSlot<'r, BoundedEncryptedTransport<'a>>,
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
    /// An impossible missing outer slot retains the actual release receiver.
    MissingConfigSlot { receiver: ReleaseReceiver },
}
pub(crate) struct ResidentEntryCustody {
    _purpose: crate::session_pipeline::ControlledPurpose,
    _error: SessionError,
    _input: ControlledSocketInput,
    _arm: ReleaseArm,
    _receiver: ReleaseReceiver,
}
impl std::fmt::Debug for ControlledResidentEntryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Resident { custody } => f
                .debug_struct("Resident")
                .field("error", &custody.retained().map(|value| &value._error))
                .field("purpose", &custody.retained().map(|value| value._purpose))
                .field("input_arm_receiver_retained", &true)
                .finish(),
            Self::MissingConfigSlot { .. } => {
                f.write_str("MissingConfigSlot { receiver: retained }")
            }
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
    run_one_requested(
        slot,
        resident,
        input,
        membership,
        credits,
        stop,
        crate::session_pipeline::ControlledPurpose::Legacy,
    )
    .await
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
    let (receiver, arm) = channel(input.whole_deadline);
    let phase = if purpose == crate::session_pipeline::ControlledPurpose::ConfigurationOnly {
        match crate::session_pipeline::ConfigPhaseSlot::try_reserve() {
            Ok(phase) => Some(phase),
            Err(()) => {
                return Err(ControlledResidentEntryError::Resident {
                    custody: resident_custody.retain(ResidentEntryCustody {
                        _purpose: purpose,
                        _error: SessionError::Policy,
                        _input: input,
                        _arm: arm,
                        _receiver: receiver,
                    }),
                });
            }
        }
    } else {
        None
    };
    let host = if let Some(phase) = phase.as_ref() {
        match ironleaf_host::diagnostic_connection::VacantFencedCore::try_reserve(
            phase.remaining_core_bytes(),
        ) {
            Ok(host) => Some(host),
            Err(error) => {
                return Err(ControlledResidentEntryError::Resident {
                    custody: resident_custody.retain(ResidentEntryCustody {
                        _purpose: purpose,
                        _error: if matches!(error, ironleaf_host::diagnostic_connection::DiagnosticError::AllocationCapacity) { SessionError::Allocation } else { SessionError::Policy },
                        _input: input,
                        _arm: arm,
                        _receiver: receiver,
                    }),
                });
            }
        }
    } else {
        None
    };
    let cipher_budget = if let (Some(phase), Some(host)) = (phase.as_ref(), host.as_ref()) {
        phase
            .remaining_core_bytes()
            .saturating_sub(host.reserved_core_bytes().unwrap_or(usize::MAX))
    } else {
        64 * 1024
    };
    let cipher_buffers =
        match ironleaf_cipher_cutover_candidate::CipherBufferReservation::try_reserve(cipher_budget)
        {
            Ok(buffers) => Some(buffers),
            Err(_) => {
                return Err(ControlledResidentEntryError::Resident {
                    custody: resident_custody.retain(ResidentEntryCustody {
                        _purpose: purpose,
                        _error: SessionError::Allocation,
                        _input: input,
                        _arm: arm,
                        _receiver: receiver,
                    }),
                });
            }
        };
    let plan_budget = cipher_budget.saturating_sub(
        cipher_buffers
            .as_ref()
            .and_then(|buffers| buffers.reserved_bytes())
            .unwrap_or(usize::MAX),
    );
    let guarded_plan = match crate::session_pipeline::GuardedPlanStorage::try_reserve(plan_budget) {
        Ok(slot) => Some(slot),
        Err(()) => {
            return Err(ControlledResidentEntryError::Resident {
                custody: resident_custody.retain(ResidentEntryCustody {
                    _purpose: purpose,
                    _error: SessionError::Allocation,
                    _input: input,
                    _arm: arm,
                    _receiver: receiver,
                }),
            });
        }
    };
    let mut reservations =
        crate::session_pipeline::ControlledReservations::reserve_for(purpose, phase, host);
    reservations.cipher_buffers = cipher_buffers;
    reservations.guarded_plan = guarded_plan;
    // This allocation remains in this outer owner while nested ACK work borrows it.
    let mut config_slot = reservations.take_config_slot();
    if let Err(error) = resident.reserve_release_arm(&arm) {
        return Err(ControlledResidentEntryError::Resident {
            custody: resident_custody.retain(ResidentEntryCustody {
                _purpose: purpose,
                _error: error,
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
        (arm, reservations, purpose, config_slot.as_mut()),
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
        ControlledConnectionOutcome::ConfigurationCompleted => {
            let Some(slot) = config_slot.take() else {
                return Err(ControlledResidentEntryError::MissingConfigSlot { receiver });
            };
            let mut state = ConfigOnlyResultSlot::new(slot);
            let extra_receiver = state.attach_receiver(receiver).err();
            ControlledResidentAttempt::ConfigurationRetained {
                state,
                extra_receiver,
            }
        }
        ControlledConnectionOutcome::ConfigurationRetained(mut state) => {
            let extra_receiver = state.attach_receiver(receiver).err();
            ControlledResidentAttempt::ConfigurationRetained {
                state,
                extra_receiver,
            }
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
