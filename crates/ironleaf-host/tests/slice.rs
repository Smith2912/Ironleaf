//! Original operator fixtures with fictional states/items, not captured game inputs.
//! No sockets, filesystem, authentication or Java gameplay execution.
use ironleaf_host::slice::{
    MAXIMUM_OPERATOR_BYTES, NetworkRefusal, OperatorIntent, OperatorParseError, SliceHost,
    SliceInputError, SliceOutcome, parse_operator,
};
use ironleaf_integration::{
    flat_initialization::FlatContext,
    section_projection::{MapLimits, StateMapping, StateRegistryMap},
    survival_slice::initialize_survival_slice,
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    BlockOutcome,
    inventory::{ItemId, Stack},
};
use ironleaf_world::{
    LocalBlockPos,
    flat::{FlatCredits, FlatLimits, FlatSpec},
};

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn host() -> Result<SliceHost, String> {
    let context = FlatContext {
        dimension_id: 3,
        biome_id: 5,
        minimum_y: 0,
        maximum_y: 16,
    };
    let map = StateRegistryMap::new(
        &[
            StateMapping {
                state: BlockState(101),
                external_id: 17,
            },
            StateMapping {
                state: BlockState(202),
                external_id: 29,
            },
        ],
        MapLimits { maximum_entries: 2 },
    )
    .map_err(show)?;
    let output = initialize_survival_slice(
        FlatSpec {
            position: ChunkPos { x: 0, z: 0 },
            base_y: 0,
            height: 1,
            default_state: BlockState(101),
            fill_state: BlockState(202),
        },
        context,
        &map,
        ItemId(303),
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
    SliceHost::new(output, context, BlockState(202), ItemId(303)).map_err(show)
}

#[derive(Debug, PartialEq)]
struct Observed {
    position: [f64; 3],
    actions: u32,
    actor_revision: u64,
    world_revision: u64,
    entries: Vec<(LocalBlockPos, BlockState)>,
    slots: Vec<Option<Stack>>,
}
fn observe(host: &SliceHost) -> Result<Observed, String> {
    let actor = host.actor().map_err(show)?;
    Ok(Observed {
        position: host.position(),
        actions: host.accepted_actions(),
        actor_revision: actor.revision,
        world_revision: host.editor().revision(),
        entries: host
            .editor()
            .prepare_checkpoint()
            .map_err(show)?
            .snapshot()
            .entries
            .clone(),
        slots: actor.inventory.slots().to_vec(),
    })
}

#[test]
fn parsed_operator_routes_fractional_move_actual_placement_debit_and_no_drop_break()
-> Result<(), String> {
    let mut host = host()?;
    match host.operator_input(b"move 0 8.5 1 8.25").map_err(show)? {
        SliceOutcome::Moved(report) => {
            assert_eq!(report.position, [8.5, 1.0, 8.25]);
            assert_eq!(report.actor_revision, 0);
        }
        other => return Err(format!("expected movement: {other:?}")),
    }
    let target = BlockPos { x: 10, y: 1, z: 8 };
    match host.operator_input(b"place 0 0 10 1 8 101").map_err(show)? {
        SliceOutcome::Placed(report) => {
            assert_eq!(
                report.world.outcome,
                BlockOutcome::Applied {
                    previous: BlockState(101),
                    current: BlockState(202)
                }
            );
            assert_eq!(report.actor_revision, 1);
            assert_eq!(report.remaining_items, 7);
        }
        other => return Err(format!("expected placement: {other:?}")),
    }
    assert_eq!(host.editor().block(target).map_err(show)?, BlockState(202));
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[0]
            .ok_or("stack")?
            .count(),
        7
    );
    match host.operator_input(b"break 1 1 10 1 8 202").map_err(show)? {
        SliceOutcome::Broken(report) => {
            assert_eq!(
                report.world.outcome,
                BlockOutcome::Applied {
                    previous: BlockState(202),
                    current: BlockState(101)
                }
            );
            assert_eq!(report.actor_revision, 1);
            assert_eq!(report.remaining_items, 7);
        }
        other => return Err(format!("expected break: {other:?}")),
    }
    assert_eq!(host.editor().block(target).map_err(show)?, BlockState(101));
    assert_eq!(host.editor().revision(), 2);
    assert_eq!(host.accepted_actions(), 3);
    Ok(())
}

#[test]
fn closed_network_rejects_even_operator_shaped_bytes_without_model_changes() -> Result<(), String> {
    let mut host = host()?;
    host.operator_input(b"move 0 8.25 1 8").map_err(show)?;
    let before = observe(&host)?;
    for input in [
        &b""[..],
        &b"place 0 0 10 1 8 101"[..],
        &b"\xff\x00\x01"[..],
        &[0; MAXIMUM_OPERATOR_BYTES + 1][..],
    ] {
        assert_eq!(
            host.network_input(input),
            Err(NetworkRefusal::AuthenticationUnavailable)
        );
        assert_eq!(observe(&host)?, before);
    }
    Ok(())
}

#[test]
fn complete_single_command_parse_preflight_rejects_suffix_limits_and_nonfinite_values()
-> Result<(), String> {
    let mut host = host()?;
    let before = observe(&host)?;
    for input in [
        &b"place 0 0 10 1 8 101 extra"[..],
        &b"move 0 8.5 1 8\nplace 1 0 10 1 8 101"[..],
        &b"move 0 8 1"[..],
        &b"move -1 8 1 8"[..],
        &b"place 0 0 2147483648 1 8 101"[..],
        &b"break 0 0 10 1 8 -1"[..],
        &b"move 0 NaN 1 8"[..],
        &b"move 0 inf 1 8"[..],
        &b"move 0 8 1 \xff"[..],
    ] {
        assert!(matches!(
            host.operator_input(input),
            Err(SliceInputError::Parse(_))
        ));
        assert_eq!(observe(&host)?, before);
    }
    let mut exact = [b' '; MAXIMUM_OPERATOR_BYTES];
    exact[..14].copy_from_slice(b"move 0 8 1 8  ");
    assert!(matches!(
        parse_operator(&exact),
        Ok(OperatorIntent::Move {
            actor_revision: 0,
            position: [8.0, 1.0, 8.0]
        })
    ));
    assert_eq!(
        parse_operator(&[b' '; MAXIMUM_OPERATOR_BYTES + 1]),
        Err(OperatorParseError::InputLimit)
    );
    assert_eq!(observe(&host)?, before);
    Ok(())
}

#[test]
fn controller_refusals_return_last_position_and_preserve_world_inventory_revisions()
-> Result<(), String> {
    let mut host = host()?;
    host.operator_input(b"move 0 8.5 1 8").map_err(show)?;
    let before = observe(&host)?;
    for intent in [
        OperatorIntent::Move {
            actor_revision: 1,
            position: [8.75, 1.0, 8.0],
        },
        OperatorIntent::Move {
            actor_revision: 0,
            position: [10.0, 1.0, 8.0],
        },
        OperatorIntent::Move {
            actor_revision: 0,
            position: [f64::NAN, 1.0, 8.0],
        },
        OperatorIntent::Place {
            actor_revision: 0,
            world_revision: 1,
            position: BlockPos { x: 10, y: 1, z: 8 },
            expected: BlockState(101),
        },
        OperatorIntent::Place {
            actor_revision: 0,
            world_revision: 0,
            position: BlockPos { x: 8, y: 1, z: 8 },
            expected: BlockState(101),
        },
        OperatorIntent::Break {
            actor_revision: 0,
            world_revision: 0,
            position: BlockPos { x: 8, y: 0, z: 8 },
            expected: BlockState(202),
        },
    ] {
        let refusal = host
            .handle(intent)
            .err()
            .ok_or("unexpected accepted action")?;
        assert_eq!(refusal.correction, before.position);
        assert_eq!(observe(&host)?, before);
    }
    Ok(())
}
