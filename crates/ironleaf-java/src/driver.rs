//! Bounded socket-free, caller-transport driver. Callbacks must be nonblocking.
use crate::{
    StatusInfo,
    candidate::CandidateLimits,
    stream::{CandidateStream, ProcessBudget, ProcessStop, StreamBuildError, StreamLimits},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransportFault;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CancelReport {
    pub discarded_input: usize,
    pub discarded_output_bytes: usize,
    pub discarded_output_frames: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadResult {
    Bytes(usize),
    Pending,
    Eof,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteResult {
    Bytes(usize),
    Pending,
}

pub trait CandidateTransport {
    fn read(&mut self, destination: &mut [u8]) -> Result<ReadResult, TransportFault>;
    fn write(&mut self, source: &[u8]) -> Result<WriteResult, TransportFault>;
}

/// Session policy hooks for a bounded owner. Implementing this trait alone does
/// not establish identity or admission; an admitted transport retains its own
/// sealed evidence and cumulative ledger. Hooks must be nonblocking.
pub trait BoundedTransport: CandidateTransport {
    /// Reserved final-segment hooks; bytes alone establish no packet semantics.
    /// Default refuses. Real owner must retain same ciphers/ledger and report
    /// the actual final count even when that count intentionally closes custody.
    fn stage_shutdown(&mut self, _frame: &[u8]) -> Result<(), TransportFault> {
        Err(TransportFault)
    }
    fn write_shutdown(&mut self, _source: &[u8]) -> Result<WriteResult, TransportFault> {
        Err(TransportFault)
    }
    /// Enter Play once configuration and every bootstrap control have completed.
    fn begin_play(&mut self) -> Result<(), TransportFault>;
    /// Charge one complete framed envelope before decoding or model mutation.
    /// Rejected gameplay and repeated controls in Play also consume an action.
    fn before_action(&mut self) -> Result<(), TransportFault>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum DriverBuildError {
    InvalidLimits,
    Stream(StreamBuildError),
    AllocationCapacity,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriveBudget {
    pub maximum_read_operations: usize,
    pub maximum_write_operations: usize,
    pub maximum_read_bytes: usize,
    pub maximum_write_bytes: usize,
    pub processing: ProcessBudget,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverFault {
    ReadFault,
    WriteFault,
    InvalidReadCount,
    InvalidWriteCount,
    WriteZero,
    Invariant,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveStop {
    Pending,
    WorkBudget,
    Backpressure,
    Draining,
    Closed,
    TransportFault,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriveReport {
    pub read_operations: usize,
    pub write_operations: usize,
    pub read_bytes: usize,
    pub write_bytes: usize,
    pub frames: usize,
    pub frame_bytes: usize,
    pub discarded_input: usize,
    pub read_pending: bool,
    pub write_pending: bool,
    pub fault: Option<DriverFault>,
    pub stop: DriveStop,
}

#[derive(Debug)]
pub struct TransportDriver {
    stream: CandidateStream,
    scratch: Vec<u8>,
}

impl TransportDriver {
    pub fn new(
        candidate: CandidateLimits,
        limits: StreamLimits,
        maximum_scratch_bytes: usize,
    ) -> Result<Self, DriverBuildError> {
        if maximum_scratch_bytes == 0 || maximum_scratch_bytes > limits.maximum_input_bytes {
            return Err(DriverBuildError::InvalidLimits);
        }
        let stream = CandidateStream::new(candidate, limits).map_err(DriverBuildError::Stream)?;
        let mut scratch = Vec::new();
        scratch
            .try_reserve_exact(maximum_scratch_bytes)
            .map_err(|_| DriverBuildError::AllocationCapacity)?;
        scratch.resize(maximum_scratch_bytes, 0);
        Ok(Self { stream, scratch })
    }

    pub fn stream(&self) -> &CandidateStream {
        &self.stream
    }

    /// Explicit cancellation retains transport ownership with the caller.
    pub fn cancel(&mut self) -> CancelReport {
        let report = CancelReport {
            discarded_input: self.stream.input_len(),
            discarded_output_bytes: self.stream.output_bytes(),
            discarded_output_frames: self.stream.queued_output_frames(),
        };
        self.stream.cancel();
        report
    }

    fn fault(&mut self, fault: DriverFault, report: &mut DriveReport) {
        // Only a terminal stream close can have already discarded input in this
        // call; then its current receive buffer is empty. No double-counting.
        report.discarded_input += self.stream.input_len();
        self.stream.abort_transport();
        report.fault = Some(fault);
        report.stop = DriveStop::TransportFault;
    }

    /// Process first, then prefer front output writes over reads. All budgets are
    /// shared for the entire call; a Pending direction is not retried this call.
    pub fn drive(
        &mut self,
        transport: &mut impl CandidateTransport,
        status: StatusInfo<'_>,
        budget: DriveBudget,
    ) -> DriveReport {
        let mut report = DriveReport {
            read_operations: 0,
            write_operations: 0,
            read_bytes: 0,
            write_bytes: 0,
            frames: 0,
            frame_bytes: 0,
            discarded_input: 0,
            read_pending: false,
            write_pending: false,
            fault: None,
            stop: DriveStop::Pending,
        };
        loop {
            let process = self.stream.process(
                status,
                ProcessBudget {
                    maximum_frames: budget.processing.maximum_frames - report.frames,
                    maximum_frame_bytes: budget.processing.maximum_frame_bytes - report.frame_bytes,
                },
            );
            report.frames += process.frames;
            report.frame_bytes += process.bytes_consumed;
            report.discarded_input += process.bytes_discarded;
            if process.stop == ProcessStop::Closed {
                report.stop = DriveStop::Closed;
                return report;
            }
            let output_exists = self.stream.peek_output().is_some();
            let write_credit = report.write_operations < budget.maximum_write_operations
                && report.write_bytes < budget.maximum_write_bytes;
            if output_exists && write_credit && !report.write_pending {
                // Borrow existing front bytes directly; scratch is reserved for reads.
                let Some(front) = self.stream.peek_output() else {
                    self.fault(DriverFault::Invariant, &mut report);
                    return report;
                };
                let offered = front
                    .len()
                    .min(budget.maximum_write_bytes - report.write_bytes);
                report.write_operations += 1;
                let result = transport.write(&front[..offered]);
                match result {
                    Err(_) => {
                        self.fault(DriverFault::WriteFault, &mut report);
                        return report;
                    }
                    Ok(WriteResult::Bytes(0)) => {
                        self.fault(DriverFault::WriteZero, &mut report);
                        return report;
                    }
                    Ok(WriteResult::Bytes(amount)) if amount > offered => {
                        self.fault(DriverFault::InvalidWriteCount, &mut report);
                        return report;
                    }
                    Ok(WriteResult::Bytes(amount)) => {
                        if self.stream.consume_output(amount).is_err() {
                            self.fault(DriverFault::Invariant, &mut report);
                            return report;
                        }
                        report.write_bytes += amount;
                    }
                    Ok(WriteResult::Pending) => report.write_pending = true,
                }
                continue;
            }
            let read_credit = report.read_operations < budget.maximum_read_operations
                && report.read_bytes < budget.maximum_read_bytes;
            if process.stop == ProcessStop::NeedInput
                && self.stream.input_remaining() > 0
                && read_credit
                && !report.read_pending
            {
                let offered = self
                    .scratch
                    .len()
                    .min(self.stream.input_remaining())
                    .min(budget.maximum_read_bytes - report.read_bytes);
                report.read_operations += 1;
                let result = transport.read(&mut self.scratch[..offered]);
                match result {
                    Err(_) => {
                        self.fault(DriverFault::ReadFault, &mut report);
                        return report;
                    }
                    Ok(ReadResult::Bytes(amount)) if amount == 0 || amount > offered => {
                        self.fault(DriverFault::InvalidReadCount, &mut report);
                        return report;
                    }
                    Ok(ReadResult::Bytes(amount)) => {
                        if self.stream.push_input(&self.scratch[..amount]).is_err() {
                            self.fault(DriverFault::Invariant, &mut report);
                            return report;
                        }
                        report.read_bytes += amount;
                    }
                    Ok(ReadResult::Pending) => report.read_pending = true,
                    Ok(ReadResult::Eof) => self.stream.end_input(),
                }
                continue;
            }
            report.stop = if self.stream.close_reason().is_some() && output_exists {
                DriveStop::Draining
            } else if process.stop == ProcessStop::OutputBackpressure {
                DriveStop::Backpressure
            } else if matches!(
                process.stop,
                ProcessStop::FrameBudget | ProcessStop::ByteBudget
            ) || (process.stop == ProcessStop::NeedInput
                && !report.read_pending
                && !read_credit)
                || (output_exists && !report.write_pending && !write_credit)
            {
                DriveStop::WorkBudget
            } else {
                DriveStop::Pending
            };
            return report;
        }
    }
}
