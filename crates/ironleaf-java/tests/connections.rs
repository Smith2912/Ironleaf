//! Authored bounded manager scripts; source only, no callback/test execution.
use ironleaf_java::{
    Phase, StatusInfo,
    candidate::CandidateLimits,
    connections::{
        AdmissionFailure, ConnectionHandle, ConnectionLimits, ConnectionManager, HandleError,
        ManagerBuildError, RetireError, SweepBudget, SweepError,
    },
    driver::{CandidateTransport, DriveBudget, DriveStop, ReadResult, TransportFault, WriteResult},
    stream::{ProcessBudget, StreamCloseReason, StreamLimits},
};
use std::collections::VecDeque;

const CANDIDATE: CandidateLimits = CandidateLimits {
    maximum_frame_body_bytes: 512,
    maximum_status_json_bytes: 400,
};
const STREAM: StreamLimits = StreamLimits {
    maximum_input_bytes: 515,
    maximum_output_bytes: 1030,
    maximum_output_frames: 2,
};
const HANDSHAKE: &[u8] = &[8, 0, 0x89, 6, 1, b'a', 0xff, 0xff, 1];
const ALL: DriveBudget = DriveBudget {
    maximum_read_operations: 32,
    maximum_write_operations: 32,
    maximum_read_bytes: 1024,
    maximum_write_bytes: 1024,
    processing: ProcessBudget {
        maximum_frames: 32,
        maximum_frame_bytes: 1024,
    },
};
fn limits(count: usize) -> ConnectionLimits {
    ConnectionLimits {
        maximum_connections: count,
        maximum_reserved_input_bytes: 515 * count,
        maximum_reserved_output_bytes: 1030 * count,
        maximum_reserved_scratch_bytes: 32 * count,
        maximum_reserved_output_frames: 2 * count,
        maximum_transient_bytes: 1320,
    }
}
fn budget(visits: usize) -> SweepBudget {
    SweepBudget {
        maximum_visits: visits,
        per_connection: ALL,
        aggregate: ALL,
    }
}
fn info() -> StatusInfo<'static> {
    StatusInfo {
        description: "original manager",
        version_name: "candidate",
        online: 0,
        maximum: 1,
    }
}
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn manager(count: usize) -> Result<ConnectionManager<Script>, String> {
    ConnectionManager::new(CANDIDATE, STREAM, 32, limits(count)).map_err(show)
}
fn exchange() -> Vec<u8> {
    let mut bytes = HANDSHAKE.to_vec();
    bytes.extend_from_slice(&[1, 0, 9, 1, 0x80, 0, 0, 0, 0, 0, 0, 0]);
    bytes
}
#[derive(Debug, Clone, PartialEq, Eq)]
enum Action {
    Data(Vec<u8>),
    Pending,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct Script {
    id: usize,
    reads: VecDeque<Action>,
    read_calls: usize,
    write_calls: usize,
    acknowledged: Vec<u8>,
}
impl Script {
    fn pending(id: usize) -> Self {
        Self {
            id,
            reads: VecDeque::new(),
            read_calls: 0,
            write_calls: 0,
            acknowledged: Vec::new(),
        }
    }
    fn input(id: usize, input: Vec<u8>) -> Self {
        let mut result = Self::pending(id);
        result.reads.push_back(Action::Data(input));
        result
    }
}
impl CandidateTransport for Script {
    fn read(&mut self, destination: &mut [u8]) -> Result<ReadResult, TransportFault> {
        self.read_calls += 1;
        match self.reads.pop_front().unwrap_or(Action::Pending) {
            Action::Pending => Ok(ReadResult::Pending),
            Action::Data(bytes) => {
                let count = bytes.len().min(destination.len());
                destination[..count].copy_from_slice(&bytes[..count]);
                if count < bytes.len() {
                    self.reads.push_front(Action::Data(bytes[count..].to_vec()));
                }
                Ok(ReadResult::Bytes(count))
            }
        }
    }
    fn write(&mut self, source: &[u8]) -> Result<WriteResult, TransportFault> {
        self.write_calls += 1;
        self.acknowledged.extend_from_slice(source);
        Ok(WriteResult::Bytes(source.len()))
    }
}

#[test]
fn aggregate_reservations_and_transient_allowance_are_checked_before_allocation()
-> Result<(), String> {
    let manager = manager(2)?;
    let reserved = manager.reservations();
    assert_eq!(
        (
            reserved.input_bytes,
            reserved.output_bytes,
            reserved.scratch_bytes,
            reserved.output_frames,
            reserved.transient_bytes
        ),
        (1030, 2060, 64, 4, 1320)
    );
    let exact = limits(2);
    for reduced in [
        ConnectionLimits {
            maximum_reserved_input_bytes: 1029,
            ..exact
        },
        ConnectionLimits {
            maximum_reserved_output_bytes: 2059,
            ..exact
        },
        ConnectionLimits {
            maximum_reserved_scratch_bytes: 63,
            ..exact
        },
        ConnectionLimits {
            maximum_reserved_output_frames: 3,
            ..exact
        },
        ConnectionLimits {
            maximum_transient_bytes: 1319,
            ..exact
        },
    ] {
        assert!(matches!(
            ConnectionManager::<Script>::new(CANDIDATE, STREAM, 32, reduced),
            Err(ManagerBuildError::ReservationLimit)
        ));
    }
    let overflow = ConnectionLimits {
        maximum_connections: usize::MAX,
        maximum_reserved_input_bytes: usize::MAX,
        maximum_reserved_output_bytes: usize::MAX,
        maximum_reserved_scratch_bytes: usize::MAX,
        maximum_reserved_output_frames: usize::MAX,
        maximum_transient_bytes: usize::MAX,
    };
    assert!(matches!(
        ConnectionManager::<Script>::new(CANDIDATE, STREAM, 32, overflow),
        Err(ManagerBuildError::ReservationOverflow)
    ));
    assert!(matches!(
        ConnectionManager::<Script>::new(CANDIDATE, STREAM, 0, exact),
        Err(ManagerBuildError::InvalidLimits)
    ));
    assert!(matches!(
        ConnectionManager::<Script>::new(
            CandidateLimits {
                maximum_status_json_bytes: 0,
                ..CANDIDATE
            },
            STREAM,
            32,
            exact
        ),
        Err(ManagerBuildError::Schema(_))
    ));
    assert!(matches!(
        ConnectionManager::<Script>::new(
            CANDIDATE,
            STREAM,
            32,
            ConnectionLimits {
                maximum_transient_bytes: 1319,
                ..limits(0)
            }
        ),
        Err(ManagerBuildError::ReservationLimit)
    ));
    Ok(())
}

#[test]
fn failed_admission_returns_unchanged_transport_and_zero_slots_are_bounded() -> Result<(), String> {
    for count in [0, 1] {
        let mut manager = manager(count)?;
        if count != 0 {
            manager.admit(Script::pending(1)).map_err(show)?;
        }
        let offered = Script::input(9, exchange());
        let failure = match manager.admit(offered.clone()) {
            Err(failure) => failure,
            Ok(_) => return Err("capacity admitted unexpected owner".into()),
        };
        assert_eq!(failure.reason, AdmissionFailure::Capacity);
        assert_eq!(failure.transport, offered);
        assert_eq!(manager.count(), count);
        let mut events = [None];
        let report = manager
            .sweep(info(), budget(0), &mut events)
            .map_err(show)?;
        assert_eq!(report.slots_visited, 0);
        assert_eq!(report.events_written, 0);
        assert_eq!(manager.cursor(), 0);
    }
    Ok(())
}

#[test]
fn stale_handles_reject_after_retirement_and_reuse_advances_generation() -> Result<(), String> {
    let mut manager = manager(1)?;
    let first = manager.admit(Script::pending(11)).map_err(show)?;
    assert_eq!(
        first,
        ConnectionHandle {
            slot: 0,
            generation: 1
        }
    );
    assert_eq!(manager.retire(first), Err(RetireError::NotClosed));
    manager.cancel(first).map_err(show)?;
    let returned = manager.retire(first).map_err(show)?;
    assert_eq!(returned, Script::pending(11));
    assert_eq!(manager.retire(first), Err(RetireError::InvalidHandle));
    assert!(matches!(
        manager.inspect(first),
        Err(HandleError::InvalidHandle)
    ));
    assert_eq!(manager.cancel(first), Err(HandleError::InvalidHandle));
    let second = manager.admit(Script::pending(12)).map_err(show)?;
    assert_eq!(second.slot, first.slot);
    assert_eq!(second.generation, first.generation + 1);
    assert!(matches!(
        manager.inspect(first),
        Err(HandleError::InvalidHandle)
    ));
    assert!(matches!(
        manager.inspect(ConnectionHandle {
            slot: usize::MAX,
            generation: 1
        }),
        Err(HandleError::InvalidHandle)
    ));
    assert!(matches!(
        manager.inspect(ConnectionHandle {
            slot: second.slot,
            generation: 0
        }),
        Err(HandleError::InvalidHandle)
    ));
    assert_eq!(
        manager.inspect(second).map_err(show)?.phase(),
        Phase::Handshake
    );
    Ok(())
}

#[test]
fn sparse_slots_count_as_visits_and_zero_visits_leave_cursor_unchanged() -> Result<(), String> {
    let mut manager = manager(3)?;
    let a = manager.admit(Script::pending(0)).map_err(show)?;
    let vacant = manager.admit(Script::pending(1)).map_err(show)?;
    let c = manager.admit(Script::pending(2)).map_err(show)?;
    manager.cancel(vacant).map_err(show)?;
    manager.retire(vacant).map_err(show)?;
    let mut events = [None];
    let report = manager
        .sweep(info(), budget(1), &mut events)
        .map_err(show)?;
    assert_eq!(report.slots_visited, 1);
    assert_eq!(events[0].ok_or("missing a")?.handle, a);
    assert_eq!(manager.cursor(), 1);
    let sentinel = events;
    let report = manager
        .sweep(info(), budget(0), &mut events)
        .map_err(show)?;
    assert_eq!(report.events_written, 0);
    assert_eq!(events, sentinel);
    assert_eq!(manager.cursor(), 1);
    let report = manager
        .sweep(info(), budget(1), &mut events)
        .map_err(show)?;
    assert_eq!(report.slots_visited, 1);
    assert_eq!(report.events_written, 0);
    assert_eq!(events, sentinel);
    assert_eq!(manager.cursor(), 2);
    manager
        .sweep(info(), budget(1), &mut events)
        .map_err(show)?;
    assert_eq!(events[0].ok_or("missing c")?.handle, c);
    assert_eq!(manager.cursor(), 0);
    Ok(())
}

#[test]
fn full_cycle_rotation_shares_scarce_read_credit_without_pending_spin() -> Result<(), String> {
    let mut manager = manager(2)?;
    let a = manager.admit(Script::pending(0)).map_err(show)?;
    let b = manager.admit(Script::pending(1)).map_err(show)?;
    let scarce = SweepBudget {
        aggregate: DriveBudget {
            maximum_read_operations: 1,
            ..ALL
        },
        ..budget(usize::MAX)
    };
    let mut events = [None; 2];
    for expected in [a, b, a] {
        let report = manager.sweep(info(), scarce, &mut events).map_err(show)?;
        assert_eq!(report.slots_visited, 2);
        assert_eq!(report.events_written, 2);
        assert_eq!(report.usage.read_operations, 1);
        assert_eq!(events[0].ok_or("missing first")?.handle, expected);
        assert!(events[0].ok_or("missing first")?.report.read_pending);
        assert_eq!(events[0].ok_or("missing first")?.report.read_operations, 1);
        assert_eq!(events[1].ok_or("missing second")?.report.read_operations, 0);
        assert_eq!(
            events[1].ok_or("missing second")?.report.stop,
            DriveStop::WorkBudget
        );
    }
    manager.cancel(a).map_err(show)?;
    manager.cancel(b).map_err(show)?;
    assert_eq!(manager.retire(a).map_err(show)?.read_calls, 2);
    assert_eq!(manager.retire(b).map_err(show)?.read_calls, 1);
    Ok(())
}

#[test]
fn global_and_local_byte_and_frame_credits_are_consumed_once_per_sweep() -> Result<(), String> {
    let mut manager = manager(2)?;
    let a = manager.admit(Script::input(0, exchange())).map_err(show)?;
    let b = manager.admit(Script::input(1, exchange())).map_err(show)?;
    let mut events = [None; 2];
    let split = SweepBudget {
        maximum_visits: 2,
        per_connection: DriveBudget {
            maximum_read_bytes: 4,
            ..ALL
        },
        aggregate: DriveBudget {
            maximum_read_bytes: 6,
            ..ALL
        },
    };
    let report = manager.sweep(info(), split, &mut events).map_err(show)?;
    assert_eq!(report.usage.read_bytes, 6);
    assert_eq!(events[0].ok_or("missing first")?.report.read_bytes, 4);
    assert_eq!(events[1].ok_or("missing second")?.report.read_bytes, 2);
    assert_eq!(manager.inspect(a).map_err(show)?.input_len(), 4);
    assert_eq!(manager.inspect(b).map_err(show)?.input_len(), 2);
    let frame_budget = SweepBudget {
        per_connection: DriveBudget {
            maximum_write_operations: 0,
            ..ALL
        },
        aggregate: DriveBudget {
            maximum_write_operations: 0,
            processing: ProcessBudget {
                maximum_frames: 1,
                maximum_frame_bytes: HANDSHAKE.len(),
            },
            ..ALL
        },
        ..budget(2)
    };
    let report = manager
        .sweep(info(), frame_budget, &mut events)
        .map_err(show)?;
    assert_eq!(report.usage.frames, 1);
    assert_eq!(report.usage.frame_bytes, HANDSHAKE.len());
    assert_eq!(events[0].ok_or("missing first")?.handle, b);
    assert_eq!(events[0].ok_or("missing first")?.report.frames, 1);
    assert_eq!(events[1].ok_or("missing second")?.report.read_operations, 0);
    assert_eq!(manager.inspect(a).map_err(show)?.phase(), Phase::Handshake);
    assert_eq!(
        manager.inspect(b).map_err(show)?.phase(),
        Phase::AwaitRequest
    );
    Ok(())
}

#[test]
fn drained_output_requires_explicit_retirement_and_transport_returns_once() -> Result<(), String> {
    let mut manager = manager(1)?;
    let handle = manager.admit(Script::input(4, exchange())).map_err(show)?;
    let mut events = [None];
    let no_write = DriveBudget {
        maximum_write_operations: 0,
        ..ALL
    };
    manager
        .sweep(
            info(),
            SweepBudget {
                per_connection: no_write,
                aggregate: no_write,
                ..budget(1)
            },
            &mut events,
        )
        .map_err(show)?;
    assert_eq!(
        events[0].ok_or("missing event")?.report.stop,
        DriveStop::Draining
    );
    assert_eq!(manager.count(), 1);
    assert_eq!(
        manager.inspect(handle).map_err(show)?.close_reason(),
        Some(&StreamCloseReason::PongComplete)
    );
    assert_eq!(manager.retire(handle), Err(RetireError::NotClosed));
    manager
        .sweep(info(), budget(1), &mut events)
        .map_err(show)?;
    assert_eq!(
        events[0].ok_or("missing event")?.report.stop,
        DriveStop::Closed
    );
    assert_eq!(manager.count(), 1);
    let transport = manager.retire(handle).map_err(show)?;
    assert_eq!(transport.id, 4);
    assert_eq!(transport.read_calls, 1);
    assert_eq!(transport.write_calls, 2);
    assert!(transport.acknowledged.ends_with(&exchange()[11..]));
    assert_eq!(manager.count(), 0);
    assert_eq!(manager.retire(handle), Err(RetireError::InvalidHandle));
    Ok(())
}

#[test]
fn explicit_cancel_discards_pending_buffers_but_retains_transport_until_retired()
-> Result<(), String> {
    let mut manager = manager(1)?;
    let handle = manager.admit(Script::input(7, exchange())).map_err(show)?;
    let mut events = [None];
    let limited = DriveBudget {
        maximum_write_operations: 0,
        processing: ProcessBudget {
            maximum_frames: 2,
            maximum_frame_bytes: 1024,
        },
        ..ALL
    };
    manager
        .sweep(
            info(),
            SweepBudget {
                per_connection: limited,
                aggregate: limited,
                ..budget(1)
            },
            &mut events,
        )
        .map_err(show)?;
    let output = manager.inspect(handle).map_err(show)?.output_bytes();
    assert!(output > 0);
    let cancelled = manager.cancel(handle).map_err(show)?;
    assert_eq!(cancelled.discarded_input, 10);
    assert_eq!(cancelled.discarded_output_bytes, output);
    assert_eq!(cancelled.discarded_output_frames, 1);
    assert_eq!(manager.count(), 1);
    assert_eq!(
        manager.inspect(handle).map_err(show)?.close_reason(),
        Some(&StreamCloseReason::Cancelled)
    );
    assert_eq!(
        manager
            .inspect(handle)
            .map_err(show)?
            .retained_output_bytes(),
        0
    );
    let repeated = manager.cancel(handle).map_err(show)?;
    assert_eq!(repeated.discarded_input, 0);
    assert_eq!(repeated.discarded_output_bytes, 0);
    let returned = manager.retire(handle).map_err(show)?;
    assert_eq!(returned.id, 7);
    assert_eq!(returned.write_calls, 0);
    assert!(returned.acknowledged.is_empty());
    Ok(())
}

#[test]
fn event_capacity_and_counter_overflow_reject_before_cursor_or_callbacks_change()
-> Result<(), String> {
    let mut manager = manager(2)?;
    let a = manager.admit(Script::pending(0)).map_err(show)?;
    let b = manager.admit(Script::pending(1)).map_err(show)?;
    let mut events = [None; 3];
    manager
        .sweep(info(), budget(2), &mut events)
        .map_err(show)?;
    let sentinel = events;
    let cursor = manager.cursor();
    assert_eq!(
        manager.sweep(info(), budget(2), &mut events[..1]),
        Err(SweepError::EventCapacity)
    );
    assert_eq!(events, sentinel);
    assert_eq!(manager.cursor(), cursor);
    let overflow = SweepBudget {
        aggregate: DriveBudget {
            maximum_read_bytes: usize::MAX,
            ..ALL
        },
        ..budget(2)
    };
    assert_eq!(
        manager.sweep(info(), overflow, &mut events),
        Err(SweepError::BudgetOverflow)
    );
    assert_eq!(events, sentinel);
    assert_eq!(manager.cursor(), cursor);
    manager.cancel(a).map_err(show)?;
    manager.cancel(b).map_err(show)?;
    assert_eq!(manager.retire(a).map_err(show)?.read_calls, 1);
    assert_eq!(manager.retire(b).map_err(show)?.read_calls, 1);
    Ok(())
}

#[test]
fn event_prefix_is_bounded_and_unused_output_cells_remain_untouched() -> Result<(), String> {
    let mut manager = manager(2)?;
    let a = manager.admit(Script::pending(0)).map_err(show)?;
    let b = manager.admit(Script::pending(1)).map_err(show)?;
    let mut events = [None; 3];
    let report = manager
        .sweep(info(), budget(2), &mut events)
        .map_err(show)?;
    assert_eq!(report.events_written, 2);
    assert_eq!(events[2], None);
    let prior = events;
    let report = manager
        .sweep(info(), budget(1), &mut events)
        .map_err(show)?;
    assert_eq!(report.slots_visited, 1);
    assert_eq!(report.events_written, 1);
    assert_eq!(events[0].ok_or("missing first")?.handle, b);
    assert_eq!(events[1..], prior[1..]);
    assert_eq!(manager.inspect(a).map_err(show)?.phase(), Phase::Handshake);
    assert_eq!(manager.inspect(b).map_err(show)?.phase(), Phase::Handshake);
    Ok(())
}
