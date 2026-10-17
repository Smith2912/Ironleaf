//! Bounded socket-free buffering and output acknowledgement for the status candidate.
use std::collections::VecDeque;

use crate::{
    Phase, SessionError, SessionEvent, StatusInfo,
    candidate::{CandidateLimits, Java26_3StatusCandidate},
    profile::SchemaError,
};
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, decode_uncompressed},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamLimits {
    pub maximum_input_bytes: usize,
    pub maximum_output_bytes: usize,
    pub maximum_output_frames: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessBudget {
    pub maximum_frames: usize,
    pub maximum_frame_bytes: usize,
}
#[derive(Debug, PartialEq, Eq)]
pub enum StreamBuildError {
    Schema(SchemaError),
    InvalidLimits,
    AllocationCapacity,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamInputError {
    Closing,
    InputEnded,
    InputCapacity,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputConsumeError {
    NoOutput,
    TooManyBytes,
}
#[derive(Debug, PartialEq, Eq)]
pub enum StreamCloseReason {
    Session(SessionError),
    TruncatedInput,
    InputFrameCapacity,
    OutputFrameCapacity,
    InputEof,
    PongComplete,
    TransportFault,
    Cancelled,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessStop {
    NeedInput,
    FrameBudget,
    ByteBudget,
    OutputBackpressure,
    Draining,
    Closed,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessReport {
    pub frames: usize,
    pub bytes_consumed: usize,
    pub bytes_discarded: usize,
    pub stop: ProcessStop,
}

#[derive(Debug)]
struct OutputFrame {
    bytes: Vec<u8>,
    offset: usize,
}

#[derive(Debug)]
pub struct CandidateStream {
    candidate: Java26_3StatusCandidate,
    frame: FrameLimits,
    limits: StreamLimits,
    input: Vec<u8>,
    output: VecDeque<OutputFrame>,
    unsent_bytes: usize,
    retained_bytes: usize,
    input_ended: bool,
    close_reason: Option<StreamCloseReason>,
}

impl CandidateStream {
    pub fn new(
        candidate_limits: CandidateLimits,
        limits: StreamLimits,
    ) -> Result<Self, StreamBuildError> {
        let candidate =
            Java26_3StatusCandidate::new(candidate_limits).map_err(StreamBuildError::Schema)?;
        let frame_bytes = candidate_limits
            .maximum_frame_body_bytes
            .checked_add(3)
            .ok_or(StreamBuildError::InvalidLimits)?;
        let output_bytes = frame_bytes
            .checked_mul(2)
            .ok_or(StreamBuildError::InvalidLimits)?;
        if limits.maximum_input_bytes == 0
            || limits.maximum_input_bytes > frame_bytes
            || limits.maximum_output_bytes == 0
            || limits.maximum_output_bytes > output_bytes
            || !(1..=2).contains(&limits.maximum_output_frames)
        {
            return Err(StreamBuildError::InvalidLimits);
        }
        let mut input = Vec::new();
        input
            .try_reserve_exact(limits.maximum_input_bytes)
            .map_err(|_| StreamBuildError::AllocationCapacity)?;
        let mut output = VecDeque::new();
        output
            .try_reserve_exact(limits.maximum_output_frames)
            .map_err(|_| StreamBuildError::AllocationCapacity)?;
        Ok(Self {
            candidate,
            frame: FrameLimits {
                maximum_body_bytes: candidate_limits.maximum_frame_body_bytes,
                maximum_length_prefix_bytes: 3,
            },
            limits,
            input,
            output,
            unsent_bytes: 0,
            retained_bytes: 0,
            input_ended: false,
            close_reason: None,
        })
    }

    pub fn input_len(&self) -> usize {
        self.input.len()
    }
    pub fn input_remaining(&self) -> usize {
        if self.input_ended || self.close_reason.is_some() {
            0
        } else {
            self.limits.maximum_input_bytes - self.input.len()
        }
    }
    pub fn phase(&self) -> Phase {
        self.candidate.phase()
    }
    pub fn output_bytes(&self) -> usize {
        self.unsent_bytes
    }
    pub fn retained_output_bytes(&self) -> usize {
        self.retained_bytes
    }
    pub fn queued_output_frames(&self) -> usize {
        self.output.len()
    }
    pub fn peek_output(&self) -> Option<&[u8]> {
        self.output
            .front()
            .map(|frame| &frame.bytes[frame.offset..])
    }
    pub fn close_reason(&self) -> Option<&StreamCloseReason> {
        self.close_reason.as_ref()
    }

    /// Reject the whole push before extending; construction reserved its full cap.
    pub fn push_input(&mut self, bytes: &[u8]) -> Result<(), StreamInputError> {
        if self.close_reason.is_some() {
            return Err(StreamInputError::Closing);
        }
        if self.input_ended {
            return Err(StreamInputError::InputEnded);
        }
        if bytes.len() > self.input_remaining() {
            return Err(StreamInputError::InputCapacity);
        }
        self.input.extend_from_slice(bytes);
        Ok(())
    }
    pub fn end_input(&mut self) {
        self.input_ended = true;
    }

    /// Acknowledge only the currently exposed front slice. Retain full byte credit
    /// until the frame is entirely popped, even after partial acknowledgement.
    pub fn consume_output(&mut self, amount: usize) -> Result<(), OutputConsumeError> {
        let frame = self
            .output
            .front_mut()
            .ok_or(OutputConsumeError::NoOutput)?;
        if amount > frame.bytes.len() - frame.offset {
            return Err(OutputConsumeError::TooManyBytes);
        }
        frame.offset += amount;
        self.unsent_bytes -= amount;
        if frame.offset == frame.bytes.len() {
            self.retained_bytes -= frame.bytes.len();
            self.output.pop_front();
        }
        Ok(())
    }

    pub fn abort_transport(&mut self) {
        self.input.clear();
        self.output.clear();
        self.unsent_bytes = 0;
        self.retained_bytes = 0;
        self.close_reason = Some(StreamCloseReason::TransportFault);
    }

    /// Explicitly discard owned buffers; acknowledged external bytes cannot roll back.
    pub fn cancel(&mut self) {
        self.input.clear();
        self.output.clear();
        self.unsent_bytes = 0;
        self.retained_bytes = 0;
        self.close_reason = Some(StreamCloseReason::Cancelled);
    }

    fn closing_stop(&self) -> ProcessStop {
        if self.output.is_empty() {
            ProcessStop::Closed
        } else {
            ProcessStop::Draining
        }
    }
    fn close(
        &mut self,
        reason: StreamCloseReason,
        preserve_output: bool,
        report: &mut ProcessReport,
    ) {
        report.bytes_discarded = self.input.len();
        self.input.clear();
        if !preserve_output {
            self.output.clear();
            self.unsent_bytes = 0;
            self.retained_bytes = 0;
        }
        self.close_reason = Some(reason);
        report.stop = self.closing_stop();
    }

    /// Process complete frames only, staging the candidate until output credit is
    /// available. This method performs no socket, file or world operation.
    pub fn process(&mut self, status: StatusInfo<'_>, budget: ProcessBudget) -> ProcessReport {
        let mut report = ProcessReport {
            frames: 0,
            bytes_consumed: 0,
            bytes_discarded: 0,
            stop: ProcessStop::NeedInput,
        };
        if self.close_reason.is_some() {
            report.stop = self.closing_stop();
            return report;
        }
        loop {
            if report.frames >= budget.maximum_frames {
                report.stop = ProcessStop::FrameBudget;
                return report;
            }
            if report.bytes_consumed >= budget.maximum_frame_bytes {
                report.stop = ProcessStop::ByteBudget;
                return report;
            }
            let consumed = match decode_uncompressed(&self.input, self.frame) {
                Err(error) => {
                    self.close(
                        StreamCloseReason::Session(SessionError::Wire(error)),
                        false,
                        &mut report,
                    );
                    return report;
                }
                Ok(None) => {
                    if self.input_ended {
                        if self.input.is_empty() {
                            self.close(StreamCloseReason::InputEof, true, &mut report);
                        } else {
                            self.close(StreamCloseReason::TruncatedInput, false, &mut report);
                        }
                    } else if self.input.len() == self.limits.maximum_input_bytes {
                        self.close(StreamCloseReason::InputFrameCapacity, false, &mut report);
                    }
                    return report;
                }
                Ok(Some(packet)) => packet.consumed,
            };
            if consumed > budget.maximum_frame_bytes - report.bytes_consumed {
                report.stop = ProcessStop::ByteBudget;
                return report;
            }
            if matches!(self.phase(), Phase::AwaitRequest | Phase::AwaitPing)
                && self.output.len() >= self.limits.maximum_output_frames
            {
                report.stop = ProcessStop::OutputBackpressure;
                return report;
            }
            let mut staged = self.candidate.clone();
            let event = match staged.receive(&self.input[..consumed], status) {
                Ok(Some(step)) => step.event,
                Ok(None) => {
                    self.close(
                        StreamCloseReason::Session(SessionError::Wire(WireError::Incomplete)),
                        false,
                        &mut report,
                    );
                    return report;
                }
                Err(error) => {
                    self.close(StreamCloseReason::Session(error), false, &mut report);
                    return report;
                }
            };
            let (output, pong) = match event {
                SessionEvent::Handshake { .. } => (None, false),
                SessionEvent::StatusResponse(bytes) => (Some(bytes), false),
                SessionEvent::Pong(bytes) => (Some(bytes), true),
            };
            if let Some(bytes) = output {
                if bytes.len() > self.limits.maximum_output_bytes {
                    self.close(StreamCloseReason::OutputFrameCapacity, false, &mut report);
                    return report;
                }
                if bytes.len() > self.limits.maximum_output_bytes - self.retained_bytes {
                    report.stop = ProcessStop::OutputBackpressure;
                    return report;
                }
                // Reserved queue slots and exact retained-byte credit precede commit.
                self.unsent_bytes += bytes.len();
                self.retained_bytes += bytes.len();
                self.output.push_back(OutputFrame { bytes, offset: 0 });
            }
            self.candidate = staged;
            drop(self.input.drain(..consumed));
            report.frames += 1;
            report.bytes_consumed += consumed;
            if pong {
                self.close(StreamCloseReason::PongComplete, true, &mut report);
                return report;
            }
        }
    }
}
