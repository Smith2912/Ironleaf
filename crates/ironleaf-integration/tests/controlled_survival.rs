use ironleaf_integration::controlled_survival::*;
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    crafting::SurvivalItems,
    inventory::{ClickButton, InventoryAction, ItemId, Stack, ToolWear},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

fn profile() -> SurvivalProfile {
    SurvivalProfile {
        items: SurvivalItems {
            log: ItemId(101),
            planks: ItemId(102),
            stick: ItemId(103),
            table: ItemId(104),
            cobblestone: ItemId(105),
            wooden_pickaxe: ItemId(106),
            stone_pickaxe: ItemId(107),
        },
        air: BlockState(0),
        log: BlockState(1),
        stone: BlockState(2),
        cobblestone: BlockState(3),
        planks: BlockState(4),
        table: BlockState(5),
        // Tiny explicit synthetic server intervals make this a deterministic
        // transaction test. They are not claimed as 26.3 vanilla timing facts.
        log_ticks: 3,
        hand_stone_ticks: 9,
        wooden_stone_ticks: 4,
        stone_stone_ticks: 2,
    }
}
fn pos(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos { x, y, z }
}
fn fixture() -> Result<ControlledSurvival, String> {
    let mut entries = Vec::new();
    for x in 5..12 {
        for z in 5..12 {
            entries.push((LocalBlockPos { x, y: 0, z }, profile().stone));
        }
    }
    for (x, z) in [(7, 8), (8, 7), (9, 8)] {
        entries.push((LocalBlockPos { x, y: 1, z }, profile().log));
    }
    entries.sort_by_key(|entry| (entry.0.x, entry.0.y, entry.0.z));
    ControlledSurvival::new(
        profile(),
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: profile().air,
            entries,
        },
        pos(8, 1, 8),
    )
    .map_err(|e| format!("{e:?}"))
}
fn act(owner: &mut ControlledSurvival, action: SurvivalAction) -> Result<SurvivalEffect, String> {
    let revision = owner.revision();
    Ok(owner
        .prepare(
            revision,
            i32::try_from(revision).map_err(|e| e.to_string())?,
            action,
        )
        .map_err(|e| format!("{e:?}"))?
        .commit())
}
fn click(owner: &mut ControlledSurvival, slot: usize, button: ClickButton) -> Result<(), String> {
    act(
        owner,
        SurvivalAction::Inventory(InventoryAction::Click { slot, button }),
    )?;
    Ok(())
}
fn distribute(
    owner: &mut ControlledSurvival,
    source: usize,
    targets: &[usize],
) -> Result<(), String> {
    click(owner, source, ClickButton::Left)?;
    for &slot in targets {
        click(owner, slot, ClickButton::Right)?;
    }
    if owner.menu().cursor().is_some() {
        click(owner, source, ClickButton::Left)?;
    }
    Ok(())
}
fn ticks(owner: &mut ControlledSurvival, count: u32) -> Result<(), String> {
    for _ in 0..count {
        owner.tick().map_err(|e| format!("{e:?}"))?;
    }
    Ok(())
}
fn mine(
    owner: &mut ControlledSurvival,
    target: BlockPos,
    intervals: u32,
    expect_drop: bool,
) -> Result<(), String> {
    act(owner, SurvivalAction::StartDig(target))?;
    let before = owner.snapshot().map_err(|e| format!("{e:?}"))?;
    let revision = owner.revision();
    assert!(matches!(
        owner.prepare(revision, revision as i32, SurvivalAction::FinishDig(target)),
        Err(SurvivalError::NotReady)
    ));
    assert_eq!(owner.snapshot().map_err(|e| format!("{e:?}"))?, before);
    ticks(owner, intervals)?;
    let drops = owner.ground().items().len();
    act(owner, SurvivalAction::FinishDig(target))?;
    assert_eq!(
        owner.block(target).map_err(|e| format!("{e:?}"))?,
        profile().air
    );
    if expect_drop {
        assert_eq!(owner.ground().items().len(), drops + 1);
        let id = owner.ground().items().last().ok_or("missing drop")?.id;
        let revision = owner.revision();
        assert!(matches!(
            owner.prepare(revision, revision as i32, SurvivalAction::Pickup(id)),
            Err(SurvivalError::Ground(_))
        ));
        ticks(owner, 10)?;
        act(owner, SurvivalAction::Pickup(id))?;
        assert_eq!(owner.ground().items().len(), drops);
    } else {
        assert_eq!(owner.ground().items().len(), drops);
    }
    Ok(())
}

#[test]
fn empty_inventory_to_gather_craft_wood_pick_stone_pick_build_and_reconnect() -> Result<(), String>
{
    let mut owner = fixture()?;
    assert!(owner.inventory().slots().iter().all(Option::is_none));
    for target in [pos(7, 1, 8), pos(8, 1, 7), pos(9, 1, 8)] {
        mine(&mut owner, target, 3, true)?;
    }
    assert_eq!(
        owner.inventory().slots()[0].map(|s| (s.item(), s.count())),
        Some((profile().items.log, 3))
    );
    click(&mut owner, 0, ClickButton::Left)?;
    click(&mut owner, 36, ClickButton::Left)?;
    for _ in 0..3 {
        act(&mut owner, SurvivalAction::Craft { destination: 0 })?;
    }
    assert_eq!(owner.inventory().slots()[0].map(Stack::count), Some(12));
    assert_eq!(owner.inventory().slots()[36], None);
    distribute(&mut owner, 0, &[36, 37, 39, 40])?;
    act(&mut owner, SurvivalAction::Craft { destination: 1 })?;
    assert_eq!(
        owner.inventory().slots()[1].map(Stack::item),
        Some(profile().items.table)
    );
    distribute(&mut owner, 0, &[36, 39])?;
    act(&mut owner, SurvivalAction::Craft { destination: 2 })?;
    assert_eq!(owner.inventory().slots()[2].map(Stack::count), Some(4));
    act(&mut owner, SurvivalAction::Select(1))?;
    act(
        &mut owner,
        SurvivalAction::Place {
            support: pos(9, 0, 9),
            face: 1,
            offhand: false,
        },
    )?;
    assert_eq!(
        owner.block(pos(9, 1, 9)).map_err(|e| format!("{e:?}"))?,
        profile().table
    );
    act(&mut owner, SurvivalAction::OpenTable(pos(9, 1, 9)))?;
    distribute(&mut owner, 0, &[36, 37, 38])?;
    distribute(&mut owner, 2, &[40, 43])?;
    act(&mut owner, SurvivalAction::Craft { destination: 3 })?;
    assert_eq!(
        owner.inventory().slots()[3].map(|s| (s.item(), s.wear().map(ToolWear::maximum))),
        Some((profile().items.wooden_pickaxe, Some(59)))
    );
    act(&mut owner, SurvivalAction::Close)?;
    act(&mut owner, SurvivalAction::Select(3))?;
    for target in [pos(7, 0, 8), pos(8, 0, 7), pos(9, 0, 8), pos(8, 0, 9)] {
        mine(&mut owner, target, 4, true)?;
    }
    assert_eq!(
        owner.inventory().slots()[3]
            .and_then(Stack::wear)
            .map(ToolWear::damage),
        Some(4)
    );
    assert_eq!(
        owner.inventory().slots()[1].map(|s| (s.item(), s.count())),
        Some((profile().items.cobblestone, 4))
    );
    act(&mut owner, SurvivalAction::OpenTable(pos(9, 1, 9)))?;
    distribute(&mut owner, 1, &[36, 37, 38])?;
    distribute(&mut owner, 2, &[40, 43])?;
    act(&mut owner, SurvivalAction::Craft { destination: 4 })?;
    act(&mut owner, SurvivalAction::Close)?;
    assert_eq!(
        owner.inventory().slots()[4]
            .and_then(Stack::wear)
            .map(ToolWear::maximum),
        Some(131)
    );
    assert_eq!(owner.inventory().slots()[1].map(Stack::count), Some(1));
    act(&mut owner, SurvivalAction::Select(1))?;
    let before = owner.snapshot().map_err(|e| format!("{e:?}"))?;
    let revision = owner.revision();
    let action = SurvivalAction::Place {
        support: pos(10, 0, 8),
        face: 1,
        offhand: false,
    };
    let prepared = owner
        .prepare(revision, revision as i32, action)
        .map_err(|e| format!("{e:?}"))?;
    drop(prepared); // Simulate complete output refusal before publication.
    assert_eq!(owner.snapshot().map_err(|e| format!("{e:?}"))?, before);
    act(&mut owner, action)?;
    assert!(matches!(
        owner.prepare(revision, revision as i32, action),
        Err(SurvivalError::Stale)
    ));
    let saved = owner.snapshot().map_err(|e| format!("{e:?}"))?;
    assert_eq!(saved.inventory.slots()[1], None);
    assert_eq!(
        owner.block(pos(10, 0, 8)).map_err(|e| format!("{e:?}"))?,
        profile().stone
    );
    assert_eq!(
        owner.block(pos(10, 1, 8)).map_err(|e| format!("{e:?}"))?,
        profile().cobblestone
    );
    let reopened = ControlledSurvival::restore(saved.clone()).map_err(|e| format!("{e:?}"))?;
    assert_eq!(reopened.snapshot().map_err(|e| format!("{e:?}"))?, saved);
    Ok(())
}

#[test]
fn unsuitable_tool_cancelled_and_replayed_dig_never_mints_cobble() -> Result<(), String> {
    let mut owner = fixture()?;
    act(&mut owner, SurvivalAction::StartDig(pos(6, 0, 8)))?;
    ticks(&mut owner, 9)?;
    act(&mut owner, SurvivalAction::CancelDig)?;
    let revision = owner.revision();
    assert!(matches!(
        owner.prepare(
            revision,
            revision as i32,
            SurvivalAction::FinishDig(pos(6, 0, 8))
        ),
        Err(SurvivalError::NoAttempt)
    ));
    mine(&mut owner, pos(6, 0, 8), 9, false)?;
    let saved = owner.snapshot().map_err(|e| format!("{e:?}"))?;
    assert!(owner.inventory().slots().iter().all(Option::is_none));
    assert!(owner.ground().items().is_empty());
    assert!(
        owner
            .prepare(owner.revision(), 0, SurvivalAction::StartDig(pos(5, 0, 8)))
            .is_err()
    );
    assert_eq!(owner.snapshot().map_err(|e| format!("{e:?}"))?, saved);
    act(&mut owner, SurvivalAction::StartDig(pos(5, 0, 8)))?;
    ticks(&mut owner, 9)?;
    let mut reopened = ControlledSurvival::restore(owner.snapshot().map_err(|e| format!("{e:?}"))?)
        .map_err(|e| format!("{e:?}"))?;
    let revision = reopened.revision();
    assert!(matches!(
        reopened.prepare(
            revision,
            revision as i32,
            SurvivalAction::FinishDig(pos(5, 0, 8))
        ),
        Err(SurvivalError::NoAttempt)
    ));
    Ok(())
}

#[test]
fn full_inventory_failed_craft_and_close_keep_all_inputs_and_cursor() -> Result<(), String> {
    // Trusted synthetic snapshot explicitly supplies a capacity-edge fixture;
    // production fresh admission above supplies zero inventory items.
    let mut saved = fixture()?.snapshot().map_err(|e| format!("{e:?}"))?;
    for slot in 0..36 {
        saved
            .inventory
            .set_slot(
                slot,
                Some(Stack::new(profile().items.planks, 64).map_err(|e| format!("{e:?}"))?),
            )
            .map_err(|e| format!("{e:?}"))?;
    }
    saved
        .inventory
        .set_slot(
            36,
            Some(Stack::new(profile().items.log, 2).map_err(|e| format!("{e:?}"))?),
        )
        .map_err(|e| format!("{e:?}"))?;
    let mut owner = ControlledSurvival::restore(saved.clone()).map_err(|e| format!("{e:?}"))?;
    assert!(
        owner
            .prepare(0, 0, SurvivalAction::Craft { destination: 0 })
            .is_err()
    );
    assert!(owner.prepare(0, 0, SurvivalAction::Close).is_err());
    assert_eq!(owner.snapshot().map_err(|e| format!("{e:?}"))?, saved);
    Ok(())
}

#[test]
fn every_face_both_hands_negative_and_chunk_edge_placement_changes_one_cell() -> Result<(), String>
{
    for chunk in [ChunkPos { x: 0, z: 0 }, ChunkPos { x: -1, z: -1 }] {
        for face in 0..6 {
            for offhand in [false, true] {
                let (x, z) = match face {
                    2 => (8, 1),
                    3 => (8, 14),
                    4 => (1, 8),
                    5 => (14, 8),
                    _ => (8, 8),
                };
                let support = pos(chunk.x * 16 + x, 0, chunk.z * 16 + z);
                let (dx, dy, dz) = match face {
                    0 => (0, -1, 0),
                    1 => (0, 1, 0),
                    2 => (0, 0, -1),
                    3 => (0, 0, 1),
                    4 => (-1, 0, 0),
                    _ => (1, 0, 0),
                };
                let target = pos(support.x + dx, dy, support.z + dz);
                let world = ChunkSnapshot {
                    position: chunk,
                    default_state: profile().air,
                    entries: vec![(
                        LocalBlockPos {
                            x: x as u8,
                            y: 0,
                            z: z as u8,
                        },
                        profile().stone,
                    )],
                };
                let mut saved =
                    ControlledSurvival::new(profile(), world, pos(support.x, 2, support.z))
                        .map_err(|e| format!("{e:?}"))?
                        .snapshot()
                        .map_err(|e| format!("{e:?}"))?;
                let source = if offhand { OFFHAND } else { 0 };
                saved
                    .inventory
                    .set_slot(
                        source,
                        Some(
                            Stack::new(profile().items.cobblestone, 2)
                                .map_err(|e| format!("{e:?}"))?,
                        ),
                    )
                    .map_err(|e| format!("{e:?}"))?;
                saved
                    .inventory
                    .set_slot(
                        1,
                        Some(Stack::tool(
                            profile().items.wooden_pickaxe,
                            ToolWear::new(7, 59).map_err(|e| format!("{e:?}"))?,
                        )),
                    )
                    .map_err(|e| format!("{e:?}"))?;
                saved.menu = ironleaf_sim::inventory::InventorySession::with_cursor(Some(
                    Stack::new(profile().items.planks, 3).map_err(|e| format!("{e:?}"))?,
                ));
                let mut owner =
                    ControlledSurvival::restore(saved.clone()).map_err(|e| format!("{e:?}"))?;
                let action = SurvivalAction::Place {
                    support,
                    face,
                    offhand,
                };
                assert_eq!(
                    act(&mut owner, action)?,
                    SurvivalEffect::Block {
                        position: target,
                        previous: profile().air,
                        current: profile().cobblestone
                    }
                );
                let after = owner.snapshot().map_err(|e| format!("{e:?}"))?;
                assert_eq!(after.world.entries.len(), saved.world.entries.len() + 1);
                assert_eq!(
                    owner.block(support).map_err(|e| format!("{e:?}"))?,
                    profile().stone
                );
                assert_eq!(
                    owner.block(target).map_err(|e| format!("{e:?}"))?,
                    profile().cobblestone
                );
                assert_eq!(after.inventory.slots()[source].map(Stack::count), Some(1));
                for slot in 0..SLOTS {
                    if slot != source {
                        assert_eq!(after.inventory.slots()[slot], saved.inventory.slots()[slot]);
                    }
                }
                assert_eq!(after.menu.cursor(), saved.menu.cursor());
                assert!(owner.prepare(0, 0, action).is_err());
                let reopened =
                    ControlledSurvival::restore(after.clone()).map_err(|e| format!("{e:?}"))?;
                assert_eq!(reopened.snapshot().map_err(|e| format!("{e:?}"))?, after);
                assert_eq!(
                    reopened.block(support).map_err(|e| format!("{e:?}"))?,
                    profile().stone
                );
                assert_eq!(
                    reopened.block(target).map_err(|e| format!("{e:?}"))?,
                    profile().cobblestone
                );
            }
        }
    }
    Ok(())
}

#[test]
fn missing_neighbor_chunk_is_refused_without_debit_or_support_change() -> Result<(), String> {
    for (face, x, z) in [(2, 8, 0), (3, 8, 15), (4, 0, 8), (5, 15, 8)] {
        for offhand in [false, true] {
            let support = pos(x - 16, 0, z - 16);
            let world = ChunkSnapshot {
                position: ChunkPos { x: -1, z: -1 },
                default_state: profile().air,
                entries: vec![(
                    LocalBlockPos {
                        x: x as u8,
                        y: 0,
                        z: z as u8,
                    },
                    profile().stone,
                )],
            };
            let mut saved = ControlledSurvival::new(profile(), world, pos(support.x, 2, support.z))
                .map_err(|e| format!("{e:?}"))?
                .snapshot()
                .map_err(|e| format!("{e:?}"))?;
            saved
                .inventory
                .set_slot(
                    if offhand { OFFHAND } else { 0 },
                    Some(Stack::new(profile().items.cobblestone, 1).map_err(|e| format!("{e:?}"))?),
                )
                .map_err(|e| format!("{e:?}"))?;
            let mut owner =
                ControlledSurvival::restore(saved.clone()).map_err(|e| format!("{e:?}"))?;
            assert!(
                owner
                    .prepare(
                        0,
                        0,
                        SurvivalAction::Place {
                            support,
                            face,
                            offhand
                        }
                    )
                    .is_err()
            );
            assert_eq!(owner.snapshot().map_err(|e| format!("{e:?}"))?, saved);
        }
    }
    Ok(())
}

#[test]
fn full_inventory_preserves_delayed_drop_then_partial_pickup_and_tool_exhaustion()
-> Result<(), String> {
    let mut owner = fixture()?;
    act(&mut owner, SurvivalAction::StartDig(pos(7, 1, 8)))?;
    ticks(&mut owner, 3)?;
    act(&mut owner, SurvivalAction::FinishDig(pos(7, 1, 8)))?;
    ticks(&mut owner, 10)?;
    let id = owner.ground().items()[0].id;
    let mut saved = owner.snapshot().map_err(|e| format!("{e:?}"))?;
    for slot in 0..36 {
        saved
            .inventory
            .set_slot(
                slot,
                Some(Stack::new(profile().items.planks, 64).map_err(|e| format!("{e:?}"))?),
            )
            .map_err(|e| format!("{e:?}"))?;
    }
    let mut owner = ControlledSurvival::restore(saved.clone()).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        owner.prepare(
            owner.revision(),
            owner.revision() as i32,
            SurvivalAction::Pickup(id)
        ),
        Err(SurvivalError::Full)
    ));
    assert_eq!(owner.snapshot().map_err(|e| format!("{e:?}"))?, saved);
    saved
        .inventory
        .set_slot(
            0,
            Some(Stack::new(profile().items.log, 63).map_err(|e| format!("{e:?}"))?),
        )
        .map_err(|e| format!("{e:?}"))?;
    let mut owner = ControlledSurvival::restore(saved).map_err(|e| format!("{e:?}"))?;
    act(&mut owner, SurvivalAction::Pickup(id))?;
    assert_eq!(owner.inventory().slots()[0].map(Stack::count), Some(64));
    assert!(owner.ground().items().is_empty());
    let mut saved = owner.snapshot().map_err(|e| format!("{e:?}"))?;
    saved
        .inventory
        .set_slot(
            0,
            Some(Stack::tool(
                profile().items.wooden_pickaxe,
                ToolWear::new(58, 59).map_err(|e| format!("{e:?}"))?,
            )),
        )
        .map_err(|e| format!("{e:?}"))?;
    let mut owner = ControlledSurvival::restore(saved).map_err(|e| format!("{e:?}"))?;
    act(&mut owner, SurvivalAction::StartDig(pos(6, 0, 8)))?;
    ticks(&mut owner, 4)?;
    act(&mut owner, SurvivalAction::FinishDig(pos(6, 0, 8)))?;
    assert_eq!(owner.inventory().slots()[0], None);
    assert_eq!(owner.ground().items().len(), 1);
    assert_eq!(
        owner.ground().items()[0].stack.item(),
        profile().items.cobblestone
    );
    Ok(())
}
