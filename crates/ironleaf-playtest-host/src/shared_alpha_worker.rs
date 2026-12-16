//! Private caller-owned shared configuration worker, not a Ready or live server.
//! Keep this owner and the separately owned admission slot outside every future
//! that borrows them. Dropping either is not closure, settlement or recovery.
#[cfg(test)]
use crate::launch::LaunchError;
use crate::{
    session_loop::{
        self, OwnedAdmissionProgress, PairedSharedPreparation, SharedAdmissionSlot,
        SharedCallerAdmission, SharedConfigPreAuth,
    },
    session_pipeline::{
        ControlledSocketInput,
        shared_config_terminal::{
            PreparedClosedItemResync, SharedConfigPoll, SharedTerminalError, SharedTerminalProgress,
        },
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

#[cfg(test)]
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
    pair_error: Option<std::borrow::Cow<'static, str>>,
}

#[cfg(test)]
/// Local refusal category; this is not a native or recovery receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SharedWorkerFailureStage {
    Resume,
    Peer,
    Pair,
    Internal,
}
#[cfg(test)]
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

#[cfg(test)]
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
#[cfg(test)]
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
    clock: Option<ironleaf_host::shared_play_ingress::SharedGroupClock>,
    pending_motion: Option<ironleaf_integration::shared_alpha_owner::CommittedSharedGroupMotion>,
    pending_item_credit: Option<ironleaf_integration::shared_alpha_owner::SharedItemTickCredit>,
    pending_items: Option<ironleaf_integration::shared_alpha_owner::CommittedSharedItems>,
    item_ingress_fault: bool,
    retiring_permits: [Option<ironleaf_integration::shared_alpha_owner::SharedResidentPermit>; 2],
    closed_transfers:
        [Option<ironleaf_integration::shared_loading_transfer::LoadingTransferIdentity>; 2],
}

/// These phases are set only by actual setup or checked B rollback; none is
/// authentication, native closure, or a delivery receipt.
enum SharedGroupFailurePhase {
    Preparing,
    PeerRefused {
        _cause: SharedOperationError,
    },
    PairUnpublished {
        _cause: std::borrow::Cow<'static, str>,
    },
    #[cfg(test)]
    PairRolledBack(std::borrow::Cow<'static, str>),
    Internal,
}
#[cfg(test)]
/// Borrowed diagnosis of the exact retained pre-Hello setup refusal.
pub(crate) enum SharedGroupFailureCause<'a> {
    Peer(&'a SharedOperationError),
    Pair(&'a str),
}
#[cfg(test)]
impl SharedGroupFailurePhase {
    fn cause(&self) -> Option<SharedGroupFailureCause<'_>> {
        match self {
            Self::PeerRefused { _cause: error } => Some(SharedGroupFailureCause::Peer(error)),
            Self::PairUnpublished { _cause: error } | Self::PairRolledBack(error) => {
                Some(SharedGroupFailureCause::Pair(error))
            }
            Self::Preparing | Self::Internal => None,
        }
    }
    fn recoverable(&self) -> bool {
        matches!(
            self,
            Self::PeerRefused { _cause: _ } | Self::PairRolledBack(_)
        )
    }
    fn stage(&self) -> SharedWorkerFailureStage {
        match self {
            Self::PeerRefused { _cause: _ } => SharedWorkerFailureStage::Peer,
            Self::PairUnpublished { _cause: _ } | Self::PairRolledBack(_) => {
                SharedWorkerFailureStage::Pair
            }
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

#[cfg(test)]
/// Exact pre-Hello inputs recovered without opening a connection or retrying.
/// Original deadlines and policy are retained; later use must revalidate them.
#[must_use = "recovered input still owns its original socket and admission"]
pub(crate) struct RecoveredSharedPreHello {
    declaration: SharedResidentDeclaration,
    input: Box<ControlledSocketInput>,
    membership: UuidAllowlist,
    phase: SharedGroupFailurePhase,
}
#[cfg(test)]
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

#[cfg(test)]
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
        Ok(Self {
            owner,
            issuer,
            clock: None,
            pending_motion: None,
            pending_item_credit: None,
            pending_items: None,
            item_ingress_fault: false,
            retiring_permits: [None, None],
            closed_transfers: [None, None],
        })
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
        context_bytes: usize,
        binding: crate::session_loop::ControlledPlanBinding,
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
                failure.phase = SharedGroupFailurePhase::PeerRefused { _cause: error };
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
        match session_loop::prepare_paired_shared_boxed_with_context(
            input,
            handle,
            membership,
            stop,
            context_bytes,
            Some(binding),
        ) {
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
                failure.phase = SharedGroupFailurePhase::PairUnpublished { _cause: error };
                Err(failure)
            }
        }
    }

    #[cfg(test)]
    /// Explicitly undo only a paired-setup refusal, before Hello or any native
    /// output. The B owner validates the original issuer, handle, association
    /// and unpublished state; on refusal the failure retains every input and
    /// the handle. This does not settle a socket, receipt or exposed output.
    pub(crate) fn rollback_pair_refusal(
        &mut self,
        failure: &mut SharedGroupSlotFailure,
    ) -> Result<(), SharedOperationError> {
        if !matches!(
            failure.phase,
            SharedGroupFailurePhase::PairUnpublished { _cause: _ }
        ) {
            return Err(SharedOperationError::Stale);
        }
        self.owner
            .rollback_v2_loading_peer(&self.issuer, &mut failure.handle)?;
        if let SharedGroupFailurePhase::PairUnpublished { _cause: error } = &mut failure.phase {
            let retained_error = std::mem::take(error);
            failure.phase = SharedGroupFailurePhase::PairRolledBack(retained_error);
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn has_retained_loading_custody(&self) -> bool {
        self.owner.has_retained_v2_loading_custody()
    }
}

impl<'a> SharedGroupSlot<'a> {
    pub(crate) fn install_context(
        &mut self,
        context: &'a crate::shared_frontend::QualifiedSharedContext,
    ) -> bool {
        self.capsule.install_context(context)
    }
    pub(crate) fn poll_admission(&mut self) -> OwnedAdmissionProgress {
        self.admission.poll()
    }
    #[cfg(test)]
    pub(crate) fn admission_error(&self) -> Option<&LaunchError> {
        self.admission.error()
    }
    #[cfg(test)]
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
    #[cfg(test)]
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
        assert!(
            !SharedGroupFailurePhase::PairUnpublished {
                _cause: "synthetic".into()
            }
            .recoverable()
        );
        assert!(
            SharedGroupFailurePhase::PeerRefused {
                _cause: SharedOperationError::Stale
            }
            .recoverable()
        );
        assert!(SharedGroupFailurePhase::PairRolledBack("synthetic".into()).recoverable());
    }
}

impl SharedAlphaGroup {
    /// One real monotonic group clock. An owed interval is observed as consumed
    /// only after the actual group model and every required output guard commit.
    pub(crate) fn poll_shared_motion(
        &mut self,
        slots: &mut [&mut SharedGroupSlot<'_>],
    ) -> Result<bool, SharedTerminalError> {
        use ironleaf_host::{
            shared_play_ingress::{SharedGroupClock, SharedMotionIngress},
            tick_scheduler::TickDecision,
        };
        use ironleaf_integration::shared_alpha_owner::{
            SharedGroupMotionInput, SharedResidentPermit,
        };
        if slots.len() > 2
            || self.pending_motion.is_some()
            || self.pending_items.is_some()
            || self.item_ingress_fault
        {
            return Err(SharedTerminalError::Mismatch);
        }
        if self.pending_item_credit.is_some() {
            return Ok(false);
        }
        let mut residents: [Option<(&mut SharedResidentPermit, &mut SharedMotionIngress)>; 2] =
            [None, None];
        let mut deadline = None;
        for slot in slots.iter_mut() {
            if let Some((permit, ingress, end)) =
                slot.capsule.shared_terminal().shared_operational_parts()?
            {
                let ordinal = self
                    .owner
                    .v2_play_ordinal(permit)
                    .map_err(SharedTerminalError::Association)?;
                if residents[ordinal].is_some() {
                    return Err(SharedTerminalError::Mismatch);
                }
                residents[ordinal] = Some((permit, ingress));
                deadline = Some(deadline.map_or(end, |old: std::time::Instant| old.min(end)));
            }
        }
        let Some(deadline) = deadline else {
            return Ok(false);
        };
        if self.clock.is_none() {
            let lifetime = deadline
                .checked_duration_since(std::time::Instant::now())
                .ok_or(SharedTerminalError::Admission(AdmissionError::Expired))?;
            self.clock =
                Some(SharedGroupClock::new(lifetime).map_err(|_| SharedTerminalError::Mismatch)?);
        }
        let tick = self
            .owner
            .v2_group_tick()
            .map_err(SharedTerminalError::Association)?;
        match self
            .clock
            .as_mut()
            .ok_or(SharedTerminalError::Mismatch)?
            .poll(tick)
            .map_err(|_| SharedTerminalError::Mismatch)?
        {
            TickDecision::Wait { .. } => return Ok(false),
            TickDecision::Expired => {
                return Err(SharedTerminalError::Admission(AdmissionError::Expired));
            }
            TickDecision::Ready(_) => {}
        }
        let mut inputs = [SharedGroupMotionInput::default(); 2];
        for (index, part) in residents.iter().enumerate() {
            if let Some((_, ingress)) = part {
                inputs[index] = ingress.pending_input();
            }
        }
        let preparation = match (&residents[0], &residents[1]) {
            (Some((first, _)), Some((second, _))) => self
                .owner
                .prepare_v2_group_motion(&[&**first, &**second], inputs),
            (Some((first, _)), None) => self.owner.prepare_v2_group_motion(&[&**first], inputs),
            (None, Some((second, _))) => self.owner.prepare_v2_group_motion(&[&**second], inputs),
            (None, None) => return Ok(false),
        };
        let prepared = match preparation {
            Ok(prepared) => prepared,
            Err(ironleaf_integration::shared_alpha_owner::SharedPlayError::Owner(
                SharedOperationError::Busy,
            )) => return Ok(false),
            Err(error) => return Err(SharedTerminalError::Play(error)),
        };
        let mut corrections = [None; 2];
        for (index, part) in residents.iter().enumerate() {
            if let (Some((_, ingress)), Some(report)) = (part, prepared.reports()[index]) {
                corrections[index] = ingress.correction_look(report);
            }
        }
        let publication = match prepared.prepare_outputs(corrections) {
            Ok(publication) => publication,
            Err(ironleaf_integration::shared_alpha_owner::SharedPlayError::Owner(
                SharedOperationError::Busy,
            )) => return Ok(false),
            Err(error) => return Err(SharedTerminalError::Play(error)),
        };
        // Only actual precommit queue/correction Busy waits. All guards are
        // still uncommitted; the clock debt and ingress remain unchanged.
        self.pending_motion = Some(publication.commit());
        self.pending_item_credit = Some(
            self.owner
                .finish_v2_group_motion_with_item_credit(&mut self.pending_motion)
                .map_err(SharedTerminalError::Play)?,
        );
        let ingress_result = (|| {
            for (index, part) in residents.iter_mut().enumerate() {
                if let Some((permit, ingress)) = part {
                    ingress
                        .remember_committed(
                            self.owner
                                .v2_play_motion(permit)
                                .map_err(SharedTerminalError::Association)?,
                            corrections[index].is_some(),
                        )
                        .map_err(SharedTerminalError::Ingress)?;
                }
            }
            Ok(())
        })();
        if let Err(error) = ingress_result {
            self.item_ingress_fault = true;
            return Err(error);
        }
        Ok(true)
    }
}

impl SharedGroupSlot<'_> {
    pub(crate) fn start_shared_loading(
        &mut self,
        group: &mut SharedAlphaGroup,
        context: &crate::shared_frontend::QualifiedSharedContext,
    ) -> Result<(), SharedTerminalError> {
        if !self.capsule.shared_terminal_ref().matches_context(context) {
            return Err(SharedTerminalError::Mismatch);
        }
        self.capsule
            .shared_terminal()
            .start_shared_loading(&mut group.owner, context)
    }
    pub(crate) fn poll_shared_loading(
        &mut self,
        group: &mut SharedAlphaGroup,
    ) -> Result<ironleaf_host::diagnostic_connection::DiagnosticProgress, SharedTerminalError> {
        self.capsule
            .shared_terminal()
            .poll_shared_loading(&mut group.owner)
    }
}
impl SharedAlphaGroup {
    /// Borrow the real other slot's permit only after its own concrete seal and
    /// native pair are rechecked. B then validates the complete subscriber set.
    pub(crate) fn poll_shared_play(
        &mut self,
        slots: &mut [&mut SharedGroupSlot<'_>],
        bindings: &ironleaf_integration::survival_projection::FiniteSurvivalBindings,
    ) -> Result<(), SharedTerminalError> {
        if slots.len() > 2
            || self.pending_motion.is_some()
            || self.pending_items.is_some()
            || self.item_ingress_fault
        {
            return Err(SharedTerminalError::Mismatch);
        }
        for ordinal in 0..slots.len() {
            let (before, current_and_after) = slots.split_at_mut(ordinal);
            let (current, after) = current_and_after
                .split_first_mut()
                .ok_or(SharedTerminalError::Mismatch)?;
            let mut observer = None;
            for other in before.iter().chain(after.iter()) {
                if let Some(permit) = other
                    .capsule
                    .shared_terminal_ref()
                    .shared_operational_permit()?
                {
                    if observer.is_some() {
                        return Err(SharedTerminalError::Mismatch);
                    }
                    observer = Some(permit);
                }
            }
            let one;
            let observers = match observer {
                Some(permit) => {
                    one = [permit];
                    &one[..]
                }
                None => &[],
            };
            current
                .capsule
                .shared_terminal()
                .poll_shared_output(&mut self.owner)?;
            let input_result = current.capsule.shared_terminal().poll_shared_input(
                &mut self.owner,
                observers,
                bindings,
                &mut self.pending_items,
            );
            if current
                .capsule
                .shared_terminal_ref()
                .shared_input_ingress_fault()
            {
                self.item_ingress_fault = true;
            }
            input_result?;
            current.capsule.shared_terminal().service_shared_pending(
                &mut self.owner,
                observers,
                bindings,
            )?;
        }
        self.service_shared_items(slots)?;
        self.poll_shared_motion(slots)?;
        Ok(())
    }
}

impl SharedGroupSlot<'_> {
    pub(crate) fn close_shared(&mut self) -> Result<(), SharedTerminalError> {
        self.capsule.shared_terminal().close_shared()
    }
}
impl SharedAlphaGroup {
    /// Input/control handling has already run. A precommit queue refusal keeps
    /// the same credit and permits future ACK/heartbeat handling; it grants no
    /// additional clock step. Successful commit retains its token before finish.
    fn service_shared_items(
        &mut self,
        slots: &[&mut SharedGroupSlot<'_>],
    ) -> Result<bool, SharedTerminalError> {
        if self.pending_items.is_some() || self.item_ingress_fault {
            return Err(SharedTerminalError::Mismatch);
        }
        if self.pending_item_credit.is_none() {
            return Ok(false);
        }
        let mut permits = [None, None];
        for slot in slots {
            if let Some(permit) = slot
                .capsule
                .shared_terminal_ref()
                .shared_operational_permit()?
            {
                let ordinal = self
                    .owner
                    .v2_play_ordinal(permit)
                    .map_err(SharedTerminalError::Association)?;
                if permits[ordinal].is_some() {
                    return Err(SharedTerminalError::Mismatch);
                }
                permits[ordinal] = Some(permit);
            }
        }
        let prepared = match (permits[0], permits[1]) {
            (Some(first), Some(second)) => self
                .owner
                .prepare_v2_item_step(&mut self.pending_item_credit, &[first, second]),
            (Some(first), None) => self
                .owner
                .prepare_v2_item_step(&mut self.pending_item_credit, &[first]),
            (None, Some(second)) => self
                .owner
                .prepare_v2_item_step(&mut self.pending_item_credit, &[second]),
            (None, None) => return Err(SharedTerminalError::Mismatch),
        };
        match prepared {
            Ok(prepared) => self.pending_items = Some(prepared.commit()),
            Err(error) if error.is_retryable_output_refusal() => return Ok(false),
            Err(error) => return Err(SharedTerminalError::Item(error)),
        }
        self.owner
            .finish_v2_item_step(&mut self.pending_items)
            .map_err(SharedTerminalError::Item)?;
        Ok(true)
    }
}
impl SharedAlphaGroup {
    /// Real closed cores, concrete syscall/lease receipts, and captured native
    /// output stay in caller-owned slots throughout model retirement/storage.
    /// Any refusal retains collected permits in this same group, not a retry
    /// bundle or a reconstructed checkpoint.
    pub(crate) fn retire_closed_group(
        &mut self,
        slots: &mut [&mut SharedGroupSlot<'_>],
    ) -> Result<(), SharedTerminalError> {
        if slots.len() > 2
            || self.pending_motion.is_some()
            || self.pending_items.is_some()
            || self.item_ingress_fault
        {
            return Err(SharedTerminalError::Mismatch);
        }
        for slot in slots.iter_mut() {
            let terminal = slot.capsule.shared_terminal();
            let identity = terminal.closed_shared_identity()?;
            if let Some(ordinal) = terminal.closed_shared_ordinal(&self.owner)? {
                if self.retiring_permits[ordinal].is_some() {
                    return Err(SharedTerminalError::Mismatch);
                }
                self.retiring_permits[ordinal] = terminal.take_closed_shared_permit(&self.owner)?;
                self.closed_transfers[ordinal] = Some(identity);
            }
        }
        // Every supplied slot has now yielded its actual checked close identity
        // and exact retained permit. Validate complete current model coverage
        // before cancelling ONLY unspent opportunity; no item effect is undone.
        if let Some(credit) = self.pending_item_credit.as_ref() {
            match (&self.retiring_permits[0], &self.retiring_permits[1]) {
                (Some(first), Some(second)) => {
                    self.owner.check_v2_item_credit(credit, &[first, second])
                }
                (Some(first), None) => self.owner.check_v2_item_credit(credit, &[first]),
                (None, Some(second)) => self.owner.check_v2_item_credit(credit, &[second]),
                (None, None) => return Err(SharedTerminalError::Mismatch),
            }
            .map_err(SharedTerminalError::Play)?;
        }
        // These guards bind each still-owned terminal to its exact checked
        // closed transfer. Failure or abandoned preparation retains every owed
        // resync; none can be cancelled from a generic receipt or Drop alone.
        // Previous partial attempts may already have moved permits into this
        // group. Require their original terminals again: complete model permit
        // coverage alone cannot cancel an omitted terminal's obligation.
        let mut closed_seen = [false; 2];
        for slot in slots.iter() {
            let identity = slot
                .capsule
                .shared_terminal_ref()
                .closed_shared_identity()?;
            if let Some(ordinal) = self
                .closed_transfers
                .iter()
                .position(|v| *v == Some(identity))
            {
                if closed_seen[ordinal] {
                    return Err(SharedTerminalError::Mismatch);
                }
                closed_seen[ordinal] = true;
            }
        }
        if self
            .closed_transfers
            .iter()
            .enumerate()
            .any(|(ordinal, identity)| identity.is_some() != closed_seen[ordinal])
        {
            return Err(SharedTerminalError::Mismatch);
        }
        let mut cancellations: [Option<PreparedClosedItemResync<'_>>; 2] =
            std::array::from_fn(|_| None);
        for (index, slot) in slots.iter_mut().enumerate() {
            let terminal = slot.capsule.shared_terminal();
            let identity = terminal.closed_shared_identity()?;
            cancellations[index] = Some(terminal.prepare_closed_item_resync_cancel(identity)?);
        }
        self.owner
            .retire_v2_drained_model(&mut self.retiring_permits)
            .map_err(SharedTerminalError::Association)?;
        // Complete membership (including held loading associations) succeeded.
        // No fallible operation remains before these unspent cancellations.
        let _ = self.pending_item_credit.take();
        for cancellation in cancellations.into_iter().flatten() {
            cancellation.cancel_after_retirement();
        }
        Ok(())
    }
    pub(crate) fn checkpoint_closed_group(
        &mut self,
        slots: &[&SharedGroupSlot<'_>],
    ) -> Result<ironleaf_storage::host::shared_alpha::SharedReceipt, SharedTerminalError> {
        if slots.len() > 2
            || self.retiring_permits.iter().any(Option::is_some)
            || self.pending_motion.is_some()
            || self.pending_item_credit.is_some()
            || self.pending_items.is_some()
            || self.item_ingress_fault
        {
            return Err(SharedTerminalError::Mismatch);
        }
        let mut seen = [false; 2];
        for slot in slots {
            if !slot
                .capsule
                .shared_terminal_ref()
                .closed_item_resync_settled()
            {
                return Err(SharedTerminalError::Mismatch);
            }
            let identity = slot
                .capsule
                .shared_terminal_ref()
                .closed_shared_identity()?;
            let ordinal = self
                .closed_transfers
                .iter()
                .position(|actual| *actual == Some(identity))
                .ok_or(SharedTerminalError::Mismatch)?;
            if seen[ordinal] {
                return Err(SharedTerminalError::Mismatch);
            }
            seen[ordinal] = true;
        }
        if self
            .closed_transfers
            .iter()
            .enumerate()
            .any(|(index, value)| value.is_some() != seen[index])
            || !seen.iter().any(|value| *value)
        {
            return Err(SharedTerminalError::Mismatch);
        }
        self.owner
            .prepare_v2_checkpoint_capture()
            .map_err(SharedTerminalError::Checkpoint)?
            .commit()
            .map_err(SharedTerminalError::Checkpoint)
    }
}
