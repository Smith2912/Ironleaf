//! Independently authored isolated socket-free stream regressions.
use ironleaf_java::{
    Phase, SessionError, StatusInfo,
    candidate::CandidateLimits,
    status::encode_status_payload,
    stream::{
        CandidateStream, OutputConsumeError, ProcessBudget, ProcessStop, StreamBuildError,
        StreamCloseReason, StreamInputError, StreamLimits,
    },
};
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, encode_uncompressed},
    primitive::{StringLimits, encode_varint},
};

const CANDIDATE: CandidateLimits = CandidateLimits {
    maximum_frame_body_bytes: 512,
    maximum_status_json_bytes: 400,
};
const LIMITS: StreamLimits = StreamLimits {
    maximum_input_bytes: 515,
    maximum_output_bytes: 1030,
    maximum_output_frames: 2,
};
const FRAME: FrameLimits = FrameLimits {
    maximum_body_bytes: 512,
    maximum_length_prefix_bytes: 3,
};
const HANDSHAKE: &[u8] = &[8, 0, 0x89, 6, 1, b'a', 0xff, 0xff, 1];
const REQUEST: &[u8] = &[1, 0];
const PING: &[u8] = &[9, 1, 0x80, 0, 0, 0, 0, 0, 0, 0];
const ALL: ProcessBudget = ProcessBudget {
    maximum_frames: usize::MAX,
    maximum_frame_bytes: usize::MAX,
};
fn info() -> StatusInfo<'static> {
    StatusInfo {
        description: "original stream",
        version_name: "candidate",
        online: 0,
        maximum: 1,
    }
}
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn stream(limits: StreamLimits) -> Result<CandidateStream, String> {
    CandidateStream::new(CANDIDATE, limits).map_err(show)
}
fn push(stream: &mut CandidateStream, bytes: &[u8]) -> Result<(), String> {
    stream.push_input(bytes).map_err(show)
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
    encode_uncompressed(0, &payload, FRAME).map_err(show)
}
fn exchange(trailing: &[u8]) -> Vec<u8> {
    let mut bytes = HANDSHAKE.to_vec();
    bytes.extend_from_slice(REQUEST);
    bytes.extend_from_slice(PING);
    bytes.extend_from_slice(trailing);
    bytes
}

#[test]
fn constructor_and_input_admission_caps_are_all_or_nothing() -> Result<(), String> {
    for limits in [
        StreamLimits {
            maximum_input_bytes: 0,
            ..LIMITS
        },
        StreamLimits {
            maximum_input_bytes: 516,
            ..LIMITS
        },
        StreamLimits {
            maximum_output_bytes: 0,
            ..LIMITS
        },
        StreamLimits {
            maximum_output_bytes: 1031,
            ..LIMITS
        },
        StreamLimits {
            maximum_output_frames: 0,
            ..LIMITS
        },
        StreamLimits {
            maximum_output_frames: 3,
            ..LIMITS
        },
    ] {
        assert!(matches!(
            CandidateStream::new(CANDIDATE, limits),
            Err(StreamBuildError::InvalidLimits)
        ));
    }
    assert!(matches!(
        CandidateStream::new(
            CandidateLimits {
                maximum_frame_body_bytes: 0,
                ..CANDIDATE
            },
            LIMITS
        ),
        Err(StreamBuildError::Schema(_))
    ));
    let mut stream = stream(StreamLimits {
        maximum_input_bytes: 3,
        maximum_output_bytes: 1,
        maximum_output_frames: 1,
    })?;
    push(&mut stream, &[0x80, 0x80])?;
    assert_eq!(stream.input_len(), 2);
    assert_eq!(stream.input_remaining(), 1);
    assert_eq!(
        stream.push_input(&[1, 2]),
        Err(StreamInputError::InputCapacity)
    );
    assert_eq!(stream.input_len(), 2);
    assert_eq!(stream.phase(), Phase::Handshake);
    push(&mut stream, &[])?;
    push(&mut stream, &[1])?;
    assert_eq!(stream.input_len(), 3);
    assert_eq!(stream.input_remaining(), 0);
    Ok(())
}

#[test]
fn fragmented_multibyte_length_prefix_and_body_wait_without_consumption() -> Result<(), String> {
    let address = "a".repeat(128);
    let mut payload = vec![0x89, 6];
    let (bytes, used) = encode_varint(128);
    payload.extend_from_slice(&bytes[..used]);
    payload.extend_from_slice(address.as_bytes());
    payload.extend_from_slice(&[0, 1, 1]);
    let frame = encode_uncompressed(0, &payload, FRAME).map_err(show)?;
    assert!(frame[0] & 0x80 != 0);
    let mut stream = stream(LIMITS)?;
    for (index, byte) in frame.iter().enumerate() {
        push(&mut stream, &[*byte])?;
        let report = stream.process(info(), ALL);
        if index + 1 < frame.len() {
            assert_eq!(report.frames, 0);
            assert_eq!(report.bytes_consumed, 0);
            assert_eq!(report.stop, ProcessStop::NeedInput);
            assert_eq!(stream.input_len(), index + 1);
            assert_eq!(stream.phase(), Phase::Handshake);
        } else {
            assert_eq!(report.frames, 1);
            assert_eq!(report.bytes_consumed, frame.len());
            assert_eq!(report.stop, ProcessStop::NeedInput);
            assert_eq!(stream.input_len(), 0);
            assert_eq!(stream.phase(), Phase::AwaitRequest);
        }
        assert_eq!(stream.output_bytes(), 0);
        assert_eq!(report.bytes_discarded, 0);
    }
    Ok(())
}

#[test]
fn coalesced_exchange_drains_two_frames_and_discards_trailing_input() -> Result<(), String> {
    let mut stream = stream(LIMITS)?;
    let bytes = exchange(&[0xaa, 0xbb]);
    push(&mut stream, &bytes)?;
    let report = stream.process(info(), ALL);
    assert_eq!(report.frames, 3);
    assert_eq!(
        report.bytes_consumed,
        HANDSHAKE.len() + REQUEST.len() + PING.len()
    );
    assert_eq!(report.bytes_discarded, 2);
    assert_eq!(report.stop, ProcessStop::Draining);
    assert_eq!(
        stream.close_reason(),
        Some(&StreamCloseReason::PongComplete)
    );
    assert_eq!(stream.phase(), Phase::Closed);
    assert_eq!(stream.queued_output_frames(), 2);
    assert_eq!(stream.input_len(), 0);
    assert_eq!(stream.input_remaining(), 0);
    assert_eq!(stream.push_input(&[]), Err(StreamInputError::Closing));
    let response = response()?;
    assert_eq!(stream.peek_output(), Some(response.as_slice()));
    assert_eq!(stream.output_bytes(), response.len() + PING.len());
    assert_eq!(
        stream.consume_output(response.len() + PING.len()),
        Err(OutputConsumeError::TooManyBytes)
    );
    assert_eq!(stream.peek_output(), Some(response.as_slice()));
    stream.consume_output(response.len()).map_err(show)?;
    assert_eq!(stream.peek_output(), Some(PING));
    stream.consume_output(PING.len()).map_err(show)?;
    assert_eq!(stream.output_bytes(), 0);
    assert_eq!(stream.retained_output_bytes(), 0);
    assert_eq!(stream.process(info(), ALL).stop, ProcessStop::Closed);
    Ok(())
}

#[test]
fn zero_exact_and_short_processing_budgets_preserve_unaccepted_bytes() -> Result<(), String> {
    let mut stream = stream(LIMITS)?;
    push(&mut stream, HANDSHAKE)?;
    for (budget, stop) in [
        (
            ProcessBudget {
                maximum_frames: 0,
                maximum_frame_bytes: usize::MAX,
            },
            ProcessStop::FrameBudget,
        ),
        (
            ProcessBudget {
                maximum_frames: 1,
                maximum_frame_bytes: 0,
            },
            ProcessStop::ByteBudget,
        ),
        (
            ProcessBudget {
                maximum_frames: 1,
                maximum_frame_bytes: HANDSHAKE.len() - 1,
            },
            ProcessStop::ByteBudget,
        ),
    ] {
        let report = stream.process(info(), budget);
        assert_eq!(report.stop, stop);
        assert_eq!(report.frames, 0);
        assert_eq!(report.bytes_consumed, 0);
        assert_eq!(stream.input_len(), HANDSHAKE.len());
        assert_eq!(stream.phase(), Phase::Handshake);
    }
    let report = stream.process(
        info(),
        ProcessBudget {
            maximum_frames: 2,
            maximum_frame_bytes: HANDSHAKE.len(),
        },
    );
    assert_eq!(report.frames, 1);
    assert_eq!(report.bytes_consumed, HANDSHAKE.len());
    assert_eq!(report.stop, ProcessStop::ByteBudget);
    push(&mut stream, REQUEST)?;
    let report = stream.process(
        info(),
        ProcessBudget {
            maximum_frames: 1,
            maximum_frame_bytes: REQUEST.len(),
        },
    );
    assert_eq!(report.frames, 1);
    assert_eq!(report.bytes_consumed, REQUEST.len());
    assert_eq!(report.stop, ProcessStop::FrameBudget);
    assert_eq!(stream.phase(), Phase::AwaitPing);
    assert_eq!(stream.queued_output_frames(), 1);
    Ok(())
}

#[test]
fn partial_output_acknowledgement_retains_byte_credit_until_whole_pop() -> Result<(), String> {
    let response = response()?;
    let mut stream = stream(StreamLimits {
        maximum_output_bytes: response.len(),
        ..LIMITS
    })?;
    push(&mut stream, &exchange(&[]))?;
    let report = stream.process(info(), ALL);
    assert_eq!(report.frames, 2);
    assert_eq!(report.bytes_consumed, HANDSHAKE.len() + REQUEST.len());
    assert_eq!(report.stop, ProcessStop::OutputBackpressure);
    assert_eq!(stream.phase(), Phase::AwaitPing);
    assert_eq!(stream.input_len(), PING.len());
    stream.consume_output(response.len() - 1).map_err(show)?;
    assert_eq!(stream.output_bytes(), 1);
    assert_eq!(stream.retained_output_bytes(), response.len());
    let report = stream.process(info(), ALL);
    assert_eq!(report.frames, 0);
    assert_eq!(report.bytes_consumed, 0);
    assert_eq!(report.stop, ProcessStop::OutputBackpressure);
    assert_eq!(stream.input_len(), PING.len());
    assert_eq!(stream.phase(), Phase::AwaitPing);
    assert_eq!(stream.queued_output_frames(), 1);
    stream.consume_output(1).map_err(show)?;
    assert_eq!(stream.retained_output_bytes(), 0);
    let report = stream.process(info(), ALL);
    assert_eq!(report.frames, 1);
    assert_eq!(report.bytes_consumed, PING.len());
    assert_eq!(report.stop, ProcessStop::Draining);
    assert_eq!(stream.peek_output(), Some(PING));
    assert_eq!(stream.queued_output_frames(), 1);
    assert_eq!(stream.process(info(), ALL).frames, 0);
    Ok(())
}

#[test]
fn frame_slot_backpressure_and_front_only_acknowledgement_are_bounded() -> Result<(), String> {
    let mut stream = stream(StreamLimits {
        maximum_output_frames: 1,
        ..LIMITS
    })?;
    assert_eq!(stream.consume_output(0), Err(OutputConsumeError::NoOutput));
    push(&mut stream, &exchange(&[]))?;
    assert_eq!(
        stream.process(info(), ALL).stop,
        ProcessStop::OutputBackpressure
    );
    let response = response()?;
    assert_eq!(stream.peek_output(), Some(response.as_slice()));
    assert_eq!(
        stream.consume_output(response.len() + 1),
        Err(OutputConsumeError::TooManyBytes)
    );
    assert_eq!(stream.output_bytes(), response.len());
    assert_eq!(stream.retained_output_bytes(), response.len());
    stream.consume_output(0).map_err(show)?;
    assert_eq!(stream.peek_output(), Some(response.as_slice()));
    stream.consume_output(response.len()).map_err(show)?;
    assert_eq!(stream.process(info(), ALL).stop, ProcessStop::Draining);
    assert_eq!(stream.peek_output(), Some(PING));
    assert_eq!(
        stream.consume_output(PING.len() + 1),
        Err(OutputConsumeError::TooManyBytes)
    );
    assert_eq!(stream.peek_output(), Some(PING));
    Ok(())
}

#[test]
fn clean_eof_drains_but_truncated_eof_clears_prior_output() -> Result<(), String> {
    for tail in [&[][..], &[9, 1, 0][..]] {
        let mut stream = stream(LIMITS)?;
        let mut bytes = HANDSHAKE.to_vec();
        bytes.extend_from_slice(REQUEST);
        bytes.extend_from_slice(tail);
        push(&mut stream, &bytes)?;
        stream.end_input();
        stream.end_input();
        assert_eq!(stream.input_remaining(), 0);
        assert_eq!(stream.push_input(&[]), Err(StreamInputError::InputEnded));
        let report = stream.process(info(), ALL);
        assert_eq!(report.frames, 2);
        assert_eq!(report.bytes_consumed, HANDSHAKE.len() + REQUEST.len());
        assert_eq!(report.bytes_discarded, tail.len());
        if tail.is_empty() {
            assert_eq!(stream.close_reason(), Some(&StreamCloseReason::InputEof));
            assert_eq!(report.stop, ProcessStop::Draining);
            assert_eq!(stream.queued_output_frames(), 1);
            let remaining = stream.output_bytes();
            stream.consume_output(remaining).map_err(show)?;
        } else {
            assert_eq!(
                stream.close_reason(),
                Some(&StreamCloseReason::TruncatedInput)
            );
            assert_eq!(report.stop, ProcessStop::Closed);
            assert_eq!(stream.queued_output_frames(), 0);
            assert_eq!(stream.output_bytes(), 0);
            assert_eq!(stream.retained_output_bytes(), 0);
        }
        assert_eq!(stream.process(info(), ALL).stop, ProcessStop::Closed);
        assert_eq!(stream.push_input(REQUEST), Err(StreamInputError::Closing));
    }
    let mut empty = stream(LIMITS)?;
    empty.end_input();
    assert_eq!(
        empty
            .process(
                info(),
                ProcessBudget {
                    maximum_frames: 0,
                    maximum_frame_bytes: 0
                }
            )
            .stop,
        ProcessStop::FrameBudget
    );
    assert_eq!(empty.close_reason(), None);
    assert_eq!(empty.process(info(), ALL).stop, ProcessStop::Closed);
    assert_eq!(empty.close_reason(), Some(&StreamCloseReason::InputEof));
    Ok(())
}

#[test]
fn full_incomplete_input_and_oversized_generated_output_are_fatal() -> Result<(), String> {
    let mut input = stream(StreamLimits {
        maximum_input_bytes: 2,
        ..LIMITS
    })?;
    push(&mut input, &[8, 0])?;
    let report = input.process(info(), ALL);
    assert_eq!(report.frames, 0);
    assert_eq!(report.bytes_discarded, 2);
    assert_eq!(report.stop, ProcessStop::Closed);
    assert_eq!(
        input.close_reason(),
        Some(&StreamCloseReason::InputFrameCapacity)
    );
    assert_eq!(input.input_len(), 0);
    let mut output = stream(StreamLimits {
        maximum_output_bytes: 1,
        ..LIMITS
    })?;
    push(&mut output, HANDSHAKE)?;
    assert_eq!(output.process(info(), ALL).frames, 1);
    push(&mut output, REQUEST)?;
    let report = output.process(info(), ALL);
    assert_eq!(report.frames, 0);
    assert_eq!(report.bytes_discarded, REQUEST.len());
    assert_eq!(
        output.close_reason(),
        Some(&StreamCloseReason::OutputFrameCapacity)
    );
    assert_eq!(output.phase(), Phase::AwaitRequest);
    assert_eq!(output.output_bytes(), 0);
    assert_eq!(output.input_len(), 0);
    Ok(())
}

#[test]
fn malformed_after_prior_acceptance_clears_pending_output_without_rolling_back_phase()
-> Result<(), String> {
    let mut stream = stream(LIMITS)?;
    let mut bytes = HANDSHAKE.to_vec();
    bytes.extend_from_slice(REQUEST);
    bytes.extend_from_slice(&[2, 0, 0]);
    push(&mut stream, &bytes)?;
    let report = stream.process(info(), ALL);
    assert_eq!(report.frames, 2);
    assert_eq!(report.bytes_consumed, HANDSHAKE.len() + REQUEST.len());
    assert_eq!(report.bytes_discarded, 3);
    assert_eq!(report.stop, ProcessStop::Closed);
    assert_eq!(
        stream.close_reason(),
        Some(&StreamCloseReason::Session(SessionError::UnexpectedPacket))
    );
    assert_eq!(stream.phase(), Phase::AwaitPing);
    assert_eq!(stream.queued_output_frames(), 0);
    assert_eq!(stream.retained_output_bytes(), 0);
    let mut malformed = self::stream(LIMITS)?;
    push(&mut malformed, &[0x80, 0x80, 0x80])?;
    assert_eq!(malformed.process(info(), ALL).bytes_discarded, 3);
    assert_eq!(
        malformed.close_reason(),
        Some(&StreamCloseReason::Session(SessionError::Wire(
            WireError::LimitExceeded
        )))
    );
    // Headers decode before queue checks, but framed payload errors defer while
    // no response slot exists. Previously acknowledged bytes cannot be undone.
    for (tail, expected) in [
        (&[0][..], ProcessStop::Closed),
        (&[2, 0, 0][..], ProcessStop::OutputBackpressure),
    ] {
        let mut pending = self::stream(StreamLimits {
            maximum_output_frames: 1,
            ..LIMITS
        })?;
        push(&mut pending, HANDSHAKE)?;
        pending.process(info(), ALL);
        push(&mut pending, REQUEST)?;
        pending.process(info(), ALL);
        pending.consume_output(1).map_err(show)?;
        push(&mut pending, tail)?;
        let report = pending.process(info(), ALL);
        assert_eq!(report.stop, expected);
        assert_eq!(report.frames, 0);
        if expected == ProcessStop::Closed {
            assert_eq!(report.bytes_discarded, 1);
            assert_eq!(pending.output_bytes(), 0);
            assert_eq!(
                pending.close_reason(),
                Some(&StreamCloseReason::Session(SessionError::Wire(
                    WireError::EmptyFrame
                )))
            );
        } else {
            assert_eq!(pending.close_reason(), None);
            assert_eq!(pending.input_len(), tail.len());
            let remaining = pending.output_bytes();
            pending.consume_output(remaining).map_err(show)?;
            let report = pending.process(info(), ALL);
            assert_eq!(report.stop, ProcessStop::Closed);
            assert_eq!(report.bytes_discarded, tail.len());
            assert_eq!(
                pending.close_reason(),
                Some(&StreamCloseReason::Session(SessionError::UnexpectedPacket))
            );
        }
    }
    Ok(())
}

#[test]
fn transport_abort_discards_input_and_retained_output_after_partial_ack() -> Result<(), String> {
    let mut stream = stream(LIMITS)?;
    push(&mut stream, HANDSHAKE)?;
    stream.process(info(), ALL);
    push(&mut stream, REQUEST)?;
    stream.process(info(), ALL);
    stream.consume_output(1).map_err(show)?;
    assert!(stream.output_bytes() > 0);
    assert!(stream.retained_output_bytes() > stream.output_bytes());
    push(&mut stream, &[9, 1])?;
    stream.abort_transport();
    assert_eq!(
        stream.close_reason(),
        Some(&StreamCloseReason::TransportFault)
    );
    assert_eq!(stream.input_len(), 0);
    assert_eq!(stream.queued_output_frames(), 0);
    assert_eq!(stream.output_bytes(), 0);
    assert_eq!(stream.retained_output_bytes(), 0);
    assert_eq!(stream.consume_output(0), Err(OutputConsumeError::NoOutput));
    assert_eq!(stream.push_input(PING), Err(StreamInputError::Closing));
    assert_eq!(stream.process(info(), ALL).stop, ProcessStop::Closed);
    Ok(())
}

#[test]
fn early_pong_preserves_staging_under_finite_budgets_then_discards_tail() -> Result<(), String> {
    let mut stream = stream(LIMITS)?;
    let bytes = [HANDSHAKE, PING, &[0xaa, 0xbb]].concat();
    push(&mut stream, &bytes)?;
    let report = stream.process(
        info(),
        ProcessBudget {
            maximum_frames: 1,
            maximum_frame_bytes: HANDSHAKE.len(),
        },
    );
    assert_eq!(report.frames, 1);
    assert_eq!(stream.phase(), Phase::AwaitRequest);
    assert_eq!(stream.input_len(), PING.len() + 2);
    assert_eq!(stream.output_bytes(), 0);
    for (budget, stop) in [
        (
            ProcessBudget {
                maximum_frames: 0,
                maximum_frame_bytes: 10,
            },
            ProcessStop::FrameBudget,
        ),
        (
            ProcessBudget {
                maximum_frames: 1,
                maximum_frame_bytes: 9,
            },
            ProcessStop::ByteBudget,
        ),
    ] {
        let report = stream.process(info(), budget);
        assert_eq!(report.stop, stop);
        assert_eq!(report.frames, 0);
        assert_eq!(report.bytes_consumed, 0);
        assert_eq!(report.bytes_discarded, 0);
        assert_eq!(stream.phase(), Phase::AwaitRequest);
        assert_eq!(stream.input_len(), 12);
        assert_eq!(stream.close_reason(), None);
    }
    let report = stream.process(
        info(),
        ProcessBudget {
            maximum_frames: 1,
            maximum_frame_bytes: 10,
        },
    );
    assert_eq!(report.frames, 1);
    assert_eq!(report.bytes_consumed, 10);
    assert_eq!(report.bytes_discarded, 2);
    assert_eq!(report.stop, ProcessStop::Draining);
    assert_eq!(stream.phase(), Phase::Closed);
    assert_eq!(stream.peek_output(), Some(PING));
    stream.consume_output(3).map_err(show)?;
    assert_eq!(stream.output_bytes(), 7);
    assert_eq!(stream.retained_output_bytes(), 10);
    assert_eq!(stream.process(info(), ALL).frames, 0);
    stream.consume_output(7).map_err(show)?;
    assert_eq!(stream.retained_output_bytes(), 0);
    assert_eq!(stream.process(info(), ALL).stop, ProcessStop::Closed);
    Ok(())
}

#[test]
fn early_pong_over_output_capacity_never_commits_candidate_phase() -> Result<(), String> {
    let mut stream = stream(StreamLimits {
        maximum_output_bytes: 9,
        ..LIMITS
    })?;
    push(&mut stream, &[HANDSHAKE, PING, &[0xaa]].concat())?;
    let report = stream.process(info(), ALL);
    assert_eq!(report.frames, 1);
    assert_eq!(report.bytes_consumed, HANDSHAKE.len());
    assert_eq!(report.bytes_discarded, 11);
    assert_eq!(report.stop, ProcessStop::Closed);
    assert_eq!(stream.phase(), Phase::AwaitRequest);
    assert_eq!(
        stream.close_reason(),
        Some(&StreamCloseReason::OutputFrameCapacity)
    );
    assert_eq!(stream.queued_output_frames(), 0);
    assert_eq!(stream.retained_output_bytes(), 0);
    Ok(())
}

#[test]
fn early_pong_cancellation_discards_only_owned_pending_output() -> Result<(), String> {
    let mut stream = stream(LIMITS)?;
    push(&mut stream, &[HANDSHAKE, PING].concat())?;
    assert_eq!(stream.process(info(), ALL).stop, ProcessStop::Draining);
    stream.consume_output(3).map_err(show)?;
    stream.cancel();
    assert_eq!(stream.close_reason(), Some(&StreamCloseReason::Cancelled));
    assert_eq!(stream.phase(), Phase::Closed);
    assert_eq!(stream.input_len(), 0);
    assert_eq!(stream.queued_output_frames(), 0);
    assert_eq!(stream.output_bytes(), 0);
    assert_eq!(stream.retained_output_bytes(), 0);
    assert_eq!(stream.push_input(PING), Err(StreamInputError::Closing));
    Ok(())
}
