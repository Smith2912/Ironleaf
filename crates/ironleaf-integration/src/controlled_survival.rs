//! Original offline controlled-survival compositor. Authentication, native menu
//! packets and durable disk admission remain the host's explicit responsibility.
//! This profile never reinterprets the legacy single-material resource ledger.
use crate::edit_owner::{ChunkEditor, EditError, StagedEditError};
use ironleaf_model::{BlockPos, BlockState};
use ironleaf_sim::{
    BlockCommand,
    crafting::{CraftError, GridSlots, MatchedRecipe, SurvivalItems, prepare_craft},
    ground_items::{GroundChange, GroundItemError, GroundItems, GroundItemsSnapshot},
    inventory::{
        Inventory, InventoryAction, InventoryError, InventoryLayout, InventorySession,
        InventoryTransactionError, Stack, ToolWear,
    },
};
use ironleaf_world::ChunkSnapshot;

pub const STORAGE: usize = 36;
pub const OFFHAND: usize = 45;
pub const SLOTS: usize = 46;
const MAX_ENTRIES: usize = 4096;
const MAX_DROPS: usize = 64;

/// All identities are opaque model IDs. Durations are caller-selected logical
/// server intervals; this API supplies no universal vanilla timing claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurvivalProfile {
    pub items: SurvivalItems,
    pub air: BlockState,
    pub log: BlockState,
    pub stone: BlockState,
    pub cobblestone: BlockState,
    pub planks: BlockState,
    pub table: BlockState,
    pub log_ticks: u32,
    pub hand_stone_ticks: u32,
    pub wooden_stone_ticks: u32,
    pub stone_stone_ticks: u32,
}
impl SurvivalProfile {
    pub fn validate(self) -> Result<Self, SurvivalError> {
        self.items.validate().map_err(SurvivalError::Craft)?;
        let states = [
            self.air,
            self.log,
            self.stone,
            self.cobblestone,
            self.planks,
            self.table,
        ];
        for (i, state) in states.iter().enumerate() {
            if states[..i].contains(state) {
                return Err(SurvivalError::Profile);
            }
        }
        if [
            self.log_ticks,
            self.hand_stone_ticks,
            self.wooden_stone_ticks,
            self.stone_stone_ticks,
        ]
        .contains(&0)
        {
            return Err(SurvivalError::Profile);
        }
        Ok(self)
    }
    fn validate_stack(self, stack: Stack) -> Result<(), SurvivalError> {
        let ids = self.items;
        let maximum = if stack.item() == ids.wooden_pickaxe {
            Some(59)
        } else if stack.item() == ids.stone_pickaxe {
            Some(131)
        } else {
            None
        };
        match maximum {
            Some(maximum)
                if stack.count() == 1
                    && stack.wear().is_some_and(|wear| wear.maximum() == maximum) =>
            {
                Ok(())
            }
            None if [ids.log, ids.planks, ids.stick, ids.table, ids.cobblestone]
                .contains(&stack.item())
                && stack.wear().is_none()
                && stack.count() <= 64 =>
            {
                Ok(())
            }
            _ => Err(SurvivalError::Profile),
        }
    }
    fn placement(self, stack: Stack) -> Option<BlockState> {
        if stack.wear().is_some() {
            return None;
        }
        let ids = self.items;
        [
            (ids.log, self.log),
            (ids.planks, self.planks),
            (ids.table, self.table),
            (ids.cobblestone, self.cobblestone),
        ]
        .into_iter()
        .find_map(|(item, state)| (stack.item() == item).then_some(state))
    }
    fn drop(self, state: BlockState, suitable: bool) -> Option<ironleaf_sim::inventory::ItemId> {
        if state == self.log {
            Some(self.items.log)
        } else if state == self.planks {
            Some(self.items.planks)
        } else if state == self.table {
            Some(self.items.table)
        } else if suitable && (state == self.stone || state == self.cobblestone) {
            Some(self.items.cobblestone)
        } else {
            None
        }
    }
}

#[derive(Debug)]
pub enum SurvivalError {
    Profile,
    Shape,
    Sequence,
    Stale,
    Overflow,
    Reach,
    Target,
    Face,
    Selected,
    NoAttempt,
    NotReady,
    ToolChanged,
    Full,
    TableRequired,
    Occupied,
    Craft(CraftError),
    Inventory(InventoryError),
    Menu(InventoryTransactionError),
    Ground(GroundItemError),
    Edit(EditError),
    World(StagedEditError),
}
#[derive(Debug, Clone, Copy)]
struct Attempt {
    target: BlockPos,
    state: BlockState,
    selected: usize,
    held: Option<Stack>,
    ready_at: u64,
    revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurvivalSnapshot {
    pub profile: SurvivalProfile,
    pub world: ChunkSnapshot,
    pub position: BlockPos,
    pub inventory: Inventory,
    pub menu: InventorySession,
    pub ground: GroundItemsSnapshot,
    pub revision: u64,
    pub last_sequence: Option<i32>,
    pub selected: usize,
}

pub struct ControlledSurvival {
    editor: ChunkEditor,
    state: State,
}
struct State {
    profile: SurvivalProfile,
    position: BlockPos,
    inventory: Inventory,
    menu: InventorySession,
    ground: GroundItems,
    revision: u64,
    last_sequence: Option<i32>,
    selected: usize,
    table: Option<BlockPos>,
    attempt: Option<Attempt>,
}

#[derive(Debug, Clone, Copy)]
pub enum SurvivalAction {
    Select(usize),
    Inventory(InventoryAction),
    OpenTable(BlockPos),
    Close,
    Craft {
        destination: usize,
    },
    StartDig(BlockPos),
    CancelDig,
    FinishDig(BlockPos),
    Place {
        support: BlockPos,
        face: u8,
        offhand: bool,
    },
    Pickup(u64),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurvivalEffect {
    None,
    Crafted(MatchedRecipe),
    Block {
        position: BlockPos,
        previous: BlockState,
        current: BlockState,
    },
    PickedUp {
        id: u64,
        count: u32,
    },
}

#[must_use = "admit complete authoritative output before commit, or discard unchanged"]
pub struct PreparedSurvival<'a> {
    owner: &'a mut ControlledSurvival,
    state: State,
    editor: Option<ChunkEditor>,
    effect: SurvivalEffect,
}
impl PreparedSurvival<'_> {
    pub fn inventory(&self) -> &Inventory {
        &self.state.inventory
    }
    pub fn menu(&self) -> &InventorySession {
        &self.state.menu
    }
    pub fn effect(&self) -> SurvivalEffect {
        self.effect
    }
    pub fn revision(&self) -> u64 {
        self.state.revision
    }
    pub fn commit(self) -> SurvivalEffect {
        if let Some(editor) = self.editor {
            self.owner.editor = editor;
        }
        self.owner.state = self.state;
        self.effect
    }
}

fn layout() -> Result<InventoryLayout, SurvivalError> {
    InventoryLayout::new(SLOTS, 0..STORAGE, 0..9)
        .and_then(|layout| layout.with_auxiliary_roles(36..45, OFFHAND))
        .map_err(SurvivalError::Menu)
}
fn grid(table: bool) -> GridSlots {
    if table {
        GridSlots {
            width: 3,
            height: 3,
            slots: [
                Some(36),
                Some(37),
                Some(38),
                Some(39),
                Some(40),
                Some(41),
                Some(42),
                Some(43),
                Some(44),
            ],
        }
    } else {
        GridSlots {
            width: 2,
            height: 2,
            slots: [
                Some(36),
                Some(37),
                Some(39),
                Some(40),
                None,
                None,
                None,
                None,
                None,
            ],
        }
    }
}
fn adjacent(position: BlockPos, face: u8) -> Result<BlockPos, SurvivalError> {
    let (x, y, z) = match face {
        0 => (0, -1, 0),
        1 => (0, 1, 0),
        2 => (0, 0, -1),
        3 => (0, 0, 1),
        4 => (-1, 0, 0),
        5 => (1, 0, 0),
        _ => return Err(SurvivalError::Face),
    };
    Ok(BlockPos {
        x: position.x.checked_add(x).ok_or(SurvivalError::Overflow)?,
        y: position.y.checked_add(y).ok_or(SurvivalError::Overflow)?,
        z: position.z.checked_add(z).ok_or(SurvivalError::Overflow)?,
    })
}
fn reachable(origin: BlockPos, target: BlockPos) -> bool {
    let distance = |a: i32, b: i32| (f64::from(a) - f64::from(b)).powi(2);
    distance(origin.x, target.x) + distance(origin.y, target.y) + distance(origin.z, target.z)
        <= 25.0
}
fn credit(inventory: &mut Inventory, stack: Stack) -> Result<u32, SurvivalError> {
    let mut remaining = stack.count();
    for empty in [false, true] {
        for slot in 0..STORAGE {
            let before = inventory.slots()[slot];
            let count = match before {
                Some(value) if !empty && value.same_item(stack) => value.count(),
                None if empty => 0,
                _ => continue,
            };
            let capacity = stack.effective_max_count(64) - count;
            let amount = capacity.min(remaining);
            if amount == 0 {
                continue;
            }
            inventory
                .set_slot(
                    slot,
                    Some(
                        stack
                            .with_count(count + amount)
                            .map_err(SurvivalError::Inventory)?,
                    ),
                )
                .map_err(SurvivalError::Inventory)?;
            remaining -= amount;
            if remaining == 0 {
                return Ok(stack.count());
            }
        }
    }
    Ok(stack.count() - remaining)
}

impl ControlledSurvival {
    /// Fresh controlled-world admission starts with an empty player inventory.
    /// World authorship is a separate trusted input, never inferred from a save.
    pub fn new(
        profile: SurvivalProfile,
        world: ChunkSnapshot,
        position: BlockPos,
    ) -> Result<Self, SurvivalError> {
        let inventory = Inventory::new(SLOTS, SLOTS, 64).map_err(SurvivalError::Inventory)?;
        Self::restore(SurvivalSnapshot {
            profile,
            world,
            position,
            inventory,
            menu: InventorySession::new(),
            ground: GroundItems::new(MAX_DROPS, 4096)
                .map_err(SurvivalError::Ground)?
                .try_snapshot()
                .map_err(SurvivalError::Ground)?,
            revision: 0,
            last_sequence: None,
            selected: 0,
        })
    }
    /// Trusted offline snapshot only. This is not a disk codec or authentication
    /// boundary. Transient table/mining intent is cancelled; custody is retained.
    pub fn restore(snapshot: SurvivalSnapshot) -> Result<Self, SurvivalError> {
        let profile = snapshot.profile.validate()?;
        if snapshot.inventory.slots().len() != SLOTS
            || snapshot.inventory.max_count() != 64
            || snapshot.selected >= 9
            || snapshot.last_sequence.is_some_and(|s| s < 0)
            || snapshot.world.default_state != profile.air
            || snapshot.world.entries.len() > MAX_ENTRIES
        {
            return Err(SurvivalError::Shape);
        }
        for (_, state) in &snapshot.world.entries {
            if ![
                profile.log,
                profile.stone,
                profile.cobblestone,
                profile.planks,
                profile.table,
            ]
            .contains(state)
            {
                return Err(SurvivalError::Profile);
            }
        }
        for stack in snapshot
            .inventory
            .slots()
            .iter()
            .copied()
            .chain([snapshot.menu.cursor()])
            .chain(snapshot.ground.entries.iter().map(|drop| Some(drop.stack)))
            .flatten()
        {
            profile.validate_stack(stack)?;
        }
        let editor = ChunkEditor::new(snapshot.world, MAX_ENTRIES).map_err(SurvivalError::Edit)?;
        if editor.block(snapshot.position).is_err() {
            return Err(SurvivalError::Target);
        }
        for drop in &snapshot.ground.entries {
            if editor.block(drop.position).is_err() {
                return Err(SurvivalError::Target);
            }
        }
        Ok(Self {
            editor,
            state: State {
                profile,
                position: snapshot.position,
                inventory: snapshot.inventory,
                menu: snapshot.menu,
                ground: GroundItems::from_snapshot(&snapshot.ground, MAX_DROPS, 4096)
                    .map_err(SurvivalError::Ground)?,
                revision: snapshot.revision,
                last_sequence: snapshot.last_sequence,
                selected: snapshot.selected,
                table: None,
                attempt: None,
            },
        })
    }
    pub fn snapshot(&self) -> Result<SurvivalSnapshot, SurvivalError> {
        Ok(SurvivalSnapshot {
            profile: self.state.profile,
            world: self
                .editor
                .capture_projection_source(MAX_ENTRIES)
                .map_err(|_| SurvivalError::Shape)?,
            position: self.state.position,
            inventory: self.state.inventory.clone(),
            menu: self.state.menu.clone(),
            ground: self
                .state
                .ground
                .try_snapshot()
                .map_err(SurvivalError::Ground)?,
            revision: self.state.revision,
            last_sequence: self.state.last_sequence,
            selected: self.state.selected,
        })
    }
    pub fn inventory(&self) -> &Inventory {
        &self.state.inventory
    }
    pub fn menu(&self) -> &InventorySession {
        &self.state.menu
    }
    pub fn ground(&self) -> &GroundItems {
        &self.state.ground
    }
    pub fn revision(&self) -> u64 {
        self.state.revision
    }
    pub fn block(&self, target: BlockPos) -> Result<BlockState, SurvivalError> {
        self.editor.block(target).map_err(|_| SurvivalError::Target)
    }
    /// Trusted server clock only; packet counts cannot supply elapsed time.
    pub fn tick(&mut self) -> Result<(), SurvivalError> {
        self.state
            .ground
            .advance_tick(
                self.state
                    .ground
                    .tick()
                    .checked_add(1)
                    .ok_or(SurvivalError::Overflow)?,
            )
            .map_err(SurvivalError::Ground)
    }
    pub fn prepare(
        &mut self,
        expected_revision: u64,
        sequence: i32,
        action: SurvivalAction,
    ) -> Result<PreparedSurvival<'_>, SurvivalError> {
        if expected_revision != self.state.revision {
            return Err(SurvivalError::Stale);
        }
        if sequence < 0
            || self
                .state
                .last_sequence
                .is_some_and(|last| sequence <= last)
        {
            return Err(SurvivalError::Sequence);
        }
        let mut state = State {
            profile: self.state.profile,
            position: self.state.position,
            inventory: self.state.inventory.clone(),
            menu: self.state.menu.clone(),
            ground: GroundItems::from_snapshot(
                &self
                    .state
                    .ground
                    .try_snapshot()
                    .map_err(SurvivalError::Ground)?,
                MAX_DROPS,
                4096,
            )
            .map_err(SurvivalError::Ground)?,
            revision: self
                .state
                .revision
                .checked_add(1)
                .ok_or(SurvivalError::Overflow)?,
            last_sequence: Some(sequence),
            selected: self.state.selected,
            table: self.state.table,
            attempt: self.state.attempt,
        };
        let mut editor = None;
        let mut effect = SurvivalEffect::None;
        let profile = state.profile;
        match action {
            SurvivalAction::Select(slot) => {
                if slot >= 9 {
                    return Err(SurvivalError::Selected);
                }
                state.selected = slot;
                state.attempt = None;
            }
            SurvivalAction::Inventory(action) => {
                state
                    .menu
                    .prepare(
                        &mut state.inventory,
                        layout()?,
                        state.menu.revision(),
                        action,
                        SLOTS,
                    )
                    .map_err(SurvivalError::Menu)?
                    .commit();
                state.attempt = None;
            }
            SurvivalAction::OpenTable(target) => {
                if !reachable(state.position, target) {
                    return Err(SurvivalError::Reach);
                }
                if self.block(target)? != profile.table {
                    return Err(SurvivalError::TableRequired);
                }
                state.table = Some(target);
                state.attempt = None;
            }
            SurvivalAction::Close => {
                state
                    .menu
                    .prepare(
                        &mut state.inventory,
                        layout()?,
                        state.menu.revision(),
                        InventoryAction::Close,
                        SLOTS,
                    )
                    .map_err(SurvivalError::Menu)?
                    .commit();
                state.table = None;
                state.attempt = None;
            }
            SurvivalAction::Craft { destination } => {
                if destination >= STORAGE {
                    return Err(SurvivalError::Target);
                }
                let table = if let Some(target) = state.table {
                    if !reachable(state.position, target) || self.block(target)? != profile.table {
                        return Err(SurvivalError::TableRequired);
                    }
                    true
                } else {
                    false
                };
                if !table
                    && [38, 41, 42, 43, 44]
                        .iter()
                        .any(|&slot| state.inventory.slots()[slot].is_some())
                {
                    return Err(SurvivalError::Shape);
                }
                effect = SurvivalEffect::Crafted(
                    prepare_craft(
                        &mut state.inventory,
                        &mut state.menu,
                        self.state.menu.revision(),
                        profile.items,
                        grid(table),
                        destination,
                    )
                    .map_err(SurvivalError::Craft)?
                    .commit(),
                );
                state.attempt = None;
            }
            SurvivalAction::StartDig(target) => {
                if !reachable(state.position, target) {
                    return Err(SurvivalError::Reach);
                }
                let block = self.block(target)?;
                if block == profile.air {
                    return Err(SurvivalError::Target);
                }
                let held = state.inventory.slots()[state.selected];
                let ticks =
                    if block == profile.log || block == profile.planks || block == profile.table {
                        profile.log_ticks
                    } else if held.is_some_and(|s| s.item() == profile.items.wooden_pickaxe) {
                        profile.wooden_stone_ticks
                    } else if held.is_some_and(|s| s.item() == profile.items.stone_pickaxe) {
                        profile.stone_stone_ticks
                    } else {
                        profile.hand_stone_ticks
                    };
                state.attempt = Some(Attempt {
                    target,
                    state: block,
                    selected: state.selected,
                    held,
                    ready_at: state
                        .ground
                        .tick()
                        .checked_add(u64::from(ticks))
                        .ok_or(SurvivalError::Overflow)?,
                    revision: self.editor.revision(),
                });
            }
            SurvivalAction::CancelDig => state.attempt = None,
            SurvivalAction::FinishDig(target) => {
                let attempt = state.attempt.ok_or(SurvivalError::NoAttempt)?;
                if attempt.target != target
                    || attempt.state != self.block(target)?
                    || attempt.revision != self.editor.revision()
                {
                    return Err(SurvivalError::Stale);
                }
                if !reachable(state.position, target) {
                    return Err(SurvivalError::Reach);
                }
                if attempt.selected != state.selected
                    || attempt.held != state.inventory.slots()[state.selected]
                {
                    return Err(SurvivalError::ToolChanged);
                }
                if state.ground.tick() < attempt.ready_at {
                    return Err(SurvivalError::NotReady);
                }
                let suitable = attempt.held.is_some_and(|s| {
                    s.item() == profile.items.wooden_pickaxe
                        || s.item() == profile.items.stone_pickaxe
                });
                let staged = self
                    .editor
                    .stage_changed(
                        BlockCommand {
                            position: target,
                            expected: attempt.state,
                            replacement: profile.air,
                        },
                        MAX_ENTRIES,
                    )
                    .map_err(SurvivalError::World)?;
                editor = Some(staged.into_parts().0);
                if let Some(item) = profile.drop(attempt.state, suitable) {
                    state
                        .ground
                        .prepare_spawn(
                            state.ground.revision(),
                            target,
                            Stack::new(item, 1).map_err(SurvivalError::Inventory)?,
                            10,
                        )
                        .map_err(SurvivalError::Ground)?
                        .commit();
                }
                if let Some(stack) = attempt.held.filter(|s| s.wear().is_some()) {
                    let wear = stack.wear().ok_or(SurvivalError::Profile)?;
                    let replacement = if wear.damage() + 1 == wear.maximum() {
                        None
                    } else {
                        Some(Stack::tool(
                            stack.item(),
                            ToolWear::new(wear.damage() + 1, wear.maximum())
                                .map_err(SurvivalError::Inventory)?,
                        ))
                    };
                    state
                        .inventory
                        .set_slot(state.selected, replacement)
                        .map_err(SurvivalError::Inventory)?;
                }
                state
                    .menu
                    .advance_revision(state.menu.revision())
                    .map_err(SurvivalError::Menu)?;
                state.attempt = None;
                effect = SurvivalEffect::Block {
                    position: target,
                    previous: attempt.state,
                    current: profile.air,
                };
            }
            SurvivalAction::Place {
                support,
                face,
                offhand,
            } => {
                if !reachable(state.position, support) || self.block(support)? == profile.air {
                    return Err(SurvivalError::Target);
                }
                let target = adjacent(support, face)?;
                if !reachable(state.position, target) {
                    return Err(SurvivalError::Reach);
                }
                if target == state.position || self.block(target)? != profile.air {
                    return Err(SurvivalError::Occupied);
                }
                let slot = if offhand { OFFHAND } else { state.selected };
                let stack = state.inventory.slots()[slot].ok_or(SurvivalError::Target)?;
                let replacement = profile.placement(stack).ok_or(SurvivalError::Target)?;
                editor = Some(
                    self.editor
                        .stage_changed(
                            BlockCommand {
                                position: target,
                                expected: profile.air,
                                replacement,
                            },
                            MAX_ENTRIES,
                        )
                        .map_err(SurvivalError::World)?
                        .into_parts()
                        .0,
                );
                state
                    .inventory
                    .set_slot(
                        slot,
                        if stack.count() == 1 {
                            None
                        } else {
                            Some(
                                stack
                                    .with_count(stack.count() - 1)
                                    .map_err(SurvivalError::Inventory)?,
                            )
                        },
                    )
                    .map_err(SurvivalError::Inventory)?;
                state
                    .menu
                    .advance_revision(state.menu.revision())
                    .map_err(SurvivalError::Menu)?;
                state.attempt = None;
                effect = SurvivalEffect::Block {
                    position: target,
                    previous: profile.air,
                    current: replacement,
                };
            }
            SurvivalAction::Pickup(id) => {
                let item = state
                    .ground
                    .items()
                    .iter()
                    .find(|entry| entry.id == id)
                    .copied()
                    .ok_or(SurvivalError::Target)?;
                if !reachable(state.position, item.position) {
                    return Err(SurvivalError::Reach);
                }
                let amount = credit(&mut state.inventory, item.stack)?;
                if amount == 0 {
                    return Err(SurvivalError::Full);
                }
                let change = state
                    .ground
                    .prepare_take(state.ground.revision(), id, item.stack, amount)
                    .map_err(SurvivalError::Ground)?
                    .commit();
                if !matches!(change, GroundChange::Taken { .. }) {
                    return Err(SurvivalError::Profile);
                }
                state
                    .menu
                    .advance_revision(state.menu.revision())
                    .map_err(SurvivalError::Menu)?;
                effect = SurvivalEffect::PickedUp { id, count: amount };
            }
        }
        Ok(PreparedSurvival {
            owner: self,
            state,
            editor,
            effect,
        })
    }
}
