//! Original framed connection/model regressions, not an authenticated client or
//! server run. Trusted fixture custody follows the existing resource-motion test
//! profile; these tests do not claim earned crafting or native generation parity.
use ironleaf_host::{
    candidate_bootstrap::{
        BootstrapLimits, BootstrapSpec, CandidateBootstrap, MAXIMUM_BOOTSTRAP_BYTES,
    },
    candidate_chunk::CandidateChunkLimits,
    diagnostic_connection::{BoundedConnection, DiagnosticError, DiagnosticProgress},
    gameplay_slice::{GameplayMapping, GameplaySliceLimits, ToolProjection},
    slice::SliceHost,
    tick_scheduler::{SessionTickDriver, TickDecision},
};
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{FractionalSessionParts, ResourceModeConfig},
    mining_harvest::HarvestPolicy,
    mining_progress::MiningTiming,
    mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
    resource_custody::ResourceSessionSnapshot,
    section_projection::ProjectionCredits,
};
use ironleaf_java::{
    configuration::ConfigurationLimits,
    configuration_exchange::{ConfigurationExchange, ExchangeLimits},
    configuration_frame::CandidateConfigurationPayload,
    configuration_nested::{self, NestedLimits},
    driver::{BoundedTransport, CandidateTransport, ReadResult, TransportFault, WriteResult},
    gameplay::GameplayLimits,
    gameplay_inventory::InventoryLimits,
    play_controls::PLAYER_COMMAND_ID,
    play_player_input::PACKET_ID as PLAYER_INPUT_ID,
    teleport::{self, TeleportAccept, TeleportLimits},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_nbt::NbtLimits;
use ironleaf_session_policy::SessionPolicy;
use ironleaf_sim::{
    ground_items::GroundItems,
    ground_locomotion::GroundControls,
    inventory::{Inventory, InventorySession, ItemId, Stack, ToolWear},
    player_motion::{MotionProfile, MotionSnapshot},
};
use ironleaf_wire::frame::{FrameLimits, encode_uncompressed};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};
use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};

fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}

fn bootstrap(controls: GroundControls, jump_delay: u8) -> Result<CandidateBootstrap, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
        }
    }
    entries.sort_by_key(|entry| entry.0);
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(2),
            entries,
        },
        512,
    )
    .map_err(show)?;
    let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(23), 8).map_err(show)?))
        .map_err(show)?;
    inventory
        .set_slot(
            1,
            Some(Stack::tool(
                ItemId(24),
                ToolWear::new(0, 131).map_err(show)?,
            )),
        )
        .map_err(show)?;
    let ground = GroundItems::new(8, 128).map_err(show)?;
    let profile =
        MiningResourceProfile::new(BlockState(9), ItemId(23), 64, ItemId(24), 131).map_err(show)?;
    let ledger = MiningResources::fresh(
        profile,
        ResourceView {
            editor: &editor,
            inventory: &inventory,
            cursor: None,
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    let timing = MiningTiming::new(139, 10)
        .and_then(|timing| timing.with_delayed_completion(199, 14))
        .map_err(show)?;
    let config = ResourceModeConfig::new(
        profile,
        timing,
        HarvestPolicy {
            wear_cost: 1,
            pickup_delay: 2,
            maximum_staged_slots: 41,
            maximum_staged_entries: 512,
        },
        8,
        128,
        2.0,
    )
    .map_err(show)?;
    let host = SliceHost::restore_resource_mode(
        FractionalSessionParts {
            editor,
            actor: ActorState {
                position: BlockPos { x: 8, y: 1, z: 8 },
                inventory,
            },
            cursor: InventorySession::new(),
            motion: Some(MotionSnapshot {
                position: [8.5, 1.0, 8.5],
                vertical_velocity: 0.0,
                grounded: true,
                jump_held: controls.jump_requested,
                jump_delay,
                controls,
            }),
            resources: Some(ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?),
        },
        FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: -64,
            maximum_y: 319,
        },
        config,
        Some((MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(show)?, 0)),
    )
    .map_err(show)?
    .with_policy(SessionPolicy::Railway60)
    .map_err(show)?;
    CandidateBootstrap::new_resource_motion(
        host,
        GameplayMapping {
            default_state: BlockState(2),
            fill_state: BlockState(9),
            default_id: 0,
            fill_id: 14,
            item: ItemId(23),
            item_id: 62,
        },
        ToolProjection {
            item: ItemId(24),
            item_id: 1037,
            durability: 131,
        },
        BootstrapSpec {
            player_id: 1,
            seed: 0,
            sea_level: 63,
        },
        BootstrapLimits {
            maximum_bytes: MAXIMUM_BOOTSTRAP_BYTES,
            chunk: CandidateChunkLimits {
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
        },
        &mut ProjectionCredits {
            cells: 98304,
            comparisons: 196608,
        },
    )
    .map_err(show)
}

fn exchange() -> Result<ConfigurationExchange, String> {
    let limits = ExchangeLimits {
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
        maximum_validation_work: 1048576,
    };
    let packet = configuration_nested::decode_clientbound(
        7,
        &[1, b'r', 1, 1, b'a', 1, 10, 0],
        limits.nested,
    )
    .map_err(show)?;
    ConfigurationExchange::new(&[CandidateConfigurationPayload::Nested(packet)], limits)
        .map_err(show)
}

#[derive(Default)]
struct Trace {
    incoming: VecDeque<Vec<u8>>,
    output: Vec<u8>,
    write_cap: usize,
    play_entries: usize,
    actions: usize,
    drops: usize,
    fail_writes: bool,
    refuse_play: bool,
}
struct Script(Rc<RefCell<Trace>>);
impl Drop for Script {
    fn drop(&mut self) {
        self.0.borrow_mut().drops += 1;
    }
}
impl CandidateTransport for Script {
    fn read(&mut self, destination: &mut [u8]) -> Result<ReadResult, TransportFault> {
        let mut trace = self.0.borrow_mut();
        let Some(mut bytes) = trace.incoming.pop_front() else {
            return Ok(ReadResult::Pending);
        };
        let count = destination.len().min(bytes.len());
        destination[..count].copy_from_slice(&bytes[..count]);
        bytes.drain(..count);
        if !bytes.is_empty() {
            trace.incoming.push_front(bytes);
        }
        Ok(ReadResult::Bytes(count))
    }
    fn write(&mut self, source: &[u8]) -> Result<WriteResult, TransportFault> {
        let mut trace = self.0.borrow_mut();
        if trace.fail_writes {
            return Err(TransportFault);
        }
        let count = source.len().min(trace.write_cap);
        if count == 0 {
            return Ok(WriteResult::Pending);
        }
        trace.output.extend_from_slice(&source[..count]);
        Ok(WriteResult::Bytes(count))
    }
}
impl BoundedTransport for Script {
    fn stage_shutdown(&mut self, _: &[u8]) -> Result<(), TransportFault> {
        Ok(())
    }
    fn write_shutdown(&mut self, source: &[u8]) -> Result<WriteResult, TransportFault> {
        self.write(source)
    }
    fn begin_play(&mut self) -> Result<(), TransportFault> {
        let mut trace = self.0.borrow_mut();
        trace.play_entries += 1;
        if trace.refuse_play {
            Err(TransportFault)
        } else {
            Ok(())
        }
    }
    fn before_action(&mut self) -> Result<(), TransportFault> {
        self.0.borrow_mut().actions += 1;
        Ok(())
    }
}

fn pump(connection: &mut BoundedConnection<Script>) -> Result<(), String> {
    pump_with_buffered(connection, 0)
}
fn pump_with_buffered(
    connection: &mut BoundedConnection<Script>,
    expected_buffered: usize,
) -> Result<(), String> {
    for _ in 0..4096 {
        if matches!(
            connection.poll().map_err(show)?,
            DiagnosticProgress::Pending
        ) && connection.diagnostics().buffered_input_bytes == expected_buffered
            && connection.observation().pending_output_bytes == 0
            && connection.bootstrap().gameplay().queued_outputs() == 0
        {
            return Ok(());
        }
    }
    Err("bounded first-load pump exhausted".into())
}
fn frame(id: i32, payload: &[u8]) -> Result<Vec<u8>, String> {
    encode_uncompressed(
        id,
        payload,
        FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 5,
        },
    )
    .map_err(show)
}
fn inject(
    connection: &mut BoundedConnection<Script>,
    trace: &Rc<RefCell<Trace>>,
    id: i32,
    payload: &[u8],
) -> Result<(), String> {
    trace.borrow_mut().incoming.push_back(frame(id, payload)?);
    pump(connection)
}
fn loaded_pending() -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    loaded_pending_with_state(GroundControls::default(), 0)
}
fn unloaded(
    controls: GroundControls,
    jump_delay: u8,
) -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let trace = Rc::new(RefCell::new(Trace {
        write_cap: 127,
        ..Default::default()
    }));
    let mut connection = BoundedConnection::new_bounded(
        Script(trace.clone()),
        exchange()?,
        bootstrap(controls, jump_delay)?,
        Instant::now() + Duration::from_secs(77),
    )
    .map_err(show)?;
    pump(&mut connection)?;
    inject(&mut connection, &trace, 7, &[0])?;
    inject(&mut connection, &trace, 3, &[])?;
    assert!(!connection.bootstrap().loaded());
    assert!(!connection.bootstrap().batch_received());
    assert!(!connection.observation().play_started);
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .pending_teleport()
            .is_some()
    );
    Ok((connection, trace))
}
fn loaded_pending_with_state(
    controls: GroundControls,
    jump_delay: u8,
) -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let (mut connection, trace) = unloaded(controls, jump_delay)?;
    inject(&mut connection, &trace, 0x0b, &1_f32.to_be_bytes())?;
    inject(&mut connection, &trace, 0x2c, &[])?;
    assert!(connection.bootstrap().loaded());
    assert!(connection.bootstrap().batch_received());
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .pending_teleport()
            .is_some()
    );
    assert!(!connection.observation().play_started);
    assert!(!connection.bootstrap().ready_for_actions());
    assert_eq!(trace.borrow().play_entries, 0);
    Ok((connection, trace))
}

#[derive(Debug, PartialEq)]
struct Physical {
    motion: MotionSnapshot,
    tick: u64,
    actor_revision: u64,
    inventory: Inventory,
    world: ChunkSnapshot,
    world_revision: u64,
    resources: ResourceSessionSnapshot,
}
fn physical(connection: &BoundedConnection<Script>) -> Result<Physical, String> {
    let host = connection.bootstrap().gameplay().host();
    let actor = host.actor().map_err(show)?;
    Ok(Physical {
        motion: host.motion_snapshot().ok_or("motion")?,
        tick: host.motion_tick().ok_or("tick")?,
        actor_revision: actor.revision,
        inventory: actor.inventory.clone(),
        world: host.editor().capture_projection_source(512).map_err(show)?,
        world_revision: host.editor().revision(),
        resources: host.resource_snapshot().map_err(show)?.ok_or("resources")?,
    })
}
fn acknowledge(
    connection: &mut BoundedConnection<Script>,
    trace: &Rc<RefCell<Trace>>,
) -> Result<(), String> {
    let pending = connection
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("initial correction")?;
    let body = teleport::encode_accept(
        TeleportAccept {
            id: pending.id(),
            position: pending.position(),
            yaw: 0.0,
            pitch: 0.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    inject(connection, trace, 0, body.as_bytes())?;
    assert!(connection.bootstrap().ready_for_actions());
    assert!(connection.observation().play_started);
    assert_eq!(trace.borrow().play_entries, 1);
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(0)
    );
    Ok(())
}

#[test]
fn loaded_sprint_start_after_input_survives_initial_ack_without_early_effects() -> Result<(), String>
{
    let (mut connection, trace) = loaded_pending()?;
    let before = physical(&connection)?;
    let pending = connection.bootstrap().gameplay().pending_teleport();
    inject(&mut connection, &trace, PLAYER_INPUT_ID, &[0])?;
    inject(&mut connection, &trace, PLAYER_COMMAND_ID, &[1, 1, 0])?;
    assert_eq!(physical(&connection)?, before);
    assert_eq!(
        connection.bootstrap().gameplay().pending_teleport(),
        pending
    );
    assert_eq!(connection.bootstrap().gameplay().accepted_inputs(), 0);
    acknowledge(&mut connection, &trace)?;
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .ground_controls()
            .sprinting,
        "loaded sprint-start must survive the initial ACK gate"
    );
    Ok(())
}

#[test]
fn loaded_sprint_stop_after_input_survives_initial_ack_without_early_effects() -> Result<(), String>
{
    let (mut connection, trace) = loaded_pending()?;
    let before = physical(&connection)?;
    let pending = connection.bootstrap().gameplay().pending_teleport();
    inject(&mut connection, &trace, PLAYER_INPUT_ID, &[64])?;
    inject(&mut connection, &trace, PLAYER_COMMAND_ID, &[1, 2, 0])?;
    assert_eq!(physical(&connection)?, before);
    assert_eq!(
        connection.bootstrap().gameplay().pending_teleport(),
        pending
    );
    assert_eq!(connection.bootstrap().gameplay().accepted_inputs(), 0);
    acknowledge(&mut connection, &trace)?;
    assert!(
        !connection
            .bootstrap()
            .gameplay()
            .ground_controls()
            .sprinting,
        "loaded sprint-stop must survive the initial ACK gate"
    );
    Ok(())
}

#[test]
fn newer_full_input_and_latest_sprint_commands_keep_their_actual_arrival_order()
-> Result<(), String> {
    for (input, commands, final_input, expected) in [
        (0, vec![true], Some(0), false),
        (64, vec![false], Some(64), true),
        (0, vec![true, false, true], None, true),
        (64, vec![false, true, false], None, false),
    ] {
        let (mut connection, trace) = loaded_pending()?;
        let before = physical(&connection)?;
        inject(&mut connection, &trace, PLAYER_INPUT_ID, &[input])?;
        for active in commands {
            inject(
                &mut connection,
                &trace,
                PLAYER_COMMAND_ID,
                &[1, if active { 1 } else { 2 }, 0],
            )?;
            assert_eq!(physical(&connection)?, before);
        }
        if let Some(flags) = final_input {
            inject(&mut connection, &trace, PLAYER_INPUT_ID, &[flags])?;
        }
        assert_eq!(physical(&connection)?, before);
        acknowledge(&mut connection, &trace)?;
        assert_eq!(
            connection
                .bootstrap()
                .gameplay()
                .ground_controls()
                .sprinting,
            expected
        );
        assert_eq!(connection.bootstrap().gameplay().accepted_inputs(), 2);
    }
    Ok(())
}

#[test]
fn sprint_without_a_full_input_packet_preserves_existing_crouch_jump_and_delay()
-> Result<(), String> {
    for initial_sprint in [false, true] {
        let original = GroundControls {
            crouching: true,
            sprinting: initial_sprint,
            jump_requested: true,
        };
        let (mut connection, trace) = loaded_pending_with_state(original, 7)?;
        let before = physical(&connection)?;
        inject(
            &mut connection,
            &trace,
            PLAYER_COMMAND_ID,
            &[1, if initial_sprint { 2 } else { 1 }, 0],
        )?;
        assert_eq!(physical(&connection)?, before);
        acknowledge(&mut connection, &trace)?;
        let after = physical(&connection)?;
        assert_eq!(
            after.motion.controls,
            GroundControls {
                sprinting: !initial_sprint,
                ..original
            }
        );
        assert!(after.motion.jump_held);
        assert_eq!(after.motion.jump_delay, 7);
        assert_eq!(after.tick, 0);
        assert_eq!(after.inventory, before.inventory);
        assert_eq!(after.resources, before.resources);
        assert_eq!(after.world, before.world);
    }
    Ok(())
}

#[test]
fn absent_advisories_do_not_reset_existing_controls_or_jump_delay() -> Result<(), String> {
    let controls = GroundControls {
        crouching: true,
        sprinting: true,
        jump_requested: true,
    };
    let (mut connection, trace) = loaded_pending_with_state(controls, 7)?;
    let before = physical(&connection)?;
    acknowledge(&mut connection, &trace)?;
    assert_eq!(physical(&connection)?, before);
    assert_eq!(connection.bootstrap().gameplay().accepted_inputs(), 1);
    Ok(())
}

#[test]
fn sprint_commands_before_loaded_remain_discarded() -> Result<(), String> {
    for gate in 0..2 {
        let (mut connection, trace) = unloaded(GroundControls::default(), 0)?;
        let before = physical(&connection)?;
        if gate == 1 {
            inject(&mut connection, &trace, 0x0b, &1_f32.to_be_bytes())?;
        }
        inject(&mut connection, &trace, PLAYER_COMMAND_ID, &[1, 1, 0])?;
        assert_eq!(physical(&connection)?, before);
        if gate != 1 {
            inject(&mut connection, &trace, 0x0b, &1_f32.to_be_bytes())?;
        }
        inject(&mut connection, &trace, 0x2c, &[])?;
        acknowledge(&mut connection, &trace)?;
        assert!(
            !connection
                .bootstrap()
                .gameplay()
                .ground_controls()
                .sprinting
        );
        assert_eq!(connection.bootstrap().gameplay().accepted_inputs(), 1);
    }
    Ok(())
}

#[test]
fn loaded_sprint_retention_does_not_depend_on_batch_or_ack_arrival_order() -> Result<(), String> {
    for ack_first in [false, true] {
        let (mut connection, trace) = unloaded(GroundControls::default(), 0)?;
        let before = physical(&connection)?;
        inject(&mut connection, &trace, 0x2c, &[])?;
        if ack_first {
            let pending = connection
                .bootstrap()
                .gameplay()
                .pending_teleport()
                .ok_or("initial")?;
            let body = teleport::encode_accept(
                TeleportAccept {
                    id: pending.id(),
                    position: pending.position(),
                    yaw: 0.0,
                    pitch: 0.0,
                },
                TeleportLimits {
                    maximum_payload_bytes: 80,
                },
            )
            .map_err(show)?;
            inject(&mut connection, &trace, 0, body.as_bytes())?;
        }
        inject(&mut connection, &trace, PLAYER_COMMAND_ID, &[1, 1, 0])?;
        assert_eq!(physical(&connection)?, before);
        assert!(!connection.observation().play_started);
        assert_eq!(trace.borrow().play_entries, 0);
        inject(&mut connection, &trace, 0x0b, &1_f32.to_be_bytes())?;
        if !ack_first {
            acknowledge(&mut connection, &trace)?;
        }
        assert!(connection.observation().play_started);
        assert!(connection.bootstrap().ready_for_actions());
        assert_eq!(trace.borrow().play_entries, 1);
        assert!(
            connection
                .bootstrap()
                .gameplay()
                .ground_controls()
                .sprinting
        );
        let after = physical(&connection)?;
        assert_eq!(after.motion.position, before.motion.position);
        assert_eq!(after.tick, 0);
        assert_eq!(after.inventory, before.inventory);
        assert_eq!(after.world, before.world);
        assert_eq!(after.resources, before.resources);
    }
    Ok(())
}

fn advance_one_interval(connection: &mut BoundedConnection<Script>) -> Result<(), String> {
    let mut driver = SessionTickDriver::new(0, 2_000_000_000, 50_000_000).map_err(show)?;
    assert!(matches!(
        driver
            .poll(0, connection.scheduling_ready(), 0)
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));
    assert!(matches!(
        driver
            .poll(49_999_999, connection.scheduling_ready(), 0)
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(0)
    );
    for _ in 0..32 {
        assert!(matches!(
            driver
                .poll(
                    50_000_000,
                    connection.scheduling_ready(),
                    connection.bootstrap().gameplay().ground_tick()
                )
                .map_err(show)?,
            TickDecision::Ready(_)
        ));
        connection.tick().map_err(show)?;
        pump(connection)?;
        if connection.bootstrap().gameplay().ground_tick() == 1 {
            assert!(matches!(
                driver
                    .poll(50_000_000, connection.scheduling_ready(), 1)
                    .map_err(show)?,
                TickDecision::Wait { .. }
            ));
            return Ok(());
        }
    }
    Err("first interval did not finish exactly once".into())
}

#[test]
fn fragmented_and_coalesced_command_ack_release_sequences_grant_no_packet_time()
-> Result<(), String> {
    for split in 0..=56 {
        let (mut connection, trace) = loaded_pending()?;
        let before = physical(&connection)?;
        let pending = connection
            .bootstrap()
            .gameplay()
            .pending_teleport()
            .ok_or("initial")?;
        let ack = teleport::encode_accept(
            TeleportAccept {
                id: pending.id(),
                position: pending.position(),
                yaw: 0.0,
                pitch: 0.0,
            },
            TeleportLimits {
                maximum_payload_bytes: 80,
            },
        )
        .map_err(show)?;
        let mut bytes = frame(PLAYER_INPUT_ID, &[0x30])?;
        for action in [1, 2, 1] {
            bytes.extend(frame(PLAYER_COMMAND_ID, &[1, action, 0])?);
        }
        bytes.extend(frame(0, ack.as_bytes())?);
        bytes.extend(frame(PLAYER_INPUT_ID, &[0])?);
        assert_eq!(bytes.len(), 56, "literal full sequence byte count");
        let completed = [0, 3, 8, 13, 18, 53, 56]
            .into_iter()
            .filter(|boundary| *boundary <= split)
            .max()
            .ok_or("frame boundary")?;
        for (part, buffered) in [(&bytes[..split], split - completed), (&bytes[split..], 0)] {
            if !part.is_empty() {
                trace.borrow_mut().incoming.push_back(part.to_vec());
            }
            pump_with_buffered(&mut connection, buffered)?;
        }
        assert!(connection.observation().play_started);
        assert!(
            connection
                .bootstrap()
                .gameplay()
                .pending_teleport()
                .is_none()
        );
        assert_eq!(
            connection.bootstrap().gameplay().ground_controls(),
            GroundControls::default()
        );
        let after = physical(&connection)?;
        assert_eq!(after.tick, 0);
        assert_eq!(after.motion.position, before.motion.position);
        assert_eq!(after.inventory, before.inventory);
        assert_eq!(after.resources, before.resources);
        assert_eq!(after.world, before.world);
        assert_eq!(connection.bootstrap().gameplay().accepted_inputs(), 3);
        assert_eq!(trace.borrow().actions, 1);
        advance_one_interval(&mut connection)?;
        let stepped = physical(&connection)?;
        assert_eq!(stepped.tick, 1);
        assert_eq!(stepped.motion.position[1], 1.0);
        assert!(stepped.motion.grounded);
        assert_eq!(stepped.inventory, before.inventory);
        assert_eq!(stepped.world, before.world);
    }
    Ok(())
}

#[test]
fn malformed_or_foreign_sprint_commands_close_without_changing_legitimate_custody()
-> Result<(), String> {
    for payload in [
        &[2, 1, 0][..],
        &[1, 1, 1][..],
        &[1, 7, 0][..],
        &[1, 1][..],
        &[1, 1, 0, 0][..],
    ] {
        let (mut connection, trace) = loaded_pending()?;
        let before = physical(&connection)?;
        let pending = connection.bootstrap().gameplay().pending_teleport();
        assert!(inject(&mut connection, &trace, PLAYER_COMMAND_ID, payload).is_err());
        assert!(connection.is_closed());
        assert_eq!(physical(&connection)?, before);
        assert_eq!(
            connection.bootstrap().gameplay().pending_teleport(),
            pending
        );
        assert_eq!(trace.borrow().play_entries, 0);
        assert_eq!(trace.borrow().drops, 1);
    }
    Ok(())
}

#[test]
fn replacement_ack_and_pending_output_do_not_lose_or_admit_the_retained_intent()
-> Result<(), String> {
    let (mut connection, trace) = loaded_pending()?;
    let before = physical(&connection)?;
    let original = connection
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("initial")?;
    inject(&mut connection, &trace, PLAYER_INPUT_ID, &[0])?;
    inject(&mut connection, &trace, PLAYER_COMMAND_ID, &[1, 1, 0])?;
    let wrong = teleport::encode_accept(
        TeleportAccept {
            id: original.id() + 1,
            position: original.position(),
            yaw: 0.0,
            pitch: 0.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    trace.borrow_mut().write_cap = 0;
    trace
        .borrow_mut()
        .incoming
        .push_back(frame(0, wrong.as_bytes())?);
    connection.poll().map_err(show)?;
    let replacement = connection
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("replacement")?;
    assert_ne!(replacement.id(), original.id());
    for _ in 0..4 {
        assert_eq!(
            connection.poll().map_err(show)?,
            DiagnosticProgress::Pending
        );
        assert_eq!(physical(&connection)?, before);
        assert_eq!(
            connection.bootstrap().gameplay().pending_teleport(),
            Some(replacement)
        );
        assert!(!connection.observation().play_started);
    }
    assert!(matches!(
        connection.tick(),
        Err(DiagnosticError::Bootstrap(
            ironleaf_host::candidate_bootstrap::BootstrapError::OutputPending
        ))
    ));
    assert_eq!(physical(&connection)?, before);
    trace.borrow_mut().write_cap = 1;
    pump(&mut connection)?;
    let stale = teleport::encode_accept(
        TeleportAccept {
            id: original.id(),
            position: original.position(),
            yaw: 0.0,
            pitch: 0.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    inject(&mut connection, &trace, 0, stale.as_bytes())?;
    assert!(!connection.observation().play_started);
    assert_eq!(physical(&connection)?, before);
    acknowledge(&mut connection, &trace)?;
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .ground_controls()
            .sprinting
    );
    assert_eq!(physical(&connection)?.tick, 0);
    Ok(())
}

#[test]
fn failed_output_or_play_callback_cannot_publish_early_controls() -> Result<(), String> {
    for fail_output in [false, true] {
        let (mut connection, trace) = loaded_pending()?;
        let before = physical(&connection)?;
        let pending = connection
            .bootstrap()
            .gameplay()
            .pending_teleport()
            .ok_or("initial")?;
        inject(&mut connection, &trace, PLAYER_INPUT_ID, &[0])?;
        inject(&mut connection, &trace, PLAYER_COMMAND_ID, &[1, 1, 0])?;
        if fail_output {
            trace.borrow_mut().fail_writes = true;
        } else {
            trace.borrow_mut().refuse_play = true;
        }
        let body = teleport::encode_accept(
            TeleportAccept {
                id: pending.id() + i32::from(fail_output),
                position: pending.position(),
                yaw: 0.0,
                pitch: 0.0,
            },
            TeleportLimits {
                maximum_payload_bytes: 80,
            },
        )
        .map_err(show)?;
        assert!(inject(&mut connection, &trace, 0, body.as_bytes()).is_err());
        assert!(connection.is_closed());
        assert_eq!(physical(&connection)?, before);
        assert!(!connection.observation().play_started);
        assert_eq!(trace.borrow().drops, 1);
    }
    Ok(())
}
