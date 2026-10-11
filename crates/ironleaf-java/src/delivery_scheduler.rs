//! Original output-only borrowed scheduling; no phase or peer acknowledgement.
use crate::delivery::{DeliveryOwner, DiscardReceipt};
use crate::driver::{CandidateTransport, WriteResult};

pub const MAXIMUM_DELIVERY_SLOTS: usize = 64;
pub const MAXIMUM_VISIT_OPERATIONS: usize = 16;
pub const MAXIMUM_VISIT_BYTES: usize = 65_536;
pub const MAXIMUM_SWEEP_OPERATIONS: usize = 1_024;
pub const MAXIMUM_SWEEP_BYTES: usize = 4_194_304;

pub struct DeliverySlot<'a, T> {
    pub owner: &'a mut DeliveryOwner,
    pub transport: &'a mut T,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteBudget {
    pub maximum_operations: usize,
    pub maximum_bytes: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliverySweepBudget {
    pub maximum_visits: usize,
    pub per_connection: WriteBudget,
    pub aggregate: WriteBudget,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliverySweepError {
    SlotLimit,
    EventCapacity,
    InvalidBudget,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryWriteFault {
    Transport,
    InvalidCount,
    WriteZero,
    Invariant,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryWriteStop {
    Empty,
    Closed,
    Pending,
    WorkBudget,
    Drained,
    TransportFault,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliveryWriteEvent {
    pub slot: usize,
    pub operations: usize,
    pub written: usize,
    pub fault: Option<DeliveryWriteFault>,
    pub stop: DeliveryWriteStop,
    pub cleanup: Option<DiscardReceipt>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliverySweepReport {
    pub slots_visited: usize,
    pub events_written: usize,
    pub operations: usize,
    pub written: usize,
}
#[derive(Debug, Default)]
pub struct DeliveryScheduler {
    cursor: usize,
}
impl DeliveryScheduler {
    pub fn new() -> Self {
        Self { cursor: 0 }
    }
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// The caller preserves slot order between sweeps. Reordering/removing slots
    /// changes scheduling identity; no association or authorization is stored.
    /// Transport callbacks must be nonblocking and honor the supplied span.
    pub fn sweep<T: CandidateTransport>(
        &mut self,
        slots: &mut [DeliverySlot<'_, T>],
        budget: DeliverySweepBudget,
        events: &mut [Option<DeliveryWriteEvent>],
    ) -> Result<DeliverySweepReport, DeliverySweepError> {
        if slots.len() > MAXIMUM_DELIVERY_SLOTS {
            return Err(DeliverySweepError::SlotLimit);
        }
        if budget.maximum_visits > MAXIMUM_DELIVERY_SLOTS
            || budget.per_connection.maximum_operations > MAXIMUM_VISIT_OPERATIONS
            || budget.per_connection.maximum_bytes > MAXIMUM_VISIT_BYTES
            || budget.aggregate.maximum_operations > MAXIMUM_SWEEP_OPERATIONS
            || budget.aggregate.maximum_bytes > MAXIMUM_SWEEP_BYTES
        {
            return Err(DeliverySweepError::InvalidBudget);
        }
        let visits = budget.maximum_visits.min(slots.len());
        if events.len() < visits {
            return Err(DeliverySweepError::EventCapacity);
        }
        let mut report = DeliverySweepReport {
            slots_visited: 0,
            events_written: 0,
            operations: 0,
            written: 0,
        };
        if visits == 0
            || budget.per_connection.maximum_operations == 0
            || budget.per_connection.maximum_bytes == 0
            || budget.aggregate.maximum_operations == 0
            || budget.aggregate.maximum_bytes == 0
        {
            return Ok(report);
        }
        let start = self.cursor % slots.len();
        let mut operations = budget.aggregate.maximum_operations;
        let mut bytes = budget.aggregate.maximum_bytes;
        for (visit, event_cell) in events.iter_mut().take(visits).enumerate() {
            let index = (start + visit) % slots.len();
            let event = write_visit(
                index,
                &mut slots[index],
                budget.per_connection,
                &mut operations,
                &mut bytes,
            );
            report.operations += event.operations;
            report.written += event.written;
            *event_cell = Some(event);
            report.slots_visited += 1;
            report.events_written += 1;
            self.cursor = (index + 1) % slots.len();
            // Scarce aggregate credit stops at the next unvisited slot. Walking
            // zero-credit slots would erase rotation and starve later owners.
            if operations == 0 || bytes == 0 {
                if visit + 1 == slots.len() {
                    self.cursor = (start + 1) % slots.len();
                }
                return Ok(report);
            }
        }
        if visits == slots.len() {
            self.cursor = (start + 1) % slots.len();
        }
        Ok(report)
    }
}
fn fault<T>(
    slot: &mut DeliverySlot<'_, T>,
    event: &mut DeliveryWriteEvent,
    why: DeliveryWriteFault,
) {
    event.cleanup = Some(slot.owner.abort());
    event.fault = Some(why);
    event.stop = DeliveryWriteStop::TransportFault;
}
fn write_visit<T: CandidateTransport>(
    index: usize,
    slot: &mut DeliverySlot<'_, T>,
    per: WriteBudget,
    operations: &mut usize,
    bytes: &mut usize,
) -> DeliveryWriteEvent {
    let mut event = DeliveryWriteEvent {
        slot: index,
        operations: 0,
        written: 0,
        fault: None,
        stop: DeliveryWriteStop::WorkBudget,
        cleanup: None,
    };
    if slot.owner.is_closed() {
        event.stop = DeliveryWriteStop::Closed;
        return event;
    }
    if slot.owner.is_empty() {
        event.stop = DeliveryWriteStop::Empty;
        return event;
    }
    let mut local_operations = per.maximum_operations;
    let mut local_bytes = per.maximum_bytes;
    while local_operations != 0 && local_bytes != 0 && *operations != 0 && *bytes != 0 {
        let Some(front) = slot.owner.front() else {
            fault(slot, &mut event, DeliveryWriteFault::Invariant);
            return event;
        };
        let offered = front.remaining.len().min(local_bytes).min(*bytes);
        if offered == 0 {
            fault(slot, &mut event, DeliveryWriteFault::Invariant);
            return event;
        }
        let token = front.token;
        // Every callback, including Pending/fault, spends an operation first.
        local_operations -= 1;
        *operations -= 1;
        event.operations += 1;
        match slot.transport.write(&front.remaining[..offered]) {
            Ok(WriteResult::Pending) => {
                event.stop = DeliveryWriteStop::Pending;
                return event;
            }
            Err(_) => {
                fault(slot, &mut event, DeliveryWriteFault::Transport);
                return event;
            }
            Ok(WriteResult::Bytes(0)) => {
                fault(slot, &mut event, DeliveryWriteFault::WriteZero);
                return event;
            }
            Ok(WriteResult::Bytes(n)) if n > offered => {
                fault(slot, &mut event, DeliveryWriteFault::InvalidCount);
                return event;
            }
            Ok(WriteResult::Bytes(n)) => {
                local_bytes -= n;
                *bytes -= n;
                event.written += n;
                if slot.owner.acknowledge(token, n).is_err() {
                    fault(slot, &mut event, DeliveryWriteFault::Invariant);
                    return event;
                }
                if slot.owner.is_empty() {
                    event.stop = DeliveryWriteStop::Drained;
                    return event;
                }
            }
        }
    }
    event
}
const _: () = assert!(core::mem::size_of::<DeliveryWriteEvent>() <= 128);
const _: () = assert!(core::mem::size_of::<DeliverySweepReport>() <= 64);
