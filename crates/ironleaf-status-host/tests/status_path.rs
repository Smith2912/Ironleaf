//! Original isolated scripted status regressions; no sockets or reference process.
use ironleaf_java::{
    SessionError,
    connections::{AdmissionFailure, ConnectionManager, RetireError},
    driver::{CandidateTransport, ReadResult, TransportFault, WriteResult},
    stream::StreamCloseReason,
};
use ironleaf_status_host::config::{
    MAX_CONNECTIONS, SCRATCH_BYTES, candidate_limits, connection_limits, status_info,
    stream_limits, sweep_budget,
};
use ironleaf_wire::{
    frame::{FrameLimits, decode_uncompressed},
    primitive::{Reader, StringLimits},
};
use std::collections::VecDeque;

// Existing authored candidate literal: protocol777, host a, port65535, status1.
const HANDSHAKE: &[u8] = &[8, 0, 0x89, 6, 1, b'a', 0xff, 0xff, 1];
const REQUEST: &[u8] = &[1, 0];
const PING: &[u8] = &[9, 1, 0x80, 0, 0, 0, 0, 0, 0, 0];
// Independently authored protocol -1 VarInt/status literal, not captured bytes.
// Parent supplied a finite official 26.3 observation; this host-a vector is
// independently authored and differs from its captured localhost input.
const UNSPECIFIED_HANDSHAKE: &[u8] = &[11, 0, 0xff, 0xff, 0xff, 0xff, 0x0f, 1, b'a', 0xff, 0xff, 1];
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
#[derive(Debug)]
struct Script {
    id: usize,
    input: VecDeque<u8>,
    acknowledged: Vec<u8>,
}
impl Script {
    fn new(id: usize, input: &[u8]) -> Self {
        Self {
            id,
            input: input.iter().copied().collect(),
            acknowledged: Vec::new(),
        }
    }
}
impl CandidateTransport for Script {
    fn read(&mut self, offered: &mut [u8]) -> Result<ReadResult, TransportFault> {
        if self.input.is_empty() {
            return Ok(ReadResult::Pending);
        }
        let count = offered.len().min(self.input.len());
        for byte in &mut offered[..count] {
            *byte = self.input.pop_front().ok_or(TransportFault)?;
        }
        Ok(ReadResult::Bytes(count))
    }
    fn write(&mut self, offered: &[u8]) -> Result<WriteResult, TransportFault> {
        let count = offered.len().min(7);
        self.acknowledged.extend_from_slice(&offered[..count]);
        Ok(WriteResult::Bytes(count))
    }
}
fn manager() -> Result<ConnectionManager<Script>, String> {
    ConnectionManager::new(
        candidate_limits(),
        stream_limits(),
        SCRATCH_BYTES,
        connection_limits(),
    )
    .map_err(show)
}

#[test]
fn status_then_signed_ping_drains_exactly_once_through_host_budgets() -> Result<(), String> {
    let mut manager = manager()?;
    let input = [HANDSHAKE, REQUEST, PING].concat();
    let handle = manager.admit(Script::new(1, &input)).map_err(show)?;
    let mut events = [None; MAX_CONNECTIONS];
    for _ in 0..256 {
        manager
            .sweep(status_info(), sweep_budget(), &mut events)
            .map_err(show)?;
        let stream = manager.inspect(handle).map_err(show)?;
        if stream.close_reason().is_some() && stream.queued_output_frames() == 0 {
            break;
        }
    }
    assert_eq!(
        manager.inspect(handle).map_err(show)?.close_reason(),
        Some(&StreamCloseReason::PongComplete)
    );
    let script = manager.retire(handle).map_err(show)?;
    let frames = FrameLimits {
        maximum_body_bytes: 4096,
        maximum_length_prefix_bytes: 3,
    };
    let response = decode_uncompressed(&script.acknowledged, frames)
        .map_err(show)?
        .ok_or("missing status response")?;
    assert_eq!(response.id, 0);
    let mut text = Reader::new(response.payload);
    let json = text
        .string_utf8(StringLimits {
            maximum_bytes: 1024,
            maximum_utf16_units: 32767,
        })
        .map_err(show)?;
    assert!(text.remaining().is_empty());
    assert!(json.contains(status_info().description));
    assert!(json.contains(status_info().version_name));
    assert!(
        json.contains("\"protocol\":777")
            && json.contains("\"online\":0")
            && json.contains("\"max\":0")
    );
    assert_eq!(&script.acknowledged[response.consumed..], PING);
    assert_eq!(manager.count(), 0);
    assert!(matches!(
        manager.retire(handle),
        Err(RetireError::InvalidHandle)
    ));
    Ok(())
}

#[test]
fn unspecified_protocol_status_echoes_signed_pong_and_closes_exactly_once() -> Result<(), String> {
    let mut manager = manager()?;
    let input = [UNSPECIFIED_HANDSHAKE, REQUEST, PING].concat();
    let handle = manager.admit(Script::new(1, &input)).map_err(show)?;
    for _ in 0..256 {
        manager
            .sweep(status_info(), sweep_budget(), &mut [None; MAX_CONNECTIONS])
            .map_err(show)?;
        let stream = manager.inspect(handle).map_err(show)?;
        if stream.close_reason().is_some() && stream.queued_output_frames() == 0 {
            break;
        }
    }
    let stream = manager.inspect(handle).map_err(show)?;
    assert_eq!(
        stream.close_reason(),
        Some(&StreamCloseReason::PongComplete)
    );
    assert_eq!(stream.queued_output_frames(), 0);
    let script = manager.retire(handle).map_err(show)?;
    let response = decode_uncompressed(
        &script.acknowledged,
        FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 3,
        },
    )
    .map_err(show)?
    .ok_or("missing unspecified-protocol status response")?;
    assert_eq!(response.id, 0);
    let mut text = Reader::new(response.payload);
    let json = text
        .string_utf8(StringLimits {
            maximum_bytes: 1024,
            maximum_utf16_units: 32767,
        })
        .map_err(show)?;
    assert!(text.remaining().is_empty());
    assert!(json.contains("\"protocol\":777"));
    assert!(json.contains(status_info().description));
    assert_eq!(&script.acknowledged[response.consumed..], PING);
    assert_eq!(manager.count(), 0);
    assert!(matches!(
        manager.retire(handle),
        Err(RetireError::InvalidHandle)
    ));
    Ok(())
}

#[test]
fn unspecified_protocol_login_transfer_and_invalid_selector_emit_no_response() -> Result<(), String>
{
    for selector in [2, 3, 0, 4] {
        let mut manager = manager()?;
        let mut input = UNSPECIFIED_HANDSHAKE.to_vec();
        let last = input.last_mut().ok_or("missing selector")?;
        *last = selector;
        // Trailing status and ping cannot turn a rejected handshake into output.
        input.extend_from_slice(REQUEST);
        input.extend_from_slice(PING);
        let handle = manager
            .admit(Script::new(usize::from(selector), &input))
            .map_err(show)?;
        for _ in 0..4 {
            manager
                .sweep(status_info(), sweep_budget(), &mut [None; MAX_CONNECTIONS])
                .map_err(show)?;
        }
        assert_eq!(
            manager.inspect(handle).map_err(show)?.close_reason(),
            Some(&StreamCloseReason::Session(
                SessionError::UnsupportedProtocol {
                    received: -1,
                    expected: 777
                }
            ))
        );
        assert!(
            manager
                .retire(handle)
                .map_err(show)?
                .acknowledged
                .is_empty()
        );
        assert_eq!(manager.count(), 0);
    }
    Ok(())
}

#[test]
fn login_and_transfer_remain_rejected_with_no_status_or_authentication_output() -> Result<(), String>
{
    for (selector, error) in [
        (2, SessionError::UnsupportedLogin),
        (3, SessionError::UnsupportedTransfer),
    ] {
        let mut manager = manager()?;
        let mut input = HANDSHAKE.to_vec();
        input[8] = selector;
        let handle = manager
            .admit(Script::new(usize::from(selector), &input))
            .map_err(show)?;
        manager
            .sweep(status_info(), sweep_budget(), &mut [None; MAX_CONNECTIONS])
            .map_err(show)?;
        assert_eq!(
            manager.inspect(handle).map_err(show)?.close_reason(),
            Some(&StreamCloseReason::Session(error))
        );
        assert!(
            manager
                .retire(handle)
                .map_err(show)?
                .acknowledged
                .is_empty()
        );
    }
    Ok(())
}

#[test]
fn other_protocol_mismatches_remain_closed_for_login_without_response() -> Result<(), String> {
    let mut negative = UNSPECIFIED_HANDSHAKE.to_vec();
    negative[2] = 0xfe; // Independently authored five-byte VarInt -2.
    let mut previous = HANDSHAKE.to_vec();
    previous[2] = 0x88; // Independently authored VarInt 776.
    negative[11] = 2;
    previous[8] = 2;
    for (handshake, received) in [(negative, -2), (previous, 776)] {
        let mut manager = manager()?;
        let input = [handshake.as_slice(), REQUEST, PING].concat();
        let handle = manager.admit(Script::new(1, &input)).map_err(show)?;
        manager
            .sweep(status_info(), sweep_budget(), &mut [None; MAX_CONNECTIONS])
            .map_err(show)?;
        assert_eq!(
            manager.inspect(handle).map_err(show)?.close_reason(),
            Some(&StreamCloseReason::Session(
                SessionError::UnsupportedProtocol {
                    received,
                    expected: 777
                }
            ))
        );
        assert!(
            manager
                .retire(handle)
                .map_err(show)?
                .acknowledged
                .is_empty()
        );
        assert_eq!(manager.count(), 0);
    }
    Ok(())
}

#[test]
fn captured_early_ping_drains_partial_output_before_single_retirement() -> Result<(), String> {
    // Exact parent-transferred 777/localhost:25575 handshake, then ping, no request.
    let official = [
        0x10, 0, 0x89, 6, 9, b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't', 0x63, 0xe7, 1,
        9, 1, 1, 2, 3, 4, 5, 6, 7, 8,
    ];
    let mut candidate = official;
    candidate[15] = 0xe8;
    for input in [official, candidate] {
        let mut manager = manager()?;
        let handle = manager.admit(Script::new(1, &input)).map_err(show)?;
        let mut budget = sweep_budget();
        budget.per_connection.maximum_write_bytes = 3;
        budget.aggregate.maximum_write_bytes = 3;
        manager
            .sweep(status_info(), budget, &mut [None; MAX_CONNECTIONS])
            .map_err(show)?;
        let stream = manager.inspect(handle).map_err(show)?;
        assert_eq!(
            stream.close_reason(),
            Some(&StreamCloseReason::PongComplete)
        );
        assert_eq!(stream.queued_output_frames(), 1);
        assert_eq!(stream.output_bytes(), 7);
        assert_eq!(stream.retained_output_bytes(), 10);
        assert!(matches!(
            manager.retire(handle),
            Err(RetireError::NotClosed)
        ));
        for _ in 0..4 {
            manager
                .sweep(status_info(), budget, &mut [None; MAX_CONNECTIONS])
                .map_err(show)?;
        }
        assert_eq!(
            manager
                .inspect(handle)
                .map_err(show)?
                .queued_output_frames(),
            0
        );
        assert_eq!(
            manager.retire(handle).map_err(show)?.acknowledged,
            input[17..]
        );
        assert!(matches!(
            manager.retire(handle),
            Err(RetireError::InvalidHandle)
        ));
        assert_eq!(manager.count(), 0);
    }
    Ok(())
}

#[test]
fn bounded_admission_and_explicit_cancel_return_transport_and_drop_only_pending_output()
-> Result<(), String> {
    let mut manager = manager()?;
    assert_eq!(manager.reservations().input_bytes, 32792);
    assert_eq!(manager.reservations().output_bytes, 65584);
    let input = [HANDSHAKE, REQUEST].concat();
    let mut handles = Vec::new();
    for id in 0..MAX_CONNECTIONS {
        handles.push(
            manager
                .admit(Script::new(id, if id == 0 { &input } else { &[] }))
                .map_err(show)?,
        );
    }
    let rejected = match manager.admit(Script::new(99, &[])) {
        Err(error) => error,
        Ok(_) => return Err("capacity admission unexpectedly succeeded".into()),
    };
    assert_eq!(rejected.reason, AdmissionFailure::Capacity);
    assert_eq!(rejected.transport.id, 99);
    let mut budget = sweep_budget();
    budget.per_connection.maximum_write_operations = 0;
    budget.per_connection.maximum_write_bytes = 0;
    budget.aggregate.maximum_write_operations = 0;
    budget.aggregate.maximum_write_bytes = 0;
    manager
        .sweep(status_info(), budget, &mut [None; MAX_CONNECTIONS])
        .map_err(show)?;
    assert_eq!(
        manager
            .inspect(handles[0])
            .map_err(show)?
            .queued_output_frames(),
        1
    );
    for (id, handle) in handles.into_iter().enumerate() {
        let cancelled = manager.cancel(handle).map_err(show)?;
        assert_eq!(cancelled.discarded_output_frames, usize::from(id == 0));
        let returned = manager.retire(handle).map_err(show)?;
        assert_eq!(returned.id, id);
        assert!(returned.acknowledged.is_empty());
    }
    assert_eq!(manager.count(), 0);
    Ok(())
}
