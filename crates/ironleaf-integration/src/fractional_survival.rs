//! Original trusted-operator ground walk and starter placement policy.
//! This in-memory owner is not authenticated admission, Java physics, a packet
//! adapter or a coherent disk checkpoint. Fractions are retained only here.
use crate::{
    actors::{
        ActorDebitError, ActorError, ActorHandle, ActorInventoryError, ActorInventoryReport,
        ActorLimits, ActorPositionError, ActorState, ActorView, Actors, PreparedActorInventory,
    },
    edit_owner::{ChunkEditor, StagedEditError},
    flat_initialization::FlatContext,
    survival_slice::check_survival_boundary,
};
use ironleaf_model::{BlockPos, BlockState};
use ironleaf_sim::{
    BlockCommand, BlockEvent,
    inventory::{
        Inventory, InventoryAction, InventoryLayout, InventorySession, InventoryTransactionError,
        ItemId, Stack,
    },
};

pub const MAXIMUM_ACTIONS: u16 = 256;
#[derive(Debug)]
pub enum FractionalError {
    InvalidStarter,
    Boundary,
    NonFinite,
    GroundHeight,
    StepLimit,
    Collision,
    Unsupported,
    Reach,
    Occupied,
    StaleWorld,
    ActionLimit,
    Actor(ActorError),
    Position(ActorPositionError),
    Debit(ActorDebitError),
    Edit(StagedEditError),
    InventoryTransaction(InventoryTransactionError),
}

#[cfg(test)]
mod inventory_cursor_contract {
    use super::*;
    use ironleaf_model::ChunkPos;
    use ironleaf_sim::inventory::ClickButton;
    use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

    fn fixture() -> Result<FractionalSurvival, String> {
        let mut entries = Vec::new();
        for x in 0..16 {
            for z in 0..16 {
                entries.push((LocalBlockPos { x, y: 0, z }, BlockState(9)));
            }
        }
        entries.sort_by_key(|entry| (entry.0.x, entry.0.y, entry.0.z));
        let editor = ChunkEditor::new(
            ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(2),
                entries,
            },
            264,
        )
        .map_err(|error| format!("{error:?}"))?;
        let mut inventory = Inventory::new(1, 1, 8).map_err(|error| format!("{error:?}"))?;
        let stack = Stack::new(ItemId(23), 8).map_err(|error| format!("{error:?}"))?;
        inventory
            .set_slot(0, Some(stack))
            .map_err(|error| format!("{error:?}"))?;
        FractionalSurvival::new(
            editor,
            ActorState {
                position: BlockPos { x: 8, y: 1, z: 8 },
                inventory,
            },
            FlatContext {
                dimension_id: 0,
                biome_id: 0,
                minimum_y: 0,
                maximum_y: 8,
            },
            BlockState(9),
            ItemId(23),
        )
        .map_err(|error| format!("{error:?}"))
    }

    #[test]
    fn preview_discard_does_not_charge_actions_or_publish_actor_or_cursor() -> Result<(), String> {
        let mut owner = fixture()?;
        assert_eq!(
            owner
                .actor()
                .map_err(|error| format!("{error:?}"))?
                .inventory
                .slots()
                .len(),
            36
        );
        let prepared = owner
            .prepare_inventory(InventoryAction::Click {
                slot: 0,
                button: ClickButton::Right,
            })
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(prepared.inventory().slots()[0].map(Stack::count), Some(4));
        assert_eq!(prepared.cursor().map(Stack::count), Some(4));
        assert_eq!(
            (prepared.actor_revision(), prepared.menu_revision()),
            (1, 1)
        );
        drop(prepared);
        assert_eq!(owner.accepted_actions(), 0);
        assert_eq!(owner.inventory_session_revision(), 0);
        assert_eq!(owner.cursor(), None);
        assert_eq!(
            owner
                .actor()
                .map_err(|error| format!("{error:?}"))?
                .revision,
            0
        );
        assert_eq!(
            owner
                .actor()
                .map_err(|error| format!("{error:?}"))?
                .inventory
                .slots()[0]
                .map(Stack::count),
            Some(8)
        );
        Ok(())
    }

    #[test]
    fn move_hotbar_selected_placement_and_terminal_return_preserve_items() -> Result<(), String> {
        let mut owner = fixture()?;
        for action in [
            InventoryAction::Click {
                slot: 0,
                button: ClickButton::Left,
            },
            InventoryAction::Click {
                slot: 1,
                button: ClickButton::Left,
            },
        ] {
            let _ = owner
                .prepare_inventory(action)
                .map_err(|error| format!("{error:?}"))?
                .commit();
        }
        let actor = owner.actor().map_err(|error| format!("{error:?}"))?;
        assert_eq!(actor.revision, 2);
        assert_eq!(actor.inventory.slots()[0], None);
        assert_eq!(actor.inventory.slots()[1].map(Stack::count), Some(8));
        let placement = owner
            .place_from_slot(2, 0, BlockPos { x: 9, y: 1, z: 8 }, BlockState(2), 1)
            .map_err(|failure| format!("{:?}", failure.error))?;
        assert_eq!(
            (placement.actor_revision, placement.remaining_items),
            (3, 7)
        );
        assert_eq!(owner.editor().revision(), 1);
        assert_eq!(owner.inventory_session_revision(), 2);
        let _ = owner
            .prepare_inventory(InventoryAction::Click {
                slot: 1,
                button: ClickButton::Left,
            })
            .map_err(|error| format!("{error:?}"))?
            .commit();
        assert_eq!(owner.accepted_actions(), 4);
        let (editor, actor, cursor) = owner
            .into_session_parts()
            .map_err(|failure| format!("{:?}", failure.error))?;
        assert_eq!(editor.revision(), 1);
        assert!(actor.inventory.slots().iter().all(Option::is_none));
        assert_eq!(cursor.cursor().map(Stack::count), Some(7));
        Ok(())
    }

    #[test]
    fn terminal_retirement_rejection_returns_the_complete_owner() -> Result<(), String> {
        let mut owner = fixture()?;
        let _ = owner
            .prepare_inventory(InventoryAction::Click {
                slot: 0,
                button: ClickButton::Left,
            })
            .map_err(|error| format!("{error:?}"))?
            .commit();
        let valid = owner.handle;
        // A foreign process-local handle must fail before retirement mutates.
        let foreign = Actors::new(ActorLimits {
            maximum_actors: 0,
            maximum_inventory_slots: 36,
            maximum_stack_count: 8,
        })
        .map_err(|error| format!("{error:?}"))?;
        // Keep the real actor owner in a temporary so the failure path can
        // return and restore it without cloning or discarding inventory.
        let real = std::mem::replace(&mut owner.actors, foreign);
        let failed = owner
            .into_session_parts()
            .err()
            .ok_or("expected retirement rejection")?;
        let mut owner = failed.owner;
        assert_eq!(failed.error, ActorError::InvalidHandle);
        assert_eq!(owner.cursor().map(Stack::count), Some(8));
        owner.actors = real;
        owner.handle = valid;
        let (_, actor, session) = owner
            .into_session_parts()
            .map_err(|failure| format!("{:?}", failure.error))?;
        assert!(actor.inventory.slots().iter().all(Option::is_none));
        assert_eq!(session.cursor().map(Stack::count), Some(8));
        Ok(())
    }
}
#[derive(Debug)]
pub struct FractionalFailure {
    pub error: FractionalError,
    pub correction: [f64; 3],
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FractionalMove {
    pub position: [f64; 3],
    pub actor_revision: u64,
}
#[derive(Debug)]
pub struct FractionalAction {
    pub world: BlockEvent,
    pub actor_revision: u64,
    pub remaining_items: u32,
}

#[must_use = "admit preview output then commit or discard without mutation"]
#[derive(Debug)]
pub struct PreparedSurvivalInventory<'a> {
    prepared: PreparedActorInventory<'a>,
    actions: &'a mut u16,
    next_actions: u16,
}
impl PreparedSurvivalInventory<'_> {
    pub fn inventory(&self) -> &Inventory {
        self.prepared.inventory()
    }
    pub fn cursor(&self) -> Option<Stack> {
        self.prepared.cursor()
    }
    pub fn menu_revision(&self) -> u64 {
        self.prepared.menu_revision()
    }
    pub fn actor_revision(&self) -> u64 {
        self.prepared.actor_revision()
    }
    pub fn commit(self) -> ActorInventoryReport {
        let report = self.prepared.commit();
        *self.actions = self.next_actions;
        report
    }
}

#[must_use = "recover the complete live survival owner after retirement rejection"]
pub struct FractionalRetirementFailure {
    pub owner: FractionalSurvival,
    pub error: ActorError,
}
impl std::fmt::Debug for FractionalRetirementFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FractionalRetirementFailure")
            .field("error", &self.error)
            .field("private_state", &"retained")
            .finish()
    }
}
#[derive(Debug)]
pub struct FractionalSurvival {
    editor: ChunkEditor,
    actors: Actors,
    handle: ActorHandle,
    context: FlatContext,
    fill: BlockState,
    item: ItemId,
    position: [f64; 3],
    ground_y: i32,
    actions: u16,
    policy: ironleaf_session_policy::SessionPolicy,
    inventory_session: InventorySession,
    inventory_layout: InventoryLayout,
}
impl FractionalSurvival {
    /// Terminal handback preserves all item custody, including a cursor that
    /// could not be returned to storage on disconnect. Rejection returns self.
    #[allow(clippy::result_large_err)]
    pub fn into_session_parts(
        mut self,
    ) -> Result<(ChunkEditor, ActorState, InventorySession), FractionalRetirementFailure> {
        let actor = match self.actors.retire(self.handle) {
            Ok(actor) => actor,
            Err(error) => return Err(FractionalRetirementFailure { owner: self, error }),
        };
        Ok((self.editor, actor, self.inventory_session))
    }
    /// Terminal consuming handback. Session actors/inventory/fractional position
    /// are deliberately discarded; only the actual owned world editor survives.
    pub fn into_world_editor(self) -> ChunkEditor {
        self.editor
    }
    /// Consumes a staged starter pair. Failure discards incoming staging, never a
    /// live disk owner. A one-slot eight-item starter expands to 36 bounded
    /// storage slots; an already expanded empty-rest starter is also accepted.
    pub fn new(
        editor: ChunkEditor,
        actor: ActorState,
        context: FlatContext,
        fill: BlockState,
        item: ItemId,
    ) -> Result<Self, FractionalError> {
        Self::new_with_layout(
            editor,
            actor,
            context,
            fill,
            item,
            InventoryLayout::player_storage(),
        )
    }
    /// Explicit staged-player admission with four crafting input custody slots
    /// and an offhand. This adds storage roles, not recipes or item effects.
    pub fn new_player_custody(
        editor: ChunkEditor,
        actor: ActorState,
        context: FlatContext,
        fill: BlockState,
        item: ItemId,
    ) -> Result<Self, FractionalError> {
        Self::new_with_layout(
            editor,
            actor,
            context,
            fill,
            item,
            InventoryLayout::player_custody(),
        )
    }
    fn new_with_layout(
        editor: ChunkEditor,
        mut actor: ActorState,
        context: FlatContext,
        fill: BlockState,
        item: ItemId,
        layout: InventoryLayout,
    ) -> Result<Self, FractionalError> {
        if editor.default_state() == fill
            || (actor.inventory.slots().len() != 1
                && actor.inventory.slots().len() != layout.slot_count())
            || actor.inventory.max_count() != 8
            || !matches!(actor.inventory.slots()[0],Some(s) if s.item()==item && s.count()==8)
            || actor.inventory.slots()[1..].iter().any(Option::is_some)
        {
            return Err(FractionalError::InvalidStarter);
        }
        if actor.inventory.slots().len() == 1 {
            let mut storage = Inventory::new(layout.slot_count(), layout.slot_count(), 8)
                .map_err(|error| FractionalError::Actor(ActorError::Inventory(error)))?;
            storage
                .set_slot(0, actor.inventory.slots()[0])
                .map_err(|error| FractionalError::Actor(ActorError::Inventory(error)))?;
            actor.inventory = storage;
        }
        Self::restore_inner(
            editor,
            actor,
            InventorySession::new(),
            context,
            fill,
            item,
            false,
        )
    }
    /// Restores already owned player items, including complete exhaustion.
    /// No starter refill occurs; caller authenticates identity before projection.
    pub fn restore(
        editor: ChunkEditor,
        actor: ActorState,
        inventory_session: InventorySession,
        context: FlatContext,
        fill: BlockState,
        item: ItemId,
    ) -> Result<Self, FractionalError> {
        Self::restore_inner(editor, actor, inventory_session, context, fill, item, true)
    }
    #[allow(clippy::too_many_arguments)]
    fn restore_inner(
        editor: ChunkEditor,
        actor: ActorState,
        inventory_session: InventorySession,
        context: FlatContext,
        fill: BlockState,
        item: ItemId,
        centered: bool,
    ) -> Result<Self, FractionalError> {
        if editor.default_state() == fill
            || !matches!(actor.inventory.slots().len(), 36 | 41)
            || actor.inventory.max_count() != 8
        {
            return Err(FractionalError::InvalidStarter);
        }
        let mut total = 0u32;
        for stack in actor
            .inventory
            .slots()
            .iter()
            .copied()
            .chain([inventory_session.cursor()])
            .flatten()
        {
            if stack.item() != item || stack.count() > 8 {
                return Err(FractionalError::InvalidStarter);
            }
            total = total
                .checked_add(stack.count())
                .ok_or(FractionalError::InvalidStarter)?;
        }
        if total > 8 {
            return Err(FractionalError::InvalidStarter);
        }
        let inventory_layout = if actor.inventory.slots().len() == 41 {
            InventoryLayout::player_custody()
        } else {
            InventoryLayout::player_storage()
        };
        check_survival_boundary(editor.position(), context, actor.position)
            .map_err(|_| FractionalError::Boundary)?;
        let offset = if centered { 0.5 } else { 0.0 };
        let position = [
            f64::from(actor.position.x) + offset,
            f64::from(actor.position.y),
            f64::from(actor.position.z) + offset,
        ];
        let ground_y = actor.position.y;
        let mut actors = Actors::new(ActorLimits {
            maximum_actors: 1,
            maximum_inventory_slots: 41,
            maximum_stack_count: 8,
        })
        .map_err(FractionalError::Actor)?;
        let handle = actors
            .admit(actor)
            .map_err(|e| FractionalError::Actor(e.error))?;
        let owner = Self {
            editor,
            actors,
            handle,
            context,
            fill,
            item,
            position,
            ground_y,
            actions: 0,
            policy: ironleaf_session_policy::SessionPolicy::Diagnostic,
            inventory_session,
            inventory_layout,
        };
        owner.inspect_cell(owner.cell(position)?)?;
        Ok(owner)
    }
    pub fn with_policy(
        mut self,
        policy: ironleaf_session_policy::SessionPolicy,
    ) -> Result<Self, FractionalError> {
        if self.actions != 0 {
            return Err(FractionalError::ActionLimit);
        }
        self.policy = policy;
        Ok(self)
    }
    pub fn policy(&self) -> ironleaf_session_policy::SessionPolicy {
        self.policy
    }
    pub fn editor(&self) -> &ChunkEditor {
        &self.editor
    }
    pub fn context(&self) -> FlatContext {
        self.context
    }
    pub fn actor(&self) -> Result<ActorView<'_>, ActorError> {
        self.actors.view(self.handle)
    }
    pub fn cursor(&self) -> Option<Stack> {
        self.inventory_session.cursor()
    }
    pub fn inventory_layout(&self) -> InventoryLayout {
        self.inventory_layout
    }
    pub fn inventory_session_revision(&self) -> u64 {
        self.inventory_session.revision()
    }
    pub fn prepare_inventory(
        &mut self,
        action: InventoryAction,
    ) -> Result<PreparedSurvivalInventory<'_>, FractionalError> {
        let revision = self.actor().map_err(FractionalError::Actor)?.revision;
        self.revision(revision)?;
        let next_actions = self
            .actions
            .checked_add(1)
            .ok_or(FractionalError::ActionLimit)?;
        let expected_menu_revision = self.inventory_session.revision();
        let layout = self.inventory_layout();
        let prepared = self
            .actors
            .prepare_inventory(
                self.handle,
                revision,
                &mut self.inventory_session,
                action,
                layout,
                expected_menu_revision,
                layout.slot_count(),
            )
            .map_err(|error| match error {
                ActorInventoryError::Actor(error) => FractionalError::Actor(error),
                ActorInventoryError::Transaction(error) => {
                    FractionalError::InventoryTransaction(error)
                }
            })?;
        Ok(PreparedSurvivalInventory {
            prepared,
            actions: &mut self.actions,
            next_actions,
        })
    }
    pub fn position(&self) -> [f64; 3] {
        self.position
    }
    pub fn fill_state(&self) -> BlockState {
        self.fill
    }
    pub fn starter_item(&self) -> ItemId {
        self.item
    }
    pub fn accepted_actions(&self) -> u16 {
        self.actions
    }
    fn failure(&self, error: FractionalError) -> FractionalFailure {
        FractionalFailure {
            error,
            correction: self.position,
        }
    }
    fn cell(&self, p: [f64; 3]) -> Result<BlockPos, FractionalError> {
        if p.iter().any(|v| !v.is_finite()) {
            return Err(FractionalError::NonFinite);
        }
        if p[1] != f64::from(self.ground_y) {
            return Err(FractionalError::GroundHeight);
        }
        // Validate float range before the saturating Rust float-to-int conversion.
        if [p[0], p[2]]
            .iter()
            .any(|v| v.floor() < f64::from(i32::MIN) || v.floor() > f64::from(i32::MAX))
        {
            return Err(FractionalError::Boundary);
        }
        let cell = BlockPos {
            x: p[0].floor() as i32,
            y: self.ground_y,
            z: p[2].floor() as i32,
        };
        check_survival_boundary(self.editor.position(), self.context, cell)
            .map_err(|_| FractionalError::Boundary)?;
        Ok(cell)
    }
    fn inspect_cell(&self, p: BlockPos) -> Result<(), FractionalError> {
        let head = BlockPos {
            y: p.y.checked_add(1).ok_or(FractionalError::Boundary)?,
            ..p
        };
        let below = BlockPos {
            y: p.y.checked_sub(1).ok_or(FractionalError::Boundary)?,
            ..p
        };
        if below.y < self.context.minimum_y {
            return Err(FractionalError::Boundary);
        }
        for b in [p, head] {
            if self
                .editor
                .block(b)
                .map_err(|_| FractionalError::Boundary)?
                != self.editor.default_state()
            {
                return Err(FractionalError::Collision);
            }
        }
        if self
            .editor
            .block(below)
            .map_err(|_| FractionalError::Boundary)?
            != self.fill
        {
            return Err(FractionalError::Unsupported);
        }
        Ok(())
    }
    fn revision(&self, expected: u64) -> Result<(), FractionalError> {
        if self.actions >= self.policy.model_inputs() {
            return Err(FractionalError::ActionLimit);
        }
        let actual = self.actor().map_err(FractionalError::Actor)?.revision;
        if expected != actual {
            return Err(FractionalError::Actor(ActorError::RevisionMismatch {
                expected,
                actual,
            }));
        }
        Ok(())
    }
    /// Conservative swept point-column policy checks the enclosing x/z cell
    /// rectangle (at most four cells), including corner cells off a diagonal.
    /// Same-cell motion retains actor custody after all movement checks. Cell
    /// crossings advance the actor revision and invalidate captured break custody.
    /// Action reach is always checked against the current fractional position.
    /// 256 accepted actions is a lifetime allowance, not a wall-clock rate claim.
    pub fn move_to(
        &mut self,
        expected_revision: u64,
        target: [f64; 3],
    ) -> Result<FractionalMove, FractionalFailure> {
        let result = (|| {
            self.revision(expected_revision)?;
            let end = self.cell(target)?;
            let start = self.cell(self.position)?;
            if (target[0] - self.position[0]).abs() > 1.0
                || (target[2] - self.position[2]).abs() > 1.0
            {
                return Err(FractionalError::StepLimit);
            }
            for x in start.x.min(end.x)..=start.x.max(end.x) {
                for z in start.z.min(end.z)..=start.z.max(end.z) {
                    self.inspect_cell(BlockPos {
                        x,
                        y: self.ground_y,
                        z,
                    })?;
                }
            }
            let actor_revision = if start == end {
                expected_revision
            } else {
                self.actors
                    .prepare_position(self.handle, expected_revision, start, end)
                    .map_err(FractionalError::Position)?
                    .commit()
                    .revision
            };
            self.position = target;
            self.actions += 1;
            Ok(FractionalMove {
                position: target,
                actor_revision,
            })
        })();
        result.map_err(|e| self.failure(e))
    }
    fn target(
        &self,
        expected_actor: u64,
        expected_world: u64,
        p: BlockPos,
    ) -> Result<(), FractionalError> {
        self.revision(expected_actor)?;
        if self.editor.revision() != expected_world {
            return Err(FractionalError::StaleWorld);
        }
        check_survival_boundary(self.editor.position(), self.context, p)
            .map_err(|_| FractionalError::Boundary)?;
        if [
            (f64::from(p.x) - self.position[0]).abs(),
            (f64::from(p.y) - self.position[1]).abs(),
            (f64::from(p.z) - self.position[2]).abs(),
        ]
        .iter()
        .any(|v| *v > 3.0)
        {
            return Err(FractionalError::Reach);
        }
        Ok(())
    }
    pub fn place(
        &mut self,
        actor_revision: u64,
        world_revision: u64,
        p: BlockPos,
        expected: BlockState,
    ) -> Result<FractionalAction, FractionalFailure> {
        self.place_from_slot(actor_revision, world_revision, p, expected, 0)
    }
    pub fn place_from_slot(
        &mut self,
        actor_revision: u64,
        world_revision: u64,
        p: BlockPos,
        expected: BlockState,
        slot: usize,
    ) -> Result<FractionalAction, FractionalFailure> {
        let result = (|| {
            self.target(actor_revision, world_revision, p)?;
            let feet = self.cell(self.position)?;
            if p.x == feet.x
                && p.z == feet.z
                && (p.y == feet.y || Some(p.y) == feet.y.checked_add(1))
            {
                return Err(FractionalError::Occupied);
            }
            if expected != self.editor.default_state() {
                return Err(FractionalError::InvalidStarter);
            }
            let stack = self
                .actor()
                .map_err(FractionalError::Actor)?
                .inventory
                .slots()
                .get(slot)
                .copied()
                .flatten()
                .ok_or(FractionalError::InvalidStarter)?;
            let staged = self
                .editor
                .stage_changed(
                    BlockCommand {
                        position: p,
                        expected,
                        replacement: self.fill,
                    },
                    4096,
                )
                .map_err(FractionalError::Edit)?;
            let debit = self
                .actors
                .prepare_debit(self.handle, actor_revision, slot, stack, self.item, 1, 41)
                .map_err(FractionalError::Debit)?;
            let (candidate, event, _, _) = staged.into_parts();
            let report = debit.commit();
            self.editor = candidate;
            self.actions += 1;
            Ok(FractionalAction {
                world: event,
                actor_revision: report.revision,
                remaining_items: report.after.map_or(0, |s| s.count()),
            })
        })();
        result.map_err(|e| self.failure(e))
    }
    /// Original minimal break policy produces no drops and never debits items.
    pub fn break_block(
        &mut self,
        actor_revision: u64,
        world_revision: u64,
        p: BlockPos,
        expected: BlockState,
    ) -> Result<FractionalAction, FractionalFailure> {
        let result = (|| {
            self.target(actor_revision, world_revision, p)?;
            let feet = self.cell(self.position)?;
            if p.x == feet.x && p.z == feet.z && Some(p.y) == feet.y.checked_sub(1) {
                return Err(FractionalError::Unsupported);
            }
            if expected != self.fill {
                return Err(FractionalError::InvalidStarter);
            }
            let staged = self
                .editor
                .stage_changed(
                    BlockCommand {
                        position: p,
                        expected,
                        replacement: self.editor.default_state(),
                    },
                    4096,
                )
                .map_err(FractionalError::Edit)?;
            let actor = self.actor().map_err(FractionalError::Actor)?;
            let revision = actor.revision;
            let remaining = actor.inventory.slots()[0].map_or(0, |s| s.count());
            let (candidate, event, _, _) = staged.into_parts();
            self.editor = candidate;
            self.actions += 1;
            Ok(FractionalAction {
                world: event,
                actor_revision: revision,
                remaining_items: remaining,
            })
        })();
        result.map_err(|e| self.failure(e))
    }
}
