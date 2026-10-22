//! Original parametric transaction fixtures. Only the 2x2 fixture is the current
//! 41-slot player layout; the 14-slot 3x3 fixture is synthetic, not a native table.
use ironleaf_sim::{
    crafting::{CraftError, GridSlots, Recipe, RecipeRules, RecipeTakeSpec, SurvivalItems},
    inventory::{
        Inventory, InventoryAction, InventoryLayout, InventorySession, ItemId, RecipeTakeError,
        Stack, ToolWear,
    },
};
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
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
fn spec(width: usize) -> Result<RecipeTakeSpec, String> {
    let start = if width == 2 { 36 } else { 4 };
    let mut slots = [None; 9];
    for (i, slot) in slots.iter_mut().enumerate().take(width * width) {
        *slot = Some(start + i);
    }
    Ok(RecipeTakeSpec {
        grid: GridSlots {
            width,
            height: width,
            slots,
        },
        items: items(),
        rules: RecipeRules::new(11, 19, 23).map_err(show)?,
    })
}
fn layout3() -> Result<InventoryLayout, String> {
    InventoryLayout::new(14, 0..4, 0..4)
        .and_then(|v| v.with_auxiliary_roles(4..13, 13))
        .map_err(show)
}
fn put(inventory: &mut Inventory, slot: usize, item: ItemId, count: u32) -> Result<(), String> {
    inventory
        .set_slot(slot, Some(Stack::new(item, count).map_err(show)?))
        .map_err(show)?;
    Ok(())
}
fn units(inventory: &Inventory, cursor: Option<Stack>) -> Result<(u64, u64), String> {
    let ids = items();
    let mut result = (0, 0);
    for stack in inventory.slots().iter().copied().chain([cursor]).flatten() {
        let (wood, stone) = match stack.item() {
            id if id == ids.log => (8, 0),
            id if id == ids.planks => (2, 0),
            id if id == ids.stick => (1, 0),
            id if id == ids.table || id == ids.wooden_pickaxe => (8, 0),
            id if id == ids.cobblestone => (0, 1),
            id if id == ids.stone_pickaxe => (2, 3),
            _ => return Err("unexpected fixture item".into()),
        };
        result.0 += wood * u64::from(stack.count());
        result.1 += stone * u64::from(stack.count());
    }
    Ok(result)
}

#[test]
fn player_result_to_cursor_is_atomic_replay_fenced_and_conserves_recipe_units() -> Result<(), String>
{
    let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
    put(&mut inventory, 39, items().log, 2)?;
    inventory
        .set_slot(
            1,
            Some(Stack::tool(
                items().stone_pickaxe,
                ToolWear::new(4, 19).map_err(show)?,
            )),
        )
        .map_err(show)?;
    let mut menu = InventorySession::new();
    let before = inventory.clone();
    let original_units = units(&inventory, None)?;
    let candidate = menu
        .prepare_recipe_take(
            &mut inventory,
            InventoryLayout::player_custody(),
            0,
            spec(2)?,
            41,
        )
        .map_err(show)?;
    assert_eq!(candidate.matched().recipe, Recipe::Planks);
    assert_eq!(
        candidate.cursor(),
        Some(Stack::new(items().planks, 4).map_err(show)?)
    );
    assert_eq!(candidate.inventory().slots()[39].map(Stack::count), Some(1));
    assert_eq!(candidate.revision(), 1);
    drop(candidate); // Complete response encoding/admission can refuse here.
    assert_eq!(inventory, before);
    assert_eq!(menu, InventorySession::new());
    menu.prepare_recipe_take(
        &mut inventory,
        InventoryLayout::player_custody(),
        0,
        spec(2)?,
        41,
    )
    .map_err(show)?
    .commit();
    let committed = (inventory.clone(), menu.clone());
    assert!(matches!(
        menu.prepare_recipe_take(
            &mut inventory,
            InventoryLayout::player_custody(),
            0,
            spec(2)?,
            41
        ),
        Err(RecipeTakeError::Transaction(_))
    ));
    assert_eq!((inventory.clone(), menu.clone()), committed);
    menu.prepare_recipe_take(
        &mut inventory,
        InventoryLayout::player_custody(),
        1,
        spec(2)?,
        41,
    )
    .map_err(show)?
    .commit();
    assert_eq!(menu.cursor().map(Stack::count), Some(8));
    assert_eq!(inventory.slots()[39], None);
    assert_eq!(units(&inventory, menu.cursor())?, original_units);
    assert_eq!(inventory.slots()[1], before.slots()[1]);
    menu.prepare(
        &mut inventory,
        InventoryLayout::player_custody(),
        2,
        InventoryAction::Close,
        41,
    )
    .map_err(show)?
    .commit();
    assert_eq!(menu.cursor(), None);
    assert_eq!(inventory.slots()[0].map(Stack::count), Some(8));
    assert_eq!(units(&inventory, menu.cursor())?, original_units);
    assert_eq!(menu.revision(), 3);
    Ok(())
}

#[test]
fn complete_cursor_output_capacity_and_crafting_role_checks_precede_any_debit() -> Result<(), String>
{
    for (cursor, expected) in [
        (
            Some(Stack::new(items().planks, 61).map_err(show)?),
            RecipeTakeError::OutputCapacity,
        ),
        (
            Some(Stack::new(items().stick, 1).map_err(show)?),
            RecipeTakeError::CursorItem,
        ),
    ] {
        let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
        put(&mut inventory, 36, items().log, 1)?;
        let mut menu = InventorySession::with_cursor(cursor);
        let before = (inventory.clone(), menu.clone());
        assert_eq!(
            menu.prepare_recipe_take(
                &mut inventory,
                InventoryLayout::player_custody(),
                0,
                spec(2)?,
                41
            )
            .err(),
            Some(expected)
        );
        assert_eq!((inventory, menu), before);
    }
    let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
    put(&mut inventory, 36, items().log, 1)?;
    let mut menu =
        InventorySession::with_cursor(Some(Stack::new(items().planks, 60).map_err(show)?));
    menu.prepare_recipe_take(
        &mut inventory,
        InventoryLayout::player_custody(),
        0,
        spec(2)?,
        41,
    )
    .map_err(show)?
    .commit();
    assert_eq!(menu.cursor().map(Stack::count), Some(64));
    assert_eq!(inventory.slots()[36], None);
    let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
    put(&mut inventory, 0, items().log, 1)?;
    let mut menu = InventorySession::new();
    let before = (inventory.clone(), menu.clone());
    let mut ordinary = spec(2)?;
    ordinary.grid.slots = [
        Some(0),
        Some(1),
        Some(2),
        Some(3),
        None,
        None,
        None,
        None,
        None,
    ];
    assert!(matches!(
        menu.prepare_recipe_take(
            &mut inventory,
            InventoryLayout::player_custody(),
            0,
            ordinary,
            41
        ),
        Err(RecipeTakeError::GridRole)
    ));
    let mut duplicate = spec(2)?;
    duplicate.grid.slots[1] = duplicate.grid.slots[0];
    assert!(matches!(
        menu.prepare_recipe_take(
            &mut inventory,
            InventoryLayout::player_custody(),
            0,
            duplicate,
            41
        ),
        Err(RecipeTakeError::Recipe(CraftError::Grid))
    ));
    assert!(
        menu.prepare_recipe_take(
            &mut inventory,
            InventoryLayout::player_custody(),
            0,
            spec(2)?,
            40
        )
        .is_err()
    );
    assert_eq!((inventory, menu), before);
    let mut tiny = Inventory::new(41, 41, 2).map_err(show)?;
    put(&mut tiny, 36, items().log, 1)?;
    let before = tiny.clone();
    assert!(matches!(
        menu_for_tiny(&mut tiny)?,
        RecipeTakeError::OutputCapacity
    ));
    assert_eq!(tiny, before);
    Ok(())
}
fn menu_for_tiny(inventory: &mut Inventory) -> Result<RecipeTakeError, String> {
    let mut menu = InventorySession::new();
    match menu.prepare_recipe_take(
        inventory,
        InventoryLayout::player_custody(),
        0,
        spec(2)?,
        41,
    ) {
        Err(error) => Ok(error),
        Ok(_) => Err("oversized cursor output admitted".into()),
    }
}

#[test]
fn invalid_extra_and_unmapped_inputs_cannot_be_ignored_to_obtain_a_result() -> Result<(), String> {
    let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
    put(&mut inventory, 36, items().log, 1)?;
    put(&mut inventory, 37, items().stick, 1)?;
    let mut menu = InventorySession::new();
    let before = (inventory.clone(), menu.clone());
    assert!(matches!(
        menu.prepare_recipe_take(
            &mut inventory,
            InventoryLayout::player_custody(),
            0,
            spec(2)?,
            41
        ),
        Err(RecipeTakeError::Recipe(CraftError::NoRecipe))
    ));
    assert_eq!((inventory, menu), before);

    // A server mapping cannot silently hide owned inputs outside its grid.
    let mut inventory = Inventory::new(14, 14, 64).map_err(show)?;
    put(&mut inventory, 4, items().log, 1)?;
    put(&mut inventory, 12, items().stick, 1)?;
    let mut menu = InventorySession::new();
    let before = (inventory.clone(), menu.clone());
    let mut partial = spec(2)?;
    partial.grid.slots[..4].copy_from_slice(&[Some(4), Some(5), Some(6), Some(7)]);
    assert!(matches!(
        menu.prepare_recipe_take(&mut inventory, layout3()?, 0, partial, 14),
        Err(RecipeTakeError::UnmappedInput)
    ));
    assert_eq!((inventory.clone(), menu.clone()), before);
    partial.items.planks = partial.items.log;
    inventory.set_slot(12, None).map_err(show)?;
    let before = (inventory.clone(), menu.clone());
    assert!(matches!(
        menu.prepare_recipe_take(&mut inventory, layout3()?, 0, partial, 14),
        Err(RecipeTakeError::Recipe(CraftError::Catalogue))
    ));
    assert_eq!((inventory, menu), before);
    Ok(())
}

#[test]
fn translated_recipes_and_parametric_tools_consume_exact_cells_without_stacking_tools()
-> Result<(), String> {
    for (recipe, slots, item, expected_count, expected_wear) in [
        (Recipe::Sticks, vec![5, 8], items().planks, 4, None),
        (Recipe::Table, vec![8, 9, 11, 12], items().planks, 1, None),
        (
            Recipe::WoodenPickaxe,
            vec![4, 5, 6],
            items().planks,
            1,
            Some(11),
        ),
        (
            Recipe::StonePickaxe,
            vec![4, 5, 6],
            items().cobblestone,
            1,
            Some(19),
        ),
    ] {
        let mut inventory = Inventory::new(14, 14, 64).map_err(show)?;
        for &slot in &slots {
            put(&mut inventory, slot, item, 2)?;
        }
        if expected_wear.is_some() {
            for slot in [8, 11] {
                put(&mut inventory, slot, items().stick, 2)?;
            }
        }
        let mut menu = InventorySession::new();
        let before = inventory.clone();
        let original = units(&inventory, None)?;
        let candidate = menu
            .prepare_recipe_take(&mut inventory, layout3()?, 0, spec(3)?, 14)
            .map_err(show)?;
        assert_eq!(candidate.matched().recipe, recipe);
        assert_eq!(candidate.cursor().map(Stack::count), Some(expected_count));
        assert_eq!(
            candidate
                .cursor()
                .and_then(Stack::wear)
                .map(ToolWear::maximum),
            expected_wear
        );
        assert_eq!(units(candidate.inventory(), candidate.cursor())?, original);
        candidate.commit();
        for index in 0..14 {
            if let Some(stack) = before.slots()[index] {
                assert_eq!(
                    inventory.slots()[index].map(Stack::count),
                    Some(stack.count() - 1)
                );
            }
        }
        if expected_wear.is_some() {
            let before = (inventory.clone(), menu.clone());
            assert!(matches!(
                menu.prepare_recipe_take(&mut inventory, layout3()?, 1, spec(3)?, 14),
                Err(RecipeTakeError::OutputCapacity)
            ));
            assert_eq!((inventory, menu), before);
        }
    }
    assert!(RecipeRules::new(0, 19, 23).is_err());
    assert!(RecipeRules::new(11, 24, 23).is_err());
    assert!(RecipeRules::new(11, 19, 0).is_err());
    Ok(())
}

#[test]
fn full_storage_close_and_restored_menu_keep_crafted_cursor_accessible_without_duplication()
-> Result<(), String> {
    let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
    for slot in 0..36 {
        put(&mut inventory, slot, items().stick, 64)?;
    }
    put(&mut inventory, 36, items().log, 1)?;
    let original = units(&inventory, None)?;
    let mut menu = InventorySession::new();
    menu.prepare_recipe_take(
        &mut inventory,
        InventoryLayout::player_custody(),
        0,
        spec(2)?,
        41,
    )
    .map_err(show)?
    .commit();
    let before = (inventory.clone(), menu.clone());
    assert!(
        menu.prepare(
            &mut inventory,
            InventoryLayout::player_custody(),
            1,
            InventoryAction::Close,
            41
        )
        .is_err()
    );
    assert_eq!((inventory.clone(), menu.clone()), before);
    // Typed restoration only: native disk/profile admission is a later gate.
    let (mut inventory, mut menu) = before;
    assert!(
        menu.prepare_recipe_take(
            &mut inventory,
            InventoryLayout::player_custody(),
            0,
            spec(2)?,
            41
        )
        .is_err()
    );
    menu.prepare(
        &mut inventory,
        InventoryLayout::player_custody(),
        1,
        InventoryAction::SwapOffhand { slot: 0 },
        41,
    )
    .map_err(show)?
    .commit();
    menu.prepare(
        &mut inventory,
        InventoryLayout::player_custody(),
        2,
        InventoryAction::Close,
        41,
    )
    .map_err(show)?
    .commit();
    assert_eq!(menu.cursor(), None);
    assert_eq!(
        inventory.slots()[0].map(|s| (s.item(), s.count())),
        Some((items().planks, 4))
    );
    assert_eq!(
        inventory.slots()[40].map(|s| (s.item(), s.count())),
        Some((items().stick, 64))
    );
    assert_eq!(units(&inventory, menu.cursor())?, original);
    Ok(())
}
