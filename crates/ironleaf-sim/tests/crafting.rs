use ironleaf_sim::{crafting::*, inventory::*};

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
fn stack(item: ItemId, count: u32) -> Result<Option<Stack>, InventoryError> {
    Ok(Some(Stack::new(item, count)?))
}
fn slots(width: usize) -> GridSlots {
    let mut slots = [None; 9];
    for (i, entry) in slots.iter_mut().enumerate().take(width * width) {
        *entry = Some(i);
    }
    GridSlots {
        width,
        height: width,
        slots,
    }
}

#[test]
fn finite_recipe_outputs_and_translations_are_exact() -> Result<(), String> {
    let ids = items();
    for size in [2, 3] {
        for index in 0..size * size {
            let mut grid = Grid {
                width: size,
                height: size,
                cells: [None; 9],
            };
            grid.cells[index] = stack(ids.log, 64).map_err(|e| format!("{e:?}"))?;
            let recipe = ids.match_grid(grid).map_err(|e| format!("{e:?}"))?;
            assert_eq!(recipe.recipe, Recipe::Planks);
            assert_eq!(
                recipe.output,
                Stack::new(ids.planks, 4).map_err(|e| format!("{e:?}"))?
            );
            assert_eq!(recipe.consumed.iter().filter(|v| **v).count(), 1);
        }
        for x in 0..size {
            for y in 0..size - 1 {
                let mut grid = Grid {
                    width: size,
                    height: size,
                    cells: [None; 9],
                };
                grid.cells[y * size + x] = stack(ids.planks, 3).map_err(|e| format!("{e:?}"))?;
                grid.cells[(y + 1) * size + x] =
                    stack(ids.planks, 1).map_err(|e| format!("{e:?}"))?;
                let recipe = ids.match_grid(grid).map_err(|e| format!("{e:?}"))?;
                assert_eq!((recipe.recipe, recipe.output.count()), (Recipe::Sticks, 4));
            }
        }
    }
    for (material, recipe, maximum) in [
        (ids.planks, Recipe::WoodenPickaxe, 59),
        (ids.cobblestone, Recipe::StonePickaxe, 131),
    ] {
        let mut grid = Grid {
            width: 3,
            height: 3,
            cells: [None; 9],
        };
        for i in [0, 1, 2] {
            grid.cells[i] = stack(material, 1).map_err(|e| format!("{e:?}"))?;
        }
        for i in [4, 7] {
            grid.cells[i] = stack(ids.stick, 2).map_err(|e| format!("{e:?}"))?;
        }
        let matched = ids.match_grid(grid).map_err(|e| format!("{e:?}"))?;
        assert_eq!(matched.recipe, recipe);
        assert_eq!(matched.output.count(), 1);
        assert_eq!(matched.output.wear().map(ToolWear::maximum), Some(maximum));
        grid.cells[8] = stack(ids.log, 1).map_err(|e| format!("{e:?}"))?;
        assert_eq!(ids.match_grid(grid), Err(CraftError::NoRecipe));
    }
    Ok(())
}

#[test]
fn prepare_cancel_commit_replay_and_full_output_preserve_exact_custody() -> Result<(), String> {
    let ids = items();
    let mut inventory = Inventory::new(12, 12, 64).map_err(|e| format!("{e:?}"))?;
    inventory
        .set_slot(3, stack(ids.log, 2).map_err(|e| format!("{e:?}"))?)
        .map_err(|e| format!("{e:?}"))?;
    let mut menu =
        InventorySession::with_cursor(stack(ids.stick, 3).map_err(|e| format!("{e:?}"))?);
    let before = inventory.clone();
    let prepared = prepare_craft(&mut inventory, &mut menu, 0, ids, slots(2), 10)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(prepared.inventory().slots()[3].map(Stack::count), Some(1));
    assert_eq!(prepared.inventory().slots()[10].map(Stack::count), Some(4));
    drop(prepared);
    assert_eq!(inventory, before);
    assert_eq!(menu.revision(), 0);
    prepare_craft(&mut inventory, &mut menu, 0, ids, slots(2), 10)
        .map_err(|e| format!("{e:?}"))?
        .commit();
    assert_eq!(menu.revision(), 1);
    assert_eq!(menu.cursor().map(Stack::count), Some(3));
    let committed = inventory.clone();
    assert!(matches!(
        prepare_craft(&mut inventory, &mut menu, 0, ids, slots(2), 10),
        Err(CraftError::Revision(_))
    ));
    assert_eq!(inventory, committed);
    inventory
        .set_slot(10, stack(ids.planks, 61).map_err(|e| format!("{e:?}"))?)
        .map_err(|e| format!("{e:?}"))?;
    let full = inventory.clone();
    assert!(matches!(
        prepare_craft(&mut inventory, &mut menu, 1, ids, slots(2), 10),
        Err(CraftError::Inventory(InventoryError::CountCapacity))
    ));
    assert_eq!(inventory, full);
    assert_eq!(menu.revision(), 1);
    inventory
        .set_slot(10, stack(ids.planks, 60).map_err(|e| format!("{e:?}"))?)
        .map_err(|e| format!("{e:?}"))?;
    prepare_craft(&mut inventory, &mut menu, 1, ids, slots(2), 10)
        .map_err(|e| format!("{e:?}"))?
        .commit();
    assert_eq!(inventory.slots()[10].map(Stack::count), Some(64));
    assert_eq!(inventory.slots()[3], None);
    Ok(())
}

#[test]
fn malformed_grid_extra_cells_wrong_shape_and_aliases_are_rejected() -> Result<(), String> {
    let ids = items();
    let mut grid = Grid {
        width: 2,
        height: 2,
        cells: [None; 9],
    };
    grid.cells[0] = stack(ids.planks, 1).map_err(|e| format!("{e:?}"))?;
    grid.cells[1] = stack(ids.planks, 1).map_err(|e| format!("{e:?}"))?;
    assert_eq!(ids.match_grid(grid), Err(CraftError::NoRecipe));
    grid.cells[8] = stack(ids.log, 1).map_err(|e| format!("{e:?}"))?;
    assert_eq!(ids.match_grid(grid), Err(CraftError::Grid));
    let inventory = Inventory::new(12, 12, 64).map_err(|e| format!("{e:?}"))?;
    let mut mapping = slots(2);
    mapping.slots[1] = mapping.slots[0];
    assert_eq!(mapping.read(&inventory), Err(CraftError::Grid));
    assert_eq!(
        SurvivalItems {
            stick: ids.planks,
            ..ids
        }
        .validate(),
        Err(CraftError::Catalogue)
    );
    Ok(())
}
