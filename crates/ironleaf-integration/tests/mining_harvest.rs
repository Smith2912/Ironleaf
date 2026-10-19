//! Original staged harvest simulations; no native client or vanilla timing claim.
use ironleaf_integration::{
    actors::{ActorHandle, ActorLimits, ActorState, Actors},
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    ground_pickup::{PickupIntent, PickupPolicy},
    mining_harvest::{
        HarvestError, HarvestIntent, HarvestPolicy, prepare_accounted_pickup, prepare_harvest,
    },
    mining_progress::{MiningProgress, MiningRefusal, MiningTiming},
    mining_resources::{MiningResourceProfile, MiningResources, ResourceView},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    ground_items::GroundItems,
    inventory::{Inventory, InventoryLayout, InventorySession, ItemId, Stack, ToolWear},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
const TARGET: BlockPos = BlockPos { x: 8, y: 1, z: 9 };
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
struct Fixture {
    actors: Actors,
    actor: ActorHandle,
    editor: ChunkEditor,
    ground: GroundItems,
    menu: InventorySession,
    resources: MiningResources,
    progress: MiningProgress,
}
impl Fixture {
    fn new(damage: Option<u32>, ground_capacity: usize) -> Result<Self, String> {
        let profile = MiningResourceProfile::new(BlockState(9), ItemId(23), 8, ItemId(24), 10)
            .map_err(show)?;
        let mut inventory = Inventory::new(41, 41, 8).map_err(show)?;
        if let Some(damage) = damage {
            inventory
                .set_slot(
                    0,
                    Some(Stack::tool(
                        ItemId(24),
                        ToolWear::new(damage, 10).map_err(show)?,
                    )),
                )
                .map_err(show)?;
        }
        let mut actors = Actors::new(ActorLimits {
            maximum_actors: 1,
            maximum_inventory_slots: 41,
            maximum_stack_count: 8,
        })
        .map_err(show)?;
        let actor = actors
            .admit(ActorState {
                position: BlockPos { x: 8, y: 1, z: 8 },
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
        let ground = GroundItems::new(ground_capacity, 64).map_err(show)?;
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
        let progress = MiningProgress::new(profile, MiningTiming::new(4, 2).map_err(show)?);
        Ok(Self {
            actors,
            actor,
            editor,
            ground,
            menu,
            resources,
            progress,
        })
    }
    fn start(&mut self) -> Result<(), String> {
        self.progress
            .prepare_start(
                1,
                TARGET,
                &self.actors,
                self.actor,
                &self.editor,
                &self.ground,
                CONTEXT,
            )
            .map_err(show)?
            .commit()
            .map_err(show)?;
        Ok(())
    }
    fn tick(&mut self, count: u64) -> Result<(), String> {
        for _ in 0..count {
            self.ground
                .advance_tick(self.ground.tick() + 1)
                .map_err(show)?;
        }
        Ok(())
    }
    fn intent(&self) -> HarvestIntent {
        HarvestIntent {
            sequence: 2,
            target: TARGET,
            menu_revision: self.menu.revision(),
            ground_revision: self.ground.revision(),
            resource_revision: self.resources.revision(),
        }
    }
    fn validate(&self) -> Result<(), String> {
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
fn output_failure_discards_block_tool_drop_clock_menu_resource_and_sequence_candidates()
-> Result<(), String> {
    let mut f = Fixture::new(Some(3), 8)?;
    f.start()?;
    f.tick(2)?;
    let intent = f.intent();
    let ground = f.ground.try_snapshot().map_err(show)?;
    let ledger = f.resources.snapshot();
    let menu = f.menu.clone();
    let attempt = f.progress.attempt();
    let before_tool = f.actors.view(f.actor).map_err(show)?.inventory.slots()[0];
    let actor_changes = f.actors.change_revision();
    for _output_failure in ["encode", "queue admission"] {
        let guard = prepare_harvest(
            &mut f.progress,
            &mut f.actors,
            &mut f.editor,
            &mut f.ground,
            &mut f.menu,
            &mut f.resources,
            intent,
            POLICY,
        )
        .map_err(show)?;
        assert_eq!(
            guard.preview_editor().block(TARGET).map_err(show)?,
            BlockState(0)
        );
        assert_eq!(guard.preview_ground().len(), 1);
        assert_eq!(guard.report().tool.map(|t| t.spent), Some(1));
        drop(guard);
        assert_eq!(f.editor.block(TARGET).map_err(show)?, BlockState(9));
        assert_eq!(f.editor.revision(), 0);
        assert_eq!(
            f.actors.view(f.actor).map_err(show)?.inventory.slots()[0],
            before_tool
        );
        assert_eq!(f.actors.view(f.actor).map_err(show)?.revision, 0);
        assert_eq!(f.actors.change_revision(), actor_changes);
        assert_eq!(f.ground.try_snapshot().map_err(show)?, ground);
        assert_eq!(f.resources.snapshot(), ledger);
        assert_eq!(f.menu, menu);
        assert_eq!(f.progress.attempt(), attempt);
        assert_eq!(f.progress.last_sequence(), Some(1));
        f.validate()?;
    }
    Ok(())
}
#[test]
fn timed_tool_harvest_spends_one_use_and_creates_exactly_one_delayed_resource() -> Result<(), String>
{
    let mut f = Fixture::new(Some(3), 8)?;
    f.start()?;
    let intent = f.intent();
    assert_eq!(
        prepare_harvest(
            &mut f.progress,
            &mut f.actors,
            &mut f.editor,
            &mut f.ground,
            &mut f.menu,
            &mut f.resources,
            intent,
            POLICY
        )
        .err(),
        Some(HarvestError::Mining(MiningRefusal::NotReady))
    );
    assert_eq!(f.progress.last_sequence(), Some(1));
    f.tick(2)?;
    let report = prepare_harvest(
        &mut f.progress,
        &mut f.actors,
        &mut f.editor,
        &mut f.ground,
        &mut f.menu,
        &mut f.resources,
        intent,
        POLICY,
    )
    .map_err(show)?
    .commit();
    assert_eq!(f.editor.block(TARGET).map_err(show)?, BlockState(0));
    assert_eq!(report.drop.map(|d| d.stack.count()), Some(1));
    assert_eq!(report.drop.map(|d| d.available_at), Some(4));
    assert_eq!(f.ground.tick(), 2);
    assert_eq!(
        report
            .tool
            .and_then(|t| t.after)
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(4)
    );
    assert_eq!(f.resources.snapshot().material_budget, 3);
    assert_eq!(f.resources.snapshot().spent_wear, 4);
    assert_eq!(f.menu.cursor().map(|s| s.count()), Some(2));
    assert_eq!(f.menu.revision(), 1);
    assert_eq!(f.progress.attempt(), None);
    assert_eq!(f.progress.pending_ack(), Some(2));
    f.validate()?;
    let replay = f.intent();
    assert!(
        prepare_harvest(
            &mut f.progress,
            &mut f.actors,
            &mut f.editor,
            &mut f.ground,
            &mut f.menu,
            &mut f.resources,
            replay,
            POLICY
        )
        .is_err()
    );
    f.validate()?;
    Ok(())
}
#[test]
fn final_tool_use_removes_tool_once_without_refill() -> Result<(), String> {
    let mut f = Fixture::new(Some(9), 8)?;
    f.start()?;
    f.tick(2)?;
    let intent = f.intent();
    let mut policy = POLICY;
    policy.wear_cost = 3;
    let report = prepare_harvest(
        &mut f.progress,
        &mut f.actors,
        &mut f.editor,
        &mut f.ground,
        &mut f.menu,
        &mut f.resources,
        intent,
        policy,
    )
    .map_err(show)?
    .commit();
    assert_eq!(report.tool.map(|t| t.spent), Some(1));
    assert_eq!(
        f.actors.view(f.actor).map_err(show)?.inventory.slots()[0],
        None
    );
    assert_eq!(f.resources.snapshot().broken_tools, 1);
    assert_eq!(f.resources.snapshot().spent_wear, 10);
    assert_eq!(f.ground.total_count(), 1);
    f.validate()?;
    Ok(())
}
#[test]
fn hand_break_uses_slower_explicit_duration_loses_one_material_and_never_drops()
-> Result<(), String> {
    let mut f = Fixture::new(None, 0)?;
    f.start()?;
    f.tick(4)?;
    let intent = f.intent();
    let before = f.menu.clone();
    let ground = f.ground.try_snapshot().map_err(show)?;
    let report = prepare_harvest(
        &mut f.progress,
        &mut f.actors,
        &mut f.editor,
        &mut f.ground,
        &mut f.menu,
        &mut f.resources,
        intent,
        POLICY,
    )
    .map_err(show)?
    .commit();
    assert_eq!(report.drop, None);
    assert_eq!(report.tool, None);
    assert_eq!(f.menu, before);
    assert_eq!(f.ground.try_snapshot().map_err(show)?, ground);
    assert_eq!(f.resources.snapshot().destroyed_material, 1);
    assert_eq!(f.editor.revision(), 1);
    f.validate()?;
    Ok(())
}
#[test]
fn capacity_stale_and_overflow_failures_leave_all_resource_owners_unchanged() -> Result<(), String>
{
    let mut f = Fixture::new(Some(3), 0)?;
    f.start()?;
    f.tick(2)?;
    let intent = f.intent();
    let original = f.resources.snapshot();
    for bad in [
        HarvestIntent {
            menu_revision: 1,
            ..intent
        },
        HarvestIntent {
            ground_revision: 1,
            ..intent
        },
        HarvestIntent {
            resource_revision: 1,
            ..intent
        },
        intent,
    ] {
        assert!(
            prepare_harvest(
                &mut f.progress,
                &mut f.actors,
                &mut f.editor,
                &mut f.ground,
                &mut f.menu,
                &mut f.resources,
                bad,
                POLICY
            )
            .is_err()
        );
        assert_eq!(f.resources.snapshot(), original);
        assert_eq!(f.editor.revision(), 0);
        assert_eq!(f.actors.view(f.actor).map_err(show)?.revision, 0);
        assert_eq!(f.progress.last_sequence(), Some(1));
        f.validate()?;
    }
    let mut f = Fixture::new(Some(3), 8)?;
    f.start()?;
    f.tick(2)?;
    let intent = f.intent();
    let mut policy = POLICY;
    policy.pickup_delay = u64::MAX;
    assert!(
        prepare_harvest(
            &mut f.progress,
            &mut f.actors,
            &mut f.editor,
            &mut f.ground,
            &mut f.menu,
            &mut f.resources,
            intent,
            policy
        )
        .is_err()
    );
    assert_eq!(f.editor.revision(), 0);
    assert_eq!(f.menu.revision(), 0);
    f.validate()?;
    Ok(())
}

#[test]
fn tool_block_drop_delay_pickup_output_failure_and_replay_share_the_same_budget()
-> Result<(), String> {
    let mut f = Fixture::new(Some(0), 8)?;
    f.start()?;
    f.tick(2)?;
    let intent = f.intent();
    let harvested = prepare_harvest(
        &mut f.progress,
        &mut f.actors,
        &mut f.editor,
        &mut f.ground,
        &mut f.menu,
        &mut f.resources,
        intent,
        POLICY,
    )
    .map_err(show)?
    .commit()
    .drop
    .ok_or("no harvested drop")?;
    let pickup = PickupIntent {
        actor: f.actor,
        actor_revision: 1,
        menu_revision: 1,
        ground_revision: 1,
        item_id: harvested.id,
        expected_stack: harvested.stack,
    };
    let policy = PickupPolicy::new(
        ChunkPos { x: 0, z: 0 },
        0,
        8,
        1.5,
        InventoryLayout::player_custody(),
        41,
    )
    .map_err(show)?;
    assert!(
        prepare_accounted_pickup(
            &mut f.actors,
            &mut f.menu,
            &mut f.ground,
            &f.editor,
            &mut f.resources,
            pickup,
            policy,
            1
        )
        .is_err()
    );
    f.validate()?;
    f.tick(2)?;
    let before = f.ground.try_snapshot().map_err(show)?;
    let ledger = f.resources.snapshot();
    let prepared = prepare_accounted_pickup(
        &mut f.actors,
        &mut f.menu,
        &mut f.ground,
        &f.editor,
        &mut f.resources,
        pickup,
        policy,
        1,
    )
    .map_err(show)?;
    assert!(prepared.preview_ground().is_empty());
    assert_eq!(prepared.report().inventory.accepted, 1);
    drop(prepared);
    assert_eq!(f.ground.try_snapshot().map_err(show)?, before);
    assert_eq!(f.resources.snapshot(), ledger);
    assert_eq!(f.menu.revision(), 1);
    f.validate()?;
    let report = prepare_accounted_pickup(
        &mut f.actors,
        &mut f.menu,
        &mut f.ground,
        &f.editor,
        &mut f.resources,
        pickup,
        policy,
        1,
    )
    .map_err(show)?
    .commit();
    assert_eq!(report.inventory.accepted, 1);
    assert_eq!(f.ground.total_count(), 0);
    assert_eq!(f.resources.revision(), 2);
    assert_eq!(f.resources.snapshot().material_budget, 3);
    assert_eq!(f.resources.snapshot().spent_wear, 1);
    assert_eq!(
        f.actors.view(f.actor).map_err(show)?.inventory.slots()[1].map(|s| s.count()),
        Some(1)
    );
    assert_eq!(f.menu.cursor().map(|s| s.count()), Some(2));
    f.validate()?;
    assert!(
        prepare_accounted_pickup(
            &mut f.actors,
            &mut f.menu,
            &mut f.ground,
            &f.editor,
            &mut f.resources,
            pickup,
            policy,
            1
        )
        .is_err()
    );
    f.validate()?;
    Ok(())
}

#[test]
fn late_ledger_and_menu_overflow_refusals_discard_already_staged_world_tool_and_drop()
-> Result<(), String> {
    for menu_overflow in [false, true] {
        let mut f = Fixture::new(Some(3), 8)?;
        if menu_overflow {
            // Explicit test initialization, not a running-session repair/refill.
            f.menu = InventorySession::at_revision(u64::MAX);
            f.resources = MiningResources::fresh(
                f.resources.snapshot().profile,
                ResourceView {
                    editor: &f.editor,
                    inventory: f.actors.view(f.actor).map_err(show)?.inventory,
                    cursor: f.menu.cursor(),
                    ground: f.ground.items(),
                },
            )
            .map_err(show)?;
        }
        f.start()?;
        f.tick(2)?;
        let mut intent = f.intent();
        if !menu_overflow {
            intent.resource_revision = 1;
        }
        let ground = f.ground.try_snapshot().map_err(show)?;
        let ledger = f.resources.snapshot();
        let menu = f.menu.clone();
        let tool = f.actors.view(f.actor).map_err(show)?.inventory.slots()[0];
        let change = f.actors.change_revision();
        let error = prepare_harvest(
            &mut f.progress,
            &mut f.actors,
            &mut f.editor,
            &mut f.ground,
            &mut f.menu,
            &mut f.resources,
            intent,
            POLICY,
        )
        .err()
        .ok_or("late refusal expected")?;
        if menu_overflow {
            assert_eq!(
                error,
                HarvestError::Menu(
                    ironleaf_sim::inventory::InventoryTransactionError::RevisionOverflow
                )
            );
        } else {
            assert_eq!(
                error,
                HarvestError::Resource(
                    ironleaf_integration::mining_resources::MiningResourceError::StaleRevision {
                        expected: 1,
                        actual: 0
                    }
                )
            );
        }
        assert_eq!(f.editor.block(TARGET).map_err(show)?, BlockState(9));
        assert_eq!(f.editor.revision(), 0);
        assert_eq!(
            f.actors.view(f.actor).map_err(show)?.inventory.slots()[0],
            tool
        );
        assert_eq!(f.actors.view(f.actor).map_err(show)?.revision, 0);
        assert_eq!(f.actors.change_revision(), change);
        assert_eq!(f.ground.try_snapshot().map_err(show)?, ground);
        assert_eq!(f.resources.snapshot(), ledger);
        assert_eq!(f.menu, menu);
        assert_eq!(f.progress.last_sequence(), Some(1));
        assert!(f.progress.attempt().is_some());
        f.validate()?;
    }
    Ok(())
}
