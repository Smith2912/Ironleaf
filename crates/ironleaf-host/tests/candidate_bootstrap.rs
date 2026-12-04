//! Original bounded whole-assembly fixtures, no reference/client/service execution.
use ironleaf_host::{
    candidate_bootstrap::*,
    gameplay_slice::*,
    slice::{NetworkRefusal, SliceHost},
};
use ironleaf_integration::{
    flat_initialization::FlatContext,
    section_projection::{MapLimits, ProjectionCredits, StateMapping, StateRegistryMap},
    survival_slice::initialize_survival_slice,
};
use ironleaf_java::{
    bootstrap_state::{BootstrapState, BootstrapStateLimits, decode_state},
    gameplay::{self, GameplayLimits, Movement, PlayerAction, ServerboundGameplay, UseItemOn},
    gameplay_inventory::{InventoryLimits, InventoryPayload, decode_inventory_payload},
    join::{JoinLimits, decode_join},
    teleport::{self, TeleportAccept, TeleportLimits},
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_sim::inventory::ItemId;
use ironleaf_world::flat::{FlatCredits, FlatLimits, FlatSpec};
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
fn drain(owner: &mut CandidateBootstrap) -> Vec<BootstrapOutput> {
    let mut packets = Vec::new();
    while let Some(p) = owner.pop_output() {
        packets.push(p);
    }
    packets
}
fn send(
    owner: &mut CandidateBootstrap,
    value: ServerboundGameplay,
) -> Result<BootstrapReport, String> {
    let p = gameplay::encode_serverbound(&value, limits().gameplay.gameplay).map_err(show)?;
    owner
        .trusted_payload(value.id(), p.as_bytes())
        .map_err(show)
}
fn ack(
    owner: &mut CandidateBootstrap,
    id: i32,
    position: [f64; 3],
) -> Result<BootstrapReport, String> {
    let p = teleport::encode_accept(
        TeleportAccept {
            id,
            position,
            yaw: 0.0,
            pitch: 0.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    owner.trusted_payload(0, p.as_bytes()).map_err(show)
}
fn load(owner: &mut CandidateBootstrap) -> Result<(), String> {
    owner
        .trusted_payload(0x0b, &1.0_f32.to_be_bytes())
        .map_err(show)?;
    owner.trusted_payload(0x2c, &[]).map_err(show)?;
    let id = owner.gameplay().pending_teleport().ok_or("pending")?.id();
    let position = owner.gameplay().host().position();
    ack(owner, id, position)?;
    Ok(())
}
#[test]
fn coherent_initial_packets_and_loading_controls_bind_the_same_authoritative_model()
-> Result<(), String> {
    let mut owner = fixture()?;
    assert!(matches!(
        owner.trusted_payload(0x2c, &[]),
        Err(BootstrapError::OutputPending)
    ));
    let packets = drain(&mut owner);
    assert_eq!(packets.len(), 24);
    assert_eq!(
        packets.iter().map(|p| p.id()).collect::<Vec<_>>(),
        [
            0x32, 0x0a, 0x41, 0x6b, 0x49, 0x2c, 0x73, 0x63, 0x27, 0x82, 0x83, 0x60, 0x12, 0x0c,
            0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x2e, 0x0b
        ]
    );
    assert_eq!(
        packets.iter().map(|p| p.as_bytes().len()).sum::<usize>(),
        owner.initial_bytes()
    );
    let join = decode_join(
        packets[0].as_bytes(),
        JoinLimits {
            maximum_payload_bytes: 1024,
            maximum_dimensions: 4,
            maximum_identifier_bytes: 128,
        },
    )
    .map_err(show)?;
    assert_eq!(join.dimensions(), ["minecraft:overworld"]);
    assert_eq!(join.fields().spawn.dimension_type, 0);
    assert_eq!(join.fields().spawn.current_mode, 0);
    assert_eq!(join.fields().spawn.previous_mode, None);
    assert!(join.fields().online_mode);
    assert_eq!(packets[8].as_bytes(), [13, 0, 0, 0, 0]);
    assert!(packets[13].as_bytes().is_empty());
    assert_eq!(packets[23].as_bytes(), [9]);
    assert_eq!(
        decode_state(
            0x41,
            packets[2].as_bytes(),
            BootstrapStateLimits {
                maximum_payload_bytes: 16
            }
        )
        .map_err(show)?,
        BootstrapState::Abilities {
            flags: 0,
            fly_speed: 0.05,
            walk_speed: 0.1
        }
    );
    assert_eq!(
        decode_state(
            0x60,
            packets[11].as_bytes(),
            BootstrapStateLimits {
                maximum_payload_bytes: 16
            }
        )
        .map_err(show)?,
        BootstrapState::CacheCenter { x: 0, z: 0 }
    );
    assert_eq!(join.fields().chunk_radius, 1);
    assert!(!packets.iter().any(|p| p.id() == 0x61 || p.id() == 0x6a));
    let pos = teleport::decode_correction(
        packets[4].as_bytes(),
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    assert_eq!(pos.state.position, owner.gameplay().host().position());
    assert_eq!(pos.flags, 0);
    assert!(!owner.ready_for_actions());
    assert!(matches!(
        owner.trusted_payload(0x21, &[0]),
        Ok(BootstrapReport::Gameplay(
            GameplayReport::DeferredMovement {
                reason: MovementDeferral::Loading
            }
        ))
    ));
    load(&mut owner)?;
    assert!(owner.ready_for_actions());
    assert_eq!(owner.staged_bytes(), owner.initial_bytes() + 9);
    assert!(owner.tick().map_err(show)?);
    assert!(matches!(owner.tick(), Err(BootstrapError::OutputPending)));
    assert!(matches!(
        owner.trusted_payload(0x2c, &[]),
        Err(BootstrapError::OutputPending)
    ));
    let health = drain(&mut owner);
    assert_eq!(health.len(), 1);
    assert_eq!(health[0].id(), 0x6a);
    assert_eq!(
        health[0].as_bytes(),
        [0x41, 0xa0, 0, 0, 20, 0x40, 0xa0, 0, 0]
    );
    assert!(!owner.tick().map_err(show)?);
    assert!(drain(&mut owner).is_empty());
    assert_eq!(
        owner.network_input(&[0]),
        Err(NetworkRefusal::AuthenticationUnavailable)
    );
    Ok(())
}
#[test]
fn health_waits_for_explicit_loaded_receipt_without_changing_actor_or_world() -> Result<(), String>
{
    let mut owner = fixture()?;
    drain(&mut owner);
    let id = owner.gameplay().pending_teleport().ok_or("pending")?.id();
    let position = owner.gameplay().host().position();
    ack(&mut owner, id, position)?;
    owner
        .trusted_payload(0x0b, &9.0_f32.to_be_bytes())
        .map_err(show)?;
    let before = (
        owner.gameplay().host().position(),
        owner.gameplay().host().editor().revision(),
        owner.gameplay().host().actor().map_err(show)?.revision,
        owner.gameplay().accepted_inputs(),
        owner.gameplay().host().accepted_actions(),
    );
    // Original listener calls never substitute for an explicit loaded receipt.
    // This is not a reference player-tick or rendered-terrain observation.
    for _ in 0..61 {
        assert!(matches!(owner.tick(), Err(BootstrapError::LoadingPending)));
    }
    assert!(!owner.loaded());
    assert!(drain(&mut owner).is_empty());
    owner.trusted_payload(0x2c, &[]).map_err(show)?;
    assert!(owner.tick().map_err(show)?);
    let packets = drain(&mut owner);
    assert_eq!(packets.len(), 1);
    assert_eq!(
        decode_state(
            packets[0].id(),
            packets[0].as_bytes(),
            BootstrapStateLimits {
                maximum_payload_bytes: 16
            }
        )
        .map_err(show)?,
        BootstrapState::Health {
            health: 20.0,
            food: 20,
            saturation: 5.0
        }
    );
    assert_eq!(
        before,
        (
            owner.gameplay().host().position(),
            owner.gameplay().host().editor().revision(),
            owner.gameplay().host().actor().map_err(show)?.revision,
            owner.gameplay().accepted_inputs(),
            owner.gameplay().host().accepted_actions(),
        )
    );
    assert!(!owner.tick().map_err(show)?);
    assert!(drain(&mut owner).is_empty());
    Ok(())
}
#[test]
fn whole_bootstrap_action_break_and_deferred_receipt_use_actual_inventory() -> Result<(), String> {
    let mut owner = fixture()?;
    drain(&mut owner);
    load(&mut owner)?;
    let hit = ironleaf_java::packed_position::pack(9, 0, 8).map_err(show)?;
    send(
        &mut owner,
        ServerboundGameplay::UseItemOn(UseItemOn {
            hand: 0,
            packed_position: hit,
            face: 1,
            relative_hit: [0.5; 3],
            inside: false,
            world_border_hit: false,
            sequence: 1,
        }),
    )?;
    assert_eq!(
        owner
            .gameplay()
            .host()
            .editor()
            .block(ironleaf_model::BlockPos { x: 9, y: 1, z: 8 })
            .map_err(show)?,
        BlockState(9)
    );
    assert_eq!(
        owner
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
    let outputs = drain(&mut owner);
    let slot = outputs
        .iter()
        .find(|p| p.id() == 0x14)
        .ok_or("inventory update")?;
    match decode_inventory_payload(
        0x14,
        slot.as_bytes(),
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
    )
    .map_err(show)?
    {
        InventoryPayload::Slot(s) => {
            assert_eq!(s.slot, 36);
            assert_eq!(s.state_id, 1);
            assert_eq!(s.stack.ok_or("slot")?.count, 7);
        }
        _ => return Err("slot role".into()),
    }
    let target = ironleaf_java::packed_position::pack(9, 1, 8).map_err(show)?;
    for (action, sequence) in [(0, 2), (3, 3)] {
        send(
            &mut owner,
            ServerboundGameplay::Action(PlayerAction {
                action,
                packed_position: target,
                face: 1,
                sequence,
            }),
        )?;
        drain(&mut owner);
    }
    assert_eq!(
        owner
            .gameplay()
            .host()
            .editor()
            .block(ironleaf_model::BlockPos { x: 9, y: 1, z: 8 })
            .map_err(show)?,
        BlockState(2)
    );
    assert_eq!(
        owner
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
    assert_eq!(owner.gameplay().pending_ack(), Some(3));
    assert!(owner.tick().map_err(show)?);
    let receipt = drain(&mut owner);
    assert_eq!(receipt.len(), 2);
    assert_eq!(receipt[0].id(), 0x04);
    assert_eq!(receipt[0].as_bytes(), [3]);
    assert_eq!(receipt[1].id(), 0x6a);
    let before = owner.gameplay().accepted_inputs();
    assert!(
        send(
            &mut owner,
            ServerboundGameplay::Action(PlayerAction {
                action: 0,
                packed_position: target,
                face: 1,
                sequence: 3
            })
        )
        .is_err()
    );
    assert_eq!(owner.gameplay().accepted_inputs(), before);
    assert_eq!(
        owner.network_input(&[]),
        Err(NetworkRefusal::AuthenticationUnavailable)
    );
    Ok(())
}
#[test]
fn matching_teleport_id_cannot_authorize_remote_coordinates_or_skip_loading() -> Result<(), String>
{
    let mut owner = fixture()?;
    drain(&mut owner);
    let authoritative = owner.gameplay().host().position();
    let original = owner.gameplay().pending_teleport().ok_or("initial")?.id();
    assert!(ack(&mut owner, original + 1, authoritative).is_err());
    assert_eq!(
        owner.gameplay().pending_teleport().ok_or("retained")?.id(),
        original
    );
    ack(&mut owner, original, [100.0, 1.0, 100.0])?;
    assert_eq!(owner.gameplay().host().position(), authoritative);
    let retry = owner.gameplay().pending_teleport().ok_or("retry")?.id();
    assert!(retry > original);
    let correction = drain(&mut owner);
    assert_eq!(correction.len(), 1);
    assert_eq!(correction[0].id(), 0x49);
    ack(&mut owner, retry, authoritative)?;
    assert!(!owner.ready_for_actions());
    assert!(matches!(
        send(
            &mut owner,
            ServerboundGameplay::Move(Movement {
                position: Some([8.5, 1.0, 8.0]),
                rotation: None,
                flags: 0,
            })
        )?,
        BootstrapReport::Gameplay(GameplayReport::DeferredMovement {
            reason: MovementDeferral::Loading
        })
    ));
    assert_eq!(owner.gameplay().host().position(), authoritative);
    owner.trusted_payload(0x2c, &[]).map_err(show)?;
    assert!(!owner.ready_for_actions());
    owner
        .trusted_payload(0x0b, &1.0_f32.to_be_bytes())
        .map_err(show)?;
    assert!(owner.ready_for_actions());
    Ok(())
}
#[test]
fn bootstrap_aggregate_failure_and_invalid_controls_leave_external_credits_or_flags_unchanged()
-> Result<(), String> {
    let owner = fixture()?;
    let exact = owner.staged_bytes();
    for cap in [0, exact - 1, MAXIMUM_BOOTSTRAP_BYTES + 1] {
        let mut credits = budget();
        let original = credits;
        let mut l = limits();
        l.maximum_bytes = cap;
        let result = CandidateBootstrap::new(
            host()?,
            mapping(),
            BootstrapSpec {
                player_id: 1,
                seed: 0,
                sea_level: 63,
            },
            l,
            &mut credits,
        );
        if cap > MAXIMUM_BOOTSTRAP_BYTES {
            assert!(matches!(result, Err(BootstrapError::InvalidLimits)));
        } else {
            assert!(matches!(result, Err(BootstrapError::OutputLimit)));
        }
        assert_eq!(credits, original);
    }
    let mut l = limits();
    l.maximum_bytes = exact;
    let mut credits = budget();
    let mut owner = CandidateBootstrap::new(
        host()?,
        mapping(),
        BootstrapSpec {
            player_id: 1,
            seed: 0,
            sea_level: 63,
        },
        l,
        &mut credits,
    )
    .map_err(show)?;
    assert_eq!(
        credits,
        ProjectionCredits {
            cells: 0,
            comparisons: 0
        }
    );
    drain(&mut owner);
    for raw in [0.0_f32, -1.0, 65.0, f32::INFINITY, f32::NAN] {
        assert!(owner.trusted_payload(0x0b, &raw.to_be_bytes()).is_err());
        assert!(!owner.batch_received());
    }
    assert!(owner.trusted_payload(0x0b, &[0; 3]).is_err());
    assert!(owner.trusted_payload(0x2c, &[0]).is_err());
    assert!(!owner.loaded());
    owner
        .trusted_payload(0x0b, &64.0_f32.to_be_bytes())
        .map_err(show)?;
    assert!(matches!(
        owner.trusted_payload(0x0b, &1.0_f32.to_be_bytes()),
        Err(BootstrapError::DuplicateControl)
    ));
    owner.trusted_payload(0x2c, &[]).map_err(show)?;
    assert!(matches!(
        owner.trusted_payload(0x2c, &[]),
        Err(BootstrapError::DuplicateControl)
    ));
    let mut bad = mapping();
    bad.item_id = 41;
    let mut credits = budget();
    let original = credits;
    assert!(
        CandidateBootstrap::new(
            host()?,
            bad,
            BootstrapSpec {
                player_id: 1,
                seed: 0,
                sea_level: 63
            },
            limits(),
            &mut credits
        )
        .is_err()
    );
    assert_eq!(credits, original);
    Ok(())
}

#[test]
fn loading_and_correction_deferrals_preserve_model_and_charge_existing_input_cap()
-> Result<(), String> {
    let mut owner = fixture()?;
    drain(&mut owner);
    let position = owner.gameplay().host().position();
    let pending = owner
        .gameplay()
        .pending_teleport()
        .ok_or("initial correction")?
        .id();
    for _ in 0..MAXIMUM_INPUTS {
        assert!(matches!(
            owner.trusted_payload(0x21, &[1]),
            Ok(BootstrapReport::Gameplay(
                GameplayReport::DeferredMovement {
                    reason: MovementDeferral::Loading
                }
            ))
        ));
        assert_eq!(owner.gameplay().host().position(), position);
        assert_eq!(owner.gameplay().host().actor().map_err(show)?.revision, 0);
        assert_eq!(owner.gameplay().host().editor().revision(), 0);
        assert_eq!(owner.gameplay().flags(), 0);
        assert_eq!(
            owner.gameplay().pending_teleport().ok_or("retained")?.id(),
            pending
        );
        assert!(!owner.ready_for_actions());
    }
    assert_eq!(
        owner.gameplay().accepted_inputs(),
        u32::from(MAXIMUM_INPUTS)
    );
    assert!(matches!(
        owner.trusted_payload(0x21, &[0]),
        Err(BootstrapError::Gameplay(GameplaySliceError::InputLimit))
    ));
    let mut fresh = fixture()?;
    drain(&mut fresh);
    for (id, payload) in [(0x21, vec![4]), (0x1e, vec![0])] {
        assert!(matches!(
            fresh.trusted_payload(id, &payload),
            Err(BootstrapError::Gameplay(GameplaySliceError::Gameplay(_)))
        ));
        assert_eq!(fresh.gameplay().accepted_inputs(), 0);
    }
    fresh
        .trusted_payload(0x0b, &1.0_f32.to_be_bytes())
        .map_err(show)?;
    fresh.trusted_payload(0x2c, &[]).map_err(show)?;
    assert!(matches!(
        fresh.trusted_payload(0x21, &[0]),
        Ok(BootstrapReport::Gameplay(
            GameplayReport::DeferredMovement {
                reason: MovementDeferral::AwaitingCorrection
            }
        ))
    ));
    assert!(!fresh.ready_for_actions());
    let id = fresh.gameplay().pending_teleport().ok_or("pending")?.id();
    let position = fresh.gameplay().host().position();
    ack(&mut fresh, id, position)?;
    assert!(fresh.ready_for_actions());
    assert!(matches!(
        send(
            &mut fresh,
            ServerboundGameplay::Move(Movement {
                position: Some([8.25, 1.0, 8.0]),
                rotation: None,
                flags: 0,
            })
        )?,
        BootstrapReport::Gameplay(GameplayReport::Movement { result: Ok(_), .. })
    ));
    Ok(())
}

#[test]
fn initial_mesh_has_eight_unique_full_empty_light_enabled_neighbors_without_loading_grant()
-> Result<(), String> {
    use ironleaf_java::{
        chunk_semantics::{ChunkGeometry, SemanticLimits, decode_heightmaps, decode_light},
        section_wire::{SectionLimits, decode_section},
    };
    let mut owner = fixture()?;
    let before = (
        owner.gameplay().host().position(),
        owner.gameplay().host().editor().revision(),
    );
    let packets = drain(&mut owner);
    let chunks: Vec<_> = packets.iter().filter(|p| p.id() == 0x2e).collect();
    assert_eq!(chunks.len(), 9);
    let mut positions = std::collections::BTreeSet::new();
    let geometry = ChunkGeometry::new(-64, 384).map_err(show)?;
    for (index, packet) in chunks.iter().enumerate() {
        let bytes = packet.as_bytes();
        let x = i32::from_be_bytes(bytes[..4].try_into().map_err(show)?);
        let z = i32::from_be_bytes(bytes[4..8].try_into().map_err(show)?);
        assert!(positions.insert((x, z)));
        assert!((-1..=1).contains(&x) && (-1..=1).contains(&z));
        if index == 0 {
            assert_eq!((x, z), (0, 0));
            continue;
        }
        // All-air heightmaps have the existing fixed three-map encoding.
        let maps = decode_heightmaps(
            &bytes[8..903],
            geometry,
            SemanticLimits { maximum_bytes: 895 },
        )
        .map_err(show)?;
        for map in maps.maps() {
            assert!(map.values(geometry).map_err(show)?.iter().all(|v| *v == 0));
        }
        let mut offset = 903;
        let mut length = 0usize;
        for shift in (0..35).step_by(7) {
            let byte = *bytes.get(offset).ok_or("missing section length")?;
            offset += 1;
            length |= usize::from(byte & 127) << shift;
            if byte & 128 == 0 {
                break;
            }
        }
        assert_eq!(length % 24, 0);
        let end = offset + length;
        let sections = bytes.get(offset..end).ok_or("missing sections")?;
        assert_eq!(sections.chunks_exact(length / 24).len(), 24);
        for section in sections.chunks_exact(length / 24) {
            let decoded = decode_section(
                section,
                SectionLimits {
                    maximum_bytes: 2058,
                    maximum_cells: 4160,
                    maximum_comparisons: 1_049_088,
                },
            )
            .map_err(show)?;
            assert_eq!(decoded.nonair_count, 0);
            assert_eq!(decoded.fluid_count, 0);
            assert!(decoded.blocks.iter().all(|id| *id == 0));
            assert!(decoded.biomes.iter().all(|id| *id == 0));
        }
        assert_eq!(bytes.get(end), Some(&0));
        let light = decode_light(
            &bytes[end + 1..],
            geometry,
            SemanticLimits { maximum_bytes: 128 },
        )
        .map_err(show)?;
        assert_eq!(light.masks(), [0, 0, 0x03ff_ffff, 0x03ff_ffff]);
        assert_eq!(light.sky_count(), 0);
        assert_eq!(light.block_count(), 0);
        assert!(bytes.len() < 1200);
    }
    assert_eq!(positions.len(), 9);
    assert_eq!(packets.last().ok_or("batch finish")?.as_bytes(), [9]);
    owner
        .trusted_payload(0x0b, &1.0_f32.to_be_bytes())
        .map_err(show)?;
    assert!(!owner.loaded());
    assert!(!owner.ready_for_actions());
    assert_eq!(
        before,
        (
            owner.gameplay().host().position(),
            owner.gameplay().host().editor().revision()
        )
    );
    Ok(())
}

#[test]
fn initial_player_position_yaw_matches_east_in_region_and_south_in_yard() -> Result<(), String> {
    let mut non_region = fixture()?;
    let yard_packets = drain(&mut non_region);
    let yard_pos = yard_packets
        .iter()
        .find(|p| p.id() == 0x49)
        .ok_or("missing yard PlayerPosition")?;
    let yard_correction = teleport::decode_correction(
        yard_pos.as_bytes(),
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    assert_eq!(
        (yard_correction.state.yaw, yard_correction.state.pitch),
        (0.0, 0.0)
    );

    let context = FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: -64,
        maximum_y: 319,
    };
    let snapshots: Vec<_> = (-1..=1)
        .flat_map(|x| (-1..=1).map(move |z| ChunkPos { x, z }))
        .map(|position| ironleaf_world::ChunkSnapshot {
            position,
            default_state: ironleaf_integration::normal_region::AIR,
            entries: vec![(
                ironleaf_world::LocalBlockPos { x: 8, y: 0, z: 8 },
                ironleaf_integration::normal_region::SURFACE,
            )],
        })
        .collect();
    let editor = ironleaf_integration::edit_owner::ChunkEditor::new_disposable_region(
        ChunkPos { x: 0, z: 0 },
        snapshots,
        256,
    )
    .map_err(show)?;
    let mut inventory = ironleaf_sim::inventory::Inventory::new(36, 36, 8).map_err(show)?;
    inventory
        .set_slot(
            0,
            Some(ironleaf_sim::inventory::Stack::new(ItemId(23), 1).map_err(show)?),
        )
        .map_err(show)?;
    let actor = ironleaf_integration::actors::ActorState {
        position: ironleaf_model::BlockPos { x: 8, y: 1, z: 8 },
        inventory,
    };
    let host = SliceHost::restore(
        (
            editor,
            actor,
            ironleaf_sim::inventory::InventorySession::new(),
        ),
        context,
        ironleaf_integration::normal_region::SURFACE,
        ItemId(23),
    )
    .map_err(show)?
    .with_policy(ironleaf_session_policy::SessionPolicy::Alpha30)
    .map_err(show)?;
    let region_mapping = GameplayMapping {
        default_state: ironleaf_integration::normal_region::AIR,
        fill_state: ironleaf_integration::normal_region::SURFACE,
        default_id: 0,
        fill_id: 14,
        item: ItemId(23),
        item_id: 62,
    };
    let mut region = GameplaySlice::new(host, region_mapping, limits().gameplay).map_err(show)?;
    while region.pop_output().is_some() {}
    region.queue_initial_position().map_err(show)?;
    let region_pos = std::iter::from_fn(|| region.pop_output())
        .find(|p| p.id == 0x49)
        .ok_or("missing region PlayerPosition")?;
    let region_correction = teleport::decode_correction(
        region_pos.as_bytes(),
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    assert_eq!(
        (region_correction.state.yaw, region_correction.state.pitch),
        (-90.0, 0.0)
    );
    Ok(())
}
