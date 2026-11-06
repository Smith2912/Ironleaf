//! Original bounded actor custody for trusted callers, without network identity.
pub use crate::actor_checkpoint::{ActorCheckpointError, PreparedActorsCheckpoint};
use crate::{movement::move_session_point, session::WorldSession};
use ironleaf_model::{BlockPos, BlockState};
use ironleaf_sim::inventory::{
    InventoryAction, InventoryExtraction, InventoryLayout, InventorySession,
    InventoryTransactionError, ItemId, PreparedInventoryExtraction, PreparedInventoryRevision,
    PreparedInventoryTransaction, Stack, ToolWear,
};
use ironleaf_sim::{
    inventory::{Inventory, InventoryError, TransferEvent},
    movement::{MotionDelta, MotionError, MotionLimits, MotionReport},
};
use ironleaf_storage::{
    actors::{
        ActorRecord, ActorRecordError, ActorRecordLimits, StoredActor, StoredStack, StoredToolWear,
        validate_actor_record,
    },
    host::StoredActors,
};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_OWNER_ID: AtomicU64 = AtomicU64::new(1);

#[cfg(test)]
mod controlled_replacement_contract {
    use super::*;
    #[test]
    fn prepared_replacement_checks_actor_menu_counters_and_discards_dirty_state()
    -> Result<(), String> {
        let show = |error| format!("{error:?}");
        let mut actors = Actors::new(ActorLimits {
            maximum_actors: 1,
            maximum_inventory_slots: 2,
            maximum_stack_count: 8,
        })
        .map_err(show)?;
        let mut inventory = Inventory::new(2, 2, 8).map_err(|error| format!("{error:?}"))?;
        inventory
            .set_slot(
                0,
                Some(Stack::new(ItemId(9), 2).map_err(|error| format!("{error:?}"))?),
            )
            .map_err(|error| format!("{error:?}"))?;
        let handle = actors
            .admit(ActorState {
                position: BlockPos { x: 0, y: 1, z: 0 },
                inventory,
            })
            .map_err(|error| format!("{:?}", error.error))?;
        actors.dirty = false;
        let mut session = InventorySession::new();
        let original = actors.view(handle).map_err(show)?.inventory.clone();
        let change = actors.change_revision;
        let mut candidate = original.clone();
        let mut candidate_session = session.clone();
        candidate_session
            .prepare(
                &mut candidate,
                InventoryLayout::new(2, 0..2, 0..2).map_err(|error| format!("{error:?}"))?,
                0,
                InventoryAction::Click {
                    slot: 0,
                    button: ironleaf_sim::inventory::ClickButton::Right,
                },
                2,
            )
            .map_err(|error| format!("{error:?}"))?
            .commit();
        let staged = actors
            .prepare_replacement(
                handle,
                0,
                &mut session,
                0,
                candidate.clone(),
                candidate_session.clone(),
                2,
            )
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(staged.report().revision, 1);
        assert_eq!(staged.cursor().map(Stack::count), Some(1));
        drop(staged);
        assert_eq!(actors.view(handle).map_err(show)?.inventory, &original);
        assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
        assert_eq!(actors.change_revision, change);
        assert!(!actors.dirty);
        assert_eq!(session.revision(), 0);
        assert_eq!(session.cursor(), None);
        assert!(
            actors
                .prepare_replacement(
                    handle,
                    1,
                    &mut session,
                    0,
                    candidate.clone(),
                    candidate_session.clone(),
                    2
                )
                .is_err()
        );
        assert!(
            actors
                .prepare_replacement(
                    handle,
                    0,
                    &mut session,
                    1,
                    candidate.clone(),
                    candidate_session.clone(),
                    2
                )
                .is_err()
        );
        assert!(
            actors
                .prepare_replacement(
                    handle,
                    0,
                    &mut session,
                    0,
                    candidate.clone(),
                    InventorySession::new(),
                    2
                )
                .is_err()
        );
        assert!(
            actors
                .prepare_replacement(
                    handle,
                    0,
                    &mut session,
                    0,
                    candidate.clone(),
                    candidate_session.clone(),
                    1
                )
                .is_err()
        );
        actors.change_revision = u64::MAX;
        assert!(
            actors
                .prepare_replacement(
                    handle,
                    0,
                    &mut session,
                    0,
                    candidate.clone(),
                    candidate_session.clone(),
                    2
                )
                .is_err()
        );
        assert_eq!(actors.view(handle).map_err(show)?.inventory, &original);
        assert_eq!(actors.view(handle).map_err(show)?.revision, 0);
        assert_eq!(session.revision(), 0);
        assert!(!actors.dirty);
        actors.change_revision = change;
        actors
            .prepare_replacement(handle, 0, &mut session, 0, candidate, candidate_session, 2)
            .map_err(|error| format!("{error:?}"))?
            .commit();
        assert_eq!(actors.view(handle).map_err(show)?.revision, 1);
        assert_eq!(session.revision(), 1);
        assert_eq!(session.cursor().map(Stack::count), Some(1));
        assert!(actors.dirty);
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorLimits {
    pub maximum_actors: usize,
    pub maximum_inventory_slots: usize,
    pub maximum_stack_count: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ActorState {
    pub position: BlockPos,
    pub inventory: Inventory,
}
pub type ActorAdmission = ActorState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorHandle {
    owner: u64,
    slot: usize,
    generation: u64,
}
impl ActorHandle {
    pub fn slot(self) -> usize {
        self.slot
    }
    pub fn generation(self) -> u64 {
        self.generation
    }
}

#[derive(Debug)]
pub struct ActorView<'a> {
    pub position: BlockPos,
    pub revision: u64,
    pub inventory: &'a Inventory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorError {
    InvalidLimits,
    AllocationCapacity,
    OwnerExhausted,
    Capacity,
    GenerationExhausted,
    InvalidHandle,
    InventoryCapacity,
    CountCapacity,
    RevisionMismatch { expected: u64, actual: u64 },
    RevisionOverflow,
    ChangeRevisionOverflow,
    Motion(MotionError),
    Inventory(InventoryError),
}

#[must_use = "recover the incoming actor and its inventory on failed admission"]
#[derive(Debug)]
pub struct ActorAdmissionError {
    pub actor: ActorAdmission,
    pub error: ActorError,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorMotionReport {
    pub revision: u64,
    pub motion: MotionReport,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorTransferReport {
    pub revision: u64,
    pub transfer: TransferEvent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorPositionError {
    Actor(ActorError),
    PositionMismatch {
        expected: BlockPos,
        actual: BlockPos,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorPositionReport {
    pub handle: ActorHandle,
    pub previous: BlockPos,
    pub position: BlockPos,
    pub revision: u64,
    pub change_revision: u64,
}

/// Trusted host position commit; geometry and authorization are separate policy.
/// Dropping this exclusively borrowed guard leaves every live field unchanged.
#[must_use = "commit explicitly or drop to preserve the live actor"]
#[derive(Debug)]
pub struct PreparedActorPosition<'a> {
    actor: &'a mut ResidentActor,
    change_revision: &'a mut u64,
    dirty: &'a mut bool,
    report: ActorPositionReport,
}
impl PreparedActorPosition<'_> {
    pub fn report(&self) -> ActorPositionReport {
        self.report
    }
    /// Preparation completed every check; commit uses direct references without
    /// lookup, allocation, callback or a fallible operation.
    pub fn commit(self) -> ActorPositionReport {
        self.actor.state.position = self.report.position;
        self.actor.revision = self.report.revision;
        *self.change_revision = self.report.change_revision;
        *self.dirty = true;
        self.report
    }
}
/// One trusted requested position; this is not geometry or network authorization.
#[derive(Debug, Clone, Copy)]
pub struct ActorPositionRequest {
    pub handle: ActorHandle,
    pub expected_revision: u64,
    pub expected_position: BlockPos,
    pub target: BlockPos,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorBatchPositionError {
    Empty,
    TooMany,
    Duplicate,
    Position(ActorPositionError),
}
/// At most two actual actors borrowed from one owner. No actor changes on drop.
#[must_use = "commit explicitly or drop to preserve both live actors"]
#[derive(Debug)]
pub struct PreparedActorsPositions<'a> {
    first: &'a mut ResidentActor,
    second: Option<(&'a mut ResidentActor, ActorPositionReport)>,
    change_revision: &'a mut u64,
    dirty: &'a mut bool,
    first_report: ActorPositionReport,
}
impl PreparedActorsPositions<'_> {
    pub fn reports(&self) -> (ActorPositionReport, Option<ActorPositionReport>) {
        (
            self.first_report,
            self.second.as_ref().map(|(_, report)| *report),
        )
    }
    /// All checks precede this bounded, allocation-free publication. This does
    /// not establish geometry, authentication or process-crash atomicity.
    pub fn commit(self) -> (ActorPositionReport, Option<ActorPositionReport>) {
        let second_report = self.second.as_ref().map(|(_, report)| *report);
        self.first.state.position = self.first_report.position;
        self.first.revision = self.first_report.revision;
        if let Some((actor, report)) = self.second {
            actor.state.position = report.position;
            actor.revision = report.revision;
        }
        *self.change_revision = second_report.unwrap_or(self.first_report).change_revision;
        *self.dirty = true;
        (self.first_report, second_report)
    }
}
const _: () = assert!(core::mem::size_of::<PreparedActorPosition<'static>>() <= 512);
const _: () = assert!(core::mem::size_of::<PreparedActorToolWear<'static>>() <= 512);
const _: () = assert!(core::mem::size_of::<ActorPositionReport>() <= 128);

/// Independent staging policy for one complete inventory candidate.
pub const MAXIMUM_STAGED_ACTOR_SLOTS: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorDebitError {
    Actor(ActorError),
    Inventory(InventoryError),
    InvalidStagingLimit,
    StagedSlotLimit {
        required: usize,
        maximum: usize,
    },
    StackChanged {
        expected: Stack,
        actual: Option<Stack>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorDebitReport {
    pub handle: ActorHandle,
    pub revision: u64,
    pub change_revision: u64,
    pub slot: usize,
    pub item: ItemId,
    pub count: u32,
    pub before: Stack,
    pub after: Option<Stack>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorToolWearError {
    Actor(ActorError),
    Inventory(InventoryError),
    InvalidStagingLimit,
    StagedSlotLimit,
    StackChanged,
    NotTool,
    ZeroDamage,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorToolWearReport {
    pub handle: ActorHandle,
    pub revision: u64,
    pub change_revision: u64,
    pub slot: usize,
    pub before: Stack,
    pub after: Option<Stack>,
    pub spent: u32,
}
/// Trusted wear effect only; this guard does not authorize mining or create drops.
/// Encode and reserve the full preview before infallible publication.
#[must_use = "admit output before committing tool wear, or drop unchanged"]
#[derive(Debug)]
pub struct PreparedActorToolWear<'a> {
    actor: &'a mut ResidentActor,
    change_revision: &'a mut u64,
    dirty: &'a mut bool,
    candidate: Inventory,
    report: ActorToolWearReport,
}
impl PreparedActorToolWear<'_> {
    pub fn preview_inventory(&self) -> &Inventory {
        &self.candidate
    }
    pub fn report(&self) -> ActorToolWearReport {
        self.report
    }
    pub fn commit(self) -> ActorToolWearReport {
        self.actor.state.inventory = self.candidate;
        self.actor.revision = self.report.revision;
        *self.change_revision = self.report.change_revision;
        *self.dirty = true;
        self.report
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorPickupError {
    Actor(ActorError),
    Inventory(InventoryError),
    Transaction(InventoryTransactionError),
    InvalidLayout,
    InvalidStagingLimit,
    StagedSlotLimit,
    Full,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorPickupReport {
    pub handle: ActorHandle,
    pub revision: u64,
    pub change_revision: u64,
    pub menu_revision: u64,
    pub accepted: u32,
    pub remainder: Option<Stack>,
    pub cursor: Option<Stack>,
}
/// Crate-private credit: only a composed resource owner may publish this guard.
pub(crate) struct PreparedActorPickup<'a> {
    actor: &'a mut ResidentActor,
    change_revision: &'a mut u64,
    dirty: &'a mut bool,
    menu: PreparedInventoryRevision<'a>,
    candidate: Inventory,
    report: ActorPickupReport,
}
impl PreparedActorPickup<'_> {
    pub(crate) fn preview_inventory(&self) -> &Inventory {
        &self.candidate
    }
    pub(crate) fn report(&self) -> ActorPickupReport {
        self.report
    }
    pub(crate) fn commit(self) -> ActorPickupReport {
        self.actor.state.inventory = self.candidate;
        self.actor.revision = self.report.revision;
        *self.change_revision = self.report.change_revision;
        *self.dirty = true;
        self.menu.commit();
        self.report
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorInventoryError {
    Actor(ActorError),
    Transaction(InventoryTransactionError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorInventoryReport {
    pub handle: ActorHandle,
    pub revision: u64,
    pub change_revision: u64,
    pub menu_revision: u64,
    pub cursor: Option<Stack>,
}

/// Inventory/cursor and actor metadata share one exclusive staged publication.
/// Preview encoding or output rejection drops this guard without mutation.
#[must_use = "admit preview output before committing actor inventory custody"]
#[derive(Debug)]
pub struct PreparedActorInventory<'a> {
    prepared: PreparedInventoryTransaction<'a>,
    actor_revision: &'a mut u64,
    change_revision: &'a mut u64,
    dirty: &'a mut bool,
    handle: ActorHandle,
    next_actor_revision: u64,
    next_change_revision: u64,
}

/// Only a crate compositor may supply a privately derived complete candidate.
/// This is not public credit authority: its paired recipe/resource guards must
/// remain borrowed until all response encoding/admission has succeeded.
pub(crate) struct PreparedActorReplacement<'a> {
    actor: &'a mut ResidentActor,
    session: &'a mut InventorySession,
    change_revision: &'a mut u64,
    dirty: &'a mut bool,
    inventory: Inventory,
    candidate_session: InventorySession,
    report: ActorInventoryReport,
}
impl PreparedActorReplacement<'_> {
    pub(crate) fn inventory(&self) -> &Inventory {
        &self.inventory
    }
    pub(crate) fn cursor(&self) -> Option<Stack> {
        self.candidate_session.cursor()
    }
    pub(crate) fn report(&self) -> ActorInventoryReport {
        self.report
    }
    pub(crate) fn commit(self) -> ActorInventoryReport {
        self.actor.state.inventory = self.inventory;
        self.actor.revision = self.report.revision;
        *self.session = self.candidate_session;
        *self.change_revision = self.report.change_revision;
        *self.dirty = true;
        self.report
    }
}

impl PreparedActorInventory<'_> {
    pub fn inventory(&self) -> &Inventory {
        self.prepared.inventory()
    }
    pub fn cursor(&self) -> Option<Stack> {
        self.prepared.cursor()
    }
    pub fn menu_revision(&self) -> u64 {
        self.prepared.revision()
    }
    pub fn actor_revision(&self) -> u64 {
        self.next_actor_revision
    }
    pub fn commit(self) -> ActorInventoryReport {
        let transaction = self.prepared.commit();
        *self.actor_revision = self.next_actor_revision;
        *self.change_revision = self.next_change_revision;
        *self.dirty = true;
        ActorInventoryReport {
            handle: self.handle,
            revision: self.next_actor_revision,
            change_revision: self.next_change_revision,
            menu_revision: transaction.revision,
            cursor: transaction.cursor,
        }
    }
}

/// Positive extracted custody must remain paired with its destination. This
/// guard binds cursor-only removal to the same actor/change revision discipline.
#[must_use = "admit the complete paired destination output before extraction commit"]
#[derive(Debug)]
pub struct PreparedActorExtraction<'a> {
    prepared: PreparedInventoryExtraction<'a>,
    actor_revision: &'a mut u64,
    change_revision: &'a mut u64,
    dirty: &'a mut bool,
    handle: ActorHandle,
    next_actor_revision: u64,
    next_change_revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorExtractionReport {
    pub inventory: ActorInventoryReport,
    pub removed: Stack,
}

impl PreparedActorExtraction<'_> {
    pub fn inventory(&self) -> &Inventory {
        self.prepared.inventory()
    }
    pub fn cursor(&self) -> Option<Stack> {
        self.prepared.cursor()
    }
    pub fn removed(&self) -> Stack {
        self.prepared.removed()
    }
    pub fn menu_revision(&self) -> u64 {
        self.prepared.revision()
    }
    pub fn actor_revision(&self) -> u64 {
        self.next_actor_revision
    }
    pub fn commit(self) -> ActorExtractionReport {
        let report = self.prepared.commit();
        *self.actor_revision = self.next_actor_revision;
        *self.change_revision = self.next_change_revision;
        *self.dirty = true;
        ActorExtractionReport {
            inventory: ActorInventoryReport {
                handle: self.handle,
                revision: self.next_actor_revision,
                change_revision: self.next_change_revision,
                menu_revision: report.transaction.revision,
                cursor: report.transaction.cursor,
            },
            removed: report.removed,
        }
    }
}

#[cfg(test)]
#[path = "actor_extraction_tests.rs"]
mod extraction_contract;

#[cfg(test)]
mod inventory_transaction_contract {
    use super::*;
    use ironleaf_sim::inventory::ClickButton;

    fn fixture() -> Result<(Actors, ActorHandle, Stack), String> {
        let mut actors = Actors::new(ActorLimits {
            maximum_actors: 1,
            maximum_inventory_slots: 36,
            maximum_stack_count: 8,
        })
        .map_err(|error| format!("{error:?}"))?;
        let mut inventory = Inventory::new(36, 36, 8).map_err(|error| format!("{error:?}"))?;
        let stack = Stack::new(ItemId(17), 8).map_err(|error| format!("{error:?}"))?;
        inventory
            .set_slot(0, Some(stack))
            .map_err(|error| format!("{error:?}"))?;
        let handle = actors
            .admit(ActorState {
                position: BlockPos { x: 0, y: 0, z: 0 },
                inventory,
            })
            .map_err(|error| format!("{:?}", error.error))?;
        actors.dirty = false;
        actors.persisted_generation = Some(1);
        Ok((actors, handle, stack))
    }

    #[test]
    fn discard_preserves_storage_cursor_actor_revision_and_checkpoint_metadata()
    -> Result<(), String> {
        let (mut actors, handle, stack) = fixture()?;
        let mut session = InventorySession::new();
        let change = actors.change_revision();
        let action = InventoryAction::Click {
            slot: 0,
            button: ClickButton::Right,
        };
        for _rejected_output in ["encoding", "admission"] {
            let prepared = actors
                .prepare_inventory(
                    handle,
                    0,
                    &mut session,
                    action,
                    InventoryLayout::player_storage(),
                    0,
                    36,
                )
                .map_err(|error| format!("{error:?}"))?;
            assert_eq!(prepared.cursor().map(Stack::count), Some(4));
            assert_eq!(prepared.inventory().slots()[0].map(Stack::count), Some(4));
            assert_eq!(prepared.actor_revision(), 1);
            assert_eq!(prepared.menu_revision(), 1);
            drop(prepared);
            let actor = actors.view(handle).map_err(|error| format!("{error:?}"))?;
            assert_eq!(actor.revision, 0);
            assert_eq!(actor.inventory.slots()[0], Some(stack));
            assert_eq!(session, InventorySession::new());
            assert_eq!(
                (
                    actors.change_revision(),
                    actors.is_dirty(),
                    actors.persisted_generation()
                ),
                (change, false, Some(1))
            );
        }
        let report = actors
            .prepare_inventory(
                handle,
                0,
                &mut session,
                action,
                InventoryLayout::player_storage(),
                0,
                36,
            )
            .map_err(|error| format!("{error:?}"))?
            .commit();
        assert_eq!(
            (
                report.revision,
                report.change_revision,
                report.menu_revision
            ),
            (1, change + 1, 1)
        );
        assert_eq!(report.cursor.map(Stack::count), Some(4));
        assert_eq!(
            actors
                .view(handle)
                .map_err(|error| format!("{error:?}"))?
                .revision,
            1
        );
        assert!(actors.is_dirty());
        assert_eq!(actors.persisted_generation(), Some(1));
        Ok(())
    }

    #[test]
    fn stale_revisions_and_all_metadata_overflows_preserve_live_item_custody() -> Result<(), String>
    {
        let (mut actors, handle, stack) = fixture()?;
        let mut session = InventorySession::new();
        let action = InventoryAction::Click {
            slot: 0,
            button: ClickButton::Left,
        };
        assert_eq!(
            actors
                .prepare_inventory(
                    handle,
                    1,
                    &mut session,
                    action,
                    InventoryLayout::player_storage(),
                    0,
                    36
                )
                .err(),
            Some(ActorInventoryError::Actor(ActorError::RevisionMismatch {
                expected: 1,
                actual: 0
            }))
        );
        assert_eq!(
            actors
                .prepare_inventory(
                    handle,
                    0,
                    &mut session,
                    action,
                    InventoryLayout::player_storage(),
                    1,
                    36
                )
                .err(),
            Some(ActorInventoryError::Transaction(
                InventoryTransactionError::StaleRevision {
                    expected: 1,
                    actual: 0
                }
            ))
        );
        actors.slots[handle.slot]
            .actor
            .as_mut()
            .ok_or("actor")?
            .revision = u64::MAX;
        assert_eq!(
            actors
                .prepare_inventory(
                    handle,
                    u64::MAX,
                    &mut session,
                    action,
                    InventoryLayout::player_storage(),
                    0,
                    36
                )
                .err(),
            Some(ActorInventoryError::Actor(ActorError::RevisionOverflow))
        );
        actors.slots[handle.slot]
            .actor
            .as_mut()
            .ok_or("actor")?
            .revision = 0;
        actors.change_revision = u64::MAX;
        assert_eq!(
            actors
                .prepare_inventory(
                    handle,
                    0,
                    &mut session,
                    action,
                    InventoryLayout::player_storage(),
                    0,
                    36
                )
                .err(),
            Some(ActorInventoryError::Actor(
                ActorError::ChangeRevisionOverflow
            ))
        );
        actors.change_revision = 1;
        session = InventorySession::at_revision(u64::MAX);
        assert_eq!(
            actors
                .prepare_inventory(
                    handle,
                    0,
                    &mut session,
                    action,
                    InventoryLayout::player_storage(),
                    u64::MAX,
                    36
                )
                .err(),
            Some(ActorInventoryError::Transaction(
                InventoryTransactionError::RevisionOverflow
            ))
        );
        let actor = actors.view(handle).map_err(|error| format!("{error:?}"))?;
        assert_eq!(actor.revision, 0);
        assert_eq!(actor.inventory.slots()[0], Some(stack));
        assert_eq!(session.cursor(), None);
        assert!(!actors.is_dirty());
        Ok(())
    }
}

/// Exclusive staged custody: dropping this guard changes no live actor state.
/// This is a trusted host debit primitive, not network identity or authorization.
#[must_use = "commit explicitly or drop to discard the unchanged staged candidate"]
#[derive(Debug)]
pub struct PreparedActorDebit<'a> {
    actor: &'a mut ResidentActor,
    change_revision: &'a mut u64,
    dirty: &'a mut bool,
    candidate: Inventory,
    report: ActorDebitReport,
}

impl PreparedActorDebit<'_> {
    pub fn preview_inventory(&self) -> &Inventory {
        &self.candidate
    }
    pub fn report(&self) -> ActorDebitReport {
        self.report
    }
    pub fn position(&self) -> BlockPos {
        self.actor.state.position
    }

    /// All validation/allocation occurred during preparation. No callback or
    /// fallible lookup follows; the exclusive borrow retains live actor identity.
    pub fn commit(self) -> ActorDebitReport {
        self.actor.state.inventory = self.candidate;
        self.actor.revision = self.report.revision;
        *self.change_revision = self.report.change_revision;
        *self.dirty = true;
        self.report
    }
}

#[derive(Debug)]
struct ResidentActor {
    state: ActorState,
    revision: u64,
}
#[derive(Debug)]
struct Slot {
    generation: u64,
    actor: Option<ResidentActor>,
}

/// Exclusive incoming custody. The predicted handle is not live until commit;
/// cancelling recovers the complete incoming inventory without owner changes.
#[must_use = "commit admission explicitly or cancel to recover incoming custody"]
#[derive(Debug)]
pub struct PreparedActorAdmission<'a> {
    slot: &'a mut Slot,
    count: &'a mut usize,
    change_revision: &'a mut u64,
    dirty: &'a mut bool,
    actor: ActorAdmission,
    handle: ActorHandle,
    next_count: usize,
    next_change_revision: u64,
}
impl PreparedActorAdmission<'_> {
    pub fn handle(&self) -> ActorHandle {
        self.handle
    }
    pub fn cancel(self) -> ActorAdmission {
        self.actor
    }
    /// Every check is complete; no lookup, allocation, query or callback follows.
    pub fn commit(self) -> ActorHandle {
        self.slot.generation = self.handle.generation;
        self.slot.actor = Some(ResidentActor {
            state: self.actor,
            revision: 0,
        });
        *self.count = self.next_count;
        *self.change_revision = self.next_change_revision;
        *self.dirty = true;
        self.handle
    }
}
const _: () = assert!(core::mem::size_of::<PreparedActorAdmission<'static>>() <= 512);

#[cfg(test)]
mod admission_counter_contract {
    use super::*;
    #[test]
    fn admission_exhaustion_preserves_vacancy_metadata_and_incoming_inventory() -> Result<(), String>
    {
        let mut actors = Actors::new(ActorLimits {
            maximum_actors: 1,
            maximum_inventory_slots: 1,
            maximum_stack_count: 10,
        })
        .map_err(|e| format!("{e:?}"))?;
        let mut inventory = Inventory::new(1, 1, 10).map_err(|e| format!("{e:?}"))?;
        let expected = Stack::new(ItemId(3), 2).map_err(|e| format!("{e:?}"))?;
        inventory
            .set_slot(0, Some(expected))
            .map_err(|e| format!("{e:?}"))?;
        let actor = ActorState {
            position: BlockPos { x: 0, y: 0, z: 0 },
            inventory,
        };
        actors.slots[0].generation = u64::MAX;
        actors.dirty = false;
        actors.persisted_generation = Some(1);
        let error = match actors.prepare_admission(actor) {
            Err(error) => error,
            Ok(_) => return Err("expected generation exhaustion".into()),
        };
        assert_eq!(error.error, ActorError::GenerationExhausted);
        assert_eq!(
            (
                actors.count,
                actors.change_revision,
                actors.dirty,
                actors.persisted_generation
            ),
            (0, 0, false, Some(1))
        );
        assert_eq!(error.actor.inventory.slots(), &[Some(expected)]);
        actors.slots[0].generation = 0;
        actors.change_revision = u64::MAX;
        let error = match actors.prepare_admission(error.actor) {
            Err(error) => error,
            Ok(_) => return Err("expected change exhaustion".into()),
        };
        assert_eq!(error.error, ActorError::ChangeRevisionOverflow);
        assert_eq!(
            (
                actors.slots[0].generation,
                actors.count,
                actors.change_revision,
                actors.dirty,
                actors.persisted_generation
            ),
            (0, 0, u64::MAX, false, Some(1))
        );
        assert!(actors.slots[0].actor.is_none());
        assert_eq!(error.actor.inventory.slots(), &[Some(expected)]);
        Ok(())
    }
}

#[must_use = "retire actors to recover owned inventory before dropping custody"]
#[derive(Debug)]
pub struct Actors {
    owner: u64,
    slots: Vec<Slot>,
    limits: ActorLimits,
    count: usize,
    change_revision: u64,
    persisted_generation: Option<u64>,
    dirty: bool,
}

impl Actors {
    pub fn new(limits: ActorLimits) -> Result<Self, ActorError> {
        if limits.maximum_stack_count == 0 {
            return Err(ActorError::InvalidLimits);
        }
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(limits.maximum_actors)
            .map_err(|_| ActorError::AllocationCapacity)?;
        slots.resize_with(limits.maximum_actors, || Slot {
            generation: 0,
            actor: None,
        });
        #[allow(deprecated, reason = "try_update requires Rust 1.95; retain MSRV 1.85")]
        let owner = NEXT_OWNER_ID
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| ActorError::OwnerExhausted)?;
        Ok(Self {
            owner,
            slots,
            limits,
            count: 0,
            change_revision: 0,
            persisted_generation: None,
            dirty: true,
        })
    }

    pub fn len(&self) -> usize {
        self.count
    }
    /// Readonly physical scan bound, including vacant and exhausted slots.
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }
    /// Readonly occupied actor count; distinct from the physical scan bound.
    pub fn count(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
    pub fn change_revision(&self) -> u64 {
        self.change_revision
    }
    pub fn persisted_generation(&self) -> Option<u64> {
        self.persisted_generation
    }
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
    pub fn handle_at_slot(&self, index: usize) -> Option<ActorHandle> {
        let slot = self.slots.get(index)?;
        slot.actor.as_ref()?;
        Some(ActorHandle {
            owner: self.owner,
            slot: index,
            generation: slot.generation,
        })
    }
    fn next_change_revision(&self) -> Result<u64, ActorError> {
        self.change_revision
            .checked_add(1)
            .ok_or(ActorError::ChangeRevisionOverflow)
    }
    fn changed(&mut self, revision: u64) {
        self.change_revision = revision;
        self.dirty = true;
    }

    /// Restores data into fresh process-local handles; source remains borrowed.
    pub fn from_stored(
        stored: &StoredActors,
        limits: ActorLimits,
        record_limits: ActorRecordLimits,
    ) -> Result<Self, ActorCheckpointError> {
        validate_actor_record(&stored.record, record_limits)
            .map_err(ActorCheckpointError::Record)?;
        if stored.generation == 0 {
            return Err(ActorCheckpointError::InvalidGeneration);
        }
        if limits.maximum_stack_count == 0 {
            return Err(ActorCheckpointError::Actor(ActorError::InvalidLimits));
        }
        for entry in &stored.record.entries {
            let index = usize::try_from(entry.slot)
                .map_err(|_| ActorCheckpointError::Actor(ActorError::Capacity))?;
            if index >= limits.maximum_actors {
                return Err(ActorCheckpointError::Actor(ActorError::Capacity));
            }
            if entry.inventory.len() > limits.maximum_inventory_slots {
                return Err(ActorCheckpointError::Actor(ActorError::InventoryCapacity));
            }
            if entry.maximum_stack_count > limits.maximum_stack_count {
                return Err(ActorCheckpointError::Actor(ActorError::CountCapacity));
            }
        }
        let mut actors = Self::new(limits).map_err(ActorCheckpointError::Actor)?;
        for entry in &stored.record.entries {
            let mut inventory = Inventory::new(
                entry.inventory.len(),
                limits.maximum_inventory_slots,
                entry.maximum_stack_count,
            )
            .map_err(|error| ActorCheckpointError::Actor(ActorError::Inventory(error)))?;
            for (index, stack) in entry.inventory.iter().enumerate() {
                let stack = match stack {
                    Some(stack) => {
                        let restored = match stack.wear {
                            None => Stack::new(ItemId(stack.item), stack.count),
                            Some(wear) => ToolWear::new(wear.damage, wear.maximum)
                                .map(|wear| Stack::tool(ItemId(stack.item), wear)),
                        }
                        .map_err(|error| {
                            ActorCheckpointError::Actor(ActorError::Inventory(error))
                        })?;
                        Some(restored)
                    }
                    None => None,
                };
                inventory
                    .set_slot(index, stack)
                    .map_err(|error| ActorCheckpointError::Actor(ActorError::Inventory(error)))?;
            }
            let index = usize::try_from(entry.slot)
                .map_err(|_| ActorCheckpointError::Actor(ActorError::Capacity))?;
            actors.slots[index].generation = 1;
            actors.slots[index].actor = Some(ResidentActor {
                state: ActorState {
                    position: entry.position,
                    inventory,
                },
                revision: entry.revision,
            });
            actors.count += 1;
        }
        actors.change_revision = 0;
        actors.persisted_generation = Some(stored.generation);
        actors.dirty = false;
        Ok(actors)
    }

    /// Fallible bounded copies only; no infallible inventory/record clone.
    pub fn prepare_checkpoint(
        &self,
        limits: ActorRecordLimits,
    ) -> Result<PreparedActorsCheckpoint, ActorCheckpointError> {
        if self.count > limits.maximum_actors {
            return Err(ActorCheckpointError::Record(ActorRecordError::ActorLimit));
        }
        u32::try_from(self.count)
            .map_err(|_| ActorCheckpointError::Record(ActorRecordError::SizeOverflow))?;
        let mut total_slots = 0usize;
        for (index, slot) in self.slots.iter().enumerate() {
            if let Some(actor) = &slot.actor {
                u32::try_from(index)
                    .map_err(|_| ActorCheckpointError::Record(ActorRecordError::SizeOverflow))?;
                let length = actor.state.inventory.slots().len();
                if length > limits.maximum_slots_per_actor {
                    return Err(ActorCheckpointError::Record(ActorRecordError::SlotLimit));
                }
                u32::try_from(length)
                    .map_err(|_| ActorCheckpointError::Record(ActorRecordError::SizeOverflow))?;
                total_slots = total_slots
                    .checked_add(length)
                    .ok_or(ActorCheckpointError::Record(ActorRecordError::SizeOverflow))?;
                if total_slots > limits.maximum_total_slots {
                    return Err(ActorCheckpointError::Record(
                        ActorRecordError::TotalSlotLimit,
                    ));
                }
            }
        }
        // ILAR's version belongs to the whole record. A tool in any actor adds
        // a wear-presence byte to every occupied stack, including plain stacks.
        let tool_version = self
            .slots
            .iter()
            .filter_map(|slot| slot.actor.as_ref())
            .any(|actor| {
                actor
                    .state
                    .inventory
                    .slots()
                    .iter()
                    .flatten()
                    .any(|stack| stack.wear().is_some())
            });
        let mut bytes = 9usize;
        for slot in &self.slots {
            if let Some(actor) = &slot.actor {
                let slots = actor.state.inventory.slots();
                bytes = bytes
                    .checked_add(32)
                    .ok_or(ActorCheckpointError::Record(ActorRecordError::SizeOverflow))?;
                for stack in slots {
                    bytes = bytes
                        .checked_add(match stack {
                            None => 1,
                            Some(stack) => {
                                9 + usize::from(tool_version)
                                    + if stack.wear().is_some() { 8 } else { 0 }
                            }
                        })
                        .ok_or(ActorCheckpointError::Record(ActorRecordError::SizeOverflow))?;
                }
            }
        }
        if bytes > limits.maximum_bytes {
            return Err(ActorCheckpointError::Record(ActorRecordError::ByteLimit));
        }
        self.persisted_generation
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(ActorCheckpointError::GenerationOverflow)?;
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(self.count)
            .map_err(|_| ActorCheckpointError::AllocationCapacity)?;
        for (index, slot) in self.slots.iter().enumerate() {
            if let Some(actor) = &slot.actor {
                let mut inventory = Vec::new();
                inventory
                    .try_reserve_exact(actor.state.inventory.slots().len())
                    .map_err(|_| ActorCheckpointError::AllocationCapacity)?;
                for stack in actor.state.inventory.slots() {
                    inventory.push(stack.map(|stack| StoredStack {
                        item: stack.item().0,
                        count: stack.count(),
                        wear: stack.wear().map(|wear| StoredToolWear {
                            damage: wear.damage(),
                            maximum: wear.maximum(),
                        }),
                    }));
                }
                entries.push(StoredActor {
                    slot: u32::try_from(index).map_err(|_| {
                        ActorCheckpointError::Record(ActorRecordError::SizeOverflow)
                    })?,
                    revision: actor.revision,
                    position: actor.state.position,
                    maximum_stack_count: actor.state.inventory.max_count(),
                    inventory,
                });
            }
        }
        let record = ActorRecord { entries };
        validate_actor_record(&record, limits).map_err(ActorCheckpointError::Record)?;
        Ok(PreparedActorsCheckpoint {
            owner: self.owner,
            change_revision: self.change_revision,
            expected_generation: self.persisted_generation,
            record,
        })
    }

    pub fn validate_checkpoint(
        &self,
        prepared: &PreparedActorsCheckpoint,
        limits: ActorRecordLimits,
    ) -> Result<(), ActorCheckpointError> {
        if prepared.owner != self.owner
            || prepared.change_revision != self.change_revision
            || prepared.expected_generation != self.persisted_generation
        {
            return Err(ActorCheckpointError::StaleCheckpoint);
        }
        prepared
            .expected_generation
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(ActorCheckpointError::GenerationOverflow)?;
        validate_actor_record(&prepared.record, limits).map_err(ActorCheckpointError::Record)?;
        Ok(())
    }

    /// Caller-reported acknowledgement is a trust boundary, not proof of sync.
    pub fn accept_checkpoint(
        &mut self,
        prepared: &PreparedActorsCheckpoint,
        generation: u64,
        durable: bool,
        limits: ActorRecordLimits,
    ) -> Result<(), ActorCheckpointError> {
        self.validate_checkpoint(prepared, limits)?;
        let expected = prepared
            .expected_generation
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(ActorCheckpointError::GenerationOverflow)?;
        if generation != expected {
            return Err(ActorCheckpointError::GenerationMismatch {
                expected,
                actual: generation,
            });
        }
        self.persisted_generation = Some(generation);
        self.dirty = !durable;
        Ok(())
    }

    /// Exclusive combined owner prevalidates both payloads before host publication.
    /// Afterwards acknowledgement changes metadata without allocation or rejection.
    pub(crate) fn acknowledge_coherent_checkpoint(&mut self, generation: u64, durable: bool) {
        self.persisted_generation = Some(generation);
        self.dirty = !durable;
    }

    // Incoming inventory stays recoverable inline; no error-path allocation.
    #[allow(clippy::result_large_err)]
    pub fn admit(&mut self, actor: ActorAdmission) -> Result<ActorHandle, ActorAdmissionError> {
        self.prepare_admission(actor)
            .map(PreparedActorAdmission::commit)
    }

    /// Prepares trusted host admission without publishing a live handle or actor.
    /// Drop discards incoming custody only; use cancel to recover it explicitly.
    pub fn prepare_admission(
        &mut self,
        actor: ActorAdmission,
    ) -> Result<PreparedActorAdmission<'_>, ActorAdmissionError> {
        let result = self.admission_slot(&actor);
        let index = match result {
            Ok(index) => index,
            Err(error) => return Err(ActorAdmissionError { actor, error }),
        };
        let Some(generation) = self.slots[index].generation.checked_add(1) else {
            return Err(ActorAdmissionError {
                actor,
                error: ActorError::GenerationExhausted,
            });
        };
        let change_revision = match self.next_change_revision() {
            Ok(revision) => revision,
            Err(error) => return Err(ActorAdmissionError { actor, error }),
        };
        let next_count = match self.count.checked_add(1) {
            Some(count) if count <= self.limits.maximum_actors => count,
            _ => {
                return Err(ActorAdmissionError {
                    actor,
                    error: ActorError::Capacity,
                });
            }
        };
        let handle = ActorHandle {
            owner: self.owner,
            slot: index,
            generation,
        };
        Ok(PreparedActorAdmission {
            slot: &mut self.slots[index],
            count: &mut self.count,
            change_revision: &mut self.change_revision,
            dirty: &mut self.dirty,
            actor,
            handle,
            next_count,
            next_change_revision: change_revision,
        })
    }

    fn admission_slot(&self, actor: &ActorAdmission) -> Result<usize, ActorError> {
        if actor.inventory.slots().len() > self.limits.maximum_inventory_slots {
            return Err(ActorError::InventoryCapacity);
        }
        if actor.inventory.max_count() > self.limits.maximum_stack_count {
            return Err(ActorError::CountCapacity);
        }
        if let Some(index) = self
            .slots
            .iter()
            .position(|slot| slot.actor.is_none() && slot.generation < u64::MAX)
        {
            return Ok(index);
        }
        if self.slots.iter().any(|slot| slot.actor.is_none()) {
            Err(ActorError::GenerationExhausted)
        } else {
            Err(ActorError::Capacity)
        }
    }

    fn index(&self, handle: ActorHandle) -> Result<usize, ActorError> {
        if handle.owner != self.owner {
            return Err(ActorError::InvalidHandle);
        }
        let slot = self
            .slots
            .get(handle.slot)
            .ok_or(ActorError::InvalidHandle)?;
        if slot.generation != handle.generation || slot.actor.is_none() {
            return Err(ActorError::InvalidHandle);
        }
        Ok(handle.slot)
    }

    pub fn view(&self, handle: ActorHandle) -> Result<ActorView<'_>, ActorError> {
        let index = self.index(handle)?;
        let actor = self.slots[index]
            .actor
            .as_ref()
            .ok_or(ActorError::InvalidHandle)?;
        Ok(ActorView {
            position: actor.state.position,
            revision: actor.revision,
            inventory: &actor.state.inventory,
        })
    }

    pub fn retire(&mut self, handle: ActorHandle) -> Result<ActorState, ActorError> {
        let index = self.index(handle)?;
        let change_revision = self.next_change_revision()?;
        let actor = self.slots[index]
            .actor
            .take()
            .ok_or(ActorError::InvalidHandle)?;
        self.count -= 1;
        self.changed(change_revision);
        Ok(actor.state)
    }

    fn next_revision(&self, index: usize, expected: u64) -> Result<u64, ActorError> {
        let actual = self.slots[index]
            .actor
            .as_ref()
            .ok_or(ActorError::InvalidHandle)?
            .revision;
        if expected != actual {
            return Err(ActorError::RevisionMismatch { expected, actual });
        }
        actual.checked_add(1).ok_or(ActorError::RevisionOverflow)
    }

    // Keep session, revision and caller collision policy explicit in the API.
    #[allow(clippy::too_many_arguments)]
    pub fn move_actor(
        &mut self,
        session: &WorldSession,
        handle: ActorHandle,
        expected_revision: u64,
        delta: MotionDelta,
        limits: MotionLimits,
        solid: impl FnMut(BlockState) -> bool,
    ) -> Result<ActorMotionReport, ActorError> {
        let index = self.index(handle)?;
        let revision = self.next_revision(index, expected_revision)?;
        let change_revision = self.next_change_revision()?;
        let actor = self.slots[index]
            .actor
            .as_mut()
            .ok_or(ActorError::InvalidHandle)?;
        let motion = move_session_point(session, &mut actor.state.position, delta, limits, solid)
            .map_err(ActorError::Motion)?;
        actor.revision = revision;
        self.changed(change_revision);
        Ok(ActorMotionReport { revision, motion })
    }

    pub fn transfer_actor(
        &mut self,
        handle: ActorHandle,
        expected_revision: u64,
        source: usize,
        destination: usize,
        count: u32,
    ) -> Result<ActorTransferReport, ActorError> {
        let index = self.index(handle)?;
        let revision = self.next_revision(index, expected_revision)?;
        let change_revision = self.next_change_revision()?;
        let actor = self.slots[index]
            .actor
            .as_mut()
            .ok_or(ActorError::InvalidHandle)?;
        let transfer = actor
            .state
            .inventory
            .transfer(source, destination, count)
            .map_err(ActorError::Inventory)?;
        actor.revision = revision;
        self.changed(change_revision);
        Ok(ActorTransferReport { revision, transfer })
    }

    /// Reuses the same authoritative Inventory as placement and debit. Every
    /// actor/change/menu overflow and allocation is checked before publication.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_inventory<'a>(
        &'a mut self,
        handle: ActorHandle,
        expected_actor_revision: u64,
        session: &'a mut InventorySession,
        action: InventoryAction,
        layout: InventoryLayout,
        expected_menu_revision: u64,
        maximum_staged_slots: usize,
    ) -> Result<PreparedActorInventory<'a>, ActorInventoryError> {
        let index = self.index(handle).map_err(ActorInventoryError::Actor)?;
        let next_actor_revision = self
            .next_revision(index, expected_actor_revision)
            .map_err(ActorInventoryError::Actor)?;
        let next_change_revision = self
            .next_change_revision()
            .map_err(ActorInventoryError::Actor)?;
        let actor = self.slots[index]
            .actor
            .as_mut()
            .ok_or(ActorInventoryError::Actor(ActorError::InvalidHandle))?;
        let prepared = session
            .prepare(
                &mut actor.state.inventory,
                layout,
                expected_menu_revision,
                action,
                maximum_staged_slots,
            )
            .map_err(ActorInventoryError::Transaction)?;
        Ok(PreparedActorInventory {
            prepared,
            actor_revision: &mut actor.revision,
            change_revision: &mut self.change_revision,
            dirty: &mut self.dirty,
            handle,
            next_actor_revision,
            next_change_revision,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_replacement<'a>(
        &'a mut self,
        handle: ActorHandle,
        expected_actor: u64,
        session: &'a mut InventorySession,
        expected_menu: u64,
        inventory: Inventory,
        candidate_session: InventorySession,
        maximum_staged_slots: usize,
    ) -> Result<PreparedActorReplacement<'a>, ActorInventoryError> {
        let index = self.index(handle).map_err(ActorInventoryError::Actor)?;
        let revision = self
            .next_revision(index, expected_actor)
            .map_err(ActorInventoryError::Actor)?;
        let change_revision = self
            .next_change_revision()
            .map_err(ActorInventoryError::Actor)?;
        if expected_menu != session.revision() {
            return Err(ActorInventoryError::Transaction(
                InventoryTransactionError::StaleRevision {
                    expected: expected_menu,
                    actual: session.revision(),
                },
            ));
        }
        let next_menu = expected_menu
            .checked_add(1)
            .ok_or(ActorInventoryError::Transaction(
                InventoryTransactionError::RevisionOverflow,
            ))?;
        if candidate_session.revision() != next_menu {
            return Err(ActorInventoryError::Transaction(
                InventoryTransactionError::StaleRevision {
                    expected: next_menu,
                    actual: candidate_session.revision(),
                },
            ));
        }
        let actor = self.slots[index]
            .actor
            .as_mut()
            .ok_or(ActorInventoryError::Actor(ActorError::InvalidHandle))?;
        if inventory.slots().len() != actor.state.inventory.slots().len()
            || inventory.max_count() != actor.state.inventory.max_count()
        {
            return Err(ActorInventoryError::Transaction(
                InventoryTransactionError::InventoryShape,
            ));
        }
        if maximum_staged_slots > ironleaf_sim::inventory::MAXIMUM_TRANSACTION_SLOTS
            || inventory.slots().len() > maximum_staged_slots
        {
            return Err(ActorInventoryError::Transaction(
                InventoryTransactionError::StagingLimit,
            ));
        }
        if candidate_session
            .cursor()
            .is_some_and(|stack| stack.count() > stack.effective_max_count(inventory.max_count()))
        {
            return Err(ActorInventoryError::Transaction(
                InventoryTransactionError::CursorCountCapacity,
            ));
        }
        let report = ActorInventoryReport {
            handle,
            revision,
            change_revision,
            menu_revision: next_menu,
            cursor: candidate_session.cursor(),
        };
        Ok(PreparedActorReplacement {
            actor,
            session,
            change_revision: &mut self.change_revision,
            dirty: &mut self.dirty,
            inventory,
            candidate_session,
            report,
        })
    }

    /// Stage positive extracted custody without publishing it. The caller must
    /// retain this guard through preparation of the paired destination.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_extraction<'a>(
        &'a mut self,
        handle: ActorHandle,
        expected_actor_revision: u64,
        session: &'a mut InventorySession,
        extraction: InventoryExtraction,
        layout: InventoryLayout,
        expected_menu_revision: u64,
        maximum_staged_slots: usize,
    ) -> Result<PreparedActorExtraction<'a>, ActorInventoryError> {
        let index = self.index(handle).map_err(ActorInventoryError::Actor)?;
        let next_actor_revision = self
            .next_revision(index, expected_actor_revision)
            .map_err(ActorInventoryError::Actor)?;
        let next_change_revision = self
            .next_change_revision()
            .map_err(ActorInventoryError::Actor)?;
        let actor = self.slots[index]
            .actor
            .as_mut()
            .ok_or(ActorInventoryError::Actor(ActorError::InvalidHandle))?;
        let prepared = session
            .prepare_extraction(
                &mut actor.state.inventory,
                layout,
                expected_menu_revision,
                extraction,
                maximum_staged_slots,
            )
            .map_err(ActorInventoryError::Transaction)?;
        Ok(PreparedActorExtraction {
            prepared,
            actor_revision: &mut actor.revision,
            change_revision: &mut self.change_revision,
            dirty: &mut self.dirty,
            handle,
            next_actor_revision,
            next_change_revision,
        })
    }

    /// Prepare a trusted host position update. Zero motion is an accepted update
    /// and advances both revisions if committed; this primitive supplies no
    /// geometry, resident-world or authorization validation.
    pub fn prepare_position(
        &mut self,
        handle: ActorHandle,
        expected_revision: u64,
        expected_position: BlockPos,
        target: BlockPos,
    ) -> Result<PreparedActorPosition<'_>, ActorPositionError> {
        let index = self.index(handle).map_err(ActorPositionError::Actor)?;
        let actor = self.slots[index]
            .actor
            .as_ref()
            .ok_or(ActorPositionError::Actor(ActorError::InvalidHandle))?;
        if expected_revision != actor.revision {
            return Err(ActorPositionError::Actor(ActorError::RevisionMismatch {
                expected: expected_revision,
                actual: actor.revision,
            }));
        }
        if expected_position != actor.state.position {
            return Err(ActorPositionError::PositionMismatch {
                expected: expected_position,
                actual: actor.state.position,
            });
        }
        let revision = actor
            .revision
            .checked_add(1)
            .ok_or(ActorPositionError::Actor(ActorError::RevisionOverflow))?;
        let change_revision = self
            .next_change_revision()
            .map_err(ActorPositionError::Actor)?;
        let report = ActorPositionReport {
            handle,
            previous: expected_position,
            position: target,
            revision,
            change_revision,
        };
        let actor = self.slots[index]
            .actor
            .as_mut()
            .ok_or(ActorPositionError::Actor(ActorError::InvalidHandle))?;
        Ok(PreparedActorPosition {
            actor,
            change_revision: &mut self.change_revision,
            dirty: &mut self.dirty,
            report,
        })
    }

    /// Stage one or two actual positions under one exclusive owner borrow.
    /// Each actor and the owner revision are checked before either is borrowed
    /// for publication; duplicate handles and batches outside 1..=2 are refused.
    pub fn prepare_positions(
        &mut self,
        requests: &[ActorPositionRequest],
    ) -> Result<PreparedActorsPositions<'_>, ActorBatchPositionError> {
        if requests.is_empty() {
            return Err(ActorBatchPositionError::Empty);
        }
        if requests.len() > 2 {
            return Err(ActorBatchPositionError::TooMany);
        }
        let validate = |request: ActorPositionRequest, ordinal: u64| {
            let index = self
                .index(request.handle)
                .map_err(|e| ActorBatchPositionError::Position(ActorPositionError::Actor(e)))?;
            let actor =
                self.slots[index]
                    .actor
                    .as_ref()
                    .ok_or(ActorBatchPositionError::Position(
                        ActorPositionError::Actor(ActorError::InvalidHandle),
                    ))?;
            if request.expected_revision != actor.revision {
                return Err(ActorBatchPositionError::Position(
                    ActorPositionError::Actor(ActorError::RevisionMismatch {
                        expected: request.expected_revision,
                        actual: actor.revision,
                    }),
                ));
            }
            if request.expected_position != actor.state.position {
                return Err(ActorBatchPositionError::Position(
                    ActorPositionError::PositionMismatch {
                        expected: request.expected_position,
                        actual: actor.state.position,
                    },
                ));
            }
            let revision =
                actor
                    .revision
                    .checked_add(1)
                    .ok_or(ActorBatchPositionError::Position(
                        ActorPositionError::Actor(ActorError::RevisionOverflow),
                    ))?;
            let change_revision = self.change_revision.checked_add(ordinal).ok_or(
                ActorBatchPositionError::Position(ActorPositionError::Actor(
                    ActorError::ChangeRevisionOverflow,
                )),
            )?;
            Ok((
                index,
                ActorPositionReport {
                    handle: request.handle,
                    previous: request.expected_position,
                    position: request.target,
                    revision,
                    change_revision,
                },
            ))
        };
        let (first_index, first_report) = validate(requests[0], 1)?;
        let second = if requests.len() == 2 {
            let candidate = validate(requests[1], 2)?;
            if candidate.0 == first_index {
                return Err(ActorBatchPositionError::Duplicate);
            }
            Some(candidate)
        } else {
            None
        };
        let (first, second_actor) = match second {
            None => (
                self.slots[first_index]
                    .actor
                    .as_mut()
                    .ok_or(ActorBatchPositionError::Position(
                        ActorPositionError::Actor(ActorError::InvalidHandle),
                    ))?,
                None,
            ),
            Some((second_index, second_report)) => {
                let (left, right) = if first_index < second_index {
                    let (left, right) = self.slots.split_at_mut(second_index);
                    (&mut left[first_index], &mut right[0])
                } else {
                    let (left, right) = self.slots.split_at_mut(first_index);
                    (&mut right[0], &mut left[second_index])
                };
                let first = left
                    .actor
                    .as_mut()
                    .ok_or(ActorBatchPositionError::Position(
                        ActorPositionError::Actor(ActorError::InvalidHandle),
                    ))?;
                let second_actor =
                    right
                        .actor
                        .as_mut()
                        .ok_or(ActorBatchPositionError::Position(
                            ActorPositionError::Actor(ActorError::InvalidHandle),
                        ))?;
                (first, Some((second_actor, second_report)))
            }
        };
        Ok(PreparedActorsPositions {
            first,
            second: second_actor,
            change_revision: &mut self.change_revision,
            dirty: &mut self.dirty,
            first_report,
        })
    }

    /// Private credit staging. The enclosing pickup guard must remove exactly
    /// the accepted count from an existing ground item before publishing either.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_pickup_credit<'a>(
        &'a mut self,
        handle: ActorHandle,
        expected_revision: u64,
        session: &'a mut InventorySession,
        expected_menu_revision: u64,
        incoming: Stack,
        layout: InventoryLayout,
        maximum_staged_slots: usize,
    ) -> Result<PreparedActorPickup<'a>, ActorPickupError> {
        let index = self.index(handle).map_err(ActorPickupError::Actor)?;
        let revision = self
            .next_revision(index, expected_revision)
            .map_err(ActorPickupError::Actor)?;
        let change_revision = self
            .next_change_revision()
            .map_err(ActorPickupError::Actor)?;
        if maximum_staged_slots > MAXIMUM_STAGED_ACTOR_SLOTS {
            return Err(ActorPickupError::InvalidStagingLimit);
        }
        let actor = self.slots[index]
            .actor
            .as_ref()
            .ok_or(ActorPickupError::Actor(ActorError::InvalidHandle))?;
        let slots = actor.state.inventory.slots();
        if layout.slot_count() != slots.len() {
            return Err(ActorPickupError::InvalidLayout);
        }
        if slots.len() > maximum_staged_slots {
            return Err(ActorPickupError::StagedSlotLimit);
        }
        let cursor = session.cursor();
        let menu = session
            .prepare_external_revision(expected_menu_revision)
            .map_err(ActorPickupError::Transaction)?;
        let mut candidate = Inventory::new(
            slots.len(),
            maximum_staged_slots,
            actor.state.inventory.max_count(),
        )
        .map_err(ActorPickupError::Inventory)?;
        for (index, &stack) in slots.iter().enumerate() {
            candidate
                .set_slot(index, stack)
                .map_err(ActorPickupError::Inventory)?;
        }
        let mut remaining = incoming.count();
        // Merge compatible ordinary storage before filling empty ordinary slots.
        // Cursor, crafting and offhand cannot become automatic pickup targets.
        for merge in [true, false] {
            for slot in layout.ordinary_storage() {
                if remaining == 0 {
                    break;
                }
                let count = match candidate.slots()[slot] {
                    Some(stack) if merge && stack.same_item(incoming) => stack.count(),
                    None if !merge => 0,
                    _ => continue,
                };
                let taken =
                    remaining.min(incoming.effective_max_count(candidate.max_count()) - count);
                if taken == 0 {
                    continue;
                }
                candidate
                    .set_slot(
                        slot,
                        Some(
                            incoming
                                .with_count(count + taken)
                                .map_err(ActorPickupError::Inventory)?,
                        ),
                    )
                    .map_err(ActorPickupError::Inventory)?;
                remaining -= taken;
            }
        }
        let accepted = incoming.count() - remaining;
        if accepted == 0 {
            return Err(ActorPickupError::Full);
        }
        let remainder = if remaining == 0 {
            None
        } else {
            Some(
                incoming
                    .with_count(remaining)
                    .map_err(ActorPickupError::Inventory)?,
            )
        };
        let report = ActorPickupReport {
            handle,
            revision,
            change_revision,
            menu_revision: menu.revision(),
            accepted,
            remainder,
            cursor,
        };
        let actor = self.slots[index]
            .actor
            .as_mut()
            .ok_or(ActorPickupError::Actor(ActorError::InvalidHandle))?;
        Ok(PreparedActorPickup {
            actor,
            change_revision: &mut self.change_revision,
            dirty: &mut self.dirty,
            menu,
            candidate,
            report,
        })
    }

    /// Apply a trusted positive durability cost to the exact captured tool.
    /// Stale handle/revision/stack, overflow and allocation errors publish nothing.
    /// Final use removes the tool once. This grants no harvest or clock authority.
    pub fn prepare_tool_wear(
        &mut self,
        handle: ActorHandle,
        expected_revision: u64,
        slot: usize,
        expected_stack: Stack,
        damage: u32,
        maximum_staged_slots: usize,
    ) -> Result<PreparedActorToolWear<'_>, ActorToolWearError> {
        let index = self.index(handle).map_err(ActorToolWearError::Actor)?;
        let revision = self
            .next_revision(index, expected_revision)
            .map_err(ActorToolWearError::Actor)?;
        let change_revision = self
            .next_change_revision()
            .map_err(ActorToolWearError::Actor)?;
        if maximum_staged_slots > MAXIMUM_STAGED_ACTOR_SLOTS {
            return Err(ActorToolWearError::InvalidStagingLimit);
        }
        let actor = self.slots[index]
            .actor
            .as_ref()
            .ok_or(ActorToolWearError::Actor(ActorError::InvalidHandle))?;
        let slots = actor.state.inventory.slots();
        if slots.len() > maximum_staged_slots {
            return Err(ActorToolWearError::StagedSlotLimit);
        }
        if slots.get(slot).copied().flatten() != Some(expected_stack) {
            return Err(ActorToolWearError::StackChanged);
        }
        let wear = expected_stack.wear().ok_or(ActorToolWearError::NotTool)?;
        if damage == 0 {
            return Err(ActorToolWearError::ZeroDamage);
        }
        let remaining = wear.maximum() - wear.damage();
        let spent = damage.min(remaining);
        let after = if spent == remaining {
            None
        } else {
            Some(Stack::tool(
                expected_stack.item(),
                ToolWear::new(wear.damage() + spent, wear.maximum())
                    .map_err(ActorToolWearError::Inventory)?,
            ))
        };
        let mut candidate = Inventory::new(
            slots.len(),
            maximum_staged_slots,
            actor.state.inventory.max_count(),
        )
        .map_err(ActorToolWearError::Inventory)?;
        for (index, &stack) in slots.iter().enumerate() {
            candidate
                .set_slot(index, stack)
                .map_err(ActorToolWearError::Inventory)?;
        }
        candidate
            .set_slot(slot, after)
            .map_err(ActorToolWearError::Inventory)?;
        let report = ActorToolWearReport {
            handle,
            revision,
            change_revision,
            slot,
            before: expected_stack,
            after,
            spent,
        };
        let actor = self.slots[index]
            .actor
            .as_mut()
            .ok_or(ActorToolWearError::Actor(ActorError::InvalidHandle))?;
        Ok(PreparedActorToolWear {
            actor,
            change_revision: &mut self.change_revision,
            dirty: &mut self.dirty,
            candidate,
            report,
        })
    }

    /// Prepare a complete private candidate before changing any live slot or
    /// revision. Exact expected stack is a stale-value guard, never an item rule.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_debit(
        &mut self,
        handle: ActorHandle,
        expected_revision: u64,
        slot: usize,
        expected_stack: Stack,
        item: ItemId,
        count: u32,
        maximum_staged_slots: usize,
    ) -> Result<PreparedActorDebit<'_>, ActorDebitError> {
        let index = self.index(handle).map_err(ActorDebitError::Actor)?;
        let revision = self
            .next_revision(index, expected_revision)
            .map_err(ActorDebitError::Actor)?;
        let change_revision = self
            .next_change_revision()
            .map_err(ActorDebitError::Actor)?;
        if maximum_staged_slots > MAXIMUM_STAGED_ACTOR_SLOTS {
            return Err(ActorDebitError::InvalidStagingLimit);
        }
        let actor = self.slots[index]
            .actor
            .as_ref()
            .ok_or(ActorDebitError::Actor(ActorError::InvalidHandle))?;
        let slots = actor.state.inventory.slots();
        if slots.len() > maximum_staged_slots {
            return Err(ActorDebitError::StagedSlotLimit {
                required: slots.len(),
                maximum: maximum_staged_slots,
            });
        }
        if count == 0 {
            return Err(ActorDebitError::Inventory(InventoryError::ZeroCount));
        }
        let actual = *slots
            .get(slot)
            .ok_or(ActorDebitError::Inventory(InventoryError::SlotOutOfBounds))?;
        if actual != Some(expected_stack) {
            return Err(ActorDebitError::StackChanged {
                expected: expected_stack,
                actual,
            });
        }
        if expected_stack.item() != item {
            return Err(ActorDebitError::Inventory(InventoryError::ItemMismatch));
        }
        let remaining =
            expected_stack
                .count()
                .checked_sub(count)
                .ok_or(ActorDebitError::Inventory(
                    InventoryError::InsufficientCount,
                ))?;
        let after = if remaining == 0 {
            None
        } else {
            Some(
                expected_stack
                    .with_count(remaining)
                    .map_err(ActorDebitError::Inventory)?,
            )
        };
        let mut candidate = Inventory::new(
            slots.len(),
            maximum_staged_slots,
            actor.state.inventory.max_count(),
        )
        .map_err(ActorDebitError::Inventory)?;
        for (index, &stack) in slots.iter().enumerate() {
            candidate
                .set_slot(index, stack)
                .map_err(ActorDebitError::Inventory)?;
        }
        candidate
            .set_slot(slot, after)
            .map_err(ActorDebitError::Inventory)?;
        let report = ActorDebitReport {
            handle,
            revision,
            change_revision,
            slot,
            item,
            count,
            before: expected_stack,
            after,
        };
        let actor = self.slots[index]
            .actor
            .as_mut()
            .ok_or(ActorDebitError::Actor(ActorError::InvalidHandle))?;
        Ok(PreparedActorDebit {
            actor,
            change_revision: &mut self.change_revision,
            dirty: &mut self.dirty,
            candidate,
            report,
        })
    }
}

#[cfg(test)]
mod debit_counter_contract {
    use super::*;

    fn owner() -> Result<(Actors, ActorHandle, Stack), String> {
        let mut actors = Actors::new(ActorLimits {
            maximum_actors: 1,
            maximum_inventory_slots: 2,
            maximum_stack_count: 10,
        })
        .map_err(|error| format!("{error:?}"))?;
        let expected = Stack::new(ItemId(7), 2).map_err(|error| format!("{error:?}"))?;
        let mut inventory = Inventory::new(2, 2, 10).map_err(|error| format!("{error:?}"))?;
        inventory
            .set_slot(0, Some(expected))
            .map_err(|error| format!("{error:?}"))?;
        let handle = actors
            .admit(ActorState {
                position: BlockPos { x: 0, y: 0, z: 0 },
                inventory,
            })
            .map_err(|error| format!("{error:?}"))?;
        actors.dirty = false;
        actors.persisted_generation = Some(1);
        Ok((actors, handle, expected))
    }

    #[test]
    fn debit_actor_revision_exhaustion_preserves_inventory_and_metadata() -> Result<(), String> {
        let (mut actors, handle, expected) = owner()?;
        actors.slots[handle.slot]
            .actor
            .as_mut()
            .ok_or("missing private actor")?
            .revision = u64::MAX;
        let before = actors
            .view(handle)
            .map_err(|error| format!("{error:?}"))?
            .inventory
            .clone();
        let change_revision = actors.change_revision();
        assert!(matches!(
            actors.prepare_debit(handle, u64::MAX, 0, expected, ItemId(7), 1, 2),
            Err(ActorDebitError::Actor(ActorError::RevisionOverflow))
        ));
        assert_eq!(
            actors
                .view(handle)
                .map_err(|error| format!("{error:?}"))?
                .inventory,
            &before
        );
        assert_eq!(
            actors
                .view(handle)
                .map_err(|error| format!("{error:?}"))?
                .revision,
            u64::MAX
        );
        assert_eq!(actors.change_revision(), change_revision);
        assert!(!actors.is_dirty());
        assert_eq!(actors.persisted_generation(), Some(1));
        Ok(())
    }

    #[test]
    fn debit_global_exhaustion_drop_and_last_item_commit_have_explicit_custody()
    -> Result<(), String> {
        let (mut actors, handle, expected) = owner()?;
        actors.change_revision = u64::MAX;
        assert!(matches!(
            actors.prepare_debit(handle, 0, 0, expected, ItemId(7), 1, 2),
            Err(ActorDebitError::Actor(ActorError::ChangeRevisionOverflow))
        ));
        assert_eq!(
            actors
                .view(handle)
                .map_err(|error| format!("{error:?}"))?
                .inventory
                .slots(),
            &[Some(expected), None]
        );
        assert_eq!(actors.change_revision(), u64::MAX);
        assert!(!actors.is_dirty());
        actors.change_revision = 8;
        {
            let candidate = actors
                .prepare_debit(handle, 0, 0, expected, ItemId(7), 1, 2)
                .map_err(|error| format!("{error:?}"))?;
            assert_eq!(
                candidate.report().after,
                Some(Stack::new(ItemId(7), 1).map_err(|error| format!("{error:?}"))?)
            );
            assert_eq!(candidate.position(), BlockPos { x: 0, y: 0, z: 0 });
        }
        assert_eq!(
            actors
                .view(handle)
                .map_err(|error| format!("{error:?}"))?
                .inventory
                .slots(),
            &[Some(expected), None]
        );
        assert_eq!(actors.change_revision(), 8);
        assert!(!actors.is_dirty());
        let report = actors
            .prepare_debit(handle, 0, 0, expected, ItemId(7), 2, 2)
            .map_err(|error| format!("{error:?}"))?
            .commit();
        assert_eq!(report.after, None);
        assert_eq!(
            (report.revision, report.change_revision, report.count),
            (1, 9, 2)
        );
        assert_eq!(
            actors
                .view(handle)
                .map_err(|error| format!("{error:?}"))?
                .inventory
                .slots(),
            &[None, None]
        );
        assert_eq!(actors.change_revision(), 9);
        assert!(actors.is_dirty());
        assert_eq!(actors.persisted_generation(), Some(1));
        Ok(())
    }

    #[test]
    fn position_actor_and_global_exhaustion_preserve_all_live_metadata() -> Result<(), String> {
        let (mut actors, handle, expected) = owner()?;
        let origin = BlockPos { x: 0, y: 0, z: 0 };
        let target = BlockPos {
            x: i32::MAX,
            y: i32::MIN,
            z: -1,
        };
        actors.slots[handle.slot]
            .actor
            .as_mut()
            .ok_or("missing actor")?
            .revision = u64::MAX;
        let change = actors.change_revision();
        assert!(matches!(
            actors.prepare_position(handle, u64::MAX, origin, target),
            Err(ActorPositionError::Actor(ActorError::RevisionOverflow))
        ));
        assert_eq!(
            actors
                .view(handle)
                .map_err(|error| format!("{error:?}"))?
                .position,
            origin
        );
        assert_eq!(actors.change_revision(), change);
        actors.slots[handle.slot]
            .actor
            .as_mut()
            .ok_or("missing actor")?
            .revision = 0;
        actors.change_revision = u64::MAX;
        assert!(matches!(
            actors.prepare_position(handle, 0, origin, target),
            Err(ActorPositionError::Actor(
                ActorError::ChangeRevisionOverflow
            ))
        ));
        let view = actors.view(handle).map_err(|error| format!("{error:?}"))?;
        assert_eq!((view.position, view.revision), (origin, 0));
        assert_eq!(view.inventory.slots(), &[Some(expected), None]);
        assert_eq!(actors.change_revision(), u64::MAX);
        assert!(!actors.is_dirty());
        assert_eq!(actors.persisted_generation(), Some(1));
        Ok(())
    }

    #[test]
    fn position_drop_commit_zero_motion_and_stale_checkpoint_preserve_custody() -> Result<(), String>
    {
        let (mut actors, handle, expected) = owner()?;
        let origin = BlockPos { x: 0, y: 0, z: 0 };
        let target = BlockPos { x: -1, y: 2, z: 3 };
        let limits = ActorRecordLimits {
            maximum_bytes: 128,
            maximum_actors: 1,
            maximum_slots_per_actor: 2,
            maximum_total_slots: 2,
        };
        let token = actors
            .prepare_checkpoint(limits)
            .map_err(|error| format!("{error:?}"))?;
        let change = actors.change_revision();
        assert!(matches!(actors.prepare_position(handle, 0, target, origin),
            Err(ActorPositionError::PositionMismatch { expected: actual_expected, actual })
                if actual_expected == target && actual == origin));
        {
            let candidate = actors
                .prepare_position(handle, 0, origin, target)
                .map_err(|error| format!("{error:?}"))?;
            assert_eq!(
                (candidate.report().previous, candidate.report().position),
                (origin, target)
            );
        }
        assert_eq!(
            (
                actors
                    .view(handle)
                    .map_err(|error| format!("{error:?}"))?
                    .position,
                actors.change_revision(),
                actors.is_dirty()
            ),
            (origin, change, false)
        );
        actors
            .validate_checkpoint(&token, limits)
            .map_err(|error| format!("{error:?}"))?;
        let report = actors
            .prepare_position(handle, 0, origin, target)
            .map_err(|error| format!("{error:?}"))?
            .commit();
        assert_eq!(
            report,
            ActorPositionReport {
                handle,
                previous: origin,
                position: target,
                revision: 1,
                change_revision: change + 1
            }
        );
        assert_eq!(
            actors
                .view(handle)
                .map_err(|error| format!("{error:?}"))?
                .inventory
                .slots(),
            &[Some(expected), None]
        );
        assert_eq!(
            actors.validate_checkpoint(&token, limits),
            Err(ActorCheckpointError::StaleCheckpoint)
        );
        assert_eq!(actors.persisted_generation(), Some(1));
        assert!(actors.is_dirty());
        let zero = actors
            .prepare_position(handle, 1, target, target)
            .map_err(|error| format!("{error:?}"))?
            .commit();
        assert_eq!(
            (
                zero.previous,
                zero.position,
                zero.revision,
                zero.change_revision
            ),
            (target, target, 2, change + 2)
        );
        assert_eq!(actors.persisted_generation(), Some(1));
        Ok(())
    }
}

#[cfg(test)]
#[path = "actors_batch_position_tests.rs"]
mod actors_batch_position_tests;
