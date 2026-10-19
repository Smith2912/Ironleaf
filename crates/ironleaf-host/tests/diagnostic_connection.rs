//! Original scripted diagnostics: no socket, authentication or native execution.
use ironleaf_host::{
    candidate_bootstrap::*,
    diagnostic_connection::*,
    gameplay_slice::*,
    slice::{NetworkRefusal, SliceHost},
};
use ironleaf_integration::{
    flat_initialization::FlatContext,
    section_projection::{MapLimits, ProjectionCredits, StateMapping, StateRegistryMap},
    survival_slice::initialize_survival_slice,
};
use ironleaf_java::{
    configuration::{self, ClientInformation, ConfigurationLimits, ServerboundConfiguration},
    configuration_exchange::{ConfigurationExchange, ExchangeLimits, ExchangePhase},
    configuration_frame::CandidateConfigurationPayload,
    configuration_nested::{self, NestedLimits},
    driver::{BoundedTransport, CandidateTransport, ReadResult, TransportFault, WriteResult},
    gameplay::GameplayLimits,
    gameplay_inventory::InventoryLimits,
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_nbt::NbtLimits;
use ironleaf_sim::inventory::ItemId;
use ironleaf_wire::frame::{FrameLimits, decode_uncompressed, encode_uncompressed};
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
        chunk: ironleaf_host::candidate_chunk::CandidateChunkLimits {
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
        host()?,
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
fn owner(
    input: Vec<Vec<u8>>,
    cap: usize,
    bad: bool,
) -> Result<(DiagnosticConnection<Script>, Rc<RefCell<Trace>>), String> {
    let trace = Rc::new(RefCell::new(Trace::default()));
    let script = Script {
        trace: trace.clone(),
        input: input.into(),
        write_cap: cap,
        bad_write: bad,
    };
    let owner = DiagnosticConnection::new_diagnostic(
        script,
        exchange()?,
        fixture()?,
        Instant::now() + Duration::from_secs(10),
    )
    .map_err(show)?;
    Ok((owner, trace))
}
#[test]
fn partial_writes_guard_configuration_ack_and_bootstrap_on_same_input() -> Result<(), String> {
    let (mut owner, trace) = owner(vec![vec![2], vec![7, 0], vec![1, 3]], 3, false)?;
    assert_eq!(
        owner.network_input(&[1, 3]),
        Err(NetworkRefusal::AuthenticationUnavailable)
    );
    owner.poll().map_err(show)?;
    assert_eq!(trace.borrow().reads, 0);
    assert_eq!(trace.borrow().writes.as_slice(), &[2, 15, 0]);
    owner.poll().map_err(show)?; // incomplete selected-packs reply
    assert_eq!(owner.configuration_phase(), ExchangePhase::AwaitKnownPacks);
    owner.poll().map_err(show)?; // reply accepted; no early finish ACK permitted
    assert_eq!(
        owner.configuration_phase(),
        ExchangePhase::SendingDataAndFinish
    );
    for _ in 0..4 {
        owner.poll().map_err(show)?;
    }
    assert_eq!(owner.configuration_phase(), ExchangePhase::AwaitFinishAck);
    assert_eq!(owner.bootstrap().queued_bootstrap(), 24);
    owner.poll().map_err(show)?;
    assert_eq!(
        owner.configuration_phase(),
        ExchangePhase::CandidateComplete
    );
    // Begin the private bootstrap drain; retained partial output suppresses reads.
    for _ in 0..3 {
        owner.poll().map_err(show)?;
    }
    assert_eq!(trace.borrow().reads, 3);
    assert!(!owner.bootstrap().ready_for_actions());
    Ok(())
}
#[test]
fn full_drain_loading_and_teleport_gates_route_actual_model() -> Result<(), String> {
    let frame = FrameLimits {
        maximum_body_bytes: 4096,
        maximum_length_prefix_bytes: 5,
    };
    let mut incoming = Vec::new();
    incoming.extend(encode_uncompressed(0x0b, &1_f32.to_be_bytes(), frame).map_err(show)?);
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
    let movement =
        ironleaf_java::gameplay::ServerboundGameplay::Move(ironleaf_java::gameplay::Movement {
            position: Some([8.25, 1.0, 8.0]),
            rotation: None,
            flags: 0,
        });
    let move_bytes = ironleaf_java::gameplay::encode_serverbound(
        &movement,
        ironleaf_java::gameplay::GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    incoming
        .extend(encode_uncompressed(movement.id(), move_bytes.as_bytes(), frame).map_err(show)?);
    let (mut owner, trace) = owner(vec![vec![2, 7, 0], vec![1, 3], incoming], 4096, false)?;
    for _ in 0..100 {
        owner.poll().map_err(show)?;
        if trace.borrow().reads >= 4 {
            break;
        }
    }
    assert_eq!(
        owner.configuration_phase(),
        ExchangePhase::CandidateComplete
    );
    assert_eq!(owner.bootstrap().queued_bootstrap(), 0);
    assert!(owner.bootstrap().ready_for_actions());
    assert_eq!(
        owner.bootstrap().gameplay().host().position(),
        [8.25, 1.0, 8.0]
    );
    let bytes = trace.borrow().writes.clone();
    let mut rest = &bytes[15..]; // offer3 + registry10 + finish2
    let mut ids = Vec::new();
    while !rest.is_empty() {
        let p = decode_uncompressed(
            rest,
            FrameLimits {
                maximum_body_bytes: 262144,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(show)?
        .ok_or("frame")?;
        ids.push(p.id);
        rest = &rest[p.consumed..];
    }
    assert_eq!(ids.len(), 24);
    assert_eq!(ids[0], 0x32);
    assert_eq!(ids[23], 0x0b);
    assert!(owner.tick().map_err(show)?);
    Ok(())
}
#[test]
fn invalid_count_drops_transport_and_pending_output_never_reads() -> Result<(), String> {
    let (mut pending, trace) = owner(vec![vec![1, 3]], 0, false)?;
    assert_eq!(pending.poll().map_err(show)?, DiagnosticProgress::Pending);
    assert_eq!(trace.borrow().reads, 0);
    pending.close();
    assert_eq!(trace.borrow().drops, 1);
    assert!(matches!(pending.poll(), Err(DiagnosticError::Closed)));
    let (mut bad, trace) = owner(vec![], 4096, true)?;
    assert!(matches!(bad.poll(), Err(DiagnosticError::InvalidCount)));
    assert!(bad.is_closed());
    assert_eq!(trace.borrow().drops, 1);
    assert_eq!(bad.configuration_phase(), ExchangePhase::SendingOffer);
    let (mut early, _) = owner(vec![vec![2, 7, 0, 1, 3]], 4096, false)?;
    early.poll().map_err(show)?;
    assert_eq!(early.poll().map_err(show)?, DiagnosticProgress::Input);
    assert!(matches!(
        early.poll(),
        Err(DiagnosticError::Configuration(
            ironleaf_java::configuration_exchange::ExchangeError::UnexpectedPacket
        ))
    ));
    assert!(early.is_closed());
    assert_eq!(early.bootstrap().queued_bootstrap(), 24);
    Ok(())
}

#[test]
fn a_partly_drained_offer_cannot_be_reattached_to_another_transport() -> Result<(), String> {
    let mut configuration = exchange()?;
    assert!(configuration.is_initial_output_boundary());
    configuration.consume_written(1).map_err(show)?;
    assert_eq!(configuration.phase(), ExchangePhase::SendingOffer);
    assert_eq!(configuration.accepted_frames(), 0);
    assert!(!configuration.is_initial_output_boundary());
    let trace = Rc::new(RefCell::new(Trace::default()));
    let script = Script {
        trace: trace.clone(),
        input: VecDeque::new(),
        write_cap: 4096,
        bad_write: false,
    };
    let result = DiagnosticConnection::new_diagnostic(
        script,
        configuration,
        fixture()?,
        Instant::now() + Duration::from_secs(10),
    );
    assert!(matches!(result, Err(DiagnosticError::InvalidInitialState)));
    let trace = trace.borrow();
    assert_eq!(trace.reads, 0);
    assert!(trace.writes.is_empty());
    assert_eq!(trace.drops, 1);
    Ok(())
}

#[test]
fn same_diagnostic_transport_drains_fixed_core_profile_then_finish_and_bootstrap()
-> Result<(), String> {
    let mut policy = exchange_limits();
    policy.frame.maximum_body_bytes = 4096;
    policy.simple.maximum_payload_bytes = 4096;
    policy.nested.maximum_payload_bytes = 4096;
    policy.nested.maximum_entries = 256;
    policy.nested.maximum_text_bytes = 4096;
    policy.maximum_plan_frames = 33;
    policy.maximum_queued_bytes = 65536;
    let configuration = ConfigurationExchange::new_core_profile(policy).map_err(show)?;
    let plan = configuration.output_plan();
    let echo = b"\x01\x09minecraft\x04core\x0426.3";
    let reply = encode_uncompressed(7, echo, policy.frame).map_err(show)?;
    let trace = Rc::new(RefCell::new(Trace::default()));
    let script = Script {
        trace: trace.clone(),
        input: vec![reply, vec![1, 3]].into(),
        write_cap: 4096,
        bad_write: false,
    };
    let mut connection = DiagnosticConnection::new_diagnostic(
        script,
        configuration,
        fixture()?,
        Instant::now() + Duration::from_secs(10),
    )
    .map_err(show)?;
    assert_eq!(
        connection.network_input(&[1, 3]),
        Err(NetworkRefusal::AuthenticationUnavailable)
    );
    for _ in 0..100 {
        connection.poll().map_err(show)?;
        if trace.borrow().reads >= 3 {
            break;
        }
    }
    assert_eq!(
        connection.configuration_phase(),
        ExchangePhase::CandidateComplete
    );
    assert_eq!(connection.bootstrap().queued_bootstrap(), 0);
    assert!(!connection.bootstrap().ready_for_actions());
    let trace = trace.borrow();
    let mut input = trace.writes.as_slice();
    let mut ids = Vec::new();
    let mut config_bytes = 0usize;
    while !input.is_empty() {
        let packet = decode_uncompressed(
            input,
            FrameLimits {
                maximum_body_bytes: 262144,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(show)?
        .ok_or("frame")?;
        if ids.len() < 35 {
            config_bytes += packet.consumed;
        }
        ids.push(packet.id);
        input = &input[packet.consumed..];
    }
    assert_eq!(ids.len(), 59);
    assert_eq!(ids[0], 15);
    assert!(ids[1..33].iter().all(|id| *id == 7));
    assert_eq!(&ids[33..36], &[14, 3, 0x32]);
    assert_eq!(ids[58], 0x0b);
    assert_eq!(config_bytes, plan.total_bytes);
    Ok(())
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
        if let WriteResult::Bytes(n) = result {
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
#[test]
fn bounded_sixteen_actions_then_seventeenth_refused_before_mutation() -> Result<(), String> {
    let (mut owner, trace) = bounded_owner(
        controls_and_actions(17)?,
        Instant::now() + Duration::from_secs(30),
    )?;
    let mut denied = false;
    for _ in 0..160 {
        match owner.poll() {
            Ok(_) => {}
            Err(DiagnosticError::Budget) => {
                denied = true;
                break;
            }
            Err(error) => return Err(show(error)),
        }
    }
    assert!(denied);
    assert!(owner.is_closed());
    assert_eq!(trace.borrow().play, 1);
    assert_eq!(trace.borrow().actions, 16);
    assert_eq!(trace.borrow().drops, 1);
    assert_eq!(
        owner.bootstrap().gameplay().host().position(),
        [8.16, 1.0, 8.0]
    );
    Ok(())
}
#[test]
fn bounded_loading_controls_are_not_actions_and_tick_does_not_refill() -> Result<(), String> {
    let (mut owner, trace) = bounded_owner(
        controls_and_actions(16)?,
        Instant::now() + Duration::from_secs(30),
    )?;
    for _ in 0..160 {
        owner.poll().map_err(show)?;
        if trace.borrow().actions == 16 {
            break;
        }
        if !owner.bootstrap().ready_for_actions() {
            assert_eq!(trace.borrow().play, 0);
            assert_eq!(trace.borrow().actions, 0);
        }
    }
    assert_eq!(trace.borrow().actions, 16);
    assert!(owner.bootstrap().ready_for_actions());
    owner.tick().map_err(show)?;
    for _ in 0..8 {
        owner.poll().map_err(show)?;
    }
    assert_eq!(trace.borrow().play, 1);
    assert_eq!(trace.borrow().actions, 16);
    owner.close();
    assert_eq!(trace.borrow().drops, 1);
    Ok(())
}
#[test]
fn bounded_rejected_complete_payload_is_charged_before_decode() -> Result<(), String> {
    let mut incoming = controls_and_actions(0)?;
    incoming.extend(
        encode_uncompressed(
            0x7fff,
            &[],
            FrameLimits {
                maximum_body_bytes: 4096,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(show)?,
    );
    let (mut owner, trace) = bounded_owner(incoming, Instant::now() + Duration::from_secs(30))?;
    let mut refused = false;
    for _ in 0..100 {
        match owner.poll() {
            Ok(_) => {}
            Err(DiagnosticError::Bootstrap(_)) => {
                refused = true;
                break;
            }
            Err(error) => return Err(show(error)),
        }
    }
    assert!(refused);
    assert_eq!(trace.borrow().play, 1);
    assert_eq!(trace.borrow().actions, 1);
    assert_eq!(
        owner.bootstrap().gameplay().host().position(),
        [8.0, 1.0, 8.0]
    );
    assert_eq!(trace.borrow().drops, 1);
    Ok(())
}
#[test]
fn bounded_expired_whole_deadline_closes_without_any_transport_work() -> Result<(), String> {
    let bootstrap = fixture()?;
    let configuration = exchange()?;
    let trace = Rc::new(RefCell::new(Trace::default()));
    let script = Script {
        trace: trace.clone(),
        input: VecDeque::new(),
        write_cap: 4096,
        bad_write: false,
    };
    let deadline = Instant::now() + Duration::from_millis(2);
    let mut owner =
        BoundedConnection::new_bounded(script, configuration, bootstrap, deadline).map_err(show)?;
    while Instant::now() < deadline {
        std::thread::yield_now();
    }
    assert!(matches!(owner.poll(), Err(DiagnosticError::Expired)));
    assert!(owner.is_closed());
    assert_eq!(trace.borrow().reads, 0);
    assert!(trace.borrow().writes.is_empty());
    assert_eq!(trace.borrow().actions, 0);
    assert_eq!(trace.borrow().drops, 1);
    Ok(())
}

#[test]
fn retained_login_tail_is_classified_before_configuration_output() -> Result<(), String> {
    let information = ServerboundConfiguration::ClientInformation(ClientInformation {
        language: "en",
        view_distance: 2,
        chat_visibility: 0,
        chat_colors: true,
        model_customization: 0,
        main_hand: 1,
        text_filtering: false,
        allows_listing: true,
        particles: 0,
    });
    let payload =
        configuration::encode_serverbound(&information, exchange_limits().simple).map_err(show)?;
    let retained =
        encode_uncompressed(information.id(), &payload, exchange_limits().frame).map_err(show)?;
    let trace = Rc::new(RefCell::new(Trace::default()));
    let transport = Script {
        trace: trace.clone(),
        input: VecDeque::new(),
        write_cap: 4096,
        bad_write: false,
    };
    let mut owner = BoundedConnection::new_bounded_with_retained_input(
        transport,
        exchange()?,
        fixture()?,
        Instant::now() + Duration::from_secs(30),
        &retained,
    )
    .map_err(show)?;
    assert_eq!(owner.poll().map_err(show)?, DiagnosticProgress::Input);
    assert!(trace.borrow().writes.is_empty());
    assert_eq!(trace.borrow().reads, 0);
    owner.close();
    assert_eq!(trace.borrow().drops, 1);
    Ok(())
}

#[test]
fn retained_early_finish_ack_is_refused_before_configuration_output() -> Result<(), String> {
    let trace = Rc::new(RefCell::new(Trace::default()));
    let transport = Script {
        trace: trace.clone(),
        input: VecDeque::new(),
        write_cap: 4096,
        bad_write: false,
    };
    let mut owner = BoundedConnection::new_bounded_with_retained_input(
        transport,
        exchange()?,
        fixture()?,
        Instant::now() + Duration::from_secs(30),
        &[1, 3],
    )
    .map_err(show)?;
    assert_eq!(
        owner.observation(),
        BoundedObservation {
            configuration_phase: ExchangePhase::SendingOffer,
            play_started: false,
            ready_for_actions: false,
            actions: 0,
            keepalives_issued: 0,
            keepalives_accepted: 0,
            pending_output_bytes: 3,
            quiescing: false,
            quiesce_drained: false,
            closed: false,
        }
    );
    assert_eq!(owner.bootstrap().queued_bootstrap(), BOOTSTRAP_PACKETS);
    assert!(matches!(
        owner.poll(),
        Err(DiagnosticError::Configuration(
            ironleaf_java::configuration_exchange::ExchangeError::UnexpectedPacket
        ))
    ));
    assert_eq!(
        owner.observation(),
        BoundedObservation {
            configuration_phase: ExchangePhase::SendingOffer,
            play_started: false,
            ready_for_actions: false,
            actions: 0,
            keepalives_issued: 0,
            keepalives_accepted: 0,
            pending_output_bytes: 3,
            quiescing: false,
            quiesce_drained: false,
            closed: true,
        }
    );
    assert_eq!(owner.bootstrap().queued_bootstrap(), BOOTSTRAP_PACKETS);
    assert!(trace.borrow().writes.is_empty());
    assert_eq!(trace.borrow().reads, 0);
    assert_eq!(trace.borrow().drops, 1);
    Ok(())
}

#[test]
fn bounded_transport_policy_refusal_precedes_model_mutation() -> Result<(), String> {
    for refuse_play in [true, false] {
        let (mut owner, trace) = bounded_owner(
            controls_and_actions(1)?,
            Instant::now() + Duration::from_secs(30),
        )?;
        trace.borrow_mut().refuse_play = refuse_play;
        trace.borrow_mut().refuse_action = !refuse_play;
        let mut refused = false;
        for _ in 0..100 {
            match owner.poll() {
                Ok(_) => {}
                Err(DiagnosticError::Transport | DiagnosticError::Budget) => {
                    refused = true;
                    break;
                }
                Err(error) => return Err(show(error)),
            }
        }
        assert!(refused);
        assert!(owner.is_closed());
        assert_eq!(trace.borrow().play, 1);
        assert_eq!(trace.borrow().actions, usize::from(!refuse_play));
        assert_eq!(
            owner.diagnostics().budget,
            if refuse_play {
                None
            } else {
                Some(DiagnosticBudget::SessionEnvelopeRefused)
            }
        );
        assert_eq!(
            owner.bootstrap().gameplay().host().position(),
            [8.0, 1.0, 8.0]
        );
        assert_eq!(trace.borrow().drops, 1);
    }
    Ok(())
}

#[test]
fn configuration_optional_tail_acceptance_is_independent_of_read_segmentation() -> Result<(), String>
{
    use ironleaf_java::configuration::{self, ClientInformation, ServerboundConfiguration};
    let info = ServerboundConfiguration::ClientInformation(ClientInformation {
        language: "en",
        view_distance: 2,
        chat_visibility: 0,
        chat_colors: true,
        model_customization: 0,
        main_hand: 1,
        text_filtering: false,
        allows_listing: true,
        particles: 0,
    });
    let body = configuration::encode_serverbound(&info, exchange_limits().simple).map_err(show)?;
    let settings = encode_uncompressed(info.id(), &body, exchange_limits().frame).map_err(show)?;
    let custom = encode_uncompressed(2, b"\x0fminecraft:brand\x02il", exchange_limits().frame)
        .map_err(show)?;
    for optional in [settings, custom] {
        for split in 0..=optional.len() {
            let mut first = vec![2, 7, 0];
            first.extend_from_slice(&optional[..split]);
            let mut input = vec![first];
            if split < optional.len() {
                input.push(optional[split..].to_vec());
            }
            let (mut connection, trace) = owner(input, 3, false)?;
            for _ in 0..128 {
                connection.poll().map_err(show)?;
                if connection.configuration_phase() == ExchangePhase::AwaitFinishAck
                    && trace.borrow().reads >= if split == optional.len() { 1 } else { 2 }
                {
                    break;
                }
            }
            assert_eq!(
                connection.configuration_phase(),
                ExchangePhase::AwaitFinishAck
            );
            assert!(!connection.is_closed());
            assert_eq!(connection.bootstrap().queued_bootstrap(), 24);
            assert_eq!(trace.borrow().drops, 0);
        }
    }
    Ok(())
}

#[test]
fn fragmented_early_finish_receipt_never_becomes_valid_by_output_drain() -> Result<(), String> {
    for split in 1..=2 {
        let ack = [1, 3];
        let mut first = vec![2, 7, 0];
        first.extend_from_slice(&ack[..split]);
        let mut input = vec![first];
        if split < ack.len() {
            input.push(ack[split..].to_vec());
        }
        let (mut connection, trace) = owner(input, 4096, false)?;
        assert_eq!(connection.poll().map_err(show)?, DiagnosticProgress::Output);
        let offer = trace.borrow().writes.clone();
        let mut refused = false;
        for _ in 0..8 {
            match connection.poll() {
                Err(DiagnosticError::Configuration(
                    ironleaf_java::configuration_exchange::ExchangeError::UnexpectedPacket,
                )) => {
                    refused = true;
                    break;
                }
                Ok(_) => {}
                Err(error) => return Err(show(error)),
            }
        }
        assert!(refused);
        assert!(connection.is_closed());
        assert_eq!(trace.borrow().writes, offer);
        assert_eq!(trace.borrow().drops, 1);
        assert_eq!(connection.bootstrap().queued_bootstrap(), 24);
    }
    Ok(())
}

#[test]
fn post_finish_coalesced_play_tail_retains_strict_bootstrap_boundary() -> Result<(), String> {
    let (mut connection, trace) = owner(vec![vec![2, 7, 0], vec![1, 3, 2, 0x21, 0]], 4096, false)?;
    let mut refused = false;
    for _ in 0..16 {
        match connection.poll() {
            Err(DiagnosticError::EarlyInput) => {
                refused = true;
                break;
            }
            Ok(_) => {}
            Err(error) => return Err(show(error)),
        }
    }
    assert!(refused);
    assert!(connection.is_closed());
    assert_eq!(connection.bootstrap().queued_bootstrap(), 24);
    assert_eq!(connection.bootstrap().gameplay().accepted_inputs(), 0);
    assert_eq!(trace.borrow().drops, 1);
    Ok(())
}

#[test]
fn correction_deferred_movement_still_exhausts_sixteen_play_envelopes() -> Result<(), String> {
    let frame = FrameLimits {
        maximum_body_bytes: 4096,
        maximum_length_prefix_bytes: 5,
    };
    let mut incoming = controls_and_actions(0)?;
    let refused =
        ironleaf_java::gameplay::ServerboundGameplay::Move(ironleaf_java::gameplay::Movement {
            position: Some([100.0, 1.0, 8.0]),
            rotation: None,
            flags: 0,
        });
    let payload = ironleaf_java::gameplay::encode_serverbound(
        &refused,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    incoming.extend(encode_uncompressed(refused.id(), payload.as_bytes(), frame).map_err(show)?);
    for _ in 0..16 {
        incoming.extend(encode_uncompressed(0x21, &[1], frame).map_err(show)?);
    }
    let (mut connection, trace) =
        bounded_owner(incoming, Instant::now() + Duration::from_secs(30))?;
    let mut denied = false;
    for _ in 0..160 {
        match connection.poll() {
            Err(DiagnosticError::Budget) => {
                denied = true;
                break;
            }
            Ok(_) => {}
            Err(error) => return Err(show(error)),
        }
    }
    assert!(denied);
    assert!(connection.is_closed());
    assert_eq!(trace.borrow().play, 1);
    assert_eq!(trace.borrow().actions, 16);
    assert_eq!(
        connection.bootstrap().gameplay().host().position(),
        [8.0, 1.0, 8.0]
    );
    assert_eq!(connection.bootstrap().gameplay().flags(), 0);
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .pending_teleport()
            .ok_or("correction retained")?
            .id(),
        2
    );
    assert_eq!(connection.bootstrap().gameplay().accepted_inputs(), 17); // initial ACK plus16 charged Play envelopes
    assert_eq!(trace.borrow().drops, 1);
    Ok(())
}

#[test]
fn unsolicited_keepalive_is_a_charged_control_refusal_without_gameplay_mutation()
-> Result<(), String> {
    let mut incoming = controls_and_actions(0)?;
    incoming.extend(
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
    let (mut connection, trace) =
        bounded_owner(incoming, Instant::now() + Duration::from_secs(30))?;
    let mut refused = false;
    for _ in 0..128 {
        match connection.poll() {
            Err(DiagnosticError::Control(ironleaf_host::keepalive::ControlError::Correlation(
                ironleaf_java::correlation::CorrelationError::NoRequest,
            ))) => {
                refused = true;
                break;
            }
            Ok(_) => {}
            Err(error) => return Err(show(error)),
        }
    }
    assert!(refused);
    assert_eq!(trace.borrow().actions, 1);
    assert_eq!(trace.borrow().play, 1);
    assert_eq!(connection.bootstrap().gameplay().accepted_inputs(), 1);
    assert_eq!(
        connection.bootstrap().gameplay().host().position(),
        [8.0, 1.0, 8.0]
    );
    assert_eq!(
        connection.bootstrap().gameplay().host().editor().revision(),
        0
    );
    assert!(connection.is_closed());
    Ok(())
}

#[test]
fn only_closed_connection_consumingly_hands_back_actual_edited_world() -> Result<(), String> {
    use ironleaf_java::gameplay::{self, ServerboundGameplay, UseItemOn};
    use ironleaf_model::{BlockPos, BlockState};
    let mut incoming = controls_and_actions(0)?;
    let placement = ServerboundGameplay::UseItemOn(UseItemOn {
        hand: 0,
        packed_position: ironleaf_java::packed_position::pack(9, 0, 8).map_err(show)?,
        face: 1,
        relative_hit: [0.5; 3],
        inside: false,
        world_border_hit: false,
        sequence: 1,
    });
    let body = gameplay::encode_serverbound(
        &placement,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    incoming.extend(
        encode_uncompressed(
            placement.id(),
            body.as_bytes(),
            FrameLimits {
                maximum_body_bytes: 4096,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(show)?,
    );
    let (connection, trace) = bounded_owner(incoming, Instant::now() + Duration::from_secs(30))?;
    let mut connection = connection
        .into_world_editor()
        .err()
        .ok_or("live world escaped")?;
    for _ in 0..128 {
        connection.poll().map_err(show)?;
        if trace.borrow().actions == 1 {
            break;
        }
    }
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(BlockPos { x: 9, y: 1, z: 8 })
            .map_err(show)?,
        BlockState(9)
    );
    connection.close();
    let editor = connection
        .into_world_editor()
        .map_err(|_| "closed handback refused")?;
    assert_eq!(
        editor.block(BlockPos { x: 9, y: 1, z: 8 }).map_err(show)?,
        BlockState(9)
    );
    assert!(editor.is_dirty());
    assert_eq!(editor.revision(), 1);
    assert_eq!(trace.borrow().drops, 1);
    Ok(())
}

#[test]
fn solicited_keepalive_partial_delivery_coalesced_correction_and_movement() -> Result<(), String> {
    use ironleaf_java::gameplay::{self, Movement, ServerboundGameplay};
    let frame = FrameLimits {
        maximum_body_bytes: 4096,
        maximum_length_prefix_bytes: 5,
    };
    let (mut connection, trace) = bounded_owner(
        controls_and_actions(0)?,
        Instant::now() + Duration::from_secs(30),
    )?;
    for _ in 0..128 {
        connection.poll().map_err(show)?;
        if trace.borrow().play == 1 {
            break;
        }
    }
    assert_eq!(trace.borrow().play, 1);
    // Real local clock only; scripted transport/no socket/native/auth execution.
    // Bound5.05s lets original first-challenge cadence elapse without a clock bypass.
    std::thread::sleep(Duration::from_millis(5050));
    let start = trace.borrow().writes.len();
    trace.borrow_mut().write_override = Some(3);
    connection.poll().map_err(show)?;
    assert_eq!(trace.borrow().writes.len() - start, 3);
    for _ in 0..8 {
        connection.poll().map_err(show)?;
        if trace.borrow().writes.len() - start == 10 {
            break;
        }
    }
    let bytes = trace.borrow().writes[start..].to_vec();
    let request = decode_uncompressed(&bytes, frame)
        .map_err(show)?
        .ok_or("request")?;
    assert_eq!(request.id, 0x2d);
    assert_eq!(request.payload, 1_i64.to_be_bytes());
    assert_eq!(request.consumed, bytes.len());
    let movement = ServerboundGameplay::Move(Movement {
        position: Some([100.0, 1.0, 8.0]),
        rotation: None,
        flags: 0,
    });
    let body = gameplay::encode_serverbound(
        &movement,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    let mut coalesced = encode_uncompressed(movement.id(), body.as_bytes(), frame).map_err(show)?;
    coalesced.extend(encode_uncompressed(0x1c, &1_i64.to_be_bytes(), frame).map_err(show)?);
    coalesced.extend(encode_uncompressed(0x21, &[1], frame).map_err(show)?);
    trace.borrow_mut().injected.push_back(coalesced);
    for _ in 0..128 {
        connection.poll().map_err(show)?;
        if trace.borrow().actions == 3 {
            break;
        }
    }
    assert!(!connection.is_closed());
    assert_eq!(trace.borrow().actions, 3);
    assert_eq!(trace.borrow().play, 1);
    assert_eq!(connection.bootstrap().gameplay().accepted_inputs(), 3); // initialACK+refusedmove+deferredmove; control separate
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .pending_teleport()
            .ok_or("correction")?
            .id(),
        2
    );
    assert_eq!(
        connection.bootstrap().gameplay().host().position(),
        [8.0, 1.0, 8.0]
    );
    assert_eq!(connection.bootstrap().gameplay().flags(), 0);
    connection.close();
    Ok(())
}

#[test]
fn quiesce_drains_retained_output_without_reads_actions_or_tick_resume() -> Result<(), String> {
    let (mut connection, trace) = bounded_owner(
        controls_and_actions(0)?,
        Instant::now() + Duration::from_secs(30),
    )?;
    trace.borrow_mut().write_override = Some(1);
    assert_eq!(
        connection.poll_quiesce().map_err(show)?,
        DiagnosticProgress::Output
    );
    let mut drained = false;
    for _ in 0..8 {
        if connection.poll_quiesce().map_err(show)? == DiagnosticProgress::Quiesced {
            drained = true;
            break;
        }
    }
    assert!(drained);
    assert_eq!(trace.borrow().reads, 0);
    assert_eq!(trace.borrow().actions, 0);
    assert_eq!(trace.borrow().writes, vec![2, 0x0f, 0]);
    assert!(matches!(connection.tick(), Err(DiagnosticError::Quiescing)));
    assert_eq!(
        connection.poll().map_err(show)?,
        DiagnosticProgress::Quiesced
    );
    assert_eq!(trace.borrow().reads, 0);
    connection.close();
    Ok(())
}

#[test]
fn reserved_final_byte_frame_preserves_pending_suffix_and_stages_once() -> Result<(), String> {
    let (mut connection, trace) = bounded_owner(
        controls_and_actions(0)?,
        Instant::now() + Duration::from_secs(30),
    )?;
    for _ in 0..128 {
        connection.poll().map_err(show)?;
        if trace.borrow().play == 1 {
            break;
        }
    }
    assert_eq!(
        connection.poll_quiesce().map_err(show)?,
        DiagnosticProgress::Quiesced
    );
    // Synthetic byte contract ONLY, not a claimed Minecraft disconnect layout.
    let frame = encode_uncompressed(
        0x7fff,
        &[1, 2, 3],
        FrameLimits {
            maximum_body_bytes: 511,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(show)?;
    let start = trace.borrow().writes.len();
    trace.borrow_mut().write_override = Some(0);
    assert!(!connection.poll_shutdown_frame(&frame).map_err(show)?);
    assert_eq!(trace.borrow().shutdown_stages, 1);
    assert!(matches!(
        connection.poll_quiesce(),
        Err(DiagnosticError::ShutdownInProgress)
    ));
    assert!(matches!(
        connection.poll(),
        Err(DiagnosticError::ShutdownInProgress)
    ));
    assert!(matches!(
        connection.tick(),
        Err(DiagnosticError::ShutdownInProgress)
    ));
    assert!(!connection.is_closed());
    assert_eq!(trace.borrow().shutdown_stages, 1);
    trace.borrow_mut().write_override = Some(1);
    let mut done = false;
    for _ in 0..16 {
        if connection.poll_shutdown_frame(&frame).map_err(show)? {
            done = true;
            break;
        }
    }
    assert!(done);
    assert!(connection.is_closed());
    assert_eq!(trace.borrow().shutdown_stages, 1);
    assert_eq!(trace.borrow().writes[start..], frame);
    assert!(trace.borrow().shutdown_suffix.is_empty());
    assert_eq!(trace.borrow().drops, 1);
    assert!(connection.poll_shutdown_frame(&frame).map_err(show)?); // no secondstage/write
    Ok(())
}

#[test]
fn reviewed_ascii_disconnect_frame_drains_once_with_interleaving_refusal() -> Result<(), String> {
    let (mut connection, trace) = bounded_owner(
        controls_and_actions(0)?,
        Instant::now() + Duration::from_secs(30),
    )?;
    for _ in 0..128 {
        connection.poll().map_err(show)?;
        if trace.borrow().play == 1 {
            break;
        }
    }
    assert_eq!(
        connection.poll_quiesce().map_err(show)?,
        DiagnosticProgress::Quiesced
    );
    let body = ironleaf_java::play_disconnect::encode_literal("Bye").map_err(show)?;
    let frame = encode_uncompressed(
        ironleaf_java::play_disconnect::PACKET_ID,
        &body,
        FrameLimits {
            maximum_body_bytes: 511,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(show)?;
    assert_eq!(frame, [7, 0x20, 8, 0, 3, 0x42, 0x79, 0x65]);
    let start = trace.borrow().writes.len();
    trace.borrow_mut().write_override = Some(1);
    assert!(!connection.poll_shutdown_frame(&frame).map_err(show)?);
    assert_eq!(trace.borrow().writes.len() - start, 1);
    assert!(matches!(
        connection.poll_quiesce(),
        Err(DiagnosticError::ShutdownInProgress)
    ));
    assert!(matches!(
        connection.poll(),
        Err(DiagnosticError::ShutdownInProgress)
    ));
    for _ in 0..16 {
        if connection.poll_shutdown_frame(&frame).map_err(show)? {
            break;
        }
    }
    assert!(connection.is_closed());
    assert_eq!(trace.borrow().shutdown_stages, 1);
    assert_eq!(trace.borrow().writes[start..], frame);
    assert_eq!(trace.borrow().actions, 0);
    Ok(())
}

fn custom_frame(channel: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    let body = configuration::encode_serverbound(
        &ServerboundConfiguration::CustomPayload {
            identifier: channel,
            payload: data,
        },
        ConfigurationLimits {
            maximum_payload_bytes: 4095,
            maximum_rest_bytes: 4095,
            maximum_cookie_bytes: 0,
            maximum_list_entries: 0,
        },
    )
    .map_err(show)?;
    encode_uncompressed(
        0x16,
        &body,
        FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(show)
}

#[test]
fn play_custom_payload_preserves_loading_and_routes_following_movement_at_every_split()
-> Result<(), String> {
    let custom = custom_frame("minecraft:brand", b"\x08Ironleaf")?;
    for split in 0..=custom.len() {
        let mut incoming = custom.clone(); // before loading controls: no progress
        incoming.extend(controls_and_actions(0)?);
        let (mut owner, trace) = bounded_owner(incoming, Instant::now() + Duration::from_secs(30))?;
        for _ in 0..100 {
            owner.poll().map_err(show)?;
        }
        assert!(owner.bootstrap().ready_for_actions());
        assert_eq!(owner.observation().actions, 0);
        assert_eq!(
            owner.bootstrap().gameplay().host().position(),
            [8.0, 1.0, 8.0]
        );
        assert_eq!(owner.bootstrap().gameplay().accepted_inputs(), 1); // teleport only
        let mut tail = custom[split..].to_vec();
        // Strip the loading controls from an existing original movement fixture.
        let controls = controls_and_actions(0)?.len();
        tail.extend_from_slice(&controls_and_actions(1)?[controls..]);
        if split != 0 {
            trace
                .borrow_mut()
                .injected
                .push_back(custom[..split].to_vec());
        }
        trace.borrow_mut().injected.push_back(tail);
        for _ in 0..100 {
            owner.poll().map_err(show)?;
        }
        assert_eq!(
            owner.bootstrap().gameplay().host().position(),
            [8.01, 1.0, 8.0]
        );
        assert_eq!(owner.observation().actions, 2); // extension and movement
        assert_eq!(trace.borrow().play, 1);
    }
    Ok(())
}

#[test]
fn play_custom_payload_spends_same_sixteen_envelope_budget() -> Result<(), String> {
    let mut incoming = controls_and_actions(0)?;
    for _ in 0..17 {
        incoming.extend(custom_frame("test:opaque", &[0xff])?);
    }
    let (mut owner, trace) = bounded_owner(incoming, Instant::now() + Duration::from_secs(30))?;
    let mut exhausted = false;
    for _ in 0..160 {
        match owner.poll() {
            Ok(_) => {}
            Err(DiagnosticError::Budget) => {
                exhausted = true;
                break;
            }
            Err(e) => return Err(show(e)),
        }
    }
    assert!(exhausted);
    assert!(owner.is_closed());
    assert_eq!(trace.borrow().actions, 16);
    assert_eq!(trace.borrow().drops, 1);
    assert_eq!(
        owner.bootstrap().gameplay().host().position(),
        [8.0, 1.0, 8.0]
    );
    Ok(())
}

#[test]
fn malformed_play_custom_payload_closes_without_model_mutation() -> Result<(), String> {
    let mut invalid = Vec::new();
    for channel in ["", "brand", ":brand", "test:", "TEST:brand", "test:a:b"] {
        invalid.push(custom_frame(channel, &[])?);
    }
    invalid.push(custom_frame(&format!("test:{}", "a".repeat(124)), &[])?);
    invalid.push(vec![2, 0x16, 127]); // truncated identifier
    invalid.push(vec![3, 0x16, 1, 0xff]); // invalid UTF8
    for packet in invalid {
        let mut incoming = controls_and_actions(0)?;
        incoming.extend(packet);
        let (mut owner, trace) = bounded_owner(incoming, Instant::now() + Duration::from_secs(30))?;
        let mut refused = false;
        for _ in 0..100 {
            match owner.poll() {
                Ok(_) => {}
                Err(DiagnosticError::CustomChannel | DiagnosticError::CustomPayload(_)) => {
                    refused = true;
                    break;
                }
                Err(e) => return Err(show(e)),
            }
        }
        assert!(refused);
        assert!(owner.is_closed());
        assert_eq!(trace.borrow().actions, 1);
        assert_eq!(
            owner.bootstrap().gameplay().host().position(),
            [8.0, 1.0, 8.0]
        );
    }
    Ok(())
}

fn settings_frame() -> Result<Vec<u8>, String> {
    // Independent literal, including the final particles enum2.
    encode_uncompressed(
        0x0e,
        &[5, b'e', b'n', b'_', b'u', b's', 8, 0, 1, 127, 1, 0, 1, 2],
        FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(show)
}

#[test]
fn play_settings_and_tick_end_do_not_finish_loading_and_allow_following_movement_at_every_split()
-> Result<(), String> {
    let settings = settings_frame()?;
    for split in 0..=settings.len() {
        let mut incoming = settings.clone();
        incoming.extend([1, 0x0d]);
        let (mut owner, trace) = bounded_owner(incoming, Instant::now() + Duration::from_secs(30))?;
        for _ in 0..100 {
            owner.poll().map_err(show)?;
        }
        assert_eq!(
            owner.configuration_phase(),
            ExchangePhase::CandidateComplete
        );
        assert!(!owner.bootstrap().loaded());
        assert!(!owner.bootstrap().batch_received());
        assert!(owner.bootstrap().gameplay().pending_teleport().is_some());
        assert_eq!(owner.bootstrap().gameplay().accepted_inputs(), 0);
        assert_eq!(trace.borrow().play, 0);
        assert_eq!(trace.borrow().actions, 0);
        trace
            .borrow_mut()
            .injected
            .push_back(controls_and_actions(0)?);
        for _ in 0..20 {
            owner.poll().map_err(show)?;
        }
        assert!(owner.bootstrap().ready_for_actions());
        let mut tail = settings[split..].to_vec();
        tail.extend([1, 0x0d]);
        let controls = controls_and_actions(0)?.len();
        tail.extend_from_slice(&controls_and_actions(1)?[controls..]);
        if split != 0 {
            trace
                .borrow_mut()
                .injected
                .push_back(settings[..split].to_vec());
        }
        trace.borrow_mut().injected.push_back(tail);
        for _ in 0..100 {
            owner.poll().map_err(show)?;
        }
        assert_eq!(
            owner.bootstrap().gameplay().host().position(),
            [8.01, 1.0, 8.0]
        );
        assert_eq!(owner.bootstrap().gameplay().accepted_inputs(), 2); // teleport/movement only
        assert_eq!(owner.observation().actions, 3); // settings, tick end, movement
        assert_eq!(trace.borrow().play, 1);
    }
    Ok(())
}

#[test]
fn play_settings_and_tick_end_keep_same_envelope_limit() -> Result<(), String> {
    for control in [settings_frame()?, vec![1, 0x0d]] {
        let mut incoming = controls_and_actions(0)?;
        for _ in 0..17 {
            incoming.extend_from_slice(&control);
        }
        let (mut owner, trace) = bounded_owner(incoming, Instant::now() + Duration::from_secs(30))?;
        let mut refused = false;
        for _ in 0..160 {
            match owner.poll() {
                Ok(_) => {}
                Err(DiagnosticError::Budget) => {
                    refused = true;
                    break;
                }
                Err(e) => return Err(show(e)),
            }
        }
        assert!(refused);
        assert!(owner.is_closed());
        assert_eq!(trace.borrow().actions, 16);
        assert_eq!(
            owner.diagnostics().budget,
            Some(DiagnosticBudget::PlayEnvelopes)
        );
        assert_eq!(trace.borrow().drops, 1);
        assert_eq!(owner.bootstrap().gameplay().accepted_inputs(), 1);
        assert_eq!(
            owner.bootstrap().gameplay().host().position(),
            [8.0, 1.0, 8.0]
        );
    }
    Ok(())
}

#[test]
fn invalid_play_settings_and_nonempty_tick_end_are_charged_then_close() -> Result<(), String> {
    let valid = settings_frame()?;
    let frame = FrameLimits {
        maximum_body_bytes: 4096,
        maximum_length_prefix_bytes: 5,
    };
    let parsed = decode_uncompressed(&valid, frame)
        .map_err(show)?
        .ok_or("settings")?;
    let mut invalid_enum = parsed.payload.to_vec();
    *invalid_enum.last_mut().ok_or("particles")? = 3;
    let mut extra = parsed.payload.to_vec();
    extra.push(0);
    let invalid = [
        encode_uncompressed(0x0e, &parsed.payload[..parsed.payload.len() - 1], frame)
            .map_err(show)?,
        encode_uncompressed(0x0e, &invalid_enum, frame).map_err(show)?,
        encode_uncompressed(0x0e, &extra, frame).map_err(show)?,
        vec![2, 0x0d, 0],
    ];
    for packet in invalid {
        let mut incoming = controls_and_actions(0)?;
        incoming.extend(packet);
        let (mut owner, trace) = bounded_owner(incoming, Instant::now() + Duration::from_secs(30))?;
        let mut refused = false;
        for _ in 0..100 {
            match owner.poll() {
                Ok(_) => {}
                Err(DiagnosticError::ClientInformation(_) | DiagnosticError::ClientTickEnd) => {
                    refused = true;
                    break;
                }
                Err(e) => return Err(show(e)),
            }
        }
        assert!(refused);
        assert!(owner.is_closed());
        assert_eq!(trace.borrow().actions, 1);
        assert_eq!(owner.bootstrap().gameplay().accepted_inputs(), 1);
        assert_eq!(
            owner.bootstrap().gameplay().host().position(),
            [8.0, 1.0, 8.0]
        );
    }
    Ok(())
}

#[test]
fn failure_metadata_distinguishes_unknown_packet_loading_and_eof_without_retaining_payload()
-> Result<(), String> {
    let private_body = b"private-fixture-not-for-logs";
    let frame = encode_uncompressed(
        0x7f,
        private_body,
        FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(show)?;
    for loaded in [false, true] {
        let mut incoming = if loaded {
            controls_and_actions(0)?
        } else {
            Vec::new()
        };
        incoming.extend_from_slice(&frame);
        let (mut owner, trace) = bounded_owner(incoming, Instant::now() + Duration::from_secs(30))?;
        let mut reason = None;
        for _ in 0..100 {
            if let Err(error) = owner.poll() {
                reason = Some(error.category());
                break;
            }
        }
        assert_eq!(
            reason,
            Some(if loaded {
                "play-unsupported-packet"
            } else {
                "bootstrap-loading-pending"
            })
        );
        let metadata = owner.diagnostics();
        assert_eq!(
            metadata.last_frame,
            Some(InboundFrameMetadata {
                configuration: false,
                id: 0x7f,
                payload_bytes: private_body.len()
            })
        );
        assert_eq!(metadata.buffered_input_bytes, 0);
        assert_eq!(metadata.input_bytes_at_close, Some(frame.len()));
        assert_eq!(metadata.budget, None);
        assert_eq!(owner.observation().play_started, loaded);
        assert_eq!(
            owner.observation().configuration_phase,
            ExchangePhase::CandidateComplete
        );
        assert_eq!(trace.borrow().drops, 1);
        assert!(!format!("{metadata:?}").contains("private-fixture"));
        owner.close();
        assert_eq!(owner.diagnostics().input_bytes_at_close, Some(frame.len()));
    }
    let (mut owner, trace) = bounded_owner(
        controls_and_actions(0)?,
        Instant::now() + Duration::from_secs(30),
    )?;
    trace.borrow_mut().eof_when_idle = true;
    let mut eof = false;
    for _ in 0..100 {
        if let Err(error) = owner.poll() {
            assert_eq!(error.category(), "peer-eof");
            eof = true;
            break;
        }
    }
    assert!(eof);
    // The last successfully framed packet was a teleport ACK, not an EOF packet.
    assert_eq!(owner.diagnostics().last_frame.map(|p| p.id), Some(0));
    assert_eq!(owner.diagnostics().input_bytes_at_close, Some(0));
    assert_eq!(trace.borrow().drops, 1);
    Ok(())
}

#[test]
fn local_poll_limit_keeps_original_cap_and_records_refusal_kind() -> Result<(), String> {
    let (mut owner, trace) = bounded_owner(
        controls_and_actions(0)?,
        Instant::now() + Duration::from_secs(30),
    )?;
    trace.borrow_mut().write_override = Some(0);
    for _ in 0..4096 {
        owner.poll().map_err(show)?;
    }
    assert!(matches!(owner.poll(), Err(DiagnosticError::Budget)));
    assert_eq!(owner.diagnostics().polls, 4096);
    assert_eq!(owner.diagnostics().budget, Some(DiagnosticBudget::Polls));
    assert_eq!(owner.diagnostics().last_frame, None);
    assert_eq!(trace.borrow().drops, 1);
    Ok(())
}

fn chat_session_body() -> Vec<u8> {
    use ironleaf_wire::primitive::encode_varint;
    let mut body = vec![0x31; 16];
    body.extend_from_slice(&0_i64.to_be_bytes());
    for (size, fill) in [(294, 0x41), (512, 0x52)] {
        let (prefix, n) = encode_varint(size);
        body.extend_from_slice(&prefix[..n]);
        body.extend(std::iter::repeat_n(fill, size as usize));
    }
    body
}
fn chat_session_frame(body: &[u8]) -> Result<Vec<u8>, String> {
    encode_uncompressed(
        10,
        body,
        FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(show)
}
#[test]
fn early_834_byte_chat_session_notification_preserves_loading_at_critical_splits()
-> Result<(), String> {
    let body = chat_session_body();
    assert_eq!(body.len(), 834);
    let frame = chat_session_frame(&body)?;
    assert_eq!(frame.len(), 837);
    for split in [
        1, 2, 3, 18, 19, 26, 27, 28, 29, 322, 323, 324, 325, 836, 837,
    ] {
        let (mut owner, trace) = bounded_owner(
            frame[..split].to_vec(),
            Instant::now() + Duration::from_secs(30),
        )?;
        for _ in 0..100 {
            owner.poll().map_err(show)?;
        }
        if split != frame.len() {
            trace
                .borrow_mut()
                .injected
                .push_back(frame[split..].to_vec());
        }
        for _ in 0..10 {
            owner.poll().map_err(show)?;
        }
        let observed = owner.observation();
        assert_eq!(
            observed.configuration_phase,
            ExchangePhase::CandidateComplete
        );
        assert!(!observed.play_started);
        assert!(!observed.ready_for_actions);
        assert!(!owner.bootstrap().loaded());
        assert!(!owner.bootstrap().batch_received());
        assert!(owner.bootstrap().gameplay().pending_teleport().is_some());
        assert_eq!(owner.bootstrap().gameplay().accepted_inputs(), 0);
        assert_eq!(observed.actions, 0);
        assert_eq!(trace.borrow().actions, 0);
        assert_eq!(
            owner.diagnostics().last_frame,
            Some(InboundFrameMetadata {
                configuration: false,
                id: 10,
                payload_bytes: 834
            })
        );
        assert_eq!(owner.diagnostics().frames, 3); // known packs, Finish ACK, notification.
        trace
            .borrow_mut()
            .injected
            .push_back(controls_and_actions(1)?);
        for _ in 0..30 {
            owner.poll().map_err(show)?;
        }
        assert!(owner.bootstrap().ready_for_actions());
        assert_eq!(
            owner.bootstrap().gameplay().host().position(),
            [8.01, 1.0, 8.0]
        );
        assert_eq!(owner.observation().actions, 1); // Only the subsequent movement.
    }
    Ok(())
}
#[test]
fn malformed_chat_session_closes_without_loading_or_identity_progress() -> Result<(), String> {
    let mut trailing = chat_session_body();
    trailing.push(0);
    let mut noncanonical = vec![0; 24];
    noncanonical.extend([0x81, 0, 1, 1, 1]);
    for body in [vec![], vec![0; 24], vec![0; 834], trailing, noncanonical] {
        let (mut owner, trace) = bounded_owner(
            chat_session_frame(&body)?,
            Instant::now() + Duration::from_secs(30),
        )?;
        let mut failed = false;
        for _ in 0..100 {
            if let Err(error) = owner.poll() {
                assert_eq!(error.category(), "chat-session-malformed");
                failed = true;
                break;
            }
        }
        assert!(failed);
        assert!(owner.is_closed());
        assert_eq!(trace.borrow().drops, 1);
        assert!(!owner.bootstrap().loaded());
        assert!(!owner.bootstrap().batch_received());
        assert_eq!(owner.bootstrap().gameplay().accepted_inputs(), 0);
        assert_eq!(owner.observation().actions, 0);
    }
    Ok(())
}
#[test]
fn post_ready_chat_notification_spends_same_sixteen_envelope_limit() -> Result<(), String> {
    let frame = chat_session_frame(&chat_session_body())?;
    let mut incoming = controls_and_actions(0)?;
    for _ in 0..17 {
        incoming.extend_from_slice(&frame);
    }
    let (mut owner, trace) = bounded_owner(incoming, Instant::now() + Duration::from_secs(30))?;
    let mut refused = false;
    for _ in 0..160 {
        match owner.poll() {
            Ok(_) => {}
            Err(DiagnosticError::Budget) => {
                refused = true;
                break;
            }
            Err(error) => return Err(show(error)),
        }
    }
    assert!(refused);
    assert_eq!(
        owner.diagnostics().budget,
        Some(DiagnosticBudget::PlayEnvelopes)
    );
    assert_eq!(trace.borrow().actions, 16);
    assert_eq!(trace.borrow().drops, 1);
    assert_eq!(owner.bootstrap().gameplay().accepted_inputs(), 1); // Original teleport ACK only.
    assert_eq!(owner.diagnostics().last_frame.map(|p| p.id), Some(10));
    Ok(())
}

#[test]
fn player_input_is_nonprogressing_during_loading_and_fragmented_play() -> Result<(), String> {
    let packet = [2, 0x2b, 0x7f];
    for split in 0..=packet.len() {
        let (mut c, t) = bounded_owner(packet.to_vec(), Instant::now() + Duration::from_secs(30))?;
        for _ in 0..100 {
            c.poll().map_err(show)?;
        }
        assert!(!c.bootstrap().loaded());
        assert!(!c.bootstrap().batch_received());
        assert!(!c.observation().ready_for_actions);
        assert!(c.bootstrap().gameplay().pending_teleport().is_some());
        assert_eq!(c.bootstrap().gameplay().accepted_inputs(), 0);
        assert_eq!(c.observation().actions, 0);
        t.borrow_mut().injected.push_back(controls_and_actions(0)?);
        for _ in 0..20 {
            c.poll().map_err(show)?;
        }
        assert!(c.observation().ready_for_actions);
        let before = t.borrow().writes.len();
        if split != 0 {
            t.borrow_mut().injected.push_back(packet[..split].to_vec());
        }
        if split != packet.len() {
            t.borrow_mut().injected.push_back(packet[split..].to_vec());
        }
        for _ in 0..20 {
            c.poll().map_err(show)?;
        }
        assert_eq!(c.observation().actions, 1);
        assert_eq!(t.borrow().actions, 1);
        assert_eq!(t.borrow().writes.len(), before);
        assert_eq!(c.bootstrap().gameplay().accepted_inputs(), 2);
        assert!(c.bootstrap().gameplay().ground_controls().crouching);
        assert_eq!(c.bootstrap().gameplay().host().position(), [8.0, 1.0, 8.0]);
        c.close();
        assert_eq!(t.borrow().drops, 1);
    }
    Ok(())
}

#[test]
fn malformed_player_input_closes_once_and_preserves_world() -> Result<(), String> {
    for loaded in [false, true] {
        for body in [vec![], vec![0, 0], vec![0x80], vec![0xff]] {
            let mut incoming = if loaded {
                controls_and_actions(0)?
            } else {
                Vec::new()
            };
            incoming.extend(
                encode_uncompressed(
                    0x2b,
                    &body,
                    FrameLimits {
                        maximum_body_bytes: 4096,
                        maximum_length_prefix_bytes: 5,
                    },
                )
                .map_err(show)?,
            );
            let (mut c, t) = bounded_owner(incoming, Instant::now() + Duration::from_secs(30))?;
            let revision = c.bootstrap().gameplay().host().editor().revision();
            let mut refused = false;
            for _ in 0..100 {
                if let Err(error) = c.poll() {
                    assert_eq!(error.category(), "player-input-malformed");
                    refused = true;
                    break;
                }
            }
            assert!(refused);
            assert!(c.is_closed());
            assert_eq!(c.observation().actions, usize::from(loaded));
            assert_eq!(t.borrow().actions, usize::from(loaded));
            assert_eq!(c.bootstrap().loaded(), loaded);
            assert_eq!(c.bootstrap().gameplay().host().position(), [8.0, 1.0, 8.0]);
            assert_eq!(
                c.bootstrap().gameplay().host().editor().revision(),
                revision
            );
            assert_eq!(
                c.bootstrap().gameplay().accepted_inputs(),
                u16::from(loaded)
            );
            c.close();
            assert_eq!(t.borrow().drops, 1);
        }
    }
    Ok(())
}

#[test]
fn player_input_preserves_existing_envelope_limit() -> Result<(), String> {
    let mut incoming = controls_and_actions(0)?;
    incoming.extend([2, 0x2b, 1].repeat(17));
    let (mut c, t) = bounded_owner(incoming, Instant::now() + Duration::from_secs(30))?;
    let mut refused = false;
    for _ in 0..160 {
        if let Err(error) = c.poll() {
            assert_eq!(error.category(), "budget");
            refused = true;
            break;
        }
    }
    assert!(refused);
    assert_eq!(
        c.diagnostics().budget,
        Some(DiagnosticBudget::PlayEnvelopes)
    );
    assert_eq!(c.observation().actions, 16);
    assert_eq!(t.borrow().actions, 16);
    assert_eq!(t.borrow().drops, 1);
    assert_eq!(c.bootstrap().gameplay().accepted_inputs(), 17);
    Ok(())
}
