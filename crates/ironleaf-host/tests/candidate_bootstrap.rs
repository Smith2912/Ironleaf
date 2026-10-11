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
    assert_eq!(packets.len(), 8);
    assert_eq!(
        packets.iter().map(|p| p.id()).collect::<Vec<_>>(),
        [0x32, 0x49, 0x27, 0x0c, 0x2e, 0x0b, 0x12, 0x6b]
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
    assert_eq!(packets[2].as_bytes(), [13, 0, 0, 0, 0]);
    assert!(packets[3].as_bytes().is_empty());
    assert_eq!(packets[5].as_bytes(), [1]);
    let pos = teleport::decode_correction(
        packets[1].as_bytes(),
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
        Err(BootstrapError::LoadingPending)
    ));
    load(&mut owner)?;
    assert!(owner.ready_for_actions());
    assert_eq!(
        owner.network_input(&[0]),
        Err(NetworkRefusal::AuthenticationUnavailable)
    );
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
    assert_eq!(receipt.len(), 1);
    assert_eq!(receipt[0].id(), 0x04);
    assert_eq!(receipt[0].as_bytes(), [3]);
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
    assert!(
        send(
            &mut owner,
            ServerboundGameplay::Move(Movement {
                position: Some([8.5, 1.0, 8.0]),
                rotation: None,
                flags: 0
            })
        )
        .is_err()
    );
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
    let exact = owner.initial_bytes();
    for cap in [0, exact - 1, MAXIMUM_BOOTSTRAP_BYTES + 1] {
        let mut credits = budget();
        let original = credits;
        let mut l = limits();
        l.maximum_bytes = cap;
        assert!(
            CandidateBootstrap::new(
                host()?,
                mapping(),
                BootstrapSpec {
                    player_id: 1,
                    seed: 0,
                    sea_level: 63
                },
                l,
                &mut credits
            )
            .is_err()
        );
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
