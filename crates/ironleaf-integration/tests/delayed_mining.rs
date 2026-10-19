//! Original synthetic delayed-finish transactions over actual custody owners.
//! Explicit elapsed intervals are project policy, not reference deadline,
//! client, motion, authenticated admission, output transport or durability proof.
use ironleaf_integration::{
    action_sequence::SequenceError,
    actors::{ActorHandle, ActorLimits, ActorState, Actors},
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    mining_harvest::{
        HarvestError, HarvestIntent, HarvestPolicy, PreparedHarvest, prepare_delayed_harvest,
        prepare_harvest,
    },
    mining_progress::{MiningProgress, MiningRefusal, MiningTiming, TimedAttempt},
    mining_resources::{
        MiningResourceProfile, MiningResourceSnapshot, MiningResources, ResourceView,
    },
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    BlockCommand,
    ground_items::{GroundItems, GroundItemsSnapshot},
    inventory::{Inventory, InventorySession, ItemId, Stack, ToolWear},
};
use ironleaf_storage::actors::{ActorRecord, ActorRecordLimits};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

type TestResult = Result<(), String>;
const TARGET: BlockPos = BlockPos { x: 8, y: 1, z: 9 };
const FEET: BlockPos = BlockPos { x: 8, y: 1, z: 8 };
const CONTEXT: FlatContext = FlatContext {
    dimension_id: 0,
    biome_id: 0,
    minimum_y: 0,
    maximum_y: 8,
};
const POLICY: HarvestPolicy = HarvestPolicy {
    wear_cost: 1,
    pickup_delay: 2,
    maximum_staged_slots: 41,
    maximum_staged_entries: 64,
};
const RECORD: ActorRecordLimits = ActorRecordLimits {
    maximum_bytes: 2048,
    maximum_actors: 1,
    maximum_slots_per_actor: 41,
    maximum_total_slots: 41,
};
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn timing() -> Result<MiningTiming, String> {
    MiningTiming::new(4, 2)
        .map_err(show)?
        .with_delayed_completion(6, 4)
        .map_err(show)
}
fn tool(damage: u32) -> Result<Stack, String> {
    Ok(Stack::tool(
        ItemId(24),
        ToolWear::new(damage, 10).map_err(show)?,
    ))
}
struct Fixture {
    actors: Actors,
    actor: ActorHandle,
    editor: ChunkEditor,
    ground: GroundItems,
    menu: InventorySession,
    resources: MiningResources,
    progress: MiningProgress,
}
#[derive(Debug, PartialEq)]
struct State {
    actor: ActorRecord,
    actor_revision: u64,
    actor_changes: u64,
    world: ChunkSnapshot,
    world_revision: u64,
    ground: GroundItemsSnapshot,
    menu: InventorySession,
    ledger: MiningResourceSnapshot,
    attempt: Option<TimedAttempt>,
    pending: Option<(i32, TimedAttempt)>,
    highwater: Option<i32>,
    ack: Option<i32>,
}
impl Fixture {
    fn new(damage: Option<u32>, capacity: usize, timing: MiningTiming) -> Result<Self, String> {
        let profile = MiningResourceProfile::new(BlockState(9), ItemId(23), 8, ItemId(24), 10)
            .map_err(show)?;
        let mut inventory = Inventory::new(41, 41, 8).map_err(show)?;
        inventory
            .set_slot(0, damage.map(tool).transpose()?)
            .map_err(show)?;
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
                default_state: BlockState(0),
                entries: vec![(LocalBlockPos { x: 8, y: 1, z: 9 }, BlockState(9))],
            },
            64,
        )
        .map_err(show)?;
        let ground = GroundItems::new(capacity, 64).map_err(show)?;
        let menu = InventorySession::with_cursor(Some(Stack::new(ItemId(23), 2).map_err(show)?));
        let resources = MiningResources::fresh(
            profile,
            ResourceView {
                editor: &editor,
                inventory: actors.view(actor).map_err(show)?.inventory,
                cursor: menu.cursor(),
                ground: ground.items(),
            },
        )
        .map_err(show)?;
        Ok(Self {
            actors,
            actor,
            editor,
            ground,
            menu,
            resources,
            progress: MiningProgress::new(profile, timing),
        })
    }
    fn start(&mut self, sequence: i32) -> TestResult {
        assert_eq!(
            self.progress
                .prepare_start(
                    sequence,
                    TARGET,
                    &self.actors,
                    self.actor,
                    &self.editor,
                    &self.ground,
                    CONTEXT
                )
                .map_err(show)?
                .commit(),
            Ok(None)
        );
        Ok(())
    }
    fn stop(&mut self, sequence: i32) -> TestResult {
        assert_eq!(
            self.progress
                .prepare_pending_finish(sequence, TARGET, &self.actors, &self.editor, &self.ground)
                .map_err(show)?
                .commit(),
            Ok(None)
        );
        Ok(())
    }
    fn tick(&mut self, count: u64) -> TestResult {
        for _ in 0..count {
            let next = self
                .ground
                .tick()
                .checked_add(1)
                .ok_or("fixture clock overflow")?;
            self.ground.prepare_tick(next).map_err(show)?.commit();
        }
        Ok(())
    }
    fn intent(&self, sequence: i32) -> HarvestIntent {
        HarvestIntent {
            sequence,
            target: TARGET,
            menu_revision: self.menu.revision(),
            ground_revision: self.ground.revision(),
            resource_revision: self.resources.revision(),
        }
    }
    fn delayed(
        &mut self,
        intent: HarvestIntent,
        policy: HarvestPolicy,
    ) -> Result<PreparedHarvest<'_>, HarvestError> {
        prepare_delayed_harvest(
            &mut self.progress,
            &mut self.actors,
            &mut self.editor,
            &mut self.ground,
            &mut self.menu,
            &mut self.resources,
            intent,
            policy,
        )
    }
    fn direct(&mut self, sequence: i32) -> Result<PreparedHarvest<'_>, HarvestError> {
        let intent = self.intent(sequence);
        prepare_harvest(
            &mut self.progress,
            &mut self.actors,
            &mut self.editor,
            &mut self.ground,
            &mut self.menu,
            &mut self.resources,
            intent,
            POLICY,
        )
    }
    fn state(&self) -> Result<State, String> {
        Ok(State {
            actor: self
                .actors
                .prepare_checkpoint(RECORD)
                .map_err(show)?
                .record()
                .clone(),
            actor_revision: self.actors.view(self.actor).map_err(show)?.revision,
            actor_changes: self.actors.change_revision(),
            world: self
                .editor
                .prepare_checkpoint()
                .map_err(show)?
                .snapshot()
                .clone(),
            world_revision: self.editor.revision(),
            ground: self.ground.try_snapshot().map_err(show)?,
            menu: self.menu.clone(),
            ledger: self.resources.snapshot(),
            attempt: self.progress.attempt(),
            pending: self.progress.pending_finish(),
            highwater: self.progress.last_sequence(),
            ack: self.progress.pending_ack(),
        })
    }
    fn validate(&self) -> TestResult {
        self.resources
            .validate(ResourceView {
                editor: &self.editor,
                inventory: self.actors.view(self.actor).map_err(show)?.inventory,
                cursor: self.menu.cursor(),
                ground: self.ground.items(),
            })
            .map_err(show)
    }
}

#[test]
fn accepted_early_stop_reaches_full_deadline_once_with_wear_drop_and_conservation() -> TestResult {
    let mut f = Fixture::new(Some(3), 8, timing()?)?;
    let initial = f.resources.snapshot();
    f.start(1)?;
    let attempt = f.progress.attempt().ok_or("attempt")?;
    assert_eq!(
        (
            attempt.started_at(),
            attempt.ready_at(),
            attempt.completion_at()
        ),
        (0, 2, Some(4))
    );
    f.tick(1)?;
    f.stop(2)?;
    assert_eq!(f.progress.pending_finish(), Some((2, attempt)));
    assert_eq!(f.progress.last_sequence(), Some(2));
    assert_eq!(f.progress.take_tick_ack(), Some(2));
    f.tick(2)?;
    let before = f.state()?;
    assert_eq!(
        f.delayed(f.intent(2), POLICY).err(),
        Some(HarvestError::Mining(MiningRefusal::NotReady))
    );
    assert_eq!(f.state()?, before);
    f.tick(1)?;
    let report = f.delayed(f.intent(2), POLICY).map_err(show)?.commit();
    assert_eq!(report.proof.attempt(), attempt);
    assert_eq!(report.proof.observed_tick(), 4);
    assert_eq!(report.tool.map(|t| t.spent), Some(1));
    assert_eq!(
        report
            .tool
            .and_then(|t| t.after)
            .and_then(Stack::wear)
            .map(ToolWear::damage),
        Some(4)
    );
    assert_eq!(f.editor.block(TARGET).map_err(show)?, BlockState(0));
    assert_eq!(f.ground.items().len(), 1);
    assert_eq!(f.ground.items()[0].id, 1);
    assert_eq!(
        f.ground.items()[0].stack,
        Stack::new(ItemId(23), 1).map_err(show)?
    );
    assert_eq!(f.ground.items()[0].available_at, 6);
    assert_eq!(f.menu.cursor().map(Stack::count), Some(2));
    assert_eq!(
        f.resources.snapshot().material_budget,
        initial.material_budget
    );
    assert_eq!(f.resources.snapshot().tool_budget, initial.tool_budget);
    assert_eq!(f.resources.snapshot().spent_wear, initial.spent_wear + 1);
    assert_eq!(f.resources.snapshot().destroyed_material, 0);
    assert_eq!(f.progress.pending_finish(), None);
    assert_eq!(f.progress.attempt(), None);
    assert_eq!(f.progress.last_sequence(), Some(2));
    assert_eq!(f.progress.pending_ack(), None);
    f.validate()?;
    let after = f.state()?;
    assert!(f.delayed(f.intent(2), POLICY).is_err());
    assert_eq!(f.state()?, after);
    Ok(())
}

#[test]
fn immediate_stop_threshold_is_not_replaced_by_full_completion_time() -> TestResult {
    for damage in [Some(3), None] {
        let mut f = Fixture::new(damage, 8, timing()?)?;
        f.start(1)?;
        let attempt = f.progress.attempt().ok_or("attempt")?;
        let stop = attempt.ready_at();
        assert!(Some(stop) < attempt.completion_at());
        f.tick(stop)?;
        let report = f.direct(2).map_err(show)?.commit();
        assert_eq!(report.proof.observed_tick(), stop);
        assert_eq!(f.progress.pending_finish(), None);
        assert_eq!(f.editor.block(TARGET).map_err(show)?, BlockState(0));
        assert_eq!(report.tool.is_some(), damage.is_some());
        f.validate()?;
    }
    Ok(())
}

#[test]
fn explicit_14_and_199_elapsed_policy_waits_until_exact_full_boundary() -> TestResult {
    for (damage, stop, full) in [(Some(3), 10, 14), (None, 139, 199)] {
        let selected = MiningTiming::new(139, 10)
            .map_err(show)?
            .with_delayed_completion(199, 14)
            .map_err(show)?;
        let mut f = Fixture::new(damage, 8, selected)?;
        f.start(1)?;
        let attempt = f.progress.attempt().ok_or("attempt")?;
        assert_eq!(attempt.ready_at(), stop);
        assert_eq!(attempt.completion_at(), Some(full));
        f.stop(2)?;
        f.tick(full - 1)?;
        assert_eq!(
            f.progress
                .prepare_delayed_completion(&f.actors, &f.editor, &f.ground)
                .err(),
            Some(MiningRefusal::NotReady)
        );
        f.tick(1)?;
        let report = f.delayed(f.intent(2), POLICY).map_err(show)?.commit();
        assert_eq!(report.proof.observed_tick(), full);
        assert_eq!(
            f.resources.snapshot().destroyed_material,
            u64::from(damage.is_none())
        );
        assert_eq!(f.ground.items().len(), usize::from(damage.is_some()));
        f.validate()?;
    }
    Ok(())
}

#[test]
fn legacy_timing_and_no_stop_never_grant_automatic_completion() -> TestResult {
    let mut legacy = Fixture::new(Some(3), 8, MiningTiming::new(4, 2).map_err(show)?)?;
    legacy.start(1)?;
    assert_eq!(
        legacy.progress.attempt().ok_or("attempt")?.completion_at(),
        None
    );
    assert_eq!(
        legacy
            .progress
            .prepare_finish(2, TARGET, &legacy.actors, &legacy.editor, &legacy.ground)
            .map_err(show)?
            .commit(),
        Err(MiningRefusal::NotReady)
    );
    assert_eq!(legacy.progress.pending_finish(), None);
    legacy.tick(10)?;
    assert_eq!(
        legacy
            .progress
            .prepare_delayed_completion(&legacy.actors, &legacy.editor, &legacy.ground)
            .err(),
        Some(MiningRefusal::MissingAttempt)
    );
    let mut f = Fixture::new(Some(3), 8, timing()?)?;
    f.start(1)?;
    f.tick(10)?;
    let before = f.state()?;
    assert_eq!(
        f.progress
            .prepare_delayed_completion(&f.actors, &f.editor, &f.ground)
            .err(),
        Some(MiningRefusal::MissingAttempt)
    );
    assert_eq!(f.state()?, before);
    Ok(())
}

#[test]
fn receipt_ack_and_completion_guard_are_separate_and_never_mint_sequence() -> TestResult {
    let mut f = Fixture::new(Some(3), 8, timing()?)?;
    f.start(1)?;
    f.stop(i32::MAX)?;
    let pending = f.progress.pending_finish();
    assert_eq!(f.progress.pending_ack(), Some(i32::MAX));
    f.tick(4)?;
    let before = f.state()?;
    let guard = f
        .progress
        .prepare_delayed_completion(&f.actors, &f.editor, &f.ground)
        .map_err(show)?;
    assert!(guard.outcome().map_err(show)?.is_some());
    drop(guard);
    assert_eq!(f.state()?, before);
    assert_eq!(f.progress.pending_finish(), pending);
    f.progress
        .prepare_delayed_completion(&f.actors, &f.editor, &f.ground)
        .map_err(show)?
        .commit()
        .map_err(show)?
        .ok_or("proof")?;
    assert_eq!(f.progress.last_sequence(), Some(i32::MAX));
    assert_eq!(f.progress.take_tick_ack(), Some(i32::MAX));
    assert_eq!(f.progress.take_tick_ack(), None);
    assert_eq!(f.progress.pending_finish(), None);
    assert_eq!(f.progress.attempt(), None);
    assert_eq!(
        f.progress
            .prepare_delayed_completion(&f.actors, &f.editor, &f.ground)
            .err(),
        Some(MiningRefusal::MissingAttempt)
    );
    Ok(())
}

#[test]
fn discarded_early_stop_guard_preserves_every_field_and_replay_is_refused_after_commit()
-> TestResult {
    let mut f = Fixture::new(Some(3), 8, timing()?)?;
    f.start(1)?;
    let before = f.state()?;
    let guard = f
        .progress
        .prepare_pending_finish(2, TARGET, &f.actors, &f.editor, &f.ground)
        .map_err(show)?;
    assert_eq!(guard.outcome(), Ok(None));
    drop(guard);
    assert_eq!(f.state()?, before);
    f.stop(2)?;
    let accepted = f.state()?;
    for sequence in [-1, 1, 2] {
        assert_eq!(
            f.progress
                .prepare_pending_finish(sequence, TARGET, &f.actors, &f.editor, &f.ground)
                .err(),
            Some(if sequence < 0 {
                SequenceError::NegativeSequence
            } else {
                SequenceError::StaleSequence
            })
        );
        assert_eq!(f.state()?, accepted);
    }
    Ok(())
}

#[test]
fn cancelled_switched_and_same_clock_replacement_attempts_cannot_complete_old_stop() -> TestResult {
    for change in 0..3 {
        let mut f = Fixture::new(Some(3), 8, timing()?)?;
        f.start(1)?;
        f.stop(2)?;
        match change {
            0 => {
                f.progress
                    .prepare_cancel(0, TARGET, &f.actors, &f.editor)
                    .map_err(show)?
                    .commit()
                    .map_err(show)?;
            }
            1 => {
                f.progress.select_slot(1).map_err(show)?;
                f.progress.select_slot(0).map_err(show)?;
            }
            _ => {
                f.start(3)?;
            } // Identical target/tool/tick still represents a new attempt.
        }
        assert_eq!(f.progress.pending_finish(), None);
        f.tick(4)?;
        assert_eq!(
            f.progress
                .prepare_delayed_completion(&f.actors, &f.editor, &f.ground)
                .err(),
            Some(MiningRefusal::MissingAttempt)
        );
        assert_eq!(f.editor.block(TARGET).map_err(show)?, BlockState(9));
        assert_eq!(
            f.actors.view(f.actor).map_err(show)?.inventory.slots()[0],
            Some(tool(3)?)
        );
        f.validate()?;
    }
    Ok(())
}

#[test]
fn delayed_completion_rechecks_actor_tool_and_world_custody_without_mutating_failed_owner()
-> TestResult {
    for change in 0..3 {
        let mut f = Fixture::new(Some(3), 8, timing()?)?;
        f.start(1)?;
        f.stop(2)?;
        match change {
            0 => {
                f.actors
                    .prepare_position(f.actor, 0, FEET, BlockPos { z: 7, ..FEET })
                    .map_err(show)?
                    .commit();
            }
            1 => {
                f.actors
                    .prepare_tool_wear(f.actor, 0, 0, tool(3)?, 1, 41)
                    .map_err(show)?
                    .commit();
            }
            _ => {
                f.editor
                    .apply(BlockCommand {
                        position: TARGET,
                        expected: BlockState(9),
                        replacement: BlockState(0),
                    })
                    .map_err(show)?;
            }
        }
        f.tick(4)?;
        let before = f.state()?;
        assert!(
            f.progress
                .prepare_delayed_completion(&f.actors, &f.editor, &f.ground)
                .is_err()
        );
        assert!(f.delayed(f.intent(2), POLICY).is_err());
        assert_eq!(f.state()?, before);
    }
    Ok(())
}

#[test]
fn wrong_target_and_wrong_accepted_sequence_cannot_retarget_pending_harvest() -> TestResult {
    let mut f = Fixture::new(Some(3), 8, timing()?)?;
    f.start(1)?;
    let before = f.state()?;
    let other = BlockPos { x: 9, ..TARGET };
    let guard = f
        .progress
        .prepare_pending_finish(2, other, &f.actors, &f.editor, &f.ground)
        .map_err(show)?;
    assert!(guard.outcome().is_err());
    drop(guard);
    assert_eq!(f.state()?, before);
    f.stop(2)?;
    f.tick(4)?;
    let before = f.state()?;
    for intent in [
        HarvestIntent {
            target: other,
            ..f.intent(2)
        },
        f.intent(1),
        f.intent(3),
    ] {
        assert!(f.delayed(intent, POLICY).is_err());
        assert_eq!(f.state()?, before);
    }
    f.delayed(f.intent(2), POLICY).map_err(show)?.commit();
    f.validate()?;
    Ok(())
}

#[test]
fn output_guard_discard_preserves_pending_and_all_harvest_owners_for_exact_retry() -> TestResult {
    let mut f = Fixture::new(Some(3), 8, timing()?)?;
    f.start(1)?;
    f.stop(2)?;
    f.tick(4)?;
    let before = f.state()?;
    for _discarded_output_plan in 0..3 {
        let guard = f.delayed(f.intent(2), POLICY).map_err(show)?;
        assert_eq!(
            guard.preview_editor().block(TARGET).map_err(show)?,
            BlockState(0)
        );
        assert_eq!(guard.preview_ground().len(), 1);
        assert_eq!(
            guard.preview_inventory().slots()[0]
                .and_then(Stack::wear)
                .map(ToolWear::damage),
            Some(4)
        );
        drop(guard);
        assert_eq!(f.state()?, before);
        f.validate()?;
    }
    f.delayed(f.intent(2), POLICY).map_err(show)?.commit();
    assert_eq!(f.progress.last_sequence(), Some(2));
    assert_eq!(f.ground.items().len(), 1);
    f.validate()?;
    Ok(())
}

#[test]
fn stale_intents_ground_capacity_and_drop_clock_failure_preserve_pending_transaction() -> TestResult
{
    let mut f = Fixture::new(Some(3), 8, timing()?)?;
    f.start(1)?;
    f.stop(2)?;
    f.tick(4)?;
    let good = f.intent(2);
    let before = f.state()?;
    for intent in [
        HarvestIntent {
            menu_revision: good.menu_revision + 1,
            ..good
        },
        HarvestIntent {
            ground_revision: good.ground_revision + 1,
            ..good
        },
        HarvestIntent {
            resource_revision: good.resource_revision + 1,
            ..good
        },
    ] {
        assert!(f.delayed(intent, POLICY).is_err());
        assert_eq!(f.state()?, before);
    }
    let overflow = HarvestPolicy {
        pickup_delay: u64::MAX,
        ..POLICY
    };
    assert!(f.delayed(good, overflow).is_err());
    assert_eq!(f.state()?, before);
    let mut closed = Fixture::new(Some(3), 0, timing()?)?;
    closed.start(1)?;
    closed.stop(2)?;
    closed.tick(4)?;
    let before = closed.state()?;
    assert!(closed.delayed(closed.intent(2), POLICY).is_err());
    assert_eq!(closed.state()?, before);
    closed.validate()?;
    Ok(())
}

#[test]
fn full_time_policy_validation_and_clock_overflow_or_regression_grant_no_proof() -> TestResult {
    for (hand, tool) in [(3, 4), (6, 1), (0, 0)] {
        assert_eq!(
            MiningTiming::new(4, 2)
                .map_err(show)?
                .with_delayed_completion(hand, tool),
            Err(MiningRefusal::InvalidTiming)
        );
    }
    assert!(
        MiningTiming::new(4, 2)
            .map_err(show)?
            .with_delayed_completion(4, 2)
            .is_ok()
    );
    let mut f = Fixture::new(Some(3), 8, timing()?)?;
    let mut snapshot = f.ground.try_snapshot().map_err(show)?;
    snapshot.tick = u64::MAX - 3;
    f.ground = GroundItems::from_snapshot(&snapshot, 8, 64).map_err(show)?;
    assert_eq!(
        f.progress
            .prepare_start(1, TARGET, &f.actors, f.actor, &f.editor, &f.ground, CONTEXT)
            .map_err(show)?
            .commit(),
        Err(MiningRefusal::ClockOverflow)
    );
    assert_eq!(f.progress.pending_finish(), None);
    let mut f = Fixture::new(Some(3), 8, timing()?)?;
    f.tick(5)?;
    f.start(1)?;
    f.stop(2)?;
    let mut snapshot = f.ground.try_snapshot().map_err(show)?;
    snapshot.tick = 4;
    f.ground = GroundItems::from_snapshot(&snapshot, 8, 64).map_err(show)?;
    let before = f.state()?;
    assert_eq!(
        f.progress
            .prepare_delayed_completion(&f.actors, &f.editor, &f.ground)
            .err(),
        Some(MiningRefusal::ClockRegression)
    );
    assert_eq!(f.state()?, before);
    Ok(())
}

#[test]
fn newer_stop_and_receipts_cannot_rebind_pending_identity_or_extend_absolute_deadline() -> TestResult
{
    let mut f = Fixture::new(Some(3), 8, timing()?)?;
    f.start(1)?;
    f.tick(1)?;
    f.stop(2)?;
    let original = f.progress.pending_finish().ok_or("pending finish")?;
    assert_eq!(original.1.completion_at(), Some(4));
    let guard = f
        .progress
        .prepare_pending_finish(3, TARGET, &f.actors, &f.editor, &f.ground)
        .map_err(show)?;
    assert!(guard.outcome().is_err());
    assert!(guard.commit().is_err());
    assert_eq!(f.progress.pending_finish(), Some(original));
    f.progress.prepare_receipt(4).map_err(show)?.commit();
    let other = BlockPos { x: 9, ..TARGET };
    let guard = f
        .progress
        .prepare_pending_finish(5, other, &f.actors, &f.editor, &f.ground)
        .map_err(show)?;
    assert!(guard.outcome().is_err());
    assert!(guard.commit().is_err());
    assert_eq!(f.progress.pending_finish(), Some(original));
    assert_eq!(f.progress.last_sequence(), Some(5));
    assert_eq!(f.progress.pending_ack(), Some(5));
    f.tick(3)?;
    let before = f.state()?;
    assert!(f.delayed(f.intent(3), POLICY).is_err());
    assert!(f.delayed(f.intent(5), POLICY).is_err());
    assert_eq!(f.state()?, before);
    let report = f.delayed(f.intent(2), POLICY).map_err(show)?.commit();
    assert_eq!(report.proof.attempt(), original.1);
    assert_eq!(report.proof.observed_tick(), 4);
    assert_eq!(f.progress.last_sequence(), Some(5));
    assert_eq!(f.progress.take_tick_ack(), Some(5));
    assert_eq!(f.progress.take_tick_ack(), None);
    assert_eq!(f.progress.pending_finish(), None);
    assert_eq!(f.ground.items().len(), 1);
    f.validate()?;
    Ok(())
}

#[test]
fn dropped_replacement_start_and_cancel_guards_preserve_original_pending_finish() -> TestResult {
    let mut f = Fixture::new(Some(3), 8, timing()?)?;
    f.start(1)?;
    f.stop(2)?;
    let before = f.state()?;
    let replacement = f
        .progress
        .prepare_start(3, TARGET, &f.actors, f.actor, &f.editor, &f.ground, CONTEXT)
        .map_err(show)?;
    assert_eq!(replacement.outcome(), Ok(None));
    drop(replacement);
    assert_eq!(f.state()?, before);
    let cancel = f
        .progress
        .prepare_cancel(0, TARGET, &f.actors, &f.editor)
        .map_err(show)?;
    assert_eq!(cancel.outcome(), Ok(None));
    drop(cancel);
    assert_eq!(f.state()?, before);
    f.tick(4)?;
    f.delayed(f.intent(2), POLICY).map_err(show)?.commit();
    assert_eq!(f.progress.last_sequence(), Some(2));
    assert_eq!(f.ground.items().len(), 1);
    f.validate()?;
    Ok(())
}
