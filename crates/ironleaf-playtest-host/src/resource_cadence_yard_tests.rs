//! Original finite RED reproductions through deployed-policy framed paths.
//! Synthetic delivery schedules are not captured client/network timing.
#[cfg(test)]
#[path = "playable_legacy_journey_tests.rs"]
mod playable_legacy_journey_tests;
use super::*;
use ironleaf_host::tick_scheduler::{SessionTickDriver, TickDecision};

fn ready_normal_region() -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let (exchange, bootstrap) =
        crate::assembly::assemble_normal_region_preview(SessionPolicy::Railway60)?;
    let expected_staged_bytes = bootstrap.staged_bytes();
    let frames = bootstrap.initial_packet_count() + 1;
    let configuration = exchange.output_plan();
    let framed_bytes = expected_staged_bytes + 10 * frames;
    assert!(configuration.total_bytes + framed_bytes + 4096 <= 768 * 1024);
    assert!(
        framed_bytes.div_ceil(4096)
            + frames
            + configuration.maximum_cipher_updates(4096).map_err(show)?
            + 1
            <= 256
    );
    assert!(bootstrap.has_ordered_region_loading());
    assert!(bootstrap.gameplay().host().editor().is_disposable_region());
    let trace = Rc::new(RefCell::new(Trace {
        cap: 4096,
        ..Trace::default()
    }));
    let now = Instant::now();
    let mut connection = BoundedConnection::new_bounded(
        Script(trace.clone()),
        exchange,
        bootstrap,
        now + Duration::from_secs(77),
    )
    .map_err(show)?;
    pump(&mut connection)?;
    inject(
        &mut connection,
        &trace,
        7,
        b"\x01\x09minecraft\x04core\x0426.3",
        true,
    )?;
    inject(&mut connection, &trace, 3, &[], true)?;
    let pending = connection
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("initial teleport")?;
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
    inject(&mut connection, &trace, 0, ack.as_bytes(), true)?;
    inject(&mut connection, &trace, 0x2c, &[], true)?;
    assert!(!connection.bootstrap().ready_for_actions());
    let mut count = 0;
    while !connection.bootstrap().batch_received() && count < 9 {
        assert!(!connection.observation().play_started);
        inject(&mut connection, &trace, 0x0b, &1_f32.to_be_bytes(), true)?;
        count += 1;
    }
    assert!(count > 1);
    assert!(connection.scheduling_ready());
    assert_eq!(connection.bootstrap().staged_bytes(), expected_staged_bytes);
    Ok((connection, trace))
}

#[test]
fn normal_region_private_assembly_acks_then_moves_and_places_across_east_seam() -> Result<(), String>
{
    use ironleaf_integration::{
        edit_owner::FULL_DEPTH_REGION_ENTRIES,
        normal_region::{AIR, GRASS, SURFACE},
    };
    use ironleaf_model::{BlockPos, ChunkPos};
    let (mut connection, trace) = ready_normal_region()?;
    {
        use ironleaf_integration::normal_region::{
            OAK_LEAVES, stage_disposable_editor_chunk_batch,
        };
        use ironleaf_java::core_profile::CandidateCoreProfile;
        use ironleaf_java::join::{JoinLimits, decode_join};
        use ironleaf_wire::frame::decode_uncompressed;
        let editor = connection.bootstrap().gameplay().host().editor();
        // Two exposed east-side leaf faces for a reproducible client check.
        for y in [61, 62] {
            assert_eq!(
                editor.block(BlockPos { x: 16, y, z: 7 }).map_err(show)?,
                OAK_LEAVES
            );
            assert_eq!(
                editor.block(BlockPos { x: 17, y, z: 7 }).map_err(show)?,
                AIR
            );
        }
        let expected = stage_disposable_editor_chunk_batch(
            editor,
            &CandidateCoreProfile::new().map_err(show)?,
            768 * 1024,
        )
        .map_err(show)?;
        let trace = trace.borrow();
        let mut input = trace.output.as_slice();
        let mut columns = std::collections::BTreeSet::new();
        let mut joined = false;
        let mut centered = false;
        while !input.is_empty() {
            let frame = decode_uncompressed(
                input,
                FrameLimits {
                    maximum_body_bytes: 131_072,
                    maximum_length_prefix_bytes: 5,
                },
            )
            .map_err(show)?
            .ok_or("partial output")?;
            input = &input[frame.consumed..];
            if frame.id == 0x32 {
                let join = decode_join(
                    frame.payload,
                    JoinLimits {
                        maximum_payload_bytes: 1024,
                        maximum_dimensions: 4,
                        maximum_identifier_bytes: 128,
                    },
                )
                .map_err(show)?;
                assert_eq!(join.fields().chunk_radius, 2);
                assert_eq!(join.fields().simulation_distance, 1);
                joined = true;
            } else if frame.id == 0x60 {
                assert!(joined && columns.is_empty());
                assert_eq!(frame.payload, &[0, 0]);
                centered = true;
            } else if frame.id == 0x2e {
                assert!(centered);
                let x = i32::from_be_bytes(frame.payload[..4].try_into().map_err(show)?);
                let z = i32::from_be_bytes(frame.payload[4..8].try_into().map_err(show)?);
                assert!(columns.insert((x, z)));
                let position = ChunkPos { x, z };
                assert_eq!(editor.contains_chunk(position), x.abs().max(z.abs()) <= 1);
                if let Some(resident) = expected.iter().find(|chunk| chunk.position == position) {
                    assert_eq!(
                        frame.payload, resident.payload,
                        "resident packet {position:?}"
                    );
                }
            }
        }
        assert!(joined);
        assert_eq!(
            columns,
            (-2..=2)
                .flat_map(|x| (-2..=2).map(move |z| (x, z)))
                .collect()
        );
    }
    let [x, y, z] = connection.bootstrap().gameplay().host().position();
    assert_eq!(x, 15.5);
    for step in 1..=2 {
        let event = ServerboundGameplay::Move(gameplay::Movement {
            position: Some([x + 0.3 * f64::from(step), y, z]),
            rotation: None,
            flags: 1,
        });
        let payload = gameplay::encode_serverbound(
            &event,
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
        inject(
            &mut connection,
            &trace,
            event.id(),
            payload.as_bytes(),
            true,
        )?;
        connection.tick().map_err(show)?;
        pump(&mut connection)?;
    }
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.motion_tick(), Some(2));
    assert!(host.position()[0] > 16.0);
    assert!(host.motion_snapshot().ok_or("motion")?.grounded);
    let floor = y as i32 - 1;
    let z = z.floor() as i32;
    let (support, target) = (17..=18)
        .flat_map(|x| (-1..=1).flat_map(move |dz| (-2..=2).map(move |dy| (x, dz, dy))))
        .find_map(|(x, dz, dy)| {
            let target = BlockPos {
                x,
                y: floor + dy + 1,
                z: z + dz,
            };
            let support = BlockPos {
                y: floor + dy,
                ..target
            };
            (host.editor().block(target) == Ok(AIR) && host.editor().block(support) == Ok(GRASS))
                .then_some((support, target))
        })
        .ok_or("placement cell in east resident")?;
    let event = ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
        hand: 0,
        sequence: 1,
        packed_position: ironleaf_java::packed_position::pack(support.x, support.y, support.z)
            .map_err(show)?,
        face: 1,
        relative_hit: [0.5; 3],
        inside: false,
        world_border_hit: false,
    });
    let payload = gameplay::encode_serverbound(
        &event,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    inject(
        &mut connection,
        &trace,
        event.id(),
        payload.as_bytes(),
        true,
    )?;
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.editor().block(target), Ok(SURFACE));
    assert_eq!(host.editor().revision(), 1);
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[0]
            .ok_or("starter stack")?
            .count(),
        7
    );
    assert!(
        host.editor()
            .capture_resident_projection_source(ChunkPos { x: 1, z: 0 }, FULL_DEPTH_REGION_ENTRIES)
            .map_err(show)?
            .entries
            .iter()
            .any(|(pos, state)| {
                i32::from(pos.x) == target.x - 16
                    && pos.y == target.y
                    && i32::from(pos.z) == target.z
                    && *state == SURFACE
            })
    );
    Ok(())
}

#[test]
fn normal_region_held_sprint_jump_queues_the_second_ascent_two_ticks_early() -> Result<(), String> {
    for release_at in [9, 10, 11] {
        let (mut connection, trace) = ready_normal_region()?;
        let [x, y, z] = connection.bootstrap().gameplay().host().position();
        inject(&mut connection, &trace, 0x2b, &[0x51], true)?;
        for _ in 0..release_at {
            connection.tick().map_err(show)?;
            pump(&mut connection)?;
        }
        let impulse = 0.41999998688697815;
        let second_y = y + impulse + (impulse - 0.08) * 0.9800000190734863;
        if release_at == 9 {
            send(
                &mut connection,
                &trace,
                ServerboundGameplay::Move(gameplay::Movement {
                    position: Some([x + 0.4, y + impulse, z]),
                    rotation: None,
                    flags: 0,
                }),
            )?;
            let gameplay = connection.bootstrap().gameplay();
            assert!(gameplay.pending_teleport().is_some());
            assert_eq!(gameplay.host().motion_tick(), Some(9));
            continue;
        }
        for position in [[x + 0.4, y + impulse, z], [x + 0.7, second_y, z]] {
            send(
                &mut connection,
                &trace,
                ServerboundGameplay::Move(gameplay::Movement {
                    position: Some(position),
                    rotation: None,
                    flags: 0,
                }),
            )?;
            assert!(
                connection
                    .bootstrap()
                    .gameplay()
                    .pending_teleport()
                    .is_none(),
                "early ascent was corrected at server tick {release_at}"
            );
        }
        for tick in (release_at + 1)..=14 {
            connection.tick().map_err(show)?;
            pump(&mut connection)?;
            let gameplay = connection.bootstrap().gameplay();
            let host = gameplay.host();
            assert_eq!(host.motion_tick(), Some(tick));
            assert!(
                gameplay.pending_teleport().is_none(),
                "corrected on tick {tick}"
            );
            let position = host.position();
            if tick <= 12 {
                assert_eq!(position[0], x);
                assert_eq!(host.motion_snapshot().ok_or("motion")?.grounded, tick == 12);
            } else if tick == 13 {
                assert_eq!(position, [x + 0.4, y + impulse, z]);
            } else {
                assert_eq!(position, [x + 0.7, second_y, z]);
                assert!(position[0] >= 16.0);
            }
        }
    }
    Ok(())
}

#[test]
fn normal_region_breaks_grass_and_harvests_generated_stone() -> Result<(), String> {
    use ironleaf_integration::normal_region::{AIR, GRASS, STONE};
    use ironleaf_model::BlockPos;
    let (mut connection, trace) = ready_normal_region()?;
    let grass = BlockPos { x: 16, y: 55, z: 4 };
    let stone = BlockPos { x: 18, y: 56, z: 3 };
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.editor().block(grass), Ok(GRASS));
    assert_eq!(host.editor().block(stone), Ok(STONE));
    assert_eq!(host.editor().block(BlockPos { z: 4, ..stone }), Ok(AIR));
    let start = host
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?
        .ledger;
    let dig = |at: BlockPos, action, sequence| {
        Ok::<_, String>(ServerboundGameplay::Action(gameplay::PlayerAction {
            action,
            sequence,
            packed_position: ironleaf_java::packed_position::pack(at.x, at.y, at.z)
                .map_err(show)?,
            face: 3,
        }))
    };
    send(&mut connection, &trace, dig(grass, 0, 1)?)?;
    send(&mut connection, &trace, dig(grass, 3, 2)?)?;
    let (_, attempt) = connection
        .bootstrap()
        .gameplay()
        .pending_mining_finish()
        .ok_or("delayed grass finish")?;
    assert_eq!(attempt.completion_at(), Some(17));
    for _ in 0..17 {
        step(&mut connection)?;
    }
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(grass),
        Ok(GRASS)
    );
    step(&mut connection)?;
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.editor().block(grass), Ok(AIR));
    assert!(host.ground_items().is_empty());

    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(1),
    )?;
    send(&mut connection, &trace, dig(stone, 0, 3)?)?;
    for _ in 0..11 {
        step(&mut connection)?;
    }
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(stone),
        Ok(STONE)
    );
    send(&mut connection, &trace, dig(stone, 3, 4)?)?;
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.editor().block(stone), Ok(AIR));
    assert_eq!(host.editor().revision(), 2);
    let [drop] = host.ground_items() else {
        return Err("one cobblestone drop expected".into());
    };
    assert_eq!(drop.position, stone);
    assert_eq!(drop.stack.item(), ItemId(23));
    assert_eq!(drop.stack.count(), 1);
    let pickaxe = host.actor().map_err(show)?.inventory.slots()[1].ok_or("pickaxe")?;
    assert_eq!(pickaxe.wear().ok_or("tool wear")?.damage(), 1);
    let after = host
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?
        .ledger;
    assert_eq!(after.material_budget, start.material_budget);
    assert_eq!(after.destroyed_material, start.destroyed_material + 1);
    assert_eq!(after.spent_wear, start.spent_wear + 1);
    Ok(())
}

fn legacy_ready() -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    legacy_ready_with_initial_input(&[])
}

fn legacy_ready_with_initial_input(
    inputs: &[u8],
) -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let (exchange, bootstrap) = crate::assembly::assemble_gameplay(
        SessionPolicy::Railway60,
        crate::gameplay_mode::GameplayMode::ResourceYardLegacy8 {
            profile: crate::assembly::resource_yard_motion_profile()?,
        },
    )?;
    assert_eq!(bootstrap.gameplay().mapping().fill_id, 14);
    assert_eq!(bootstrap.gameplay().mapping().item_id, 62);
    assert_eq!(
        bootstrap
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .max_count(),
        8
    );
    let trace = Rc::new(RefCell::new(Trace {
        cap: 127,
        ..Trace::default()
    }));
    let mut connection = BoundedConnection::new_bounded(
        Script(trace.clone()),
        exchange,
        bootstrap,
        Instant::now() + Duration::from_secs(77),
    )
    .map_err(show)?;
    pump(&mut connection)?;
    inject(
        &mut connection,
        &trace,
        7,
        b"\x01\x09minecraft\x04core\x0426.3",
        true,
    )?;
    inject(&mut connection, &trace, 3, &[], true)?;
    inject(&mut connection, &trace, 0x0b, &1f32.to_be_bytes(), true)?;
    inject(&mut connection, &trace, 0x2c, &[], true)?;
    for &flags in inputs {
        inject(
            &mut connection,
            &trace,
            ironleaf_java::play_player_input::PACKET_ID,
            &[flags],
            true,
        )?;
        assert!(!connection.observation().play_started);
        assert!(!connection.bootstrap().ready_for_actions());
        assert_eq!(
            connection.bootstrap().gameplay().host().motion_tick(),
            Some(0)
        );
        assert_eq!(
            connection.bootstrap().gameplay().host().position(),
            [8.5, 1.0, 8.5]
        );
    }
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
    inject(&mut connection, &trace, 0, ack.as_bytes(), true)?;
    assert!(connection.bootstrap().ready_for_actions());
    assert!(connection.scheduling_ready());
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .pending_teleport()
            .is_none()
    );
    assert_eq!(
        connection.bootstrap().gameplay().host().position(),
        [8.5, 1.0, 8.5]
    );
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(0)
    );
    trace.borrow_mut().cap = 4096;
    Ok((connection, trace))
}

#[test]
fn initial_held_jump_survives_loading_ack_without_granting_early_motion() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready_with_initial_input(&[0x10])?;
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .ground_controls()
            .jump_requested
    );
    connection.tick().map_err(show)?;
    pump(&mut connection)?;
    let motion = connection
        .bootstrap()
        .gameplay()
        .host()
        .motion_snapshot()
        .ok_or("motion")?;
    assert!(
        motion.position[1] > 1.0,
        "first admitted tick must use retained held jump"
    );
    assert!(!motion.grounded);
    assert!(trace.borrow().input.is_empty());
    Ok(())
}

#[test]
fn released_initial_jump_does_not_create_a_phantom_impulse() -> Result<(), String> {
    let (mut connection, _) = legacy_ready_with_initial_input(&[0x10, 0])?;
    connection.tick().map_err(show)?;
    assert_eq!(
        connection.bootstrap().gameplay().host().position(),
        [8.5, 1.0, 8.5]
    );
    Ok(())
}
fn movement(x: f64) -> ServerboundGameplay {
    ServerboundGameplay::Move(gameplay::Movement {
        position: Some([x, 1.0, 8.5]),
        rotation: None,
        flags: 0,
    })
}
fn dig(action: u8, sequence: i32) -> Result<ServerboundGameplay, String> {
    Ok(ServerboundGameplay::Action(gameplay::PlayerAction {
        action,
        sequence,
        packed_position: ironleaf_java::packed_position::pack(10, 0, 8).map_err(show)?,
        face: 1,
    }))
}

#[test]
fn due_interval_survives_actual_transport_backpressure() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    // One explicit setup interval stages the original health output. No client
    // packet is treated as time; the following clock starts from this model.
    connection.tick().map_err(show)?;
    trace.borrow_mut().cap = 0;
    assert!(matches!(
        connection.poll().map_err(show)?,
        DiagnosticProgress::Pending
    ));
    assert!(connection.observation().pending_output_bytes > 0);
    assert!(connection.scheduling_ready()); // The real native-loop predicate.
    let before = connection.bootstrap().gameplay().host().motion_tick();
    let mut driver = SessionTickDriver::new(0, 1_000_000_000, 50_000_000).map_err(show)?;
    assert!(matches!(
        driver
            .poll(
                0,
                connection.scheduling_ready(),
                connection.bootstrap().gameplay().ground_tick()
            )
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));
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
    // Actual BoundedConnection, not a fake tick callback, refuses the write.
    assert!(matches!(
        connection.tick(),
        Err(
            ironleaf_host::diagnostic_connection::DiagnosticError::Bootstrap(
                ironleaf_host::candidate_bootstrap::BootstrapError::OutputPending
            )
        )
    ));
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        before
    );
    trace.borrow_mut().cap = 1;
    pump(&mut connection)?;
    assert!(
        matches!(
            driver
                .poll(
                    51_000_000,
                    connection.scheduling_ready(),
                    connection.bootstrap().gameplay().ground_tick()
                )
                .map_err(show)?,
            TickDecision::Ready(_)
        ),
        "a real deferred step must retain its already-due server interval"
    );
    Ok(())
}

#[test]
fn due_interval_survives_actual_correction_ack_readiness_gate() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    let mut gated = SessionTickDriver::new(0, 1_000_000_000, 50_000_000).map_err(show)?;
    assert!(matches!(
        gated
            .poll(
                0,
                connection.scheduling_ready(),
                connection.bootstrap().gameplay().ground_tick()
            )
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));
    // Intentionally excessive motion requires the existing correction protocol.
    send(&mut connection, &trace, movement(9.5))?;
    assert!(!connection.scheduling_ready());
    let pending = connection
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("correction")?;
    assert!(matches!(
        gated
            .poll(
                50_000_000,
                connection.scheduling_ready(),
                connection.bootstrap().gameplay().ground_tick()
            )
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));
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
    inject(&mut connection, &trace, 0, ack.as_bytes(), true)?;
    assert!(connection.scheduling_ready());
    assert!(
        matches!(
            gated
                .poll(
                    51_000_000,
                    connection.scheduling_ready(),
                    connection.bootstrap().gameplay().ground_tick()
                )
                .map_err(show)?,
            TickDecision::Ready(_)
        ),
        "readiness must not consume an uncommitted interval"
    );
    Ok(())
}

#[test]
fn two_framed_normal_walk_segments_in_one_burst_use_two_trusted_intervals() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    let mut burst = Vec::new();
    for x in [8.7, 8.9] {
        let packet = movement(x);
        let body = gameplay::encode_serverbound(
            &packet,
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
        burst.extend(frame(packet.id(), body.as_bytes())?);
    }
    trace.borrow_mut().input.push_back(burst);
    pump(&mut connection)?;
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(0),
        "packets alone grant no server time"
    );
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .pending_teleport()
            .is_none(),
        "two individually valid walking segments must queue without a false correction"
    );
    step(&mut connection)?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("motion")?
            .position,
        [8.7, 1.0, 8.5]
    );
    step(&mut connection)?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("motion")?
            .position,
        [8.9, 1.0, 8.5]
    );
    Ok(())
}

#[test]
fn within_reach_validated_cell_crossing_keeps_original_mining_deadline_and_single_effect()
-> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(1),
    )?;
    for x in [8.7, 8.9] {
        send(&mut connection, &trace, movement(x))?;
        step(&mut connection)?;
    }
    let original = connection
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .revision;
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(2)
    );
    send(&mut connection, &trace, dig(0, 1)?)?;
    send(&mut connection, &trace, movement(9.1))?;
    step(&mut connection)?;
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .revision,
        original + 1
    );
    for _ in 0..9 {
        step(&mut connection)?;
    }
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(12)
    );
    send(&mut connection, &trace, dig(3, 2)?)?;
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[1]
            .and_then(|stack| stack.wear())
            .map(|wear| wear.damage()),
        Some(1),
        "the same validated within-reach walk must not restart a legitimate mining attempt"
    );
    assert_eq!(host.ground_items().len(), 1);
    assert_eq!(
        host.editor()
            .block(ironleaf_model::BlockPos { x: 10, y: 0, z: 8 })
            .map_err(show)?,
        ironleaf_model::BlockState(2)
    );
    Ok(())
}

fn queued_controls_transition(before: u8, after: u8, x: f64) -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    inject(&mut connection, &trace, 0x2b, &[before], true)?;
    send(&mut connection, &trace, movement(x))?;
    inject(&mut connection, &trace, 0x2b, &[after], true)?;
    let current = connection.bootstrap().gameplay().ground_controls();
    assert_eq!(current.sprinting, after & 64 != 0);
    assert_eq!(current.crouching, after & 32 != 0);
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(0)
    );
    step(&mut connection)?;
    let gameplay = connection.bootstrap().gameplay();
    assert!(
        gameplay.pending_teleport().is_none(),
        "a validated earlier movement segment must retain its original controls"
    );
    assert_eq!(gameplay.host().motion_tick(), Some(1));
    assert_eq!(gameplay.host().position(), [x, 1.0, 8.5]);
    assert_eq!(
        gameplay.ground_controls(),
        current,
        "completing the earlier segment must also retain the later accepted control intent"
    );
    Ok(())
}

#[test]
fn queued_sprint_then_walk_keeps_earlier_sprint_allowance_and_later_walk_intent()
-> Result<(), String> {
    queued_controls_transition(64, 0, 8.9)
}

#[test]
fn queued_crouch_then_stand_keeps_both_accepted_intents_in_order() -> Result<(), String> {
    queued_controls_transition(32, 0, 8.6)
}

#[test]
fn queued_walk_then_crouch_keeps_earlier_walk_allowance_and_later_stance() -> Result<(), String> {
    queued_controls_transition(0, 32, 8.7)
}

fn driven_interval(
    connection: &mut BoundedConnection<Script>,
    driver: &mut SessionTickDriver,
    now: &mut u64,
) -> Result<(), String> {
    let before = connection.bootstrap().gameplay().ground_tick();
    *now += 50_000_000;
    for _ in 0..32 {
        match driver
            .poll(
                *now,
                connection.scheduling_ready(),
                connection.bootstrap().gameplay().ground_tick(),
            )
            .map_err(show)?
        {
            TickDecision::Ready(_) => {
                connection.tick().map_err(show)?;
                pump(connection)?;
            }
            other => return Err(format!("uncommitted due interval: {other:?}")),
        }
        if connection.bootstrap().gameplay().ground_tick() == before + 1 {
            assert!(matches!(
                driver
                    .poll(*now, connection.scheduling_ready(), before + 1)
                    .map_err(show)?,
                TickDecision::Wait { .. }
            ));
            return Ok(());
        }
    }
    Err("bounded interval failed to commit".into())
}

#[test]
fn shared_clock_controls_walk_mine_collect_build_and_record_reconnect() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    let mut driver = SessionTickDriver::new(0, 10_000_000_000, 50_000_000).map_err(show)?;
    let mut now = 0;
    assert!(matches!(
        driver
            .poll(now, connection.scheduling_ready(), 0)
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));
    for (before, after, x) in [(64, 0, 8.9), (0, 32, 9.1), (32, 0, 9.2)] {
        inject(&mut connection, &trace, 0x2b, &[before], true)?;
        send(&mut connection, &trace, movement(x))?;
        inject(&mut connection, &trace, 0x2b, &[after], true)?;
        driven_interval(&mut connection, &mut driver, &mut now)?;
        assert_eq!(
            connection.bootstrap().gameplay().host().position(),
            [x, 1.0, 8.5]
        );
        assert!(
            connection
                .bootstrap()
                .gameplay()
                .pending_teleport()
                .is_none()
        );
    }
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(1),
    )?;
    send(&mut connection, &trace, dig(0, 1)?)?;
    let mut burst = Vec::new();
    for x in [9.4, 9.6] {
        let packet = movement(x);
        let body = gameplay::encode_serverbound(
            &packet,
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
        burst.extend(frame(packet.id(), body.as_bytes())?);
    }
    trace.borrow_mut().input.push_back(burst);
    pump(&mut connection)?;
    assert_eq!(connection.bootstrap().gameplay().ground_tick(), 3);
    for _ in 0..10 {
        driven_interval(&mut connection, &mut driver, &mut now)?;
    }
    assert_eq!(connection.bootstrap().gameplay().ground_tick(), 13);
    send(&mut connection, &trace, dig(3, 2)?)?;
    let target = BlockPos { x: 10, y: 0, z: 8 };
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.editor().block(target).map_err(show)?, BlockState(2));
    assert_eq!(host.ground_items().len(), 1);
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[1]
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(1)
    );
    for _ in 0..11 {
        driven_interval(&mut connection, &mut driver, &mut now)?;
    }
    let host = connection.bootstrap().gameplay().host();
    assert!(host.ground_items().is_empty());
    let material_units: u64 = host
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .flatten()
        .filter(|stack| stack.wear().is_none())
        .map(|stack| u64::from(stack.count()))
        .sum();
    assert_eq!(material_units, 9);
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(0),
    )?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
            hand: 0,
            packed_position: ironleaf_java::packed_position::pack(10, -1, 8).map_err(show)?,
            face: 1,
            relative_hit: [0.5; 3],
            inside: false,
            world_border_hit: false,
            sequence: 3,
        }),
    )?;
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.editor().block(target).map_err(show)?, BlockState(9));
    let inventory = host.actor().map_err(show)?.inventory.clone();
    assert_eq!(
        inventory
            .slots()
            .iter()
            .flatten()
            .filter(|stack| stack.wear().is_none())
            .map(|stack| u64::from(stack.count()))
            .sum::<u64>(),
        8
    );
    let position = host.position();
    let resources = host.resource_snapshot().map_err(show)?;
    let saved =
        SessionCustody::from_motion_parts(connection.close_into_session_parts().map_err(show)?, ID);
    assert_eq!(saved.item_count(), 9);
    let bytes = ironleaf_storage::playable::encode_playable_record(&record(&saved)?, LIMITS)
        .map_err(show)?;
    let parsed =
        ironleaf_storage::playable::decode_playable_record(&bytes, LIMITS).map_err(show)?;
    let restored = SessionCustody::from_record(&parsed, 1).map_err(show)?;
    let (_, template) = crate::assembly::assemble_gameplay(
        SessionPolicy::Railway60,
        crate::gameplay_mode::GameplayMode::ResourceYardLegacy8 {
            profile: crate::assembly::resource_yard_motion_profile()?,
        },
    )?;
    let mut resumed = crate::assembly::bootstrap_from_template(&restored, &template)?;
    assert_eq!(
        resumed
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?,
        resources
    );
    assert_eq!(
        resumed.gameplay().host().actor().map_err(show)?.inventory,
        &inventory
    );
    assert_eq!(resumed.gameplay().host().position(), position);
    assert_eq!(
        resumed
            .gameplay()
            .host()
            .editor()
            .block(target)
            .map_err(show)?,
        BlockState(9)
    );
    assert!(!resumed.ready_for_actions());
    ready_bootstrap(&mut resumed)?;
    assert!(resumed.ready_for_actions());
    assert_eq!(
        resumed.gameplay().host().actor().map_err(show)?.inventory,
        &inventory
    );
    Ok(())
}

#[test]
fn replayed_finish_refuses_and_terminal_custody_keeps_one_effect() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(1),
    )?;
    send(&mut connection, &trace, dig(0, 1)?)?;
    for _ in 0..10 {
        step(&mut connection)?;
    }
    send(&mut connection, &trace, dig(3, 2)?)?;
    assert!(send(&mut connection, &trace, dig(3, 2)?).is_err());
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(host.ground_items().len(), 1);
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[1]
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(1)
    );
    let parts = connection.close_into_session_parts().map_err(show)?;
    let resources = parts.resources.ok_or("retained resources")?;
    assert_eq!(resources.ground.entries.len(), 1);
    assert_eq!(resources.ledger.spent_wear, 1);
    Ok(())
}

fn mining_guard_fixture() -> Result<
    (
        ironleaf_integration::fractional_survival::FractionalSurvival,
        ironleaf_integration::mining_progress::MiningProgress,
    ),
    String,
> {
    use ironleaf_integration::{
        fractional_survival::FractionalSurvival, mining_progress::MiningProgress,
    };
    let (connection, _) = legacy_ready()?;
    let host = connection.bootstrap().gameplay().host();
    let config = host.resource_config().ok_or("resource config")?;
    let context = host.context();
    let parts = connection.close_into_session_parts().map_err(show)?;
    let mut owner = FractionalSurvival::restore_resource_mode(
        parts,
        context,
        config,
        Some((crate::assembly::resource_yard_motion_profile()?, 0)),
    )
    .map_err(show)?;
    let mut progress = MiningProgress::new(config.profile(), config.timing());
    progress.select_slot(1).map_err(show)?;
    for tick in 1..=2 {
        let ar = owner.actor().map_err(show)?.revision;
        let wr = owner.editor().revision();
        owner
            .prepare_motion_step_with_mining(&mut progress, (ar, wr), tick, [0.2, 0.0], 256, None)
            .map_err(show)?
            .commit();
    }
    owner
        .prepare_mining_start(&mut progress, 1, BlockPos { x: 10, y: 0, z: 8 })
        .map_err(show)?
        .commit()
        .map_err(show)?;
    Ok((owner, progress))
}

#[test]
fn actual_motion_mining_guard_discard_and_refusals_preserve_every_owner() -> Result<(), String> {
    let (mut owner, mut progress) = mining_guard_fixture()?;
    // Include an already receipted early finish in the retained history.
    owner
        .prepare_pending_mining_finish(&mut progress, 2, BlockPos { x: 10, y: 0, z: 8 })
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let before = (
        owner.motion_snapshot(),
        owner.motion_tick(),
        owner.position(),
        owner.actor().map_err(show)?.revision,
        owner.actor().map_err(show)?.inventory.clone(),
        owner.resource_snapshot().map_err(show)?,
        progress.attempt(),
        progress.pending_finish(),
        progress.last_sequence(),
        progress.pending_ack(),
    );
    let ar = before.3;
    let wr = owner.editor().revision();
    for (actor, world, tick, budget) in [
        (ar + 1, wr, 3, 256),
        (ar, wr + 1, 3, 256),
        (ar, wr, 2, 256),
        (ar, wr, 4, 256),
        (ar, wr, 3, 0),
    ] {
        assert!(
            owner
                .prepare_motion_step_with_mining(
                    &mut progress,
                    (actor, world),
                    tick,
                    [0.2, 0.0],
                    budget,
                    None
                )
                .is_err()
        );
    }
    let prepared = owner
        .prepare_motion_step_with_mining(&mut progress, (ar, wr), 3, [0.2, 0.0], 256, None)
        .map_err(show)?;
    assert_eq!(prepared.preview().actor_revision, ar + 1);
    prepared.discard(); // Denied output admission publishes no prepared owner.
    assert_eq!(
        (
            owner.motion_snapshot(),
            owner.motion_tick(),
            owner.position(),
            owner.actor().map_err(show)?.revision,
            owner.actor().map_err(show)?.inventory.clone(),
            owner.resource_snapshot().map_err(show)?,
            progress.attempt(),
            progress.pending_finish(),
            progress.last_sequence(),
            progress.pending_ack()
        ),
        before
    );
    owner
        .prepare_motion_step_with_mining(&mut progress, (ar, wr), 3, [0.2, 0.0], 256, None)
        .map_err(show)?
        .commit();
    let old = before.6.ok_or("original attempt")?;
    let next = progress.attempt().ok_or("continued attempt")?;
    assert_eq!(
        (
            next.started_at(),
            next.ready_at(),
            next.completion_at(),
            next.held(),
            next.selected_slot()
        ),
        (2, 12, Some(16), old.held(), 1)
    );
    assert_eq!(next.custody().actor_revision, ar + 1);
    assert_eq!(next.custody().target, old.custody().target);
    assert_eq!(next.custody().world_revision, old.custody().world_revision);
    assert_eq!(
        (progress.last_sequence(), progress.pending_ack()),
        (Some(2), Some(2))
    );
    assert_eq!(
        progress.pending_finish().map(|(sequence, _)| sequence),
        Some(2)
    );
    Ok(())
}

#[test]
fn motion_continuity_cannot_rescue_generic_stale_actor_or_selection_change() -> Result<(), String> {
    for selection in [false, true] {
        let (mut owner, mut progress) = mining_guard_fixture()?;
        let old = progress.attempt().ok_or("attempt")?;
        let ar = owner.actor().map_err(show)?.revision;
        let wr = owner.editor().revision();
        if selection {
            progress.select_slot(0).map_err(show)?;
            progress.select_slot(1).map_err(show)?;
        }
        // The old generic API deliberately does not convey mining continuity.
        owner
            .prepare_motion_step(ar, wr, 3, [0.2, 0.0], 256)
            .map_err(show)?
            .commit();
        let actual = owner.actor().map_err(show)?.revision;
        assert_eq!(actual, ar + 1);
        owner
            .prepare_motion_step_with_mining(&mut progress, (actual, wr), 4, [0.0; 2], 256, None)
            .map_err(show)?
            .commit();
        if selection {
            assert_eq!(progress.attempt(), None);
        } else {
            assert_eq!(progress.attempt(), Some(old));
        }
        assert_eq!(progress.last_sequence(), Some(1));
        assert_eq!(owner.ground_items().len(), 0);
        assert_eq!(
            owner.actor().map_err(show)?.inventory.slots()[1]
                .and_then(|s| s.wear())
                .map(|w| w.damage()),
            Some(0)
        );
    }
    Ok(())
}

#[test]
fn validated_walk_out_of_reach_cancels_progress_without_restricting_movement() -> Result<(), String>
{
    let (mut owner, mut progress) = mining_guard_fixture()?;
    for tick in 3..=9 {
        let ar = owner.actor().map_err(show)?.revision;
        let wr = owner.editor().revision();
        owner
            .prepare_motion_step_with_mining(&mut progress, (ar, wr), tick, [-0.3, 0.0], 256, None)
            .map_err(show)?
            .commit();
    }
    assert!(owner.position()[0] < 7.0);
    assert_eq!(owner.motion_tick(), Some(9));
    assert_eq!(progress.attempt(), None);
    assert_eq!(progress.pending_finish(), None);
    assert_eq!(
        (progress.last_sequence(), progress.pending_ack()),
        (Some(1), Some(1))
    );
    assert_eq!(owner.ground_items().len(), 0);
    Ok(())
}

#[test]
fn airborne_mining_retimes_original_custody_and_discard_grants_no_credit() -> Result<(), String> {
    use ironleaf_sim::ground_locomotion::GroundControls;
    let (mut owner, mut progress) = mining_guard_fixture()?;
    let target = BlockPos { x: 10, y: 0, z: 8 };
    owner
        .prepare_pending_mining_finish(&mut progress, 2, target)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let original = progress.attempt().ok_or("attempt")?;
    assert_eq!(
        (
            original.started_at(),
            original.ready_at(),
            original.completion_at()
        ),
        (2, 12, Some(16))
    );
    owner
        .prepare_motion_controls(GroundControls {
            jump_requested: true,
            ..Default::default()
        })
        .map_err(show)?
        .commit();
    let ar = owner.actor().map_err(show)?.revision;
    let wr = owner.editor().revision();
    let before = owner.motion_snapshot();
    let preview = owner
        .prepare_motion_step_with_mining(&mut progress, (ar, wr), 3, [0.0; 2], 256, None)
        .map_err(show)?;
    assert!(preview.preview().motion.jumped);
    preview.discard();
    assert_eq!(owner.motion_snapshot(), before);
    assert_eq!(owner.motion_tick(), Some(2));
    assert_eq!(progress.attempt(), Some(original));
    owner
        .prepare_motion_step_with_mining(&mut progress, (ar, wr), 3, [0.0; 2], 256, None)
        .map_err(show)?
        .commit();
    let air = progress.attempt().ok_or("airborne custody retained")?;
    assert_eq!(
        (air.started_at(), air.ready_at(), air.completion_at()),
        (2, 54, Some(76))
    );
    assert_eq!(
        (air.selected_slot(), air.held(), air.custody().target),
        (original.selected_slot(), original.held(), target)
    );
    assert_eq!(progress.pending_finish().map(|p| p.0), Some(2));
    owner
        .prepare_motion_controls(GroundControls::default())
        .map_err(show)?
        .commit();
    let mut landed = false;
    for tick in 4..=18 {
        let ar = owner.actor().map_err(show)?.revision;
        owner
            .prepare_motion_step_with_mining(&mut progress, (ar, wr), tick, [0.0; 2], 256, None)
            .map_err(show)?
            .commit();
        if owner.motion_snapshot().is_some_and(|s| s.grounded) {
            landed = true;
            break;
        }
    }
    assert!(landed);
    let ground = progress.attempt().ok_or("landed custody retained")?;
    assert_eq!(
        (
            ground.started_at(),
            ground.ready_at(),
            ground.completion_at()
        ),
        (2, 12, Some(16))
    );
    assert_eq!(progress.last_sequence(), Some(2));
    assert!(owner.ground_items().is_empty());
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[1]
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(0)
    );
    Ok(())
}

#[test]
fn framed_jump_dig_and_early_stop_complete_once_after_landing() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready()?;
    send(
        &mut connection,
        &trace,
        ServerboundGameplay::SelectedSlot(1),
    )?;
    inject(&mut connection, &trace, 0x2b, &[0x10], true)?;
    step(&mut connection)?;
    assert!(
        !connection
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("motion")?
            .grounded
    );
    send(&mut connection, &trace, dig(0, 1)?)?;
    let start = connection
        .diagnostics()
        .last_mining_action
        .ok_or("start trace")?;
    assert_eq!(
        (start.selected, start.grounded, start.outcome),
        (1, Some(false), "accepted")
    );
    assert_eq!(start.attempt.ok_or("air start")?.ready_at(), 53);
    send(&mut connection, &trace, dig(3, 2)?)?;
    assert_eq!(
        connection
            .diagnostics()
            .last_mining_action
            .ok_or("finish trace")?
            .outcome,
        "accepted"
    );
    inject(&mut connection, &trace, 0x2b, &[0], true)?;
    // No effect at early STOP, nor on any interval before the committed
    // full threshold is serviced. Final-only conservation cannot prove this.
    for index in 0..=14 {
        let host = connection.bootstrap().gameplay().host();
        assert_eq!(
            host.editor()
                .block(BlockPos { x: 10, y: 0, z: 8 })
                .map_err(show)?,
            BlockState(9),
            "premature block mutation at index{index}"
        );
        assert!(
            host.ground_items().is_empty(),
            "premature drop at index{index}"
        );
        assert_eq!(
            host.actor().map_err(show)?.inventory.slots()[1]
                .and_then(|s| s.wear())
                .map(|w| w.damage()),
            Some(0),
            "premature wear at index{index}"
        );
        if index != 14 {
            step(&mut connection)?;
        }
    }
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(15)
    );
    // Completion observes the already committed full threshold, then owes the
    // next interval. Neither early STOP nor publishing the effect supplies time.
    step(&mut connection)?;
    let host = connection.bootstrap().gameplay().host();
    assert_eq!(
        host.editor()
            .block(BlockPos { x: 10, y: 0, z: 8 })
            .map_err(show)?,
        BlockState(2)
    );
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[1]
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(1)
    );
    assert_eq!(host.ground_items().len(), 1);
    Ok(())
}

#[test]
fn released_after_loading_ack_before_first_earned_interval_does_not_jump() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready_with_initial_input(&[0x10])?;
    inject(&mut connection, &trace, 0x2b, &[0], true)?;
    assert_eq!(
        connection.bootstrap().gameplay().host().motion_tick(),
        Some(0)
    );
    step(&mut connection)?;
    assert_eq!(
        connection.bootstrap().gameplay().host().position(),
        [8.5, 1.0, 8.5]
    );
    assert!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("motion")?
            .grounded
    );
    Ok(())
}

#[test]
fn framed_held_jump_repeats_across_landings_without_packet_time_credit() -> Result<(), String> {
    let (mut connection, trace) = legacy_ready_with_initial_input(&[0x10])?;
    let mut driver = SessionTickDriver::new(0, 5_000_000_000, 50_000_000).map_err(show)?;
    let mut now = 0;
    assert!(matches!(
        driver
            .poll(0, connection.scheduling_ready(), 0)
            .map_err(show)?,
        TickDecision::Wait { .. }
    ));
    let mut previous_grounded = true;
    let mut launches = 0;
    for tick in 1..=40 {
        let before = connection.bootstrap().gameplay().host().motion_snapshot();
        // Repeated held advisories introduce no new rising edge or interval.
        for _ in 0..2 {
            inject(&mut connection, &trace, 0x2b, &[0x10], true)?;
        }
        assert_eq!(
            connection.bootstrap().gameplay().host().motion_snapshot(),
            before
        );
        assert_eq!(
            connection.bootstrap().gameplay().host().motion_tick(),
            Some(tick - 1)
        );
        driven_interval(&mut connection, &mut driver, &mut now)?;
        let current = connection
            .bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("motion")?;
        if previous_grounded && !current.grounded {
            launches += 1;
        }
        previous_grounded = current.grounded;
        assert!(
            connection
                .bootstrap()
                .gameplay()
                .pending_teleport()
                .is_none()
        );
        assert_eq!(
            connection.bootstrap().gameplay().host().motion_tick(),
            Some(tick)
        );
    }
    assert!(
        launches >= 2,
        "framed held input must launch again after authoritative landing"
    );
    assert_eq!(
        connection
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()[1]
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(0)
    );
    Ok(())
}
