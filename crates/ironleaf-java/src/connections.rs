//! Fixed-slot, socket-free ownership and bounded round-robin transport sweeps.
use crate::{
    StatusInfo,
    candidate::{CandidateLimits, Java26_3StatusCandidate},
    driver::{
        CancelReport, CandidateTransport, DriveBudget, DriveReport, DriverBuildError,
        TransportDriver,
    },
    profile::SchemaError,
    stream::{CandidateStream, ProcessBudget, StreamLimits},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionLimits {
    pub maximum_connections: usize,
    pub maximum_reserved_input_bytes: usize,
    pub maximum_reserved_output_bytes: usize,
    pub maximum_reserved_scratch_bytes: usize,
    pub maximum_reserved_output_frames: usize,
    pub maximum_transient_bytes: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReservationSummary {
    pub input_bytes: usize,
    pub output_bytes: usize,
    pub scratch_bytes: usize,
    pub output_frames: usize,
    pub transient_bytes: usize,
}
#[derive(Debug, PartialEq, Eq)]
pub enum ManagerBuildError {
    Schema(SchemaError),
    InvalidLimits,
    ReservationOverflow,
    ReservationLimit,
    AllocationCapacity,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionHandle {
    pub slot: usize,
    pub generation: u64,
}
#[derive(Debug, PartialEq, Eq)]
pub enum AdmissionFailure {
    Capacity,
    Driver(DriverBuildError),
}
#[derive(Debug)]
pub struct AdmissionError<T> {
    pub transport: T,
    pub reason: AdmissionFailure,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandleError {
    InvalidHandle,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetireError {
    InvalidHandle,
    NotClosed,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SweepBudget {
    pub maximum_visits: usize,
    pub per_connection: DriveBudget,
    pub aggregate: DriveBudget,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionEvent {
    pub handle: ConnectionHandle,
    pub report: DriveReport,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SweepUsage {
    pub read_operations: usize,
    pub write_operations: usize,
    pub read_bytes: usize,
    pub write_bytes: usize,
    pub frames: usize,
    pub frame_bytes: usize,
    pub discarded_input: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SweepReport {
    pub slots_visited: usize,
    pub events_written: usize,
    pub usage: SweepUsage,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SweepError {
    EventCapacity,
    BudgetOverflow,
}

#[derive(Debug)]
struct Connection<T> {
    driver: TransportDriver,
    transport: T,
}
#[derive(Debug)]
struct Slot<T> {
    generation: u64,
    exhausted: bool,
    connection: Option<Connection<T>>,
}
#[derive(Debug)]
pub struct ConnectionManager<T: CandidateTransport> {
    slots: Vec<Slot<T>>,
    count: usize,
    cursor: usize,
    candidate: CandidateLimits,
    stream: StreamLimits,
    scratch: usize,
    reservations: ReservationSummary,
}

impl<T: CandidateTransport> ConnectionManager<T> {
    pub fn new(
        candidate: CandidateLimits,
        stream: StreamLimits,
        scratch: usize,
        limits: ConnectionLimits,
    ) -> Result<Self, ManagerBuildError> {
        // All config/aggregate checks precede any manager or driver allocation.
        Java26_3StatusCandidate::new(candidate).map_err(ManagerBuildError::Schema)?;
        let frame = candidate
            .maximum_frame_body_bytes
            .checked_add(3)
            .ok_or(ManagerBuildError::ReservationOverflow)?;
        let output = frame
            .checked_mul(2)
            .ok_or(ManagerBuildError::ReservationOverflow)?;
        if stream.maximum_input_bytes == 0
            || stream.maximum_input_bytes > frame
            || stream.maximum_output_bytes == 0
            || stream.maximum_output_bytes > output
            || !(1..=2).contains(&stream.maximum_output_frames)
            || scratch == 0
            || scratch > stream.maximum_input_bytes
        {
            return Err(ManagerBuildError::InvalidLimits);
        }
        let product = |amount: usize| {
            amount
                .checked_mul(limits.maximum_connections)
                .ok_or(ManagerBuildError::ReservationOverflow)
        };
        let transient = candidate
            .maximum_status_json_bytes
            .checked_mul(2)
            .and_then(|amount| amount.checked_add(5))
            .and_then(|amount| amount.checked_add(frame))
            .ok_or(ManagerBuildError::ReservationOverflow)?;
        let reservations = ReservationSummary {
            input_bytes: product(stream.maximum_input_bytes)?,
            output_bytes: product(stream.maximum_output_bytes)?,
            scratch_bytes: product(scratch)?,
            output_frames: product(stream.maximum_output_frames)?,
            transient_bytes: transient,
        };
        if reservations.input_bytes > limits.maximum_reserved_input_bytes
            || reservations.output_bytes > limits.maximum_reserved_output_bytes
            || reservations.scratch_bytes > limits.maximum_reserved_scratch_bytes
            || reservations.output_frames > limits.maximum_reserved_output_frames
            || transient > limits.maximum_transient_bytes
        {
            return Err(ManagerBuildError::ReservationLimit);
        }
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(limits.maximum_connections)
            .map_err(|_| ManagerBuildError::AllocationCapacity)?;
        for _ in 0..limits.maximum_connections {
            slots.push(Slot {
                generation: 1,
                exhausted: false,
                connection: None,
            });
        }
        Ok(Self {
            slots,
            count: 0,
            cursor: 0,
            candidate,
            stream,
            scratch,
            reservations,
        })
    }

    pub fn count(&self) -> usize {
        self.count
    }
    pub fn cursor(&self) -> usize {
        self.cursor
    }
    pub fn reservations(&self) -> ReservationSummary {
        self.reservations
    }

    pub fn admit(&mut self, transport: T) -> Result<ConnectionHandle, AdmissionError<T>> {
        let Some(index) = self
            .slots
            .iter()
            .position(|slot| !slot.exhausted && slot.connection.is_none())
        else {
            return Err(AdmissionError {
                transport,
                reason: AdmissionFailure::Capacity,
            });
        };
        let driver = match TransportDriver::new(self.candidate, self.stream, self.scratch) {
            Ok(driver) => driver,
            Err(error) => {
                return Err(AdmissionError {
                    transport,
                    reason: AdmissionFailure::Driver(error),
                });
            }
        };
        let handle = ConnectionHandle {
            slot: index,
            generation: self.slots[index].generation,
        };
        self.slots[index].connection = Some(Connection { driver, transport });
        self.count += 1;
        Ok(handle)
    }

    fn slot(&self, handle: ConnectionHandle) -> Result<&Slot<T>, HandleError> {
        self.slots
            .get(handle.slot)
            .filter(|slot| slot.generation == handle.generation && slot.connection.is_some())
            .ok_or(HandleError::InvalidHandle)
    }
    fn slot_mut(&mut self, handle: ConnectionHandle) -> Result<&mut Slot<T>, HandleError> {
        self.slots
            .get_mut(handle.slot)
            .filter(|slot| slot.generation == handle.generation && slot.connection.is_some())
            .ok_or(HandleError::InvalidHandle)
    }
    pub fn inspect(&self, handle: ConnectionHandle) -> Result<&CandidateStream, HandleError> {
        self.slot(handle)?
            .connection
            .as_ref()
            .map(|connection| connection.driver.stream())
            .ok_or(HandleError::InvalidHandle)
    }
    pub fn cancel(&mut self, handle: ConnectionHandle) -> Result<CancelReport, HandleError> {
        self.slot_mut(handle)?
            .connection
            .as_mut()
            .map(|connection| connection.driver.cancel())
            .ok_or(HandleError::InvalidHandle)
    }
    pub fn retire(&mut self, handle: ConnectionHandle) -> Result<T, RetireError> {
        let slot = self
            .slot_mut(handle)
            .map_err(|_| RetireError::InvalidHandle)?;
        let connection = slot.connection.as_ref().ok_or(RetireError::InvalidHandle)?;
        if connection.driver.stream().close_reason().is_none()
            || connection.driver.stream().queued_output_frames() != 0
        {
            return Err(RetireError::NotClosed);
        }
        let connection = slot.connection.take().ok_or(RetireError::InvalidHandle)?;
        if let Some(generation) = slot.generation.checked_add(1) {
            slot.generation = generation;
        } else {
            slot.exhausted = true;
        }
        self.count -= 1;
        Ok(connection.transport)
    }

    pub fn sweep(
        &mut self,
        status: StatusInfo<'_>,
        budget: SweepBudget,
        events: &mut [Option<ConnectionEvent>],
    ) -> Result<SweepReport, SweepError> {
        let visits = budget.maximum_visits.min(self.slots.len());
        if events.len() < visits.min(self.count) {
            return Err(SweepError::EventCapacity);
        }
        // A visited driver's prior receive bytes plus all aggregate accepted read
        // bytes bound discard counters even if a later fault aborts those bytes.
        visits
            .checked_mul(self.stream.maximum_input_bytes)
            .and_then(|bytes| bytes.checked_add(budget.aggregate.maximum_read_bytes))
            .ok_or(SweepError::BudgetOverflow)?;
        let start = self.cursor;
        let mut report = SweepReport {
            slots_visited: 0,
            events_written: 0,
            usage: SweepUsage::default(),
        };
        for _ in 0..visits {
            let index = self.cursor;
            self.cursor = if index == self.slots.len() - 1 {
                0
            } else {
                index + 1
            };
            report.slots_visited += 1;
            let slot = &mut self.slots[index];
            let Some(connection) = slot.connection.as_mut() else {
                continue;
            };
            let usage = &report.usage;
            let local = budget.per_connection;
            let aggregate = budget.aggregate;
            let drive = DriveBudget {
                maximum_read_operations: local
                    .maximum_read_operations
                    .min(aggregate.maximum_read_operations - usage.read_operations),
                maximum_write_operations: local
                    .maximum_write_operations
                    .min(aggregate.maximum_write_operations - usage.write_operations),
                maximum_read_bytes: local
                    .maximum_read_bytes
                    .min(aggregate.maximum_read_bytes - usage.read_bytes),
                maximum_write_bytes: local
                    .maximum_write_bytes
                    .min(aggregate.maximum_write_bytes - usage.write_bytes),
                processing: ProcessBudget {
                    maximum_frames: local
                        .processing
                        .maximum_frames
                        .min(aggregate.processing.maximum_frames - usage.frames),
                    maximum_frame_bytes: local
                        .processing
                        .maximum_frame_bytes
                        .min(aggregate.processing.maximum_frame_bytes - usage.frame_bytes),
                },
            };
            let result = connection
                .driver
                .drive(&mut connection.transport, status, drive);
            let usage = &mut report.usage;
            usage.read_operations += result.read_operations;
            usage.write_operations += result.write_operations;
            usage.read_bytes += result.read_bytes;
            usage.write_bytes += result.write_bytes;
            usage.frames += result.frames;
            usage.frame_bytes += result.frame_bytes;
            usage.discarded_input += result.discarded_input;
            events[report.events_written] = Some(ConnectionEvent {
                handle: ConnectionHandle {
                    slot: index,
                    generation: slot.generation,
                },
                report: result,
            });
            report.events_written += 1;
        }
        // A complete cycle would otherwise restore the same first owner forever
        // under scarce shared credit. Rotate its next starting opportunity.
        if visits != 0 && visits == self.slots.len() {
            self.cursor = if start == self.slots.len() - 1 {
                0
            } else {
                start + 1
            };
        }
        Ok(report)
    }
}
