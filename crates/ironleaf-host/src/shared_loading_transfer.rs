//! Concrete-core-owned loading segment bookkeeping. No authentication,
//! client delivery, or Play authority follows from this local custody.
use ironleaf_integration::shared_loading_transfer::{LoadingModelReceipt, LoadingTransferIdentity};

const MAX_FRAMES: usize = 25;
const MAX_BYTES: usize = 2_097_152;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TransferError {
    FrameLimit,
    ByteLimit,
    EmptyFrame,
    Allocation,
    InvalidCount,
    UnknownOutput,
    Incomplete,
}

/// This value belongs to the existing concrete core's private compositor.
/// Allocation and copying happen before model publication. It is not public
/// raw frame intake and cannot grant authentication or publish model heads.
#[must_use = "dropping a reservation does not publish model output"]
pub(crate) struct ReservedSegment {
    identity: LoadingTransferIdentity,
    cursor: SegmentCursor,
}
impl ReservedSegment {
    pub(crate) fn prepare(
        identity: LoadingTransferIdentity,
        frames: &[Vec<u8>],
        maximum_frames: usize,
        maximum_bytes: usize,
    ) -> Result<Self, TransferError> {
        if frames.is_empty() || frames.len() > maximum_frames || frames.len() > MAX_FRAMES {
            return Err(TransferError::FrameLimit);
        }
        if maximum_bytes > MAX_BYTES {
            return Err(TransferError::ByteLimit);
        }
        let mut total = 0_usize;
        for frame in frames {
            if frame.is_empty() {
                return Err(TransferError::EmptyFrame);
            }
            total = total
                .checked_add(frame.len())
                .ok_or(TransferError::ByteLimit)?;
            if total > maximum_bytes {
                return Err(TransferError::ByteLimit);
            }
        }
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(frames.len())
            .map_err(|_| TransferError::Allocation)?;
        for frame in frames {
            let mut copy = Vec::new();
            copy.try_reserve_exact(frame.len())
                .map_err(|_| TransferError::Allocation)?;
            copy.extend_from_slice(frame);
            owned.push(copy);
        }
        Ok(Self {
            identity,
            cursor: SegmentCursor {
                frames: owned,
                frame: 0,
                offset: 0,
                offered: 0,
                total,
                fault: false,
            },
        })
    }
    /// Check before B's infallible publication, while both owners are held.
    pub(crate) fn matches(&self, identity: LoadingTransferIdentity) -> bool {
        self.identity == identity
    }
    /// A mismatch returns both owners unchanged. ROOT must precheck before B
    /// commits, so a mismatch cannot arise in the intended publication step.
    pub(crate) fn attach(
        self,
        model: LoadingModelReceipt,
    ) -> Result<PublishedSegment, (Self, LoadingModelReceipt)> {
        if !self.matches(model.identity()) {
            return Err((self, model));
        }
        Ok(PublishedSegment {
            identity: self.identity,
            cursor: self.cursor,
            model,
        })
    }
}

struct SegmentCursor {
    frames: Vec<Vec<u8>>,
    frame: usize,
    offset: usize,
    offered: usize,
    total: usize,
    fault: bool,
}
impl SegmentCursor {
    fn remaining(&self) -> Option<&[u8]> {
        if self.fault {
            return None;
        }
        self.frames
            .get(self.frame)
            .map(|frame| &frame[self.offset..])
    }
    fn offer(&mut self, maximum: usize) -> Option<&[u8]> {
        if self.fault || maximum == 0 || self.offered != 0 {
            return None;
        }
        let length = self.remaining()?.len().min(maximum);
        self.offered = length;
        self.remaining().map(|bytes| &bytes[..length])
    }
    fn pending(&mut self) {
        self.offered = 0;
    }
    fn written(&mut self, count: usize) -> Result<(), TransferError> {
        if self.fault {
            return Err(TransferError::UnknownOutput);
        }
        let Some(frame) = self.frames.get(self.frame) else {
            return Err(TransferError::Incomplete);
        };
        if count == 0 || count > self.offered || count > frame.len() - self.offset {
            self.fault = true;
            return Err(TransferError::InvalidCount);
        }
        self.offered = 0;
        self.offset += count;
        if self.offset == frame.len() {
            self.frame += 1;
            self.offset = 0;
        }
        Ok(())
    }
    fn unknown(&mut self) {
        self.fault = true;
    }
    fn complete(&self) -> bool {
        !self.fault && self.frame == self.frames.len()
    }
}

/// Holds the exact frames, real model receipt and offsets after publication.
/// Unknown output is sticky; there is no rollback, refill or drop settlement.
#[must_use = "retain this segment and its model fence until settled explicitly"]
pub(crate) struct PublishedSegment {
    identity: LoadingTransferIdentity,
    cursor: SegmentCursor,
    model: LoadingModelReceipt,
}
impl PublishedSegment {
    pub(crate) fn offer(&mut self, maximum: usize) -> Option<&[u8]> {
        self.cursor.offer(maximum)
    }
    pub(crate) fn pending(&mut self) {
        self.cursor.pending();
    }
    pub(crate) fn position(&self) -> (usize, usize) {
        (self.cursor.frame, self.cursor.offset)
    }
    pub(crate) fn faulted(&self) -> bool {
        self.cursor.fault
    }
    /// Only the concrete core calls this with its actual known write count.
    pub(crate) fn written(&mut self, count: usize) -> Result<(), TransferError> {
        self.cursor.written(count)
    }
    /// Transport failure or untrustworthy count: keep the actual last known
    /// offset and owned frames, and never offer another write automatically.
    pub(crate) fn unknown(&mut self) {
        self.cursor.unknown();
    }
    pub(crate) fn finish(self) -> Result<HostCompletion, Self> {
        if !self.cursor.complete() {
            return Err(self);
        }
        Ok(HostCompletion {
            identity: self.identity,
            bytes: self.cursor.total,
            frames: self.cursor.frames.len(),
            model: Some(self.model),
        })
    }
}

/// One-shot ownership of both the completed local segment and B receipt.
/// This witnesses local accepted offsets only, never client receipt or auth.
#[must_use = "completion is not client delivery and does not settle the owner fence"]
pub(crate) struct HostCompletion {
    identity: LoadingTransferIdentity,
    bytes: usize,
    frames: usize,
    model: Option<LoadingModelReceipt>,
}
impl HostCompletion {
    pub(crate) fn identity(&self) -> LoadingTransferIdentity {
        self.identity
    }
    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }
    pub(crate) fn frames(&self) -> usize {
        self.frames
    }
}

/// The original receipt stays in its slot until acceptance succeeds.
#[derive(Debug, PartialEq, Eq)]
pub enum ReceiptHandoffError<E> {
    AlreadyConsumed,
    Pending,
    Refused(E),
}
fn handoff<R, E>(
    slot: &mut Option<R>,
    accept: impl FnOnce(&R) -> Result<(), E>,
) -> Result<(), ReceiptHandoffError<E>> {
    let receipt = slot.as_ref().ok_or(ReceiptHandoffError::AlreadyConsumed)?;
    accept(receipt).map_err(ReceiptHandoffError::Refused)?;
    drop(slot.take());
    Ok(())
}

// This file is a child of diagnostic_connection: it uses the existing core,
// rather than constructing a second legacy bootstrap or transport owner.
use super::{
    BoundedTransport, ConfigurationOnly, ConnectionCore, DiagnosticError, DiagnosticProgress,
    ExchangePhase, HostTerminalResolver, INPUT, OUTPUT, WriteAttempt, WriteOutcome, WriteResult,
    WriteSource,
};
use ironleaf_integration::shared_alpha_owner::GuardedInitialPlan;
use ironleaf_wire::frame::{FrameLimits, decode_uncompressed};
use std::{sync::Arc, time::Instant};

#[derive(Debug, Clone, Copy)]
pub struct SharedLoadingLimits {
    pub maximum_frames: usize,
    pub maximum_bytes: usize,
}

/// Both original owners are retained on every pre-publication refusal.
#[must_use = "failure retains the uncommitted plan and same host core"]
pub struct SharedLoadingStartFailure<'a, T: BoundedTransport> {
    core: ConfigurationOnly<T>,
    plan: GuardedInitialPlan<'a>,
    error: TransferError,
}
impl<'a, T: BoundedTransport> SharedLoadingStartFailure<'a, T> {
    pub fn into_parts(self) -> (ConfigurationOnly<T>, GuardedInitialPlan<'a>) {
        (self.core, self.plan)
    }
    pub fn error(&self) -> &'static str {
        match self.error {
            TransferError::FrameLimit => "frame-limit",
            TransferError::ByteLimit => "byte-limit",
            TransferError::EmptyFrame => "empty-frame",
            TransferError::Allocation => "allocation",
            TransferError::InvalidCount => "invalid-count",
            TransferError::UnknownOutput => "unknown-output",
            TransferError::Incomplete => "core-not-ready",
        }
    }
}

/// No authentication or operational readiness follows from this generic host.
#[must_use = "retains the actual core, output fence and model receipt"]
pub struct SharedLoading<T: BoundedTransport> {
    core: ConnectionCore<T>,
    segment: PublishedSegment,
}

impl<T: BoundedTransport> ConfigurationOnly<T> {
    /// The caller must be the private concrete compositor holding native
    /// custody. Generic T and this method do not establish authentication.
    pub fn start_shared_loading<'a>(
        self,
        plan: GuardedInitialPlan<'a>,
        limits: SharedLoadingLimits,
    ) -> Result<SharedLoading<T>, SharedLoadingStartFailure<'a, T>> {
        let actual_bytes = plan
            .frames()
            .iter()
            .try_fold(0_usize, |sum, frame| sum.checked_add(frame.len()));
        let failure = if self.core.configuration.phase() != ExchangePhase::CandidateComplete
            || self.core.transport.is_none()
            || self.core.terminal_fence.is_none()
            || !self.core.output.is_empty()
            || self.core.offset != 0
            || self.core.configuration.peek_output().is_some()
            || self.core.control.output().is_some()
            || self.core.input.len() > INPUT
            || self.core.input.capacity() < INPUT
            || self.core.output.capacity() < OUTPUT
            || self.core.quiescing
            || self.core.play_started
        {
            Some(TransferError::Incomplete)
        } else if plan.frame_count() == 0
            || plan.frame_count() > MAX_FRAMES
            || plan.frame_count() > limits.maximum_frames
            || plan.frame_count() > self.core.policy.frames().saturating_sub(self.core.frames)
        {
            Some(TransferError::FrameLimit)
        } else if actual_bytes != Some(plan.framed_bytes())
            || limits.maximum_bytes > MAX_BYTES
            || plan.framed_bytes() > limits.maximum_bytes
            || plan.framed_bytes() > self.core.policy.io_bytes().saturating_sub(self.core.bytes)
        {
            Some(TransferError::ByteLimit)
        } else if plan.frames().iter().any(Vec::is_empty) {
            Some(TransferError::EmptyFrame)
        } else {
            None
        };
        if let Some(error) = failure {
            return Err(SharedLoadingStartFailure {
                core: self,
                plan,
                error,
            });
        }
        // Everything needed by the host was allocated before this point. The
        // plan is the actual guard owner; no raw-frame constructor is involved.
        let identity = plan.identity();
        let total = plan.framed_bytes();
        let mut model = plan.commit_model();
        let frames = model.take_frames();
        let segment = PublishedSegment {
            identity,
            cursor: SegmentCursor {
                frames,
                frame: 0,
                offset: 0,
                offered: 0,
                total,
                fault: false,
            },
            model,
        };
        Ok(SharedLoading {
            core: self.core,
            segment,
        })
    }
}

impl<T: BoundedTransport> SharedLoading<T> {
    pub fn position(&self) -> (usize, usize) {
        self.segment.position()
    }
    pub fn faulted(&self) -> bool {
        self.segment.faulted()
    }
    pub fn matches_terminal_resolver(&self, resolver: &HostTerminalResolver) -> bool {
        self.core
            .terminal_fence
            .as_ref()
            .is_some_and(|fence| Arc::ptr_eq(&fence.identity, &resolver.identity))
    }
    /// One actual write at most. Errors retain this object and every owner.
    pub fn poll_loading(&mut self) -> Result<DiagnosticProgress, DiagnosticError> {
        self.core.begin_poll()?;
        if self.segment.cursor.complete() {
            return Ok(DiagnosticProgress::Quiesced);
        }
        if self.segment.faulted() {
            return Err(DiagnosticError::Transport);
        }
        let allowance = 4096.min(self.core.policy.io_bytes().saturating_sub(self.core.bytes));
        let position = self.segment.position();
        let offered = self
            .segment
            .offer(allowance)
            .ok_or(DiagnosticError::Budget)?;
        let length = offered.len();
        self.core.last_write_attempt = Some(WriteAttempt {
            source: WriteSource::Frame,
            offset: Some(position.1),
            offered: length,
            outcome: WriteOutcome::Offered,
        });
        let result = match self
            .core
            .transport
            .as_mut()
            .ok_or(DiagnosticError::Closed)?
            .write(offered)
        {
            Ok(value) => value,
            Err(_) => {
                self.segment.unknown();
                if let Some(attempt) = &mut self.core.last_write_attempt {
                    attempt.outcome = WriteOutcome::Unknown;
                }
                return Err(DiagnosticError::Transport);
            }
        };
        match result {
            WriteResult::Pending => {
                self.segment.pending();
                if let Some(attempt) = &mut self.core.last_write_attempt {
                    attempt.outcome = WriteOutcome::Pending;
                }
            }
            WriteResult::Bytes(count) => {
                if self.segment.written(count).is_err() {
                    if let Some(attempt) = &mut self.core.last_write_attempt {
                        attempt.outcome = WriteOutcome::Unknown;
                    }
                    return Err(DiagnosticError::InvalidCount);
                }
                self.core.bytes += count;
                if self.segment.position().0 != position.0 {
                    self.core.frames += 1;
                }
                if let Some(attempt) = &mut self.core.last_write_attempt {
                    attempt.outcome = WriteOutcome::Bytes(count);
                }
            }
        }
        // Record a known count before reporting expiry.
        if Instant::now() >= self.core.active_deadline() {
            return Err(DiagnosticError::Expired);
        }
        Ok(match result {
            WriteResult::Pending => DiagnosticProgress::Pending,
            WriteResult::Bytes(_) => DiagnosticProgress::Output,
        })
    }
    pub fn finish(self) -> Result<CompletedSharedLoading<T>, Self> {
        if !self.segment.cursor.complete() {
            return Err(self);
        }
        let Self { core, segment } = self;
        // Completion was checked above; preserve the owner even if invariants change.
        match segment.finish() {
            Ok(completion) => Ok(CompletedSharedLoading {
                core,
                completion,
                input_ready: None,
                play_attempted: false,
                input_fault: false,
                control_fault: false,
                output: None,
            }),
            Err(segment) => Err(Self { core, segment }),
        }
    }
    pub fn freeze(self) -> FrozenSharedLoading<T> {
        FrozenSharedLoading {
            core: self.core,
            segment: self.segment,
        }
    }
}

/// Same core and actual completion; still no authentication or client receipt.
#[must_use = "completion retains the core and model fence"]
pub struct CompletedSharedLoading<T: BoundedTransport> {
    core: ConnectionCore<T>,
    completion: HostCompletion,
    input_ready: Option<usize>,
    play_attempted: bool,
    input_fault: bool,
    control_fault: bool,
    output: Option<SharedOutputFlight>,
}

struct SharedOutputFlight {
    receipt: Option<ironleaf_integration::shared_alpha_owner::SharedOutputReceipt>,
    fault: bool,
}

#[derive(Debug)]
pub enum SharedOutputQueueError {
    Busy,
    Frame(ironleaf_wire::WireError),
    Limit,
}
impl<T: BoundedTransport> CompletedSharedLoading<T> {
    pub fn identity(&self) -> LoadingTransferIdentity {
        self.completion.identity()
    }
    pub fn completion_counts(&self) -> (usize, usize) {
        (self.completion.frames(), self.completion.bytes())
    }
    pub fn matches_terminal_resolver(&self, resolver: &HostTerminalResolver) -> bool {
        self.core
            .terminal_fence
            .as_ref()
            .is_some_and(|fence| Arc::ptr_eq(&fence.identity, &resolver.identity))
    }
    /// Enters the actual native protocol state, not shared gameplay authority.
    pub fn begin_play(&mut self) -> Result<(), DiagnosticError> {
        if self.core.play_started || self.play_attempted {
            return Err(DiagnosticError::InvalidInitialState);
        }
        let transition_deadline = self.core.active_deadline();
        if Instant::now() >= transition_deadline {
            return Err(DiagnosticError::Expired);
        }
        let hooks = self
            .core
            .hooks
            .as_ref()
            .ok_or(DiagnosticError::InvalidInitialState)?;
        self.play_attempted = true;
        (hooks.begin_play)(
            self.core
                .transport
                .as_mut()
                .ok_or(DiagnosticError::Closed)?,
        )
        .map_err(|_| DiagnosticError::Transport)?;
        self.core.play_started = true;
        if Instant::now() >= transition_deadline {
            self.input_fault = true;
            return Err(DiagnosticError::Expired);
        }
        if let Some(seconds) = self.core.policy.play_seconds() {
            self.core.play_work_deadline = self
                .core
                .play_work_deadline
                .min(Instant::now() + std::time::Duration::from_secs(seconds));
            self.core.rate = Some(ironleaf_session_policy::FrameRate::new(
                self.core.control_now(),
            ));
        }
        let now = self.core.control_now();
        self.core.control.begin(now);
        Ok(())
    }
    /// Receive a complete bounded frame from the same transport. The native
    /// before-action hook runs once before exposing it; it is not a Ready grant.
    pub fn poll_input(&mut self) -> Result<DiagnosticProgress, DiagnosticError> {
        if !self.core.play_started || self.input_fault {
            return Err(DiagnosticError::InvalidInitialState);
        }
        if Instant::now() >= self.core.active_deadline() {
            return Err(DiagnosticError::Expired);
        }
        if self.input_ready.is_some() {
            return Ok(DiagnosticProgress::Input);
        }
        self.core.begin_poll()?;
        let limits = FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 5,
        };
        let initial = match decode_uncompressed(&self.core.input, limits) {
            Ok(packet) => packet.is_some(),
            Err(error) => {
                self.input_fault = true;
                return Err(DiagnosticError::Frame(error));
            }
        };
        if !initial {
            let mut bytes = [0_u8; 4096];
            let room = (INPUT - self.core.input.len())
                .min(bytes.len())
                .min(self.core.policy.io_bytes().saturating_sub(self.core.bytes));
            if room == 0 {
                return Err(DiagnosticError::Budget);
            }
            let received = match self
                .core
                .transport
                .as_mut()
                .ok_or(DiagnosticError::Closed)?
                .read(&mut bytes[..room])
            {
                Ok(value) => value,
                Err(_) => {
                    self.input_fault = true;
                    return Err(DiagnosticError::Transport);
                }
            };
            match received {
                super::ReadResult::Pending => return Ok(DiagnosticProgress::Pending),
                super::ReadResult::Eof => {
                    self.input_fault = true;
                    return Err(DiagnosticError::Eof);
                }
                super::ReadResult::Bytes(count) => {
                    if count == 0 || count > room {
                        self.input_fault = true;
                        return Err(DiagnosticError::InvalidCount);
                    }
                    self.core.input.extend_from_slice(&bytes[..count]);
                    self.core.bytes += count;
                    if Instant::now() >= self.core.active_deadline() {
                        return Err(DiagnosticError::Expired);
                    }
                }
            }
        }
        let packet = match decode_uncompressed(&self.core.input, limits) {
            Ok(packet) => packet,
            Err(error) => {
                self.input_fault = true;
                return Err(DiagnosticError::Frame(error));
            }
        };
        let Some(packet) = packet else {
            return Ok(DiagnosticProgress::Pending);
        };
        let consumed = packet.consumed;
        if self.core.actions >= self.core.policy.envelopes() {
            return Err(DiagnosticError::Budget);
        }
        let now = self.core.control_now();
        if self.core.rate.as_mut().is_some_and(|rate| !rate.admit(now)) {
            return Err(DiagnosticError::Budget);
        }
        let hooks = self
            .core
            .hooks
            .as_ref()
            .ok_or(DiagnosticError::InvalidInitialState)?;
        if (hooks.before_action)(
            self.core
                .transport
                .as_mut()
                .ok_or(DiagnosticError::Closed)?,
        )
        .is_err()
        {
            self.input_fault = true;
            return Err(DiagnosticError::Budget);
        }
        self.core.actions += 1;
        self.input_ready = Some(consumed);
        if Instant::now() >= self.core.active_deadline() {
            return Err(DiagnosticError::Expired);
        }
        Ok(DiagnosticProgress::Input)
    }
    pub fn packet(&self) -> Result<Option<(i32, &[u8])>, DiagnosticError> {
        if Instant::now() >= self.core.active_deadline() {
            return Err(DiagnosticError::Expired);
        }
        if self.input_fault {
            return Err(DiagnosticError::InvalidInitialState);
        }
        if self.input_ready.is_none() {
            return Ok(None);
        }
        let packet = decode_uncompressed(
            &self.core.input,
            FrameLimits {
                maximum_body_bytes: 4096,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(DiagnosticError::Frame)?;
        Ok(packet.map(|packet| (packet.id, packet.payload)))
    }
    /// Consume only the currently borrowed frame; the caller cannot provide a
    /// byte count. Semantic acceptance remains the model/compositor's job.
    pub fn consume_packet(&mut self) -> Result<(), DiagnosticError> {
        if Instant::now() >= self.core.active_deadline() {
            return Err(DiagnosticError::Expired);
        }
        if self.input_fault {
            return Err(DiagnosticError::InvalidInitialState);
        }
        let count = self
            .input_ready
            .take()
            .ok_or(DiagnosticError::InvalidInitialState)?;
        self.core.input.drain(..count);
        self.core.pre_probe_input_bytes = self.core.pre_probe_input_bytes.saturating_sub(count);
        self.core.frames += 1;
        Ok(())
    }
    /// Poll the existing correlated keepalive owner on this same core. This is
    /// liveness scheduling only, never a shared gameplay eligibility decision.
    pub fn poll_keepalive(&mut self) -> Result<DiagnosticProgress, DiagnosticError> {
        if !self.core.play_started || self.control_fault {
            return Err(DiagnosticError::InvalidInitialState);
        }
        self.core.begin_poll()?;
        self.core.poll_control(true)?;
        if self.output.is_some() {
            return Ok(DiagnosticProgress::Pending);
        }
        let Some(source) = self.core.control.output() else {
            return Ok(DiagnosticProgress::Pending);
        };
        let allowance = 4096.min(self.core.policy.io_bytes().saturating_sub(self.core.bytes));
        if allowance == 0 {
            return Err(DiagnosticError::Budget);
        }
        let source = &source[..source.len().min(allowance)];
        let offered = source.len();
        self.core.last_write_attempt = Some(WriteAttempt {
            source: WriteSource::Control,
            offset: None,
            offered,
            outcome: WriteOutcome::Offered,
        });
        let result = match self
            .core
            .transport
            .as_mut()
            .ok_or(DiagnosticError::Closed)?
            .write(source)
        {
            Ok(value) => value,
            Err(_) => {
                self.control_fault = true;
                if let Some(attempt) = &mut self.core.last_write_attempt {
                    attempt.outcome = WriteOutcome::Unknown;
                }
                return Err(DiagnosticError::Transport);
            }
        };
        match result {
            WriteResult::Pending => {
                if let Some(attempt) = &mut self.core.last_write_attempt {
                    attempt.outcome = WriteOutcome::Pending;
                }
            }
            WriteResult::Bytes(count) => {
                if count == 0 || count > offered {
                    self.control_fault = true;
                    if let Some(attempt) = &mut self.core.last_write_attempt {
                        attempt.outcome = WriteOutcome::Unknown;
                    }
                    return Err(DiagnosticError::InvalidCount);
                }
                self.core.bytes += count;
                if let Some(attempt) = &mut self.core.last_write_attempt {
                    attempt.outcome = WriteOutcome::Bytes(count);
                }
                let now = self.core.control_now();
                if let Err(error) = self.core.control.written(count, now) {
                    self.control_fault = true;
                    return Err(DiagnosticError::Control(error));
                }
            }
        }
        if Instant::now() >= self.core.active_deadline() {
            return Err(DiagnosticError::Expired);
        }
        Ok(match result {
            WriteResult::Pending => DiagnosticProgress::Pending,
            WriteResult::Bytes(_) => DiagnosticProgress::Output,
        })
    }
    /// Correlate only the currently retained keepalive frame, including the
    /// original pre-probe input ordering rule, then consume that exact frame.
    pub fn consume_keepalive(&mut self) -> Result<(), DiagnosticError> {
        if Instant::now() >= self.core.active_deadline() {
            return Err(DiagnosticError::Expired);
        }
        if self.input_fault {
            return Err(DiagnosticError::InvalidInitialState);
        }
        if self.input_ready.is_none() || self.core.pre_probe_input_bytes != 0 {
            return Err(DiagnosticError::EarlyControl);
        }
        let packet = decode_uncompressed(
            &self.core.input,
            FrameLimits {
                maximum_body_bytes: 4096,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(DiagnosticError::Frame)?
        .ok_or(DiagnosticError::InvalidInitialState)?;
        if packet.id != 0x1c {
            return Err(DiagnosticError::InvalidInitialState);
        }
        let now = self.core.control_now();
        self.core
            .control
            .accept(packet.payload, now)
            .map_err(DiagnosticError::Control)?;
        self.consume_packet()
    }
    pub fn model_receipt(&self) -> Option<&LoadingModelReceipt> {
        self.completion.model.as_ref()
    }
    /// Concrete C checks its own native seal and same-session custody before
    /// calling. A refusal cannot remove or replace the original receipt.
    /// This model-local handoff does not itself authorize authenticated Play.
    pub fn handoff_model_receipt<E>(
        &mut self,
        accept: impl FnOnce(&LoadingModelReceipt) -> Result<(), E>,
    ) -> Result<(), ReceiptHandoffError<E>> {
        handoff(&mut self.completion.model, accept)
    }
    /// Reserve and frame the actual B-owned head before its infallible commit.
    /// The concrete compositor must check this head's association against the
    /// authenticated same-session owner before calling this generic method.
    pub fn queue_shared_output<'a>(
        &mut self,
        prepared: ironleaf_integration::shared_alpha_owner::PreparedSharedOutput<'a>,
    ) -> Result<
        (),
        (
            SharedOutputQueueError,
            ironleaf_integration::shared_alpha_owner::PreparedSharedOutput<'a>,
        ),
    > {
        if self.output.is_some()
            || self.completion.model.is_some()
            || !self.core.play_started
            || !self.core.output.is_empty()
            || self.core.offset != 0
            || self.core.control.output().is_some()
        {
            return Err((SharedOutputQueueError::Busy, prepared));
        }
        let frame = match ironleaf_wire::frame::encode_uncompressed(
            prepared.packet_id(),
            prepared.payload(),
            FrameLimits {
                maximum_body_bytes: 517,
                maximum_length_prefix_bytes: 5,
            },
        ) {
            Ok(frame) => frame,
            Err(error) => return Err((SharedOutputQueueError::Frame(error), prepared)),
        };
        if frame.len() > self.core.output.capacity()
            || frame.len() > self.core.policy.io_bytes().saturating_sub(self.core.bytes)
            || self.core.frames >= self.core.policy.frames()
        {
            return Err((SharedOutputQueueError::Limit, prepared));
        }
        self.core.output.extend_from_slice(&frame);
        let receipt = prepared.commit();
        self.output = Some(SharedOutputFlight {
            receipt: Some(receipt),
            fault: false,
        });
        Ok(())
    }
    /// Writes at most one fragment on the existing transport, retaining the
    /// original receipt, buffer, offset and terminal fence on every refusal.
    pub fn poll_shared_output(&mut self) -> Result<DiagnosticProgress, DiagnosticError> {
        self.core.begin_poll()?;
        let output = self
            .output
            .as_mut()
            .ok_or(DiagnosticError::InvalidInitialState)?;
        if output.fault {
            return Err(DiagnosticError::Transport);
        }
        if self.core.offset == self.core.output.len() {
            return Ok(DiagnosticProgress::Quiesced);
        }
        let allowance = 4096.min(self.core.policy.io_bytes().saturating_sub(self.core.bytes));
        if allowance == 0 {
            return Err(DiagnosticError::Budget);
        }
        let source = &self.core.output[self.core.offset..];
        let source = &source[..source.len().min(allowance)];
        let offered = source.len();
        self.core.last_write_attempt = Some(WriteAttempt {
            source: WriteSource::Frame,
            offset: Some(self.core.offset),
            offered,
            outcome: WriteOutcome::Offered,
        });
        let result = match self
            .core
            .transport
            .as_mut()
            .ok_or(DiagnosticError::Closed)?
            .write(source)
        {
            Ok(value) => value,
            Err(_) => {
                output.fault = true;
                if let Some(attempt) = &mut self.core.last_write_attempt {
                    attempt.outcome = WriteOutcome::Unknown;
                }
                return Err(DiagnosticError::Transport);
            }
        };
        match result {
            WriteResult::Pending => {
                if let Some(attempt) = &mut self.core.last_write_attempt {
                    attempt.outcome = WriteOutcome::Pending;
                }
            }
            WriteResult::Bytes(count) => {
                if count == 0 || count > offered {
                    output.fault = true;
                    if let Some(attempt) = &mut self.core.last_write_attempt {
                        attempt.outcome = WriteOutcome::Unknown;
                    }
                    return Err(DiagnosticError::InvalidCount);
                }
                self.core.offset += count;
                self.core.bytes += count;
                if self.core.offset == self.core.output.len() {
                    self.core.frames += 1;
                }
                if let Some(attempt) = &mut self.core.last_write_attempt {
                    attempt.outcome = WriteOutcome::Bytes(count);
                }
            }
        }
        if Instant::now() >= self.core.active_deadline() {
            return Err(DiagnosticError::Expired);
        }
        Ok(match result {
            WriteResult::Pending => DiagnosticProgress::Pending,
            WriteResult::Bytes(_) => DiagnosticProgress::Output,
        })
    }
    pub fn shared_output_position(&self) -> Option<(usize, usize, bool)> {
        self.output
            .as_ref()
            .map(|output| (self.core.offset, self.core.output.len(), output.fault))
    }
    /// Handoff only after complete local offsets. A refusal retains both the
    /// receipt and output bytes; success does not imply client delivery.
    pub fn handoff_shared_output<E>(
        &mut self,
        accept: impl FnOnce(
            &ironleaf_integration::shared_alpha_owner::SharedOutputReceipt,
        ) -> Result<(), E>,
    ) -> Result<(), ReceiptHandoffError<E>> {
        let Some(output) = self.output.as_mut() else {
            return Err(ReceiptHandoffError::AlreadyConsumed);
        };
        if output.fault || self.core.offset != self.core.output.len() {
            return Err(ReceiptHandoffError::Pending);
        }
        handoff(&mut output.receipt, accept)?;
        self.output = None;
        self.core.output.clear();
        self.core.offset = 0;
        Ok(())
    }
    pub fn freeze(self) -> FrozenCompletedSharedLoading<T> {
        FrozenCompletedSharedLoading {
            core: self.core,
            completion: self.completion,
            input_ready: self.input_ready,
            play_attempted: self.play_attempted,
            input_fault: self.input_fault,
            control_fault: self.control_fault,
            output: self.output,
        }
    }
}

impl<T: BoundedTransport + super::ConfigurationTransportObservation> SharedLoading<T> {
    pub fn observes_live_custody(&self, custody: &T::Custody) -> bool {
        self.core
            .transport
            .as_ref()
            .is_some_and(|transport| transport.observes_live_custody(custody))
    }
}
impl<T: BoundedTransport + super::ConfigurationTransportObservation> CompletedSharedLoading<T> {
    pub fn observes_live_custody(&self, custody: &T::Custody) -> bool {
        self.core
            .transport
            .as_ref()
            .is_some_and(|transport| transport.observes_live_custody(custody))
    }
}

/// Frozen unresolved same-core custody. This is not legacy FrozenClosedHost:
/// it has no fabricated CandidateBootstrap or implicit fence settlement.
#[must_use = "frozen custody does not prove native close or settle output"]
pub struct FrozenSharedLoading<T: BoundedTransport> {
    core: ConnectionCore<T>,
    segment: PublishedSegment,
}
impl<T: BoundedTransport> FrozenSharedLoading<T> {
    pub fn matches_terminal_resolver(&self, resolver: &HostTerminalResolver) -> bool {
        self.core
            .terminal_fence
            .as_ref()
            .is_some_and(|fence| Arc::ptr_eq(&fence.identity, &resolver.identity))
    }
    pub fn position(&self) -> (usize, usize) {
        self.segment.position()
    }
    pub fn faulted(&self) -> bool {
        self.segment.faulted()
    }
    pub fn stop_local(&mut self, resolver: &HostTerminalResolver) -> bool {
        if !self.matches_terminal_resolver(resolver) {
            return false;
        }
        self.core.transport.take().is_some()
    }
}

/// Retains completed output, unread input, model receipt and terminal fence.
#[must_use = "frozen completion is not a native close or fence settlement"]
pub struct FrozenCompletedSharedLoading<T: BoundedTransport> {
    core: ConnectionCore<T>,
    completion: HostCompletion,
    input_ready: Option<usize>,
    play_attempted: bool,
    input_fault: bool,
    control_fault: bool,
    output: Option<SharedOutputFlight>,
}
impl<T: BoundedTransport> FrozenCompletedSharedLoading<T> {
    pub fn matches_terminal_resolver(&self, resolver: &HostTerminalResolver) -> bool {
        self.core
            .terminal_fence
            .as_ref()
            .is_some_and(|fence| Arc::ptr_eq(&fence.identity, &resolver.identity))
    }
    pub fn identity(&self) -> LoadingTransferIdentity {
        self.completion.identity()
    }
    pub fn has_pending_input(&self) -> bool {
        self.input_ready.is_some() || !self.core.input.is_empty()
    }
    pub fn input_faulted(&self) -> bool {
        self.input_fault
    }
    pub fn control_faulted(&self) -> bool {
        self.control_fault
    }
    pub fn play_attempted(&self) -> bool {
        self.play_attempted
    }
    pub fn shared_output_position(&self) -> Option<(usize, usize, bool)> {
        self.output
            .as_ref()
            .map(|output| (self.core.offset, self.core.output.len(), output.fault))
    }
    pub fn stop_local(&mut self, resolver: &HostTerminalResolver) -> bool {
        if !self.matches_terminal_resolver(resolver) {
            return false;
        }
        self.core.transport.take().is_some()
    }
}

/// The concrete transport performs its own checked shutdown. A generic trait
/// implementation is not authentication, client delivery or native proof.
pub trait SharedTransportShutdown: BoundedTransport {
    type Receipt;
    type Error;
    fn shutdown_checked(&mut self) -> Result<Self::Receipt, Self::Error>;
}

#[derive(Debug)]
pub enum SharedCloseError<E> {
    ResolverMismatch,
    MissingTransport,
    Shutdown(E),
}

/// A close refusal retains the exact frozen owner and the original error.
#[must_use = "close failure retains the frozen owner and unresolved custody"]
pub struct SharedCloseFailure<O, E> {
    owner: O,
    error: SharedCloseError<E>,
}
impl<O, E> SharedCloseFailure<O, E> {
    pub fn error(&self) -> &SharedCloseError<E> {
        &self.error
    }
    pub fn into_parts(self) -> (O, SharedCloseError<E>) {
        (self.owner, self.error)
    }
}

fn close_transport<T, R, E>(
    slot: &mut Option<T>,
    shutdown: impl FnOnce(&mut T) -> Result<R, E>,
) -> Result<R, SharedCloseError<E>> {
    let transport = slot.as_mut().ok_or(SharedCloseError::MissingTransport)?;
    let receipt = shutdown(transport).map_err(SharedCloseError::Shutdown)?;
    // This is the first transport drop and is reachable only on success.
    drop(slot.take());
    Ok(receipt)
}

enum ClosedSharedOwner<T: SharedTransportShutdown> {
    Loading(FrozenSharedLoading<T>),
    Completed(FrozenCompletedSharedLoading<T>),
}

/// Retains the entire original frozen owner and the actual shutdown receipt.
/// No buffer, output receipt or terminal fence is cleared by this transition.
#[must_use = "closed custody is not delivery, native output retirement or supervisor completion"]
pub struct ClosedSharedTransfer<T: SharedTransportShutdown> {
    owner: ClosedSharedOwner<T>,
    receipt: T::Receipt,
}
impl<T: SharedTransportShutdown> ClosedSharedTransfer<T> {
    pub fn receipt(&self) -> &T::Receipt {
        &self.receipt
    }
    pub fn matches_terminal_resolver(&self, resolver: &HostTerminalResolver) -> bool {
        match &self.owner {
            ClosedSharedOwner::Loading(owner) => owner.matches_terminal_resolver(resolver),
            ClosedSharedOwner::Completed(owner) => owner.matches_terminal_resolver(resolver),
        }
    }
    pub fn identity(&self) -> LoadingTransferIdentity {
        match &self.owner {
            ClosedSharedOwner::Loading(owner) => owner.segment.identity,
            ClosedSharedOwner::Completed(owner) => owner.completion.identity(),
        }
    }
    /// Retained input bytes, output bytes, and current frame offset. For a
    /// multi-frame loading segment, use `loading_position` for the index.
    pub fn retained_counts(&self) -> (usize, usize, usize) {
        match &self.owner {
            ClosedSharedOwner::Loading(owner) => (
                owner.core.input.len(),
                owner.segment.cursor.total,
                owner.segment.cursor.offset,
            ),
            ClosedSharedOwner::Completed(owner) => (
                owner.core.input.len(),
                owner.core.output.len(),
                owner.core.offset,
            ),
        }
    }
    /// Loading frame index and in-frame offset remain available after close.
    pub fn loading_position(&self) -> Option<(usize, usize)> {
        match &self.owner {
            ClosedSharedOwner::Loading(owner) => Some(owner.segment.position()),
            ClosedSharedOwner::Completed(_) => None,
        }
    }
    /// Only retained host-side unknown/fault observations; native receiver
    /// inspection and concrete receipt validation remain separate gates.
    pub fn has_unknown_output(&self) -> bool {
        match &self.owner {
            ClosedSharedOwner::Loading(owner) => {
                owner.segment.faulted()
                    || owner.core.last_write_attempt.is_some_and(|attempt| {
                        matches!(
                            attempt.outcome,
                            WriteOutcome::Offered | WriteOutcome::Unknown
                        )
                    })
            }
            ClosedSharedOwner::Completed(owner) => {
                owner.control_fault
                    || owner.output.as_ref().is_some_and(|output| output.fault)
                    || owner.core.last_write_attempt.is_some_and(|attempt| {
                        matches!(
                            attempt.outcome,
                            WriteOutcome::Offered | WriteOutcome::Unknown
                        )
                    })
            }
        }
    }
}

impl<T: SharedTransportShutdown> FrozenSharedLoading<T> {
    pub fn close_checked(
        mut self,
        resolver: &HostTerminalResolver,
    ) -> Result<ClosedSharedTransfer<T>, SharedCloseFailure<Self, T::Error>> {
        if !self.matches_terminal_resolver(resolver) {
            return Err(SharedCloseFailure {
                owner: self,
                error: SharedCloseError::ResolverMismatch,
            });
        }
        match close_transport(&mut self.core.transport, T::shutdown_checked) {
            Ok(receipt) => Ok(ClosedSharedTransfer {
                owner: ClosedSharedOwner::Loading(self),
                receipt,
            }),
            Err(error) => Err(SharedCloseFailure { owner: self, error }),
        }
    }
}

impl<T: SharedTransportShutdown> FrozenCompletedSharedLoading<T> {
    pub fn close_checked(
        mut self,
        resolver: &HostTerminalResolver,
    ) -> Result<ClosedSharedTransfer<T>, SharedCloseFailure<Self, T::Error>> {
        if !self.matches_terminal_resolver(resolver) {
            return Err(SharedCloseFailure {
                owner: self,
                error: SharedCloseError::ResolverMismatch,
            });
        }
        match close_transport(&mut self.core.transport, T::shutdown_checked) {
            Ok(receipt) => Ok(ClosedSharedTransfer {
                owner: ClosedSharedOwner::Completed(self),
                receipt,
            }),
            Err(error) => Err(SharedCloseFailure { owner: self, error }),
        }
    }
}

#[cfg(test)]
#[path = "shared_loading_transfer_tests.rs"]
mod tests;
