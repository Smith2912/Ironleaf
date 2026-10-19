//! Original logical-tick progress tests using real custody owners. No client,
//! authenticated admission, physical timing or atomic harvest is exercised here.
use ironleaf_integration::{
    action_sequence::SequenceError,
    actors::{ActorHandle, ActorLimits, ActorState, Actors},
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    mining_progress::{MiningProgress, MiningRefusal, MiningTiming},
    mining_resources::{MiningResourceProfile, MiningResources, ResourceEffect, ResourceView},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    BlockCommand,
    ground_items::{GroundItems, GroundItemsSnapshot},
    inventory::{Inventory, ItemId, Stack, ToolWear},
};
use ironleaf_storage::actors::{ActorRecord, ActorRecordLimits};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

type TestResult = Result<(), String>;
type ModelState = (ActorRecord, ChunkSnapshot, GroundItemsSnapshot, u64, u64);
const TARGET: BlockPos = BlockPos { x: 9, y: 1, z: 8 };
const FEET: BlockPos = BlockPos { x: 8, y: 1, z: 8 };
const RECORD: ActorRecordLimits = ActorRecordLimits {
    maximum_bytes: 2048,
    maximum_actors: 1,
    maximum_slots_per_actor: 41,
    maximum_total_slots: 41,
};
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn profile() -> Result<MiningResourceProfile, String> {
    MiningResourceProfile::new(BlockState(9), ItemId(23), 8, ItemId(24), 10).map_err(show)
}
fn tool(damage: u32) -> Result<Stack, String> {
    Ok(Stack::tool(
        ItemId(24),
        ToolWear::new(damage, 10).map_err(show)?,
    ))
}
fn progress() -> Result<MiningProgress, String> {
    Ok(MiningProgress::new(
        profile()?,
        MiningTiming::new(5, 2).map_err(show)?,
    ))
}
fn context() -> FlatContext {
    FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: 0,
        maximum_y: 8,
    }
}
struct Fixture {
    actors: Actors,
    actor: ActorHandle,
    editor: ChunkEditor,
    ground: GroundItems,
}
fn fixture(held: Option<Stack>) -> Result<Fixture, String> {
    let mut inventory = Inventory::new(41, 41, 8).map_err(show)?;
    inventory.set_slot(0, held).map_err(show)?;
    let mut actors = Actors::new(ActorLimits {
        maximum_actors: 1,
        maximum_inventory_slots: 41,
        maximum_stack_count: 8,
    })
    .map_err(show)?;
    let actor = actors
        .admit(ActorState {
            position: FEET,
            inventory,
        })
        .map_err(show)?;
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(2),
            entries: vec![(LocalBlockPos { x: 9, y: 1, z: 8 }, BlockState(9))],
        },
        16,
    )
    .map_err(show)?;
    Ok(Fixture {
        actors,
        actor,
        editor,
        ground: GroundItems::new(8, 64).map_err(show)?,
    })
}
fn model(fixture: &Fixture) -> Result<ModelState, String> {
    Ok((
        fixture
            .actors
            .prepare_checkpoint(RECORD)
            .map_err(show)?
            .record()
            .clone(),
        fixture
            .editor
            .prepare_checkpoint()
            .map_err(show)?
            .snapshot()
            .clone(),
        fixture.ground.try_snapshot().map_err(show)?,
        fixture.actors.change_revision(),
        fixture.editor.revision(),
    ))
}
fn start(owner: &mut MiningProgress, fixture: &Fixture, sequence: i32) -> TestResult {
    assert_eq!(
        owner
            .prepare_start(
                sequence,
                TARGET,
                &fixture.actors,
                fixture.actor,
                &fixture.editor,
                &fixture.ground,
                context()
            )
            .map_err(show)?
            .commit(),
        Ok(None)
    );
    Ok(())
}

#[test]
fn early_finish_receipts_replay_and_exact_ready_tick_never_create_clock_credit() -> TestResult {
    let mut fixture = fixture(Some(tool(7)?))?;
    let mut owner = progress()?;
    let before = model(&fixture)?;
    start(&mut owner, &fixture, 1)?;
    let attempt = owner.attempt().ok_or("attempt")?;
    assert_eq!(
        (
            attempt.started_at(),
            attempt.ready_at(),
            attempt.selected_slot()
        ),
        (0, 2, 0)
    );
    assert!(attempt.suitable_tool());
    assert_eq!(attempt.held(), Some(tool(7)?));
    let candidate = owner
        .prepare_finish(2, TARGET, &fixture.actors, &fixture.editor, &fixture.ground)
        .map_err(show)?;
    assert_eq!(candidate.outcome(), Err(MiningRefusal::NotReady));
    drop(candidate);
    assert_eq!(owner.last_sequence(), Some(1));
    assert_eq!(owner.pending_ack(), Some(1));
    assert_eq!(owner.attempt(), Some(attempt));
    assert_eq!(
        owner
            .prepare_finish(2, TARGET, &fixture.actors, &fixture.editor, &fixture.ground)
            .map_err(show)?
            .commit(),
        Err(MiningRefusal::NotReady)
    );
    assert_eq!(
        owner
            .prepare_finish(2, TARGET, &fixture.actors, &fixture.editor, &fixture.ground)
            .err(),
        Some(SequenceError::StaleSequence)
    );
    assert_eq!(owner.take_tick_ack(), Some(2));
    assert_eq!(owner.take_tick_ack(), None);
    fixture.ground.advance_tick(1).map_err(show)?;
    assert_eq!(
        owner
            .prepare_finish(3, TARGET, &fixture.actors, &fixture.editor, &fixture.ground)
            .map_err(show)?
            .commit(),
        Err(MiningRefusal::NotReady)
    );
    fixture.ground.advance_tick(2).map_err(show)?;
    let proof = owner
        .prepare_finish(4, TARGET, &fixture.actors, &fixture.editor, &fixture.ground)
        .map_err(show)?
        .commit()
        .map_err(show)?
        .ok_or("proof")?;
    assert_eq!(proof.attempt(), attempt);
    assert_eq!(proof.profile(), profile()?);
    assert_eq!(proof.observed_tick(), 2);
    assert_eq!(owner.attempt(), None);
    assert_eq!(owner.pending_ack(), Some(4));
    assert_eq!(
        owner
            .prepare_finish(5, TARGET, &fixture.actors, &fixture.editor, &fixture.ground)
            .map_err(show)?
            .commit(),
        Err(MiningRefusal::MissingAttempt)
    );
    let after = model(&fixture)?;
    assert_eq!(
        (&after.0, &after.1, after.3, after.4),
        (&before.0, &before.1, before.3, before.4)
    );
    assert_eq!(fixture.ground.tick(), 2);
    assert_eq!(fixture.ground.revision(), 0);
    Ok(())
}

#[test]
fn empty_and_plain_resource_hands_use_only_explicit_hand_intervals() -> TestResult {
    for held in [None, Some(Stack::new(ItemId(23), 3).map_err(show)?)] {
        let mut fixture = fixture(held)?;
        let mut owner = progress()?;
        start(&mut owner, &fixture, 1)?;
        let attempt = owner.attempt().ok_or("hand attempt")?;
        assert!(!attempt.suitable_tool());
        assert_eq!(attempt.ready_at(), 5);
        for sequence in 2..=5 {
            assert_eq!(
                owner
                    .prepare_finish(
                        sequence,
                        TARGET,
                        &fixture.actors,
                        &fixture.editor,
                        &fixture.ground
                    )
                    .map_err(show)?
                    .commit(),
                Err(MiningRefusal::NotReady)
            );
        }
        assert_eq!(fixture.ground.tick(), 0);
        for tick in 1..=4 {
            fixture.ground.advance_tick(tick).map_err(show)?;
        }
        assert_eq!(
            owner
                .prepare_finish(6, TARGET, &fixture.actors, &fixture.editor, &fixture.ground)
                .map_err(show)?
                .commit(),
            Err(MiningRefusal::NotReady)
        );
        fixture.ground.advance_tick(5).map_err(show)?;
        let proof = owner
            .prepare_finish(7, TARGET, &fixture.actors, &fixture.editor, &fixture.ground)
            .map_err(show)?
            .commit()
            .map_err(show)?
            .ok_or("hand proof")?;
        assert_eq!(proof.attempt().held(), held);
        assert_eq!(proof.observed_tick(), 5);
    }
    Ok(())
}

#[test]
fn output_discard_preserves_progress_ledger_and_every_actual_owner() -> TestResult {
    let mut fixture = fixture(Some(tool(7)?))?;
    let mut owner = progress()?;
    let actor = fixture.actors.view(fixture.actor).map_err(show)?;
    let mut ledger = MiningResources::fresh(
        profile()?,
        ResourceView {
            editor: &fixture.editor,
            inventory: actor.inventory,
            cursor: None,
            ground: fixture.ground.items(),
        },
    )
    .map_err(show)?;
    let ledger_before = ledger.snapshot();
    let before = model(&fixture)?;
    let staged = owner
        .prepare_start(
            1,
            TARGET,
            &fixture.actors,
            fixture.actor,
            &fixture.editor,
            &fixture.ground,
            context(),
        )
        .map_err(show)?;
    drop(staged);
    assert_eq!(
        (owner.attempt(), owner.last_sequence(), owner.pending_ack()),
        (None, None, None)
    );
    assert_eq!(model(&fixture)?, before);
    start(&mut owner, &fixture, 1)?;
    fixture.ground.advance_tick(1).map_err(show)?;
    fixture.ground.advance_tick(2).map_err(show)?;
    let before = model(&fixture)?;
    let active = owner.attempt();
    let staged = owner
        .prepare_finish(2, TARGET, &fixture.actors, &fixture.editor, &fixture.ground)
        .map_err(show)?;
    assert!(staged.outcome().map_err(show)?.is_some());
    let actor = fixture.actors.view(fixture.actor).map_err(show)?;
    let accounting = ledger
        .prepare_transition(
            0,
            ResourceEffect::Conserve,
            ResourceView {
                editor: &fixture.editor,
                inventory: actor.inventory,
                cursor: None,
                ground: fixture.ground.items(),
            },
        )
        .map_err(show)?;
    drop(accounting);
    drop(staged); // Neither a progress proof preview nor accounting grants an effect.
    assert_eq!(model(&fixture)?, before);
    assert_eq!(ledger.snapshot(), ledger_before);
    assert_eq!(
        (owner.attempt(), owner.last_sequence(), owner.pending_ack()),
        (active, Some(1), Some(1))
    );
    Ok(())
}

#[test]
fn cancel_zero_switch_away_back_and_direct_cancel_preserve_sequence_highwater() -> TestResult {
    let fixture = fixture(Some(tool(7)?))?;
    let mut owner = progress()?;
    start(&mut owner, &fixture, 1)?;
    let active = owner.attempt();
    assert_eq!(
        owner
            .prepare_cancel(
                0,
                BlockPos { x: 10, ..TARGET },
                &fixture.actors,
                &fixture.editor
            )
            .err(),
        Some(SequenceError::TargetMismatch)
    );
    drop(
        owner
            .prepare_cancel(0, TARGET, &fixture.actors, &fixture.editor)
            .map_err(show)?,
    );
    assert_eq!(owner.attempt(), active);
    assert_eq!(
        owner
            .prepare_cancel(0, TARGET, &fixture.actors, &fixture.editor)
            .map_err(show)?
            .commit(),
        Ok(None)
    );
    assert_eq!(
        (owner.attempt(), owner.last_sequence(), owner.pending_ack()),
        (None, Some(1), Some(1))
    );
    assert_eq!(
        owner
            .prepare_finish(2, TARGET, &fixture.actors, &fixture.editor, &fixture.ground)
            .map_err(show)?
            .commit(),
        Err(MiningRefusal::MissingAttempt)
    );
    start(&mut owner, &fixture, 3)?;
    owner.select_slot(1).map_err(show)?;
    owner.select_slot(0).map_err(show)?;
    assert_eq!(owner.attempt(), None);
    assert_eq!(
        owner
            .prepare_finish(4, TARGET, &fixture.actors, &fixture.editor, &fixture.ground)
            .map_err(show)?
            .commit(),
        Err(MiningRefusal::MissingAttempt)
    );
    start(&mut owner, &fixture, 5)?;
    let active = owner.attempt();
    owner.select_slot(0).map_err(show)?;
    assert_eq!(owner.attempt(), active);
    assert_eq!(owner.select_slot(9), Err(MiningRefusal::SelectedSlot));
    assert_eq!(owner.attempt(), active);
    owner.cancel();
    assert_eq!(
        (owner.attempt(), owner.last_sequence(), owner.pending_ack()),
        (None, Some(5), Some(5))
    );
    assert_eq!(
        owner
            .prepare_start(
                5,
                TARGET,
                &fixture.actors,
                fixture.actor,
                &fixture.editor,
                &fixture.ground,
                context()
            )
            .err(),
        Some(SequenceError::StaleSequence)
    );
    Ok(())
}

#[test]
fn actor_motion_held_wear_and_world_revision_changes_fence_old_attempts() -> TestResult {
    let mut fixture = fixture(Some(tool(7)?))?;
    let mut owner = progress()?;
    start(&mut owner, &fixture, 1)?;
    fixture
        .actors
        .prepare_position(fixture.actor, 0, FEET, BlockPos { z: 9, ..FEET })
        .map_err(show)?
        .commit();
    fixture.ground.advance_tick(1).map_err(show)?;
    fixture.ground.advance_tick(2).map_err(show)?;
    let before = model(&fixture)?;
    assert_eq!(
        owner
            .prepare_finish(2, TARGET, &fixture.actors, &fixture.editor, &fixture.ground)
            .map_err(show)?
            .commit(),
        Err(MiningRefusal::Sequence(SequenceError::RevisionMismatch))
    );
    assert_eq!(model(&fixture)?, before);
    start(&mut owner, &fixture, 3)?;
    fixture
        .actors
        .prepare_tool_wear(fixture.actor, 1, 0, tool(7)?, 1, 41)
        .map_err(show)?
        .commit();
    let before = model(&fixture)?;
    assert_eq!(
        owner
            .prepare_finish(4, TARGET, &fixture.actors, &fixture.editor, &fixture.ground)
            .map_err(show)?
            .commit(),
        Err(MiningRefusal::Sequence(SequenceError::RevisionMismatch))
    );
    assert_eq!(model(&fixture)?, before);
    start(&mut owner, &fixture, 5)?;
    fixture
        .editor
        .apply(BlockCommand {
            position: BlockPos { x: 10, ..TARGET },
            expected: BlockState(2),
            replacement: BlockState(9),
        })
        .map_err(show)?;
    let before = model(&fixture)?;
    assert_eq!(
        owner
            .prepare_finish(6, TARGET, &fixture.actors, &fixture.editor, &fixture.ground)
            .map_err(show)?
            .commit(),
        Err(MiningRefusal::Sequence(SequenceError::RevisionMismatch))
    );
    assert_eq!(model(&fixture)?, before);
    Ok(())
}

#[test]
fn malformed_held_target_and_negative_requests_keep_custody_and_refuse_explicitly() -> TestResult {
    assert_eq!(MiningTiming::new(0, 2), Err(MiningRefusal::InvalidTiming));
    assert_eq!(MiningTiming::new(5, 0), Err(MiningRefusal::InvalidTiming));
    let timing = MiningTiming::new(5, 2).map_err(show)?;
    assert_eq!((timing.hand_ticks(), timing.tool_ticks()), (5, 2));
    for held in [
        Stack::new(ItemId(99), 1).map_err(show)?,
        Stack::new(ItemId(24), 1).map_err(show)?,
        Stack::tool(ItemId(24), ToolWear::new(0, 11).map_err(show)?),
        Stack::tool(ItemId(23), ToolWear::new(0, 10).map_err(show)?),
    ] {
        let fixture = fixture(Some(held))?;
        let mut owner = progress()?;
        let before = model(&fixture)?;
        assert_eq!(
            owner
                .prepare_start(
                    1,
                    TARGET,
                    &fixture.actors,
                    fixture.actor,
                    &fixture.editor,
                    &fixture.ground,
                    context()
                )
                .map_err(show)?
                .commit(),
            Err(MiningRefusal::HeldItem)
        );
        assert_eq!(model(&fixture)?, before);
        assert_eq!(owner.attempt(), None);
        assert_eq!(owner.pending_ack(), Some(1));
    }
    let fixture = fixture(None)?;
    let mut owner = progress()?;
    let before = model(&fixture)?;
    for target in [
        TARGET,
        BlockPos {
            x: i32::MAX,
            y: i32::MAX,
            z: i32::MIN,
        },
    ] {
        assert_eq!(
            owner
                .prepare_start(
                    -1,
                    target,
                    &fixture.actors,
                    fixture.actor,
                    &fixture.editor,
                    &fixture.ground,
                    context()
                )
                .err(),
            Some(SequenceError::NegativeSequence)
        );
    }
    assert_eq!(
        owner
            .prepare_finish(
                -1,
                TARGET,
                &fixture.actors,
                &fixture.editor,
                &fixture.ground
            )
            .err(),
        Some(SequenceError::NegativeSequence)
    );
    for (sequence, target, reason) in [
        (1, BlockPos { y: 2, ..TARGET }, MiningRefusal::Target),
        (2, BlockPos { x: 12, ..TARGET }, MiningRefusal::Reach),
        (3, BlockPos { x: 16, ..TARGET }, MiningRefusal::Boundary),
        (
            4,
            BlockPos {
                y: i32::MAX,
                ..TARGET
            },
            MiningRefusal::Boundary,
        ),
    ] {
        assert_eq!(
            owner
                .prepare_start(
                    sequence,
                    target,
                    &fixture.actors,
                    fixture.actor,
                    &fixture.editor,
                    &fixture.ground,
                    context()
                )
                .map_err(show)?
                .commit(),
            Err(reason)
        );
        assert_eq!(owner.attempt(), None);
    }
    assert_eq!(model(&fixture)?, before);
    Ok(())
}

#[test]
fn clock_overflow_regression_and_maximum_sequence_grant_no_finish_credit() -> TestResult {
    let mut fixture = fixture(Some(tool(7)?))?;
    let mut owner = progress()?;
    let mut snapshot = fixture.ground.try_snapshot().map_err(show)?;
    snapshot.tick = u64::MAX;
    fixture.ground = GroundItems::from_snapshot(&snapshot, 8, 64).map_err(show)?;
    assert_eq!(
        owner
            .prepare_start(
                1,
                TARGET,
                &fixture.actors,
                fixture.actor,
                &fixture.editor,
                &fixture.ground,
                context()
            )
            .map_err(show)?
            .commit(),
        Err(MiningRefusal::ClockOverflow)
    );
    assert_eq!(owner.attempt(), None);
    snapshot.tick = 7;
    fixture.ground = GroundItems::from_snapshot(&snapshot, 8, 64).map_err(show)?;
    start(&mut owner, &fixture, 2)?;
    snapshot.tick = 6; // Explicit restored-clock fault, never a client tick.
    fixture.ground = GroundItems::from_snapshot(&snapshot, 8, 64).map_err(show)?;
    assert_eq!(
        owner
            .prepare_finish(3, TARGET, &fixture.actors, &fixture.editor, &fixture.ground)
            .map_err(show)?
            .commit(),
        Err(MiningRefusal::ClockRegression)
    );
    owner.cancel();
    start(&mut owner, &fixture, i32::MAX)?;
    owner
        .prepare_cancel(0, TARGET, &fixture.actors, &fixture.editor)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    assert_eq!(
        (owner.last_sequence(), owner.pending_ack()),
        (Some(i32::MAX), Some(i32::MAX))
    );
    assert_eq!(
        owner
            .prepare_finish(
                i32::MAX,
                TARGET,
                &fixture.actors,
                &fixture.editor,
                &fixture.ground
            )
            .err(),
        Some(SequenceError::StaleSequence)
    );
    assert_eq!(
        owner
            .prepare_cancel(-1, TARGET, &fixture.actors, &fixture.editor)
            .err(),
        Some(SequenceError::NegativeSequence)
    );
    assert_eq!(owner.attempt(), None);
    Ok(())
}
