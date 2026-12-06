//! Original trusted-operator ground walk and starter placement policy.
//! This in-memory owner is not authenticated admission, Java physics, a packet
//! adapter or a coherent disk checkpoint. Fractions are retained only here.
use crate::{
    actors::{
        ActorDebitError, ActorError, ActorHandle, ActorInventoryError, ActorInventoryReport,
        ActorLimits, ActorPositionError, ActorState, ActorView, Actors, PreparedActorInventory,
        PreparedActorPosition,
    },
    edit_owner::{ChunkEditor, StagedEditError},
    flat_initialization::FlatContext,
    survival_slice::check_survival_boundary,
};
use ironleaf_model::{BlockPos, BlockState};
use ironleaf_sim::{
    BlockCommand, BlockEvent,
    ground_locomotion::GroundControls,
    inventory::{
        Inventory, InventoryAction, InventoryLayout, InventorySession, InventoryTransactionError,
        ItemId, Stack,
    },
    player_motion::{
        MotionChangeReport, MotionError, MotionProfile, MotionSnapshot, PlayerMotionState,
        PreparedMotionChange,
    },
};
#[path = "fractional_resources.rs"]
mod resources;
pub use resources::{
    PreparedRegionMenuChange, PreparedResourceHarvest, PreparedResourcePickup,
    PreparedResourcePlacement, RegionCraftTakeMode, RegionTableState, ResourceModeConfig,
};
pub(crate) use resources::{
    region_player_preview_stack, region_table_logical_slot, region_table_preview_stack,
};
#[path = "resource_drop.rs"]
mod drops;
pub use drops::{PreparedResourceDrop, ResourceDropIntent, ResourceDropReport};
#[path = "survival_transactions.rs"]
mod controlled;
pub use controlled::{
    ControlledAction, ControlledBreakability, ControlledError, ControlledHeldClass,
    ControlledMenuContext, ControlledMiningCell, ControlledMiningPolicy,
    ControlledMiningPolicyError, ControlledMiningRules, ControlledMiningState, ControlledRequest,
    ControlledSessionParts, ControlledSnapshot, ControlledSurvivalConfig,
    PreparedControlledInventory,
};
pub(crate) use controlled::{ControlledMotionCapability, ControlledPickupCapability};

pub const MAXIMUM_ACTIONS: u16 = 256;
#[derive(Debug)]
pub enum FractionalError {
    ResourceModeRequired,
    Resource(crate::mining_resources::MiningResourceError),
    ResourceCustody(crate::resource_custody::ResourceCustodyError),
    Harvest(crate::mining_harvest::HarvestError),
    Ground(ironleaf_sim::ground_items::GroundItemError),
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
    Craft(ironleaf_sim::crafting::CraftError),
    Motion(MotionError),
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
    fn alpha30_action_counter_crosses_u16_and_failed_output_preserves_custody() -> Result<(), String>
    {
        let mut owner = fixture()?
            .with_policy(ironleaf_session_policy::SessionPolicy::Alpha30)
            .map_err(|error| format!("{error:?}"))?;
        // Seed near the boundary: earlier simulated actions are not replayed or claimed.
        owner.actions = u32::from(u16::MAX);
        let action = InventoryAction::Click {
            slot: 0,
            button: ClickButton::Right,
        };
        let prepared = owner
            .prepare_inventory(action)
            .map_err(|error| format!("{error:?}"))?;
        drop(prepared); // caller output failed; no commit, debit or cursor publication
        assert_eq!(owner.accepted_actions(), 65_535);
        assert_eq!(owner.cursor(), None);
        assert_eq!(
            owner
                .actor()
                .map_err(|e| format!("{e:?}"))?
                .inventory
                .slots()[0]
                .map(Stack::count),
            Some(8)
        );
        let _ = owner
            .prepare_inventory(InventoryAction::Click {
                slot: 0,
                button: ClickButton::Right,
            })
            .map_err(|error| format!("{error:?}"))?
            .commit();
        assert_eq!(owner.accepted_actions(), 65_536);
        assert_eq!(owner.cursor().map(Stack::count), Some(4));
        owner.actions = ironleaf_session_policy::SessionPolicy::Alpha30.model_inputs() - 1;
        let _ = owner
            .prepare_inventory(InventoryAction::Click {
                slot: 1,
                button: ClickButton::Left,
            })
            .map_err(|error| format!("{error:?}"))?
            .commit();
        assert_eq!(owner.accepted_actions(), 245_760);
        let before = (
            owner.cursor(),
            owner.actor().map_err(|e| format!("{e:?}"))?.revision,
        );
        assert!(matches!(
            owner.prepare_inventory(InventoryAction::Click {
                slot: 1,
                button: ClickButton::Left
            }),
            Err(FractionalError::ActionLimit)
        ));
        assert_eq!(
            (
                owner.cursor(),
                owner.actor().map_err(|e| format!("{e:?}"))?.revision
            ),
            before
        );
        Ok(())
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
        assert_eq!(
            failed.error,
            FractionalRetirementError::Actor(ActorError::InvalidHandle)
        );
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

    #[test]
    fn failed_actor_retirement_retains_motion_cursor_and_clock_for_recovery() -> Result<(), String>
    {
        let mut owner = fixture()?;
        owner
            .enable_motion(MotionProfile::new(0.5, 0.125, 1.0, 4.0).map_err(|e| format!("{e:?}"))?)
            .map_err(|e| format!("{e:?}"))?;
        owner
            .prepare_inventory(InventoryAction::Click {
                slot: 0,
                button: ClickButton::Left,
            })
            .map_err(|e| format!("{e:?}"))?
            .commit();
        owner
            .prepare_motion_controls(GroundControls {
                jump_requested: true,
                ..GroundControls::default()
            })
            .map_err(|e| format!("{e:?}"))?
            .commit();
        owner
            .prepare_motion_step(1, 0, 1, [0.1, 0.0], 256)
            .map_err(|e| format!("{e:?}"))?
            .commit();
        let before = owner.motion_snapshot();
        let foreign = Actors::new(ActorLimits {
            maximum_actors: 0,
            maximum_inventory_slots: 36,
            maximum_stack_count: 8,
        })
        .map_err(|e| format!("{e:?}"))?;
        let real = std::mem::replace(&mut owner.actors, foreign);
        let failed = owner
            .into_motion_session_parts()
            .err()
            .ok_or("expected actor retirement refusal")?;
        assert_eq!(
            failed.error,
            FractionalRetirementError::Actor(ActorError::InvalidHandle)
        );
        let mut owner = failed.owner;
        assert_eq!(owner.motion_snapshot(), before);
        assert_eq!(owner.motion_tick(), Some(1));
        assert_eq!(owner.cursor().map(Stack::count), Some(8));
        owner.actors = real;
        let parts = owner
            .into_motion_session_parts()
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(parts.motion, before);
        assert_eq!(parts.cursor.cursor().map(Stack::count), Some(8));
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

enum SurvivalInventoryInner<'a> {
    Standard(PreparedActorInventory<'a>),
    Spilled(crate::actors::PreparedActorReplacement<'a>),
}
impl std::fmt::Debug for SurvivalInventoryInner<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Standard(p) => f.debug_tuple("Standard").field(p).finish(),
            Self::Spilled(p) => f.debug_tuple("Spilled").field(&p.report()).finish(),
        }
    }
}
impl SurvivalInventoryInner<'_> {
    fn inventory(&self) -> &Inventory {
        match self {
            Self::Standard(p) => p.inventory(),
            Self::Spilled(p) => p.inventory(),
        }
    }
    fn cursor(&self) -> Option<Stack> {
        match self {
            Self::Standard(p) => p.cursor(),
            Self::Spilled(p) => p.cursor(),
        }
    }
    fn menu_revision(&self) -> u64 {
        match self {
            Self::Standard(p) => p.menu_revision(),
            Self::Spilled(p) => p.report().menu_revision,
        }
    }
    fn actor_revision(&self) -> u64 {
        match self {
            Self::Standard(p) => p.actor_revision(),
            Self::Spilled(p) => p.report().revision,
        }
    }
    fn commit(self) -> ActorInventoryReport {
        match self {
            Self::Standard(p) => p.commit(),
            Self::Spilled(p) => p.commit(),
        }
    }
}

#[must_use = "admit preview output then commit or discard without mutation"]
#[derive(Debug)]
pub struct PreparedSurvivalInventory<'a> {
    prepared: SurvivalInventoryInner<'a>,
    actions: &'a mut u32,
    next_actions: u32,
    resource: Option<crate::mining_resources::PreparedResourceTransition<'a>>,
    _world: &'a ChunkEditor,
    ground: Option<&'a mut ironleaf_sim::ground_items::GroundItems>,
    next_ground: Option<ironleaf_sim::ground_items::GroundItems>,
    dropped: Vec<ironleaf_sim::ground_items::GroundItem>,
}
impl PreparedSurvivalInventory<'_> {
    pub fn inventory(&self) -> &Inventory {
        self.prepared.inventory()
    }
    pub fn cursor(&self) -> Option<Stack> {
        self.prepared.cursor()
    }
    pub fn dropped(&self) -> &[ironleaf_sim::ground_items::GroundItem] {
        &self.dropped
    }
    pub fn menu_revision(&self) -> u64 {
        self.prepared.menu_revision()
    }
    pub fn actor_revision(&self) -> u64 {
        self.prepared.actor_revision()
    }
    pub fn commit(self) -> ActorInventoryReport {
        let report = self.prepared.commit();
        if let (Some(ground), Some(next_ground)) = (self.ground, self.next_ground) {
            *ground = next_ground;
        }
        if let Some(resource) = self.resource {
            resource.commit();
        }
        *self.actions = self.next_actions;
        report
    }
}

#[must_use = "recover the complete live survival owner after retirement rejection"]
pub struct FractionalRetirementFailure {
    pub owner: FractionalSurvival,
    pub error: FractionalRetirementError,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FractionalRetirementError {
    Actor(ActorError),
    MotionCustodyRequired,
    ResourceCustodyRequired,
    ControlledCustodyRequired,
    ResourceSnapshot(crate::resource_custody::ResourceCustodyError),
}

/// Complete terminal handback. Identity remains an external authenticated host
/// assertion; this value supplies no save receipt or profile selection.
#[must_use = "retain or coherently checkpoint world, items, cursor, motion and resource budgets together"]
pub struct FractionalSessionParts {
    pub editor: ChunkEditor,
    pub actor: ActorState,
    pub cursor: InventorySession,
    pub motion: Option<MotionSnapshot>,
    pub resources: Option<crate::resource_custody::ResourceSessionSnapshot>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurvivalMotionReport {
    pub motion: MotionChangeReport,
    pub actor_revision: u64,
    pub world_revision: u64,
}

/// Geometry, physics and the existing actor owner are staged together. Keeping
/// the world borrowed prevents edits before publication. No fallible work or
/// callback remains after an output owner explicitly admits this preview.
#[must_use = "admit output before commit, or discard all staged movement unchanged"]
#[derive(Debug)]
pub struct PreparedSurvivalMotion<'a> {
    motion: PreparedMotionChange<'a>,
    actor: Option<PreparedActorPosition<'a>>,
    position: &'a mut [f64; 3],
    world: &'a ChunkEditor,
    report: SurvivalMotionReport,
    resource_tick: Option<ironleaf_sim::ground_items::PreparedGroundTick<'a>>,
    source_actor: ActorHandle,
    source_revision: u64,
    source_cell: BlockPos,
    source_tick: u64,
    source_grounded: bool,
}
impl PreparedSurvivalMotion<'_> {
    pub(crate) fn matches_mining_actor(&self, actor: ActorHandle) -> bool {
        self.source_actor == actor
    }
    pub(crate) fn matches_mining_source(
        &self,
        attempt: crate::action_sequence::BreakAttempt,
    ) -> bool {
        self.source_revision == attempt.actor_revision
            && self.world.revision() == attempt.world_revision
            && self.source_tick.checked_add(1) == Some(self.report.motion.tick)
            && match &self.actor {
                None => self.report.actor_revision == self.source_revision,
                Some(actor) => {
                    let report = actor.report();
                    report.handle == self.source_actor
                        && report.previous == self.source_cell
                        && self.source_revision.checked_add(1) == Some(report.revision)
                        && report.revision == self.report.actor_revision
                }
            }
    }
    pub(crate) fn preserves_mining_target(&self, target: BlockPos, allow_airborne: bool) -> bool {
        let report = self.report.motion;
        (allow_airborne
            || (self.source_grounded
                && report.snapshot.grounded
                && !report.jumped
                && !report.blocked_axes.iter().any(|blocked| *blocked)))
            && if self.world.is_disposable_region() {
                region_target_in_reach(
                    report.snapshot.position,
                    report.snapshot.controls.crouching,
                    target,
                )
            } else {
                fractional_target_in_reach(report.snapshot.position, target)
            }
    }
    pub fn preview(&self) -> SurvivalMotionReport {
        self.report
    }
    pub fn commit(self) -> SurvivalMotionReport {
        self.motion.commit();
        if let Some(actor) = self.actor {
            actor.commit();
        }
        *self.position = self.report.motion.snapshot.position;
        if let Some(tick) = self.resource_tick {
            tick.commit();
        }
        self.report
    }
    pub fn world_revision(&self) -> u64 {
        self.world.revision()
    }
}

/// Staged on the actual motion and mining owners; dropping preserves both.
#[must_use = "admit all output before committing movement and mining continuity"]
pub struct PreparedSurvivalMiningMotion<'a> {
    movement: PreparedSurvivalMotion<'a>,
    mining: Option<crate::mining_progress::PreparedMiningMotion<'a>>,
}
impl PreparedSurvivalMiningMotion<'_> {
    /// Consume an unadmitted preview without publishing either prepared owner.
    pub fn discard(self) {}
    pub fn preview(&self) -> SurvivalMotionReport {
        self.movement.preview()
    }
    pub fn commit(self) -> SurvivalMotionReport {
        let report = self.movement.commit();
        if let Some(mining) = self.mining {
            mining.commit();
        }
        report
    }
}

pub(crate) fn fractional_target_in_reach(position: [f64; 3], target: BlockPos) -> bool {
    [target.x, target.y, target.z]
        .into_iter()
        .zip(position)
        .all(|(cell, actual)| actual.is_finite() && (f64::from(cell) - actual).abs() <= 3.0)
}

pub(crate) fn region_target_in_reach(
    position: [f64; 3],
    crouching: bool,
    target: BlockPos,
) -> bool {
    if !position.iter().all(|v| v.is_finite()) {
        return false;
    }
    let eye = [
        position[0],
        position[1] + if crouching { 1.27 } else { 1.62 },
        position[2],
    ];
    let mins = [
        f64::from(target.x),
        f64::from(target.y),
        f64::from(target.z),
    ];
    let dist_sq: f64 = eye
        .into_iter()
        .zip(mins)
        .map(|(coord, min)| {
            let delta = coord - coord.clamp(min, min + 1.0);
            delta * delta
        })
        .sum();
    dist_sq <= 5.5 * 5.5
}

struct MotionRestore {
    profile: MotionProfile,
    snapshot: Option<MotionSnapshot>,
    tick: u64,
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
    actions: u32,
    policy: ironleaf_session_policy::SessionPolicy,
    inventory_session: InventorySession,
    inventory_layout: InventoryLayout,
    motion: Option<PlayerMotionState>,
    resources: Option<resources::OwnedResources>,
    controlled: Option<controlled::OwnedSurvival>,
}
impl FractionalSurvival {
    /// Terminal handback preserves all item custody, including a cursor that
    /// could not be returned to storage on disconnect. Rejection returns self.
    #[allow(clippy::result_large_err)]
    pub fn into_session_parts(
        mut self,
    ) -> Result<(ChunkEditor, ActorState, InventorySession), FractionalRetirementFailure> {
        if self.controlled.is_some() {
            return Err(FractionalRetirementFailure {
                owner: self,
                error: FractionalRetirementError::ControlledCustodyRequired,
            });
        }
        if self.resources.is_some() {
            return Err(FractionalRetirementFailure {
                owner: self,
                error: FractionalRetirementError::ResourceCustodyRequired,
            });
        }
        if self.motion.is_some() {
            return Err(FractionalRetirementFailure {
                owner: self,
                error: FractionalRetirementError::MotionCustodyRequired,
            });
        }
        let actor = match self.actors.retire(self.handle) {
            Ok(actor) => actor,
            Err(error) => {
                return Err(FractionalRetirementFailure {
                    owner: self,
                    error: FractionalRetirementError::Actor(error),
                });
            }
        };
        Ok((self.editor, actor, self.inventory_session))
    }
    #[allow(clippy::result_large_err)]
    pub fn into_motion_session_parts(
        mut self,
    ) -> Result<FractionalSessionParts, FractionalRetirementFailure> {
        if self.controlled.is_some() {
            return Err(FractionalRetirementFailure {
                owner: self,
                error: FractionalRetirementError::ControlledCustodyRequired,
            });
        }
        if let Err(error) = resources::drain_region_table_for_retirement(&mut self) {
            return Err(FractionalRetirementFailure { owner: self, error });
        }
        let resources = match self.resource_snapshot() {
            Ok(value) => value,
            Err(error) => {
                return Err(FractionalRetirementFailure {
                    owner: self,
                    error: FractionalRetirementError::ResourceSnapshot(error),
                });
            }
        };
        let actor = match self.actors.retire(self.handle) {
            Ok(actor) => actor,
            Err(error) => {
                return Err(FractionalRetirementFailure {
                    owner: self,
                    error: FractionalRetirementError::Actor(error),
                });
            }
        };
        Ok(FractionalSessionParts {
            editor: self.editor,
            actor,
            cursor: self.inventory_session,
            motion: self.motion.map(|motion| motion.snapshot()),
            resources,
        })
    }
    /// Legacy world-only handback cannot discard resource accounting or items.
    /// Resource owners must use the complete session handback instead.
    #[allow(clippy::result_large_err)]
    pub fn into_world_editor(self) -> Result<ChunkEditor, Self> {
        if self.resources.is_some() || self.controlled.is_some() {
            return Err(self);
        }
        Ok(self.editor)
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
            None,
            None,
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
        Self::restore_inner(
            editor,
            actor,
            inventory_session,
            context,
            fill,
            item,
            true,
            None,
            None,
        )
    }
    /// Explicit profile-bearing restore of exact optional motion, using the same
    /// bounded item/layout checks as the legacy path. Missing motion initializes
    /// contact at the legacy centered position; no items or input edge refill.
    /// This consumes private staging, including on failure. Keep the authoritative
    /// terminal owner while projecting; resource custody is explicitly unsupported.
    pub fn restore_with_motion(
        parts: FractionalSessionParts,
        context: FlatContext,
        fill: BlockState,
        item: ItemId,
        profile: MotionProfile,
        trusted_tick: u64,
    ) -> Result<Self, FractionalError> {
        if parts.resources.is_some() {
            return Err(FractionalError::ResourceModeRequired);
        }
        Self::restore_inner(
            parts.editor,
            parts.actor,
            parts.cursor,
            context,
            fill,
            item,
            true,
            Some(MotionRestore {
                profile,
                snapshot: parts.motion,
                tick: trusted_tick,
            }),
            None,
        )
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
        motion_restore: Option<MotionRestore>,
        resources: Option<resources::OwnedResources>,
    ) -> Result<Self, FractionalError> {
        if editor.default_state() == fill
            || !matches!(actor.inventory.slots().len(), 36 | 41)
            || actor.inventory.max_count()
                != resources
                    .as_ref()
                    .map_or(8, |value| value.config.profile().resource_stack_limit())
        {
            return Err(FractionalError::InvalidStarter);
        }
        if let Some(resource) = &resources {
            if resource.config.profile().material() != fill
                || resource.config.profile().resource() != item
            {
                return Err(FractionalError::InvalidStarter);
            }
            resource
                .ledger
                .validate_with_table(
                    crate::mining_resources::ResourceView {
                        editor: &editor,
                        inventory: &actor.inventory,
                        cursor: inventory_session.cursor(),
                        ground: resource.ground.items(),
                    },
                    resource.table_cells(),
                )
                .map_err(FractionalError::Resource)?;
        } else {
            let mut total = 0u32;
            for stack in actor
                .inventory
                .slots()
                .iter()
                .copied()
                .chain([inventory_session.cursor()])
                .flatten()
            {
                if stack.item() != item || stack.count() > 8 || stack.wear().is_some() {
                    return Err(FractionalError::InvalidStarter);
                }
                total = total
                    .checked_add(stack.count())
                    .ok_or(FractionalError::InvalidStarter)?;
            }
            if total > 8 {
                return Err(FractionalError::InvalidStarter);
            }
        }
        let inventory_layout = if actor.inventory.slots().len() == 41 {
            InventoryLayout::player_custody()
        } else {
            InventoryLayout::player_storage()
        };
        check_editor_boundary(&editor, context, actor.position)
            .map_err(|_| FractionalError::Boundary)?;
        let offset = if centered { 0.5 } else { 0.0 };
        let legacy_position = [
            f64::from(actor.position.x) + offset,
            f64::from(actor.position.y),
            f64::from(actor.position.z) + offset,
        ];
        let motion = match motion_restore {
            None => None,
            Some(restore) => Some(
                match restore.snapshot {
                    Some(snapshot) => {
                        if motion_cell(&editor, context, snapshot.position)? != actor.position {
                            return Err(FractionalError::Motion(MotionError::InvalidSnapshot));
                        }
                        PlayerMotionState::restore(
                            restore.profile,
                            snapshot,
                            restore.tick,
                            |cell| motion_occupancy(&editor, context, fill, cell),
                        )
                    }
                    None => PlayerMotionState::new(
                        restore.profile,
                        legacy_position,
                        restore.tick,
                        |cell| motion_occupancy(&editor, context, fill, cell),
                    ),
                }
                .map_err(FractionalError::Motion)?,
            ),
        };
        let position = motion
            .as_ref()
            .map_or(legacy_position, |state| state.snapshot().position);
        let ground_y = actor.position.y;
        let mut actors = Actors::new(ActorLimits {
            maximum_actors: 1,
            maximum_inventory_slots: 41,
            maximum_stack_count: actor.inventory.max_count(),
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
            motion,
            resources,
            controlled: None,
        };
        if owner.motion.is_none() {
            owner.inspect_cell(owner.cell(position)?)?;
        }
        Ok(owner)
    }
    /// Only a fresh, unchanged operator owner may opt into explicit physics.
    /// There is no default profile and no packet route that selects this mode.
    pub fn enable_motion(&mut self, profile: MotionProfile) -> Result<(), FractionalError> {
        if self.actions != 0 || self.motion.is_some() {
            return Err(FractionalError::Unsupported);
        }
        let motion = PlayerMotionState::new(
            profile,
            self.position,
            self.resources.as_ref().map_or_else(
                || self.controlled.as_ref().map_or(0, |value| value.tick()),
                |value| value.ground.tick(),
            ),
            |cell| {
                motion_occupancy_policy(
                    &self.editor,
                    self.context,
                    self.fill,
                    self.controlled.as_ref().map(|value| value.profile()),
                    cell,
                )
            },
        )
        .map_err(FractionalError::Motion)?;
        self.motion = Some(motion);
        Ok(())
    }
    pub fn motion_snapshot(&self) -> Option<MotionSnapshot> {
        self.motion.as_ref().map(PlayerMotionState::snapshot)
    }
    pub fn motion_profile(&self) -> Option<MotionProfile> {
        self.motion.as_ref().map(PlayerMotionState::profile)
    }
    pub fn motion_tick(&self) -> Option<u64> {
        self.motion.as_ref().map(PlayerMotionState::tick)
    }
    pub fn prepare_motion_controls(
        &mut self,
        controls: GroundControls,
    ) -> Result<PreparedMotionChange<'_>, FractionalError> {
        let revision = self.actor().map_err(FractionalError::Actor)?.revision;
        self.revision(revision)?;
        self.motion
            .as_mut()
            .ok_or(FractionalError::Unsupported)?
            .prepare_controls(controls, |cell| {
                motion_occupancy_policy(
                    &self.editor,
                    self.context,
                    self.fill,
                    self.controlled.as_ref().map(|value| value.profile()),
                    cell,
                )
            })
            .map_err(FractionalError::Motion)
    }
    /// One trusted step, with current actor/world revisions checked before any
    /// geometry. Trusted physics does not consume a client/operator input slot.
    /// The enclosing host must bound its scheduler and admit output before commit.
    pub fn prepare_motion_step(
        &mut self,
        expected_actor: u64,
        expected_world: u64,
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
    ) -> Result<PreparedSurvivalMotion<'_>, FractionalError> {
        self.prepare_motion_step_inner(
            expected_actor,
            expected_world,
            next_tick,
            horizontal,
            maximum_queries,
            None,
        )
    }
    /// The controller supplies controls retained from its validated input stamp.
    /// The actual motion owner atomically validates them, steps, and restores the
    /// later accepted controls; no snapshot or tick reconstruction occurs.
    pub fn prepare_ordered_motion_step(
        &mut self,
        expected_actor: u64,
        expected_world: u64,
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
        controls: GroundControls,
    ) -> Result<PreparedSurvivalMotion<'_>, FractionalError> {
        if self.resources.is_none() {
            return Err(FractionalError::ResourceModeRequired);
        }
        self.prepare_motion_step_inner(
            expected_actor,
            expected_world,
            next_tick,
            horizontal,
            maximum_queries,
            Some(controls),
        )
    }
    fn prepare_motion_step_inner(
        &mut self,
        expected_actor: u64,
        expected_world: u64,
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
        controls: Option<GroundControls>,
    ) -> Result<PreparedSurvivalMotion<'_>, FractionalError> {
        self.revision(expected_actor)?;
        if self.editor.revision() != expected_world {
            return Err(FractionalError::StaleWorld);
        }
        let start = self.actor().map_err(FractionalError::Actor)?.position;
        let motion = self.motion.as_mut().ok_or(FractionalError::Unsupported)?;
        let source_tick = motion.tick();
        let source_grounded = motion.snapshot().grounded;
        if motion.snapshot().position != self.position {
            return Err(FractionalError::Motion(MotionError::InvalidSnapshot));
        }
        let prepared = match controls {
            Some(controls) => motion.prepare_ordered_step(
                next_tick,
                horizontal,
                controls,
                maximum_queries,
                |cell| {
                    motion_occupancy_policy(
                        &self.editor,
                        self.context,
                        self.fill,
                        self.controlled.as_ref().map(|value| value.profile()),
                        cell,
                    )
                },
            ),
            None => motion.prepare_step(next_tick, horizontal, maximum_queries, |cell| {
                motion_occupancy_policy(
                    &self.editor,
                    self.context,
                    self.fill,
                    self.controlled.as_ref().map(|value| value.profile()),
                    cell,
                )
            }),
        }
        .map_err(FractionalError::Motion)?;
        let motion_report = prepared.preview();
        let target = motion_cell(&self.editor, self.context, motion_report.snapshot.position)?;
        let actor = if start == target {
            None
        } else {
            Some(
                self.actors
                    .prepare_position(self.handle, expected_actor, start, target)
                    .map_err(FractionalError::Position)?,
            )
        };
        let actor_revision = actor
            .as_ref()
            .map_or(expected_actor, |prepared| prepared.report().revision);
        Ok(PreparedSurvivalMotion {
            motion: prepared,
            actor,
            position: &mut self.position,
            world: &self.editor,
            report: SurvivalMotionReport {
                motion: motion_report,
                actor_revision,
                world_revision: expected_world,
            },
            resource_tick: match self.resources.as_mut() {
                Some(value) => Some(value.ground.prepare_tick(next_tick)),
                None => self
                    .controlled
                    .as_mut()
                    .map(|value| value.prepare_tick(next_tick)),
            }
            .transpose()
            .map_err(FractionalError::Ground)?,
            source_actor: self.handle,
            source_revision: expected_actor,
            source_cell: start,
            source_tick,
            source_grounded,
        })
    }
    pub fn prepare_motion_step_with_mining<'a>(
        &'a mut self,
        progress: &'a mut crate::mining_progress::MiningProgress,
        revisions: (u64, u64),
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
        controls: Option<GroundControls>,
    ) -> Result<PreparedSurvivalMiningMotion<'a>, FractionalError> {
        let resource = self
            .resources
            .as_ref()
            .ok_or(FractionalError::ResourceModeRequired)?;
        if progress.profile() != resource.config.profile()
            || progress.timing() != resource.config.timing()
        {
            return Err(FractionalError::InvalidStarter);
        }
        // This witness validates the original tool, target, revisions, sequence
        // and clock before the actual owners are exclusively borrowed.
        let witness = progress.pickup_witness(&self.actors, &self.editor, &resource.ground);
        if self.motion_tick() != Some(resource.ground.tick()) {
            return Err(FractionalError::InvalidStarter);
        }
        let movement = self.prepare_motion_step_inner(
            revisions.0,
            revisions.1,
            next_tick,
            horizontal,
            maximum_queries,
            controls,
        )?;
        let mining = progress
            .prepare_motion_continuity(witness, &movement)
            .map_err(|_| FractionalError::InvalidStarter)?;
        Ok(PreparedSurvivalMiningMotion { movement, mining })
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
        if self.controlled.is_some() {
            return Err(FractionalError::ResourceModeRequired);
        }
        let revision = self.actor().map_err(FractionalError::Actor)?.revision;
        self.revision(revision)?;
        let next_actions = self
            .actions
            .checked_add(1)
            .ok_or(FractionalError::ActionLimit)?;
        let expected_menu_revision = self.inventory_session.revision();
        let layout = self.inventory_layout();
        if self.editor.is_disposable_region()
            && self.resources.is_some()
            && matches!(action, InventoryAction::Close)
        {
            let mut probe_inv = self
                .actor()
                .map_err(FractionalError::Actor)?
                .inventory
                .clone();
            let mut probe_session = self.inventory_session.clone();
            if matches!(
                probe_session.prepare(
                    &mut probe_inv,
                    layout,
                    expected_menu_revision,
                    action,
                    layout.slot_count(),
                ),
                Err(InventoryTransactionError::CursorReturnCapacity
                    | InventoryTransactionError::CraftingReturnCapacity)
            ) {
                let anchor = self.cell(self.position)?;
                let mut candidate_inv = self
                    .actor()
                    .map_err(FractionalError::Actor)?
                    .inventory
                    .clone();
                let (candidate_session, next_ground, dropped) = {
                    let resource = self
                        .resources
                        .as_ref()
                        .ok_or(FractionalError::ResourceModeRequired)?;
                    resources::spill_player_close(
                        &mut candidate_inv,
                        &self.inventory_session,
                        &resource.ground,
                        resource.config,
                        anchor,
                        expected_menu_revision,
                        layout,
                    )?
                };
                let prepared = self
                    .actors
                    .prepare_replacement(
                        self.handle,
                        revision,
                        &mut self.inventory_session,
                        expected_menu_revision,
                        candidate_inv,
                        candidate_session,
                        layout.slot_count(),
                    )
                    .map_err(|error| match error {
                        ActorInventoryError::Actor(error) => FractionalError::Actor(error),
                        ActorInventoryError::Transaction(error) => {
                            FractionalError::InventoryTransaction(error)
                        }
                    })?;
                let resource = self
                    .resources
                    .as_mut()
                    .ok_or(FractionalError::ResourceModeRequired)?;
                let table_cells = resource
                    .region_table
                    .as_ref()
                    .map_or(&[][..], |t| t.cells.cells().as_slice());
                let ledger = resource
                    .ledger
                    .prepare_transition_with_table(
                        resource.ledger.revision(),
                        crate::mining_resources::ResourceEffect::Conserve,
                        crate::mining_resources::ResourceView {
                            editor: &self.editor,
                            inventory: prepared.inventory(),
                            cursor: prepared.cursor(),
                            ground: next_ground.items(),
                        },
                        table_cells,
                    )
                    .map_err(FractionalError::Resource)?;
                return Ok(PreparedSurvivalInventory {
                    prepared: SurvivalInventoryInner::Spilled(prepared),
                    actions: &mut self.actions,
                    next_actions,
                    resource: Some(ledger),
                    _world: &self.editor,
                    ground: Some(&mut resource.ground),
                    next_ground: Some(next_ground),
                    dropped,
                });
            }
        }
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
        let (resource, ground) = match &mut self.resources {
            Some(value) => {
                let table_cells = value
                    .region_table
                    .as_ref()
                    .map_or(&[][..], |t| t.cells.cells().as_slice());
                let resource = value
                    .ledger
                    .prepare_transition_with_table(
                        value.ledger.revision(),
                        crate::mining_resources::ResourceEffect::Conserve,
                        crate::mining_resources::ResourceView {
                            editor: &self.editor,
                            inventory: prepared.inventory(),
                            cursor: prepared.cursor(),
                            ground: value.ground.items(),
                        },
                        table_cells,
                    )
                    .map_err(FractionalError::Resource)?;
                (Some(resource), Some(&mut value.ground))
            }
            None => (None, None),
        };
        Ok(PreparedSurvivalInventory {
            prepared: SurvivalInventoryInner::Standard(prepared),
            actions: &mut self.actions,
            next_actions,
            resource,
            _world: &self.editor,
            ground,
            next_ground: None,
            dropped: Vec::new(),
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
    pub fn accepted_actions(&self) -> u32 {
        self.actions
    }
    fn failure(&self, error: FractionalError) -> FractionalFailure {
        FractionalFailure {
            error,
            correction: self.position,
        }
    }
    fn cell(&self, p: [f64; 3]) -> Result<BlockPos, FractionalError> {
        if self.motion.is_some() {
            return motion_cell(&self.editor, self.context, p);
        }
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
        check_editor_boundary(&self.editor, self.context, cell)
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
        let support = self
            .editor
            .block(below)
            .map_err(|_| FractionalError::Boundary)?;
        if !self.controlled.as_ref().map_or_else(
            || {
                support == self.fill
                    || (self.editor.is_disposable_region()
                        && crate::normal_region::protected_terrain_state_id(support).is_some())
            },
            |value| value.profile().solid(support),
        ) {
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
            if self.motion.is_some() {
                return Err(FractionalError::Unsupported);
            }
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
        check_editor_boundary(&self.editor, self.context, p)
            .map_err(|_| FractionalError::Boundary)?;
        let in_reach = if self.editor.is_disposable_region() {
            region_target_in_reach(
                self.position,
                self.motion
                    .as_ref()
                    .is_some_and(|m| m.snapshot().controls.crouching),
                p,
            )
        } else {
            fractional_target_in_reach(self.position, p)
        };
        if !in_reach {
            return Err(FractionalError::Reach);
        }
        Ok(())
    }
    fn check_placement(
        &self,
        actor_revision: u64,
        world_revision: u64,
        p: BlockPos,
        expected: BlockState,
    ) -> Result<(), FractionalError> {
        self.target(actor_revision, world_revision, p)?;
        let feet = self.cell(self.position)?;
        let overlaps = if let Some(motion) = &self.motion {
            let position = self.position;
            f64::from(p.x) < position[0] + 0.3
                && f64::from(p.x) + 1.0 > position[0] - 0.3
                && f64::from(p.z) < position[2] + 0.3
                && f64::from(p.z) + 1.0 > position[2] - 0.3
                && f64::from(p.y) < position[1] + motion.snapshot().controls.body_height()
                && f64::from(p.y) + 1.0 > position[1]
        } else {
            p.x == feet.x && p.z == feet.z && (p.y == feet.y || Some(p.y) == feet.y.checked_add(1))
        };
        if overlaps {
            return Err(FractionalError::Occupied);
        }
        let replaceable = self.editor.entry_ceiling()
            == crate::edit_owner::FULL_DEPTH_REGION_ENTRIES
            && crate::normal_region::is_region_replaceable(expected);
        if expected != self.editor.default_state() && !replaceable {
            return Err(FractionalError::InvalidStarter);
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
        if self.controlled.is_some() {
            return Err(self.failure(FractionalError::ResourceModeRequired));
        }
        if self.resources.is_some() {
            let correction = self.position;
            return self
                .prepare_resource_placement(actor_revision, world_revision, p, expected, slot)
                .map(|guard| guard.commit())
                .map_err(|error| FractionalFailure { error, correction });
        }
        let result = (|| {
            self.check_placement(actor_revision, world_revision, p, expected)?;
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
            let (candidate, event, _, _) = staged.into_parts();
            let motion = match self.motion.as_mut() {
                Some(motion) => Some(
                    motion
                        .prepare_world_reconciliation(|cell| {
                            motion_occupancy(&candidate, self.context, self.fill, cell)
                        })
                        .map_err(FractionalError::Motion)?,
                ),
                None => None,
            };
            let debit = self
                .actors
                .prepare_debit(self.handle, actor_revision, slot, stack, self.item, 1, 41)
                .map_err(FractionalError::Debit)?;
            let report = debit.commit();
            if let Some(motion) = motion {
                motion.commit();
            }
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
        if self.controlled.is_some() {
            return Err(self.failure(FractionalError::ResourceModeRequired));
        }
        if self.resources.is_some() {
            return Err(self.failure(FractionalError::ResourceModeRequired));
        }
        let result = (|| {
            self.target(actor_revision, world_revision, p)?;
            let feet = self.cell(self.position)?;
            if self.motion.is_none()
                && p.x == feet.x
                && p.z == feet.z
                && Some(p.y) == feet.y.checked_sub(1)
            {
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
            let motion = match self.motion.as_mut() {
                Some(motion) => Some(
                    motion
                        .prepare_world_reconciliation(|cell| {
                            motion_occupancy(&candidate, self.context, self.fill, cell)
                        })
                        .map_err(FractionalError::Motion)?,
                ),
                None => None,
            };
            if let Some(motion) = motion {
                motion.commit();
            }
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

    /// Shift the streaming overworld window atomically across `ChunkEditor` and
    /// `MiningResources`, keeping exact conservation across unloaded/entering chunks.
    pub fn shift_streaming_window(
        &mut self,
        new_center: ironleaf_model::ChunkPos,
        leaving: &[ironleaf_model::ChunkPos],
        entering: Vec<ironleaf_world::ChunkSnapshot>,
    ) -> Result<(), FractionalError> {
        let (removed, added) = self
            .editor
            .shift_streaming_window(new_center, leaving, entering)
            .map_err(|error| FractionalError::Edit(StagedEditError::Edit(error)))?;
        if let Some(resources) = self.resources.as_mut() {
            resources
                .ledger
                .rebalance_streamed_chunks(removed, added)
                .map_err(FractionalError::Resource)?;
        }
        Ok(())
    }
}

pub(crate) fn motion_cell(
    editor: &ChunkEditor,
    context: FlatContext,
    position: [f64; 3],
) -> Result<BlockPos, FractionalError> {
    if position.iter().any(|coordinate| !coordinate.is_finite()) {
        return Err(FractionalError::NonFinite);
    }
    if position.iter().any(|coordinate| {
        coordinate.floor() < f64::from(i32::MIN) || coordinate.floor() > f64::from(i32::MAX)
    }) {
        return Err(FractionalError::Boundary);
    }
    let cell = BlockPos {
        x: position[0].floor() as i32,
        y: position[1].floor() as i32,
        z: position[2].floor() as i32,
    };
    check_editor_boundary(editor, context, cell).map_err(|_| FractionalError::Boundary)?;
    Ok(cell)
}

pub(crate) fn check_editor_boundary(
    editor: &ChunkEditor,
    context: FlatContext,
    cell: BlockPos,
) -> Result<(), crate::survival_slice::SurvivalSliceError> {
    let chunk = if editor.is_disposable_region() {
        let chunk = ironleaf_world::chunk_position(cell);
        if !editor.contains_chunk(chunk) {
            return Err(crate::survival_slice::SurvivalSliceError::OutsideChunk);
        }
        chunk
    } else {
        editor.position()
    };
    check_survival_boundary(chunk, context, cell)
}

/// Reuse the original controlled collision classifier for an owner-bound
/// shared-motion candidate. This does not qualify a profile or admit motion.
pub(crate) fn shared_controlled_occupancy(
    editor: &ChunkEditor,
    context: FlatContext,
    profile: crate::survival_resources::SurvivalResourceProfile,
    cell: BlockPos,
) -> Option<bool> {
    controlled::controlled_occupancy(editor, context, profile, cell)
}

/// The same bounded legacy/preview collision query used by authoritative steps.
/// An absent, out-of-height, or unsupported cell is unavailable.
pub fn motion_occupancy(
    editor: &ChunkEditor,
    context: FlatContext,
    fill: BlockState,
    cell: BlockPos,
) -> Option<bool> {
    if cell.y < context.minimum_y || cell.y > context.maximum_y {
        return None;
    }
    match editor.block(cell).ok()? {
        state if state == editor.default_state() => Some(false),
        state if state == fill => Some(true),
        crate::normal_region::SHORT_GRASS if editor.is_disposable_region() => Some(false),
        state
            if editor.is_disposable_region()
                && crate::normal_region::protected_terrain_state_id(state).is_some() =>
        {
            Some(true)
        }
        _ => None,
    }
}

fn motion_occupancy_policy(
    editor: &ChunkEditor,
    context: FlatContext,
    fill: BlockState,
    controlled: Option<crate::survival_resources::SurvivalResourceProfile>,
    cell: BlockPos,
) -> Option<bool> {
    match controlled {
        Some(profile) => controlled::controlled_occupancy(editor, context, profile, cell),
        None => motion_occupancy(editor, context, fill, cell),
    }
}

#[cfg(test)]
#[test]
fn vegetation_collision_keeps_short_grass_passable_across_the_seam() -> Result<(), String> {
    use crate::normal_region::{AIR, GRASS, OAK_LEAVES, OAK_LOG, SHORT_GRASS, SURFACE};
    use ironleaf_model::ChunkPos;
    use ironleaf_world::{ChunkSnapshot, local_position};
    let show = |error: &dyn std::fmt::Debug| format!("{error:?}");
    let center = ChunkPos { x: 0, z: 0 };
    let floor = (14..=18).map(|x| (BlockPos { x, y: 0, z: 8 }, GRASS));
    let log = BlockPos { x: 18, y: 1, z: 8 };
    let leaves = BlockPos { x: 17, y: 2, z: 8 };
    let grass = BlockPos { x: 16, y: 1, z: 8 };
    let cells: Vec<_> = floor
        .chain([(log, OAK_LOG), (leaves, OAK_LEAVES), (grass, SHORT_GRASS)])
        .collect();
    let snapshots = (-1..=1)
        .flat_map(|z| (-1..=1).map(move |x| ChunkPos { x, z }))
        .map(|position| ChunkSnapshot {
            position,
            default_state: AIR,
            entries: cells
                .iter()
                .filter(|(pos, _)| ironleaf_world::chunk_position(*pos) == position)
                .map(|&(pos, state)| (local_position(pos), state))
                .collect(),
        })
        .collect();
    let editor = ChunkEditor::new_disposable_region(center, snapshots, 16).map_err(|e| show(&e))?;
    let context = FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: -64,
        maximum_y: 319,
    };
    let occupies = |pos| motion_occupancy(&editor, context, SURFACE, pos);
    assert_eq!(occupies(grass), Some(false));
    assert_eq!(occupies(log), Some(true));
    assert_eq!(occupies(leaves), Some(true));
    let profile = MotionProfile::new(0.42, 0.08, 0.98, 4.0).map_err(|e| show(&e))?;
    let mut player =
        PlayerMotionState::new(profile, [15.5, 1.0, 8.5], 0, occupies).map_err(|e| show(&e))?;
    for tick in 1..=6 {
        player
            .prepare_step(tick, [0.3, 0.0], 256, occupies)
            .map_err(|e| show(&e))?
            .commit();
    }
    let position = player.snapshot().position;
    assert!(position[0] > 16.5, "short grass stopped the player");
    assert!(
        position[0] <= 16.7 + f64::EPSILON * 16.0,
        "leaves did not block the player"
    );
    assert_eq!(position[1], 1.0);
    Ok(())
}
