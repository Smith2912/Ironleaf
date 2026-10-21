//! Independent original host regressions, not framed/native/client proof.
//! IDs, tool budgets, physics and timing are synthetic explicit test policies.
//! Restored fixtures exercise custody; they do not establish earned progression.
use ironleaf_host::slice::SliceHost;
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        ControlledMiningRules, ControlledRequest, ControlledSurvivalConfig, FractionalSurvival,
    },
    mining_progress::{MiningProgress, MiningTiming},
    survival_resources::{SurvivalResourceProfile, SurvivalResourceSnapshot, ToolBudget},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    ground_items::GroundItemsSnapshot,
    ground_locomotion::GroundControls,
    inventory::{Inventory, ItemId, Stack, ToolWear},
    player_motion::{MotionProfile, MotionSnapshot},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

fn show(value: impl core::fmt::Debug) -> String {
    format!("{value:?}")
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
fn timing(
    hand: u32,
    tool: u32,
    full_hand: u32,
    full_tool: u32,
    air: bool,
) -> Result<MiningTiming, String> {
    let ground = MiningTiming::new(hand, tool)
        .map_err(show)?
        .with_delayed_completion(full_hand, full_tool)
        .map_err(show)?;
    if !air {
        return Ok(ground);
    }
    ground
        .with_airborne_timing(
            MiningTiming::new(hand * 5, tool * 5)
                .map_err(show)?
                .with_delayed_completion(full_hand * 5, full_tool * 5)
                .map_err(show)?,
        )
        .map_err(show)
}
fn config(air: bool) -> Result<ControlledSurvivalConfig, String> {
    let profile = SurvivalResourceProfile::new(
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
    Ok(
        ControlledSurvivalConfig::new(profile).with_mining(ControlledMiningRules {
            log: timing(7, 2, 9, 3, air)?,
            wooden_stone: timing(13, 5, 19, 7, air)?,
            stone_stone: timing(13, 5, 19, 7, air)?,
            pickup_delay: 3,
        }),
    )
}

// The selected held class is hand/wood/stone. Restoration explicitly accounts
// for each declared tool and material; no production grant or source refresh.
fn fixture(
    held: usize,
    grounded: bool,
    lands_next: bool,
    air: bool,
) -> Result<(SliceHost, MiningProgress), String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(99)));
        }
    }
    entries.extend([
        (LocalBlockPos { x: 7, y: 1, z: 8 }, BlockState(10)),
        (LocalBlockPos { x: 9, y: 1, z: 8 }, BlockState(11)),
    ]);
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
    let config = config(air)?;
    let owner = FractionalSurvival::new_controlled(
        editor,
        ActorState {
            position: pos(8, 1, 8),
            inventory: Inventory::new(41, 41, 64).map_err(show)?,
        },
        context(),
        config,
    )
    .map_err(show)?;
    let mut parts = owner
        .into_controlled_parts()
        .map_err(|_| "complete parts")?;
    // One actual placement below creates the third mining target.
    parts
        .actor
        .inventory
        .set_slot(1, Some(Stack::new(items().cobblestone, 1).map_err(show)?))
        .map_err(show)?;
    parts.resources.source.stone += 1;
    if held != 0 {
        let (item, durability, wood, stone) = if held == 1 {
            (items().wooden_pickaxe, 11, 8, 0)
        } else {
            (items().stone_pickaxe, 19, 2, 3)
        };
        parts
            .actor
            .inventory
            .set_slot(
                0,
                Some(Stack::tool(
                    item,
                    ToolWear::new(0, durability).map_err(show)?,
                )),
            )
            .map_err(show)?;
        parts.resources.source.wood += wood;
        parts.resources.source.stone += stone;
        parts.resources.tools[held - 1] = ToolBudget {
            issued: 1,
            broken: 0,
            issued_wear: u64::from(durability),
            spent_wear: 0,
        };
    }
    parts.ground.tick = 100;
    parts.motion = Some(MotionSnapshot {
        position: [8.5, if grounded { 1.0 } else { 1.2 }, 8.5],
        vertical_velocity: if grounded {
            0.0
        } else if lands_next {
            -0.4
        } else {
            0.1
        },
        grounded,
        jump_held: false,
        jump_delay: 0,
        controls: GroundControls::default(),
    });
    let owner = FractionalSurvival::restore_controlled_with_motion(
        parts,
        context(),
        config,
        MotionProfile::new(0.1, 0.5, 1.0, 1.0).map_err(show)?,
    )
    .map_err(show)?;
    let mut host = SliceHost::from_controlled_owner(owner).map_err(|_| "same controlled host")?;
    let mut progress = host.controlled_mining_progress().map_err(show)?;
    progress.select_slot(1).map_err(show)?;
    let request = host.controlled_request().map_err(show)?;
    host.prepare_controlled_placement(&mut progress, request, 1, pos(8, 0, 9), 1, false)
        .map_err(show)?
        .commit();
    assert_eq!(
        host.editor().block(pos(8, 1, 9)).map_err(show)?,
        BlockState(12)
    );
    assert_eq!(host.actor().map_err(show)?.inventory.slots()[1], None);
    progress.select_slot(0).map_err(show)?;
    Ok((host, progress))
}

#[derive(Debug, PartialEq)]
struct Seen {
    inventory: Inventory,
    ground: GroundItemsSnapshot,
    world: ChunkSnapshot,
    resources: SurvivalResourceSnapshot,
    motion: Option<MotionSnapshot>,
    request: ControlledRequest,
    world_revision: u64,
}
fn seen(host: &SliceHost) -> Result<Seen, String> {
    let view = host.borrow_controlled_snapshot().map_err(show)?;
    Ok(Seen {
        inventory: view.actor().inventory.clone(),
        ground: view.ground().try_snapshot().map_err(show)?,
        world: view.world().capture_projection_source(4096).map_err(show)?,
        resources: view.resources(),
        motion: view.motion(),
        request: host.controlled_request().map_err(show)?,
        world_revision: view.world().revision(),
    })
}
fn start(
    host: &SliceHost,
    progress: &mut MiningProgress,
    sequence: i32,
    target: BlockPos,
) -> Result<(), String> {
    let guard = host
        .prepare_controlled_start_in_motion(progress, sequence, target)
        .map_err(show)?;
    guard.outcome().map_err(show)?;
    guard.commit().map_err(show)?;
    Ok(())
}
fn deadlines(progress: &MiningProgress, started: u64, ready: u64, full: u64) -> Result<(), String> {
    let attempt = progress.attempt().ok_or("missing live attempt")?;
    assert_eq!(
        (
            attempt.started_at(),
            attempt.ready_at(),
            attempt.completion_at()
        ),
        (started, started + ready, Some(started + full))
    );
    Ok(())
}

#[test]
fn target_timing_survives_actual_motion_and_replaces_log_stone_placed_cobble() -> Result<(), String>
{
    // All four actual ground/air transitions, with each selected held class.
    for (before_ground, after_ground) in
        [(true, true), (true, false), (false, true), (false, false)]
    {
        for held in 0..3 {
            let (mut host, mut progress) = fixture(held, before_ground, after_ground, true)?;
            let before = seen(&host)?;
            start(&host, &mut progress, 2, pos(7, 1, 8))?;
            let (log_ready, log_full) = if held == 0 { (7, 9) } else { (2, 3) };
            let initial_scale = if before_ground { 1 } else { 5 };
            deadlines(
                &progress,
                100,
                log_ready * initial_scale,
                log_full * initial_scale,
            )?;
            host.prepare_controlled_pending_finish(&mut progress, 3, pos(7, 1, 8))
                .map_err(show)?
                .commit()
                .map_err(show)?;
            let history = (
                progress.attempt(),
                progress.pending_finish(),
                progress.last_sequence(),
                progress.pending_ack(),
            );
            let revisions = (
                host.actor().map_err(show)?.revision,
                host.editor().revision(),
            );
            let controls = GroundControls {
                jump_requested: before_ground && !after_ground,
                ..GroundControls::default()
            };
            // Dropping a complete motion/mining guard is a real rollback oracle.
            drop(
                host.prepare_controlled_motion_step_with_mining(
                    &mut progress,
                    revisions,
                    101,
                    [0.0; 2],
                    256,
                    Some(controls),
                )
                .map_err(show)?,
            );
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
            host.prepare_controlled_motion_step_with_mining(
                &mut progress,
                revisions,
                101,
                [0.0; 2],
                256,
                Some(controls),
            )
            .map_err(show)?
            .commit();
            assert_eq!(
                host.motion_snapshot().ok_or("motion")?.grounded,
                after_ground
            );
            let scale = if after_ground { 1 } else { 5 };
            deadlines(&progress, 100, log_ready * scale, log_full * scale)?;
            assert_eq!(progress.pending_finish().map(|v| v.0), Some(3));
            start(&host, &mut progress, 4, pos(9, 1, 8))?;
            let (stone_ready, stone_full) = if held == 0 { (13, 19) } else { (5, 7) };
            deadlines(&progress, 101, stone_ready * scale, stone_full * scale)?;
            assert!(progress.pending_finish().is_none());
            host.prepare_controlled_pending_finish(&mut progress, 5, pos(9, 1, 8))
                .map_err(show)?
                .commit()
                .map_err(show)?;
            start(&host, &mut progress, 6, pos(8, 1, 9))?;
            deadlines(&progress, 101, stone_ready * scale, stone_full * scale)?;
            assert!(progress.pending_finish().is_none());
            assert_eq!(
                progress.attempt().ok_or("placed target")?.custody().target,
                pos(8, 1, 9)
            );
            let revisions = (
                host.actor().map_err(show)?.revision,
                host.editor().revision(),
            );
            host.prepare_controlled_motion_step_with_mining(
                &mut progress,
                revisions,
                102,
                [0.0; 2],
                256,
                Some(GroundControls::default()),
            )
            .map_err(show)?
            .commit();
            let scale = if host.motion_snapshot().ok_or("motion")?.grounded {
                1
            } else {
                5
            };
            deadlines(&progress, 101, stone_ready * scale, stone_full * scale)?;
            assert_eq!(host.editor().revision(), before.world_revision);
            assert_eq!(host.actor().map_err(show)?.inventory, &before.inventory);
            assert_eq!(
                host.borrow_controlled_snapshot().map_err(show)?.resources(),
                before.resources
            );
        }
    }
    Ok(())
}

#[test]
fn refused_stale_replayed_motion_does_not_refresh_target_or_pending_finish() -> Result<(), String> {
    let (mut host, mut progress) = fixture(2, true, true, true)?;
    start(&host, &mut progress, 2, pos(7, 1, 8))?;
    host.prepare_controlled_pending_finish(&mut progress, 3, pos(7, 1, 8))
        .map_err(show)?
        .commit()
        .map_err(show)?;
    let before = seen(&host)?;
    let history = (
        progress.attempt(),
        progress.pending_finish(),
        progress.last_sequence(),
        progress.pending_ack(),
    );
    let revisions = (
        host.actor().map_err(show)?.revision,
        host.editor().revision(),
    );
    for (actor, world, tick, queries) in [
        (revisions.0 + 1, revisions.1, 101, 256),
        (revisions.0, revisions.1 + 1, 101, 256),
        (revisions.0, revisions.1, 100, 256),
        (revisions.0, revisions.1, 102, 256),
        (revisions.0, revisions.1, 101, 0),
    ] {
        assert!(
            host.prepare_controlled_motion_step_with_mining(
                &mut progress,
                (actor, world),
                tick,
                [0.0; 2],
                queries,
                None
            )
            .is_err()
        );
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
    }
    host.prepare_controlled_motion_step_with_mining(
        &mut progress,
        revisions,
        101,
        [0.0; 2],
        256,
        None,
    )
    .map_err(show)?
    .commit();
    let after = seen(&host)?;
    let history = (
        progress.attempt(),
        progress.pending_finish(),
        progress.last_sequence(),
        progress.pending_ack(),
    );
    assert!(
        host.prepare_controlled_motion_step_with_mining(
            &mut progress,
            revisions,
            101,
            [0.0; 2],
            256,
            None
        )
        .is_err()
    );
    assert_eq!(seen(&host)?, after);
    assert_eq!(
        (
            progress.attempt(),
            progress.pending_finish(),
            progress.last_sequence(),
            progress.pending_ack()
        ),
        history
    );
    Ok(())
}

#[test]
fn unavailable_air_timing_refuses_start_and_cancels_ground_attempt_without_effects()
-> Result<(), String> {
    for held in 0..3 {
        let (host, mut progress) = fixture(held, false, false, false)?;
        let before = seen(&host)?;
        assert!(
            host.prepare_controlled_start_in_motion(&mut progress, 2, pos(7, 1, 8))
                .is_err()
        );
        assert_eq!(seen(&host)?, before);
        assert!(progress.attempt().is_none());
        assert_eq!(progress.last_sequence(), Some(1));
        let (mut host, mut progress) = fixture(held, true, false, false)?;
        start(&host, &mut progress, 2, pos(7, 1, 8))?;
        host.prepare_controlled_pending_finish(&mut progress, 3, pos(7, 1, 8))
            .map_err(show)?
            .commit()
            .map_err(show)?;
        let before = seen(&host)?;
        let revisions = (
            host.actor().map_err(show)?.revision,
            host.editor().revision(),
        );
        host.prepare_controlled_motion_step_with_mining(
            &mut progress,
            revisions,
            101,
            [0.0; 2],
            256,
            Some(GroundControls {
                jump_requested: true,
                ..GroundControls::default()
            }),
        )
        .map_err(show)?
        .commit();
        assert!(!host.motion_snapshot().ok_or("motion")?.grounded);
        assert!(progress.attempt().is_none() && progress.pending_finish().is_none());
        assert_eq!(host.actor().map_err(show)?.inventory, &before.inventory);
        assert_eq!(host.editor().revision(), before.world_revision);
        assert_eq!(
            host.borrow_controlled_snapshot().map_err(show)?.resources(),
            before.resources
        );
    }
    Ok(())
}
