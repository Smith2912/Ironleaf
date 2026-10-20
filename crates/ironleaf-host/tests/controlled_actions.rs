//! Original same-owner semantic host tests. IDs/timing/wear are synthetic;
//! native menu/result UI, framed transport, authentication and disk are separate.
use ironleaf_host::{
    slice::{NetworkRefusal, SliceHost},
    survival_projection::{FiniteSurvivalBindings, SurvivalProjectionError},
};
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        ControlledAction, ControlledBreakability as Breakability, ControlledError,
        ControlledMiningCell as Cell, ControlledMiningPolicy as Policy, ControlledRequest,
        ControlledSurvivalConfig as Config, FractionalSurvival, PreparedControlledInventory,
    },
    mining_progress::MiningProgress,
    section_projection::StateMapping,
    survival_resources::{
        MaterialUnits, SurvivalResourceProfile, SurvivalResourceSnapshot, ToolBudget,
    },
};
use ironleaf_java::gameplay_inventory::{
    self, ContainerContent, InventoryCodecError, InventoryLimits, InventoryPayload,
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    crafting_grid::OwnedTableInputs,
    ground_items::GroundItemsSnapshot,
    inventory::{ClickButton, Inventory, InventoryAction, InventorySession, ItemId, Stack},
    player_motion::{MotionProfile, MotionSnapshot},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

fn motion_profile() -> Result<MotionProfile, String> {
    MotionProfile::new(0.42, 0.08, 0.98, 1.2).map_err(show)
}
fn config() -> Result<Config, String> {
    let p = SurvivalResourceProfile::new(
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
    .map_err(show)?;
    let make = |drop, stop, full, wear| {
        Cell::new(Breakability::Break, drop, stop, full, wear).map_err(show)
    };
    let base = [
        make(true, 2, 4, 0)?,
        make(true, 2, 4, 0)?,
        make(true, 2, 4, 2)?,
        make(true, 2, 4, 3)?,
    ];
    let mut cells = [base; 5];
    for row in [1, 2] {
        cells[row] = [
            make(false, 9, 12, 0)?,
            make(false, 9, 12, 0)?,
            make(true, 3, 5, 2)?,
            make(true, 2, 4, 3)?,
        ];
    }
    Config::new(p)
        .with_mining_policy(Policy::new(p, cells, 100, 3).map_err(show)?)
        .map_err(show)
}
fn fresh() -> Result<SliceHost, String> {
    let mut host = SliceHost::from_controlled_owner(fresh_owner()?).map_err(|_| "adopt")?;
    // Select the same existing physics on the fresh adopted owner, before play.
    host.enable_motion(motion_profile()?).map_err(show)?;
    assert!(
        host.actor()
            .map_err(show)?
            .inventory
            .slots()
            .iter()
            .all(Option::is_none)
    );
    Ok(host)
}
fn advance_clock(host: &mut SliceHost) -> Result<(), String> {
    let tick = host
        .borrow_controlled_snapshot()
        .map_err(show)?
        .ground()
        .tick();
    assert_eq!(host.motion_tick(), Some(tick));
    host.prepare_motion_step(
        host.actor().map_err(show)?.revision,
        host.editor().revision(),
        tick + 1,
        [0.0, 0.0],
        256,
    )
    .map_err(show)?
    .commit();
    assert_eq!(host.motion_tick(), Some(tick + 1));
    assert_eq!(
        host.borrow_controlled_snapshot()
            .map_err(show)?
            .ground()
            .tick(),
        tick + 1
    );
    Ok(())
}
fn ticks(host: &mut SliceHost, count: u64) -> Result<(), String> {
    for _ in 0..count {
        advance_clock(host)?;
    }
    Ok(())
}
fn bindings() -> Result<FiniteSurvivalBindings, String> {
    let maps = core::array::from_fn::<_, 7, _>(|i| StateMapping {
        state: BlockState([0, 10, 11, 12, 13, 14, 99][i]),
        external_id: [0, 701, 702, 703, 704, 705, 706][i],
    });
    FiniteSurvivalBindings::new(
        config()?.profile(),
        [501, 502, 503, 504, 505, 506, 507],
        &maps,
    )
    .map_err(show)
}
fn encoded(
    prepared: &PreparedControlledInventory<'_>,
    maximum: usize,
) -> Result<Vec<u8>, SurvivalProjectionError> {
    bindings()
        .map_err(|_| SurvivalProjectionError::Incomplete)?
        .encode_player_content(
            prepared.inventory(),
            prepared.cursor(),
            7,
            InventoryLimits {
                maximum_payload_bytes: maximum,
            },
        )
}
fn content(bytes: &[u8]) -> Result<ContainerContent, String> {
    match gameplay_inventory::decode_inventory_payload(
        0x12,
        bytes,
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
    )
    .map_err(show)?
    {
        InventoryPayload::Content(value) => Ok(value),
        _ => Err("content".into()),
    }
}
#[derive(Debug, PartialEq)]
struct Seen {
    config: Config,
    request: ControlledRequest,
    actor_position: BlockPos,
    position: [f64; 3],
    actor_revision: u64,
    inventory: Inventory,
    menu: InventorySession,
    table: OwnedTableInputs,
    ground: GroundItemsSnapshot,
    resources: SurvivalResourceSnapshot,
    motion: Option<MotionSnapshot>,
    motion_profile: Option<MotionProfile>,
    world: ChunkSnapshot,
    world_revision: u64,
    generation: Option<u64>,
    actions: u16,
}
fn seen(host: &SliceHost) -> Result<Seen, String> {
    let v = host.borrow_controlled_snapshot().map_err(show)?;
    Ok(Seen {
        config: v.config(),
        request: host.controlled_request().map_err(show)?,
        actor_position: v.actor().position,
        position: host.position(),
        actor_revision: v.actor().revision,
        inventory: v.actor().inventory.clone(),
        menu: v.menu().clone(),
        table: v.table().clone(),
        ground: v.ground().try_snapshot().map_err(show)?,
        resources: v.resources(),
        motion: v.motion(),
        motion_profile: host.motion_profile(),
        world: v.world().capture_projection_source(4096).map_err(show)?,
        world_revision: v.world().revision(),
        generation: v.world().persisted_generation(),
        actions: host.accepted_actions(),
    })
}

#[test]
fn full_earned_host_loop_offhand_build_and_terminal_reopen_preserve_one_complete_owner()
-> Result<(), String> {
    // Keep ONE original tracker across the whole connection, including retries.
    let (mut host, mut progress, mut sequence) = progression()?;
    progress.select_slot(4).map_err(show)?;
    harvest(&mut host, &mut progress, &mut sequence, pos(8, 1, 7), 2)?;
    assert_eq!(count(&host, items().cobblestone)?, 1);
    action(
        &mut host,
        ControlledAction::Inventory(InventoryAction::SwapOffhand { slot: 2 }),
    )?;
    let before = seen(&host)?;
    assert_eq!(before.inventory.slots()[40].map(Stack::count), Some(1));
    assert_eq!(
        before.inventory.slots()[4]
            .and_then(Stack::wear)
            .map(|w| w.damage()),
        Some(3)
    );
    let history = (
        progress.attempt(),
        progress.pending_finish(),
        progress.last_sequence(),
        progress.pending_ack(),
    );
    let next = sequence + 1;
    // Main hand is the stone tool; it cannot substitute for offhand cobble.
    assert!(
        host.prepare_controlled_placement(
            &mut progress,
            before.request,
            next,
            pos(8, 0, 7),
            1,
            false
        )
        .is_err()
    );
    assert_eq!(seen(&host)?, before);
    {
        let p = host
            .prepare_controlled_placement(
                &mut progress,
                before.request,
                next,
                pos(8, 0, 7),
                1,
                true,
            )
            .map_err(show)?;
        assert!(matches!(
            encoded(&p, 1),
            Err(SurvivalProjectionError::Inventory(
                InventoryCodecError::PayloadLimit
            ))
        ));
        drop(p);
    }
    assert_eq!(seen(&host)?, before);
    assert_eq!(
        (
            progress.attempt(),
            progress.pending_finish(),
            progress.last_sequence(),
            progress.pending_ack()
        ),
        history
    );
    let p = host
        .prepare_controlled_placement(&mut progress, before.request, next, pos(8, 0, 7), 1, true)
        .map_err(show)?;
    let decoded = content(&encoded(&p, 512).map_err(show)?)?;
    assert_eq!(decoded.slots[45], None);
    assert_eq!(
        decoded.slots[40].map(|s| (s.item_id, s.count, s.damage)),
        Some((507, 1, Some(3)))
    );
    p.commit();
    sequence = next;
    let saved = seen(&host)?;
    assert_eq!(saved.config, config()?);
    assert_eq!(
        saved.inventory.slots()[0].map(|s| (s.item(), s.count())),
        Some((items().planks, 3))
    );
    assert_eq!(
        saved.inventory.slots()[1]
            .and_then(Stack::wear)
            .map(|w| (w.damage(), w.maximum())),
        Some((8, 11))
    );
    assert_eq!(
        saved.inventory.slots()[4]
            .and_then(Stack::wear)
            .map(|w| (w.damage(), w.maximum())),
        Some((3, 19))
    );
    assert_eq!(saved.inventory.slots().iter().flatten().count(), 3);
    assert_eq!(saved.inventory.slots()[40], None);
    assert!(saved.menu.cursor().is_none() && saved.table.is_empty());
    assert_eq!(saved.resources.source, MaterialUnits { wood: 24, stone: 4 });
    assert_eq!(saved.resources.destroyed, MaterialUnits::default());
    assert_eq!(
        saved.resources.tools,
        [
            ToolBudget {
                issued: 1,
                broken: 0,
                issued_wear: 11,
                spent_wear: 8
            },
            ToolBudget {
                issued: 1,
                broken: 0,
                issued_wear: 19,
                spent_wear: 3
            }
        ]
    );
    assert_eq!((saved.ground.tick, saved.ground.next_id), (44, 9));
    assert!(saved.ground.entries.is_empty());
    assert_eq!(saved.world_revision, 11);
    let mut expected = protected();
    expected.extend([
        (LocalBlockPos { x: 8, y: 1, z: 7 }, BlockState(12)),
        (LocalBlockPos { x: 8, y: 1, z: 9 }, BlockState(14)),
    ]);
    expected.sort_by_key(|v| (v.0.x, v.0.y, v.0.z));
    assert_eq!(saved.world.entries, expected);
    assert_eq!(
        host.editor().block(pos(8, 0, 7)).map_err(show)?,
        BlockState(99)
    );
    assert!(
        host.prepare_controlled_placement(
            &mut progress,
            saved.request,
            sequence,
            pos(8, 0, 7),
            1,
            true
        )
        .is_err()
    );
    assert_eq!(seen(&host)?, saved);
    // Only this terminal handback leaves the wrapper; no acquisition bypass.
    progress.select_slot(4).map_err(show)?;
    sequence += 1;
    host.prepare_controlled_start(&mut progress, sequence, pos(8, 1, 7))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let parts = host
        .into_controlled_parts()
        .map_err(|_| "complete handback")?;
    let restored = FractionalSurvival::restore_controlled_with_motion(
        parts,
        context(),
        config()?,
        motion_profile()?,
    )
    .map_err(show)?;
    let mut host = SliceHost::from_controlled_owner(restored).map_err(|_| "re-adopt")?;
    let reopened = seen(&host)?;
    assert_eq!(reopened.config, saved.config);
    assert_eq!(reopened.position, saved.position);
    assert_eq!(reopened.inventory, saved.inventory);
    assert_eq!(reopened.menu.cursor(), saved.menu.cursor());
    assert_eq!(reopened.table, saved.table);
    assert_eq!(reopened.resources, saved.resources);
    assert_eq!(reopened.ground, saved.ground);
    assert_eq!(reopened.world, saved.world);
    assert_eq!(reopened.motion, saved.motion);
    assert_eq!(reopened.motion_profile, saved.motion_profile);
    assert_ne!(reopened.request, saved.request);
    assert!(
        host.prepare_controlled_inventory(saved.request, ControlledAction::TakeRecipe)
            .is_err()
    );
    ticks(&mut host, 2)?;
    let after = seen(&host)?;
    assert!(
        host.prepare_controlled_harvest(
            &mut progress,
            after.request,
            Some(sequence + 1),
            pos(8, 1, 7)
        )
        .is_err()
    );
    assert_eq!(seen(&host)?, after);
    let mut progress = host.controlled_mining_progress().map_err(show)?;
    progress.select_slot(4).map_err(show)?;
    harvest(&mut host, &mut progress, &mut 0, pos(8, 1, 7), 2)?;
    assert_eq!(
        host.borrow_controlled_snapshot()
            .map_err(show)?
            .resources()
            .tools[1]
            .spent_wear,
        6
    );
    assert_eq!(
        host.borrow_controlled_snapshot()
            .map_err(show)?
            .resources()
            .tools[0]
            .spent_wear,
        8
    );
    Ok(())
}

#[test]
fn real_c1_output_refusal_discards_harvest_and_pickup_without_clock_or_proof_credit()
-> Result<(), String> {
    let mut host = fresh()?;
    let mut p = host.controlled_mining_progress().map_err(show)?;
    host.prepare_controlled_start(&mut p, 1, pos(7, 1, 8))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    ticks(&mut host, 2)?;
    let before = seen(&host)?;
    let history = (
        p.attempt(),
        p.pending_finish(),
        p.last_sequence(),
        p.pending_ack(),
    );
    {
        let candidate = host
            .prepare_controlled_harvest(&mut p, before.request, Some(2), pos(7, 1, 8))
            .map_err(show)?;
        assert_eq!(candidate.ground().len(), 1);
        assert_eq!(candidate.ground()[0].id, 1);
        assert!(matches!(
            encoded(&candidate, 1),
            Err(SurvivalProjectionError::Inventory(
                InventoryCodecError::PayloadLimit
            ))
        ));
        drop(candidate);
    }
    assert_eq!(seen(&host)?, before);
    assert_eq!(
        (
            p.attempt(),
            p.pending_finish(),
            p.last_sequence(),
            p.pending_ack()
        ),
        history
    );
    let candidate = host
        .prepare_controlled_harvest(&mut p, before.request, Some(2), pos(7, 1, 8))
        .map_err(show)?;
    assert!(
        content(&encoded(&candidate, 512).map_err(show)?)?
            .slots
            .iter()
            .all(Option::is_none)
    );
    candidate.commit();
    p.select_slot(8).map_err(show)?; // Pickup into slot0 leaves active held slot8 unchanged.
    host.prepare_controlled_start(&mut p, 3, pos(8, 1, 7))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    ticks(&mut host, 3)?;
    let before = seen(&host)?;
    let original = p.attempt().ok_or("attempt")?;
    let history = (p.pending_finish(), p.last_sequence(), p.pending_ack());
    assert_eq!(
        (before.ground.tick, before.ground.entries[0].available_at),
        (5, 5)
    );
    {
        let candidate = host
            .prepare_controlled_pickup(&mut p, before.request, 1)
            .map_err(show)?;
        assert_eq!(candidate.inventory().slots()[0].map(Stack::count), Some(1));
        assert!(candidate.ground().is_empty());
        assert!(matches!(
            encoded(&candidate, 1),
            Err(SurvivalProjectionError::Inventory(
                InventoryCodecError::PayloadLimit
            ))
        ));
        drop(candidate);
    }
    assert_eq!(seen(&host)?, before);
    assert_eq!(p.attempt(), Some(original));
    assert_eq!(
        (p.pending_finish(), p.last_sequence(), p.pending_ack()),
        history
    );
    let candidate = host
        .prepare_controlled_pickup(&mut p, before.request, 1)
        .map_err(show)?;
    let decoded = content(&encoded(&candidate, 512).map_err(show)?)?;
    assert_eq!(
        decoded.slots[36].map(|s| (s.item_id, s.count)),
        Some((501, 1))
    );
    candidate.commit();
    let rebased = p.attempt().ok_or("rebased attempt")?;
    assert_eq!(
        rebased.custody().actor_revision,
        original.custody().actor_revision + 1
    );
    assert_eq!(
        rebased.custody().world_revision,
        original.custody().world_revision
    );
    assert_eq!(
        (
            rebased.started_at(),
            rebased.ready_at(),
            rebased.completion_at(),
            rebased.held(),
            rebased.selected_slot()
        ),
        (
            original.started_at(),
            original.ready_at(),
            original.completion_at(),
            original.held(),
            original.selected_slot()
        )
    );
    assert_eq!(
        (p.pending_finish(), p.last_sequence(), p.pending_ack()),
        history
    );
    let after = seen(&host)?;
    assert_eq!(after.ground.tick, 5);
    assert!(
        host.prepare_controlled_harvest(&mut p, before.request, Some(4), pos(8, 1, 7))
            .is_err()
    );
    assert_eq!(seen(&host)?, after);
    host.prepare_controlled_harvest(&mut p, after.request, Some(4), pos(8, 1, 7))
        .map_err(show)?
        .commit();
    let after = seen(&host)?;
    assert_eq!(
        (
            after.ground.tick,
            after.ground.next_id,
            after.ground.entries.len()
        ),
        (5, 3, 1)
    );
    assert_eq!(after.ground.entries[0].id, 2);
    assert_eq!(after.inventory.slots()[0].map(Stack::count), Some(1));
    assert!(
        host.prepare_controlled_harvest(&mut p, after.request, Some(4), pos(8, 1, 7))
            .is_err()
    );
    assert!(
        host.prepare_controlled_pickup(&mut p, after.request, 1)
            .is_err()
    );
    assert_eq!(seen(&host)?, after);
    Ok(())
}

#[test]
fn original_start_pending_cancel_and_stale_held_guards_retain_the_same_host() -> Result<(), String>
{
    let mut host = fresh()?;
    let mut p = host.controlled_mining_progress().map_err(show)?;
    let before = seen(&host)?;
    drop(
        host.prepare_controlled_start(&mut p, 1, pos(7, 1, 8))
            .map_err(show)?,
    );
    assert_eq!(seen(&host)?, before);
    assert!(p.attempt().is_none() && p.last_sequence().is_none());
    host.prepare_controlled_start(&mut p, 1, pos(7, 1, 8))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let original = p.attempt();
    let history = (p.pending_finish(), p.last_sequence(), p.pending_ack());
    drop(
        host.prepare_controlled_cancel(&mut p, 2, pos(7, 1, 8))
            .map_err(show)?,
    );
    drop(
        host.prepare_controlled_pending_finish(&mut p, 2, pos(7, 1, 8))
            .map_err(show)?,
    );
    assert_eq!(seen(&host)?, before);
    assert_eq!(p.attempt(), original);
    assert_eq!(
        (p.pending_finish(), p.last_sequence(), p.pending_ack()),
        history
    );
    host.prepare_controlled_pending_finish(&mut p, 2, pos(7, 1, 8))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    ticks(&mut host, 3)?;
    let before = seen(&host)?;
    let pending = p.pending_finish();
    assert!(
        host.prepare_controlled_harvest(&mut p, before.request, None, pos(7, 1, 8))
            .is_err()
    );
    assert_eq!(seen(&host)?, before);
    assert_eq!(p.pending_finish(), pending);
    ticks(&mut host, 1)?;
    host.prepare_controlled_harvest(
        &mut p,
        host.controlled_request().map_err(show)?,
        None,
        pos(7, 1, 8),
    )
    .map_err(show)?
    .commit();
    let after = seen(&host)?;
    assert_eq!(after.ground.entries[0].available_at, 7);
    assert!(
        host.prepare_controlled_harvest(&mut p, after.request, None, pos(7, 1, 8))
            .is_err()
    );
    assert_eq!(seen(&host)?, after);
    // A distinct fresh connection tests committed cancellation without resetting a tracker.
    let mut host = fresh()?;
    let mut p = host.controlled_mining_progress().map_err(show)?;
    host.prepare_controlled_start(&mut p, 1, pos(7, 1, 8))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    ticks(&mut host, 1)?;
    let before = seen(&host)?;
    host.prepare_controlled_cancel(&mut p, 2, pos(7, 1, 8))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    assert_eq!(seen(&host)?, before);
    assert!(p.attempt().is_none());
    assert_eq!(p.last_sequence(), Some(2));
    assert!(
        host.prepare_controlled_start(&mut p, 1, pos(7, 1, 8))
            .is_err()
    );
    assert!(
        host.prepare_controlled_harvest(&mut p, before.request, Some(3), pos(7, 1, 8))
            .is_err()
    );
    host.prepare_controlled_start(&mut p, 3, pos(7, 1, 8))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    p.select_slot(1).map_err(show)?;
    ticks(&mut host, 2)?;
    let before = seen(&host)?;
    assert!(
        host.prepare_controlled_harvest(&mut p, before.request, Some(4), pos(7, 1, 8))
            .is_err()
    );
    assert_eq!(seen(&host)?, before);
    let mut sequence = 3;
    harvest(&mut host, &mut p, &mut sequence, pos(7, 1, 8), 2)?;
    p.select_slot(0).map_err(show)?;
    host.prepare_controlled_start(&mut p, 6, pos(8, 1, 7))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let old = host.controlled_request().map_err(show)?;
    click(&mut host, 0, false)?;
    ticks(&mut host, 2)?;
    let before = seen(&host)?;
    assert!(
        host.prepare_controlled_harvest(&mut p, old, Some(7), pos(8, 1, 7))
            .is_err()
    );
    assert!(
        host.prepare_controlled_harvest(&mut p, before.request, Some(7), pos(8, 1, 7))
            .is_err()
    );
    assert_eq!(seen(&host)?, before);
    click(&mut host, 0, false)?;
    let mut sequence = 6;
    harvest(&mut host, &mut p, &mut sequence, pos(8, 1, 7), 2)?;
    assert_eq!(count(&host, items().log)?, 2);
    Ok(())
}

#[test]
fn every_controlled_action_forward_refuses_legacy_mode_without_replacing_custody()
-> Result<(), String> {
    let controlled = fresh()?;
    let mut p = controlled.controlled_mining_progress().map_err(show)?;
    let request = controlled.controlled_request().map_err(show)?;
    // Already-owned legacy boundary fixture, separate from earned controlled play.
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: -1, z: -1 },
            default_state: BlockState(0),
            entries: protected(),
        },
        4096,
    )
    .map_err(show)?;
    let mut inventory = Inventory::new(1, 1, 8).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(23), 8).map_err(show)?))
        .map_err(show)?;
    let mut host = SliceHost::new(
        (
            editor,
            ActorState {
                position: pos(8, 1, 8),
                inventory,
            },
        ),
        context(),
        BlockState(99),
        ItemId(23),
    )
    .map_err(show)?;
    let before = (
        host.actor().map_err(show)?.inventory.clone(),
        host.actor().map_err(show)?.revision,
        host.editor()
            .capture_projection_source(4096)
            .map_err(show)?,
        host.position(),
        host.cursor(),
    );
    assert!(matches!(
        host.controlled_mining_progress(),
        Err(ControlledError::Mode)
    ));
    assert!(matches!(
        host.prepare_controlled_start(&mut p, 1, pos(7, 1, 8)),
        Err(ControlledError::Mode)
    ));
    assert!(matches!(
        host.prepare_controlled_pending_finish(&mut p, 1, pos(7, 1, 8)),
        Err(ControlledError::Mode)
    ));
    assert!(matches!(
        host.prepare_controlled_cancel(&mut p, 1, pos(7, 1, 8)),
        Err(ControlledError::Mode)
    ));
    assert!(matches!(
        host.prepare_controlled_harvest(&mut p, request, Some(1), pos(7, 1, 8)),
        Err(ControlledError::Mode)
    ));
    assert!(matches!(
        host.prepare_controlled_pickup(&mut p, request, 1),
        Err(ControlledError::Mode)
    ));
    assert!(matches!(
        host.prepare_controlled_placement(&mut p, request, 1, pos(7, 0, 8), 1, false),
        Err(ControlledError::Mode)
    ));
    assert_eq!(
        (
            host.actor().map_err(show)?.inventory.clone(),
            host.actor().map_err(show)?.revision,
            host.editor()
                .capture_projection_source(4096)
                .map_err(show)?,
            host.position(),
            host.cursor()
        ),
        before
    );
    assert!(p.attempt().is_none() && p.last_sequence().is_none() && p.pending_ack().is_none());
    assert_eq!(
        host.network_input(b"start"),
        Err(NetworkRefusal::AuthenticationUnavailable)
    );
    host.prepare_inventory(InventoryAction::Click {
        slot: 0,
        button: ClickButton::Right,
    })
    .map_err(show)?
    .commit();
    assert_eq!(host.cursor().map(Stack::count), Some(4));
    assert_eq!(
        host.actor().map_err(show)?.inventory.slots()[0].map(Stack::count),
        Some(4)
    );
    Ok(())
}
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn pos(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos {
        x: x - 16,
        y,
        z: z - 16,
    }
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
fn protected() -> Vec<(LocalBlockPos, BlockState)> {
    let mut cells = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            cells.push((LocalBlockPos { x, y: 0, z }, BlockState(99)));
        }
    }
    cells
}
fn fresh_owner() -> Result<FractionalSurvival, String> {
    let mut entries = protected();
    for (x, z, state) in [
        (7, 8, 10),
        (8, 7, 10),
        (9, 8, 10),
        (7, 7, 11),
        (9, 7, 11),
        (7, 9, 11),
        (9, 9, 11),
    ] {
        entries.push((LocalBlockPos { x, y: 1, z }, BlockState(state)));
    }
    entries.sort_by_key(|v| (v.0.x, v.0.y, v.0.z));
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: -1, z: -1 },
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
        config()?,
    )
    .map_err(show)
}
fn action(owner: &mut SliceHost, action: ControlledAction) -> Result<(), String> {
    owner
        .prepare_controlled_inventory(owner.controlled_request().map_err(show)?, action)
        .map_err(show)?
        .commit();
    Ok(())
}
fn click(owner: &mut SliceHost, slot: usize, right: bool) -> Result<(), String> {
    action(
        owner,
        ControlledAction::Inventory(InventoryAction::Click {
            slot,
            button: if right {
                ClickButton::Right
            } else {
                ClickButton::Left
            },
        }),
    )
}
fn harvest(
    owner: &mut SliceHost,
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
    for _ in 0..duration {
        advance_clock(owner)?;
    }
    *sequence += 1;
    owner
        .prepare_controlled_harvest(
            progress,
            owner.controlled_request().map_err(show)?,
            Some(*sequence),
            target,
        )
        .map_err(show)?
        .commit();
    let id = owner
        .borrow_controlled_snapshot()
        .map_err(show)?
        .ground()
        .items()
        .last()
        .ok_or("drop")?
        .id;
    for _ in 0..3 {
        advance_clock(owner)?;
    }
    owner
        .prepare_controlled_pickup(progress, owner.controlled_request().map_err(show)?, id)
        .map_err(show)?
        .commit();
    Ok(())
}
fn place(
    owner: &mut SliceHost,
    progress: &mut MiningProgress,
    sequence: &mut i32,
    support: BlockPos,
) -> Result<(), String> {
    *sequence += 1;
    owner
        .prepare_controlled_placement(
            progress,
            owner.controlled_request().map_err(show)?,
            *sequence,
            support,
            1,
            false,
        )
        .map_err(show)?
        .commit();
    Ok(())
}

// Expectations below are literal original quantities; no production balance or
// recipe routine supplies expected counts or material weights.
fn count(owner: &SliceHost, item: ItemId) -> Result<u32, String> {
    let view = owner.borrow_controlled_snapshot().map_err(show)?;
    Ok(view
        .actor()
        .inventory
        .slots()
        .iter()
        .flatten()
        .chain(view.menu().cursor().iter())
        .filter(|s| s.item() == item)
        .map(|s| s.count())
        .sum())
}
fn progression() -> Result<(SliceHost, MiningProgress, i32), String> {
    progression_from(fresh()?)
}
fn progression_from(mut owner: SliceHost) -> Result<(SliceHost, MiningProgress, i32), String> {
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    let mut seq = 0;
    for (x, z) in [(7, 8), (8, 7), (9, 8)] {
        harvest(&mut owner, &mut progress, &mut seq, pos(x, 1, z), 2)?;
    }
    assert_eq!(count(&owner, items().log)?, 3);
    click(&mut owner, 0, false)?;
    click(&mut owner, 36, false)?;
    for _ in 0..3 {
        action(&mut owner, ControlledAction::TakeRecipe)?;
    }
    click(&mut owner, 0, false)?;
    assert_eq!(count(&owner, items().planks)?, 12);
    click(&mut owner, 0, false)?;
    for cell in 36..40 {
        click(&mut owner, cell, true)?;
    }
    click(&mut owner, 0, false)?;
    action(&mut owner, ControlledAction::TakeRecipe)?;
    click(&mut owner, 1, false)?;
    progress.select_slot(1).map_err(show)?;
    place(&mut owner, &mut progress, &mut seq, pos(8, 0, 9))?;
    assert_eq!(count(&owner, items().planks)?, 8);
    assert_eq!(
        owner.editor().block(pos(8, 1, 9)).map_err(show)?,
        BlockState(14)
    );
    click(&mut owner, 0, false)?;
    for cell in [36, 38] {
        click(&mut owner, cell, true)?;
    }
    click(&mut owner, 0, false)?;
    action(&mut owner, ControlledAction::TakeRecipe)?;
    click(&mut owner, 2, false)?;
    assert_eq!(
        (
            count(&owner, items().planks)?,
            count(&owner, items().stick)?
        ),
        (6, 4)
    );
    action(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(&mut owner, 0, false)?;
    for cell in [41, 42, 43] {
        click(&mut owner, cell, true)?;
    }
    click(&mut owner, 0, false)?;
    click(&mut owner, 2, false)?;
    for cell in [45, 48] {
        click(&mut owner, cell, true)?;
    }
    click(&mut owner, 2, false)?;
    action(&mut owner, ControlledAction::TakeRecipe)?;
    click(&mut owner, 1, false)?;
    action(&mut owner, ControlledAction::Close)?;
    assert_eq!(
        (
            count(&owner, items().planks)?,
            count(&owner, items().stick)?,
            count(&owner, items().wooden_pickaxe)?
        ),
        (3, 2, 1)
    );
    for (x, z) in [(7, 7), (9, 7), (7, 9), (9, 9)] {
        harvest(&mut owner, &mut progress, &mut seq, pos(x, 1, z), 3)?;
    }
    assert_eq!(count(&owner, items().cobblestone)?, 4);
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[1]
            .and_then(Stack::wear)
            .map(|w| w.damage()),
        Some(8)
    );
    action(&mut owner, ControlledAction::OpenTable(pos(8, 1, 9)))?;
    click(&mut owner, 3, false)?;
    for cell in [41, 42, 43] {
        click(&mut owner, cell, true)?;
    }
    click(&mut owner, 3, false)?;
    click(&mut owner, 2, false)?;
    for cell in [45, 48] {
        click(&mut owner, cell, true)?;
    }
    action(&mut owner, ControlledAction::TakeRecipe)?;
    click(&mut owner, 4, false)?;
    action(&mut owner, ControlledAction::Close)?;
    assert_eq!(
        (
            count(&owner, items().planks)?,
            count(&owner, items().stick)?,
            count(&owner, items().cobblestone)?,
            count(&owner, items().stone_pickaxe)?
        ),
        (3, 0, 1, 1)
    );
    progress.select_slot(3).map_err(show)?;
    place(&mut owner, &mut progress, &mut seq, pos(8, 0, 7))?;
    assert_eq!(count(&owner, items().cobblestone)?, 0);
    assert_eq!(
        owner
            .borrow_controlled_snapshot()
            .map_err(show)?
            .ground()
            .tick(),
        39
    ); // 3*(2+3)+4*(3+3)
    assert_eq!(
        owner
            .borrow_controlled_snapshot()
            .map_err(show)?
            .ground()
            .next_id(),
        8
    );
    Ok((owner, progress, seq))
}
