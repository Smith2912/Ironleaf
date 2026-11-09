//! Private concrete same-session consumer. Generic/model receipts never auth.
use super::*;
use ironleaf_host::{
    diagnostic_connection::{
        CompletedSharedLoading, DiagnosticProgress, SharedLoading, SharedLoadingLimits,
    },
    shared_play_ingress::{SharedMotionIngress, decode_shared_play},
};
use ironleaf_integration::{
    shared_alpha_owner::{SharedPlayInput, SharedResidentPermit},
    survival_projection::FiniteSurvivalBindings,
};

pub(super) struct SharedPlayTerminal<'a> {
    retained: SharedConfigTerminal<'a>,
    io: Option<SharedPlayIo<'a>>,
    permit: Option<SharedResidentPermit>,
    ingress: Option<SharedMotionIngress>,
    entity: i32,
    gates: [bool; 3],
    pending_drop_refusal_resync: bool,
    input_ingress_fault: bool,
    close_attempted: bool,
    closed_native: Option<native_output_custody::NativeOutputState>,
    closed_resolver: Option<ironleaf_host::diagnostic_connection::HostTerminalResolver>,
    closed_identity: Option<ironleaf_auth_admission_candidate::NativeSessionIdentity>,
}
enum SharedPlayIo<'a> {
    Loading(SharedLoading<BoundedEncryptedTransport<'a>>),
    Completed(CompletedSharedLoading<BoundedEncryptedTransport<'a>>),
    FrozenLoading(
        ironleaf_host::diagnostic_connection::FrozenSharedLoading<BoundedEncryptedTransport<'a>>,
    ),
    FrozenCompleted(
        ironleaf_host::diagnostic_connection::FrozenCompletedSharedLoading<
            BoundedEncryptedTransport<'a>,
        >,
    ),
    Closed(
        ironleaf_host::diagnostic_connection::ClosedSharedTransfer<BoundedEncryptedTransport<'a>>,
    ),
}

/// Exclusive reservation of an unpublished resync obligation after this exact
/// terminal's native close has been checked. Drop retains the obligation.
pub(crate) struct PreparedClosedItemResync<'a> {
    pending: &'a mut bool,
}
impl PreparedClosedItemResync<'_> {
    /// C calls only after complete model retirement succeeds while every
    /// supplied closed terminal remains exclusively borrowed by its guard.
    pub(crate) fn cancel_after_retirement(self) {
        *self.pending = false;
    }
}
impl SharedPlayTerminal<'_> {
    pub(super) fn error(&self) -> Option<&SharedTerminalError> {
        self.retained.poll_error.as_ref()
    }
    fn check(&self) -> Result<(), SharedTerminalError> {
        if self.close_attempted
            || self.retained.poll_error.is_some()
            || self.input_ingress_fault
            || self.retained.stop.is_cancelled()
        {
            return Err(SharedTerminalError::Admission(AdmissionError::Cancelled));
        }
        let native = self
            .retained
            .native
            .as_ref()
            .ok_or(SharedTerminalError::Mismatch)?;
        if native.generation.is_none()
            || native.identity.is_none()
            || !native
                .identity
                .is_some_and(|uuid| self.retained.membership.contains(&uuid))
        {
            return Err(SharedTerminalError::Mismatch);
        }
        let matched = match self.io.as_ref() {
            Some(SharedPlayIo::Loading(core)) => {
                core.matches_terminal_resolver(&native.resolver)
                    && core.observes_live_custody(native)
            }
            Some(SharedPlayIo::Completed(core)) => {
                core.matches_terminal_resolver(&native.resolver)
                    && core.observes_live_custody(native)
            }
            _ => false,
        };
        if !matched {
            return Err(SharedTerminalError::Mismatch);
        }
        Ok(())
    }
}
impl<'a> SharedTerminalSlot<'a> {
    /// No qualified factory is changed here. The actual owner guard supplies
    /// every initial frame; this consumes the same ConfigurationOnly core.
    pub(crate) fn start_shared_loading(
        &mut self,
        owner: &mut SharedAlphaOwner,
        context: &crate::shared_frontend::QualifiedSharedContext,
    ) -> Result<(), SharedTerminalError> {
        let limits = context.limits();
        if !vacant(&self.reserved.play, self.reserved.play.capacity()) {
            return Err(SharedTerminalError::Mismatch);
        }
        let Some(phase) = self.phase.take() else {
            return Err(SharedTerminalError::Mismatch);
        };
        let SharedTerminalPhase::Prepared(mut source) = phase else {
            *self.phase = Some(phase);
            return Err(SharedTerminalError::Mismatch);
        };
        let Some(mut terminal) = source.0.pop() else {
            *self.phase = Some(SharedTerminalPhase::Prepared(source));
            return Err(SharedTerminalError::Mismatch);
        };
        self.reserved.prepared = source.0;
        let result = (|| {
            if terminal.stop.is_cancelled()
                || terminal.poll_error.is_some()
                || !terminal.core.as_ref().is_some_and(|core| {
                    terminal.native.as_ref().is_some_and(|native| {
                        native.matches_configuration(core) && core.observes_live_custody(native)
                    })
                })
            {
                return Err(SharedTerminalError::Mismatch);
            }
            let handle = terminal
                .handle
                .as_ref()
                .ok_or(SharedTerminalError::Mismatch)?;
            let mut guard = owner
                .prepare_v2_loading_guard(handle)
                .map_err(SharedTerminalError::Association)?;
            let plan = guard
                .prepare_initial_plan_with_context(
                    context,
                    context.bindings(),
                    limits,
                    context.credits(),
                )
                .map_err(|_| SharedTerminalError::Mismatch)?;
            let core = terminal.core.take().ok_or(SharedTerminalError::Mismatch)?;
            match core.start_shared_loading(
                plan,
                SharedLoadingLimits {
                    maximum_frames: limits.maximum_frames,
                    maximum_bytes: limits.maximum_framed_bytes,
                },
            ) {
                Ok(core) => Ok(core),
                Err(failure) => {
                    let (core, uncommitted) = failure.into_parts();
                    drop(uncommitted);
                    terminal.core = Some(core);
                    Err(SharedTerminalError::Mismatch)
                }
            }
        })();
        match result {
            Ok(core) => {
                let entity = match terminal
                    .handle
                    .as_ref()
                    .map(|handle| owner.v2_loading_entity(handle))
                {
                    Some(Ok(entity)) => entity,
                    _ => {
                        terminal.poll_error = Some(SharedTerminalError::Mismatch);
                        0
                    }
                };
                *self.phase = Some(SharedTerminalPhase::Play(publish(
                    &mut self.reserved.play,
                    SharedPlayTerminal {
                        retained: terminal,
                        io: Some(SharedPlayIo::Loading(core)),
                        permit: None,
                        ingress: None,
                        entity,
                        gates: [false; 3],
                        pending_drop_refusal_resync: false,
                        input_ingress_fault: false,
                        close_attempted: false,
                        closed_native: None,
                        closed_resolver: None,
                        closed_identity: None,
                    },
                )));
                Ok(())
            }
            Err(error) => {
                *self.phase = Some(SharedTerminalPhase::Prepared(publish(
                    &mut self.reserved.prepared,
                    terminal,
                )));
                Err(error)
            }
        }
    }

    /// One bounded poll; failure retains the actual core, segment, receipt and
    /// native output pair. Local completion alone does not authorize gameplay.
    pub(crate) fn poll_shared_loading(
        &mut self,
        owner: &mut SharedAlphaOwner,
    ) -> Result<DiagnosticProgress, SharedTerminalError> {
        let Some(SharedTerminalPhase::Play(terminal)) = self.phase.as_mut() else {
            return Err(SharedTerminalError::Mismatch);
        };
        let terminal = &mut **terminal;
        terminal.check()?;
        let Some(io) = terminal.io.take() else {
            return Err(SharedTerminalError::Mismatch);
        };
        match io {
            SharedPlayIo::Loading(mut core) => {
                let result = core.poll_loading().map_err(SharedTerminalError::Core);
                // finish itself checks every actual frame offset; an error never
                // creates a completed receipt, even after a partial write.
                if result.is_ok() {
                    match core.finish() {
                        Ok(completed) => terminal.io = Some(SharedPlayIo::Completed(completed)),
                        Err(core) => terminal.io = Some(SharedPlayIo::Loading(core)),
                    }
                } else {
                    terminal.io = Some(SharedPlayIo::Loading(core));
                }
                result
            }
            SharedPlayIo::Completed(mut core) => {
                let result = (|| {
                    if core.model_receipt().is_some() {
                        let handle = terminal
                            .retained
                            .handle
                            .as_ref()
                            .ok_or(SharedTerminalError::Mismatch)?;
                        core.handoff_model_receipt(|receipt| {
                            owner.accept_v2_loading_receipt(handle, receipt)
                        })
                        .map_err(|_| SharedTerminalError::Mismatch)?;
                        core.begin_play().map_err(SharedTerminalError::Core)?;
                    }
                    Ok(DiagnosticProgress::Quiesced)
                })();
                terminal.io = Some(SharedPlayIo::Completed(core));
                result
            }
            other => {
                terminal.io = Some(other);
                Err(SharedTerminalError::Mismatch)
            }
        }
    }
}

impl SharedTerminalSlot<'_> {
    /// Decode only a complete frame read from the retained concrete session.
    /// Semantic refusals are reported and consume that frame without weakening
    /// model validation; malformed syntax or transport failure remains an error.
    pub(crate) fn poll_shared_input(
        &mut self,
        owner: &mut SharedAlphaOwner,
        observers: &[&SharedResidentPermit],
        bindings: &FiniteSurvivalBindings,
        pending_items: &mut Option<ironleaf_integration::shared_alpha_owner::CommittedSharedItems>,
    ) -> Result<DiagnosticProgress, SharedTerminalError> {
        let Some(SharedTerminalPhase::Play(terminal)) = self.phase.as_mut() else {
            return Err(SharedTerminalError::Mismatch);
        };
        let terminal = &mut **terminal;
        terminal.check()?;
        if pending_items.is_some() {
            return Err(SharedTerminalError::Mismatch);
        }
        let Some(SharedPlayIo::Completed(core)) = terminal.io.as_mut() else {
            return Err(SharedTerminalError::Mismatch);
        };
        let progress = core.poll_input().map_err(SharedTerminalError::Core)?;
        let Some((id, payload)) = core.packet().map_err(SharedTerminalError::Core)? else {
            return Ok(progress);
        };
        let input = decode_shared_play(id, payload, terminal.entity)
            .map_err(SharedTerminalError::Ingress)?;
        if let (SharedPlayInput::Accept(_), Some(permit)) = (&input, terminal.permit.as_ref()) {
            if core.shared_output_position().is_some()
                || !owner
                    .v2_correction_output_drained(permit)
                    .map_err(SharedTerminalError::Association)?
            {
                // Retain this actual complete input frame. Output continues on
                // subsequent polls; early ACK cannot clear an unoffered fence.
                return Ok(DiagnosticProgress::Pending);
            }
        }
        let result = if let Some(permit) = terminal.permit.as_mut() {
            match input {
                SharedPlayInput::Accept(value) => owner
                    .accept_v2_play_correction(permit, value)
                    .map_err(SharedTerminalError::Association),
                SharedPlayInput::Move(value) => terminal
                    .ingress
                    .as_mut()
                    .ok_or(SharedTerminalError::Mismatch)?
                    .queue_movement(value)
                    .map_err(SharedTerminalError::Ingress),
                SharedPlayInput::PlayerInput(value) => owner
                    .apply_v2_player_input(permit, value)
                    .map_err(SharedTerminalError::Play),
                SharedPlayInput::Control(value) => owner
                    .apply_v2_advisory_control(permit, value)
                    .map_err(SharedTerminalError::Play),
                SharedPlayInput::SelectedSlot(value) => owner
                    .apply_v2_selection(permit, value)
                    .map_err(SharedTerminalError::Play),
                SharedPlayInput::Inventory(value) => owner
                    .apply_v2_inventory_payload(permit, value)
                    .map(|_| ())
                    .map_err(SharedTerminalError::Play),
                SharedPlayInput::Close(value) => owner
                    .apply_v2_close_payload(permit, value)
                    .map(|_| ())
                    .map_err(SharedTerminalError::Play),
                SharedPlayInput::Place(value) => owner
                    .apply_v2_placement(permit, observers, value, bindings)
                    .map_err(SharedTerminalError::Play),
                SharedPlayInput::Action(value) if matches!(value.action, 4 | 5) => {
                    let prepared = match owner.prepare_v2_selected_drop(permit, observers, value) {
                        Ok(prepared) => prepared,
                        Err(error)
                            if matches!(error, ironleaf_integration::shared_alpha_owner::SharedItemError::CorrectionPending)
                                || error.is_retryable_output_refusal() =>
                        {
                            // Explicitly refuse this predicted mutation. One
                            // bounded obligation coalesces refused Q frames;
                            // consume it so later ACK/heartbeat can progress.
                            terminal.pending_drop_refusal_resync = true;
                            core.consume_packet().map_err(SharedTerminalError::Core)?;
                            return Ok(progress);
                        }
                        Err(error) => return Err(SharedTerminalError::Item(error)),
                    };
                    *pending_items = Some(prepared.commit());
                    owner
                        .finish_v2_item_step(pending_items)
                        .map(|_| ())
                        .map_err(SharedTerminalError::Item)
                }
                SharedPlayInput::Action(value) => owner
                    .apply_v2_dig(permit, observers, value, bindings)
                    .map(|_| ())
                    .map_err(SharedTerminalError::Play),
                SharedPlayInput::KeepAlive(_) => {
                    return core
                        .consume_keepalive()
                        .map(|_| progress)
                        .map_err(SharedTerminalError::Core);
                }
                SharedPlayInput::UseItem(_)
                | SharedPlayInput::BatchReceived(_)
                | SharedPlayInput::Loaded => Err(SharedTerminalError::Mismatch),
            }
        } else {
            let handle = terminal
                .retained
                .handle
                .as_ref()
                .ok_or(SharedTerminalError::Mismatch)?;
            match input {
                SharedPlayInput::Accept(value) => owner
                    .accept_v2_loading_correction(handle, value)
                    .map(|_| terminal.gates[0] = true)
                    .map_err(SharedTerminalError::Association),
                SharedPlayInput::BatchReceived(value) => owner
                    .record_v2_loading_batch(handle, value)
                    .map(|_| terminal.gates[1] = true)
                    .map_err(SharedTerminalError::Association),
                SharedPlayInput::Loaded => owner
                    .record_v2_loaded(handle)
                    .map(|_| terminal.gates[2] = true)
                    .map_err(SharedTerminalError::Association),
                SharedPlayInput::KeepAlive(_) => {
                    return core
                        .consume_keepalive()
                        .map(|_| progress)
                        .map_err(SharedTerminalError::Core);
                }
                _ => Err(SharedTerminalError::Mismatch),
            }
        };
        if let Err(error) = core.consume_packet() {
            // An accepted model mutation may already have committed. Losing
            // the matching input handoff must not permit another dispatch.
            if result.is_ok() {
                terminal.input_ingress_fault = true;
            }
            return Err(SharedTerminalError::Core(error));
        }
        result?;
        // Use owned controls after their real commit, never a second clock.
        if let Some(permit) = terminal.permit.as_ref() {
            let observed = (|| {
                let stamp = owner
                    .v2_play_motion(permit)
                    .map_err(SharedTerminalError::Association)?;
                terminal
                    .ingress
                    .as_mut()
                    .ok_or(SharedTerminalError::Mismatch)?
                    .observe_controls(stamp)
                    .map_err(SharedTerminalError::Ingress)
            })();
            if let Err(error) = observed {
                terminal.input_ingress_fault = true;
                return Err(error);
            }
        } else if terminal.gates == [true; 3] {
            let handle = terminal
                .retained
                .handle
                .as_ref()
                .ok_or(SharedTerminalError::Mismatch)?;
            let stamp = owner
                .v2_loading_motion(handle)
                .map_err(SharedTerminalError::Association)?;
            let ingress =
                SharedMotionIngress::new(stamp, [0.0; 2]).map_err(SharedTerminalError::Ingress)?;
            terminal.permit = Some(
                owner
                    .activate_v2_play(&mut terminal.retained.handle)
                    .map_err(SharedTerminalError::Association)?,
            );
            terminal.ingress = Some(ingress);
        }
        Ok(progress)
    }

    pub(crate) fn poll_shared_output(
        &mut self,
        owner: &mut SharedAlphaOwner,
    ) -> Result<DiagnosticProgress, SharedTerminalError> {
        let Some(SharedTerminalPhase::Play(terminal)) = self.phase.as_mut() else {
            return Err(SharedTerminalError::Mismatch);
        };
        let terminal = &mut **terminal;
        terminal.check()?;
        let Some(SharedPlayIo::Completed(core)) = terminal.io.as_mut() else {
            return Err(SharedTerminalError::Mismatch);
        };
        if core.shared_output_position().is_some() {
            let result = core
                .poll_shared_output()
                .map_err(SharedTerminalError::Core)?;
            if core
                .shared_output_position()
                .is_some_and(|(offset, length, fault)| offset == length && !fault)
            {
                let permit = terminal
                    .permit
                    .as_ref()
                    .ok_or(SharedTerminalError::Mismatch)?;
                core.handoff_shared_output(|receipt| owner.complete_v2_output(permit, receipt))
                    .map_err(|_| SharedTerminalError::Mismatch)?;
            }
            return Ok(result);
        }
        // Complete correlated control output before reserving a model head.
        let progress = core.poll_keepalive().map_err(SharedTerminalError::Core)?;
        if let Some(permit) = terminal.permit.as_mut() {
            if let Some(prepared) = owner
                .prepare_output(permit)
                .map_err(|_| SharedTerminalError::Mismatch)?
            {
                // Refusal returns the real guard, whose drop changes no queue.
                if let Err((_error, prepared)) = core.queue_shared_output(prepared) {
                    let _uncommitted = prepared;
                    return Ok(progress);
                }
            }
        }
        Ok(progress)
    }
}

impl SharedTerminalSlot<'_> {
    pub(crate) fn shared_input_ingress_fault(&self) -> bool {
        matches!(self.phase.as_ref(), Some(SharedTerminalPhase::Play(terminal)) if terminal.input_ingress_fault)
    }

    /// Borrow only after the concrete same-session custody check. No generic
    /// receipt or caller flag can manufacture these retained operational parts.
    pub(crate) fn shared_operational_parts(
        &mut self,
    ) -> Result<
        Option<(
            &mut SharedResidentPermit,
            &mut SharedMotionIngress,
            std::time::Instant,
        )>,
        SharedTerminalError,
    > {
        let Some(SharedTerminalPhase::Play(terminal)) = self.phase.as_mut() else {
            return Ok(None);
        };
        let terminal = &mut **terminal;
        terminal.check()?;
        let Some(permit) = terminal.permit.as_mut() else {
            return Ok(None);
        };
        let ingress = terminal
            .ingress
            .as_mut()
            .ok_or(SharedTerminalError::Mismatch)?;
        Ok(Some((permit, ingress, terminal.retained.whole_deadline)))
    }
    pub(crate) fn shared_operational_permit(
        &self,
    ) -> Result<Option<&SharedResidentPermit>, SharedTerminalError> {
        let Some(SharedTerminalPhase::Play(terminal)) = self.phase.as_ref() else {
            return Ok(None);
        };
        terminal.check()?;
        Ok(terminal.permit.as_ref())
    }
}

impl SharedTerminalSlot<'_> {
    pub(crate) fn service_shared_pending(
        &mut self,
        owner: &mut SharedAlphaOwner,
        observers: &[&SharedResidentPermit],
        bindings: &FiniteSurvivalBindings,
    ) -> Result<(), SharedTerminalError> {
        let Some(SharedTerminalPhase::Play(terminal)) = self.phase.as_mut() else {
            return Ok(());
        };
        let terminal = &mut **terminal;
        terminal.check()?;
        let Some(permit) = terminal.permit.as_mut() else {
            return Ok(());
        };
        if terminal.pending_drop_refusal_resync {
            match owner.resync_v2_item_inventory(permit) {
                Ok(()) => terminal.pending_drop_refusal_resync = false,
                Err(ironleaf_integration::shared_alpha_owner::SharedPlayError::Owner(
                    ironleaf_integration::shared_alpha_owner::SharedOperationError::Busy,
                )) => {}
                Err(error) => return Err(SharedTerminalError::Play(error)),
            }
            return Ok(());
        }
        owner
            .service_v2_pending_harvest(permit, observers, bindings)
            .map(|_| ())
            .map_err(SharedTerminalError::Play)
    }
}

impl SharedPlayTerminal<'_> {
    fn closed_transfer_identity(
        &self,
    ) -> Result<
        ironleaf_integration::shared_loading_transfer::LoadingTransferIdentity,
        SharedTerminalError,
    > {
        let Some(SharedPlayIo::Closed(core)) = self.io.as_ref() else {
            return Err(SharedTerminalError::Mismatch);
        };
        let resolver = self
            .closed_resolver
            .as_ref()
            .ok_or(SharedTerminalError::Mismatch)?;
        let identity = self
            .closed_identity
            .as_ref()
            .ok_or(SharedTerminalError::Mismatch)?;
        let native = self
            .closed_native
            .as_ref()
            .ok_or(SharedTerminalError::Mismatch)?;
        let (length, offset) = native.retained_segment();
        let (_, output, output_offset) = core.retained_counts();
        if !core.matches_terminal_resolver(resolver)
            || !core.receipt().matches(identity)
            || native.has_unknown_outcome()
            || core.has_unknown_output()
            || length != offset
            || output != output_offset
            || core.loading_position().is_some()
        {
            return Err(SharedTerminalError::Mismatch);
        }
        Ok(core.identity())
    }
}
impl<'a> SharedTerminalSlot<'a> {
    /// Cleanup is allowed after EOF/expiry. Authority comes from the actual
    /// syscall/lease receipt matching the identity captured while sealed/live,
    /// never EOF, cancellation, a write count, or Drop alone.
    pub(crate) fn close_shared(&mut self) -> Result<(), SharedTerminalError> {
        use ironleaf_host::diagnostic_connection::SharedCloseError;
        let Some(SharedTerminalPhase::Play(terminal)) = self.phase.as_mut() else {
            return Err(SharedTerminalError::Mismatch);
        };
        let terminal = &mut **terminal;
        if terminal.close_attempted {
            return Err(SharedTerminalError::Mismatch);
        }
        let native = terminal
            .retained
            .native
            .as_ref()
            .ok_or(SharedTerminalError::Mismatch)?;
        if native.close_identity.is_none() || native.generation.is_none() {
            return Err(SharedTerminalError::Mismatch);
        }
        terminal.close_attempted = true;
        let io = terminal.io.take().ok_or(SharedTerminalError::Mismatch)?;
        let result = match io {
            SharedPlayIo::Loading(core) => match core.freeze().close_checked(&native.resolver) {
                Ok(core) => {
                    terminal.io = Some(SharedPlayIo::Closed(core));
                    Ok(())
                }
                Err(failure) => {
                    let (core, error) = failure.into_parts();
                    terminal.io = Some(SharedPlayIo::FrozenLoading(core));
                    Err(match error {
                        SharedCloseError::Shutdown(error) => {
                            SharedTerminalError::NativeClose(error)
                        }
                        _ => SharedTerminalError::Mismatch,
                    })
                }
            },
            SharedPlayIo::Completed(core) => match core.freeze().close_checked(&native.resolver) {
                Ok(core) => {
                    terminal.io = Some(SharedPlayIo::Closed(core));
                    Ok(())
                }
                Err(failure) => {
                    let (core, error) = failure.into_parts();
                    terminal.io = Some(SharedPlayIo::FrozenCompleted(core));
                    Err(match error {
                        SharedCloseError::Shutdown(error) => {
                            SharedTerminalError::NativeClose(error)
                        }
                        _ => SharedTerminalError::Mismatch,
                    })
                }
            },
            other => {
                terminal.io = Some(other);
                Err(SharedTerminalError::Mismatch)
            }
        };
        result?;
        let Some(SharedPlayIo::Closed(core)) = terminal.io.as_ref() else {
            return Err(SharedTerminalError::Mismatch);
        };
        if !native
            .close_identity
            .as_ref()
            .is_some_and(|identity| core.receipt().matches(identity))
        {
            return Err(SharedTerminalError::Mismatch);
        }
        let taken = terminal
            .retained
            .native
            .take()
            .ok_or(SharedTerminalError::Mismatch)?;
        let TakenNativeCustody {
            receiver,
            resolver,
            generation,
            identity,
            close_identity,
        } = taken;
        let Some(expected_generation) = generation else {
            terminal.retained.native = Some(TakenNativeCustody {
                receiver,
                resolver,
                generation,
                identity,
                close_identity,
            });
            return Err(SharedTerminalError::Mismatch);
        };
        match receiver.take(expected_generation) {
            Ok(state) => {
                terminal.closed_native = Some(state);
                terminal.closed_resolver = Some(resolver);
                terminal.closed_identity = close_identity;
                Ok(())
            }
            Err(receiver) => {
                terminal.retained.native = Some(TakenNativeCustody {
                    receiver,
                    resolver,
                    generation,
                    identity,
                    close_identity,
                });
                Err(SharedTerminalError::Mismatch)
            }
        }
    }
    pub(crate) fn closed_shared_identity(
        &self,
    ) -> Result<
        ironleaf_integration::shared_loading_transfer::LoadingTransferIdentity,
        SharedTerminalError,
    > {
        match self.phase.as_ref() {
            Some(SharedTerminalPhase::Play(terminal)) => terminal.closed_transfer_identity(),
            _ => Err(SharedTerminalError::Mismatch),
        }
    }
    pub(crate) fn prepare_closed_item_resync_cancel(
        &mut self,
        expected: ironleaf_integration::shared_loading_transfer::LoadingTransferIdentity,
    ) -> Result<PreparedClosedItemResync<'_>, SharedTerminalError> {
        let Some(SharedTerminalPhase::Play(terminal)) = self.phase.as_mut() else {
            return Err(SharedTerminalError::Mismatch);
        };
        let terminal = &mut **terminal;
        if terminal.input_ingress_fault || terminal.closed_transfer_identity()? != expected {
            return Err(SharedTerminalError::Mismatch);
        }
        Ok(PreparedClosedItemResync {
            pending: &mut terminal.pending_drop_refusal_resync,
        })
    }
    pub(crate) fn closed_item_resync_settled(&self) -> bool {
        matches!(self.phase.as_ref(), Some(SharedTerminalPhase::Play(terminal))
            if !terminal.pending_drop_refusal_resync && !terminal.input_ingress_fault)
    }
    pub(crate) fn closed_shared_ordinal(
        &self,
        owner: &SharedAlphaOwner,
    ) -> Result<Option<usize>, SharedTerminalError> {
        let Some(SharedTerminalPhase::Play(terminal)) = self.phase.as_ref() else {
            return Err(SharedTerminalError::Mismatch);
        };
        let identity = terminal.closed_transfer_identity()?;
        match terminal.permit.as_ref() {
            Some(permit) => {
                if owner
                    .v2_play_transfer(permit)
                    .map_err(SharedTerminalError::Association)?
                    != identity
                {
                    return Err(SharedTerminalError::Mismatch);
                }
                owner
                    .v2_play_ordinal(permit)
                    .map(Some)
                    .map_err(SharedTerminalError::Association)
            }
            None => Ok(None),
        }
    }
    pub(crate) fn take_closed_shared_permit(
        &mut self,
        owner: &SharedAlphaOwner,
    ) -> Result<Option<SharedResidentPermit>, SharedTerminalError> {
        let Some(SharedTerminalPhase::Play(terminal)) = self.phase.as_mut() else {
            return Err(SharedTerminalError::Mismatch);
        };
        let terminal = &mut **terminal;
        let identity = terminal.closed_transfer_identity()?;
        if let Some(permit) = terminal.permit.as_ref() {
            if owner
                .v2_play_transfer(permit)
                .map_err(SharedTerminalError::Association)?
                != identity
            {
                return Err(SharedTerminalError::Mismatch);
            }
        }
        Ok(terminal.permit.take())
    }
}
