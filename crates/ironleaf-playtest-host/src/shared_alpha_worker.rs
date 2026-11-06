//! Private caller-owned shared configuration worker, not a Ready or live server.
//! Keep this owner and the separately owned admission slot outside every future
//! that borrows them. Dropping either is not closure, settlement or recovery.
use crate::{
    launch::LaunchError,
    session_loop::{
        self, OwnedAdmissionProgress, PairedSharedPreparation, SharedAdmissionSlot,
        SharedCallerAdmission, SharedConfigPreAuth,
    },
    session_pipeline::{
        ControlledSocketInput,
        shared_config_terminal::{SharedConfigPoll, SharedTerminalError, SharedTerminalProgress},
    },
};
use ironleaf_attempt_budget_candidate::Cancellation;
use ironleaf_auth_admission_candidate::AdmissionError;
use ironleaf_host::uuid_allowlist::UuidAllowlist;
use ironleaf_integration::{
    fractional_survival::ControlledMiningPolicy,
    shared_alpha_owner::{
        SharedAlphaOwner, SharedOperationError, SharedResidentDeclaration, SharedV2LoadingHandle,
        SharedV2LoadingIssuer, SharedV2LoadingStartFailure,
    },
};
use ironleaf_storage::host::shared_alpha::shared_alpha_v2::ResumeBundleV2;

/// Preallocated before consuming the real V2 bundle. Every ordinary refusal
/// retains the actual inputs and any model custody; allocation can abort.
#[must_use = "setup refusal retains actual model and input custody"]
pub(crate) struct SharedWorkerStartFailure {
    policy: ControlledMiningPolicy,
    declaration: SharedResidentDeclaration,
    input: Option<Box<ControlledSocketInput>>,
    membership: Option<UuidAllowlist>,
    owner: Option<SharedAlphaOwner>,
    issuer: Option<SharedV2LoadingIssuer>,
    handle: Option<SharedV2LoadingHandle>,
    resume_error: Option<SharedV2LoadingStartFailure>,
    peer_error: Option<SharedOperationError>,
    pair_error: Option<String>,
}

/// Local refusal category; this is not a native or recovery receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SharedWorkerFailureStage {
    Resume,
    Peer,
    Pair,
    Internal,
}
impl SharedWorkerStartFailure {
    pub(crate) fn stage(&self) -> SharedWorkerFailureStage {
        if self.resume_error.is_some() {
            SharedWorkerFailureStage::Resume
        } else if self.peer_error.is_some() {
            SharedWorkerFailureStage::Peer
        } else if self.pair_error.is_some() {
            SharedWorkerFailureStage::Pair
        } else {
            SharedWorkerFailureStage::Internal
        }
    }
    /// Presence diagnostics only; no retained component is extracted.
    pub(crate) fn retained_custody(&self) -> (bool, bool, bool, bool, bool) {
        (
            self.input.is_some(),
            self.membership.is_some(),
            self.owner.is_some(),
            self.issuer.is_some(),
            self.handle.is_some(),
        )
    }
}

/// Owns the actual B owner and issuer and the paired native pre-authentication
/// and terminal state. AdmissionSlot is separately caller-owned to avoid a
/// self-reference when the captured native session borrows it.
#[must_use = "worker custody is not settled by drop"]
pub(crate) struct SharedAlphaWorker<'a> {
    owner: SharedAlphaOwner,
    issuer: SharedV2LoadingIssuer,
    admission: SharedCallerAdmission,
    capsule: SharedConfigPreAuth<'a>,
}
impl<'a> SharedAlphaWorker<'a> {
    /// The declaration is a structural mapping, never authentication. The
    /// actual bounded session, allowlist and qualified factories remain checked
    /// by the native capsule before output. Ordinary allocation may abort.
    pub(crate) fn prepare(
        bundle: ResumeBundleV2,
        policy: ControlledMiningPolicy,
        declaration: SharedResidentDeclaration,
        input: ControlledSocketInput,
        membership: UuidAllowlist,
        stop: &Cancellation,
    ) -> Result<Self, Box<SharedWorkerStartFailure>> {
        let mut failure = Box::new(SharedWorkerStartFailure {
            policy,
            declaration,
            input: Some(Box::new(input)),
            membership: Some(membership),
            owner: None,
            issuer: None,
            handle: None,
            resume_error: None,
            peer_error: None,
            pair_error: None,
        });
        let (mut owner, issuer) = match SharedAlphaOwner::resume_v2_loading(bundle, failure.policy)
        {
            Ok(value) => value,
            Err(error) => {
                failure.resume_error = Some(error);
                return Err(failure);
            }
        };
        let handle = match owner.reserve_v2_loading_peer_borrowed(&issuer, &failure.declaration) {
            Ok(handle) => handle,
            Err(error) => {
                failure.owner = Some(owner);
                failure.issuer = Some(issuer);
                failure.peer_error = Some(error);
                return Err(failure);
            }
        };
        let (input, membership) = match (failure.input.take(), failure.membership.take()) {
            (Some(input), Some(membership)) => (input, membership),
            (input, membership) => {
                failure.input = input;
                failure.membership = membership;
                failure.owner = Some(owner);
                failure.issuer = Some(issuer);
                failure.handle = Some(handle);
                return Err(failure);
            }
        };
        match session_loop::prepare_paired_shared_boxed(input, handle, membership, stop) {
            PairedSharedPreparation::Ready { admission, capsule } => Ok(Self {
                owner,
                issuer,
                admission,
                capsule,
            }),
            PairedSharedPreparation::Refused {
                input,
                handle,
                membership,
                error,
            } => {
                failure.owner = Some(owner);
                failure.issuer = Some(issuer);
                failure.handle = Some(handle);
                failure.input = Some(input);
                failure.membership = Some(membership);
                failure.pair_error = Some(error);
                Err(failure)
            }
        }
    }
    pub(crate) fn poll_admission(&mut self) -> OwnedAdmissionProgress {
        self.admission.poll()
    }
    pub(crate) fn admission_error(&self) -> Option<&LaunchError> {
        self.admission.error()
    }
    /// Explicit local setup cleanup is not a peer receipt or socket-close proof.
    pub(crate) fn release_failed_setup_local(&mut self) -> bool {
        self.admission.release_failed_setup_local()
    }
    pub(crate) fn install_admission(&mut self, slot: &mut SharedAdmissionSlot) -> bool {
        slot.install(&self.capsule, &mut self.admission)
    }
    /// The slot is separate from this owner and must outlive its captured session.
    pub(crate) async fn capture_session(
        &mut self,
        slot: &'a mut SharedAdmissionSlot,
    ) -> Result<(), AdmissionError> {
        slot.capture(&mut self.capsule).await
    }
    pub(crate) fn prepare_ack(&mut self) -> Result<(), AdmissionError> {
        self.capsule.prepare_ack()
    }
    pub(crate) async fn drive_ack(&mut self) -> SharedTerminalProgress {
        self.capsule.drive_ack(&self.owner).await
    }
    pub(crate) fn poll_configuration(&mut self) -> SharedConfigPoll {
        self.capsule.poll_configuration(&self.owner)
    }
    pub(crate) fn terminal_error(&self) -> Option<&SharedTerminalError> {
        self.capsule.terminal_error()
    }
    pub(crate) fn has_retained_loading_custody(&self) -> bool {
        self.owner.has_retained_v2_loading_custody()
    }
}

/// One resumed V2 model for all slots. This is not a session or Play grant.
/// The group must remain owned while any slot has outstanding model custody.
#[must_use = "dropping a group does not settle model or native custody"]
pub(crate) struct SharedAlphaGroup {
    owner: SharedAlphaOwner,
    issuer: SharedV2LoadingIssuer,
}

/// These phases are set only by actual setup or checked B rollback; none is
/// authentication, native closure, or a delivery receipt.
enum SharedGroupFailurePhase {
    Preparing,
    PeerRefused(SharedOperationError),
    PairUnpublished(String),
    PairRolledBack(String),
    Internal,
}
/// Borrowed diagnosis of the exact retained pre-Hello setup refusal.
pub(crate) enum SharedGroupFailureCause<'a> {
    Peer(&'a SharedOperationError),
    Pair(&'a str),
}
impl SharedGroupFailurePhase {
    fn cause(&self) -> Option<SharedGroupFailureCause<'_>> {
        match self {
            Self::PeerRefused(error) => Some(SharedGroupFailureCause::Peer(error)),
            Self::PairUnpublished(error) | Self::PairRolledBack(error) => {
                Some(SharedGroupFailureCause::Pair(error))
            }
            Self::Preparing | Self::Internal => None,
        }
    }
    fn recoverable(&self) -> bool {
        matches!(self, Self::PeerRefused(_) | Self::PairRolledBack(_))
    }
    fn stage(&self) -> SharedWorkerFailureStage {
        match self {
            Self::PeerRefused(_) => SharedWorkerFailureStage::Peer,
            Self::PairUnpublished(_) | Self::PairRolledBack(_) => SharedWorkerFailureStage::Pair,
            Self::Preparing | Self::Internal => SharedWorkerFailureStage::Internal,
        }
    }
}

/// A refused slot retains its exact inputs and any already-issued B handle.
/// The associated owner and issuer remain in the separately held group.
#[must_use = "slot refusal retains input and model custody"]
pub(crate) struct SharedGroupSlotFailure {
    declaration: SharedResidentDeclaration,
    input: Option<Box<ControlledSocketInput>>,
    membership: Option<UuidAllowlist>,
    handle: Option<SharedV2LoadingHandle>,
    phase: SharedGroupFailurePhase,
}

/// Exact pre-Hello inputs recovered without opening a connection or retrying.
/// Original deadlines and policy are retained; later use must revalidate them.
#[must_use = "recovered input still owns its original socket and admission"]
pub(crate) struct RecoveredSharedPreHello {
    declaration: SharedResidentDeclaration,
    input: Box<ControlledSocketInput>,
    membership: UuidAllowlist,
    phase: SharedGroupFailurePhase,
}
impl RecoveredSharedPreHello {
    pub(crate) fn cause(&self) -> Option<SharedGroupFailureCause<'_>> {
        self.phase.cause()
    }
    pub(crate) fn stage(&self) -> SharedWorkerFailureStage {
        self.phase.stage()
    }
    pub(crate) fn into_parts(
        self,
    ) -> (
        SharedResidentDeclaration,
        Box<ControlledSocketInput>,
        UuidAllowlist,
    ) {
        (self.declaration, self.input, self.membership)
    }
}

impl SharedGroupSlotFailure {
    pub(crate) fn cause(&self) -> Option<SharedGroupFailureCause<'_>> {
        self.phase.cause()
    }
    pub(crate) fn stage(&self) -> SharedWorkerFailureStage {
        self.phase.stage()
    }

    /// Presence diagnostics only; no retained component is extracted.
    pub(crate) fn retained_custody(&self) -> (bool, bool, bool) {
        (
            self.input.is_some(),
            self.membership.is_some(),
            self.handle.is_some(),
        )
    }

    /// Recover only after reservation refused before pairing or actual B
    /// rollback succeeded. Any inconsistent or unresolved state returns the
    /// exact same owning failure, including its handle and original inputs.
    pub(crate) fn recover(mut self: Box<Self>) -> Result<RecoveredSharedPreHello, Box<Self>> {
        if !self.phase.recoverable() || self.handle.is_some() {
            return Err(self);
        }
        let (input, membership) = match (self.input.take(), self.membership.take()) {
            (Some(input), Some(membership)) => (input, membership),
            (input, membership) => {
                self.input = input;
                self.membership = membership;
                return Err(self);
            }
        };
        let Self {
            declaration, phase, ..
        } = *self;
        Ok(RecoveredSharedPreHello {
            declaration,
            input,
            membership,
            phase,
        })
    }
}

/// One per-connection native state. The separately held admission slot still
/// outlives any session borrowing it; this does not contain another B owner.
#[must_use = "dropping a slot does not settle native or model custody"]
pub(crate) struct SharedGroupSlot<'a> {
    admission: SharedCallerAdmission,
    capsule: SharedConfigPreAuth<'a>,
}

impl SharedAlphaGroup {
    /// Resume exactly one real bundle. Refusal returns the original B failure
    /// owner; no inferred cleanup, authentication, or readiness is established.
    pub(crate) fn resume(
        bundle: ResumeBundleV2,
        policy: ControlledMiningPolicy,
    ) -> Result<Self, SharedV2LoadingStartFailure> {
        let (owner, issuer) = SharedAlphaOwner::resume_v2_loading(bundle, policy)?;
        Ok(Self { owner, issuer })
    }

    /// Reserve a real peer in this owner, then pair its exact handle with one
    /// native pre-authentication capsule. On refusal the group is retained by
    /// the caller and the failure retains the declaration, input and any handle.
    pub(crate) fn prepare_slot<'a>(
        &mut self,
        declaration: SharedResidentDeclaration,
        input: ControlledSocketInput,
        membership: UuidAllowlist,
        stop: &Cancellation,
    ) -> Result<SharedGroupSlot<'a>, Box<SharedGroupSlotFailure>> {
        let mut failure = Box::new(SharedGroupSlotFailure {
            declaration,
            input: Some(Box::new(input)),
            membership: Some(membership),
            handle: None,
            phase: SharedGroupFailurePhase::Preparing,
        });
        let handle = match self
            .owner
            .reserve_v2_loading_peer_borrowed(&self.issuer, &failure.declaration)
        {
            Ok(handle) => handle,
            Err(error) => {
                failure.phase = SharedGroupFailurePhase::PeerRefused(error);
                return Err(failure);
            }
        };
        let (input, membership) = match (failure.input.take(), failure.membership.take()) {
            (Some(input), Some(membership)) => (input, membership),
            (input, membership) => {
                failure.input = input;
                failure.membership = membership;
                failure.handle = Some(handle);
                failure.phase = SharedGroupFailurePhase::Internal;
                return Err(failure);
            }
        };
        match session_loop::prepare_paired_shared_boxed(input, handle, membership, stop) {
            PairedSharedPreparation::Ready { admission, capsule } => {
                Ok(SharedGroupSlot { admission, capsule })
            }
            PairedSharedPreparation::Refused {
                input,
                handle,
                membership,
                error,
            } => {
                failure.input = Some(input);
                failure.membership = Some(membership);
                failure.handle = Some(handle);
                failure.phase = SharedGroupFailurePhase::PairUnpublished(error);
                Err(failure)
            }
        }
    }

    /// Explicitly undo only a paired-setup refusal, before Hello or any native
    /// output. The B owner validates the original issuer, handle, association
    /// and unpublished state; on refusal the failure retains every input and
    /// the handle. This does not settle a socket, receipt or exposed output.
    pub(crate) fn rollback_pair_refusal(
        &mut self,
        failure: &mut SharedGroupSlotFailure,
    ) -> Result<(), SharedOperationError> {
        if !matches!(failure.phase, SharedGroupFailurePhase::PairUnpublished(_)) {
            return Err(SharedOperationError::Stale);
        }
        self.owner
            .rollback_v2_loading_peer(&self.issuer, &mut failure.handle)?;
        if let SharedGroupFailurePhase::PairUnpublished(error) = &mut failure.phase {
            let retained_error = std::mem::take(error);
            failure.phase = SharedGroupFailurePhase::PairRolledBack(retained_error);
        }
        Ok(())
    }

    pub(crate) fn has_retained_loading_custody(&self) -> bool {
        self.owner.has_retained_v2_loading_custody()
    }
}

impl<'a> SharedGroupSlot<'a> {
    pub(crate) fn poll_admission(&mut self) -> OwnedAdmissionProgress {
        self.admission.poll()
    }
    pub(crate) fn admission_error(&self) -> Option<&LaunchError> {
        self.admission.error()
    }
    pub(crate) fn release_failed_setup_local(&mut self) -> bool {
        self.admission.release_failed_setup_local()
    }
    pub(crate) fn install_admission(&mut self, slot: &mut SharedAdmissionSlot) -> bool {
        slot.install(&self.capsule, &mut self.admission)
    }
    pub(crate) async fn capture_session(
        &mut self,
        slot: &'a mut SharedAdmissionSlot,
    ) -> Result<(), AdmissionError> {
        slot.capture(&mut self.capsule).await
    }
    pub(crate) fn prepare_ack(&mut self) -> Result<(), AdmissionError> {
        self.capsule.prepare_ack()
    }
    /// C rechecks the real same-session seal and B structural handle against
    /// the supplied group's actual owner before and after ACK output.
    pub(crate) async fn drive_ack(&mut self, group: &SharedAlphaGroup) -> SharedTerminalProgress {
        self.capsule.drive_ack(&group.owner).await
    }
    pub(crate) fn poll_configuration(&mut self, group: &SharedAlphaGroup) -> SharedConfigPoll {
        self.capsule.poll_configuration(&group.owner)
    }
    pub(crate) fn terminal_error(&self) -> Option<&SharedTerminalError> {
        self.capsule.terminal_error()
    }
}

#[cfg(test)]
mod recovery_phase_tests {
    use super::*;
    #[test]
    fn only_refused_or_checked_rollback_phases_permit_recovery() {
        assert!(!SharedGroupFailurePhase::Preparing.recoverable());
        assert!(!SharedGroupFailurePhase::Internal.recoverable());
        assert!(!SharedGroupFailurePhase::PairUnpublished("synthetic".into()).recoverable());
        assert!(SharedGroupFailurePhase::PeerRefused(SharedOperationError::Stale).recoverable());
        assert!(SharedGroupFailurePhase::PairRolledBack("synthetic".into()).recoverable());
    }
}
