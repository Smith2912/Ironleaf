//! Offline production-assembly regression. Caller-reported transport counts
//! provide no authentication, socket, cipher, client or qualification evidence.
use ironleaf_host::diagnostic_connection::{BoundedConnection, DiagnosticProgress};
use ironleaf_java::{
    configuration::{
        self, ClientboundConfiguration, ConfigurationLimits, ServerboundConfiguration,
    },
    configuration_exchange::ExchangePhase,
    driver::{BoundedTransport, CandidateTransport, ReadResult, TransportFault, WriteResult},
    gameplay::{self, GameplayLimits, Movement, ServerboundGameplay},
    teleport::{self, TeleportAccept, TeleportLimits},
};
use ironleaf_wire::frame::{FrameLimits, decode_uncompressed, encode_uncompressed};
use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};

const FRAME: FrameLimits = FrameLimits {
    maximum_body_bytes: 262144,
    maximum_length_prefix_bytes: 5,
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
#[derive(Default)]
struct State {
    input: VecDeque<Vec<u8>>,
    output: Vec<u8>,
    play: usize,
    actions: usize,
    drops: usize,
}
struct Transport(Rc<RefCell<State>>);
impl Drop for Transport {
    fn drop(&mut self) {
        self.0.borrow_mut().drops += 1;
    }
}
impl CandidateTransport for Transport {
    fn read(&mut self, destination: &mut [u8]) -> Result<ReadResult, TransportFault> {
        let mut state = self.0.borrow_mut();
        let Some(front) = state.input.front_mut() else {
            return Ok(ReadResult::Pending);
        };
        let count = destination.len().min(front.len());
        destination[..count].copy_from_slice(&front[..count]);
        front.drain(..count);
        if front.is_empty() {
            state.input.pop_front();
        }
        Ok(ReadResult::Bytes(count))
    }
    fn write(&mut self, source: &[u8]) -> Result<WriteResult, TransportFault> {
        let count = source.len().min(1024);
        self.0
            .borrow_mut()
            .output
            .extend_from_slice(&source[..count]);
        Ok(WriteResult::Bytes(count))
    }
}
impl BoundedTransport for Transport {
    fn stage_shutdown(&mut self, _: &[u8]) -> Result<(), TransportFault> {
        Err(TransportFault)
    }
    fn write_shutdown(&mut self, _: &[u8]) -> Result<WriteResult, TransportFault> {
        Err(TransportFault)
    }
    fn begin_play(&mut self) -> Result<(), TransportFault> {
        self.0.borrow_mut().play += 1;
        Ok(())
    }
    fn before_action(&mut self) -> Result<(), TransportFault> {
        self.0.borrow_mut().actions += 1;
        Ok(())
    }
}
fn drain_until(
    connection: &mut BoundedConnection<Transport>,
    ready: impl Fn(&BoundedConnection<Transport>) -> bool,
) -> Result<(), String> {
    for _ in 0..512 {
        if ready(connection) {
            return Ok(());
        }
        assert!(!matches!(
            connection.poll().map_err(show)?,
            DiagnosticProgress::Closed
        ));
    }
    Err("finite integration poll allowance exhausted".into())
}
fn packet(id: i32, body: &[u8]) -> Result<Vec<u8>, String> {
    encode_uncompressed(id, body, FRAME).map_err(show)
}

#[test]
fn original_assembly_configures_spawns_accepts_settings_and_moves_then_hands_back_world()
-> Result<(), String> {
    assembled_flow(false)
}

#[test]
fn railway_assembly_covers_scoped_controls_and_inventory_reconciliation() -> Result<(), String> {
    assembled_flow(true)
}

fn assembled_flow(railway: bool) -> Result<(), String> {
    let (configuration, bootstrap) = if railway {
        ironleaf_playtest_host::assembly::assemble_railway60()?
    } else {
        ironleaf_playtest_host::assembly::assemble()?
    };
    let entity_id = bootstrap.player_entity_id();
    let start = bootstrap.gameplay().host().position();
    let pending = bootstrap
        .gameplay()
        .pending_teleport()
        .ok_or("initial correction")?;
    let correction_id = pending.id();
    let offer = configuration.peek_output().ok_or("core offer")?;
    let parsed = decode_uncompressed(offer, FRAME)
        .map_err(show)?
        .ok_or("offer frame")?;
    let simple = ConfigurationLimits {
        maximum_payload_bytes: 4096,
        maximum_rest_bytes: 1024,
        maximum_cookie_bytes: 512,
        maximum_list_entries: 64,
    };
    let ClientboundConfiguration::KnownPacks(packs) =
        configuration::decode_clientbound(parsed.id, parsed.payload, simple).map_err(show)?
    else {
        return Err("expected fixed core offer".into());
    };
    let selected =
        configuration::encode_serverbound(&ServerboundConfiguration::KnownPacks(packs), simple)
            .map_err(show)?;
    let state = Rc::new(RefCell::new(State::default()));
    let mut connection = BoundedConnection::new_bounded(
        Transport(state.clone()),
        configuration,
        bootstrap,
        Instant::now() + Duration::from_secs(if railway { 78 } else { 30 }),
    )
    .map_err(show)?;
    drain_until(&mut connection, |c| {
        c.configuration_phase() == ExchangePhase::AwaitKnownPacks
    })?;
    state.borrow_mut().input.push_back(packet(7, &selected)?);
    drain_until(&mut connection, |c| {
        c.configuration_phase() == ExchangePhase::AwaitFinishAck
    })?;
    assert_eq!(connection.bootstrap().queued_bootstrap(), 24);
    assert_eq!(state.borrow().play, 0);
    state.borrow_mut().input.push_back(packet(3, &[])?);
    drain_until(&mut connection, |c| {
        c.configuration_phase() == ExchangePhase::CandidateComplete
            && c.bootstrap().queued_bootstrap() == 0
            && c.observation().pending_output_bytes == 0
    })?;
    let mut output = state.borrow().output.clone();
    let mut in_play = false;
    let mut play_ids = Vec::new();
    while !output.is_empty() {
        let parsed = decode_uncompressed(&output, FRAME)
            .map_err(show)?
            .ok_or("output frame")?;
        if in_play {
            play_ids.push(parsed.id);
        }
        if !in_play && parsed.id == 3 {
            assert!(parsed.payload.is_empty());
            in_play = true;
        }
        let consumed = parsed.consumed;
        output.drain(..consumed);
    }
    assert_eq!(
        play_ids,
        [
            0x32, 0x0a, 0x41, 0x6b, 0x49, 0x2c, 0x73, 0x63, 0x27, 0x82, 0x83, 0x60, 0x12, 0x0c,
            0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x0b
        ]
    );
    assert!(!connection.bootstrap().ready_for_actions());
    let settings = packet(
        0x0e,
        &[5, b'e', b'n', b'_', b'u', b's', 8, 0, 1, 127, 1, 0, 1, 2],
    )?;
    let mut input = settings.clone();
    input.extend(packet(0x0d, &[])?);
    input.extend(packet(0x0b, &1_f32.to_be_bytes())?);
    input.extend(packet(0x2c, &[])?);
    let ack = teleport::encode_accept(
        TeleportAccept {
            id: correction_id,
            position: start,
            yaw: 0.0,
            pitch: 0.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    input.extend(packet(0, ack.as_bytes())?);
    input.extend(settings);
    input.extend(packet(0x0d, &[])?);
    let destination = [start[0] + 0.25, start[1], start[2]];
    let movement = ServerboundGameplay::Move(Movement {
        position: Some(destination),
        rotation: None,
        flags: 1,
    });
    let body = gameplay::encode_serverbound(
        &movement,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    input.extend(packet(movement.id(), body.as_bytes())?);
    state.borrow_mut().input.push_back(input);
    drain_until(&mut connection, |c| c.observation().actions == 3)?;
    assert!(connection.bootstrap().ready_for_actions());
    assert_eq!(
        connection.bootstrap().gameplay().host().position(),
        destination
    );
    assert_eq!(state.borrow().play, 1);
    assert_eq!(state.borrow().actions, 3);
    assert!(connection.tick().map_err(show)?); // original loaded health output
    drain_until(&mut connection, |c| {
        c.observation().pending_output_bytes == 0 && c.bootstrap().queued_bootstrap() == 0
    })?;
    // Exercise the same new plumbing through the actual production core offer
    // and24-packet bootstrap, rather than only the smaller driver fixture.
    let mut scoped = Vec::new();
    for action in [1, 2] {
        let mut command = Vec::new();
        for value in [entity_id, action, 0] {
            let (bytes, length) = ironleaf_wire::primitive::encode_varint(value);
            command.extend_from_slice(&bytes[..length]);
        }
        scoped.extend(packet(0x2a, &command)?);
    }
    for (id, body) in [
        (0x2b, &[0x60][..]),
        (0x2e, &[][..]),
        (0x28, &[0][..]),
        (0x2f, &[0, 1, 0][..]),
        (0x13, &[0][..]),
        (0x12, &[0, 0, 0, 36, 0, 0, 0, 0][..]),
    ] {
        scoped.extend(packet(id, body)?);
    }
    let body = gameplay::encode_serverbound(
        &ServerboundGameplay::UseItem(gameplay::UseItem {
            hand: 0,
            sequence: 1,
            rotation: [0.0; 2],
        }),
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    scoped.extend(packet(0x43, body.as_bytes())?);
    state.borrow_mut().input.push_back(scoped);
    drain_until(&mut connection, |c| {
        c.observation().actions == 12
            && c.observation().pending_output_bytes == 0
            && c.bootstrap().gameplay().queued_outputs() == 0
    })?;
    assert_eq!(connection.bootstrap().gameplay().inventory_state(), 3);
    assert_eq!(
        connection.bootstrap().gameplay().host().position(),
        destination
    );
    assert_eq!(
        connection.bootstrap().gameplay().host().editor().revision(),
        0
    );
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()[0]
            .ok_or("stack")?
            .count(),
        8
    );
    assert_eq!(state.borrow().actions, 12);
    assert!(connection.tick().map_err(show)?); // Receipt proves refusal, not use.
    drain_until(&mut connection, |c| {
        c.observation().pending_output_bytes == 0 && c.bootstrap().gameplay().queued_outputs() == 0
    })?;
    connection.close();
    let ironleaf_integration::fractional_survival::FractionalSessionParts {
        editor,
        actor,
        cursor,
        motion,
        resources: _,
    } = connection
        .close_into_session_parts()
        .map_err(|_| "closed handback")?;
    assert!(motion.is_none());
    assert_eq!(
        actor
            .inventory
            .slots()
            .iter()
            .flatten()
            .map(|s| s.count())
            .sum::<u32>()
            + cursor.cursor().map_or(0, |s| s.count()),
        8
    );
    assert_eq!(editor.position().x, 0);
    assert_eq!(editor.position().z, 0);
    assert_eq!(state.borrow().drops, 1);
    Ok(())
}
