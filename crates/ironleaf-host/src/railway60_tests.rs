#[path = "configuration_digest_guard_tests.rs"]
mod configuration_digest_guard_tests;
use super::*;
#[path = "same_exchange_plan_tests.rs"]
mod same_exchange_plan_tests;
// Original scripted diagnostics: no socket, authentication or native execution.
use crate::{candidate_bootstrap::*, gameplay_slice::*, slice::SliceHost};
use ironleaf_integration::{
    flat_initialization::FlatContext,
    section_projection::{MapLimits, ProjectionCredits, StateMapping, StateRegistryMap},
    survival_slice::initialize_survival_slice,
};
use ironleaf_java::{
    configuration::ConfigurationLimits,
    configuration_exchange::{ConfigurationExchange, ExchangeLimits},
    configuration_frame::CandidateConfigurationPayload,
    configuration_nested::{self, NestedLimits},
    driver::{BoundedTransport, CandidateTransport, ReadResult, TransportFault, WriteResult},
    gameplay::GameplayLimits,
    gameplay_inventory::InventoryLimits,
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_nbt::NbtLimits;
use ironleaf_sim::inventory::ItemId;
use ironleaf_wire::frame::{FrameLimits, encode_uncompressed};
use ironleaf_world::flat::{FlatCredits, FlatLimits, FlatSpec};
use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}

#[test]
fn framing_limit_failure_retains_popped_bootstrap_packet() -> Result<(), String> {
    let (mut connection, _) = ready()?;
    let (fence, _resolver) = host_terminal_pair();
    connection.inner.core.terminal_fence = Some(fence);
    let mut bootstrap = fixture()?;
    let packet = bootstrap.pop_output().ok_or("fixture has no packet")?;
    let id = packet.id();
    let bytes = packet.as_bytes().to_vec();
    // Fresh synthetic fixture, so stage_output itself performs the pop.
    connection.inner.bootstrap = fixture()?;
    assert!(connection.inner.staged_packet.is_none());
    assert!(matches!(
        connection.inner.stage_output_limited(0),
        Err(DiagnosticError::Budget)
    ));
    let retained = connection
        .inner
        .staged_packet
        .as_ref()
        .ok_or("packet lost")?;
    assert_eq!(retained.id(), id);
    assert_eq!(retained.as_bytes(), bytes);
    assert!(connection.inner.core.output.is_empty());
    connection.close();
    let retained = connection
        .inner
        .staged_packet
        .as_ref()
        .ok_or("packet lost on close")?;
    assert_eq!(retained.id(), id);
    assert_eq!(retained.as_bytes(), bytes);
    let (mut success, _) = ready()?;
    success.inner.bootstrap = fixture()?;
    success.inner.stage_output_limited(OUTPUT).map_err(show)?;
    assert!(success.inner.staged_packet.is_none());
    let framed = success.inner.core.output.clone();
    assert!(!framed.is_empty());
    success.inner.stage_output_limited(OUTPUT).map_err(show)?;
    assert_eq!(success.inner.core.output, framed);
    Ok(())
}

#[test]
fn invalid_outer_write_count_freezes_frame_and_blocks_model_extraction() -> Result<(), String> {
    let (mut connection, trace) = ready()?;
    let (fence, _resolver) = host_terminal_pair();
    connection.inner.core.terminal_fence = Some(fence);
    connection.inner.bootstrap = fixture()?;
    connection
        .inner
        .stage_output_limited(OUTPUT)
        .map_err(show)?;
    let frame = connection.inner.core.output.clone();
    connection
        .inner
        .core
        .transport
        .as_mut()
        .ok_or("missing scripted transport")?
        .bad_write = true;
    assert!(matches!(
        connection.poll(),
        Err(DiagnosticError::InvalidCount)
    ));
    assert!(connection.is_closed());
    assert_eq!(connection.inner.core.output, frame);
    assert_eq!(connection.inner.core.offset, 0);
    assert!(matches!(
        connection.inner.core.last_write_attempt,
        Some(WriteAttempt {
            source: WriteSource::Frame,
            outcome: WriteOutcome::Unknown,
            ..
        })
    ));
    let writes = trace.borrow().writes.len();
    assert!(connection.poll().is_err());
    assert_eq!(trace.borrow().writes.len(), writes);
    let retained = match connection.into_session_parts() {
        Err(TerminalSessionFailure::Unsettled(connection)) => connection,
        _ => return Err("unsettled frame did not retain connection".into()),
    };
    assert_eq!(retained.inner.core.output, frame);
    let detached = retained.detach_closed();
    assert_eq!(detached.output, frame);
    assert_eq!(detached.offset, 0);
    assert!(matches!(
        detached.attempt,
        Some(WriteAttempt {
            outcome: WriteOutcome::Unknown,
            ..
        })
    ));
    Ok(())
}

#[test]
fn queued_not_yet_staged_output_blocks_model_extraction() -> Result<(), String> {
    let (mut connection, _) = ready()?;
    let (fence, _resolver) = host_terminal_pair();
    connection.inner.core.terminal_fence = Some(fence);
    connection.inner.bootstrap = fixture()?;
    assert!(connection.inner.bootstrap.queued_bootstrap() > 0);
    connection.close();
    let retained = match connection.into_session_parts() {
        Err(TerminalSessionFailure::Unsettled(connection)) => connection,
        _ => return Err("queued output did not retain connection".into()),
    };
    assert!(retained.inner.bootstrap.queued_bootstrap() > 0);
    assert!(retained.inner.staged_packet.is_none());
    Ok(())
}

#[test]
fn fenced_empty_queue_cannot_release_or_extract() -> Result<(), String> {
    fn require_send<T: Send>() {}
    require_send::<HostTerminalFence>();
    require_send::<HostTerminalResolver>();
    let (mut connection, _) = ready()?;
    let (fence, resolver) = host_terminal_pair();
    connection.inner.core.terminal_fence = Some(fence);
    assert!(connection.inner.core.output.is_empty());
    assert!(connection.inner.staged_packet.is_none());
    connection.close();
    let connection = match connection.release_closed() {
        Err((connection, None)) => connection,
        _ => return Err("fenced release unexpectedly succeeded".into()),
    };
    let connection = match connection.into_session_parts() {
        Err(TerminalSessionFailure::Unsettled(connection)) => connection,
        _ => return Err("fenced model extraction unexpectedly succeeded".into()),
    };
    let retained = connection.detach_closed();
    assert!(retained.play_started());
    assert!(retained.terminal_fence.is_some());
    assert!(retained.matches_terminal_resolver(&resolver));
    let (_other_fence, other_resolver) = host_terminal_pair();
    assert!(!retained.matches_terminal_resolver(&other_resolver));
    drop(resolver);
    assert!(retained.terminal_fence.is_some());
    assert!(matches!(
        retained.into_region_parts(),
        Err(RegionPartsError::Unsupported(_))
    ));
    Ok(())
}

#[test]
fn both_fenced_constructors_install_before_connection_escapes() -> Result<(), String> {
    for guarded in [false, true] {
        let trace = Rc::new(RefCell::new(Trace::default()));
        let transport = Script {
            trace,
            input: VecDeque::new(),
            write_cap: 4096,
            bad_write: false,
        };
        let (fence, resolver) = host_terminal_pair();
        let deadline = Instant::now() + Duration::from_secs(78);
        let mut connection = if guarded {
            let plan = GuardedConfigurationPlan::new(vec![1], vec![2]).map_err(show)?;
            BoundedConnection::new_bounded_guarded_fenced(
                transport,
                exchange()?,
                fixture()?,
                deadline,
                RetainedLoginTail::new([0; 4096], 0, 0),
                Some(plan),
                fence,
            )
        } else {
            BoundedConnection::new_bounded_fenced(
                transport,
                exchange()?,
                fixture()?,
                deadline,
                RetainedLoginTail::new([0; 4096], 0, 0),
                fence,
            )
        }
        .map_err(show)?;
        assert!(connection.inner.core.terminal_fence.is_some());
        connection.close();
        let retained = match connection.close_into_session_parts() {
            Err(TerminalSessionFailure::Unsettled(connection)) => connection,
            _ => return Err("fence did not block close-then-extract".into()),
        };
        drop(resolver);
        let detached = retained.detach_closed();
        assert!(detached.terminal_fence.is_some());
    }
    Ok(())
}

#[test]
fn fenced_constructor_refusal_retains_original_host_inputs() -> Result<(), String> {
    for missing_plan in [false, true] {
        let trace = Rc::new(RefCell::new(Trace::default()));
        let transport = Script {
            trace: trace.clone(),
            input: VecDeque::new(),
            write_cap: 4096,
            bad_write: false,
        };
        let mut segment = [0u8; 4096];
        segment[..3].copy_from_slice(b"ack");
        let (fence, resolver) = host_terminal_pair();
        let deadline = if missing_plan {
            Instant::now() + Duration::from_secs(78)
        } else {
            Instant::now()
        };
        let result = BoundedConnection::new_bounded_guarded_fenced(
            transport,
            exchange()?,
            fixture()?,
            deadline,
            RetainedLoginTail::new(segment, 0, 3),
            if missing_plan {
                None
            } else {
                Some(GuardedConfigurationPlan::new(vec![1], vec![2]).map_err(show)?)
            },
            fence,
        );
        let failure = match result {
            Err(failure) => failure,
            Ok(_) => return Err("expected constructor refusal".into()),
        };
        assert!(matches!(
            failure.error(),
            DiagnosticError::InvalidDeadline | DiagnosticError::ConfigurationPlanUnavailable
        ));
        assert_eq!(trace.borrow().drops, 0);
        let retained = failure.freeze();
        assert_eq!(trace.borrow().drops, 1);
        assert!(retained.matches_terminal_resolver(&resolver));
        assert_eq!(retained.tail.slice(), Some(&b"ack"[..]));
        assert!(retained.bootstrap.queued_bootstrap() > 0);
        assert!(retained.configuration.is_initial_output_boundary());
    }
    Ok(())
}

#[test]
fn one_poll_advances_one_partial_frame_write_without_reading() -> Result<(), String> {
    let (mut connection, trace) = ready()?;
    connection.inner.bootstrap = fixture()?;
    connection
        .inner
        .stage_output_limited(OUTPUT)
        .map_err(show)?;
    let frame_len = connection.inner.core.output.len();
    assert!(frame_len > 1);
    trace.borrow_mut().write_override = Some(1);
    let (reads_before, bytes_before) = {
        let trace = trace.borrow();
        (trace.reads, trace.writes.len())
    };
    let polls_before = connection.inner.core.polls;
    assert!(matches!(connection.poll(), Ok(DiagnosticProgress::Output)));
    assert_eq!(connection.inner.core.polls, polls_before + 1);
    assert_eq!(connection.inner.core.offset, 1);
    assert_eq!(trace.borrow().reads, reads_before);
    assert_eq!(trace.borrow().writes.len(), bytes_before + 1);
    Ok(())
}

#[test]
fn partial_outer_write_then_failure_retains_confirmed_offset() -> Result<(), String> {
    let (mut connection, trace) = ready()?;
    let (fence, _resolver) = host_terminal_pair();
    connection.inner.core.terminal_fence = Some(fence);
    connection.inner.bootstrap = fixture()?;
    connection
        .inner
        .stage_output_limited(OUTPUT)
        .map_err(show)?;
    let frame = connection.inner.core.output.clone();
    trace.borrow_mut().write_override = Some(1);
    assert!(matches!(connection.poll(), Ok(DiagnosticProgress::Output)));
    assert_eq!(connection.inner.core.offset, 1);
    assert!(matches!(
        connection.inner.core.last_write_attempt,
        Some(WriteAttempt {
            source: WriteSource::Frame,
            offset: Some(0),
            outcome: WriteOutcome::Bytes(1),
            ..
        })
    ));
    connection
        .inner
        .core
        .transport
        .as_mut()
        .ok_or("missing scripted transport")?
        .bad_write = true;
    assert!(matches!(
        connection.poll(),
        Err(DiagnosticError::InvalidCount)
    ));
    assert_eq!(connection.inner.core.output, frame);
    assert_eq!(connection.inner.core.offset, 1);
    assert!(matches!(
        connection.inner.core.last_write_attempt,
        Some(WriteAttempt {
            source: WriteSource::Frame,
            offset: Some(1),
            outcome: WriteOutcome::Unknown,
            ..
        })
    ));
    Ok(())
}
fn mapping() -> GameplayMapping {
    GameplayMapping {
        default_state: BlockState(2),
        fill_state: BlockState(9),
        default_id: 0,
        fill_id: 1,
        item: ItemId(23),
        item_id: 1,
    }
}
fn limits() -> BootstrapLimits {
    BootstrapLimits {
        maximum_bytes: MAXIMUM_BOOTSTRAP_BYTES,
        chunk: crate::candidate_chunk::CandidateChunkLimits {
            maximum_output_bytes: 131072,
            maximum_cells: 98304,
            maximum_comparisons: 196608,
        },
        gameplay: GameplaySliceLimits {
            gameplay: GameplayLimits {
                maximum_payload_bytes: 64,
            },
            inventory: InventoryLimits {
                maximum_payload_bytes: 512,
            },
        },
    }
}
fn budget() -> ProjectionCredits {
    ProjectionCredits {
        cells: 98304,
        comparisons: 196608,
    }
}
fn host() -> Result<SliceHost, String> {
    let context = FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: -64,
        maximum_y: 319,
    };
    let map = StateRegistryMap::new(
        &[
            StateMapping {
                state: BlockState(2),
                external_id: 0,
            },
            StateMapping {
                state: BlockState(9),
                external_id: 1,
            },
        ],
        MapLimits { maximum_entries: 2 },
    )
    .map_err(show)?;
    let pair = initialize_survival_slice(
        FlatSpec {
            position: ChunkPos { x: 0, z: 0 },
            base_y: 0,
            height: 1,
            default_state: BlockState(2),
            fill_state: BlockState(9),
        },
        context,
        &map,
        ItemId(23),
        FlatLimits {
            maximum_cells: 256,
            maximum_entries: 264,
        },
        &mut FlatCredits {
            cells: 256,
            entries: 256,
        },
    )
    .map_err(show)?;
    SliceHost::new(pair, context, BlockState(9), ItemId(23)).map_err(show)
}
fn fixture() -> Result<CandidateBootstrap, String> {
    CandidateBootstrap::new(
        host()?
            .with_policy(SessionPolicy::Railway60)
            .map_err(show)?,
        mapping(),
        BootstrapSpec {
            player_id: 1,
            seed: 0,
            sea_level: 63,
        },
        limits(),
        &mut budget(),
    )
    .map_err(show)
}
fn alpha_fixture() -> Result<CandidateBootstrap, String> {
    CandidateBootstrap::new(
        host()?.with_policy(SessionPolicy::Alpha30).map_err(show)?,
        mapping(),
        BootstrapSpec {
            player_id: 1,
            seed: 0,
            sea_level: 63,
        },
        limits(),
        &mut budget(),
    )
    .map_err(show)
}
fn exchange_limits() -> ExchangeLimits {
    ExchangeLimits {
        frame: FrameLimits {
            maximum_body_bytes: 1024,
            maximum_length_prefix_bytes: 3,
        },
        simple: ConfigurationLimits {
            maximum_payload_bytes: 1024,
            maximum_rest_bytes: 1024,
            maximum_cookie_bytes: 512,
            maximum_list_entries: 64,
        },
        nested: NestedLimits {
            maximum_payload_bytes: 1024,
            maximum_entries: 64,
            maximum_text_bytes: 512,
            maximum_nbt_bytes: 512,
            maximum_nbt_nodes: 64,
            maximum_work_units: 100000,
            nbt: NbtLimits {
                maximum_bytes: 512,
                maximum_depth: 8,
                maximum_tags: 64,
                maximum_collection_length: 64,
                maximum_string_bytes: 256,
            },
        },
        maximum_plan_frames: 32,
        maximum_queued_bytes: 1024,
        maximum_inbound_frames: 64,
        maximum_validation_work: 1_048_576,
    }
}

fn exchange() -> Result<ConfigurationExchange, String> {
    let packet = configuration_nested::decode_clientbound(
        7,
        &[1, b'r', 1, 1, b'a', 1, 10, 0],
        exchange_limits().nested,
    )
    .map_err(show)?;
    ConfigurationExchange::new(
        &[CandidateConfigurationPayload::Nested(packet)],
        exchange_limits(),
    )
    .map_err(show)
}
#[derive(Default)]
struct Trace {
    shutdown_stages: usize,
    shutdown_suffix: Vec<u8>,
    injected: VecDeque<Vec<u8>>,
    write_override: Option<usize>,
    reads: usize,
    writes: Vec<u8>,
    drops: usize,
    play: usize,
    actions: usize,
    refuse_play: bool,
    refuse_action: bool,
    eof_when_idle: bool,
}
struct Script {
    trace: Rc<RefCell<Trace>>,
    input: VecDeque<Vec<u8>>,
    write_cap: usize,
    bad_write: bool,
}
impl Drop for Script {
    fn drop(&mut self) {
        self.trace.borrow_mut().drops += 1;
    }
}
impl CandidateTransport for Script {
    fn read(&mut self, d: &mut [u8]) -> Result<ReadResult, TransportFault> {
        self.trace.borrow_mut().reads += 1;
        let Some(mut bytes) = self
            .input
            .pop_front()
            .or_else(|| self.trace.borrow_mut().injected.pop_front())
        else {
            return Ok(if self.trace.borrow().eof_when_idle {
                ReadResult::Eof
            } else {
                ReadResult::Pending
            });
        };
        let n = d.len().min(bytes.len());
        d[..n].copy_from_slice(&bytes[..n]);
        bytes.drain(..n);
        if !bytes.is_empty() {
            self.input.push_front(bytes);
        }
        Ok(ReadResult::Bytes(n))
    }
    fn write(&mut self, s: &[u8]) -> Result<WriteResult, TransportFault> {
        if self.bad_write {
            return Ok(WriteResult::Bytes(s.len() + 1));
        }
        if self.write_cap == 0 {
            return Ok(WriteResult::Pending);
        }
        let n = s
            .len()
            .min(self.trace.borrow().write_override.unwrap_or(self.write_cap));
        if n == 0 {
            return Ok(WriteResult::Pending);
        }
        self.trace.borrow_mut().writes.extend_from_slice(&s[..n]);
        Ok(WriteResult::Bytes(n))
    }
}
impl BoundedTransport for Script {
    fn stage_shutdown(&mut self, frame: &[u8]) -> Result<(), TransportFault> {
        let mut trace = self.trace.borrow_mut();
        trace.shutdown_stages += 1;
        trace.shutdown_suffix = frame.to_vec();
        Ok(())
    }
    fn write_shutdown(&mut self, source: &[u8]) -> Result<WriteResult, TransportFault> {
        if self.trace.borrow().shutdown_suffix != source {
            return Err(TransportFault);
        }
        let result = CandidateTransport::write(self, source)?;
        if let WriteResult::Bytes(n) = result
            && n <= source.len()
        {
            self.trace.borrow_mut().shutdown_suffix.drain(..n);
        }
        Ok(result)
    }
    fn begin_play(&mut self) -> Result<(), TransportFault> {
        let mut trace = self.trace.borrow_mut();
        trace.play += 1;
        if trace.refuse_play {
            return Err(TransportFault);
        }
        Ok(())
    }
    fn before_action(&mut self) -> Result<(), TransportFault> {
        let mut trace = self.trace.borrow_mut();
        trace.actions += 1;
        if trace.refuse_action {
            return Err(TransportFault);
        }
        Ok(())
    }
}
fn bounded_owner(
    incoming: Vec<u8>,
    deadline: Instant,
) -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let trace = Rc::new(RefCell::new(Trace::default()));
    let transport = Script {
        trace: trace.clone(),
        input: vec![vec![2, 7, 0], vec![1, 3], incoming].into(),
        write_cap: 4096,
        bad_write: false,
    };
    Ok((
        BoundedConnection::new_bounded(transport, exchange()?, fixture()?, deadline)
            .map_err(show)?,
        trace,
    ))
}
fn alpha_owner(deadline: Instant) -> Result<BoundedConnection<Script>, String> {
    let trace = Rc::new(RefCell::new(Trace::default()));
    let transport = Script {
        trace,
        input: VecDeque::new(),
        write_cap: 4096,
        bad_write: false,
    };
    BoundedConnection::new_bounded(transport, exchange()?, alpha_fixture()?, deadline).map_err(show)
}

#[test]
fn alpha30_connection_enforces_preplay_play_and_terminal_deadlines() -> Result<(), String> {
    let started = Instant::now();
    let deadline = started + Duration::from_secs(1830);
    let mut c = alpha_owner(deadline)?;
    assert_eq!(c.inner.active_deadline(), started + Duration::from_secs(15));
    assert_eq!(
        c.inner.core.play_work_deadline,
        deadline - Duration::from_secs(15)
    );
    let before = Instant::now();
    c.inner.enter_play().map_err(show)?;
    let after = Instant::now();
    assert!(c.inner.core.play_work_deadline >= before + Duration::from_secs(1800));
    assert!(c.inner.core.play_work_deadline <= after + Duration::from_secs(1800));
    assert!(c.inner.core.rate.is_some());
    c.poll_quiesce().map_err(show)?;
    assert_eq!(c.inner.active_deadline(), deadline);
    Ok(())
}
#[test]
fn alpha30_connection_retains_burst_rate_limit() -> Result<(), String> {
    let mut c = alpha_owner(Instant::now() + Duration::from_secs(1830))?;
    c.inner.enter_play().map_err(show)?;
    c.inner.core.rate = Some(FrameRate::new(0));
    let rate = c.inner.core.rate.as_mut().ok_or("missing rate")?;
    for _ in 0..200 {
        assert!(rate.admit(0));
    }
    assert!(!rate.admit(0));
    assert!(rate.admit(10_000_000));
    Ok(())
}
fn controls_and_actions(actions: usize) -> Result<Vec<u8>, String> {
    let frame = FrameLimits {
        maximum_body_bytes: 4096,
        maximum_length_prefix_bytes: 5,
    };
    let mut incoming = encode_uncompressed(0x0b, &1_f32.to_be_bytes(), frame).map_err(show)?;
    incoming.extend(encode_uncompressed(0x2c, &[], frame).map_err(show)?);
    let ack = ironleaf_java::teleport::encode_accept(
        ironleaf_java::teleport::TeleportAccept {
            id: 1,
            position: [8.0, 1.0, 8.0],
            yaw: 0.0,
            pitch: 0.0,
        },
        ironleaf_java::teleport::TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    incoming.extend(encode_uncompressed(0, ack.as_bytes(), frame).map_err(show)?);
    for action in 1..=actions {
        let movement =
            ironleaf_java::gameplay::ServerboundGameplay::Move(ironleaf_java::gameplay::Movement {
                position: Some([8.0 + action as f64 / 100.0, 1.0, 8.0]),
                rotation: None,
                flags: 0,
            });
        let payload = ironleaf_java::gameplay::encode_serverbound(
            &movement,
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
        incoming
            .extend(encode_uncompressed(movement.id(), payload.as_bytes(), frame).map_err(show)?);
    }
    Ok(incoming)
}

fn ready() -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    ready_with_clock(None)
}

fn virtual_ready() -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    ready_with_clock(Some(0))
}

fn ready_with_clock(
    initial_ns: Option<u64>,
) -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let (mut c, t) = bounded_owner(
        controls_and_actions(0)?,
        Instant::now() + Duration::from_secs(78),
    )?;
    // The first poll records time for keepalives and rate limits. A virtual
    // first tick must use that same clock even if setup took longer than a tick.
    c.inner.core.clock_override = initial_ns;
    for _ in 0..512 {
        c.poll().map_err(show)?;
        if c.observation().play_started {
            break;
        }
    }
    assert!(c.observation().play_started);
    assert!(c.observation().ready_for_actions);
    Ok((c, t))
}
fn set_time(c: &mut BoundedConnection<Script>, ns: u64) {
    assert!(c.inner.core.clock_override.is_some_and(|last| last <= ns));
    c.inner.core.clock_override = Some(ns);
}

fn tick_frame() -> Vec<u8> {
    vec![1, 0x0d]
}
#[test]
fn railway_virtual_sixty_seconds_movement_ticks_and_keepalive() -> Result<(), String> {
    let (mut c, t) = virtual_ready()?;
    let mut replies = 0_u8;
    for tick in 1..=1200_u64 {
        let now = tick * 50_000_000;
        set_time(&mut c, now);
        c.tick().map_err(show)?; // Trusted 50ms scheduler step, never client TickEnd credit.
        let mut incoming = tick_frame();
        let movement =
            ironleaf_java::gameplay::ServerboundGameplay::Move(ironleaf_java::gameplay::Movement {
                position: Some([8.0 + (tick % 2) as f64 * 0.01, 1.0, 8.0]),
                rotation: None,
                flags: 0,
            });
        let body = ironleaf_java::gameplay::encode_serverbound(
            &movement,
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
        incoming.extend(
            encode_uncompressed(
                movement.id(),
                body.as_bytes(),
                FrameLimits {
                    maximum_body_bytes: 4096,
                    maximum_length_prefix_bytes: 5,
                },
            )
            .map_err(show)?,
        );
        t.borrow_mut().injected.push_back(incoming);
        for _ in 0..8 {
            c.poll().map_err(show)?;
            let issued = c.inner.core.control.issued();
            if issued > replies && c.inner.core.control.output().is_none() {
                t.borrow_mut().injected.push_back(
                    encode_uncompressed(
                        0x1c,
                        &i64::from(issued).to_be_bytes(),
                        FrameLimits {
                            maximum_body_bytes: 4096,
                            maximum_length_prefix_bytes: 5,
                        },
                    )
                    .map_err(show)?,
                );
                replies = issued;
            }
        }
    }
    assert_eq!(replies, 6);
    assert_eq!(c.inner.core.control.accepted(), 6);
    assert!(c.observation().actions >= 2400);
    assert!(c.bootstrap().gameplay().accepted_inputs() >= 1200);
    assert!(c.bootstrap().gameplay().host().accepted_actions() >= 1200);
    assert!(!c.is_closed());
    assert!(c.inner.core.polls < 16384);
    c.close();
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}
#[test]
fn railway_rate_burst_cap_preserves_model_on_refused_frame() -> Result<(), String> {
    let (mut c, t) = virtual_ready()?;
    c.inner.core.rate = Some(FrameRate::new(0));
    for _ in 0..200 {
        c.inner.core.input.extend(tick_frame());
        c.inner.dispatch().map_err(show)?;
    }
    let before = (
        c.bootstrap().gameplay().host().position(),
        c.bootstrap().gameplay().host().editor().revision(),
        c.bootstrap().gameplay().accepted_inputs(),
    );
    c.inner.core.input.extend(tick_frame());
    assert!(matches!(c.inner.dispatch(), Err(DiagnosticError::Budget)));
    assert_eq!(c.inner.core.budget, Some(DiagnosticBudget::FrameRate));
    assert_eq!(
        before,
        (
            c.bootstrap().gameplay().host().position(),
            c.bootstrap().gameplay().host().editor().revision(),
            c.bootstrap().gameplay().accepted_inputs()
        )
    );
    c.close();
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}
#[test]
fn railway_probe_fairness_rejects_preexisting_reply_and_preserves_partial_output()
-> Result<(), String> {
    let (mut c, t) = virtual_ready()?;
    set_time(&mut c, 6_000_000_000);
    c.inner.core.input.extend(tick_frame());
    c.inner.core.input.extend(
        encode_uncompressed(
            0x1c,
            &1_i64.to_be_bytes(),
            FrameLimits {
                maximum_body_bytes: 4096,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(show)?,
    );
    t.borrow_mut().write_override = Some(1);
    c.poll().map_err(show)?;
    assert_eq!(c.inner.core.control.issued(), 1);
    assert!(c.inner.core.control.output().is_some());
    let mut early = false;
    for _ in 0..64 {
        match c.poll() {
            Err(DiagnosticError::EarlyControl) => {
                early = true;
                break;
            }
            Ok(_) => {}
            Err(e) => return Err(show(e)),
        }
    }
    assert!(early);
    assert!(c.is_closed());
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}
#[test]
fn railway_precommit_io_reserve_and_absolute_loading_deadline() -> Result<(), String> {
    let (mut c, _) = ready()?;
    c.inner.core.bytes = SessionPolicy::Railway60.io_bytes() - 4095;
    let before = (
        c.bootstrap().gameplay().host().position(),
        c.bootstrap().gameplay().host().editor().revision(),
        c.bootstrap().gameplay().accepted_inputs(),
    );
    c.inner.core.input.extend(tick_frame());
    assert!(matches!(c.inner.dispatch(), Err(DiagnosticError::Budget)));
    assert_eq!(
        before,
        (
            c.bootstrap().gameplay().host().position(),
            c.bootstrap().gameplay().host().editor().revision(),
            c.bootstrap().gameplay().accepted_inputs()
        )
    );
    let (mut late, _) = bounded_owner(Vec::new(), Instant::now() + Duration::from_secs(62))?;
    assert!(matches!(late.poll(), Err(DiagnosticError::Expired)));
    assert!(late.is_closed());
    Ok(())
}

#[test]
fn railway_driver_exact_caps_and_output_preflight_before_placement() -> Result<(), String> {
    for which in 0..4 {
        let (mut c, t) = ready()?;
        match which {
            0 => c.inner.core.frames = 8192,
            1 => c.inner.core.polls = 16384,
            2 => c.inner.core.bytes = 16 * 1024 * 1024,
            _ => c.inner.core.actions = 8192,
        }
        if which == 3 {
            c.inner.core.input.extend(tick_frame());
        }
        assert!(matches!(c.poll(), Err(DiagnosticError::Budget)));
        assert!(c.is_closed());
        assert_eq!(t.borrow().drops, 1);
    }
    let value = ironleaf_java::gameplay::ServerboundGameplay::UseItemOn(
        ironleaf_java::gameplay::UseItemOn {
            hand: 0,
            packed_position: ironleaf_java::packed_position::pack(9, 0, 8).map_err(show)?,
            face: 1,
            relative_hit: [0.5; 3],
            inside: false,
            world_border_hit: false,
            sequence: 1,
        },
    );
    let body = ironleaf_java::gameplay::encode_serverbound(
        &value,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    for native_refusal in [false, true] {
        let (mut c, t) = ready()?;
        let before = c
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .capture_projection_source(4096)
            .map_err(show)?;
        let inventory = c
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()
            .to_vec();
        let revision = c
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .revision;
        if native_refusal {
            t.borrow_mut().refuse_action = true;
        } else {
            c.inner.core.bytes = 16 * 1024 * 1024 - 4095;
        }
        c.inner.core.input.extend(
            encode_uncompressed(
                value.id(),
                body.as_bytes(),
                FrameLimits {
                    maximum_body_bytes: 4096,
                    maximum_length_prefix_bytes: 5,
                },
            )
            .map_err(show)?,
        );
        assert!(matches!(c.inner.dispatch(), Err(DiagnosticError::Budget)));
        assert_eq!(
            c.bootstrap()
                .gameplay()
                .host()
                .editor()
                .capture_projection_source(4096)
                .map_err(show)?,
            before
        );
        assert_eq!(
            c.bootstrap()
                .gameplay()
                .host()
                .actor()
                .map_err(show)?
                .inventory
                .slots(),
            inventory
        );
        assert_eq!(
            c.bootstrap()
                .gameplay()
                .host()
                .actor()
                .map_err(show)?
                .revision,
            revision
        );
        assert_eq!(c.bootstrap().gameplay().pending_ack(), None);
    }
    Ok(())
}
#[test]
fn railway_gameplay_input_allowance_extends_without_counter_reset() -> Result<(), String> {
    let (mut c, _) = ready()?;
    let value =
        ironleaf_java::gameplay::ServerboundGameplay::Move(ironleaf_java::gameplay::Movement {
            position: Some([8.0, 1.0, 8.0]),
            rotation: None,
            flags: 0,
        });
    let body = ironleaf_java::gameplay::encode_serverbound(
        &value,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    let initial = c.bootstrap().gameplay().accepted_inputs();
    for _ in initial..8192 {
        c.inner
            .bootstrap
            .trusted_payload(value.id(), body.as_bytes())
            .map_err(show)?;
    }
    assert_eq!(c.bootstrap().gameplay().accepted_inputs(), 8192);
    let before = c.bootstrap().gameplay().host().position();
    assert!(
        c.inner
            .bootstrap
            .trusted_payload(value.id(), body.as_bytes())
            .is_err()
    );
    assert_eq!(c.bootstrap().gameplay().accepted_inputs(), 8192);
    assert_eq!(c.bootstrap().gameplay().host().position(), before);
    Ok(())
}

#[test]
fn railway_shutdown_above_old_byte_limit_and_exact_new_boundary() -> Result<(), String> {
    let body = ironleaf_java::play_disconnect::encode_literal("Test finished").map_err(show)?;
    let frame = encode_uncompressed(
        ironleaf_java::play_disconnect::PACKET_ID,
        &body,
        FrameLimits {
            maximum_body_bytes: 511,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(show)?;
    for bytes in [
        2 * 1024 * 1024 + 1,
        16 * 1024 * 1024 - frame.len(),
        16 * 1024 * 1024 - frame.len() + 1,
    ] {
        let (mut c, t) = ready()?;
        for _ in 0..128 {
            if matches!(
                c.poll_quiesce().map_err(show)?,
                DiagnosticProgress::Quiesced
            ) {
                break;
            }
        }
        c.inner.core.bytes = bytes;
        t.borrow_mut().write_override = Some(1);
        if bytes + frame.len() > 16 * 1024 * 1024 {
            assert!(matches!(
                c.poll_shutdown_frame(&frame),
                Err(DiagnosticError::Budget)
            ));
            assert_eq!(t.borrow().shutdown_stages, 0);
        } else {
            let mut done = false;
            for _ in 0..512 {
                if c.poll_shutdown_frame(&frame).map_err(show)? {
                    done = true;
                    break;
                }
            }
            assert!(done);
            assert_eq!(t.borrow().shutdown_stages, 1);
            assert_eq!(c.inner.core.bytes, bytes + frame.len());
        }
        assert!(c.is_closed());
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}

#[test]
fn partial_shutdown_then_invalid_count_retains_frame_and_unknown() -> Result<(), String> {
    let body = ironleaf_java::play_disconnect::encode_literal("Test finished").map_err(show)?;
    let frame = encode_uncompressed(
        ironleaf_java::play_disconnect::PACKET_ID,
        &body,
        FrameLimits {
            maximum_body_bytes: 511,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(show)?;
    let (mut connection, trace) = ready()?;
    let (fence, _resolver) = host_terminal_pair();
    connection.inner.core.terminal_fence = Some(fence);
    for _ in 0..128 {
        if matches!(
            connection.poll_quiesce().map_err(show)?,
            DiagnosticProgress::Quiesced
        ) {
            break;
        }
    }
    trace.borrow_mut().write_override = Some(1);
    assert!(!connection.poll_shutdown_frame(&frame).map_err(show)?);
    assert_eq!(connection.inner.core.shutdown_offset, 1);
    connection
        .inner
        .core
        .transport
        .as_mut()
        .ok_or("missing scripted transport")?
        .bad_write = true;
    assert!(matches!(
        connection.poll_shutdown_frame(&frame),
        Err(DiagnosticError::InvalidCount)
    ));
    assert!(connection.is_closed());
    assert_eq!(connection.inner.core.shutdown, frame);
    assert_eq!(connection.inner.core.shutdown_offset, 1);
    assert!(matches!(
        connection.inner.core.last_write_attempt,
        Some(WriteAttempt {
            source: WriteSource::Shutdown,
            offset: Some(1),
            outcome: WriteOutcome::Unknown,
            ..
        })
    ));
    assert!(connection.poll_shutdown_frame(&frame).is_err());
    Ok(())
}

#[test]
#[ignore = "explicit bounded 60-second wall-clock qualification under worker resource limits"]
fn railway_real_sixty_seconds_supported_actions_and_graceful_deadline() -> Result<(), String> {
    use ironleaf_java::gameplay::{Movement, PlayerAction, ServerboundGameplay, UseItemOn};
    let (mut c, t) = ready()?;
    let started = Instant::now();
    let work_end = c.work_deadline();
    let mut replies = 0_u8;
    let frame_limits = FrameLimits {
        maximum_body_bytes: 4096,
        maximum_length_prefix_bytes: 5,
    };
    for tick in 1..=1200_u64 {
        let due = started + Duration::from_millis(tick * 50);
        if due + Duration::from_millis(50) >= work_end {
            break;
        }
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        let mut incoming = tick_frame();
        let movement = ServerboundGameplay::Move(Movement {
            position: Some([8.0 + (tick % 2) as f64 * 0.01, 1.0, 8.0]),
            rotation: None,
            flags: 0,
        });
        let body = ironleaf_java::gameplay::encode_serverbound(
            &movement,
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
        incoming.extend(
            encode_uncompressed(movement.id(), body.as_bytes(), frame_limits).map_err(show)?,
        );
        let action = match tick {
            200 => Some(ServerboundGameplay::UseItemOn(UseItemOn {
                hand: 0,
                packed_position: ironleaf_java::packed_position::pack(9, 0, 8).map_err(show)?,
                face: 1,
                relative_hit: [0.5; 3],
                inside: false,
                world_border_hit: false,
                sequence: 1,
            })),
            400 | 401 => Some(ServerboundGameplay::Action(PlayerAction {
                action: if tick == 400 { 0 } else { 3 },
                packed_position: ironleaf_java::packed_position::pack(9, 1, 8).map_err(show)?,
                face: 1,
                sequence: if tick == 400 { 2 } else { 3 },
            })),
            _ => None,
        };
        if let Some(action) = action {
            let body = ironleaf_java::gameplay::encode_serverbound(
                &action,
                GameplayLimits {
                    maximum_payload_bytes: 64,
                },
            )
            .map_err(show)?;
            incoming.extend(
                encode_uncompressed(action.id(), body.as_bytes(), frame_limits).map_err(show)?,
            );
        }
        t.borrow_mut().injected.push_back(incoming);
        for _ in 0..8 {
            c.poll().map_err(show)?;
            let issued = c.inner.core.control.issued();
            if issued > replies && c.inner.core.control.output().is_none() {
                t.borrow_mut().injected.push_back(
                    encode_uncompressed(0x1c, &i64::from(issued).to_be_bytes(), frame_limits)
                        .map_err(show)?,
                );
                replies = issued;
            }
        }
        if c.bootstrap().queued_bootstrap() == 0
            && c.bootstrap().gameplay().queued_outputs() == 0
            && c.inner.core.output.is_empty()
        {
            c.tick().map_err(show)?;
        }
        if tick == 200 || tick == 401 {
            let expected = if tick == 200 {
                BlockState(9)
            } else {
                BlockState(2)
            };
            assert_eq!(
                c.bootstrap()
                    .gameplay()
                    .host()
                    .editor()
                    .block(ironleaf_model::BlockPos { x: 9, y: 1, z: 8 })
                    .map_err(show)?,
                expected
            );
        }
    }
    assert!(c.observation().actions > 2300);
    assert_eq!(replies, 6);
    assert_eq!(c.inner.core.control.accepted(), 6);
    assert_eq!(
        c.bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()[0]
            .ok_or("stack")?
            .count(),
        7
    );
    std::thread::sleep(work_end.saturating_duration_since(Instant::now()));
    assert!(Instant::now() >= work_end);
    for _ in 0..128 {
        if matches!(
            c.poll_quiesce().map_err(show)?,
            DiagnosticProgress::Quiesced
        ) {
            break;
        }
    }
    let body = ironleaf_java::play_disconnect::encode_literal("Private playtest finished")
        .map_err(show)?;
    let frame = encode_uncompressed(
        ironleaf_java::play_disconnect::PACKET_ID,
        &body,
        frame_limits,
    )
    .map_err(show)?;
    assert!(c.poll_shutdown_frame(&frame).map_err(show)?);
    assert!(c.is_closed());
    assert_eq!(t.borrow().drops, 1);
    assert!(started.elapsed() >= Duration::from_secs(59));
    Ok(())
}

#[test]
fn railway_work_expiry_refuses_input_but_terminal_drain_uses_original_whole_deadline()
-> Result<(), String> {
    let (mut c, t) = ready()?;
    c.inner.core.play_work_deadline = Instant::now();
    assert!(matches!(c.poll(), Err(DiagnosticError::Expired)));
    assert_eq!(t.borrow().drops, 1);
    let (mut c, t) = ready()?;
    c.inner.core.play_work_deadline = Instant::now();
    for _ in 0..128 {
        if matches!(
            c.poll_quiesce().map_err(show)?,
            DiagnosticProgress::Quiesced
        ) {
            break;
        }
    }
    let before = t.borrow().writes.len();
    c.inner.core.deadline = Instant::now();
    assert!(matches!(
        c.poll_shutdown_frame(&[1, 0x20]),
        Err(DiagnosticError::Expired)
    ));
    assert_eq!(t.borrow().writes.len(), before);
    assert!(c.is_closed());
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}

#[test]
fn railway_player_input_after_fifty_four_controls_allows_following_movement() -> Result<(), String>
{
    let (mut c, t) = ready()?;
    let work_deadline = c.inner.core.play_work_deadline;
    let whole_deadline = c.inner.core.deadline;
    let mut incoming = tick_frame().repeat(54);
    incoming.extend([2, 0x2b, 0x7f]); // Original fixture: all seven advisory flags.
    t.borrow_mut().injected.push_back(incoming);
    for _ in 0..160 {
        c.poll().map_err(show)?;
        if c.observation().actions == 55 {
            break;
        }
    }
    assert!(c.observation().ready_for_actions);
    assert!(c.bootstrap().loaded());
    assert_eq!(c.observation().actions, 55);
    assert_eq!(t.borrow().actions, 55);
    assert_eq!(c.bootstrap().gameplay().accepted_inputs(), 2); // Teleport only.
    assert_eq!(c.bootstrap().gameplay().host().position(), [8.0, 1.0, 8.0]);
    assert_eq!(c.inner.core.play_work_deadline, work_deadline);
    assert_eq!(c.inner.core.deadline, whole_deadline);
    let controls = controls_and_actions(0)?.len();
    t.borrow_mut()
        .injected
        .push_back(controls_and_actions(1)?[controls..].to_vec());
    for _ in 0..32 {
        c.poll().map_err(show)?;
    }
    assert_eq!(c.observation().actions, 56);
    assert_eq!(c.bootstrap().gameplay().host().position(), [8.01, 1.0, 8.0]);
    assert!(!c.is_closed());
    c.close();
    assert_eq!(t.borrow().drops, 1);
    Ok(())
}

#[test]
fn railway_player_input_preserves_rate_and_envelope_refusal() -> Result<(), String> {
    for envelope in [false, true] {
        let (mut c, t) = virtual_ready()?;
        c.inner.core.rate = Some(FrameRate::new(0));
        if envelope {
            c.inner.core.actions = 8191;
        }
        let count = if envelope { 1 } else { 200 };
        for _ in 0..count {
            c.inner.core.input.extend([2, 0x2b, 1]);
            c.inner.dispatch().map_err(show)?;
        }
        c.inner.core.input.extend([2, 0x2b, 1]);
        assert!(matches!(c.inner.dispatch(), Err(DiagnosticError::Budget)));
        assert_eq!(
            c.diagnostics().budget,
            Some(if envelope {
                DiagnosticBudget::PlayEnvelopes
            } else {
                DiagnosticBudget::FrameRate
            })
        );
        assert_eq!(c.observation().actions, if envelope { 8192 } else { 200 });
        assert_eq!(t.borrow().actions, count);
        assert_eq!(c.bootstrap().gameplay().accepted_inputs(), 1 + count as u32);
        assert_eq!(c.bootstrap().gameplay().host().position(), [8.0, 1.0, 8.0]);
        c.close();
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}

#[path = "playtest_flow_tests.rs"]
mod playtest_flow_tests;

#[path = "action_custody_tests.rs"]
mod action_custody_tests;
