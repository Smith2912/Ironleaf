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
    phase: PhaseCell<SharedTerminalPhase<'a>>,
    reserved: SharedPhaseReservations<'a>,
    remaining_bytes: usize,
    context: Option<&'a crate::shared_frontend::QualifiedSharedContext>,
}

const MAX_SHARED_PHASE_STORAGE: usize = 512 * 1024;
struct SharedPhaseReservations<'a> {
    ack: Vec<SharedAckPending<'a>>,
    prepared: Vec<SharedConfigTerminal<'a>>,
    frozen: Vec<SharedFrozenConfig<'a>>,
    refused: Vec<SharedHostRefusal<'a>>,
    play: Vec<shared_play_terminal::SharedPlayTerminal<'a>>,
}
struct PhaseCell<T>(Vec<Option<T>>);
impl<T> std::ops::Deref for PhaseCell<T> {
    type Target = Option<T>;
    fn deref(&self) -> &Self::Target {
        &self.0[0]
    }
}
impl<T> std::ops::DerefMut for PhaseCell<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0[0]
    }
}
fn reserve_owner<T>(remaining: &mut usize) -> Result<Vec<T>, ()> {
    let mut values = Vec::new();
    values.try_reserve_exact(1).map_err(|_| ())?;
    let bytes = values
        .capacity()
        .checked_mul(std::mem::size_of::<T>())
        .ok_or(())?;
    *remaining = remaining.checked_sub(bytes).ok_or(())?;
    Ok(values)
}
#[must_use]
enum SharedTerminalPhase<'a> {
    Ack(OwnedPhase<SharedAckPending<'a>>),
    Prepared(OwnedPhase<SharedConfigTerminal<'a>>),
    Frozen {
        _owner: OwnedPhase<SharedFrozenConfig<'a>>,
    },
    HostRefused {
        _owner: OwnedPhase<SharedHostRefusal<'a>>,
    },
    Play(OwnedPhase<shared_play_terminal::SharedPlayTerminal<'a>>),
}
// Each variant owns one pre-reserved vector with exactly one value. Only the
// transition code below can construct it, after checking the target vacancy.
struct OwnedPhase<T>(Vec<T>);
impl<T> std::ops::Deref for OwnedPhase<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0[0]
    }
}
impl<T> std::ops::DerefMut for OwnedPhase<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0[0]
    }
}
fn vacant<T>(values: &[T], capacity: usize) -> bool {
    values.is_empty() && capacity > 0
}
fn same_retained_owner<T>(retained: Option<&T>, candidate: &T) -> bool {
    retained.is_some_and(|owner| std::ptr::eq(owner, candidate))
}
fn publish<T>(target: &mut Vec<T>, value: T) -> OwnedPhase<T> {
    let mut values = std::mem::take(target);
    values.push(value);
    OwnedPhase(values)
}

#[cfg(test)]
mod storage_tests {
    use super::*;
    #[test]
    fn retained_context_identity_rejects_absent_or_distinct_owner() {
        let owner = 7_u8;
        let same = &owner;
        let equal_but_distinct = 7_u8;
        assert!(!same_retained_owner(None, &owner));
        assert!(same_retained_owner(Some(&owner), same));
        assert!(!same_retained_owner(Some(&owner), &equal_but_distinct));
    }
    #[test]
    fn shared_reservations_are_empty_and_within_combined_budget() -> Result<(), &'static str> {
        assert!(SharedTerminalSlot::try_reserve_with_limit(0).is_err());
        let slot = SharedTerminalSlot::try_reserve().map_err(|_| "reserve")?;
        let r = &slot.reserved;
        let mut total = 0usize;
        macro_rules! account {
            ($values:expr, $ty:ty) => {{
                assert!(vacant($values, $values.capacity()));
                total = total
                    .checked_add(
                        $values
                            .capacity()
                            .checked_mul(std::mem::size_of::<$ty>())
                            .ok_or("overflow")?,
                    )
                    .ok_or("overflow")?;
            }};
        }
        account!(&r.ack, SharedAckPending<'_>);
        account!(&r.prepared, SharedConfigTerminal<'_>);
        account!(&r.frozen, SharedFrozenConfig<'_>);
        account!(&r.refused, SharedHostRefusal<'_>);
        account!(&r.play, shared_play_terminal::SharedPlayTerminal<'_>);
        assert_eq!(slot.phase.0.len(), 1);
        total = total
            .checked_add(
                slot.phase
                    .0
                    .capacity()
                    .checked_mul(std::mem::size_of::<Option<SharedTerminalPhase<'_>>>())
                    .ok_or("overflow")?,
            )
            .ok_or("overflow")?;
        assert!(total <= MAX_SHARED_PHASE_STORAGE);
        assert!(slot.phase.is_none());
        Ok(())
    }
    #[test]
    fn shared_phase_publication_and_restore_reuse_capacity() -> Result<(), &'static str> {
        let mut remaining = 64;
        let mut slot = reserve_owner::<u64>(&mut remaining).map_err(|_| "reserve")?;
        let capacity = slot.capacity();
        assert!(vacant(&slot, capacity));
        let mut active = publish(&mut slot, 19);
        assert!(!vacant(&slot, slot.capacity()));
        assert_eq!(*active, 19);
        let value = active.0.pop().ok_or("lost owner")?;
        slot = active.0;
        assert!(vacant(&slot, slot.capacity()));
        let restored = publish(&mut slot, value);
        assert_eq!(*restored, 19);
        assert_eq!(restored.0.capacity(), capacity);
        let mut no_capacity = 0;
        assert!(reserve_owner::<u64>(&mut no_capacity).is_err());
        Ok(())
    }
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
    _host:
        ironleaf_host::diagnostic_connection::CoreOnlyBuildFailure<BoundedEncryptedTransport<'a>>,
    _native: TakenNativeCustody,
    _handle: SharedV2LoadingHandle,
    _transfer: Box<AckTransfer>,
    _plan: crate::assembly::ControlledConnectionPlan,
    _membership: ironleaf_host::uuid_allowlist::UuidAllowlist,
    _stop: ironleaf_attempt_budget_candidate::Cancellation,
}
/// No direct transport or packet getter. This owner does not establish Ready.
struct SharedConfigTerminal<'a> {
    core: Option<
        ironleaf_host::diagnostic_connection::ConfigurationOnly<BoundedEncryptedTransport<'a>>,
    >,
    native: Option<TakenNativeCustody>,
    handle: Option<SharedV2LoadingHandle>,
    _transfer: Box<AckTransfer>,
    _plan: crate::assembly::ControlledConnectionPlan,
    membership: ironleaf_host::uuid_allowlist::UuidAllowlist,
    stop: ironleaf_attempt_budget_candidate::Cancellation,
    whole_deadline: std::time::Instant,
    poll_error: Option<SharedTerminalError>,
}
/// The exact prepared remainder and non-pollable actual core stay together.
struct SharedFrozenConfig<'a> {
    // Retained for custody; no polling or settlement operation is exposed.
    _core: ironleaf_host::diagnostic_connection::FrozenConfiguration<BoundedEncryptedTransport<'a>>,
    _retained: SharedConfigTerminal<'a>,
}
#[derive(Debug)]
#[expect(
    dead_code,
    reason = "Keep each concrete cause available to private diagnostics. Public failures expose only the phase."
)]
pub(crate) enum SharedTerminalError {
    Admission(AdmissionError),
    Association(SharedOperationError),
    Mismatch,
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
    #[cfg(test)]
    /// Reserve before Hello; this allocates no model, native or socket owner.
    pub(crate) fn try_reserve() -> Result<Self, ()> {
        Self::try_reserve_with_limit(MAX_SHARED_PHASE_STORAGE)
    }
    pub(crate) fn try_reserve_after_context(context_bytes: usize) -> Result<Self, ()> {
        let remaining = MAX_SHARED_PHASE_STORAGE
            .checked_sub(context_bytes)
            .ok_or(())?;
        Self::try_reserve_with_limit(remaining)
    }
    fn try_reserve_with_limit(limit: usize) -> Result<Self, ()> {
        let mut remaining = limit;
        let mut phase = reserve_owner::<Option<SharedTerminalPhase<'a>>>(&mut remaining)?;
        let reserved = SharedPhaseReservations {
            ack: reserve_owner(&mut remaining)?,
            prepared: reserve_owner(&mut remaining)?,
            frozen: reserve_owner(&mut remaining)?,
            refused: reserve_owner(&mut remaining)?,
            play: reserve_owner(&mut remaining)?,
        };
        phase.push(None);
        Ok(Self {
            phase: PhaseCell(phase),
            reserved,
            remaining_bytes: remaining,
            context: None,
        })
    }
    pub(crate) fn remaining_core_bytes(&self) -> usize {
        self.remaining_bytes
    }
    /// Only session_loop can mint the checked seed, from its real paired owner.
    /// On an occupied slot the seed remains exactly in caller custody.
    pub(crate) fn install(
        &mut self,
        seed: &mut Option<crate::session_loop::CheckedSharedAck<'a>>,
    ) -> bool {
        if self.context.is_some()
            || self.phase.is_some()
            || !vacant(&self.reserved.ack, self.reserved.ack.capacity())
        {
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
            context,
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
        self.context = Some(context);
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
        *self.phase = Some(SharedTerminalPhase::Ack(publish(
            &mut self.reserved.ack,
            SharedAckPending {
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
            },
        )));
        true
    }
    pub(crate) fn matches_context(
        &self,
        candidate: &crate::shared_frontend::QualifiedSharedContext,
    ) -> bool {
        same_retained_owner(self.context, candidate)
    }
    #[cfg(test)]
    /// Actual error observation stays here; no phase or native owner is moved.
    pub(crate) fn error(&self) -> Option<&SharedTerminalError> {
        match self.phase.as_ref() {
            Some(SharedTerminalPhase::Ack(pending)) => pending.error.as_ref(),
            Some(SharedTerminalPhase::Prepared(terminal)) => terminal.poll_error.as_ref(),
            Some(SharedTerminalPhase::Frozen { _owner: terminal }) => {
                terminal._retained.poll_error.as_ref()
            }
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
        if !self.settled
            && let Some(SharedTerminalPhase::Ack(pending)) = self.slot.phase.as_mut()
            && pending.error.is_none()
        {
            pending.error = Some(SharedTerminalError::Admission(AdmissionError::Cancelled));
        }
    }
}
impl<'a> SharedTerminalSlot<'a> {
    /// This future borrows the caller-owned slot. It can never create a Ready
    /// state, and its failure retains the exact B handle and native components.
    pub(crate) async fn drive_ack(&mut self, owner: &SharedAlphaOwner) -> SharedTerminalProgress {
        if !vacant(&self.reserved.prepared, self.reserved.prepared.capacity())
            || !vacant(&self.reserved.refused, self.reserved.refused.capacity())
        {
            return SharedTerminalProgress::Refused;
        }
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
                let pending = &mut **pending;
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
                let pending = &mut **pending;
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
                let pending = &mut **pending;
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
            let pending = &mut **pending;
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
        let SharedTerminalPhase::Ack(mut source) = phase else {
            *guard.slot.phase = Some(phase);
            guard.settled = true;
            return SharedTerminalProgress::Refused;
        };
        let Some(mut pending) = source.0.pop() else {
            *guard.slot.phase = Some(SharedTerminalPhase::Ack(source));
            guard.settled = true;
            return SharedTerminalProgress::Refused;
        };
        guard.slot.reserved.ack = source.0;
        let Some(native) = pending.taken.take() else {
            *guard.slot.phase = Some(SharedTerminalPhase::Ack(publish(
                &mut guard.slot.reserved.ack,
                pending,
            )));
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
                SharedTerminalPhase::Prepared(publish(
                    &mut guard.slot.reserved.prepared,
                    SharedConfigTerminal {
                        core: Some(core),
                        native: Some(native),
                        handle: Some(pending.handle),
                        _transfer: pending.transfer,
                        _plan: pending.plan,
                        membership: pending.membership,
                        stop: pending.stop,
                        whole_deadline: pending.whole_deadline,
                        poll_error: None,
                    },
                )),
                SharedTerminalProgress::Prepared,
            ),
            Err(host) => (
                SharedTerminalPhase::HostRefused {
                    _owner: publish(
                        &mut guard.slot.reserved.refused,
                        SharedHostRefusal {
                            _host: host,
                            _native: native,
                            _handle: pending.handle,
                            _transfer: pending.transfer,
                            _plan: pending.plan,
                            _membership: pending.membership,
                            _stop: pending.stop,
                        },
                    ),
                },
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
        if !vacant(&self.reserved.frozen, self.reserved.frozen.capacity()) {
            return;
        }
        let Some(phase) = self.phase.take() else {
            return;
        };
        *self.phase = Some(match phase {
            SharedTerminalPhase::Prepared(mut source) => {
                let Some(mut terminal) = source.0.pop() else {
                    *self.phase = Some(SharedTerminalPhase::Prepared(source));
                    return;
                };
                self.reserved.prepared = source.0;
                match terminal.core.take() {
                    Some(core) => SharedTerminalPhase::Frozen {
                        _owner: publish(
                            &mut self.reserved.frozen,
                            SharedFrozenConfig {
                                _core: core.freeze(),
                                _retained: terminal,
                            },
                        ),
                    },
                    None => SharedTerminalPhase::Prepared(publish(
                        &mut self.reserved.prepared,
                        terminal,
                    )),
                }
            }
            other => other,
        });
    }

    pub(crate) fn poll_configuration(&mut self, owner: &SharedAlphaOwner) -> SharedConfigPoll {
        let Some(SharedTerminalPhase::Prepared(terminal)) = self.phase.as_mut() else {
            return if matches!(
                self.phase.as_ref(),
                Some(SharedTerminalPhase::Frozen { _owner: _ })
            ) {
                SharedConfigPoll::Faulted
            } else {
                SharedConfigPoll::Refused
            };
        };
        let terminal = &mut **terminal;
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
    #[cfg(test)]
    /// The actual host error stays in its owning refusal phase.
    pub(crate) fn host_error(
        &self,
    ) -> Option<&ironleaf_host::diagnostic_connection::DiagnosticError> {
        match self.phase.as_ref() {
            Some(SharedTerminalPhase::HostRefused { _owner: failure }) => {
                Some(failure._host.error())
            }
            _ => None,
        }
    }
}

#[path = "shared_play_terminal.rs"]
mod shared_play_terminal;
pub(crate) use shared_play_terminal::PreparedClosedItemResync;
