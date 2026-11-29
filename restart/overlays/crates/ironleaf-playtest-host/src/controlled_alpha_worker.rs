//! Caller-owned controlled preparation; no listener, Ready, or authentication grant.
//! The admission slot and resident live in separate caller-owned locations. This
//! owner must itself outlive any future borrowing it; dropping it is not settlement.
use crate::{
    controlled_resident_loop::{ConfigOnlyPreAuthCapsule, ConfigOnlyResultSlot},
    launch::LaunchError,
    session_loop::{
        self, ControlledCallerAdmission, OwnedAdmissionProgress, PairedControlledPreparation,
    },
    session_pipeline::{
        AdmissionSlot, BoundedEncryptedTransport, ConfigAckOutcome, ControlledSocketInput,
    },
    survival_session::{ResidentSurvivalSession, SessionError},
};
use ironleaf_attempt_budget_candidate::Cancellation;
use ironleaf_auth_admission_candidate::AdmissionError;
use ironleaf_host::uuid_allowlist::UuidAllowlist;
use ironleaf_integration::section_projection::ProjectionCredits;

/// The real input is returned on preparation refusal, never reconstructed.
#[must_use]
pub(crate) enum ControlledWorkerPreparation<'a, 'r> {
    Ready(ControlledAlphaWorker<'a, 'r>),
    Refused {
        input: Box<ControlledSocketInput>,
        error: std::borrow::Cow<'static, str>,
    },
}

/// Retains the paired pre-Hello admission and the actual phase/release owners.
/// External admission slot and resident must outlive any returned custody.
#[must_use = "worker custody remains unresolved on drop"]
pub(crate) struct ControlledAlphaWorker<'a, 'r> {
    admission: ControlledCallerAdmission<'a>,
    capsule: ConfigOnlyPreAuthCapsule<'a, 'r>,
}
impl<'a, 'r> ControlledAlphaWorker<'a, 'r> {
    pub(crate) fn prepare(input: ControlledSocketInput) -> ControlledWorkerPreparation<'a, 'r> {
        match session_loop::prepare_paired_controlled(input) {
            PairedControlledPreparation::Ready { admission, capsule } => {
                ControlledWorkerPreparation::Ready(Self { admission, capsule })
            }
            PairedControlledPreparation::Refused { input, error } => {
                ControlledWorkerPreparation::Refused { input, error }
            }
        }
    }
    /// The actual capsule enforces one-shot binding to the resident's arm.
    pub(crate) fn reserve_resident(
        &mut self,
        resident: &mut ResidentSurvivalSession,
    ) -> Result<(), SessionError> {
        self.capsule.reserve_resident(resident)
    }
    pub(crate) fn poll_admission(&mut self, stop: Option<&Cancellation>) -> OwnedAdmissionProgress {
        self.admission.poll_step(stop)
    }
    pub(crate) fn admission_error(&self) -> Option<&LaunchError> {
        self.admission.error()
    }
    /// Release only retained setup-failure resources locally. This does not
    /// establish peer receipt, socket closure, or permission to retry.
    pub(crate) fn release_failed_setup_local(&mut self) -> bool {
        self.admission.release_failed_setup_local()
    }
    /// Install only the exact completed same-plan admission in the caller's slot.
    pub(crate) fn install_completed(
        &mut self,
        slot: &mut AdmissionSlot,
        stop: Option<&Cancellation>,
    ) -> bool {
        self.capsule
            .install_admission(slot, &mut self.admission, stop)
    }
    /// The outer caller retains both this worker and the slot while this future
    /// borrows them. Dropping the future is not closure or settlement.
    pub(crate) async fn capture_session(
        &mut self,
        slot: &'a mut AdmissionSlot,
        resident: &ResidentSurvivalSession,
        stop: Option<&Cancellation>,
    ) -> Result<(), AdmissionError> {
        slot.capture_config_session_into(&mut self.capsule, resident, stop)
            .await
    }
    pub(crate) fn prepare_ack(
        &mut self,
        resident: &'r mut ResidentSurvivalSession,
        membership: &UuidAllowlist,
        credits: &ProjectionCredits,
        stop: Option<&Cancellation>,
    ) -> Result<(), AdmissionError> {
        self.capsule
            .prepare_ack(resident, membership, credits, stop)
    }
    pub(crate) async fn drive_ack(
        &mut self,
        stop: Option<&Cancellation>,
    ) -> Result<ConfigAckOutcome, AdmissionError> {
        self.capsule.drive_ack(stop).await
    }
    /// Moves the actual retained phase and receiver together, at most once.
    pub(crate) fn take_retained_result(
        &mut self,
    ) -> Option<ConfigOnlyResultSlot<'r, BoundedEncryptedTransport<'a>>> {
        self.capsule.take_retained_result()
    }
}
