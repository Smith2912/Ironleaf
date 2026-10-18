//! Original trusted-operator ground walk and starter placement policy.
//! This in-memory owner is not authenticated admission, Java physics, a packet
//! adapter or a coherent disk checkpoint. Fractions are retained only here.
use crate::{
    actors::{
        ActorDebitError, ActorError, ActorHandle, ActorLimits, ActorPositionError, ActorState,
        ActorView, Actors,
    },
    edit_owner::{ChunkEditor, StagedEditError},
    flat_initialization::FlatContext,
    survival_slice::check_survival_boundary,
};
use ironleaf_model::{BlockPos, BlockState};
use ironleaf_sim::{BlockCommand, BlockEvent, inventory::ItemId};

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
}
impl FractionalSurvival {
    /// Terminal consuming handback. Session actors/inventory/fractional position
    /// are deliberately discarded; only the actual owned world editor survives.
    pub fn into_world_editor(self) -> ChunkEditor {
        self.editor
    }
    /// Consumes a staged starter pair. Failure discards incoming staging, never a
    /// live disk owner. Exactly one slot of eight items is required.
    pub fn new(
        editor: ChunkEditor,
        actor: ActorState,
        context: FlatContext,
        fill: BlockState,
        item: ItemId,
    ) -> Result<Self, FractionalError> {
        if editor.default_state() == fill
            || actor.inventory.slots().len() != 1
            || actor.inventory.max_count() != 8
            || !matches!(actor.inventory.slots()[0],Some(s) if s.item()==item && s.count()==8)
        {
            return Err(FractionalError::InvalidStarter);
        }
        check_survival_boundary(editor.position(), context, actor.position)
            .map_err(|_| FractionalError::Boundary)?;
        let position = [
            f64::from(actor.position.x),
            f64::from(actor.position.y),
            f64::from(actor.position.z),
        ];
        let ground_y = actor.position.y;
        let mut actors = Actors::new(ActorLimits {
            maximum_actors: 1,
            maximum_inventory_slots: 1,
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
                .slots()[0]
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
                .prepare_debit(self.handle, actor_revision, 0, stack, self.item, 1, 1)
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
