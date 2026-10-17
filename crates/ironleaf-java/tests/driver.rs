//! Authored scripted callback fixture source; never executed here; no sockets.
use ironleaf_java::{
    Phase, StatusInfo,
    candidate::CandidateLimits,
    driver::{
        CandidateTransport, DriveBudget, DriveStop, DriverBuildError, DriverFault, ReadResult,
        TransportDriver, TransportFault, WriteResult,
    },
    status::encode_status_payload,
    stream::{ProcessBudget, StreamCloseReason, StreamLimits},
};
use ironleaf_wire::{
    frame::{FrameLimits, encode_uncompressed},
    primitive::StringLimits,
};
use std::collections::VecDeque;

const CANDIDATE: CandidateLimits = CandidateLimits {
    maximum_frame_body_bytes: 512,
    maximum_status_json_bytes: 400,
};
const LIMITS: StreamLimits = StreamLimits {
    maximum_input_bytes: 515,
    maximum_output_bytes: 1030,
    maximum_output_frames: 2,
};
const HANDSHAKE: &[u8] = &[8, 0, 0x89, 6, 1, b'a', 0xff, 0xff, 1];
const REQUEST: &[u8] = &[1, 0];
const PING: &[u8] = &[9, 1, 0x80, 0, 0, 0, 0, 0, 0, 0];
const ALL: DriveBudget = DriveBudget {
    maximum_read_operations: 100,
    maximum_write_operations: 100,
    maximum_read_bytes: 2048,
    maximum_write_bytes: 2048,
    processing: ProcessBudget {
        maximum_frames: 100,
        maximum_frame_bytes: 2048,
    },
};
fn info() -> StatusInfo<'static> {
    StatusInfo {
        description: "original driver",
        version_name: "candidate",
        online: 0,
        maximum: 1,
    }
}
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn driver(scratch: usize) -> Result<TransportDriver, String> {
    TransportDriver::new(CANDIDATE, LIMITS, scratch).map_err(show)
}
fn response() -> Result<Vec<u8>, String> {
    let payload = encode_status_payload(
        info(),
        777,
        StringLimits {
            maximum_bytes: 400,
            maximum_utf16_units: 32767,
        },
    )
    .map_err(show)?;
    encode_uncompressed(
        0,
        &payload,
        FrameLimits {
            maximum_body_bytes: 512,
            maximum_length_prefix_bytes: 3,
        },
    )
    .map_err(show)
}
fn initial() -> Vec<u8> {
    let mut bytes = HANDSHAKE.to_vec();
    bytes.extend_from_slice(REQUEST);
    bytes
}
fn exchange() -> Vec<u8> {
    let mut bytes = initial();
    bytes.extend_from_slice(PING);
    bytes
}

enum ReadAction {
    Data(Vec<u8>),
    Pending,
    Eof,
    Fault,
    Count(usize),
}
enum WriteAction {
    All,
    Count(usize),
    Pending,
    Fault,
}
#[derive(Default)]
struct Script {
    reads: VecDeque<ReadAction>,
    writes: VecDeque<WriteAction>,
    read_offers: Vec<usize>,
    write_offers: Vec<Vec<u8>>,
    acknowledged: Vec<u8>,
}
impl Script {
    fn with_reads(reads: impl IntoIterator<Item = ReadAction>) -> Self {
        Self {
            reads: reads.into_iter().collect(),
            ..Self::default()
        }
    }
}
impl CandidateTransport for Script {
    fn read(&mut self, destination: &mut [u8]) -> Result<ReadResult, TransportFault> {
        self.read_offers.push(destination.len());
        match self.reads.pop_front().unwrap_or(ReadAction::Pending) {
            ReadAction::Data(bytes) => {
                let count = bytes.len().min(destination.len());
                destination[..count].copy_from_slice(&bytes[..count]);
                if count < bytes.len() {
                    self.reads
                        .push_front(ReadAction::Data(bytes[count..].to_vec()));
                }
                Ok(ReadResult::Bytes(count))
            }
            ReadAction::Pending => Ok(ReadResult::Pending),
            ReadAction::Eof => Ok(ReadResult::Eof),
            ReadAction::Fault => Err(TransportFault),
            ReadAction::Count(count) => Ok(ReadResult::Bytes(count)),
        }
    }
    fn write(&mut self, source: &[u8]) -> Result<WriteResult, TransportFault> {
        self.write_offers.push(source.to_vec());
        match self.writes.pop_front().unwrap_or(WriteAction::All) {
            WriteAction::All => {
                self.acknowledged.extend_from_slice(source);
                Ok(WriteResult::Bytes(source.len()))
            }
            WriteAction::Count(count) => {
                if count <= source.len() {
                    self.acknowledged.extend_from_slice(&source[..count]);
                }
                Ok(WriteResult::Bytes(count))
            }
            WriteAction::Pending => Ok(WriteResult::Pending),
            WriteAction::Fault => Err(TransportFault),
        }
    }
}

#[test]
fn construction_bounds_scratch_and_preserves_stream_validation() {
    for scratch in [0, 516] {
        assert!(matches!(
            TransportDriver::new(CANDIDATE, LIMITS, scratch),
            Err(DriverBuildError::InvalidLimits)
        ));
    }
    assert!(TransportDriver::new(CANDIDATE, LIMITS, 1).is_ok());
    assert!(TransportDriver::new(CANDIDATE, LIMITS, 515).is_ok());
    assert!(matches!(
        TransportDriver::new(
            CANDIDATE,
            StreamLimits {
                maximum_output_frames: 0,
                ..LIMITS
            },
            1
        ),
        Err(DriverBuildError::Stream(_))
    ));
    assert!(matches!(
        TransportDriver::new(
            CandidateLimits {
                maximum_status_json_bytes: 0,
                ..CANDIDATE
            },
            LIMITS,
            1
        ),
        Err(DriverBuildError::Stream(_))
    ));
}

#[test]
fn scratch_fragmentation_and_coalesced_exchange_are_bounded_and_close_without_eof()
-> Result<(), String> {
    for scratch in [1, 515] {
        let mut driver = driver(scratch)?;
        let input = exchange();
        let mut script = Script::with_reads([ReadAction::Data(input.clone())]);
        let report = driver.drive(&mut script, info(), ALL);
        assert_eq!(report.stop, DriveStop::Closed);
        assert_eq!(report.fault, None);
        assert_eq!(report.frames, 3);
        assert_eq!(report.frame_bytes, input.len());
        assert_eq!(report.read_bytes, input.len());
        assert_eq!(
            report.read_operations,
            if scratch == 1 { input.len() } else { 1 }
        );
        assert_eq!(report.write_operations, 2);
        assert!(
            script
                .read_offers
                .iter()
                .all(|offered| *offered <= scratch && *offered > 0)
        );
        let mut expected = response()?;
        expected.extend_from_slice(PING);
        assert_eq!(script.acknowledged, expected);
        assert_eq!(report.write_bytes, expected.len());
        assert_eq!(
            driver.stream().close_reason(),
            Some(&StreamCloseReason::PongComplete)
        );
        assert_eq!(driver.stream().retained_output_bytes(), 0);
    }
    Ok(())
}

#[test]
fn partial_writes_offer_only_unacknowledged_front_bytes_without_duplication() -> Result<(), String>
{
    let mut driver = driver(515)?;
    let mut script = Script::with_reads([ReadAction::Data(exchange())]);
    script
        .writes
        .extend([WriteAction::Count(1), WriteAction::All, WriteAction::All]);
    let report = driver.drive(&mut script, info(), ALL);
    let response = response()?;
    assert_eq!(report.stop, DriveStop::Closed);
    assert_eq!(report.write_operations, 3);
    assert_eq!(
        script.write_offers,
        [response.clone(), response[1..].to_vec(), PING.to_vec()]
    );
    let mut expected = response;
    expected.extend_from_slice(PING);
    assert_eq!(script.acknowledged, expected);
    assert_eq!(driver.stream().output_bytes(), 0);
    assert_eq!(driver.stream().retained_output_bytes(), 0);
    Ok(())
}

#[test]
fn processing_budgets_are_shared_across_iterations_and_zero_prevents_reads() -> Result<(), String> {
    let mut driver = driver(515)?;
    let mut script = Script::with_reads([ReadAction::Data(exchange())]);
    let zero = DriveBudget {
        processing: ProcessBudget {
            maximum_frames: 0,
            maximum_frame_bytes: 0,
        },
        ..ALL
    };
    let report = driver.drive(&mut script, info(), zero);
    assert_eq!(report.stop, DriveStop::WorkBudget);
    assert_eq!(report.read_operations, 0);
    assert!(script.read_offers.is_empty());
    let one = DriveBudget {
        maximum_write_operations: 0,
        processing: ProcessBudget {
            maximum_frames: 1,
            maximum_frame_bytes: HANDSHAKE.len(),
        },
        ..ALL
    };
    let report = driver.drive(&mut script, info(), one);
    assert_eq!(report.frames, 1);
    assert_eq!(report.frame_bytes, HANDSHAKE.len());
    assert_eq!(report.read_operations, 1);
    assert_eq!(report.stop, DriveStop::WorkBudget);
    assert_eq!(driver.stream().phase(), Phase::AwaitRequest);
    assert_eq!(driver.stream().input_len(), REQUEST.len() + PING.len());
    let report = driver.drive(
        &mut script,
        info(),
        DriveBudget {
            maximum_write_operations: 0,
            processing: ProcessBudget {
                maximum_frames: 1,
                maximum_frame_bytes: REQUEST.len() - 1,
            },
            ..ALL
        },
    );
    assert_eq!(report.frames, 0);
    assert_eq!(report.read_operations, 0);
    assert_eq!(report.stop, DriveStop::WorkBudget);
    let report = driver.drive(
        &mut script,
        info(),
        DriveBudget {
            maximum_write_operations: 0,
            processing: ProcessBudget {
                maximum_frames: 1,
                maximum_frame_bytes: REQUEST.len(),
            },
            ..ALL
        },
    );
    assert_eq!(report.frames, 1);
    assert_eq!(report.frame_bytes, REQUEST.len());
    assert_eq!(report.read_operations, 0);
    assert_eq!(driver.stream().phase(), Phase::AwaitPing);
    assert_eq!(driver.stream().queued_output_frames(), 1);
    assert_eq!(
        driver.drive(&mut script, info(), ALL).stop,
        DriveStop::Closed
    );
    Ok(())
}

#[test]
fn operation_and_byte_credits_clamp_reads_and_front_writes() -> Result<(), String> {
    let mut driver = driver(8)?;
    let mut script = Script::with_reads([ReadAction::Data(exchange())]);
    let report = driver.drive(
        &mut script,
        info(),
        DriveBudget {
            maximum_read_bytes: 5,
            ..ALL
        },
    );
    assert_eq!(report.read_bytes, 5);
    assert_eq!(report.read_operations, 1);
    assert_eq!(report.frames, 0);
    assert_eq!(script.read_offers, [5]);
    assert_eq!(report.stop, DriveStop::WorkBudget);
    assert_eq!(driver.stream().input_len(), 5);
    let report = driver.drive(
        &mut script,
        info(),
        DriveBudget {
            maximum_read_operations: 1,
            maximum_write_operations: 0,
            ..ALL
        },
    );
    assert_eq!(report.read_operations, 1);
    assert_eq!(report.read_bytes, 8);
    assert_eq!(report.frames, 2);
    assert_eq!(report.stop, DriveStop::WorkBudget);
    assert_eq!(driver.stream().input_len(), 2);
    let response = response()?;
    let report = driver.drive(
        &mut script,
        info(),
        DriveBudget {
            maximum_read_operations: 0,
            maximum_write_bytes: 3,
            ..ALL
        },
    );
    assert_eq!(report.write_operations, 1);
    assert_eq!(report.write_bytes, 3);
    assert_eq!(script.write_offers[0], response[..3]);
    assert_eq!(driver.stream().retained_output_bytes(), response.len());
    assert_eq!(driver.stream().output_bytes(), response.len() - 3);
    assert_eq!(report.stop, DriveStop::WorkBudget);
    assert_eq!(report.read_operations, 0);
    assert_eq!(
        driver.drive(&mut script, info(), ALL).stop,
        DriveStop::Closed
    );
    Ok(())
}

#[test]
fn pending_directions_are_not_retried_until_next_drive_and_other_direction_progresses()
-> Result<(), String> {
    let mut driver = driver(515)?;
    let mut script = Script::with_reads([
        ReadAction::Data(initial()),
        ReadAction::Pending,
        ReadAction::Data(PING.to_vec()),
    ]);
    script.writes.push_back(WriteAction::Pending);
    let report = driver.drive(&mut script, info(), ALL);
    assert_eq!(report.stop, DriveStop::Pending);
    assert!(report.read_pending);
    assert!(report.write_pending);
    assert_eq!(report.read_operations, 2);
    assert_eq!(report.write_operations, 1);
    assert_eq!(report.frames, 2);
    assert_eq!(report.write_bytes, 0);
    assert_eq!(script.reads.len(), 1);
    assert_eq!(driver.stream().phase(), Phase::AwaitPing);
    let report = driver.drive(&mut script, info(), ALL);
    assert_eq!(report.stop, DriveStop::Closed);
    assert_eq!(report.read_operations, 1);
    assert_eq!(report.write_operations, 2);
    assert_eq!(report.frames, 1);
    let mut expected = response()?;
    expected.extend_from_slice(PING);
    assert_eq!(script.acknowledged, expected);
    Ok(())
}

#[test]
fn backpressure_prevents_read_ahead_and_write_pending_does_not_spin() -> Result<(), String> {
    let mut driver = TransportDriver::new(
        CANDIDATE,
        StreamLimits {
            maximum_output_frames: 1,
            ..LIMITS
        },
        515,
    )
    .map_err(show)?;
    let mut script = Script::with_reads([ReadAction::Data(exchange()), ReadAction::Fault]);
    let report = driver.drive(
        &mut script,
        info(),
        DriveBudget {
            maximum_write_operations: 0,
            ..ALL
        },
    );
    assert_eq!(report.stop, DriveStop::Backpressure);
    assert_eq!(report.frames, 2);
    assert_eq!(report.read_operations, 1);
    assert_eq!(driver.stream().input_len(), PING.len());
    assert_eq!(script.reads.len(), 1);
    script.writes.push_back(WriteAction::Pending);
    let report = driver.drive(&mut script, info(), ALL);
    assert_eq!(report.stop, DriveStop::Backpressure);
    assert!(report.write_pending);
    assert_eq!(report.write_operations, 1);
    assert_eq!(report.read_operations, 0);
    assert_eq!(script.reads.len(), 1);
    assert_eq!(driver.stream().phase(), Phase::AwaitPing);
    assert_eq!(
        driver.drive(&mut script, info(), ALL).stop,
        DriveStop::Closed
    );
    assert_eq!(script.reads.len(), 1);
    Ok(())
}

#[test]
fn eof_drains_clean_output_and_truncated_input_closes_without_output() -> Result<(), String> {
    let mut driver = driver(515)?;
    let mut script = Script::with_reads([ReadAction::Data(initial()), ReadAction::Eof]);
    script.writes.push_back(WriteAction::Pending);
    let report = driver.drive(&mut script, info(), ALL);
    assert_eq!(report.stop, DriveStop::Draining);
    assert_eq!(report.read_operations, 2);
    assert_eq!(report.write_operations, 1);
    assert_eq!(
        driver.stream().close_reason(),
        Some(&StreamCloseReason::InputEof)
    );
    assert_eq!(driver.stream().queued_output_frames(), 1);
    let report = driver.drive(&mut script, info(), ALL);
    assert_eq!(report.stop, DriveStop::Closed);
    assert_eq!(report.read_operations, 0);
    assert_eq!(script.acknowledged, response()?);
    let mut truncated = self::driver(515)?;
    let mut script = Script::with_reads([ReadAction::Data(vec![8, 0]), ReadAction::Eof]);
    let report = truncated.drive(&mut script, info(), ALL);
    assert_eq!(report.stop, DriveStop::Closed);
    assert_eq!(report.read_operations, 2);
    assert_eq!(report.discarded_input, 2);
    assert_eq!(report.frames, 0);
    assert_eq!(report.write_operations, 0);
    assert_eq!(
        truncated.stream().close_reason(),
        Some(&StreamCloseReason::TruncatedInput)
    );
    Ok(())
}

#[test]
fn invalid_counts_and_transport_errors_abort_with_only_valid_prior_counts() -> Result<(), String> {
    for (action, expected) in [
        (ReadAction::Fault, DriverFault::ReadFault),
        (ReadAction::Count(0), DriverFault::InvalidReadCount),
        (ReadAction::Count(516), DriverFault::InvalidReadCount),
    ] {
        let mut driver = driver(515)?;
        let mut script = Script::with_reads([ReadAction::Data(vec![8, 0]), action]);
        let report = driver.drive(&mut script, info(), ALL);
        assert_eq!(report.stop, DriveStop::TransportFault);
        assert_eq!(report.fault, Some(expected));
        assert_eq!(report.read_operations, 2);
        assert_eq!(report.read_bytes, 2);
        assert_eq!(report.write_bytes, 0);
        assert_eq!(report.discarded_input, 2);
        assert_eq!(driver.stream().input_len(), 0);
        assert_eq!(driver.stream().output_bytes(), 0);
        assert_eq!(
            driver.stream().close_reason(),
            Some(&StreamCloseReason::TransportFault)
        );
    }
    for (action, expected) in [
        (WriteAction::Fault, DriverFault::WriteFault),
        (WriteAction::Count(0), DriverFault::WriteZero),
        (WriteAction::Count(2048), DriverFault::InvalidWriteCount),
    ] {
        let mut driver = driver(515)?;
        let mut script = Script::with_reads([ReadAction::Data(exchange())]);
        script.writes.extend([WriteAction::Count(1), action]);
        let report = driver.drive(&mut script, info(), ALL);
        assert_eq!(report.stop, DriveStop::TransportFault);
        assert_eq!(report.fault, Some(expected));
        assert_eq!(report.write_operations, 2);
        assert_eq!(report.write_bytes, 1);
        assert_eq!(script.acknowledged, response()?[..1]);
        assert_eq!(report.frames, 3);
        assert_eq!(report.read_bytes, exchange().len());
        assert_eq!(driver.stream().queued_output_frames(), 0);
        assert_eq!(driver.stream().retained_output_bytes(), 0);
        assert_eq!(driver.stream().input_len(), 0);
    }
    Ok(())
}

#[test]
fn already_closed_driver_performs_no_transport_callbacks_even_with_credit() -> Result<(), String> {
    let mut driver = driver(515)?;
    let mut script = Script::with_reads([ReadAction::Data(exchange())]);
    assert_eq!(
        driver.drive(&mut script, info(), ALL).stop,
        DriveStop::Closed
    );
    let mut forbidden = Script::with_reads([ReadAction::Fault]);
    forbidden.writes.push_back(WriteAction::Fault);
    let report = driver.drive(&mut forbidden, info(), ALL);
    assert_eq!(report.stop, DriveStop::Closed);
    assert_eq!(report.read_operations, 0);
    assert_eq!(report.write_operations, 0);
    assert_eq!(report.frames, 0);
    assert_eq!(report.read_bytes, 0);
    assert_eq!(report.write_bytes, 0);
    assert_eq!(report.fault, None);
    assert!(forbidden.read_offers.is_empty());
    assert!(forbidden.write_offers.is_empty());
    Ok(())
}
