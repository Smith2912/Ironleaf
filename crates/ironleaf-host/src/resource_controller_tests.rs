//! Original codec/controller simulations. No framing, native auth or client run.
#[path = "resource_client_controller_tests.rs"]
mod resource_client_controller_tests;
use super::*;
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{FractionalSessionParts, ResourceModeConfig},
    mining_harvest::HarvestPolicy,
    mining_progress::{MiningProgress, MiningTiming, TimedAttempt},
    mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
    resource_custody::ResourceSessionSnapshot,
};
use ironleaf_model::ChunkPos;
use ironleaf_sim::{
    ground_items::GroundItems,
    inventory::{InventorySession, ToolWear},
    player_motion::{MotionProfile, MotionSnapshot},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

const TARGET: BlockPos = BlockPos { x: 10, y: 1, z: 8 };
const CONTEXT: FlatContext = FlatContext {
    dimension_id: 0,
    biome_id: 0,
    minimum_y: -4,
    maximum_y: 8,
};
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn limits() -> GameplaySliceLimits {
    GameplaySliceLimits {
        gameplay: GameplayLimits {
            maximum_payload_bytes: 64,
        },
        inventory: InventoryLimits {
            maximum_payload_bytes: 512,
        },
    }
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
fn physics() -> Result<MotionProfile, String> {
    MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(show)
}
fn config() -> Result<ResourceModeConfig, String> {
    ResourceModeConfig::new(
        MiningResourceProfile::new(BlockState(9), ItemId(23), 8, ItemId(24), 10).map_err(show)?,
        MiningTiming::new(4, 2).map_err(show)?,
        HarvestPolicy {
            wear_cost: 1,
            pickup_delay: 2,
            maximum_staged_slots: 41,
            maximum_staged_entries: 512,
        },
        8,
        64,
        2.0,
    )
    .map_err(show)
}
fn host(tool: bool, drop: bool) -> Result<SliceHost, String> {
    host_with_motion(tool, drop, physics()?)
}
fn host_with_motion(tool: bool, drop: bool, profile: MotionProfile) -> Result<SliceHost, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
        }
    }
    entries.push((LocalBlockPos { x: 10, y: 1, z: 8 }, BlockState(9)));
    entries.sort_by_key(|e| e.0);
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(2),
            entries,
        },
        512,
    )
    .map_err(show)?;
    resource_host_from_editor(tool, drop, profile, editor)
}

fn resource_host_from_editor(
    tool: bool,
    drop: bool,
    profile: MotionProfile,
    editor: ChunkEditor,
) -> Result<SliceHost, String> {
    let mut inventory = Inventory::new(41, 41, 8).map_err(show)?;
    for (slot, count) in [(0, 4), (1, 2), (36, 1), (40, 1)] {
        inventory
            .set_slot(slot, Some(Stack::new(ItemId(23), count).map_err(show)?))
            .map_err(show)?;
    }
    if tool {
        inventory
            .set_slot(
                0,
                Some(Stack::tool(ItemId(24), ToolWear::new(3, 10).map_err(show)?)),
            )
            .map_err(show)?;
    }
    let cursor = InventorySession::new();
    let mut ground = GroundItems::new(8, 64).map_err(show)?;
    if drop {
        ground
            .prepare_spawn(
                0,
                BlockPos { x: 8, y: 1, z: 8 },
                Stack::new(ItemId(23), 1).map_err(show)?,
                3,
            )
            .map_err(show)?
            .commit();
    }
    let config = config()?;
    let ledger = MiningResources::fresh(
        config.profile(),
        ResourceView {
            editor: &editor,
            inventory: &inventory,
            cursor: cursor.cursor(),
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    let resources = ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?;
    SliceHost::restore_resource_mode(
        FractionalSessionParts {
            editor,
            actor: ActorState {
                position: BlockPos { x: 8, y: 1, z: 8 },
                inventory,
            },
            cursor,
            motion: None,
            resources: Some(resources),
        },
        CONTEXT,
        config,
        Some((profile, 0)),
    )
    .map_err(show)
}
fn owner() -> Result<GameplaySlice, String> {
    let mut owner =
        GameplaySlice::new_resource_hand_motion(host(false, false)?, mapping(), limits())
            .map_err(show)?;
    drain(&mut owner);
    Ok(owner)
}
fn drain(owner: &mut GameplaySlice) -> Vec<OutputPacket> {
    std::iter::from_fn(|| owner.pop_output()).collect()
}
fn send(
    owner: &mut GameplaySlice,
    value: ServerboundGameplay,
) -> Result<GameplayReport, GameplaySliceError> {
    let payload = gameplay::encode_serverbound(&value, limits().gameplay)
        .map_err(GameplaySliceError::Gameplay)?;
    owner.trusted_payload(value.id(), payload.as_bytes())
}
#[test]
fn resource_hotbar_scroll_updates_mining_without_stale_client_echoes() -> Result<(), String> {
    let mut owner = owner()?;
    for slot in [1_u8, 8, 0, 2, 7, 0] {
        let result = send(
            &mut owner,
            ServerboundGameplay::SelectedSlot(i16::from(slot)),
        )
        .map_err(show)?;
        assert!(matches!(result, GameplayReport::Selected(value) if value == slot));
        assert_eq!(owner.selected(), slot);
        assert_eq!(progress(&owner)?.selected_slot(), slot);
        assert_eq!(owner.queued_outputs(), 0);
    }
    assert!(matches!(
        owner.trusted_payload(ServerboundGameplay::SelectedSlot(0).id(), &[0, 9]),
        Err(GameplaySliceError::Gameplay(
            gameplay::GameplayError::InvalidSlot(9)
        ))
    ));
    assert_eq!(owner.selected(), 0);
    assert_eq!(progress(&owner)?.selected_slot(), 0);
    Ok(())
}

#[test]
fn resource_jump_accepts_the_first_ascent_on_either_side_of_its_input() -> Result<(), String> {
    let impulse = 0.41999998688697815;
    let profile = MotionProfile::new(impulse, 0.08, 0.9800000190734863, 4.0).map_err(show)?;
    for (position_first, queued_ground, request_jump) in [
        (false, false, true),
        (true, false, true),
        (true, true, true),
        (true, false, false),
    ] {
        let mut owner = GameplaySlice::new_resource_hand_motion(
            host_with_motion(false, false, profile)?,
            mapping(),
            limits(),
        )
        .map_err(show)?;
        drain(&mut owner);
        let initial = owner.host().motion_snapshot().ok_or("motion")?;
        assert!(initial.grounded);
        let mut ascent = initial.position;
        ascent[1] += impulse;
        let movement = |position| {
            ServerboundGameplay::Move(gameplay::Movement {
                position: Some(position),
                rotation: None,
                flags: 0,
            })
        };
        if queued_ground {
            send(&mut owner, movement(initial.position)).map_err(show)?;
        }
        if !position_first {
            owner.trusted_ground_input(0x10).map_err(show)?;
        }
        assert!(matches!(
            send(&mut owner, movement(ascent)).map_err(show)?,
            GameplayReport::MotionQueued { .. }
        ));
        if position_first && request_jump {
            owner.trusted_ground_input(0x10).map_err(show)?;
        }
        assert_eq!(owner.ground_tick(), 0);
        assert_eq!(
            owner.host().motion_snapshot().ok_or("motion")?.position,
            initial.position
        );
        if queued_ground {
            assert!(tick(&mut owner)?.is_empty());
            assert_eq!(
                owner.host().motion_snapshot().ok_or("motion")?.position,
                initial.position
            );
        }
        let outputs = tick(&mut owner)?;
        let after = owner.host().motion_snapshot().ok_or("motion")?;
        if request_jump {
            assert!(outputs.is_empty());
            assert!(owner.pending_teleport().is_none());
            assert_eq!(owner.ground_tick(), if queued_ground { 2 } else { 1 });
            assert_eq!(after.position, ascent);
            assert!(!after.grounded);
        } else {
            assert_eq!(
                owner.last_movement_refusal(),
                Some(MovementRefusal::GroundHeight)
            );
            assert!(owner.pending_teleport().is_some());
            assert_eq!(owner.ground_tick(), 0);
            assert_eq!(after, initial);
        }
    }
    Ok(())
}

#[test]
fn resource_sprint_jump_accepts_early_report_of_last_floor_without_landing() -> Result<(), String> {
    let profile =
        MotionProfile::new(0.41999998688697815, 0.08, 0.9800000190734863, 4.0).map_err(show)?;
    for (offset, release_jump, supported) in [
        (0.0, false, true),
        (f64::EPSILON, true, true),
        (-f64::EPSILON, true, true),
        (-0.125, false, false),
    ] {
        let mut owner = GameplaySlice::new_resource_hand_motion(
            host_with_motion(false, false, profile)?,
            mapping(),
            limits(),
        )
        .map_err(show)?;
        drain(&mut owner);
        let floor = owner.host().motion_snapshot().ok_or("motion")?.position[1];
        owner.trusted_ground_input(0x50).map_err(show)?;
        for _ in 0..8 {
            assert!(tick(&mut owner)?.is_empty());
        }
        if release_jump {
            owner.trusted_ground_input(0x40).map_err(show)?;
        }
        let descending = owner.host().motion_snapshot().ok_or("motion")?;
        assert!((descending.position[1] - floor - 1.0244240882136801).abs() < 1e-9);
        assert!(descending.vertical_velocity < 0.0 && !descending.grounded);
        assert!(
            !owner.matches_supported_landing(
                [16.5, floor, descending.position[2]],
                descending.controls,
            )
        );
        let target = [
            descending.position[0] + 0.2,
            floor + offset,
            descending.position[2],
        ];
        let received = send(
            &mut owner,
            ServerboundGameplay::Move(gameplay::Movement {
                position: Some(target),
                rotation: None,
                flags: 1,
            }),
        )
        .map_err(show)?;
        assert_eq!(owner.ground_tick(), 8);
        assert_eq!(owner.host().motion_snapshot(), Some(descending));
        if !supported {
            assert!(owner.pending_teleport().is_some());
            assert_eq!(
                owner.last_movement_refusal(),
                Some(MovementRefusal::GroundHeight)
            );
            continue;
        }
        assert!(matches!(received, GameplayReport::MotionQueued { .. }));
        assert!(tick(&mut owner)?.is_empty());
        let advanced = owner.host().motion_snapshot().ok_or("motion")?;
        assert_eq!(owner.ground_tick(), 9);
        assert_eq!(advanced.position[0], target[0]);
        assert!((advanced.position[1] - floor - 0.7967356006686922).abs() < 1e-9);
        assert!(!advanced.grounded);
        assert!(owner.pending_teleport().is_none());
        for _ in 0..3 {
            assert!(tick(&mut owner)?.is_empty());
        }
        let landed = owner.host().motion_snapshot().ok_or("motion")?;
        assert_eq!(owner.ground_tick(), 12);
        assert_eq!(landed.position[1], floor);
        assert!(landed.grounded);
        assert!(owner.pending_teleport().is_none());
    }
    Ok(())
}

#[test]
fn resource_vegetation_is_passable_and_cannot_supply_jump_support() -> Result<(), String> {
    use ironleaf_integration::normal_region::{AIR, GRASS, SHORT_GRASS};
    let center = ChunkPos { x: 0, z: 0 };
    let chunks = (-1..=1).flat_map(|z| (-1..=1).map(move |x| ChunkPos { x, z }));
    let editor = ChunkEditor::new_disposable_region(
        center,
        chunks
            .map(|position| ChunkSnapshot {
                position,
                default_state: AIR,
                entries: if position == center {
                    vec![
                        (LocalBlockPos { x: 8, y: 0, z: 8 }, GRASS),
                        (LocalBlockPos { x: 9, y: 0, z: 8 }, GRASS),
                        (LocalBlockPos { x: 9, y: 1, z: 8 }, SHORT_GRASS),
                        (LocalBlockPos { x: 11, y: 0, z: 8 }, SHORT_GRASS),
                    ]
                } else {
                    Vec::new()
                },
            })
            .collect(),
        512,
    )
    .map_err(show)?;
    let impulse = 0.41999998688697815;
    let profile = MotionProfile::new(impulse, 0.08, 0.9800000190734863, 4.0).map_err(show)?;
    let mut owner = GameplaySlice::new_resource_hand_motion(
        resource_host_from_editor(false, false, profile, editor)?,
        mapping(),
        limits(),
    )
    .map_err(show)?;
    drain(&mut owner);
    owner.trusted_ground_input(0x50).map_err(show)?;
    for _ in 0..11 {
        assert!(tick(&mut owner)?.is_empty());
    }
    let controls = owner.host().motion_snapshot().ok_or("motion")?.controls;
    assert!(owner.matches_supported_landing([9.1, 1.0, 8.5], controls));
    assert!(!owner.matches_supported_landing([11.5, 1.0, 8.5], controls));
    let actor = owner.host().actor().map_err(show)?.revision;
    assert!(owner.can_defer_repeat_jump([8.9, 1.0 + impulse, 8.5], controls, (actor, 0), 12));
    Ok(())
}

#[test]
fn resource_sprint_repeat_keeps_early_ascent_queued_through_landing() -> Result<(), String> {
    let impulse = 0.41999998688697815;
    let drag = 0.9800000190734863;
    let profile = MotionProfile::new(impulse, 0.08, drag, 4.0).map_err(show)?;
    for (offset, held, queued) in [
        (0.0, true, true),
        (0.125, true, true),
        (0.0, false, true),
        (0.0, true, false),
    ] {
        let mut owner = GameplaySlice::new_resource_hand_motion(
            host_with_motion(false, false, profile)?,
            mapping(),
            limits(),
        )
        .map_err(show)?;
        drain(&mut owner);
        let [x, floor, z] = owner.host().position();
        owner.trusted_ground_input(0x50).map_err(show)?;
        for _ in 0..10 {
            assert!(tick(&mut owner)?.is_empty());
        }
        let penultimate_y = owner.host().position()[1];
        if !held {
            owner.trusted_ground_input(0x40).map_err(show)?;
        }
        let first = [x - 0.4, floor + impulse + offset, z];
        let second = [x - 0.6, floor + impulse + (impulse - 0.08) * drag, z];
        let queue = |owner: &mut GameplaySlice, target| -> Result<(), String> {
            let received = send(
                owner,
                ServerboundGameplay::Move(gameplay::Movement {
                    position: Some(target),
                    rotation: None,
                    flags: 0,
                }),
            )
            .map_err(show)?;
            assert!(matches!(received, GameplayReport::MotionQueued { .. }));
            Ok(())
        };
        queue(&mut owner, [x - 0.2, penultimate_y, z])?;
        if queued {
            queue(&mut owner, first)?;
            queue(&mut owner, second)?;
        }
        assert!(tick(&mut owner)?.is_empty());
        let descending = owner.host().motion_snapshot().ok_or("motion")?;
        assert_eq!(owner.ground_tick(), 11);
        assert_eq!(
            ((first[1] - offset - descending.position[1]) * 1000.0).round(),
            299.0
        );
        if !queued {
            queue(&mut owner, first)?;
            queue(&mut owner, second)?;
        }
        let landing_output = tick(&mut owner)?;
        if offset != 0.0 || !held {
            assert!(owner.pending_teleport().is_some());
            assert_eq!(
                owner.last_movement_refusal(),
                Some(MovementRefusal::GroundHeight)
            );
            assert_eq!(owner.ground_tick(), 11);
            continue;
        }
        assert!(landing_output.is_empty());
        assert!(owner.pending_teleport().is_none());
        let landed = owner.host().motion_snapshot().ok_or("landing")?;
        assert_eq!(owner.ground_tick(), 12);
        assert_eq!(landed.position, [x - 0.2, floor, z]);
        assert!(landed.grounded);
        for target in [first, second] {
            assert!(tick(&mut owner)?.is_empty());
            assert!(owner.pending_teleport().is_none());
            let airborne = owner.host().motion_snapshot().ok_or("ascent")?;
            assert_eq!(airborne.position[0], target[0]);
            assert!((airborne.position[1] - target[1]).abs() < 1e-9);
            assert!(!airborne.grounded);
        }
        assert_eq!(owner.ground_tick(), 14);
    }
    Ok(())
}

fn action(status: u8, sequence: i32) -> Result<ServerboundGameplay, String> {
    Ok(ServerboundGameplay::Action(gameplay::PlayerAction {
        action: status,
        packed_position: packed_position::pack(TARGET.x, TARGET.y, TARGET.z).map_err(show)?,
        face: 1,
        sequence,
    }))
}
fn act(owner: &mut GameplaySlice, status: u8, sequence: i32) -> Result<GameplayReport, String> {
    send(owner, action(status, sequence)?).map_err(show)
}
fn success(report: GameplayReport) -> Result<(), String> {
    if matches!(report, GameplayReport::Action { result: Ok(_), .. }) {
        Ok(())
    } else {
        Err(show(report))
    }
}
fn rejected(report: GameplayReport) -> Result<(), String> {
    if matches!(report, GameplayReport::Action { result: Err(_), .. }) {
        Ok(())
    } else {
        Err(show(report))
    }
}
fn progress(owner: &GameplaySlice) -> Result<&MiningProgress, String> {
    match &owner.sequence {
        ActionTracking::Resource(progress) => Ok(progress),
        _ => Err("not resource tracking".into()),
    }
}
fn tick(owner: &mut GameplaySlice) -> Result<Vec<OutputPacket>, String> {
    owner.tick().map_err(show)?;
    let mut packets = drain(owner);
    owner.continue_tick().map_err(show)?;
    packets.extend(drain(owner));
    Ok(packets)
}
fn placement(sequence: i32) -> Result<ServerboundGameplay, String> {
    Ok(ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
        hand: 0,
        packed_position: packed_position::pack(TARGET.x, 0, TARGET.z).map_err(show)?,
        face: 1,
        relative_hit: [0.5; 3],
        inside: false,
        world_border_hit: false,
        sequence,
    }))
}
fn acknowledge(
    owner: &mut GameplaySlice,
    id: i32,
    position: [f64; 3],
) -> Result<GameplayReport, String> {
    let payload = teleport::encode_accept(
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
    owner
        .trusted_payload(teleport::ACCEPT_ID, payload.as_bytes())
        .map_err(show)
}
fn inventory_click(
    state: i32,
    slot: i16,
    button: u8,
    changes: &[(i16, Option<u8>)],
    cursor: Option<u8>,
) -> Vec<u8> {
    fn vi(bytes: &mut Vec<u8>, value: i32) {
        let (raw, n) = ironleaf_wire::primitive::encode_varint(value);
        bytes.extend_from_slice(&raw[..n]);
    }
    fn stack(bytes: &mut Vec<u8>, count: Option<u8>) {
        if let Some(count) = count {
            bytes.extend([1, 1, count, 0, 0]);
        } else {
            bytes.push(0);
        }
    }
    let mut bytes = vec![0];
    vi(&mut bytes, state);
    bytes.extend(slot.to_be_bytes());
    bytes.extend([button, 0]);
    vi(&mut bytes, changes.len() as i32);
    for (slot, count) in changes {
        bytes.extend(slot.to_be_bytes());
        stack(&mut bytes, *count);
    }
    stack(&mut bytes, cursor);
    bytes
}
#[derive(Debug, PartialEq)]
struct State {
    world: ChunkSnapshot,
    world_revision: u64,
    inventory: Inventory,
    actor_revision: u64,
    cursor: Option<Stack>,
    menu: u64,
    resources: Option<ResourceSessionSnapshot>,
    motion: Option<MotionSnapshot>,
    tick: u64,
    actions: u32,
    inputs: u32,
    selected: u8,
    wire_state: i32,
    sequence: Option<i32>,
    ack: Option<i32>,
    attempt: Option<TimedAttempt>,
    pending: Option<PendingTeleport>,
    outputs: Vec<(i32, Vec<u8>)>,
}
fn state(owner: &GameplaySlice) -> Result<State, String> {
    let host = owner.host();
    let actor = host.actor().map_err(show)?;
    let progress = progress(owner)?;
    Ok(State {
        world: host
            .editor()
            .prepare_checkpoint()
            .map_err(show)?
            .snapshot()
            .clone(),
        world_revision: host.editor().revision(),
        inventory: actor.inventory.clone(),
        actor_revision: actor.revision,
        cursor: host.cursor(),
        menu: host.inventory_session_revision(),
        resources: host.resource_snapshot().map_err(show)?,
        motion: host.motion_snapshot(),
        tick: owner.ground_tick(),
        actions: host.accepted_actions(),
        inputs: owner.accepted_inputs(),
        selected: owner.selected(),
        wire_state: owner.inventory_state(),
        sequence: progress.last_sequence(),
        ack: owner.pending_ack(),
        attempt: progress.attempt(),
        pending: owner.pending_teleport(),
        outputs: owner
            .peer
            .queued_output_observation()
            .iter()
            .map(|p| (p.id, p.as_bytes().to_vec()))
            .collect(),
    })
}
fn total(owner: &GameplaySlice) -> Result<u32, String> {
    Ok(owner
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()
        .iter()
        .flatten()
        .map(|s| s.count())
        .sum::<u32>()
        + owner.host().cursor().map_or(0, Stack::count))
}
fn resource_tick(owner: &GameplaySlice) -> Result<u64, String> {
    Ok(owner
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?
        .ground
        .tick)
}

#[test]
fn hand_finish_receipts_clock_placement_and_terminal_budget_use_actual_codecs() -> Result<(), String>
{
    let mut owner = owner()?;
    let budget = owner
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?
        .ledger
        .material_budget;
    let id = owner.queue_initial_position().map_err(show)?;
    drain(&mut owner);
    assert!(matches!(
        acknowledge(&mut owner, id, [8.5, 1.0, 8.5])?,
        GameplayReport::MotionAcknowledged { .. }
    ));
    assert_eq!(owner.ground_tick(), 0);
    assert_eq!(resource_tick(&owner)?, 0);
    assert!(matches!(
        act(&mut owner, 0, 1)?,
        GameplayReport::Action {
            result: Ok(None),
            ..
        }
    ));
    drain(&mut owner);
    for _ in 0..20 {
        assert!(matches!(
            act(&mut owner, 1, 0)?,
            GameplayReport::Action {
                result: Ok(None),
                ..
            }
        ));
        drain(&mut owner);
    }
    assert_eq!(progress(&owner)?.last_sequence(), Some(1));
    assert_eq!(owner.ground_tick(), 0);
    rejected(act(&mut owner, 3, 2)?)?;
    drain(&mut owner);
    assert_eq!(owner.pending_ack(), Some(2));
    assert_eq!(
        owner.host().editor().block(TARGET).map_err(show)?,
        BlockState(9)
    );
    let packets = tick(&mut owner)?;
    assert!(packets.iter().any(|p| matches!(
        gameplay::decode_clientbound(p.id, p.as_bytes(), limits().gameplay),
        Ok(ClientboundGameplay::Acknowledgement(2))
    )));
    assert_eq!(owner.pending_ack(), None);
    for _ in 0..3 {
        tick(&mut owner)?;
    }
    assert_eq!(owner.ground_tick(), 4);
    assert_eq!(resource_tick(&owner)?, 4);
    let before = state(&owner)?;
    assert!(send(&mut owner, action(3, 2)?).is_err());
    assert_eq!(state(&owner)?, before);
    let completed = act(&mut owner, 3, 3)?;
    let GameplayReport::Action {
        sequence: 3,
        result: Ok(Some(SliceOutcome::Broken(broken))),
    } = completed
    else {
        return Err(format!(
            "committed resource finish did not report Broken: {completed:?}"
        ));
    };
    assert_eq!(
        broken.world,
        ironleaf_sim::BlockEvent {
            tick: 1,
            command_index: 0,
            position: TARGET,
            outcome: ironleaf_sim::BlockOutcome::Applied {
                previous: BlockState(9),
                current: BlockState(2)
            },
        }
    );
    assert_eq!(broken.actor_revision, before.actor_revision);
    assert_eq!(
        broken.actor_revision,
        owner.host().actor().map_err(show)?.revision
    );
    assert_eq!(broken.remaining_items, 4);
    assert_eq!(
        broken.remaining_items,
        owner.host().actor().map_err(show)?.inventory.slots()[0].map_or(0, Stack::count)
    );
    drain(&mut owner);
    assert_eq!(
        owner.host().editor().block(TARGET).map_err(show)?,
        BlockState(2)
    );
    assert_eq!(total(&owner)?, 8);
    assert!(owner.host().ground_items().is_empty());
    let resources = owner
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?;
    assert_eq!(resources.ledger.destroyed_material, 1);
    assert_eq!(resources.ledger.material_budget, budget);
    assert_eq!(resources.ledger.spent_wear, 0);
    assert_eq!(resources.ledger.tool_budget, 0);
    send(&mut owner, ServerboundGameplay::SelectedSlot(1)).map_err(show)?;
    drain(&mut owner);
    success(send(&mut owner, placement(4)?).map_err(show)?)?;
    let packets = drain(&mut owner);
    assert!(packets.iter().any(|p| matches!(
        gameplay_inventory::decode_inventory_payload(p.id, p.as_bytes(), limits().inventory),
        Ok(InventoryPayload::Slot(ContainerSlot {
            slot: 37,
            stack: Some(InventoryStack { count: 1, .. }),
            ..
        }))
    )));
    assert_eq!(
        owner.host().editor().block(TARGET).map_err(show)?,
        BlockState(9)
    );
    assert_eq!(total(&owner)?, 7);
    tick(&mut owner)?;
    let saved = owner
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?;
    let motion = owner.host().motion_snapshot();
    assert_eq!(saved.ledger.material_budget, budget);
    assert_eq!(saved.ledger.destroyed_material, 1);
    let parts = owner.into_session_parts().map_err(show)?;
    assert_eq!(parts.motion, motion);
    assert_eq!(parts.resources, Some(saved.clone()));
    let restored = SliceHost::restore_resource_mode(
        parts,
        CONTEXT,
        config()?,
        Some((physics()?, saved.ground.tick)),
    )
    .map_err(show)?;
    assert_eq!(restored.resource_snapshot().map_err(show)?, Some(saved));
    assert_eq!(restored.motion_snapshot(), motion);
    assert_eq!(
        restored.actor().map_err(show)?.inventory.slots()[1].map(Stack::count),
        Some(1)
    );
    Ok(())
}

#[test]
fn zero_cancel_selection_and_cursor_actor_revision_invalidate_only_the_attempt()
-> Result<(), String> {
    let mut owner = owner()?;
    success(act(&mut owner, 0, 1)?)?;
    drain(&mut owner);
    assert!(matches!(
        act(&mut owner, 2, 0)?,
        GameplayReport::Action {
            result: Ok(None),
            ..
        }
    ));
    drain(&mut owner);
    assert_eq!(progress(&owner)?.last_sequence(), Some(1));
    assert!(progress(&owner)?.attempt().is_none());
    success(act(&mut owner, 0, 2)?)?;
    drain(&mut owner);
    for slot in [1, 0] {
        send(&mut owner, ServerboundGameplay::SelectedSlot(slot)).map_err(show)?;
        drain(&mut owner);
    }
    assert!(progress(&owner)?.attempt().is_none());
    assert_eq!(owner.ground_tick(), 0);
    rejected(act(&mut owner, 3, 3)?)?;
    drain(&mut owner);
    assert_eq!(progress(&owner)?.last_sequence(), Some(3));
    success(act(&mut owner, 0, 4)?)?;
    drain(&mut owner);
    let bytes = inventory_click(owner.inventory_state(), 36, 1, &[(36, Some(2))], Some(2));
    assert!(matches!(
        owner
            .trusted_payload(play_inventory_request::PACKET_ID, &bytes)
            .map_err(show)?,
        GameplayReport::InventoryApplied { .. }
    ));
    drain(&mut owner);
    for _ in 0..4 {
        tick(&mut owner)?;
    }
    rejected(act(&mut owner, 3, 5)?)?;
    drain(&mut owner);
    assert_eq!(
        owner.host().editor().block(TARGET).map_err(show)?,
        BlockState(9)
    );
    assert_eq!(owner.host().cursor().map(Stack::count), Some(2));
    assert_eq!(total(&owner)?, 8);
    assert_eq!(
        owner
            .host()
            .resource_snapshot()
            .map_err(show)?
            .ok_or("resources")?
            .ledger
            .destroyed_material,
        0
    );
    let parts = owner.into_session_parts().map_err(show)?;
    assert_eq!(parts.cursor.cursor().map(Stack::count), Some(2));
    assert_eq!(parts.resources.ok_or("retained resources")?.ground.tick, 4);
    Ok(())
}

#[test]
fn action_output_failure_and_backpressure_preserve_progress_clock_budget_and_quota()
-> Result<(), String> {
    let mut owner = owner()?;
    // The valid action body is11 bytes; its opaque five-byte block ID needs13
    // output bytes. This isolates response preflight from request decoding.
    owner.mapping.fill_id = i32::MAX;
    success(act(&mut owner, 0, 1)?)?;
    rejected(act(&mut owner, 3, 2)?)?;
    let before = state(&owner)?;
    assert!(matches!(
        send(&mut owner, action(3, 3)?),
        Err(GameplaySliceError::OutputPending)
    ));
    assert!(matches!(
        owner.tick(),
        Err(GameplaySliceError::OutputPending)
    ));
    assert_eq!(state(&owner)?, before);
    drain(&mut owner);
    for _ in 0..4 {
        tick(&mut owner)?;
    }
    owner.limits.gameplay.maximum_payload_bytes = 11;
    let before = state(&owner)?;
    assert!(send(&mut owner, action(3, 3)?).is_err());
    assert_eq!(state(&owner)?, before);
    owner.limits.gameplay = limits().gameplay;
    success(act(&mut owner, 3, 3)?)?;
    drain(&mut owner);
    // Placement reaches inventory output preflight with an otherwise valid body.
    owner.limits.inventory.maximum_payload_bytes = 1;
    let before = state(&owner)?;
    assert!(send(&mut owner, placement(4)?).is_err());
    assert_eq!(state(&owner)?, before);
    owner.limits.inventory = limits().inventory;
    success(send(&mut owner, placement(4)?).map_err(show)?)?;
    drain(&mut owner);
    assert_eq!(total(&owner)?, 7);
    Ok(())
}

#[test]
fn malformed_negative_and_replayed_requests_never_grant_resource_or_clock_effects()
-> Result<(), String> {
    let mut owner = owner()?;
    let value = action(0, 1)?;
    let encoded = gameplay::encode_serverbound(&value, limits().gameplay).map_err(show)?;
    let before = state(&owner)?;
    for end in [0, 1, encoded.as_bytes().len() - 1] {
        assert!(
            owner
                .trusted_payload(value.id(), &encoded.as_bytes()[..end])
                .is_err()
        );
        assert_eq!(state(&owner)?, before);
    }
    let mut negative = encoded.as_bytes()[..encoded.as_bytes().len() - 1].to_vec();
    let (raw, n) = ironleaf_wire::primitive::encode_varint(-1);
    negative.extend_from_slice(&raw[..n]);
    assert!(owner.trusted_payload(value.id(), &negative).is_err());
    assert_eq!(state(&owner)?, before);
    success(act(&mut owner, 0, 1)?)?;
    drain(&mut owner);
    let before = state(&owner)?;
    assert!(send(&mut owner, action(0, 1)?).is_err());
    assert_eq!(state(&owner)?, before);
    for _ in 0..16 {
        send(
            &mut owner,
            ServerboundGameplay::Move(gameplay::Movement {
                position: Some([8.5, 1.0, 8.5]),
                rotation: None,
                flags: 0,
            }),
        )
        .map_err(show)?;
    }
    assert_eq!(owner.ground_tick(), 0);
    assert_eq!(resource_tick(&owner)?, 0);
    assert_eq!(
        owner
            .host()
            .resource_snapshot()
            .map_err(show)?
            .ok_or("resources")?
            .ledger
            .destroyed_material,
        0
    );
    Ok(())
}

#[test]
fn correction_ack_freezes_clock_and_deferred_close_returns_cursor_without_budget_loss()
-> Result<(), String> {
    let mut owner = owner()?;
    let bytes = inventory_click(owner.inventory_state(), 36, 1, &[(36, Some(2))], Some(2));
    owner
        .trusted_payload(play_inventory_request::PACKET_ID, &bytes)
        .map_err(show)?;
    drain(&mut owner);
    let budget = owner
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?
        .ledger
        .material_budget;
    let initial = owner.queue_initial_position().map_err(show)?;
    drain(&mut owner);
    let before = state(&owner)?;
    assert!(matches!(
        owner.tick(),
        Err(GameplaySliceError::PendingPosition)
    ));
    assert_eq!(state(&owner)?, before);
    assert!(matches!(
        send(&mut owner, action(0, 1)?),
        Err(GameplaySliceError::PendingPosition)
    ));
    assert_eq!(state(&owner)?, before);
    assert!(matches!(
        owner.trusted_payload(0x13, &[0]).map_err(show)?,
        GameplayReport::InventoryCloseDeferred
    ));
    assert_eq!(owner.host().cursor().map(Stack::count), Some(2));
    assert_eq!(owner.ground_tick(), 0);
    assert!(matches!(
        acknowledge(&mut owner, initial, [8.5, 2.0, 8.5])?,
        GameplayReport::Teleport { result: Err(_), .. }
    ));
    let replacement = owner.pending_teleport().ok_or("replacement")?;
    drain(&mut owner);
    assert_eq!(replacement.motion_stamp().ok_or("stamp")?.tick, 0);
    assert!(matches!(
        acknowledge(&mut owner, replacement.id(), replacement.position())?,
        GameplayReport::MotionAcknowledged { .. }
    ));
    assert_eq!(owner.ground_tick(), 0);
    assert_eq!(resource_tick(&owner)?, 0);
    tick(&mut owner)?;
    assert!(owner.host().cursor().is_none());
    assert!(owner.host().actor().map_err(show)?.inventory.slots()[36].is_none());
    assert_eq!(
        owner.host().actor().map_err(show)?.inventory.slots()[40].map(Stack::count),
        Some(1)
    );
    assert_eq!(total(&owner)?, 8);
    assert_eq!(
        owner
            .host()
            .resource_snapshot()
            .map_err(show)?
            .ok_or("resources")?
            .ledger
            .material_budget,
        budget
    );
    let parts = owner.into_session_parts().map_err(show)?;
    assert!(parts.cursor.cursor().is_none());
    assert!(parts.resources.is_some());
    Ok(())
}

#[test]
fn tools_ground_and_legacy_constructor_routes_refuse_resource_projection() -> Result<(), String> {
    for (tool, ground) in [(true, false), (false, true), (true, true)] {
        assert!(
            GameplaySlice::new_resource_hand_motion(host(tool, ground)?, mapping(), limits())
                .is_err()
        );
    }
    assert!(GameplaySlice::new(host(false, false)?, mapping(), limits()).is_err());
    assert!(GameplaySlice::new_motion(host(false, false)?, mapping(), limits()).is_err());
    Ok(())
}

#[test]
fn refused_body_placement_receipt_preserves_an_existing_timed_attempt() -> Result<(), String> {
    let mut owner = owner()?;
    success(act(&mut owner, 0, 1)?)?;
    drain(&mut owner);
    let attempt = progress(&owner)?.attempt().ok_or("started attempt")?;
    let body = ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
        hand: 0,
        packed_position: packed_position::pack(8, 0, 8).map_err(show)?,
        face: 1,
        relative_hit: [0.5; 3],
        inside: false,
        world_border_hit: false,
        sequence: 2,
    });
    rejected(send(&mut owner, body).map_err(show)?)?;
    drain(&mut owner);
    assert_eq!(progress(&owner)?.attempt(), Some(attempt));
    assert_eq!(progress(&owner)?.last_sequence(), Some(2));
    assert_eq!(owner.ground_tick(), 0);
    assert_eq!(
        owner.host().editor().block(TARGET).map_err(show)?,
        BlockState(9)
    );
    for _ in 0..4 {
        tick(&mut owner)?;
    }
    success(act(&mut owner, 3, 3)?)?;
    drain(&mut owner);
    assert_eq!(
        owner.host().editor().block(TARGET).map_err(show)?,
        BlockState(2)
    );
    assert_eq!(
        owner
            .host()
            .resource_snapshot()
            .map_err(show)?
            .ok_or("resources")?
            .ledger
            .destroyed_material,
        1
    );
    assert_eq!(total(&owner)?, 8);
    Ok(())
}

fn bootstrap_limits() -> crate::candidate_bootstrap::BootstrapLimits {
    crate::candidate_bootstrap::BootstrapLimits {
        maximum_bytes: crate::candidate_bootstrap::MAXIMUM_BOOTSTRAP_BYTES,
        chunk: crate::candidate_chunk::CandidateChunkLimits {
            maximum_output_bytes: 131072,
            maximum_cells: 98304,
            maximum_comparisons: 196608,
        },
        gameplay: limits(),
    }
}
fn projection_credits() -> ironleaf_integration::section_projection::ProjectionCredits {
    ironleaf_integration::section_projection::ProjectionCredits {
        cells: 98304,
        comparisons: 196608,
    }
}

#[test]
fn resource_bootstrap_loading_and_exact_ack_gate_the_same_owned_clock_and_actions()
-> Result<(), String> {
    use crate::candidate_bootstrap::{
        BootstrapError, BootstrapReport, BootstrapSpec, CandidateBootstrap,
    };
    let mut bootstrap = CandidateBootstrap::new_resource_hand_motion(
        host(false, false)?,
        mapping(),
        BootstrapSpec {
            player_id: 1,
            seed: 0,
            sea_level: 0,
        },
        bootstrap_limits(),
        &mut projection_credits(),
    )
    .map_err(show)?;
    let saved = bootstrap
        .gameplay()
        .host()
        .resource_snapshot()
        .map_err(show)?;
    let value = action(0, 1)?;
    let start = gameplay::encode_serverbound(&value, limits().gameplay).map_err(show)?;
    assert!(matches!(
        bootstrap.tick(),
        Err(BootstrapError::OutputPending)
    ));
    assert!(matches!(
        bootstrap.trusted_payload(value.id(), start.as_bytes()),
        Err(BootstrapError::OutputPending)
    ));
    assert_eq!(resource_tick(bootstrap.gameplay())?, 0);
    let mut initial = Vec::new();
    while let Some(packet) = bootstrap.pop_output() {
        initial.push(packet);
    }
    assert_eq!(initial.len(), 24);
    assert_eq!(
        initial.iter().map(|p| p.as_bytes().len()).sum::<usize>(),
        bootstrap.initial_bytes()
    );
    assert!(!bootstrap.ready_for_actions());
    assert!(matches!(
        bootstrap.tick(),
        Err(BootstrapError::LoadingPending)
    ));
    assert!(matches!(
        bootstrap.trusted_payload(value.id(), start.as_bytes()),
        Err(BootstrapError::LoadingPending)
    ));
    assert!(matches!(
        bootstrap
            .trusted_payload(0x0b, &1.0_f32.to_be_bytes())
            .map_err(show)?,
        BootstrapReport::BatchReceived(1.0)
    ));
    assert!(!bootstrap.ready_for_actions());
    assert!(matches!(
        bootstrap.tick(),
        Err(BootstrapError::LoadingPending)
    ));
    assert!(matches!(
        bootstrap.trusted_payload(value.id(), start.as_bytes()),
        Err(BootstrapError::LoadingPending)
    ));
    assert!(matches!(
        bootstrap.trusted_payload(0x2c, &[]).map_err(show)?,
        BootstrapReport::Loaded
    ));
    assert!(!bootstrap.ready_for_actions());
    assert!(matches!(
        bootstrap.tick(),
        Err(BootstrapError::LoadingPending)
    ));
    assert!(matches!(
        bootstrap.trusted_payload(value.id(), start.as_bytes()),
        Err(BootstrapError::LoadingPending)
    ));
    assert_eq!(bootstrap.gameplay().ground_tick(), 0);
    assert_eq!(resource_tick(bootstrap.gameplay())?, 0);
    assert_eq!(
        bootstrap
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?,
        saved
    );
    assert!(progress(bootstrap.gameplay())?.attempt().is_none());
    let pending = bootstrap
        .gameplay()
        .pending_teleport()
        .ok_or("initial correction")?;
    let payload = teleport::encode_accept(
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
    assert!(matches!(
        bootstrap
            .trusted_payload(teleport::ACCEPT_ID, payload.as_bytes())
            .map_err(show)?,
        BootstrapReport::Gameplay(GameplayReport::MotionAcknowledged { .. })
    ));
    assert!(bootstrap.ready_for_actions());
    assert_eq!(bootstrap.gameplay().ground_tick(), 0);
    assert_eq!(resource_tick(bootstrap.gameplay())?, 0);
    assert_eq!(
        bootstrap
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?,
        saved
    );
    bootstrap.tick().map_err(show)?;
    assert_eq!(bootstrap.gameplay().ground_tick(), 1);
    assert_eq!(resource_tick(bootstrap.gameplay())?, 1);
    while bootstrap.pop_output().is_some() {}
    assert!(matches!(
        bootstrap
            .trusted_payload(value.id(), start.as_bytes())
            .map_err(show)?,
        BootstrapReport::Gameplay(GameplayReport::Action { result: Ok(_), .. })
    ));
    assert_eq!(
        progress(bootstrap.gameplay())?
            .attempt()
            .ok_or("started through bootstrap")?
            .started_at(),
        1
    );
    let early = action(3, 2)?;
    let body = gameplay::encode_serverbound(&early, limits().gameplay).map_err(show)?;
    assert!(matches!(
        bootstrap
            .trusted_payload(early.id(), body.as_bytes())
            .map_err(show)?,
        BootstrapReport::Gameplay(GameplayReport::Action { result: Err(_), .. })
    ));
    while bootstrap.pop_output().is_some() {}
    for next in 2..=5 {
        bootstrap.tick().map_err(show)?;
        assert_eq!(bootstrap.gameplay().ground_tick(), next);
        assert_eq!(resource_tick(bootstrap.gameplay())?, next);
        while bootstrap.pop_output().is_some() {}
    }
    let finish = action(3, 3)?;
    let body = gameplay::encode_serverbound(&finish, limits().gameplay).map_err(show)?;
    assert!(matches!(
        bootstrap
            .trusted_payload(finish.id(), body.as_bytes())
            .map_err(show)?,
        BootstrapReport::Gameplay(GameplayReport::Action { result: Ok(_), .. })
    ));
    assert_eq!(
        bootstrap
            .gameplay()
            .host()
            .editor()
            .block(TARGET)
            .map_err(show)?,
        BlockState(2)
    );
    assert_eq!(
        bootstrap
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?
            .ok_or("resources")?
            .ledger
            .destroyed_material,
        1
    );
    assert!(bootstrap.gameplay().host().ground_items().is_empty());
    assert_eq!(total(bootstrap.gameplay())?, 8);
    Ok(())
}

#[test]
fn failed_resource_bootstrap_output_bound_preserves_projection_credits() -> Result<(), String> {
    use crate::candidate_bootstrap::{BootstrapSpec, CandidateBootstrap};
    let mut credits = projection_credits();
    let before = credits;
    let mut bounded = bootstrap_limits();
    bounded.maximum_bytes = 0;
    assert!(
        CandidateBootstrap::new_resource_hand_motion(
            host(false, false)?,
            mapping(),
            BootstrapSpec {
                player_id: 1,
                seed: 0,
                sea_level: 0
            },
            bounded,
            &mut credits
        )
        .is_err()
    );
    assert_eq!(credits, before);
    Ok(())
}

#[test]
fn ordered_motion_queue_overflow_issues_action_limit_correction_and_recovers() -> Result<(), String>
{
    let mut owner = owner()?;
    let start = owner.host().position();
    assert_eq!(owner.ground_tick(), 0);
    let move_pkt = |x: f64| {
        ServerboundGameplay::Move(gameplay::Movement {
            position: Some([x, start[1], start[2]]),
            rotation: None,
            flags: 1,
        })
    };

    for step_idx in 1..=16 {
        let report =
            send(&mut owner, move_pkt(start[0] + 0.1 * f64::from(step_idx))).map_err(show)?;
        assert!(matches!(report, GameplayReport::MotionQueued { .. }));
    }
    assert_eq!(owner.ground_tick(), 0);
    assert_eq!(owner.host().position(), start);

    // 17th consecutive ordered Move without an intervening tick triggers a recoverable
    // ActionLimit correction (0x49) rather than tearing down the session.
    let overflow = send(&mut owner, move_pkt(start[0] + 1.7)).map_err(show)?;
    assert!(matches!(
        overflow,
        GameplayReport::Movement {
            result: Err(FractionalFailure {
                error: FractionalError::ActionLimit,
                ..
            }),
            ..
        }
    ));
    assert_eq!(
        owner.last_movement_refusal(),
        Some(MovementRefusal::ActionLimit)
    );
    let pending = owner
        .pending_teleport()
        .ok_or("expected 0x49 pending teleport")?;
    let outputs = drain(&mut owner);
    assert!(outputs.iter().any(|packet| packet.id == 0x49));
    assert_eq!(owner.ground_tick(), 0);
    assert_eq!(owner.host().position(), start);

    // 18th Move while correction is pending is deferred rather than rejected.
    let deferred = send(&mut owner, move_pkt(start[0] + 0.2)).map_err(show)?;
    assert!(matches!(
        deferred,
        GameplayReport::DeferredMovement {
            reason: MovementDeferral::AwaitingCorrection
        }
    ));

    // AcceptTeleportation clears pending_teleport(), allowing normal Move + tick recovery.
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
    assert!(matches!(
        owner
            .trusted_payload(teleport::ACCEPT_ID, ack.as_bytes())
            .map_err(show)?,
        GameplayReport::MotionAcknowledged { .. }
    ));
    assert!(owner.pending_teleport().is_none());

    assert!(matches!(
        send(&mut owner, move_pkt(start[0] + 0.1)).map_err(show)?,
        GameplayReport::MotionQueued { .. }
    ));
    assert!(!owner.tick().map_err(show)?);
    assert_eq!(owner.ground_tick(), 1);
    assert!((owner.host().position()[0] - (start[0] + 0.1)).abs() < 1e-6);
    Ok(())
}
