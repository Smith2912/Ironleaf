//! Original explicit policy acceptance; all IDs/ticks/limits are synthetic.
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        ControlledAction, ControlledBreakability as Breakability, ControlledError,
        ControlledHeldClass as Held, ControlledMiningCell as Cell,
        ControlledMiningPolicy as Policy, ControlledMiningPolicyError as PolicyError,
        ControlledMiningRules, ControlledMiningState as State, ControlledRequest,
        ControlledSurvivalConfig as Config, ControlledSurvivalConfig, FractionalSurvival,
    },
    mining_progress::{MiningProgress, MiningTiming},
    survival_resources::{
        MaterialUnits, SurvivalResourceProfile, SurvivalResourceSnapshot, ToolBudget,
    },
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    crafting_grid::OwnedTableInputs,
    ground_items::{GroundItem, GroundItemsSnapshot},
    inventory::{
        ClickButton, Inventory, InventoryAction, InventorySession, ItemId, Stack, ToolWear,
    },
    player_motion::MotionSnapshot,
};
use ironleaf_storage::actors::{
    ActorRecord, ActorRecordError, ActorRecordLimits, StoredActor, StoredStack, StoredToolWear,
    encode_actor_record,
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

fn profile() -> Result<SurvivalResourceProfile, String> {
    SurvivalResourceProfile::new(
        items(),
        [
            BlockState(0),
            BlockState(10),
            BlockState(11),
            BlockState(12),
            BlockState(13),
            BlockState(14),
        ],
        RecipeRules::new(11, 19, 23).map_err(show)?,
        64,
    )
    .map_err(show)?
    .with_protected_solid(BlockState(99))
    .map_err(show)
}
fn cell(collectible: bool, stop: u32, full: u32, wear: u32) -> Result<Cell, String> {
    Cell::new(Breakability::Break, collectible, stop, full, wear).map_err(show)
}
fn progression_cells() -> Result<[[Cell; 4]; 5], String> {
    let base = [
        cell(true, 2, 4, 0)?,
        cell(true, 2, 4, 0)?,
        cell(true, 2, 4, 2)?,
        cell(true, 2, 4, 3)?,
    ];
    let mut cells = [base; 5];
    for row in [1, 2] {
        cells[row][2] = cell(true, 3, 5, 2)?;
    }
    Ok(cells)
}
fn selected(cells: [[Cell; 4]; 5], maximum: u32, delay: u64) -> Result<Config, String> {
    let p = profile()?;
    Config::new(p)
        .with_mining_policy(Policy::new(p, cells, maximum, delay).map_err(show)?)
        .map_err(show)
}
fn config() -> Result<Config, String> {
    selected(progression_cells()?, 100, 0)
}
fn fixture() -> Result<FractionalSurvival, String> {
    fixture_with(config()?)
}

#[derive(Debug, PartialEq)]
struct Seen {
    config: Config,
    request: ControlledRequest,
    position: BlockPos,
    actor_revision: u64,
    inventory: Inventory,
    menu: InventorySession,
    table: OwnedTableInputs,
    ground: GroundItemsSnapshot,
    resources: SurvivalResourceSnapshot,
    motion: Option<MotionSnapshot>,
    world: ChunkSnapshot,
    world_revision: u64,
    generation: Option<u64>,
    actions: u32,
}
fn seen(owner: &FractionalSurvival) -> Result<Seen, String> {
    let view = owner.borrow_controlled_snapshot().map_err(show)?;
    Ok(Seen {
        config: view.config(),
        request: owner.controlled_request().map_err(show)?,
        position: view.actor().position,
        actor_revision: view.actor().revision,
        inventory: view.actor().inventory.clone(),
        menu: view.menu().clone(),
        table: view.table().clone(),
        ground: view.ground().try_snapshot().map_err(show)?,
        resources: view.resources(),
        motion: view.motion(),
        world: view.world().capture_projection_source(4096).map_err(show)?,
        world_revision: view.world().revision(),
        generation: view.world().persisted_generation(),
        actions: owner.accepted_actions(),
    })
}

/// Synthetic already-owned boundary checkpoint; acquisition has its own test.
fn boundary(
    state: BlockState,
    held: Held,
    damage: u32,
    config: Config,
) -> Result<FractionalSurvival, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(99)));
        }
    }
    entries.push((LocalBlockPos { x: 7, y: 1, z: 8 }, state));
    entries.sort_by_key(|v| (v.0.x, v.0.y, v.0.z));
    let owner = FractionalSurvival::new_controlled(
        ChunkEditor::new(
            ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(0),
                entries,
            },
            4096,
        )
        .map_err(show)?,
        ActorState {
            position: pos(8, 1, 8),
            inventory: Inventory::new(41, 41, 64).map_err(show)?,
        },
        context(),
        config,
    )
    .map_err(show)?;
    let mut parts = owner.into_controlled_parts().map_err(|_| "parts")?;
    let stack = match held {
        Held::Empty => None,
        Held::Material => {
            parts.resources.source.wood += 7;
            Some(Stack::new(items().stick, 7).map_err(show)?)
        }
        Held::WoodenPickaxe | Held::StonePickaxe => {
            let index = usize::from(held == Held::StonePickaxe);
            let (item, maximum, wood, stone) = if index == 0 {
                (items().wooden_pickaxe, 11, 8, 0)
            } else {
                (items().stone_pickaxe, 19, 2, 3)
            };
            parts.resources.source.wood += wood;
            parts.resources.source.stone += stone;
            parts.resources.tools[index] = ToolBudget {
                issued: 1,
                broken: 0,
                issued_wear: u64::from(maximum),
                spent_wear: u64::from(damage),
            };
            Some(Stack::tool(
                item,
                ToolWear::new(damage, maximum).map_err(show)?,
            ))
        }
    };
    parts.actor.inventory.set_slot(0, stack).map_err(show)?;
    FractionalSurvival::restore_controlled(parts, context(), config).map_err(show)
}

#[test]
fn all_twenty_rows_have_independent_literal_deadlines_drops_and_wear() -> Result<(), String> {
    // Literal oracle deliberately permits bare/material stone collection and
    // refuses some recognized-tool drops. Tool possession is not suitability.
    let oracle = [
        [
            (2, 5, true, 0),
            (3, 6, false, 0),
            (4, 7, true, 2),
            (5, 8, false, 3),
        ],
        [
            (6, 9, true, 0),
            (7, 10, false, 0),
            (8, 11, false, 2),
            (9, 12, true, 3),
        ],
        [
            (10, 13, false, 0),
            (11, 14, true, 0),
            (12, 15, true, 2),
            (13, 16, false, 3),
        ],
        [
            (14, 17, true, 0),
            (15, 18, false, 0),
            (16, 19, false, 2),
            (17, 20, true, 3),
        ],
        [
            (18, 21, false, 0),
            (19, 22, true, 0),
            (20, 23, true, 2),
            (21, 24, false, 3),
        ],
    ];
    let mut cells = progression_cells()?;
    for row in 0..5 {
        for class in 0..4 {
            let (stop, full, drop, wear) = oracle[row][class];
            cells[row][class] = cell(drop, stop, full, wear)?;
        }
    }
    let cfg = selected(cells, 100, 3)?;
    for (row, state) in [10, 11, 12, 13, 14].into_iter().enumerate() {
        for (class, held) in [
            Held::Empty,
            Held::Material,
            Held::WoodenPickaxe,
            Held::StonePickaxe,
        ]
        .into_iter()
        .enumerate()
        {
            let (stop, full, drop, wear) = oracle[row][class];
            let mut owner = boundary(BlockState(state), held, 0, cfg)?;
            let before = seen(&owner)?;
            let mut progress = owner.controlled_mining_progress().map_err(show)?;
            owner
                .prepare_controlled_start(&mut progress, 1, pos(7, 1, 8))
                .map_err(show)?
                .commit()
                .map_err(show)?;
            let attempt = progress.attempt().ok_or("attempt")?;
            assert_eq!(
                (
                    attempt.started_at(),
                    attempt.ready_at(),
                    attempt.completion_at()
                ),
                (0, u64::from(stop), Some(u64::from(full)))
            );
            ticks(&mut owner, u64::from(stop - 1))?;
            let early = seen(&owner)?;
            assert!(
                owner
                    .prepare_controlled_harvest(&mut progress, early.request, Some(2), pos(7, 1, 8))
                    .is_err()
            );
            assert_eq!(seen(&owner)?, early);
            assert_eq!(progress.attempt(), Some(attempt));
            ticks(&mut owner, 1)?;
            let request = owner.controlled_request().map_err(show)?;
            owner
                .prepare_controlled_harvest(&mut progress, request, Some(2), pos(7, 1, 8))
                .map_err(show)?
                .commit();
            assert_eq!(
                owner.editor().block(pos(7, 1, 8)).map_err(show)?,
                BlockState(0)
            );
            assert_eq!(
                owner.editor().block(pos(7, 0, 8)).map_err(show)?,
                BlockState(99)
            );
            let after = seen(&owner)?;
            assert_eq!(after.ground.entries.len(), usize::from(drop));
            assert_eq!(after.ground.next_id, if drop { 2 } else { 1 });
            if drop {
                let entry = after.ground.entries[0];
                let output = [
                    items().log,
                    items().cobblestone,
                    items().cobblestone,
                    items().planks,
                    items().table,
                ][row];
                assert_eq!(
                    (entry.stack.item(), entry.stack.count(), entry.available_at),
                    (output, 1, u64::from(stop) + 3)
                );
                assert_eq!(after.resources.destroyed, MaterialUnits::default());
            } else {
                assert_eq!(
                    after.resources.destroyed,
                    [
                        MaterialUnits { wood: 8, stone: 0 },
                        MaterialUnits { wood: 0, stone: 1 },
                        MaterialUnits { wood: 0, stone: 1 },
                        MaterialUnits { wood: 2, stone: 0 },
                        MaterialUnits { wood: 8, stone: 0 }
                    ][row]
                );
            }
            if class >= 2 {
                assert_eq!(
                    after.inventory.slots()[0]
                        .and_then(Stack::wear)
                        .map(|w| w.damage()),
                    Some(wear)
                );
                assert_eq!(after.resources.tools[class - 2].spent_wear, u64::from(wear));
                assert_eq!(
                    after.resources.tools[3 - class],
                    before.resources.tools[3 - class]
                );
            } else {
                assert_eq!(after.inventory, before.inventory);
                assert_eq!(after.resources.tools, before.resources.tools);
            }
            assert!(
                owner
                    .prepare_controlled_harvest(&mut progress, after.request, Some(2), pos(7, 1, 8))
                    .is_err()
            );
            assert_eq!(seen(&owner)?, after);
        }
    }
    Ok(())
}

#[test]
fn refused_rows_and_invalid_policy_inputs_never_create_a_partial_policy() -> Result<(), String> {
    assert_eq!(
        Cell::new(Breakability::Break, true, 0, 1, 0),
        Err(PolicyError::Timing)
    );
    assert_eq!(
        Cell::new(Breakability::Break, true, 3, 2, 0),
        Err(PolicyError::Timing)
    );
    assert_eq!(
        Cell::new(Breakability::Refuse, true, 1, 1, 0),
        Err(PolicyError::RefusedEffect)
    );
    assert_eq!(
        Cell::new(Breakability::Refuse, false, 1, 1, 1),
        Err(PolicyError::RefusedEffect)
    );
    let base = progression_cells()?;
    assert_eq!(Policy::new(profile()?, base, 0, 0), Err(PolicyError::Limit));
    assert_eq!(Policy::new(profile()?, base, 4, 0), Err(PolicyError::Limit));
    for (class, cost, error) in [
        (0, 1, PolicyError::NonToolWear),
        (1, 1, PolicyError::NonToolWear),
        (2, 12, PolicyError::ToolWear),
        (3, 20, PolicyError::ToolWear),
    ] {
        let mut cells = base;
        cells[0][class] = cell(true, 2, 4, cost)?;
        assert_eq!(Policy::new(profile()?, cells, 100, 0), Err(error));
    }
    for class in 0..4 {
        let mut cells = base;
        cells[1][class] = Cell::new(Breakability::Refuse, false, 2, 4, 0).map_err(show)?;
        let cfg = selected(cells, 100, 0)?;
        let mut owner = boundary(
            BlockState(11),
            [
                Held::Empty,
                Held::Material,
                Held::WoodenPickaxe,
                Held::StonePickaxe,
            ][class],
            0,
            cfg,
        )?;
        let before = seen(&owner)?;
        let mut progress = owner.controlled_mining_progress().map_err(show)?;
        assert!(
            owner
                .prepare_controlled_start(&mut progress, 1, pos(7, 1, 8))
                .is_err()
        );
        assert_eq!(seen(&owner)?, before);
        assert!(progress.attempt().is_none());
        assert_eq!(progress.last_sequence(), None);
        assert!(
            owner
                .prepare_controlled_start(&mut progress, 1, pos(7, 0, 8))
                .is_err()
        );
        assert!(
            owner
                .prepare_controlled_start(&mut progress, 1, pos(6, 1, 8))
                .is_err()
        );
        assert_eq!(seen(&owner)?, before);
        act(&mut owner, ControlledAction::Close)?;
    }
    let mut changed = items();
    changed.stick = ItemId(900);
    let other = SurvivalResourceProfile::new(changed, profile()?.states(), profile()?.rules(), 64)
        .map_err(show)?
        .with_protected_solid(BlockState(99))
        .map_err(show)?;
    assert!(matches!(
        Config::new(other).with_mining_policy(Policy::new(profile()?, base, 100, 0).map_err(show)?),
        Err(ControlledError::MiningPolicy(PolicyError::Profile))
    ));
    Ok(())
}

#[test]
fn complete_config_equality_and_shared_getter_include_every_valid_cell_field_and_mode()
-> Result<(), String> {
    let blank = cell(false, 2, 4, 0)?;
    let cells = [[blank; 4]; 5];
    let cfg = selected(cells, 100, 0)?;
    let owner = fixture_with(cfg)?;
    let original = seen(&owner)?;
    let mut variants = Vec::new();
    for row in 0..5 {
        for held in 0..4 {
            for field in 0..5 {
                if field == 4 && held < 2 {
                    continue;
                }
                let mut altered = cells;
                altered[row][held] = match field {
                    0 => Cell::new(Breakability::Refuse, false, 2, 4, 0).map_err(show)?,
                    1 => cell(true, 2, 4, 0)?,
                    2 => cell(false, 3, 4, 0)?,
                    3 => cell(false, 2, 5, 0)?,
                    _ => cell(false, 2, 4, 1)?,
                };
                variants.push(selected(altered, 100, 0)?);
            }
        }
    }
    variants.push(selected(cells, 101, 0)?);
    variants.push(selected(cells, 100, 1)?);
    variants.push(Config::new(profile()?));
    let grouped = Config::new(profile()?).with_mining(ControlledMiningRules {
        log: MiningTiming::new(2, 2)
            .map_err(show)?
            .with_delayed_completion(4, 4)
            .map_err(show)?,
        wooden_stone: MiningTiming::new(2, 2)
            .map_err(show)?
            .with_delayed_completion(4, 4)
            .map_err(show)?,
        stone_stone: MiningTiming::new(2, 2)
            .map_err(show)?
            .with_delayed_completion(4, 4)
            .map_err(show)?,
        pickup_delay: 0,
    });
    variants.push(grouped);
    let mut changed = items();
    changed.stick = ItemId(900);
    let other = SurvivalResourceProfile::new(changed, profile()?.states(), profile()?.rules(), 64)
        .map_err(show)?
        .with_protected_solid(BlockState(99))
        .map_err(show)?;
    variants.push(
        Config::new(other)
            .with_mining_policy(Policy::new(other, cells, 100, 0).map_err(show)?)
            .map_err(show)?,
    );
    assert_eq!(variants.len(), 95); // 90 valid cell variations + five policy/mode/profile variations.
    for variant in variants {
        assert_ne!(variant, cfg);
        let actual = fixture_with(variant)?;
        assert_eq!(
            actual.borrow_controlled_snapshot().map_err(show)?.config(),
            variant
        );
        assert_ne!(
            actual.borrow_controlled_snapshot().map_err(show)?.config(),
            owner.borrow_controlled_snapshot().map_err(show)?.config()
        );
        assert_eq!(seen(&owner)?, original);
    }
    let policy = Policy::new(profile()?, cells, 100, 0).map_err(show)?;
    assert_eq!(grouped.with_mining_policy(policy).map_err(show)?, cfg);
    let old_rules = ControlledMiningRules {
        log: MiningTiming::new(2, 2)
            .map_err(show)?
            .with_delayed_completion(4, 4)
            .map_err(show)?,
        wooden_stone: MiningTiming::new(2, 2)
            .map_err(show)?
            .with_delayed_completion(4, 4)
            .map_err(show)?,
        stone_stone: MiningTiming::new(2, 2)
            .map_err(show)?
            .with_delayed_completion(4, 4)
            .map_err(show)?,
        pickup_delay: 0,
    };
    assert_eq!(cfg.with_mining(old_rules), grouped);
    assert_eq!(policy.cell(State::Table, Held::Material), blank);
    assert_eq!(
        (
            policy.maximum_ticks(),
            policy.pickup_delay(),
            policy.profile()
        ),
        (100, 0, profile()?)
    );
    Ok(())
}

#[test]
fn per_type_wear_charges_actual_remaining_once_and_never_offsets_other_tool() -> Result<(), String>
{
    for (held, damage, cost, after_damage, spent, broke) in [
        (Held::WoodenPickaxe, 7, 3, Some(10), 3, false),
        (Held::WoodenPickaxe, 8, 3, None, 3, true),
        (Held::WoodenPickaxe, 10, 3, None, 1, true),
        (Held::WoodenPickaxe, 7, 0, Some(7), 0, false),
        (Held::StonePickaxe, 14, 5, None, 5, true),
        (Held::StonePickaxe, 17, 5, None, 2, true),
        (Held::StonePickaxe, 4, 3, Some(7), 3, false),
    ] {
        let index = usize::from(held == Held::StonePickaxe);
        let mut cells = progression_cells()?;
        cells[1][index + 2] = cell(true, 3, 5, cost)?;
        let cfg = selected(cells, 100, 0)?;
        let owner = boundary(BlockState(11), held, damage, cfg)?;
        let mut parts = owner.into_controlled_parts().map_err(|_| "parts")?;
        let (other_item, other_max, other_damage, wood, stone) = if index == 0 {
            (items().stone_pickaxe, 19, 4, 2, 3)
        } else {
            (items().wooden_pickaxe, 11, 6, 8, 0)
        };
        parts
            .actor
            .inventory
            .set_slot(
                1,
                Some(Stack::tool(
                    other_item,
                    ToolWear::new(other_damage, other_max).map_err(show)?,
                )),
            )
            .map_err(show)?;
        parts.resources.source.wood += wood;
        parts.resources.source.stone += stone;
        parts.resources.tools[1 - index] = ToolBudget {
            issued: 1,
            broken: 0,
            issued_wear: u64::from(other_max),
            spent_wear: u64::from(other_damage),
        };
        let mut owner =
            FractionalSurvival::restore_controlled(parts, context(), cfg).map_err(show)?;
        let before = seen(&owner)?;
        {
            let view = owner.borrow_controlled_snapshot().map_err(show)?;
            let mut offset = view.resources();
            offset.tools[0].spent_wear += 1;
            offset.tools[1].spent_wear -= 1;
            assert_eq!(
                offset.tools[0].spent_wear + offset.tools[1].spent_wear,
                before.resources.tools[0].spent_wear + before.resources.tools[1].spent_wear
            );
            assert!(
                ironleaf_integration::survival_resources::SurvivalResources::restore(
                    offset,
                    ironleaf_integration::survival_resources::SurvivalResourceView {
                        editor: view.world(),
                        inventory: view.actor().inventory,
                        cursor: view.menu().cursor(),
                        table: view.table(),
                        ground: view.ground().items(),
                    },
                )
                .is_err()
            );
        }
        assert_eq!(seen(&owner)?, before);
        let mut progress = owner.controlled_mining_progress().map_err(show)?;
        owner
            .prepare_controlled_start(&mut progress, 1, pos(7, 1, 8))
            .map_err(show)?
            .commit()
            .map_err(show)?;
        ticks(&mut owner, 3)?;
        owner
            .prepare_controlled_harvest(
                &mut progress,
                owner.controlled_request().map_err(show)?,
                Some(2),
                pos(7, 1, 8),
            )
            .map_err(show)?
            .commit();
        let after = seen(&owner)?;
        assert_eq!(
            after.inventory.slots()[0]
                .and_then(Stack::wear)
                .map(|w| w.damage()),
            after_damage
        );
        assert_eq!(after.inventory.slots()[1], before.inventory.slots()[1]);
        assert_eq!(
            after.resources.tools[index].spent_wear,
            u64::from(damage + spent)
        );
        assert_eq!(after.resources.tools[index].broken, u64::from(broke));
        assert_eq!(after.resources.tools[index].issued, 1);
        assert_eq!(
            after.resources.tools[index].issued_wear,
            if index == 0 { 11 } else { 19 }
        );
        assert_eq!(
            after.resources.tools[1 - index],
            before.resources.tools[1 - index]
        );
        assert_eq!(
            after.resources.destroyed,
            if broke {
                if index == 0 {
                    MaterialUnits { wood: 8, stone: 0 }
                } else {
                    MaterialUnits { wood: 2, stone: 3 }
                }
            } else {
                MaterialUnits::default()
            }
        );
        assert_eq!(after.ground.entries[0].stack.item(), items().cobblestone);
        assert_eq!(after.ground.entries[0].stack.count(), 1);
        assert!(
            owner
                .prepare_controlled_harvest(&mut progress, after.request, Some(2), pos(7, 1, 8))
                .is_err()
        );
        assert_eq!(seen(&owner)?, after);
    }
    Ok(())
}

#[test]
fn pending_finish_keeps_full_deadline_cancellation_replay_and_stale_custody_refuse()
-> Result<(), String> {
    let cfg = config()?;
    let mut owner = boundary(BlockState(11), Held::WoodenPickaxe, 0, cfg)?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    owner
        .prepare_controlled_start(&mut progress, 1, pos(7, 1, 8))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let attempt = progress.attempt().ok_or("attempt")?;
    assert_eq!((attempt.ready_at(), attempt.completion_at()), (3, Some(5)));
    owner
        .prepare_controlled_pending_finish(&mut progress, 2, pos(7, 1, 8))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    ticks(&mut owner, 4)?;
    let before = seen(&owner)?;
    let pending = progress.pending_finish();
    assert!(
        owner
            .prepare_controlled_harvest(&mut progress, before.request, None, pos(7, 1, 8))
            .is_err()
    );
    assert_eq!(seen(&owner)?, before);
    assert_eq!(progress.pending_finish(), pending);
    assert_eq!(progress.attempt(), Some(attempt));
    ticks(&mut owner, 1)?;
    owner
        .prepare_controlled_harvest(
            &mut progress,
            owner.controlled_request().map_err(show)?,
            None,
            pos(7, 1, 8),
        )
        .map_err(show)?
        .commit();
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0]
            .and_then(Stack::wear)
            .map(|w| w.damage()),
        Some(2)
    );
    let after = seen(&owner)?;
    assert!(
        owner
            .prepare_controlled_harvest(&mut progress, after.request, None, pos(7, 1, 8))
            .is_err()
    );
    assert_eq!(seen(&owner)?, after);
    // Separate real owner for cancellation, replay, selection and held custody.
    let mut owner = fixture()?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    owner
        .prepare_controlled_start(&mut progress, 1, LOGS[0])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    owner
        .prepare_controlled_cancel(&mut progress, 2, LOGS[0])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let before = seen(&owner)?;
    assert!(
        owner
            .prepare_controlled_harvest(&mut progress, before.request, Some(3), LOGS[0])
            .is_err()
    );
    assert_eq!(seen(&owner)?, before);
    assert!(
        owner
            .prepare_controlled_start(&mut progress, 1, LOGS[0])
            .is_err()
    );
    owner
        .prepare_controlled_start(&mut progress, 3, LOGS[0])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    progress.select_slot(1).map_err(show)?;
    ticks(&mut owner, 2)?;
    let before = seen(&owner)?;
    assert!(
        owner
            .prepare_controlled_harvest(&mut progress, before.request, Some(4), LOGS[0])
            .is_err()
    );
    assert_eq!(seen(&owner)?, before);
    let mut sequence = 4;
    harvest(&mut owner, &mut progress, &mut sequence, LOGS[0], 2)?;
    progress.select_slot(0).map_err(show)?;
    owner
        .prepare_controlled_start(&mut progress, 7, LOGS[1])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let old = owner.controlled_request().map_err(show)?;
    click(&mut owner, 0, ClickButton::Left)?;
    ticks(&mut owner, 2)?;
    let before = seen(&owner)?;
    assert!(
        owner
            .prepare_controlled_harvest(&mut progress, old, Some(8), LOGS[1])
            .is_err()
    );
    assert!(
        owner
            .prepare_controlled_harvest(&mut progress, before.request, Some(8), LOGS[1])
            .is_err()
    );
    assert_eq!(seen(&owner)?, before);
    Ok(())
}

#[test]
fn full_ground_and_real_encoded_output_refusal_keep_proof_and_tool_then_retry() -> Result<(), String>
{
    let cfg = config()?;
    let owner = boundary(BlockState(11), Held::WoodenPickaxe, 10, cfg)?;
    let mut parts = owner.into_controlled_parts().map_err(|_| "parts")?;
    for id in 1..=256 {
        parts.ground.entries.push(GroundItem {
            id,
            position: pos(7, 1, 8),
            stack: Stack::new(items().stick, 1).map_err(show)?,
            available_at: 0,
        });
    }
    parts.ground.next_id = 257;
    parts.resources.source.wood += 256;
    let mut owner = FractionalSurvival::restore_controlled(parts, context(), cfg).map_err(show)?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    owner
        .prepare_controlled_start(&mut progress, 1, pos(7, 1, 8))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    ticks(&mut owner, 3)?;
    let before = seen(&owner)?;
    let attempt = progress.attempt();
    let history = (
        progress.pending_finish(),
        progress.last_sequence(),
        progress.pending_ack(),
    );
    assert!(
        owner
            .prepare_controlled_harvest(&mut progress, before.request, Some(2), pos(7, 1, 8))
            .is_err()
    );
    assert_eq!(seen(&owner)?, before);
    assert_eq!(progress.attempt(), attempt);
    assert_eq!(
        (
            progress.pending_finish(),
            progress.last_sequence(),
            progress.pending_ack()
        ),
        history
    );
    owner
        .prepare_controlled_pickup(&mut progress, before.request, 1)
        .map_err(show)?
        .commit();
    let before = seen(&owner)?;
    let attempt = progress.attempt();
    let history = (
        progress.pending_finish(),
        progress.last_sequence(),
        progress.pending_ack(),
    );
    {
        let prepared = owner
            .prepare_controlled_harvest(&mut progress, before.request, Some(2), pos(7, 1, 8))
            .map_err(show)?;
        assert_eq!(prepared.inventory().slots()[0], None);
        assert_eq!(prepared.resource_snapshot().tools[0].spent_wear, 11);
        let record = ActorRecord {
            entries: vec![StoredActor {
                slot: 0,
                revision: 0,
                position: before.position,
                maximum_stack_count: 64,
                inventory: prepared
                    .inventory()
                    .slots()
                    .iter()
                    .map(|value| {
                        value.map(|s| StoredStack {
                            item: s.item().0,
                            count: s.count(),
                            wear: s.wear().map(|w| StoredToolWear {
                                damage: w.damage(),
                                maximum: w.maximum(),
                            }),
                        })
                    })
                    .collect(),
            }],
        };
        let limits = ActorRecordLimits {
            maximum_bytes: 0,
            maximum_actors: 1,
            maximum_slots_per_actor: 41,
            maximum_total_slots: 41,
        };
        // Real existing actor-output codec quota failure, not a native packet or disk receipt.
        assert!(matches!(
            encode_actor_record(&record, limits),
            Err(ActorRecordError::ByteLimit)
        ));
        drop(prepared);
    }
    assert_eq!(seen(&owner)?, before);
    assert_eq!(progress.attempt(), attempt);
    assert_eq!(
        (
            progress.pending_finish(),
            progress.last_sequence(),
            progress.pending_ack()
        ),
        history
    );
    owner
        .prepare_controlled_harvest(&mut progress, before.request, Some(2), pos(7, 1, 8))
        .map_err(show)?
        .commit();
    assert_eq!(owner.actor().map_err(show)?.inventory.slots()[0], None);
    assert_eq!(
        owner.controlled_resources().map_err(show)?.tools[0],
        ToolBudget {
            issued: 1,
            broken: 1,
            issued_wear: 11,
            spent_wear: 11
        }
    );
    assert_eq!(
        owner
            .controlled_ground()
            .map_err(show)?
            .last()
            .ok_or("drop")?
            .id,
        257
    );
    assert_eq!(owner.controlled_ground().map_err(show)?.len(), 256);
    Ok(())
}

#[test]
fn checked_clock_spawn_and_per_type_overflow_refuse_without_changing_source() -> Result<(), String>
{
    let cfg = config()?;
    let mut parts = boundary(BlockState(11), Held::WoodenPickaxe, 0, cfg)?
        .into_controlled_parts()
        .map_err(|_| "parts")?;
    parts.ground.tick = u64::MAX;
    let mut owner = FractionalSurvival::restore_controlled(parts, context(), cfg).map_err(show)?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    let before = seen(&owner)?;
    let start = owner
        .prepare_controlled_start(&mut progress, 1, pos(7, 1, 8))
        .map_err(show)?;
    assert!(matches!(
        start.outcome(),
        Err(ironleaf_integration::mining_progress::MiningRefusal::ClockOverflow)
    ));
    drop(start);
    assert_eq!(seen(&owner)?, before);
    act(&mut owner, ControlledAction::Close)?;
    let cfg = selected(progression_cells()?, 100, u64::MAX)?;
    let mut owner = boundary(BlockState(11), Held::WoodenPickaxe, 0, cfg)?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    owner
        .prepare_controlled_start(&mut progress, 1, pos(7, 1, 8))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    ticks(&mut owner, 3)?;
    let before = seen(&owner)?;
    let attempt = progress.attempt();
    assert!(
        owner
            .prepare_controlled_harvest(&mut progress, before.request, Some(2), pos(7, 1, 8))
            .is_err()
    );
    assert_eq!(seen(&owner)?, before);
    assert_eq!(progress.attempt(), attempt);
    let view = owner.borrow_controlled_snapshot().map_err(show)?;
    let mut invalid = view.resources();
    invalid.tools[0] = ToolBudget {
        issued: u64::MAX,
        broken: u64::MAX - 1,
        issued_wear: u64::MAX,
        spent_wear: u64::MAX - 11,
    };
    let source = || ironleaf_integration::survival_resources::SurvivalResourceView {
        editor: view.world(),
        inventory: view.actor().inventory,
        cursor: view.menu().cursor(),
        table: view.table(),
        ground: view.ground().items(),
    };
    assert!(
        ironleaf_integration::survival_resources::SurvivalResources::restore(invalid, source())
            .is_err()
    );
    let mut offset = view.resources();
    offset.tools[0].spent_wear = 1;
    offset.tools[1].spent_wear = 0;
    assert!(
        ironleaf_integration::survival_resources::SurvivalResources::restore(offset, source())
            .is_err()
    );
    drop(view);
    assert_eq!(seen(&owner)?, before);
    Ok(())
}

#[test]
fn another_real_harvest_invalidates_stale_world_proof_without_corrupting_next_action()
-> Result<(), String> {
    let mut owner = fixture()?;
    let mut first = owner.controlled_mining_progress().map_err(show)?;
    let mut second = owner.controlled_mining_progress().map_err(show)?;
    owner
        .prepare_controlled_start(&mut first, 1, LOGS[0])
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let mut sequence = 0;
    harvest(&mut owner, &mut second, &mut sequence, LOGS[1], 2)?;
    let before = seen(&owner)?;
    assert!(
        owner
            .prepare_controlled_harvest(&mut first, before.request, Some(2), LOGS[0])
            .is_err()
    );
    assert_eq!(seen(&owner)?, before);
    let mut sequence = 2;
    harvest(&mut owner, &mut first, &mut sequence, LOGS[0], 2)?;
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(2)
    );
    Ok(())
}

#[test]
fn empty_inventory_actual_two_tool_progression_build_and_reopen_use_explicit_policy()
-> Result<(), String> {
    let cfg = config()?;
    let mut owner = fixture()?;
    assert!(
        owner
            .actor()
            .map_err(show)?
            .inventory
            .slots()
            .iter()
            .all(Option::is_none)
    );
    assert_eq!(
        owner.controlled_resources().map_err(show)?.source,
        MaterialUnits { wood: 24, stone: 4 }
    );
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    let mut sequence = 0;
    table_sticks_and_wood_pick(&mut owner, &mut progress, &mut sequence)?;
    for target in STONE {
        harvest(&mut owner, &mut progress, &mut sequence, target, 3)?;
    }
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[1]
            .and_then(Stack::wear)
            .map(|w| w.damage()),
        Some(8)
    );
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[3].map(Stack::count),
        Some(4)
    );
    act(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(&mut owner, 3, ClickButton::Left)?;
    for slot in [41, 42, 43] {
        click(&mut owner, slot, ClickButton::Right)?;
    }
    click(&mut owner, 3, ClickButton::Left)?;
    click(&mut owner, 2, ClickButton::Left)?;
    for slot in [45, 48] {
        click(&mut owner, slot, ClickButton::Right)?;
    }
    act(&mut owner, ControlledAction::TakeRecipe)?;
    click(&mut owner, 4, ClickButton::Left)?;
    act(&mut owner, ControlledAction::Close)?;
    progress.select_slot(3).map_err(show)?;
    sequence += 1;
    owner
        .prepare_controlled_placement(
            &mut progress,
            owner.controlled_request().map_err(show)?,
            sequence,
            pos(8, 0, 7),
            1,
            false,
        )
        .map_err(show)?
        .commit();
    assert_eq!(
        owner.editor().block(pos(8, 0, 7)).map_err(show)?,
        BlockState(99)
    );
    assert_eq!(
        owner.editor().block(pos(8, 1, 7)).map_err(show)?,
        BlockState(12)
    );
    progress.select_slot(4).map_err(show)?;
    harvest(&mut owner, &mut progress, &mut sequence, pos(8, 1, 7), 2)?;
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[2].map(Stack::item),
        Some(items().cobblestone)
    );
    progress.select_slot(2).map_err(show)?;
    sequence += 1;
    owner
        .prepare_controlled_placement(
            &mut progress,
            owner.controlled_request().map_err(show)?,
            sequence,
            pos(8, 0, 7),
            1,
            false,
        )
        .map_err(show)?
        .commit();
    let before = seen(&owner)?;
    assert_eq!(before.inventory.slots()[0].map(Stack::count), Some(3));
    assert_eq!(
        before.inventory.slots()[1]
            .and_then(Stack::wear)
            .map(|w| w.damage()),
        Some(8)
    );
    assert_eq!(
        before.inventory.slots()[4]
            .and_then(Stack::wear)
            .map(|w| w.damage()),
        Some(3)
    );
    assert_eq!(
        before.resources.tools[0],
        ToolBudget {
            issued: 1,
            broken: 0,
            issued_wear: 11,
            spent_wear: 8
        }
    );
    assert_eq!(
        before.resources.tools[1],
        ToolBudget {
            issued: 1,
            broken: 0,
            issued_wear: 19,
            spent_wear: 3
        }
    );
    assert_eq!((before.ground.tick, before.ground.next_id), (20, 9));
    assert!(before.ground.entries.is_empty());
    // Neither an active pre-reconnect mining proof nor its request is custody.
    progress.select_slot(4).map_err(show)?;
    sequence += 1;
    owner
        .prepare_controlled_start(&mut progress, sequence, pos(8, 1, 7))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let parts = owner
        .into_controlled_parts()
        .map_err(|_| "complete parts")?;
    let mut owner = FractionalSurvival::restore_controlled(parts, context(), cfg).map_err(show)?;
    let after = seen(&owner)?;
    assert_eq!(after.config, cfg);
    assert_eq!(after.inventory, before.inventory);
    assert_eq!(after.resources, before.resources);
    assert_eq!(after.ground, before.ground);
    assert_eq!(after.table, before.table);
    assert_eq!(after.world, before.world);
    assert_eq!(after.motion, before.motion);
    assert_ne!(after.request, before.request);
    assert!(
        owner
            .prepare_controlled_inventory(before.request, ControlledAction::TakeRecipe)
            .is_err()
    );
    ticks(&mut owner, 2)?;
    let before = seen(&owner)?;
    assert!(
        owner
            .prepare_controlled_harvest(
                &mut progress,
                before.request,
                Some(sequence + 1),
                pos(8, 1, 7)
            )
            .is_err()
    );
    assert_eq!(seen(&owner)?, before);
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    progress.select_slot(4).map_err(show)?;
    let mut sequence = 0;
    harvest(&mut owner, &mut progress, &mut sequence, pos(8, 1, 7), 2)?;
    assert_eq!(
        owner.controlled_resources().map_err(show)?.tools[1].spent_wear,
        6
    );
    assert_eq!(
        owner.controlled_resources().map_err(show)?.tools[0].spent_wear,
        8
    );
    Ok(())
}
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn pos(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos { x, y, z }
}
fn items() -> SurvivalItems {
    SurvivalItems {
        log: ItemId(101),
        planks: ItemId(102),
        stick: ItemId(103),
        table: ItemId(104),
        cobblestone: ItemId(105),
        wooden_pickaxe: ItemId(106),
        stone_pickaxe: ItemId(107),
    }
}
fn context() -> FlatContext {
    FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: 0,
        maximum_y: 15,
    }
}
const LOGS: [BlockPos; 3] = [
    BlockPos { x: 7, y: 1, z: 8 },
    BlockPos { x: 8, y: 1, z: 7 },
    BlockPos { x: 9, y: 1, z: 8 },
];
const STONE: [BlockPos; 4] = [
    BlockPos { x: 7, y: 1, z: 7 },
    BlockPos { x: 9, y: 1, z: 7 },
    BlockPos { x: 7, y: 1, z: 9 },
    BlockPos { x: 9, y: 1, z: 9 },
];
fn fixture_with(config: ControlledSurvivalConfig) -> Result<FractionalSurvival, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(99)));
        }
    }
    for (positions, state) in [(&LOGS[..], BlockState(10)), (&STONE[..], BlockState(11))] {
        for p in positions {
            entries.push((
                LocalBlockPos {
                    x: p.x as u8,
                    y: p.y,
                    z: p.z as u8,
                },
                state,
            ));
        }
    }
    entries.sort_by_key(|v| (v.0.x, v.0.y, v.0.z));
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(0),
            entries,
        },
        4096,
    )
    .map_err(show)?;
    FractionalSurvival::new_controlled(
        editor,
        ActorState {
            position: pos(8, 1, 8),
            inventory: Inventory::new(41, 41, 64).map_err(show)?,
        },
        context(),
        config,
    )
    .map_err(show)
}
fn act(owner: &mut FractionalSurvival, action: ControlledAction) -> Result<(), String> {
    owner
        .prepare_controlled_inventory(owner.controlled_request().map_err(show)?, action)
        .map_err(show)?
        .commit();
    Ok(())
}
fn click(owner: &mut FractionalSurvival, slot: usize, button: ClickButton) -> Result<(), String> {
    act(
        owner,
        ControlledAction::Inventory(InventoryAction::Click { slot, button }),
    )
}
fn ticks(owner: &mut FractionalSurvival, count: u64) -> Result<(), String> {
    for _ in 0..count {
        // Derive current trusted logical clock from complete typed custody only
        // in the test helper through the public tick getter.
        let next = owner.controlled_tick().map_err(show)? + 1;
        owner.prepare_controlled_tick(next).map_err(show)?.commit();
    }
    Ok(())
}
fn harvest(
    owner: &mut FractionalSurvival,
    progress: &mut MiningProgress,
    sequence: &mut i32,
    target: BlockPos,
    duration: u64,
) -> Result<(), String> {
    *sequence += 1;
    owner
        .prepare_controlled_start(progress, *sequence, target)
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let request = owner.controlled_request().map_err(show)?;
    assert!(
        owner
            .prepare_controlled_harvest(progress, request, Some(*sequence + 1), target)
            .is_err()
    );
    ticks(owner, duration)?;
    *sequence += 1;
    owner
        .prepare_controlled_harvest(progress, request, Some(*sequence), target)
        .map_err(show)?
        .commit();
    let id = owner
        .controlled_ground()
        .map_err(show)?
        .last()
        .ok_or("missing drop")?
        .id;
    owner
        .prepare_controlled_pickup(progress, owner.controlled_request().map_err(show)?, id)
        .map_err(show)?
        .commit();
    Ok(())
}
fn gather_and_planks(
    owner: &mut FractionalSurvival,
    progress: &mut MiningProgress,
    sequence: &mut i32,
) -> Result<(), String> {
    for target in LOGS {
        harvest(owner, progress, sequence, target, 2)?;
    }
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(3)
    );
    click(owner, 0, ClickButton::Left)?;
    click(owner, 36, ClickButton::Left)?;
    for _ in 0..3 {
        act(owner, ControlledAction::TakeRecipe)?;
    }
    click(owner, 0, ClickButton::Left)?;
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(12)
    );
    Ok(())
}
fn table_sticks_and_wood_pick(
    owner: &mut FractionalSurvival,
    progress: &mut MiningProgress,
    sequence: &mut i32,
) -> Result<(), String> {
    gather_and_planks(owner, progress, sequence)?;
    click(owner, 0, ClickButton::Left)?;
    for slot in 36..40 {
        click(owner, slot, ClickButton::Right)?;
    }
    click(owner, 0, ClickButton::Left)?;
    act(owner, ControlledAction::TakeRecipe)?;
    click(owner, 1, ClickButton::Left)?;
    progress.select_slot(1).map_err(show)?;
    *sequence += 1;
    owner
        .prepare_controlled_placement(
            progress,
            owner.controlled_request().map_err(show)?,
            *sequence,
            pos(8, 0, 9),
            1,
            false,
        )
        .map_err(show)?
        .commit();
    click(owner, 0, ClickButton::Left)?;
    for slot in [36, 38] {
        click(owner, slot, ClickButton::Right)?;
    }
    click(owner, 0, ClickButton::Left)?;
    act(owner, ControlledAction::TakeRecipe)?;
    click(owner, 2, ClickButton::Left)?;
    act(owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(owner, 0, ClickButton::Left)?;
    for slot in [41, 42, 43] {
        click(owner, slot, ClickButton::Right)?;
    }
    click(owner, 0, ClickButton::Left)?;
    click(owner, 2, ClickButton::Left)?;
    for slot in [45, 48] {
        click(owner, slot, ClickButton::Right)?;
    }
    click(owner, 2, ClickButton::Left)?;
    act(owner, ControlledAction::TakeRecipe)?;
    click(owner, 1, ClickButton::Left)?;
    act(owner, ControlledAction::Close)?;
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[1].map(Stack::item),
        Some(items().wooden_pickaxe)
    );
    Ok(())
}

#[test]
fn noncollectible_stone_break_exhausts_only_remaining_stone_wear_and_destroys_both_materials()
-> Result<(), String> {
    // Synthetic already-owned boundary custody; acquisition is proved above.
    let mut cells = progression_cells()?;
    cells[1][3] = cell(false, 3, 5, 5)?;
    let cfg = selected(cells, 100, 0)?;
    let owner = boundary(BlockState(11), Held::StonePickaxe, 17, cfg)?;
    let mut parts = owner.into_controlled_parts().map_err(|_| "parts")?;
    let wood = Stack::tool(items().wooden_pickaxe, ToolWear::new(6, 11).map_err(show)?);
    parts
        .actor
        .inventory
        .set_slot(1, Some(wood))
        .map_err(show)?;
    parts.resources.source.wood += 8;
    parts.resources.tools[0] = ToolBudget {
        issued: 1,
        broken: 0,
        issued_wear: 11,
        spent_wear: 6,
    };
    let mut owner = FractionalSurvival::restore_controlled(parts, context(), cfg).map_err(show)?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    owner
        .prepare_controlled_start(&mut progress, 1, pos(7, 1, 8))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    ticks(&mut owner, 3)?;
    let before = seen(&owner)?;
    assert_eq!(
        before.resources.source,
        MaterialUnits { wood: 10, stone: 4 }
    );
    assert_eq!(before.resources.destroyed, MaterialUnits::default());
    assert_eq!(
        before.resources.tools[1],
        ToolBudget {
            issued: 1,
            broken: 0,
            issued_wear: 19,
            spent_wear: 17
        }
    );
    let history = (
        progress.attempt(),
        progress.pending_finish(),
        progress.last_sequence(),
        progress.pending_ack(),
    );
    {
        let staged = owner
            .prepare_controlled_harvest(&mut progress, before.request, Some(2), pos(7, 1, 8))
            .map_err(show)?;
        assert_eq!(staged.inventory().slots()[0], None);
        assert_eq!(staged.inventory().slots()[1], Some(wood));
        assert!(staged.ground().is_empty());
        assert_eq!(
            staged.resource_snapshot().destroyed,
            MaterialUnits { wood: 2, stone: 4 }
        );
        assert_eq!(
            staged.resource_snapshot().tools[1],
            ToolBudget {
                issued: 1,
                broken: 1,
                issued_wear: 19,
                spent_wear: 19
            }
        );
        assert_eq!(
            staged.resource_snapshot().tools[0],
            before.resources.tools[0]
        );
        drop(staged);
    }
    assert_eq!(seen(&owner)?, before);
    assert_eq!(
        (
            progress.attempt(),
            progress.pending_finish(),
            progress.last_sequence(),
            progress.pending_ack()
        ),
        history
    );
    owner
        .prepare_controlled_harvest(&mut progress, before.request, Some(2), pos(7, 1, 8))
        .map_err(show)?
        .commit();
    let after = seen(&owner)?;
    assert_eq!(after.resources.source, MaterialUnits { wood: 10, stone: 4 });
    assert_eq!(
        after.resources.destroyed,
        MaterialUnits { wood: 2, stone: 4 }
    );
    assert_eq!(
        after.resources.tools[1],
        ToolBudget {
            issued: 1,
            broken: 1,
            issued_wear: 19,
            spent_wear: 19
        }
    );
    assert_eq!(
        after.resources.tools[1].spent_wear - before.resources.tools[1].spent_wear,
        2
    );
    assert_eq!(after.resources.tools[0], before.resources.tools[0]);
    assert_eq!(after.inventory.slots()[0], None);
    assert_eq!(after.inventory.slots()[1], Some(wood));
    assert_eq!(after.inventory.slots().iter().flatten().count(), 1);
    assert_eq!(after.ground, before.ground); // No entity, ID or availability was minted.
    assert!(after.ground.entries.is_empty());
    assert_eq!(after.world_revision, before.world_revision + 1);
    assert_eq!(
        owner.editor().block(pos(7, 1, 8)).map_err(show)?,
        BlockState(0)
    );
    assert_eq!(
        owner.editor().block(pos(7, 0, 8)).map_err(show)?,
        BlockState(99)
    );
    let mut remaining_world = before.world.entries.clone();
    remaining_world.retain(|(position, _)| *position != LocalBlockPos { x: 7, y: 1, z: 8 });
    assert_eq!(after.world.entries, remaining_world);
    assert_eq!(after.world.default_state, before.world.default_state);
    // Only the unchanged wooden tool's8 wood units remain physically owned.
    assert_eq!(
        MaterialUnits {
            wood: after.resources.destroyed.wood + 8,
            stone: after.resources.destroyed.stone
        },
        after.resources.source
    );
    assert!(
        owner
            .prepare_controlled_harvest(&mut progress, after.request, Some(2), pos(7, 1, 8))
            .is_err()
    );
    assert_eq!(seen(&owner)?, after);
    assert_eq!(after.resources.revision, 1);
    click(&mut owner, 1, ClickButton::Left)?;
    assert_eq!(owner.cursor(), Some(wood));
    assert!(
        owner
            .actor()
            .map_err(show)?
            .inventory
            .slots()
            .iter()
            .all(Option::is_none)
    );
    let mut conserved = after.resources;
    conserved.revision = 2;
    assert_eq!(owner.controlled_resources().map_err(show)?, conserved);
    Ok(())
}
