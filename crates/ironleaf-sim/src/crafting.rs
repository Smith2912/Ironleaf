//! Original finite survival recipes over opaque internal item identities.
//! Matching grants no network, table-reach or authenticated action authority.
use crate::inventory::{
    Inventory, InventoryError, InventorySession, InventoryTransactionError, ItemId,
    PreparedInventoryRevision, Stack, ToolWear,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurvivalItems {
    pub log: ItemId,
    pub planks: ItemId,
    pub stick: ItemId,
    pub table: ItemId,
    pub cobblestone: ItemId,
    pub wooden_pickaxe: ItemId,
    pub stone_pickaxe: ItemId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullSurvivalItems {
    pub log: ItemId,
    pub planks: ItemId,
    pub stick: ItemId,
    pub table: ItemId,
    pub cobblestone: ItemId,
    pub wooden_shovel: ItemId,
    pub wooden_pickaxe: ItemId,
    pub wooden_axe: ItemId,
    pub stone_shovel: ItemId,
    pub stone_pickaxe: ItemId,
    pub stone_axe: ItemId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullRecipe {
    Planks,
    Sticks,
    Table,
    WoodenShovel,
    WoodenPickaxe,
    WoodenAxe,
    StoneShovel,
    StonePickaxe,
    StoneAxe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchedFullRecipe {
    pub recipe: FullRecipe,
    pub output: Stack,
    pub consumed: [bool; 9],
    pub consumed_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recipe {
    Planks,
    Sticks,
    Table,
    WoodenPickaxe,
    StonePickaxe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CraftError {
    Catalogue,
    Rules,
    Grid,
    NoRecipe,
    OutputOverlap,
    OutputCapacity,
    Inventory(InventoryError),
    Revision(InventoryTransactionError),
}

/// Grid order is row-major. Inactive entries must be None. Every occupied cell
/// is checked, including cells outside the translated recipe bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grid {
    pub width: usize,
    pub height: usize,
    pub cells: [Option<Stack>; 9],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchedRecipe {
    pub recipe: Recipe,
    pub output: Stack,
    pub consumed: [bool; 9],
}

/// Trusted caller policy, not native registry/tool defaults. A caller-selected
/// finite ceiling is checked once; recipe matching cannot infer native values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecipeRules {
    wooden_durability: u32,
    stone_durability: u32,
}
impl RecipeRules {
    pub fn wooden_durability(self) -> u32 {
        self.wooden_durability
    }
    pub fn stone_durability(self) -> u32 {
        self.stone_durability
    }
    pub fn new(
        wooden_durability: u32,
        stone_durability: u32,
        maximum_durability: u32,
    ) -> Result<Self, CraftError> {
        if maximum_durability == 0
            || wooden_durability == 0
            || stone_durability == 0
            || wooden_durability > maximum_durability
            || stone_durability > maximum_durability
        {
            return Err(CraftError::Rules);
        }
        Ok(Self {
            wooden_durability,
            stone_durability,
        })
    }
}

fn validate_unique_ids(ids: &[ItemId]) -> Result<(), CraftError> {
    for (index, id) in ids.iter().enumerate() {
        if ids[..index].contains(id) {
            return Err(CraftError::Catalogue);
        }
    }
    Ok(())
}

struct GridInspection {
    grid: Grid,
    min_x: usize,
    min_y: usize,
    width: usize,
    height: usize,
    occupied: Vec<usize>,
}

impl GridInspection {
    fn inspect(grid: Grid) -> Result<Self, CraftError> {
        if !matches!((grid.width, grid.height), (2, 2) | (3, 3))
            || grid.cells[grid.width * grid.height..]
                .iter()
                .any(Option::is_some)
        {
            return Err(CraftError::Grid);
        }
        let occupied: Vec<usize> = grid.cells[..grid.width * grid.height]
            .iter()
            .enumerate()
            .filter_map(|(i, cell)| cell.map(|_| i))
            .collect();
        let Some(&first) = occupied.first() else {
            return Err(CraftError::NoRecipe);
        };
        let mut min_x = first % grid.width;
        let mut max_x = min_x;
        let mut min_y = first / grid.width;
        let mut max_y = min_y;
        for &i in &occupied {
            min_x = min_x.min(i % grid.width);
            max_x = max_x.max(i % grid.width);
            min_y = min_y.min(i / grid.width);
            max_y = max_y.max(i / grid.width);
        }
        Ok(Self {
            grid,
            min_x,
            min_y,
            width: max_x - min_x + 1,
            height: max_y - min_y + 1,
            occupied,
        })
    }

    fn at(&self, x: usize, y: usize) -> Option<Stack> {
        self.grid.cells[(self.min_y + y) * self.grid.width + self.min_x + x]
    }

    fn is_intact(&self, x: usize, y: usize, id: ItemId) -> bool {
        is_intact_cell(self.at(x, y), id)
    }

    fn consumed_mask(&self) -> [bool; 9] {
        let mut consumed = [false; 9];
        for &index in &self.occupied {
            consumed[index] = true;
        }
        consumed
    }
}

fn is_intact_cell(cell: Option<Stack>, id: ItemId) -> bool {
    cell.is_some_and(|s| s.item() == id && s.wear().is_none())
}

impl SurvivalItems {
    pub fn validate(self) -> Result<Self, CraftError> {
        validate_unique_ids(&[
            self.log,
            self.planks,
            self.stick,
            self.table,
            self.cobblestone,
            self.wooden_pickaxe,
            self.stone_pickaxe,
        ])?;
        Ok(self)
    }

    pub fn match_grid(self, grid: Grid) -> Result<MatchedRecipe, CraftError> {
        // Retained offline-core requirements only; native adapters must supply
        // their own reviewed bindings through match_grid_with_rules.
        self.match_grid_with_rules(
            grid,
            RecipeRules {
                wooden_durability: 59,
                stone_durability: 131,
            },
        )
    }
    pub fn match_grid_with_rules(
        self,
        grid: Grid,
        rules: RecipeRules,
    ) -> Result<MatchedRecipe, CraftError> {
        self.validate()?;
        let inspected = GridInspection::inspect(grid)?;
        let (recipe, output) =
            if inspected.occupied.len() == 1 && inspected.is_intact(0, 0, self.log) {
                (
                    Recipe::Planks,
                    Stack::new(self.planks, 4).map_err(CraftError::Inventory)?,
                )
            } else if inspected.width == 1
                && inspected.height == 2
                && inspected.occupied.len() == 2
                && inspected.is_intact(0, 0, self.planks)
                && inspected.is_intact(0, 1, self.planks)
            {
                (
                    Recipe::Sticks,
                    Stack::new(self.stick, 4).map_err(CraftError::Inventory)?,
                )
            } else if inspected.width == 2
                && inspected.height == 2
                && inspected.occupied.len() == 4
                && inspected
                    .occupied
                    .iter()
                    .all(|&i| is_intact_cell(inspected.grid.cells[i], self.planks))
            {
                (
                    Recipe::Table,
                    Stack::new(self.table, 1).map_err(CraftError::Inventory)?,
                )
            } else if inspected.width == 3
                && inspected.height == 3
                && inspected.occupied.len() == 5
                && inspected.is_intact(1, 1, self.stick)
                && inspected.is_intact(1, 2, self.stick)
            {
                let material = if (0..3).all(|x| inspected.is_intact(x, 0, self.planks)) {
                    Some((
                        Recipe::WoodenPickaxe,
                        self.wooden_pickaxe,
                        rules.wooden_durability,
                    ))
                } else if (0..3).all(|x| inspected.is_intact(x, 0, self.cobblestone)) {
                    Some((
                        Recipe::StonePickaxe,
                        self.stone_pickaxe,
                        rules.stone_durability,
                    ))
                } else {
                    None
                };
                let Some((recipe, item, maximum)) = material else {
                    return Err(CraftError::NoRecipe);
                };
                (
                    recipe,
                    Stack::tool(
                        item,
                        ToolWear::new(0, maximum).map_err(CraftError::Inventory)?,
                    ),
                )
            } else {
                return Err(CraftError::NoRecipe);
            };
        Ok(MatchedRecipe {
            recipe,
            output,
            consumed: inspected.consumed_mask(),
        })
    }
}

impl FullSurvivalItems {
    /// Verifies that all 11 full survival catalogue item IDs are distinct.
    pub fn validate(self) -> Result<Self, CraftError> {
        validate_unique_ids(&[
            self.log,
            self.planks,
            self.stick,
            self.table,
            self.cobblestone,
            self.wooden_shovel,
            self.wooden_pickaxe,
            self.wooden_axe,
            self.stone_shovel,
            self.stone_pickaxe,
            self.stone_axe,
        ])?;
        Ok(self)
    }

    /// Matches a bounded 2x2 or 3x3 crafting grid against the 9 finite Plains recipes.
    pub fn match_grid_with_rules(
        self,
        grid: Grid,
        rules: RecipeRules,
    ) -> Result<MatchedFullRecipe, CraftError> {
        self.validate()?;
        let inspected = GridInspection::inspect(grid)?;
        if inspected
            .occupied
            .iter()
            .any(|&i| inspected.grid.cells[i].is_some_and(|s| s.wear().is_some()))
        {
            return Err(CraftError::NoRecipe);
        }
        let (recipe, output) =
            if inspected.occupied.len() == 1 && inspected.is_intact(0, 0, self.log) {
                (
                    FullRecipe::Planks,
                    Stack::new(self.planks, 4).map_err(CraftError::Inventory)?,
                )
            } else if inspected.width == 1
                && inspected.height == 2
                && inspected.occupied.len() == 2
                && inspected.is_intact(0, 0, self.planks)
                && inspected.is_intact(0, 1, self.planks)
            {
                (
                    FullRecipe::Sticks,
                    Stack::new(self.stick, 4).map_err(CraftError::Inventory)?,
                )
            } else if inspected.width == 2
                && inspected.height == 2
                && inspected.occupied.len() == 4
                && inspected
                    .occupied
                    .iter()
                    .all(|&i| is_intact_cell(inspected.grid.cells[i], self.planks))
            {
                (
                    FullRecipe::Table,
                    Stack::new(self.table, 1).map_err(CraftError::Inventory)?,
                )
            } else if let Some((recipe, item, maximum)) = self.match_tool(&inspected, rules) {
                (
                    recipe,
                    Stack::tool(
                        item,
                        ToolWear::new(0, maximum).map_err(CraftError::Inventory)?,
                    ),
                )
            } else {
                return Err(CraftError::NoRecipe);
            };
        Ok(MatchedFullRecipe {
            recipe,
            output,
            consumed: inspected.consumed_mask(),
            consumed_count: inspected.occupied.len() as u32,
        })
    }

    fn match_tool(
        self,
        inspected: &GridInspection,
        rules: RecipeRules,
    ) -> Option<(FullRecipe, ItemId, u32)> {
        let tiers = [
            (
                self.planks,
                rules.wooden_durability,
                self.wooden_shovel,
                FullRecipe::WoodenShovel,
                self.wooden_pickaxe,
                FullRecipe::WoodenPickaxe,
                self.wooden_axe,
                FullRecipe::WoodenAxe,
            ),
            (
                self.cobblestone,
                rules.stone_durability,
                self.stone_shovel,
                FullRecipe::StoneShovel,
                self.stone_pickaxe,
                FullRecipe::StonePickaxe,
                self.stone_axe,
                FullRecipe::StoneAxe,
            ),
        ];
        if inspected.width == 1
            && inspected.height == 3
            && inspected.occupied.len() == 3
            && inspected.is_intact(0, 1, self.stick)
            && inspected.is_intact(0, 2, self.stick)
        {
            for (mat, dur, shovel_id, shovel_recipe, _, _, _, _) in tiers {
                if inspected.is_intact(0, 0, mat) {
                    return Some((shovel_recipe, shovel_id, dur));
                }
            }
            return None;
        }
        if inspected.width == 3
            && inspected.height == 3
            && inspected.occupied.len() == 5
            && inspected.is_intact(1, 1, self.stick)
            && inspected.is_intact(1, 2, self.stick)
        {
            for (mat, dur, _, _, pickaxe_id, pickaxe_recipe, _, _) in tiers {
                if (0..3).all(|x| inspected.is_intact(x, 0, mat)) {
                    return Some((pickaxe_recipe, pickaxe_id, dur));
                }
            }
            return None;
        }
        if inspected.width == 2 && inspected.height == 3 && inspected.occupied.len() == 5 {
            for (mat, dur, _, _, _, _, axe_id, axe_recipe) in tiers {
                let left_facing = inspected.is_intact(0, 0, mat)
                    && inspected.is_intact(1, 0, mat)
                    && inspected.is_intact(0, 1, mat)
                    && inspected.is_intact(1, 1, self.stick)
                    && inspected.is_intact(1, 2, self.stick);
                let right_facing = inspected.is_intact(0, 0, mat)
                    && inspected.is_intact(1, 0, mat)
                    && inspected.is_intact(1, 1, mat)
                    && inspected.is_intact(0, 1, self.stick)
                    && inspected.is_intact(0, 2, self.stick);
                if left_facing || right_facing {
                    return Some((axe_recipe, axe_id, dur));
                }
            }
        }
        None
    }
}

/// A server-selected grid mapping; cells beyond width*height must be absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridSlots {
    pub width: usize,
    pub height: usize,
    pub slots: [Option<usize>; 9],
}

/// Server-selected recipe/grid/rule bindings, never a peer prediction or grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecipeTakeSpec {
    pub grid: GridSlots,
    pub items: SurvivalItems,
    pub rules: RecipeRules,
}
impl GridSlots {
    pub fn read(self, inventory: &Inventory) -> Result<Grid, CraftError> {
        if !matches!((self.width, self.height), (2, 2) | (3, 3)) {
            return Err(CraftError::Grid);
        }
        let count = self.width * self.height;
        if self.slots[count..].iter().any(Option::is_some) {
            return Err(CraftError::Grid);
        }
        let mut cells = [None; 9];
        for (i, cell) in cells.iter_mut().enumerate().take(count) {
            let slot = self.slots[i].ok_or(CraftError::Grid)?;
            if self.slots[..i].contains(&Some(slot)) {
                return Err(CraftError::Grid);
            }
            *cell = *inventory.slots().get(slot).ok_or(CraftError::Grid)?;
        }
        Ok(Grid {
            width: self.width,
            height: self.height,
            cells,
        })
    }
}

#[must_use = "encode/admit the complete output before committing, or discard unchanged"]
pub struct PreparedCraft<'a> {
    inventory: &'a mut Inventory,
    revision: PreparedInventoryRevision<'a>,
    candidate: Inventory,
    matched: MatchedRecipe,
}
impl PreparedCraft<'_> {
    pub fn inventory(&self) -> &Inventory {
        &self.candidate
    }
    pub fn matched(&self) -> MatchedRecipe {
        self.matched
    }
    pub fn revision(&self) -> u64 {
        self.revision.revision()
    }
    pub fn commit(self) -> MatchedRecipe {
        *self.inventory = self.candidate;
        self.revision.commit();
        self.matched
    }
}

/// Takes one recipe only, into one trusted storage destination. Full output
/// admission is all-or-nothing; no partial consumption or automatic item grant.
/// Host adapters must also validate actor revision, grid ownership and table use.
pub fn prepare_craft<'a>(
    inventory: &'a mut Inventory,
    menu: &'a mut InventorySession,
    expected_revision: u64,
    items: SurvivalItems,
    grid: GridSlots,
    destination: usize,
) -> Result<PreparedCraft<'a>, CraftError> {
    let matched = items.match_grid(grid.read(inventory)?)?;
    if grid.slots.contains(&Some(destination)) {
        return Err(CraftError::OutputOverlap);
    }
    let before = *inventory.slots().get(destination).ok_or(CraftError::Grid)?;
    let output = match before {
        Some(stack) if stack.same_item(matched.output) => matched
            .output
            .with_count(
                stack
                    .count()
                    .checked_add(matched.output.count())
                    .ok_or(CraftError::OutputCapacity)?,
            )
            .map_err(CraftError::Inventory)?,
        Some(_) => return Err(CraftError::OutputCapacity),
        None => matched.output,
    };
    // Bounded by existing inventory transaction policy, before private copying.
    if inventory.slots().len() > crate::inventory::MAXIMUM_TRANSACTION_SLOTS {
        return Err(CraftError::Grid);
    }
    let mut candidate = inventory.clone();
    candidate
        .set_slot(destination, Some(output))
        .map_err(CraftError::Inventory)?;
    for (i, consumed) in matched.consumed.iter().enumerate() {
        if !consumed {
            continue;
        }
        let slot = grid.slots[i].ok_or(CraftError::Grid)?;
        let stack = candidate.slots()[slot].ok_or(CraftError::Grid)?;
        let remainder = if stack.count() == 1 {
            None
        } else {
            Some(
                stack
                    .with_count(stack.count() - 1)
                    .map_err(CraftError::Inventory)?,
            )
        };
        candidate
            .set_slot(slot, remainder)
            .map_err(CraftError::Inventory)?;
    }
    let revision = menu
        .prepare_external_revision(expected_revision)
        .map_err(CraftError::Revision)?;
    Ok(PreparedCraft {
        inventory,
        revision,
        candidate,
        matched,
    })
}

/// Trusted durability bounds for wooden, stone, and iron extended survival tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtendedRecipeRules {
    wooden_durability: u32,
    stone_durability: u32,
    iron_durability: u32,
}

impl ExtendedRecipeRules {
    pub const fn wooden_durability(self) -> u32 {
        self.wooden_durability
    }

    pub const fn stone_durability(self) -> u32 {
        self.stone_durability
    }

    pub const fn iron_durability(self) -> u32 {
        self.iron_durability
    }

    pub fn new(
        wooden_durability: u32,
        stone_durability: u32,
        iron_durability: u32,
        maximum_durability: u32,
    ) -> Result<Self, CraftError> {
        if maximum_durability == 0
            || wooden_durability == 0
            || stone_durability == 0
            || iron_durability == 0
            || wooden_durability > maximum_durability
            || stone_durability > maximum_durability
            || iron_durability > maximum_durability
        {
            return Err(CraftError::Rules);
        }
        Ok(Self {
            wooden_durability,
            stone_durability,
            iron_durability,
        })
    }
}

/// Extended survival crafting catalogue covering birch/spruce logs, torches,
/// furnaces, chests, swords, and iron-tier tools over caller-selected item IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtendedSurvivalItems {
    pub log: ItemId,
    pub birch_log: ItemId,
    pub spruce_log: ItemId,
    pub planks: ItemId,
    pub stick: ItemId,
    pub table: ItemId,
    pub cobblestone: ItemId,
    pub coal: ItemId,
    pub charcoal: ItemId,
    pub iron_ingot: ItemId,
    pub torch: ItemId,
    pub furnace: ItemId,
    pub chest: ItemId,
    pub wooden_sword: ItemId,
    pub wooden_shovel: ItemId,
    pub wooden_pickaxe: ItemId,
    pub wooden_axe: ItemId,
    pub stone_sword: ItemId,
    pub stone_shovel: ItemId,
    pub stone_pickaxe: ItemId,
    pub stone_axe: ItemId,
    pub iron_sword: ItemId,
    pub iron_shovel: ItemId,
    pub iron_pickaxe: ItemId,
    pub iron_axe: ItemId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtendedRecipe {
    Planks,
    Sticks,
    Table,
    Torch,
    Furnace,
    Chest,
    WoodenSword,
    WoodenShovel,
    WoodenPickaxe,
    WoodenAxe,
    StoneSword,
    StoneShovel,
    StonePickaxe,
    StoneAxe,
    IronSword,
    IronShovel,
    IronPickaxe,
    IronAxe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchedExtendedRecipe {
    pub recipe: ExtendedRecipe,
    pub output: Stack,
    pub consumed: [bool; 9],
    pub consumed_count: u32,
}

impl ExtendedSurvivalItems {
    /// Verifies that all 25 extended survival catalogue item IDs are distinct.
    pub fn validate(self) -> Result<Self, CraftError> {
        validate_unique_ids(&[
            self.log,
            self.birch_log,
            self.spruce_log,
            self.planks,
            self.stick,
            self.table,
            self.cobblestone,
            self.coal,
            self.charcoal,
            self.iron_ingot,
            self.torch,
            self.furnace,
            self.chest,
            self.wooden_sword,
            self.wooden_shovel,
            self.wooden_pickaxe,
            self.wooden_axe,
            self.stone_sword,
            self.stone_shovel,
            self.stone_pickaxe,
            self.stone_axe,
            self.iron_sword,
            self.iron_shovel,
            self.iron_pickaxe,
            self.iron_axe,
        ])?;
        Ok(self)
    }

    fn is_log(self, item: ItemId) -> bool {
        item == self.log || item == self.birch_log || item == self.spruce_log
    }

    fn is_torch_fuel(self, item: ItemId) -> bool {
        item == self.coal || item == self.charcoal
    }

    /// Matches a 2x2 or 3x3 crafting grid with default stock durabilities (`59/131/250`).
    pub fn match_grid(self, grid: Grid) -> Result<MatchedExtendedRecipe, CraftError> {
        self.match_grid_with_rules(
            grid,
            ExtendedRecipeRules {
                wooden_durability: 59,
                stone_durability: 131,
                iron_durability: 250,
            },
        )
    }

    /// Matches a bounded 2x2 or 3x3 crafting grid against the extended survival recipes.
    pub fn match_grid_with_rules(
        self,
        grid: Grid,
        rules: ExtendedRecipeRules,
    ) -> Result<MatchedExtendedRecipe, CraftError> {
        self.validate()?;
        let inspected = GridInspection::inspect(grid)?;
        if inspected
            .occupied
            .iter()
            .any(|&i| inspected.grid.cells[i].is_some_and(|s| s.wear().is_some()))
        {
            return Err(CraftError::NoRecipe);
        }
        let (recipe, output) = if inspected.occupied.len() == 1
            && inspected.at(0, 0).is_some_and(|s| self.is_log(s.item()))
        {
            (
                ExtendedRecipe::Planks,
                Stack::new(self.planks, 4).map_err(CraftError::Inventory)?,
            )
        } else if inspected.width == 1
            && inspected.height == 2
            && inspected.occupied.len() == 2
            && inspected.is_intact(0, 0, self.planks)
            && inspected.is_intact(0, 1, self.planks)
        {
            (
                ExtendedRecipe::Sticks,
                Stack::new(self.stick, 4).map_err(CraftError::Inventory)?,
            )
        } else if inspected.width == 1
            && inspected.height == 2
            && inspected.occupied.len() == 2
            && inspected
                .at(0, 0)
                .is_some_and(|s| self.is_torch_fuel(s.item()))
            && inspected.is_intact(0, 1, self.stick)
        {
            (
                ExtendedRecipe::Torch,
                Stack::new(self.torch, 4).map_err(CraftError::Inventory)?,
            )
        } else if inspected.width == 2
            && inspected.height == 2
            && inspected.occupied.len() == 4
            && inspected
                .occupied
                .iter()
                .all(|&i| is_intact_cell(inspected.grid.cells[i], self.planks))
        {
            (
                ExtendedRecipe::Table,
                Stack::new(self.table, 1).map_err(CraftError::Inventory)?,
            )
        } else if inspected.width == 3
            && inspected.height == 3
            && inspected.occupied.len() == 8
            && inspected.at(1, 1).is_none()
            && inspected
                .occupied
                .iter()
                .all(|&i| is_intact_cell(inspected.grid.cells[i], self.cobblestone))
        {
            (
                ExtendedRecipe::Furnace,
                Stack::new(self.furnace, 1).map_err(CraftError::Inventory)?,
            )
        } else if inspected.width == 3
            && inspected.height == 3
            && inspected.occupied.len() == 8
            && inspected.at(1, 1).is_none()
            && inspected
                .occupied
                .iter()
                .all(|&i| is_intact_cell(inspected.grid.cells[i], self.planks))
        {
            (
                ExtendedRecipe::Chest,
                Stack::new(self.chest, 1).map_err(CraftError::Inventory)?,
            )
        } else if let Some((recipe, item, maximum)) = self.match_tool(&inspected, rules) {
            (
                recipe,
                Stack::tool(
                    item,
                    ToolWear::new(0, maximum).map_err(CraftError::Inventory)?,
                ),
            )
        } else {
            return Err(CraftError::NoRecipe);
        };
        Ok(MatchedExtendedRecipe {
            recipe,
            output,
            consumed: inspected.consumed_mask(),
            consumed_count: inspected.occupied.len() as u32,
        })
    }

    fn match_tool(
        self,
        inspected: &GridInspection,
        rules: ExtendedRecipeRules,
    ) -> Option<(ExtendedRecipe, ItemId, u32)> {
        let tiers = [
            (
                self.planks,
                rules.wooden_durability,
                self.wooden_sword,
                ExtendedRecipe::WoodenSword,
                self.wooden_shovel,
                ExtendedRecipe::WoodenShovel,
                self.wooden_pickaxe,
                ExtendedRecipe::WoodenPickaxe,
                self.wooden_axe,
                ExtendedRecipe::WoodenAxe,
            ),
            (
                self.cobblestone,
                rules.stone_durability,
                self.stone_sword,
                ExtendedRecipe::StoneSword,
                self.stone_shovel,
                ExtendedRecipe::StoneShovel,
                self.stone_pickaxe,
                ExtendedRecipe::StonePickaxe,
                self.stone_axe,
                ExtendedRecipe::StoneAxe,
            ),
            (
                self.iron_ingot,
                rules.iron_durability,
                self.iron_sword,
                ExtendedRecipe::IronSword,
                self.iron_shovel,
                ExtendedRecipe::IronShovel,
                self.iron_pickaxe,
                ExtendedRecipe::IronPickaxe,
                self.iron_axe,
                ExtendedRecipe::IronAxe,
            ),
        ];
        if inspected.width == 1 && inspected.height == 3 && inspected.occupied.len() == 3 {
            if inspected.is_intact(0, 1, self.stick) && inspected.is_intact(0, 2, self.stick) {
                for (mat, dur, _, _, shovel_id, shovel_recipe, _, _, _, _) in tiers {
                    if inspected.is_intact(0, 0, mat) {
                        return Some((shovel_recipe, shovel_id, dur));
                    }
                }
                return None;
            }
            if inspected.is_intact(0, 2, self.stick) {
                for (mat, dur, sword_id, sword_recipe, _, _, _, _, _, _) in tiers {
                    if inspected.is_intact(0, 0, mat) && inspected.is_intact(0, 1, mat) {
                        return Some((sword_recipe, sword_id, dur));
                    }
                }
                return None;
            }
            return None;
        }
        if inspected.width == 3
            && inspected.height == 3
            && inspected.occupied.len() == 5
            && inspected.is_intact(1, 1, self.stick)
            && inspected.is_intact(1, 2, self.stick)
        {
            for (mat, dur, _, _, _, _, pickaxe_id, pickaxe_recipe, _, _) in tiers {
                if (0..3).all(|x| inspected.is_intact(x, 0, mat)) {
                    return Some((pickaxe_recipe, pickaxe_id, dur));
                }
            }
            return None;
        }
        if inspected.width == 2 && inspected.height == 3 && inspected.occupied.len() == 5 {
            for (mat, dur, _, _, _, _, _, _, axe_id, axe_recipe) in tiers {
                let left_facing = inspected.is_intact(0, 0, mat)
                    && inspected.is_intact(1, 0, mat)
                    && inspected.is_intact(0, 1, mat)
                    && inspected.is_intact(1, 1, self.stick)
                    && inspected.is_intact(1, 2, self.stick);
                let right_facing = inspected.is_intact(0, 0, mat)
                    && inspected.is_intact(1, 0, mat)
                    && inspected.is_intact(1, 1, mat)
                    && inspected.is_intact(0, 1, self.stick)
                    && inspected.is_intact(0, 2, self.stick);
                if left_facing || right_facing {
                    return Some((axe_recipe, axe_id, dur));
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_items() -> FullSurvivalItems {
        FullSurvivalItems {
            log: ItemId(101),
            planks: ItemId(102),
            stick: ItemId(103),
            table: ItemId(104),
            cobblestone: ItemId(105),
            wooden_shovel: ItemId(106),
            wooden_pickaxe: ItemId(107),
            wooden_axe: ItemId(108),
            stone_shovel: ItemId(109),
            stone_pickaxe: ItemId(110),
            stone_axe: ItemId(111),
        }
    }

    fn show(value: impl core::fmt::Debug) -> String {
        format!("{value:?}")
    }

    fn rules() -> Result<RecipeRules, String> {
        RecipeRules::new(59, 131, 131).map_err(show)
    }

    fn intact(item: ItemId, count: u32) -> Result<Option<Stack>, String> {
        Ok(Some(Stack::new(item, count).map_err(show)?))
    }

    #[test]
    fn full_survival_catalogue_rejects_duplicate_ids() -> Result<(), String> {
        let items = full_items();
        assert_eq!(items.validate(), Ok(items));
        let dup = FullSurvivalItems {
            stone_axe: items.log,
            ..items
        };
        assert_eq!(dup.validate(), Err(CraftError::Catalogue));
        assert_eq!(
            dup.match_grid_with_rules(
                Grid {
                    width: 2,
                    height: 2,
                    cells: [None; 9],
                },
                rules()?,
            ),
            Err(CraftError::Catalogue)
        );
        Ok(())
    }

    #[test]
    fn full_survival_recipes_match_all_nine_patterns_and_translations() -> Result<(), String> {
        let items = full_items();
        let rules = rules()?;

        for size in [2_usize, 3] {
            for idx in 0..size * size {
                let mut grid = Grid {
                    width: size,
                    height: size,
                    cells: [None; 9],
                };
                grid.cells[idx] = intact(items.log, 3)?;
                let matched = items.match_grid_with_rules(grid, rules).map_err(show)?;
                assert_eq!(matched.recipe, FullRecipe::Planks);
                assert_eq!(matched.output, Stack::new(items.planks, 4).map_err(show)?);
                assert_eq!(matched.consumed_count, 1);
                assert!(matched.consumed[idx]);
                assert_eq!(matched.consumed.iter().filter(|c| **c).count(), 1);
            }

            for x in 0..size {
                for y in 0..size - 1 {
                    let mut grid = Grid {
                        width: size,
                        height: size,
                        cells: [None; 9],
                    };
                    grid.cells[y * size + x] = intact(items.planks, 2)?;
                    grid.cells[(y + 1) * size + x] = intact(items.planks, 1)?;
                    let matched = items.match_grid_with_rules(grid, rules).map_err(show)?;
                    assert_eq!(matched.recipe, FullRecipe::Sticks);
                    assert_eq!(matched.output, Stack::new(items.stick, 4).map_err(show)?);
                    assert_eq!(matched.consumed_count, 2);
                }
            }
        }

        for dx in 0..=1_usize {
            for dy in 0..=1_usize {
                let mut grid = Grid {
                    width: 3,
                    height: 3,
                    cells: [None; 9],
                };
                for rx in 0..2 {
                    for ry in 0..2 {
                        grid.cells[(dy + ry) * 3 + dx + rx] = intact(items.planks, 1)?;
                    }
                }
                let matched = items.match_grid_with_rules(grid, rules).map_err(show)?;
                assert_eq!(matched.recipe, FullRecipe::Table);
                assert_eq!(matched.output, Stack::new(items.table, 1).map_err(show)?);
                assert_eq!(matched.consumed_count, 4);
            }
        }
        let table_2x2 = Grid {
            width: 2,
            height: 2,
            cells: [
                intact(items.planks, 1)?,
                intact(items.planks, 1)?,
                intact(items.planks, 1)?,
                intact(items.planks, 1)?,
                None,
                None,
                None,
                None,
                None,
            ],
        };
        assert_eq!(
            items
                .match_grid_with_rules(table_2x2, rules)
                .map_err(show)?
                .recipe,
            FullRecipe::Table
        );

        for (mat, shovel_recipe, shovel_id, pick_recipe, pick_id, axe_recipe, axe_id, dur) in [
            (
                items.planks,
                FullRecipe::WoodenShovel,
                items.wooden_shovel,
                FullRecipe::WoodenPickaxe,
                items.wooden_pickaxe,
                FullRecipe::WoodenAxe,
                items.wooden_axe,
                59_u32,
            ),
            (
                items.cobblestone,
                FullRecipe::StoneShovel,
                items.stone_shovel,
                FullRecipe::StonePickaxe,
                items.stone_pickaxe,
                FullRecipe::StoneAxe,
                items.stone_axe,
                131_u32,
            ),
        ] {
            for col in 0..3 {
                let mut shovel = Grid {
                    width: 3,
                    height: 3,
                    cells: [None; 9],
                };
                shovel.cells[col] = intact(mat, 1)?;
                shovel.cells[3 + col] = intact(items.stick, 1)?;
                shovel.cells[6 + col] = intact(items.stick, 1)?;
                let matched = items.match_grid_with_rules(shovel, rules).map_err(show)?;
                assert_eq!(matched.recipe, shovel_recipe);
                assert_eq!(matched.output.item(), shovel_id);
                assert_eq!(matched.output.wear().map(ToolWear::maximum), Some(dur));
                assert_eq!(matched.consumed_count, 3);
            }

            let pick = Grid {
                width: 3,
                height: 3,
                cells: [
                    intact(mat, 1)?,
                    intact(mat, 1)?,
                    intact(mat, 1)?,
                    None,
                    intact(items.stick, 1)?,
                    None,
                    None,
                    intact(items.stick, 1)?,
                    None,
                ],
            };
            let matched = items.match_grid_with_rules(pick, rules).map_err(show)?;
            assert_eq!(matched.recipe, pick_recipe);
            assert_eq!(matched.output.item(), pick_id);
            assert_eq!(matched.output.wear().map(ToolWear::maximum), Some(dur));
            assert_eq!(matched.consumed_count, 5);

            for dx in 0..=1_usize {
                for right_facing in [false, true] {
                    let mut axe = Grid {
                        width: 3,
                        height: 3,
                        cells: [None; 9],
                    };
                    axe.cells[dx] = intact(mat, 1)?;
                    axe.cells[dx + 1] = intact(mat, 1)?;
                    if right_facing {
                        axe.cells[3 + dx + 1] = intact(mat, 1)?;
                        axe.cells[3 + dx] = intact(items.stick, 1)?;
                        axe.cells[6 + dx] = intact(items.stick, 1)?;
                    } else {
                        axe.cells[3 + dx] = intact(mat, 1)?;
                        axe.cells[3 + dx + 1] = intact(items.stick, 1)?;
                        axe.cells[6 + dx + 1] = intact(items.stick, 1)?;
                    }
                    let matched = items.match_grid_with_rules(axe, rules).map_err(show)?;
                    assert_eq!(matched.recipe, axe_recipe);
                    assert_eq!(matched.output.item(), axe_id);
                    assert_eq!(matched.output.wear().map(ToolWear::maximum), Some(dur));
                    assert_eq!(matched.consumed_count, 5);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn full_survival_recipes_reject_stray_cells_and_damaged_ingredients() -> Result<(), String> {
        let items = full_items();
        let rules = rules()?;

        let stray = Grid {
            width: 3,
            height: 3,
            cells: [
                intact(items.log, 1)?,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                intact(items.stick, 1)?,
            ],
        };
        assert_eq!(
            items.match_grid_with_rules(stray, rules),
            Err(CraftError::NoRecipe)
        );

        let damaged_log = Stack::tool(items.log, ToolWear::new(0, 10).map_err(show)?);
        let damaged_grid = Grid {
            width: 2,
            height: 2,
            cells: [
                Some(damaged_log),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            ],
        };
        assert_eq!(
            items.match_grid_with_rules(damaged_grid, rules),
            Err(CraftError::NoRecipe)
        );

        let mut damaged_shovel = Grid {
            width: 3,
            height: 3,
            cells: [None; 9],
        };
        damaged_shovel.cells[0] = intact(items.planks, 1)?;
        damaged_shovel.cells[3] =
            Some(Stack::tool(items.stick, ToolWear::new(0, 5).map_err(show)?));
        damaged_shovel.cells[6] = intact(items.stick, 1)?;
        assert_eq!(
            items.match_grid_with_rules(damaged_shovel, rules),
            Err(CraftError::NoRecipe)
        );
        Ok(())
    }
}

#[cfg(test)]
mod extended_tests {
    use super::*;

    fn ext_items() -> ExtendedSurvivalItems {
        ExtendedSurvivalItems {
            log: ItemId(201),
            birch_log: ItemId(202),
            spruce_log: ItemId(203),
            planks: ItemId(204),
            stick: ItemId(205),
            table: ItemId(206),
            cobblestone: ItemId(207),
            coal: ItemId(208),
            charcoal: ItemId(209),
            iron_ingot: ItemId(210),
            torch: ItemId(211),
            furnace: ItemId(212),
            chest: ItemId(213),
            wooden_sword: ItemId(214),
            wooden_shovel: ItemId(215),
            wooden_pickaxe: ItemId(216),
            wooden_axe: ItemId(217),
            stone_sword: ItemId(218),
            stone_shovel: ItemId(219),
            stone_pickaxe: ItemId(220),
            stone_axe: ItemId(221),
            iron_sword: ItemId(222),
            iron_shovel: ItemId(223),
            iron_pickaxe: ItemId(224),
            iron_axe: ItemId(225),
        }
    }

    fn show(value: impl core::fmt::Debug) -> String {
        format!("{value:?}")
    }

    fn intact(item: ItemId, count: u32) -> Result<Option<Stack>, String> {
        Ok(Some(Stack::new(item, count).map_err(show)?))
    }

    #[test]
    fn extended_recipes_cover_logs_torches_containers_swords_and_iron_tools() -> Result<(), String>
    {
        let items = ext_items();
        assert_eq!(items.validate(), Ok(items));
        let rules = ExtendedRecipeRules::new(59, 131, 250, 250).map_err(show)?;

        // Oak, birch, and spruce logs each craft 4 planks.
        for log in [items.log, items.birch_log, items.spruce_log] {
            let mut g = Grid {
                width: 2,
                height: 2,
                cells: [None; 9],
            };
            g.cells[3] = intact(log, 1)?;
            let matched = items.match_grid_with_rules(g, rules).map_err(show)?;
            assert_eq!(matched.recipe, ExtendedRecipe::Planks);
            assert_eq!(matched.output, Stack::new(items.planks, 4).map_err(show)?);
        }

        // Coal or charcoal over stick -> 4 torches in 2x2 and 3x3 grids.
        for fuel in [items.coal, items.charcoal] {
            for col in 0..2 {
                let mut g = Grid {
                    width: 2,
                    height: 2,
                    cells: [None; 9],
                };
                g.cells[col] = intact(fuel, 1)?;
                g.cells[2 + col] = intact(items.stick, 1)?;
                let matched = items.match_grid_with_rules(g, rules).map_err(show)?;
                assert_eq!(matched.recipe, ExtendedRecipe::Torch);
                assert_eq!(matched.output, Stack::new(items.torch, 4).map_err(show)?);
                assert_eq!(matched.consumed_count, 2);
            }
        }

        // Furnace (8 cobblestone ring) and Chest (8 planks ring).
        for (mat, recipe, out_item) in [
            (items.cobblestone, ExtendedRecipe::Furnace, items.furnace),
            (items.planks, ExtendedRecipe::Chest, items.chest),
        ] {
            let mut g = Grid {
                width: 3,
                height: 3,
                cells: [None; 9],
            };
            for idx in 0..9 {
                if idx != 4 {
                    g.cells[idx] = intact(mat, 1)?;
                }
            }
            let matched = items.match_grid_with_rules(g, rules).map_err(show)?;
            assert_eq!(matched.recipe, recipe);
            assert_eq!(matched.output, Stack::new(out_item, 1).map_err(show)?);
            assert_eq!(matched.consumed_count, 8);
        }

        // Swords (wood/stone/iron) across all 3 columns.
        for (mat, dur, sword_id, sword_recipe) in [
            (
                items.planks,
                59,
                items.wooden_sword,
                ExtendedRecipe::WoodenSword,
            ),
            (
                items.cobblestone,
                131,
                items.stone_sword,
                ExtendedRecipe::StoneSword,
            ),
            (
                items.iron_ingot,
                250,
                items.iron_sword,
                ExtendedRecipe::IronSword,
            ),
        ] {
            for col in 0..3 {
                let mut g = Grid {
                    width: 3,
                    height: 3,
                    cells: [None; 9],
                };
                g.cells[col] = intact(mat, 1)?;
                g.cells[3 + col] = intact(mat, 1)?;
                g.cells[6 + col] = intact(items.stick, 1)?;
                let matched = items.match_grid_with_rules(g, rules).map_err(show)?;
                assert_eq!(matched.recipe, sword_recipe);
                assert_eq!(matched.output.item(), sword_id);
                assert_eq!(matched.output.wear().map(ToolWear::maximum), Some(dur));
            }
        }

        // Iron shovel, pickaxe, and left/right axe.
        let mut iron_shovel = Grid {
            width: 3,
            height: 3,
            cells: [None; 9],
        };
        iron_shovel.cells[1] = intact(items.iron_ingot, 1)?;
        iron_shovel.cells[4] = intact(items.stick, 1)?;
        iron_shovel.cells[7] = intact(items.stick, 1)?;
        let m_shovel = items.match_grid(iron_shovel).map_err(show)?;
        assert_eq!(m_shovel.recipe, ExtendedRecipe::IronShovel);
        assert_eq!(m_shovel.output.item(), items.iron_shovel);
        assert_eq!(m_shovel.output.wear().map(ToolWear::maximum), Some(250));

        let iron_pick = Grid {
            width: 3,
            height: 3,
            cells: [
                intact(items.iron_ingot, 1)?,
                intact(items.iron_ingot, 1)?,
                intact(items.iron_ingot, 1)?,
                None,
                intact(items.stick, 1)?,
                None,
                None,
                intact(items.stick, 1)?,
                None,
            ],
        };
        let m_pick = items.match_grid(iron_pick).map_err(show)?;
        assert_eq!(m_pick.recipe, ExtendedRecipe::IronPickaxe);
        assert_eq!(m_pick.output.item(), items.iron_pickaxe);
        assert_eq!(m_pick.output.wear().map(ToolWear::maximum), Some(250));

        let iron_axe = Grid {
            width: 3,
            height: 3,
            cells: [
                intact(items.iron_ingot, 1)?,
                intact(items.iron_ingot, 1)?,
                None,
                intact(items.iron_ingot, 1)?,
                intact(items.stick, 1)?,
                None,
                None,
                intact(items.stick, 1)?,
                None,
            ],
        };
        let m_axe = items.match_grid(iron_axe).map_err(show)?;
        assert_eq!(m_axe.recipe, ExtendedRecipe::IronAxe);
        assert_eq!(m_axe.output.item(), items.iron_axe);
        assert_eq!(m_axe.output.wear().map(ToolWear::maximum), Some(250));
        Ok(())
    }
}
