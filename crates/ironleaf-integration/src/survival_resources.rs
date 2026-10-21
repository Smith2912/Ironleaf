//! Original finite wood/stone accounting for the explicit survival policy.
//! Opaque identities and caller rules confer no native registry or save authority.
use crate::edit_owner::ChunkEditor;
use ironleaf_model::BlockState;
use ironleaf_sim::{
    crafting::{Recipe, RecipeRules, SurvivalItems},
    crafting_grid::OwnedTableInputs,
    ground_items::GroundItem,
    inventory::{Inventory, Stack},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurvivalResourceError {
    Profile,
    Shape,
    Item,
    Wear,
    Overflow,
    World,
    MaterialBudget,
    WearBudget,
    Revision,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MaterialUnits {
    pub wood: u64,
    pub stone: u64,
}
impl MaterialUnits {
    fn add(self, other: Self) -> Result<Self, SurvivalResourceError> {
        Ok(Self {
            wood: self
                .wood
                .checked_add(other.wood)
                .ok_or(SurvivalResourceError::Overflow)?,
            stone: self
                .stone
                .checked_add(other.stone)
                .ok_or(SurvivalResourceError::Overflow)?,
        })
    }
    fn times(self, count: u64) -> Result<Self, SurvivalResourceError> {
        Ok(Self {
            wood: self
                .wood
                .checked_mul(count)
                .ok_or(SurvivalResourceError::Overflow)?,
            stone: self
                .stone
                .checked_mul(count)
                .ok_or(SurvivalResourceError::Overflow)?,
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurvivalResourceProfile {
    items: SurvivalItems,
    // air, log, stone, cobblestone, planks, table; all internal opaque IDs.
    states: [BlockState; 6],
    rules: RecipeRules,
    stack_limit: u32,
    protected_solids: [Option<BlockState>; 8],
}
impl SurvivalResourceProfile {
    pub fn new(
        items: SurvivalItems,
        states: [BlockState; 6],
        rules: RecipeRules,
        stack_limit: u32,
    ) -> Result<Self, SurvivalResourceError> {
        items
            .validate()
            .map_err(|_| SurvivalResourceError::Profile)?;
        if !(4..=64).contains(&stack_limit)
            || states
                .iter()
                .enumerate()
                .any(|(i, state)| states[..i].contains(state))
        {
            return Err(SurvivalResourceError::Profile);
        }
        Ok(Self {
            items,
            states,
            rules,
            stack_limit,
            protected_solids: [None; 8],
        })
    }
    /// Explicit immutable support/collision facts, excluded from the resource
    /// budget and never harvestable through this finite progression policy.
    pub fn with_protected_solid(
        mut self,
        state: BlockState,
    ) -> Result<Self, SurvivalResourceError> {
        if self.states.contains(&state) || self.protected_solids.contains(&Some(state)) {
            return Err(SurvivalResourceError::Profile);
        }
        let slot = self
            .protected_solids
            .iter_mut()
            .find(|slot| slot.is_none())
            .ok_or(SurvivalResourceError::Profile)?;
        *slot = Some(state);
        Ok(self)
    }
    pub fn solid(self, state: BlockState) -> bool {
        (self.states[1..].contains(&state) || self.protected_solids.contains(&Some(state)))
            && state != self.states[0]
    }
    pub fn items(self) -> SurvivalItems {
        self.items
    }
    pub fn rules(self) -> RecipeRules {
        self.rules
    }
    pub fn states(self) -> [BlockState; 6] {
        self.states
    }
    pub fn stack_limit(self) -> u32 {
        self.stack_limit
    }
    pub fn protected_solids(self) -> [Option<BlockState>; 8] {
        self.protected_solids
    }
    pub fn stack_units(self, stack: Stack) -> Result<MaterialUnits, SurvivalResourceError> {
        let i = self.items;
        let (units, wear) = if stack.item() == i.log {
            (MaterialUnits { wood: 8, stone: 0 }, None)
        } else if stack.item() == i.planks {
            (MaterialUnits { wood: 2, stone: 0 }, None)
        } else if stack.item() == i.stick {
            (MaterialUnits { wood: 1, stone: 0 }, None)
        } else if stack.item() == i.table {
            (MaterialUnits { wood: 8, stone: 0 }, None)
        } else if stack.item() == i.cobblestone {
            (MaterialUnits { wood: 0, stone: 1 }, None)
        } else if stack.item() == i.wooden_pickaxe {
            (
                MaterialUnits { wood: 8, stone: 0 },
                Some(self.rules.wooden_durability()),
            )
        } else if stack.item() == i.stone_pickaxe {
            (
                MaterialUnits { wood: 2, stone: 3 },
                Some(self.rules.stone_durability()),
            )
        } else {
            return Err(SurvivalResourceError::Item);
        };
        match (wear, stack.wear()) {
            (None, None) if stack.count() <= self.stack_limit => {}
            (Some(maximum), Some(actual)) if stack.count() == 1 && actual.maximum() == maximum => {}
            _ => return Err(SurvivalResourceError::Wear),
        }
        units.times(u64::from(stack.count()))
    }
    pub fn block_units(self, state: BlockState) -> MaterialUnits {
        if state == self.states[1] || state == self.states[5] {
            MaterialUnits { wood: 8, stone: 0 }
        } else if state == self.states[4] {
            MaterialUnits { wood: 2, stone: 0 }
        } else if state == self.states[2] || state == self.states[3] {
            MaterialUnits { wood: 0, stone: 1 }
        } else {
            MaterialUnits::default()
        }
    }
    pub fn placement(self, stack: Stack) -> Option<BlockState> {
        self.stack_units(stack).ok()?;
        if stack.wear().is_some() {
            return None;
        }
        [
            (self.items.log, self.states[1]),
            (self.items.cobblestone, self.states[3]),
            (self.items.planks, self.states[4]),
            (self.items.table, self.states[5]),
        ]
        .into_iter()
        .find_map(|(id, state)| (id == stack.item()).then_some(state))
    }
}
pub struct SurvivalResourceView<'a> {
    pub editor: &'a ChunkEditor,
    pub inventory: &'a Inventory,
    pub cursor: Option<Stack>,
    pub table: &'a OwnedTableInputs,
    pub ground: &'a [GroundItem],
}
fn actual(
    profile: SurvivalResourceProfile,
    view: SurvivalResourceView<'_>,
) -> Result<(MaterialUnits, [ToolActual; 2]), SurvivalResourceError> {
    if view.editor.default_state() != profile.states[0]
        || view.inventory.slots().len() != 41
        || view.inventory.max_count() != profile.stack_limit
        || view.ground.len() > 256
    {
        return Err(SurvivalResourceError::Shape);
    }
    let mut units = MaterialUnits::default();
    for state in profile.states[1..].iter().copied() {
        let count = view
            .editor
            .count_state_entries(state, 4096)
            .map_err(|_| SurvivalResourceError::World)?;
        units = units.add(profile.block_units(state).times(count as u64)?)?;
    }
    let mut tools = [ToolActual::default(); 2];
    for stack in view
        .inventory
        .slots()
        .iter()
        .copied()
        .chain([view.cursor])
        .chain(view.table.cells().iter().copied())
        .chain(view.ground.iter().map(|v| Some(v.stack)))
        .flatten()
    {
        units = units.add(profile.stack_units(stack)?)?;
        if let Some(wear) = stack.wear() {
            let index = usize::from(stack.item() == profile.items.stone_pickaxe);
            tools[index].count = tools[index]
                .count
                .checked_add(1)
                .ok_or(SurvivalResourceError::Overflow)?;
            tools[index].remaining = tools[index]
                .remaining
                .checked_add(u64::from(wear.maximum() - wear.damage()))
                .ok_or(SurvivalResourceError::Overflow)?;
        }
    }
    if view
        .ground
        .iter()
        .any(|v| ironleaf_world::chunk_position(v.position) != view.editor.position())
    {
        return Err(SurvivalResourceError::Shape);
    }
    Ok((units, tools))
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct ToolActual {
    count: u64,
    remaining: u64,
}
/// Per-type counters: index 0 wooden pickaxe, index 1 stone pickaxe. Remaining
/// custody is recomputed across every owned cell and compared independently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ToolBudget {
    pub issued: u64,
    pub broken: u64,
    pub issued_wear: u64,
    pub spent_wear: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurvivalResourceSnapshot {
    pub profile: SurvivalResourceProfile,
    pub revision: u64,
    pub source: MaterialUnits,
    pub destroyed: MaterialUnits,
    pub tools: [ToolBudget; 2],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SurvivalResourceEffect {
    Conserve,
    Craft(Recipe),
    Harvest {
        lost: MaterialUnits,
        tool_use: Option<(usize, u32, bool)>,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurvivalResources {
    snapshot: SurvivalResourceSnapshot,
}
impl SurvivalResources {
    /// Trusted fresh source capture; not a refill/resume path or item grant.
    pub(crate) fn fresh(
        profile: SurvivalResourceProfile,
        view: SurvivalResourceView<'_>,
    ) -> Result<Self, SurvivalResourceError> {
        let (source, actual_tools) = actual(profile, view)?;
        // Fresh progression is item-empty; admitting pre-existing tools here
        // would erase their wear history. Restoration has its own exact path.
        if actual_tools.iter().any(|tool| tool.count != 0) {
            return Err(SurvivalResourceError::WearBudget);
        }
        Ok(Self {
            snapshot: SurvivalResourceSnapshot {
                profile,
                revision: 0,
                source,
                destroyed: MaterialUnits::default(),
                tools: [ToolBudget::default(); 2],
            },
        })
    }
    pub fn snapshot(self) -> SurvivalResourceSnapshot {
        self.snapshot
    }
    pub fn restore(
        snapshot: SurvivalResourceSnapshot,
        view: SurvivalResourceView<'_>,
    ) -> Result<Self, SurvivalResourceError> {
        let result = Self { snapshot };
        result.validate(view)?;
        Ok(result)
    }
    pub fn validate(self, view: SurvivalResourceView<'_>) -> Result<(), SurvivalResourceError> {
        let (units, actual_tools) = actual(self.snapshot.profile, view)?;
        if units.add(self.snapshot.destroyed)? != self.snapshot.source {
            return Err(SurvivalResourceError::MaterialBudget);
        }
        for (index, actual) in actual_tools.iter().enumerate() {
            let saved = self.snapshot.tools[index];
            let maximum = if index == 0 {
                self.snapshot.profile.rules.wooden_durability()
            } else {
                self.snapshot.profile.rules.stone_durability()
            };
            if actual.count.checked_add(saved.broken) != Some(saved.issued)
                || actual.remaining.checked_add(saved.spent_wear) != Some(saved.issued_wear)
                || saved.issued.checked_mul(u64::from(maximum)) != Some(saved.issued_wear)
            {
                return Err(SurvivalResourceError::WearBudget);
            }
        }
        Ok(())
    }
    pub(crate) fn transition(
        self,
        expected: u64,
        effect: SurvivalResourceEffect,
        view: SurvivalResourceView<'_>,
    ) -> Result<Self, SurvivalResourceError> {
        if expected != self.snapshot.revision {
            return Err(SurvivalResourceError::Revision);
        }
        let mut next = self.snapshot;
        next.revision = next
            .revision
            .checked_add(1)
            .ok_or(SurvivalResourceError::Overflow)?;
        match effect {
            SurvivalResourceEffect::Conserve => {}
            SurvivalResourceEffect::Craft(recipe) => {
                let tool = match recipe {
                    Recipe::WoodenPickaxe => Some((0, next.profile.rules.wooden_durability())),
                    Recipe::StonePickaxe => Some((1, next.profile.rules.stone_durability())),
                    _ => None,
                };
                if let Some((index, issued)) = tool {
                    next.tools[index].issued = next.tools[index]
                        .issued
                        .checked_add(1)
                        .ok_or(SurvivalResourceError::Overflow)?;
                    next.tools[index].issued_wear = next.tools[index]
                        .issued_wear
                        .checked_add(u64::from(issued))
                        .ok_or(SurvivalResourceError::Overflow)?;
                }
            }
            SurvivalResourceEffect::Harvest { lost, tool_use } => {
                next.destroyed = next.destroyed.add(lost)?;
                if let Some((index, spent, broke)) = tool_use {
                    let tool = next
                        .tools
                        .get_mut(index)
                        .ok_or(SurvivalResourceError::WearBudget)?;
                    tool.spent_wear = tool
                        .spent_wear
                        .checked_add(u64::from(spent))
                        .ok_or(SurvivalResourceError::Overflow)?;
                    tool.broken = tool
                        .broken
                        .checked_add(u64::from(broke))
                        .ok_or(SurvivalResourceError::Overflow)?;
                }
            }
        }
        Self::restore(next, view)
    }
}
