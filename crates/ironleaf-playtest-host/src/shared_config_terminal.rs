//! Shared-only config custody. This is not authentication, Ready, or settlement.
//! The outer caller owns this slot across every borrowed future and must keep
//! the B owner alive separately; dropping either owner is not a receipt.
use super::*;
use ironleaf_integration::{
    bindings::HostPlayerKey,
    shared_alpha_owner::{
        SharedAlphaOwner, SharedOperationError, SharedV2IdentityComparison, SharedV2LoadingHandle,
    },
};

#[must_use = "shared native and model custody remain unresolved"]
pub(crate) struct SharedTerminalSlot<'a> {
    phase: Box<Option<SharedTerminalPhase<'a>>>,
}
#[must_use]
enum SharedTerminalPhase<'a> {
    Ack(SharedAckPending<'a>),
    Prepared(SharedConfigTerminal<'a>),
    Frozen(SharedFrozenConfig<'a>),
    HostRefused(SharedHostRefusal<'a>),
    Play(shared_play_terminal::SharedPlayTerminal<'a>),
}
struct SharedAckPending<'a> {
    transport: BoundedEncryptedTransport<'a>,
    transfer: Box<AckTransfer>,
    host: ironleaf_host::diagnostic_connection::VacantFencedCore<BoundedEncryptedTransport<'a>>,
    fence: ironleaf_host::diagnostic_connection::HostTerminalFence,
    configuration: ConfigurationExchange,
    plan: crate::assembly::ControlledConnectionPlan,
    expected: GuardedConfigurationPlan,
    handle: SharedV2LoadingHandle,
    membership: ironleaf_host::uuid_allowlist::UuidAllowlist,
    auth_deadline: std::time::Instant,
    whole_deadline: std::time::Instant,
    policy: ironleaf_session_policy::SessionPolicy,
    stop: ironleaf_attempt_budget_candidate::Cancellation,
    taken: Option<TakenNativeCustody>,
    error: Option<SharedTerminalError>,
}
/// The exact C native pair and B handle remain here on host construction error.
struct SharedHostRefusal<'a> {
    host: ironleaf_host::diagnostic_connection::CoreOnlyBuildFailure<BoundedEncryptedTransport<'a>>,
    native: TakenNativeCustody,
    handle: SharedV2LoadingHandle,
    transfer: Box<AckTransfer>,
    plan: crate::assembly::ControlledConnectionPlan,
    membership: ironleaf_host::uuid_allowlist::UuidAllowlist,
    stop: ironleaf_attempt_budget_candidate::Cancellation,
}
/// No direct transport or packet getter. This owner does not establish Ready.
struct SharedConfigTerminal<'a> {
    core: Option<
        ironleaf_host::diagnostic_connection::ConfigurationOnly<BoundedEncryptedTransport<'a>>,
    >,
    native: Option<TakenNativeCustody>,
    handle: Option<SharedV2LoadingHandle>,
    transfer: Box<AckTransfer>,
    plan: crate::assembly::ControlledConnectionPlan,
    membership: ironleaf_host::uuid_allowlist::UuidAllowlist,
    stop: ironleaf_attempt_budget_candidate::Cancellation,
    whole_deadline: std::time::Instant,
    poll_error: Option<SharedTerminalError>,
}
/// The exact prepared remainder and non-pollable actual core stay together.
struct SharedFrozenConfig<'a> {
    // Retained for custody; no polling or settlement operation is exposed.
    _core: ironleaf_host::diagnostic_connection::FrozenConfiguration<BoundedEncryptedTransport<'a>>,
    retained: SharedConfigTerminal<'a>,
}
#[derive(Debug)]
pub(crate) enum SharedTerminalError {
    Admission(AdmissionError),
    Association(SharedOperationError),
    Mismatch,
    HostRefused,
    Core(ironleaf_host::diagnostic_connection::DiagnosticError),
    Ingress(ironleaf_host::shared_play_ingress::SharedIngressError),
    Play(ironleaf_integration::shared_alpha_owner::SharedPlayError),
    Item(ironleaf_integration::shared_alpha_owner::SharedItemError),
    NativeClose(ironleaf_auth_admission_candidate::NativeCloseError),
    Checkpoint(ironleaf_integration::shared_alpha_owner::SharedV2CheckpointError),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SharedTerminalProgress {
    Prepared,
    Refused,
    HostRefused,
}

impl<'a> SharedTerminalSlot<'a> {
    /// Reserve before Hello; this allocates no model, native or socket owner.
    pub(crate) fn reserve() -> Self {
        Self {
            phase: Box::new(None),
        }
    }
    /// Only session_loop can mint the checked seed, from its real paired owner.
    /// On an occupied slot the seed remains exactly in caller custody.
    pub(crate) fn install(
        &mut self,
        seed: &mut Option<crate::session_loop::CheckedSharedAck<'a>>,
    ) -> bool {
        if self.phase.is_some() {
            return false;
        }
        let Some(seed) = seed.take() else {
            return false;
        };
        let crate::session_loop::CheckedSharedAckParts {
            session,
            configuration,
            plan,
            reservations,
            ack,
            expected,
            handle,
            membership,
            auth_deadline,
            whole_deadline,
            policy,
            stop,
        } = seed.into_parts();
        let ConfigOnlyReservations {
            host,
            owner: _,
            writer,
            receiver,
            fence,
            resolver,
            usage,
            failure,
        } = reservations;
        let mut session = session;
        session.enable_checked_terminal_policy();
        let transport = BoundedEncryptedTransport {
            session,
            login_seal: None,
            pending: writer,
            terminal_receiver: Cell::new(Some((receiver, resolver))),
            pending_writes: 0,
            usage_witness: usage,
            failure_witness: failure,
        };
        *self.phase = Some(SharedTerminalPhase::Ack(SharedAckPending {
            transport,
            transfer: ack,
            host,
            fence,
            configuration,
            plan,
            expected,
            handle,
            membership,
            auth_deadline,
            whole_deadline,
            policy,
            stop,
            taken: None,
            error: None,
        }));
        true
    }
    /// Actual error observation stays here; no phase or native owner is moved.
    pub(crate) fn error(&self) -> Option<&SharedTerminalError> {
        match self.phase.as_ref() {
            Some(SharedTerminalPhase::Ack(pending)) => pending.error.as_ref(),
            Some(SharedTerminalPhase::Prepared(terminal)) => terminal.poll_error.as_ref(),
            Some(SharedTerminalPhase::Frozen(terminal)) => terminal.retained.poll_error.as_ref(),
            Some(SharedTerminalPhase::Play(terminal)) => terminal.error(),
            _ => None,
        }
    }
}

/// The guard only marks the still-owned actual phase; it never treats
/// cancellation, Drop, or a native request as closure or delivery.
struct SharedAckGuard<'s, 'a> {
    slot: &'s mut SharedTerminalSlot<'a>,
    settled: bool,
}
impl Drop for SharedAckGuard<'_, '_> {
    fn drop(&mut self) {
        if !self.settled {
            if let Some(SharedTerminalPhase::Ack(pending)) = self.slot.phase.as_mut() {
                if pending.error.is_none() {
                    pending.error = Some(SharedTerminalError::Admission(AdmissionError::Cancelled));
                }
            }
        }
    }
}
impl<'a> SharedTerminalSlot<'a> {
    /// This future borrows the caller-owned slot. It can never create a Ready
    /// state, and its failure retains the exact B handle and native components.
    pub(crate) async fn drive_ack(&mut self, owner: &SharedAlphaOwner) -> SharedTerminalProgress {
        let auth_deadline = match self.phase.as_mut() {
            Some(SharedTerminalPhase::Ack(pending)) if pending.error.is_none() => {
                pending.auth_deadline
            }
            _ => return SharedTerminalProgress::Refused,
        };
        let mut guard = SharedAckGuard {
            slot: self,
            settled: false,
        };
        // The authenticated session already exists, but no LoginFinished byte
        // has been offered. Compare its actual UUID to the exact B owner/handle
        // before any output; this structural comparison is not authentication.
        let precheck = match guard.slot.phase.as_mut() {
            Some(SharedTerminalPhase::Ack(pending)) => (|| -> Result<(), SharedTerminalError> {
                if pending.stop.is_cancelled() {
                    return Err(SharedTerminalError::Admission(AdmissionError::Cancelled));
                }
                if std::time::Instant::now() >= pending.auth_deadline {
                    return Err(SharedTerminalError::Admission(AdmissionError::Expired));
                }
                pending
                    .transport
                    .session
                    .check()
                    .map_err(SharedTerminalError::Admission)?;
                let identity = pending
                    .transport
                    .session
                    .uuid()
                    .map_err(SharedTerminalError::Admission)?;
                if !pending.membership.contains(&identity) {
                    return Err(SharedTerminalError::Mismatch);
                }
                match owner.v2_loading_matches_player(&pending.handle, HostPlayerKey(identity)) {
                    Ok(SharedV2IdentityComparison::Match) => Ok(()),
                    Ok(SharedV2IdentityComparison::Mismatch) => Err(SharedTerminalError::Mismatch),
                    Err(error) => Err(SharedTerminalError::Association(error)),
                }
            })(),
            _ => Err(SharedTerminalError::Admission(AdmissionError::Refused)),
        };
        if let Err(error) = precheck {
            if let Some(SharedTerminalPhase::Ack(pending)) = guard.slot.phase.as_mut() {
                pending.error = Some(error);
            }
            guard.settled = true;
            return SharedTerminalProgress::Refused;
        }
        let prepared = match guard.slot.phase.as_mut() {
            Some(SharedTerminalPhase::Ack(pending)) => (|| -> Result<[u8; 16], AdmissionError> {
                if pending.stop.is_cancelled() {
                    return Err(AdmissionError::Cancelled);
                }
                if std::time::Instant::now() >= pending.auth_deadline {
                    return Err(AdmissionError::Expired);
                }
                pending.transport.session.check()?;
                if pending.transport.session.deadline()? != pending.whole_deadline
                    || pending.transport.session.profile()? != pending.policy
                {
                    return Err(AdmissionError::Mismatch);
                }
                let identity = pending.transport.session.uuid()?;
                if !pending.membership.contains(&identity) {
                    return Err(AdmissionError::Refused);
                }
                pending
                    .transport
                    .usage_witness
                    .initialize(pending.transport.session.cipher_usage()?)?;
                pending.transfer.frame =
                    encode_verified_login_finished(&pending.transport.session, identity)?;
                Ok(identity)
            })(),
            _ => Err(AdmissionError::Refused),
        };
        let identity = match prepared {
            Ok(identity) => identity,
            Err(error) => {
                if let Some(SharedTerminalPhase::Ack(pending)) = guard.slot.phase.as_mut() {
                    pending.error = Some(SharedTerminalError::Admission(error));
                }
                guard.settled = true;
                return SharedTerminalProgress::Refused;
            }
        };
        let acknowledgment = match guard.slot.phase.as_mut() {
            Some(SharedTerminalPhase::Ack(pending)) => {
                let stop = pending.stop.clone();
                let future = acknowledge_retained_transfer(
                    &mut pending.transport,
                    &mut pending.transfer,
                    identity,
                );
                match ironleaf_attempt_budget_candidate::AttemptBudget::new(auth_deadline, stop) {
                    Ok(budget) => match budget.supervise(future).await {
                        Ok(result) => result,
                        Err(error) => Err(budget_admission_error(error)),
                    },
                    Err(error) => Err(budget_admission_error(error)),
                }
            }
            _ => Err(AdmissionError::Refused),
        };
        let consumed = match acknowledgment {
            Ok(consumed) => consumed,
            Err(error) => {
                if let Some(SharedTerminalPhase::Ack(pending)) = guard.slot.phase.as_mut() {
                    pending.error = Some(SharedTerminalError::Admission(error));
                }
                guard.settled = true;
                return SharedTerminalProgress::Refused;
            }
        };
        // Only the actual same-session seal may select the B structural player.
        if let Some(SharedTerminalPhase::Ack(pending)) = guard.slot.phase.as_mut() {
            let checked = (|| -> Result<(), SharedTerminalError> {
                if pending.stop.is_cancelled() {
                    return Err(SharedTerminalError::Admission(AdmissionError::Cancelled));
                }
                if std::time::Instant::now() >= pending.auth_deadline {
                    return Err(SharedTerminalError::Admission(AdmissionError::Expired));
                }
                let seal = pending
                    .transport
                    .login_seal
                    .as_ref()
                    .ok_or(SharedTerminalError::Admission(AdmissionError::Refused))?;
                seal.check(&pending.transport.session)
                    .map_err(SharedTerminalError::Admission)?;
                if !pending.membership.contains(&seal.uuid) {
                    return Err(SharedTerminalError::Mismatch);
                }
                match owner.v2_loading_matches_player(&pending.handle, HostPlayerKey(seal.uuid)) {
                    Ok(SharedV2IdentityComparison::Match) => {}
                    Ok(SharedV2IdentityComparison::Mismatch) => {
                        return Err(SharedTerminalError::Mismatch);
                    }
                    Err(error) => return Err(SharedTerminalError::Association(error)),
                }
                Ok(())
            })();
            if let Err(error) = checked {
                pending.error = Some(error);
                guard.settled = true;
                return SharedTerminalProgress::Refused;
            }
            match pending.transport.take_sealed_terminal_custody() {
                Ok(native) => pending.taken = Some(native),
                Err(error) => {
                    pending.error = Some(SharedTerminalError::Admission(error));
                    guard.settled = true;
                    return SharedTerminalProgress::Refused;
                }
            }
        } else {
            guard.settled = true;
            return SharedTerminalProgress::Refused;
        }
        let Some(phase) = guard.slot.phase.take() else {
            guard.settled = true;
            return SharedTerminalProgress::Refused;
        };
        let SharedTerminalPhase::Ack(mut pending) = phase else {
            *guard.slot.phase = Some(phase);
            guard.settled = true;
            return SharedTerminalProgress::Refused;
        };
        let Some(native) = pending.taken.take() else {
            *guard.slot.phase = Some(SharedTerminalPhase::Ack(pending));
            guard.settled = true;
            return SharedTerminalProgress::Refused;
        };
        let tail = ironleaf_host::diagnostic_connection::RetainedLoginTail::new(
            pending.transfer.ack,
            consumed,
            pending.transfer.ack_len,
        );
        let host = pending
            .host
            .fill(ironleaf_host::diagnostic_connection::FencedCoreInputs {
                transport: pending.transport,
                configuration: pending.configuration,
                policy: pending.policy,
                deadline: pending.whole_deadline,
                tail,
                plan: Some(pending.expected),
                fence: pending.fence,
            })
            .prepare();
        let (phase, progress) = match host {
            Ok(core) => (
                SharedTerminalPhase::Prepared(SharedConfigTerminal {
                    core: Some(core),
                    native: Some(native),
                    handle: Some(pending.handle),
                    transfer: pending.transfer,
                    plan: pending.plan,
                    membership: pending.membership,
                    stop: pending.stop,
                    whole_deadline: pending.whole_deadline,
                    poll_error: None,
                }),
                SharedTerminalProgress::Prepared,
            ),
            Err(host) => (
                SharedTerminalPhase::HostRefused(SharedHostRefusal {
                    host,
                    native,
                    handle: pending.handle,
                    transfer: pending.transfer,
                    plan: pending.plan,
                    membership: pending.membership,
                    stop: pending.stop,
                }),
                SharedTerminalProgress::HostRefused,
            ),
        };
        *guard.slot.phase = Some(phase);
        guard.settled = true;
        progress
    }
}

/// A local host poll observation; no Ready or client-delivery claim.
#[derive(Debug)]
pub(crate) enum SharedConfigPoll {
    Progress(ironleaf_host::diagnostic_connection::ConfigurationOnlyProgress),
    Refused,
    Faulted,
}
impl<'a> SharedTerminalSlot<'a> {
    fn freeze_prepared(&mut self) {
        let Some(phase) = self.phase.take() else {
            return;
        };
        *self.phase = Some(match phase {
            SharedTerminalPhase::Prepared(mut terminal) => match terminal.core.take() {
                Some(core) => SharedTerminalPhase::Frozen(SharedFrozenConfig {
                    _core: core.freeze(),
                    retained: terminal,
                }),
                None => SharedTerminalPhase::Prepared(terminal),
            },
            other => other,
        });
    }

    pub(crate) fn poll_configuration(&mut self, owner: &SharedAlphaOwner) -> SharedConfigPoll {
        let Some(SharedTerminalPhase::Prepared(terminal)) = self.phase.as_mut() else {
            return if matches!(self.phase.as_ref(), Some(SharedTerminalPhase::Frozen(_))) {
                SharedConfigPoll::Faulted
            } else {
                SharedConfigPoll::Refused
            };
        };
        if terminal.poll_error.is_some() {
            self.freeze_prepared();
            return SharedConfigPoll::Faulted;
        }
        let result = if terminal.stop.is_cancelled() {
            Err(SharedTerminalError::Admission(AdmissionError::Cancelled))
        } else if let Some(identity) = terminal.native.as_ref().and_then(|native| native.identity) {
            if !terminal.core.as_ref().is_some_and(|core| {
                terminal.native.as_ref().is_some_and(|native| {
                    native.matches_configuration(core) && core.observes_live_custody(native)
                })
            }) || !terminal.membership.contains(&identity)
            {
                Err(SharedTerminalError::Mismatch)
            } else {
                match terminal
                    .handle
                    .as_ref()
                    .map(|handle| owner.v2_loading_matches_player(handle, HostPlayerKey(identity)))
                {
                    Some(Ok(SharedV2IdentityComparison::Match)) => Ok(()),
                    Some(Ok(SharedV2IdentityComparison::Mismatch)) | None => {
                        Err(SharedTerminalError::Mismatch)
                    }
                    Some(Err(error)) => Err(SharedTerminalError::Association(error)),
                }
            }
        } else {
            Err(SharedTerminalError::Mismatch)
        };
        if let Err(error) = result {
            terminal.poll_error = Some(error);
            self.freeze_prepared();
            return SharedConfigPoll::Refused;
        }
        if terminal.stop.is_cancelled() {
            terminal.poll_error = Some(SharedTerminalError::Admission(AdmissionError::Cancelled));
            self.freeze_prepared();
            return SharedConfigPoll::Refused;
        }
        let Some(core) = terminal.core.as_mut() else {
            terminal.poll_error = Some(SharedTerminalError::Mismatch);
            return SharedConfigPoll::Faulted;
        };
        match core.poll() {
            Ok(progress) => SharedConfigPoll::Progress(progress),
            Err(error) => {
                terminal.poll_error = Some(SharedTerminalError::Core(error));
                self.freeze_prepared();
                SharedConfigPoll::Faulted
            }
        }
    }
    /// The actual host error stays in its owning refusal phase.
    pub(crate) fn host_error(
        &self,
    ) -> Option<&ironleaf_host::diagnostic_connection::DiagnosticError> {
        match self.phase.as_ref() {
            Some(SharedTerminalPhase::HostRefused(failure)) => Some(failure.host.error()),
            _ => None,
        }
    }
}

#[path = "shared_play_terminal.rs"]
mod shared_play_terminal;
pub(crate) use shared_play_terminal::PreparedClosedItemResync;
