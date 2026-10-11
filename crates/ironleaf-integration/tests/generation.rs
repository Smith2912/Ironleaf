//! Original terrain/edit/motion fixture source, compiled but never executed here.
use ironleaf_integration::{
    edit_owner::ChunkEditor,
    generation::{GenerationEditError, generate_editor},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos, WorldError};
use ironleaf_sim::{
    BlockCommand, BlockOutcome,
    movement::{MotionDelta, MotionError, MotionLimits, move_point},
};
use ironleaf_world::generation::{GenerationError, GenerationLimits, GenerationSpec};

const LIMITS: GenerationLimits = GenerationLimits {
    maximum_samples: 256,
    maximum_draws: 256,
    maximum_entries: 256,
};
fn spec(position: ChunkPos) -> GenerationSpec {
    GenerationSpec {
        position,
        seed: 0,
        minimum_y: 0,
        maximum_y: 1,
        default_state: BlockState(0),
        fill_state: BlockState(1),
    }
}
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn descend(
    editor: &ChunkEditor,
    actor: &mut BlockPos,
) -> Result<ironleaf_sim::movement::MotionReport, MotionError> {
    move_point(
        actor,
        MotionDelta { x: 0, y: -1, z: 0 },
        MotionLimits {
            maximum_distance_cells: 1,
            maximum_queries: 2,
        },
        |position| editor.block(position),
        |state| state == BlockState(1),
    )
}

#[test]
fn generated_dirty_resident_connects_collision_edit_and_checkpoint_state() -> Result<(), String> {
    let mut generated =
        generate_editor(spec(ChunkPos { x: 0, z: 0 }), LIMITS, 256).map_err(show)?;
    assert_eq!((generated.samples, generated.draws), (256, 256));
    assert!(generated.editor.is_dirty());
    assert_eq!(generated.editor.persisted_generation(), None);
    assert_eq!(generated.editor.revision(), 0);
    let ground = BlockPos { x: 0, y: 0, z: 0 };
    // Origin's authored seed mix is zero; Random(0)'s first31 result1569741360
    // lies in the upper half, so power-of-two bound2 selects height1.
    assert_eq!(generated.editor.block(ground), Ok(BlockState(1)));
    let mut actor = BlockPos { y: 1, ..ground };
    let report = descend(&generated.editor, &mut actor).map_err(show)?;
    assert_eq!(report.blocked_axes, [false, true, false]);
    assert_eq!(actor.y, 1);
    let event = generated
        .editor
        .apply(BlockCommand {
            position: ground,
            expected: BlockState(1),
            replacement: BlockState(0),
        })
        .map_err(show)?;
    assert!(matches!(
        event.outcome,
        BlockOutcome::Applied {
            previous: BlockState(1),
            current: BlockState(0)
        }
    ));
    assert_eq!(generated.editor.revision(), 1);
    descend(&generated.editor, &mut actor).map_err(show)?;
    assert_eq!(actor, ground);
    let checkpoint = generated.editor.prepare_checkpoint().map_err(show)?;
    assert_eq!(checkpoint.expected_generation(), None);
    assert_eq!(checkpoint.revision(), 1);
    assert!(
        checkpoint
            .snapshot()
            .entries
            .iter()
            .all(|(local, _)| !(local.x == 0 && local.y == 0 && local.z == 0))
    );
    Ok(())
}

#[test]
fn editor_cap_prevents_staging_and_negative_resident_queries_do_not_load_neighbors()
-> Result<(), String> {
    assert!(matches!(
        generate_editor(spec(ChunkPos { x: 0, z: 0 }), LIMITS, 0),
        Err(GenerationEditError::Generation(GenerationError::EntryLimit))
    ));
    let generated = generate_editor(spec(ChunkPos { x: -1, z: 0 }), LIMITS, 256).map_err(show)?;
    let mut actor = BlockPos { x: -1, y: 1, z: 0 };
    let before = actor;
    assert_eq!(
        move_point(
            &mut actor,
            MotionDelta { x: 1, y: 0, z: 0 },
            MotionLimits {
                maximum_distance_cells: 1,
                maximum_queries: 2
            },
            |position| generated.editor.block(position),
            |_| false
        ),
        Err(MotionError::World(WorldError::Unavailable))
    );
    assert_eq!(actor, before);
    assert_eq!(generated.editor.revision(), 0);
    Ok(())
}
