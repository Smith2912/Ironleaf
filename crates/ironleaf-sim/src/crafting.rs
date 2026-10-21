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

impl SurvivalItems {
    pub fn validate(self) -> Result<Self, CraftError> {
        let ids = [
            self.log,
            self.planks,
            self.stick,
            self.table,
            self.cobblestone,
            self.wooden_pickaxe,
            self.stone_pickaxe,
        ];
        for (index, id) in ids.iter().enumerate() {
            if ids[..index].contains(id) {
                return Err(CraftError::Catalogue);
            }
        }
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
        let width = max_x - min_x + 1;
        let height = max_y - min_y + 1;
        let at = |x: usize, y: usize| grid.cells[(min_y + y) * grid.width + min_x + x];
        let is = |cell: Option<Stack>, id: ItemId| {
            cell.is_some_and(|s| s.item() == id && s.wear().is_none())
        };
        let (recipe, output) = if occupied.len() == 1 && is(at(0, 0), self.log) {
            (
                Recipe::Planks,
                Stack::new(self.planks, 4).map_err(CraftError::Inventory)?,
            )
        } else if width == 1
            && height == 2
            && occupied.len() == 2
            && is(at(0, 0), self.planks)
            && is(at(0, 1), self.planks)
        {
            (
                Recipe::Sticks,
                Stack::new(self.stick, 4).map_err(CraftError::Inventory)?,
            )
        } else if width == 2
            && height == 2
            && occupied.len() == 4
            && occupied.iter().all(|&i| is(grid.cells[i], self.planks))
        {
            (
                Recipe::Table,
                Stack::new(self.table, 1).map_err(CraftError::Inventory)?,
            )
        } else if width == 3
            && height == 3
            && occupied.len() == 5
            && is(at(1, 1), self.stick)
            && is(at(1, 2), self.stick)
        {
            let material = if (0..3).all(|x| is(at(x, 0), self.planks)) {
                Some((
                    Recipe::WoodenPickaxe,
                    self.wooden_pickaxe,
                    rules.wooden_durability,
                ))
            } else if (0..3).all(|x| is(at(x, 0), self.cobblestone)) {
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
        let mut consumed = [false; 9];
        for index in occupied {
            consumed[index] = true;
        }
        Ok(MatchedRecipe {
            recipe,
            output,
            consumed,
        })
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
