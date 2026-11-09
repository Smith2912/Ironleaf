//! Original shared item custody over the actual V2 model owners.
//! Neither a preview nor an earned item credit is native authentication.
use super::*;
use crate::ground_pickup::{PickupReport, PreparedGroundPickup};
use ironleaf_sim::{ground_items::GroundItem, inventory::Inventory};

// Existing controlled-survival policy: radius two from the actual fractional
// resident position to the stationary item's block center, not vanilla reach.
const PICKUP_RADIUS_SQUARED: f64 = 4.0;
// Existing original voluntary-drop policy; this grants no clock advancement or
// moving-item/throw-physics compatibility claim.
const VOLUNTARY_PICKUP_DELAY: u64 = 40;

/// Constructed privately while the actual extraction/spawn guards are held.
pub(crate) struct SharedDropPreview<'a> {
    inventory: &'a Inventory,
    cursor: Option<Stack>,
    item: GroundItem,
    collector_entity: i32,
    resident_entities: &'a [i32],
}
impl SharedDropPreview<'_> {
    pub(crate) fn inventory(&self) -> &Inventory {
        self.inventory
    }
    pub(crate) fn cursor(&self) -> Option<Stack> {
        self.cursor
    }
    pub(crate) fn item(&self) -> GroundItem {
        self.item
    }
    pub(crate) fn collector_entity(&self) -> i32 {
        self.collector_entity
    }
    pub(crate) fn resident_entities(&self) -> &[i32] {
        self.resident_entities
    }
}

/// Exact positive transfer produced by prepare_ground_pickup, not a requested
/// client count. Observers use only report/collector identity, never inventory.
pub(crate) struct SharedPickupPreview<'a> {
    inventory: &'a Inventory,
    report: PickupReport,
    collector_entity: i32,
    resident_entities: &'a [i32],
}
impl SharedPickupPreview<'_> {
    pub(crate) fn inventory(&self) -> &Inventory {
        self.inventory
    }
    pub(crate) fn cursor(&self) -> Option<Stack> {
        self.report.inventory.cursor
    }
    pub(crate) fn report(&self) -> PickupReport {
        self.report
    }
    pub(crate) fn collector_entity(&self) -> i32 {
        self.collector_entity
    }
    pub(crate) fn resident_entities(&self) -> &[i32] {
        self.resident_entities
    }
}

/// Borrow of actual retained ground and the complete associated entity roster.
pub(crate) struct SharedGroundVisibilityPreview<'a> {
    items: &'a [GroundItem],
    resident_entities: &'a [i32],
}
impl SharedGroundVisibilityPreview<'_> {
    pub(crate) fn items(&self) -> &[GroundItem] {
        self.items
    }
    pub(crate) fn resident_entities(&self) -> &[i32] {
        self.resident_entities
    }
}

#[derive(Debug)]
pub enum SharedItemError {
    CorrectionPending,
    Play(SharedPlayError),
    Pickup(crate::ground_pickup::PickupError),
    Ground(ironleaf_sim::ground_items::GroundItemError),
    Inventory(ActorInventoryError),
    Record(SurvivalError),
    Overflow,
    Shape,
}
impl SharedItemError {
    /// Only an actual outstanding queue/fence refusal may be retried with the
    /// same unspent credit. Mapping, capacity, codec and counter failures fault.
    pub fn is_retryable_output_refusal(&self) -> bool {
        matches!(
            self,
            Self::Play(SharedPlayError::Owner(SharedOperationError::Busy))
        )
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedItemOutcome {
    Noop,
    Visibility {
        resident: HostPlayerKey,
        item_id: u64,
    },
    Pickup {
        collector: HostPlayerKey,
        item_id: u64,
        accepted: u32,
    },
    Drop {
        player: HostPlayerKey,
        item_id: u64,
        count: u32,
    },
}

/// Private typed continuity evidence borrowed from the actual positive pickup.
/// Its constructor is not available to sequence callers or network parsers.
pub(crate) struct SharedV2PickupCapability<'view, 'owner> {
    pickup: &'view PreparedGroundPickup<'owner>,
    world: &'view ChunkEditor,
}
impl SharedV2PickupCapability<'_, '_> {
    pub(crate) fn report(&self) -> crate::actors::ActorPickupReport {
        self.pickup.report().inventory
    }
    pub(crate) fn removed(&self) -> Stack {
        self.pickup.report().removed
    }
    pub(crate) fn held(&self, slot: usize) -> Option<Option<Stack>> {
        self.pickup.preview_inventory().slots().get(slot).copied()
    }
    pub(crate) fn world_revision(&self) -> u64 {
        self.world.revision()
    }
    pub(crate) fn valid_decrement(&self) -> bool {
        let report = self.pickup.report();
        let remainder = report.after.map_or(0, |item| item.stack.count());
        report.inventory.accepted > 0
            && report.inventory.accepted == report.removed.count()
            && report.before.stack.same_item(report.removed)
            && report
                .before
                .stack
                .count()
                .checked_sub(report.removed.count())
                == Some(remainder)
            && report.after.is_none_or(|item| {
                item.id == report.before.id && item.stack.same_item(report.before.stack)
            })
    }
}

#[expect(
    clippy::large_enum_variant,
    reason = "actual borrowed guards stay bounded inline without failure-path allocation"
)]
enum ItemModel<'a> {
    None,
    Pickup {
        pickup: PreparedGroundPickup<'a>,
        ledger: &'a mut SurvivalLedger,
        next_ledger: SurvivalLedger,
        motion: &'a mut MotionEntry,
        next_revision: u64,
        mining: Option<crate::mining_progress::PreparedMiningPickup<'a>>,
    },
    Drop {
        extraction: crate::actors::PreparedActorExtraction<'a>,
        ground: ironleaf_sim::ground_items::PreparedGroundChange<'a>,
        ledger: &'a mut SurvivalLedger,
        next_ledger: SurvivalLedger,
        motion: &'a mut MotionEntry,
        next_revision: u64,
        mining: &'a mut crate::mining_progress::MiningProgress,
    },
}
impl ItemModel<'_> {
    fn commit(self) {
        match self {
            Self::None => {}
            Self::Pickup {
                pickup,
                ledger,
                next_ledger,
                motion,
                next_revision,
                mining,
            } => {
                pickup.commit();
                if let Some(mining) = mining {
                    mining.commit();
                }
                *ledger = next_ledger;
                motion.revision = next_revision;
            }
            Self::Drop {
                extraction,
                ground,
                ledger,
                next_ledger,
                motion,
                next_revision,
                mining,
            } => {
                extraction.commit();
                ground.commit();
                mining.cancel();
                *ledger = next_ledger;
                motion.revision = next_revision;
            }
        }
    }
}
#[expect(
    clippy::large_enum_variant,
    reason = "one actual recipient guard stays bounded inline without failure-path allocation"
)]
enum ItemOutput<'a> {
    Drop(crate::peer_inventory::PreparedSharedDropOutput<'a>),
    Pickup(crate::peer_inventory::PreparedSharedItemOutput<'a>),
}
impl ItemOutput<'_> {
    fn commit(self) {
        match self {
            Self::Drop(output) => output.commit(),
            Self::Pickup(output) => output.commit(),
        }
    }
}
#[must_use = "drop preserves all model, visibility, output and credit owners"]
pub struct PreparedSharedItems<'a> {
    model: ItemModel<'a>,
    outputs: [Option<ItemOutput<'a>>; MAX_PLAYERS],
    fence: SharedV2ActionFence,
    credit: Option<&'a mut Option<SharedItemTickCredit>>,
    outcome: SharedItemOutcome,
}
impl PreparedSharedItems<'_> {
    pub fn outcome(&self) -> SharedItemOutcome {
        self.outcome
    }
    /// All actual recipient queues and visibility changes have already been
    /// reserved. No validation/allocation/callback remains in publication.
    pub fn commit(self) -> CommittedSharedItems {
        self.model.commit();
        for output in self.outputs.into_iter().flatten() {
            output.commit();
        }
        let spent_credit = self.credit.and_then(Option::take);
        CommittedSharedItems {
            fence: self.fence,
            spent_credit,
            outcome: self.outcome,
        }
    }
}
#[must_use = "retain this actual committed token until owner-bound finish succeeds"]
pub struct CommittedSharedItems {
    fence: SharedV2ActionFence,
    spent_credit: Option<SharedItemTickCredit>,
    outcome: SharedItemOutcome,
}
impl SharedAlphaOwner {
    pub fn finish_v2_item_step(
        &mut self,
        committed: &mut Option<CommittedSharedItems>,
    ) -> Result<SharedItemOutcome, SharedItemError> {
        let token = committed.as_ref().ok_or(SharedItemError::Shape)?;
        if self.committed != Some(token.fence.before) {
            return Err(SharedItemError::Play(SharedPlayError::Owner(
                SharedOperationError::WrongOwner,
            )));
        }
        if token
            .spent_credit
            .as_ref()
            .is_some_and(|credit| credit.earned_tick() != self.ground.tick())
        {
            return Err(SharedItemError::Shape);
        }
        let fence = SharedV2ActionFence {
            before: token.fence.before,
            next_epoch: token.fence.next_epoch,
        };
        self.finish_v2_play_transaction(fence)
            .map_err(|error| SharedItemError::Play(SharedPlayError::Owner(error)))?;
        let outcome = token.outcome;
        let _ = committed.take();
        Ok(outcome)
    }

    fn item_roster(&self) -> Result<([i32; MAX_PLAYERS], usize), SharedItemError> {
        let mut entities = [0; MAX_PLAYERS];
        let mut count = 0;
        for player in &self.players {
            if let Some(peer) = &player.peer {
                if count >= MAX_PLAYERS {
                    return Err(SharedItemError::Shape);
                }
                entities[count] = peer.player_entity();
                count += 1;
            }
        }
        Ok((entities, count))
    }
    fn item_candidate_actor(
        candidate: &mut SharedAlphaRecord,
        player: HostPlayerKey,
        handle: ActorHandle,
        revision: u64,
        inventory: &Inventory,
        cursor: Option<Stack>,
    ) -> Result<(), SharedItemError> {
        let actor = candidate
            .playable
            .actors
            .entries
            .iter_mut()
            .find(|actor| actor.slot as usize == handle.slot())
            .ok_or(SharedItemError::Shape)?;
        if actor.inventory.len() != PLAYER_SLOTS + 1 || inventory.slots().len() != PLAYER_SLOTS {
            return Err(SharedItemError::Shape);
        }
        for (destination, stack) in actor.inventory[..PLAYER_SLOTS]
            .iter_mut()
            .zip(inventory.slots())
        {
            *destination = stack.map(stored_stack);
        }
        actor.inventory[PLAYER_SLOTS] = cursor.map(stored_stack);
        actor.revision = revision;
        candidate
            .playable
            .identities
            .iter_mut()
            .find(|identity| identity.key == player.0)
            .ok_or(SharedItemError::Shape)?
            .revision = revision;
        candidate
            .playable
            .motions
            .iter_mut()
            .find(|motion| motion.slot as usize == handle.slot())
            .ok_or(SharedItemError::Shape)?
            .revision = revision;
        Ok(())
    }
    fn item_peer_error(error: SharedPeerError) -> SharedItemError {
        let error = match error {
            SharedPeerError::Busy => SharedOperationError::Busy,
            SharedPeerError::StaleGeneration => SharedOperationError::Stale,
            SharedPeerError::Mapping => SharedOperationError::Mapping,
            SharedPeerError::CounterOverflow => SharedOperationError::CounterOverflow,
            SharedPeerError::Publication(error) => SharedOperationError::Publication(error),
            _ => SharedOperationError::Model,
        };
        SharedItemError::Play(SharedPlayError::Owner(error))
    }
}

impl SharedAlphaOwner {
    /// One globally bounded operation for one actual finalized group credit.
    /// Visibility catch-up precedes pickup. Ordinary input never earns credit.
    pub fn prepare_v2_item_step<'a>(
        &'a mut self,
        credit: &'a mut Option<SharedItemTickCredit>,
        permits: &[&SharedResidentPermit],
    ) -> Result<PreparedSharedItems<'a>, SharedItemError> {
        let source = credit.as_ref().ok_or(SharedItemError::Shape)?;
        let fence = self
            .validate_item_credit(source, permits)
            .map_err(SharedItemError::Play)?;
        let mut canonical = [None; MAX_PLAYERS];
        for permit in permits {
            let index = self
                .players
                .iter()
                .position(|player| player.identity == permit.player())
                .ok_or(SharedItemError::Shape)?;
            if canonical[index].is_some() {
                return Err(SharedItemError::Shape);
            }
            canonical[index] = Some(*permit);
        }
        // A previous native segment is retained separately from the queue. It
        // must not be overwritten or mistaken for an empty transport owner.
        if self.players.iter().enumerate().any(|(index, player)| {
            canonical[index].is_some()
                && (player.native_output.is_some() || player.loading_reservation.is_some())
        }) {
            return Err(SharedItemError::Play(SharedPlayError::Owner(
                SharedOperationError::Busy,
            )));
        }
        let (entities, entity_count) = self.item_roster()?;
        let mut visibility = None;
        for (index, permit) in canonical.iter().enumerate() {
            let Some(permit) = permit else {
                continue;
            };
            let peer = self.players[index]
                .peer
                .as_ref()
                .ok_or(SharedItemError::Shape)?;
            for (item_index, item) in self.ground.items().iter().enumerate() {
                if !peer
                    .item_visible(permit.generation(), item.id)
                    .map_err(Self::item_peer_error)?
                {
                    visibility = Some((index, item_index, item.id, permit.generation()));
                    break;
                }
            }
            if visibility.is_some() {
                break;
            }
        }
        if let Some((index, item_index, item_id, generation)) = visibility {
            let resident = self.players[index].identity;
            let preview = SharedGroundVisibilityPreview {
                items: self.ground.items(),
                resident_entities: &entities[..entity_count],
            };
            let output = self.players[index]
                .peer
                .as_mut()
                .ok_or(SharedItemError::Shape)?
                .prepare_shared_ground_visibility(generation, &preview, item_index)
                .map_err(Self::item_peer_error)?;
            let mut outputs = std::array::from_fn(|_| None);
            outputs[index] = Some(ItemOutput::Drop(output));
            return Ok(PreparedSharedItems {
                model: ItemModel::None,
                outputs,
                fence,
                credit: Some(credit),
                outcome: SharedItemOutcome::Visibility { resident, item_id },
            });
        }
        let state = self.v2_motion.as_ref().ok_or(SharedItemError::Shape)?;
        let mut selected = None;
        for (index, permit) in canonical.iter().enumerate() {
            let Some(permit) = permit else {
                continue;
            };
            if !source.allows_collector(permit) {
                continue;
            }
            let player = &self.players[index];
            if player
                .v2_loading_permit
                .as_ref()
                .is_none_or(|loading| loading.correction().pending().is_some())
            {
                continue;
            }
            let actor = self.actors.view(player.actor).map_err(|error| {
                SharedItemError::Play(SharedPlayError::Owner(SharedOperationError::Actor(error)))
            })?;
            let position = state.residents[index]
                .as_ref()
                .ok_or(SharedItemError::Shape)?
                .motion
                .snapshot()
                .position;
            for item in self.ground.items() {
                if self.ground.tick() < item.available_at {
                    continue;
                }
                let squared = [
                    f64::from(item.position.x) + 0.5 - position[0],
                    f64::from(item.position.y) + 0.5 - position[1],
                    f64::from(item.position.z) + 0.5 - position[2],
                ]
                .into_iter()
                .map(|axis| axis * axis)
                .sum::<f64>();
                if squared > PICKUP_RADIUS_SQUARED {
                    continue;
                }
                // Eligibility only: the original actor insertion guard remains
                // the authority for exact merge order and accepted count.
                let capacity = InventoryLayout::player_custody()
                    .ordinary_storage()
                    .any(|slot| match actor.inventory.slots()[slot] {
                        None => true,
                        Some(stack) => {
                            stack.same_item(item.stack)
                                && stack.count()
                                    < item.stack.effective_max_count(actor.inventory.max_count())
                        }
                    });
                if capacity {
                    selected = Some((index, item.id));
                    break;
                }
            }
            if selected.is_some() {
                break;
            }
        }
        if let Some((index, item_id)) = selected {
            return self.prepare_item_pickup_fields(index, item_id, canonical, fence, credit);
        }
        Ok(PreparedSharedItems {
            model: ItemModel::None,
            outputs: std::array::from_fn(|_| None),
            fence,
            credit: Some(credit),
            outcome: SharedItemOutcome::Noop,
        })
    }

    fn prepare_item_pickup_fields<'a>(
        &'a mut self,
        index: usize,
        item_id: u64,
        canonical: [Option<&SharedResidentPermit>; MAX_PLAYERS],
        fence: SharedV2ActionFence,
        credit: &'a mut Option<SharedItemTickCredit>,
    ) -> Result<PreparedSharedItems<'a>, SharedItemError> {
        let mut candidate = self.snapshot().map_err(|error| {
            SharedItemError::Play(SharedPlayError::Owner(SharedOperationError::Snapshot(
                error,
            )))
        })?;
        let (entities, entity_count) = self.item_roster()?;
        let player = &self.players[index];
        let actor = self.actors.view(player.actor).map_err(|error| {
            SharedItemError::Play(SharedPlayError::Owner(SharedOperationError::Actor(error)))
        })?;
        let item = self
            .ground
            .items()
            .iter()
            .find(|item| item.id == item_id)
            .copied()
            .ok_or(SharedItemError::Shape)?;
        let intent = crate::ground_pickup::PickupIntent {
            actor: player.actor,
            actor_revision: actor.revision,
            menu_revision: player.cursor.revision(),
            ground_revision: self.ground.revision(),
            item_id,
            expected_stack: item.stack,
        };
        let witness = match player.tracking.as_ref() {
            Some(crate::action_tracking::ActionTracking::Resource(progress)) => {
                progress.pickup_witness(&self.actors, &self.world, &self.ground)
            }
            _ => return Err(SharedItemError::Shape),
        };
        let state = self.v2_motion.as_ref().ok_or(SharedItemError::Shape)?;
        // Exact fractional radius admission happened above. Radius four here
        // encloses integer-anchor rounding; it never grants extra pickup reach.
        let policy = crate::ground_pickup::PickupPolicy::new(
            self.world.position(),
            state.context.minimum_y,
            state.context.maximum_y,
            4.0,
            InventoryLayout::player_custody(),
            PLAYER_SLOTS,
        )
        .map_err(SharedItemError::Pickup)?;
        let ground_revision = self.ground.revision();
        let ground_tick = self.ground.tick();
        let ground_next = self.ground.next_id();
        let (before, after) = self.players.split_at_mut(index);
        let (player, tail) = after.split_first_mut().ok_or(SharedItemError::Shape)?;
        let pickup = crate::ground_pickup::prepare_ground_pickup(
            &mut self.actors,
            &mut player.cursor,
            &mut self.ground,
            intent,
            policy,
        )
        .map_err(SharedItemError::Pickup)?;
        let report = pickup.report();
        let mut next_ledger = self.ledger;
        next_ledger.revision = next_ledger
            .revision
            .checked_add(1)
            .ok_or(SharedItemError::Overflow)?;
        Self::item_candidate_actor(
            &mut candidate,
            player.identity,
            player.actor,
            report.inventory.revision,
            pickup.preview_inventory(),
            report.inventory.cursor,
        )?;
        candidate.ground = shared_live_ground::capture_entries(
            pickup.preview_ground(),
            ground_revision
                .checked_add(1)
                .ok_or(SharedItemError::Overflow)?,
            ground_tick,
            ground_next,
        )
        .map_err(|error| {
            SharedItemError::Play(SharedPlayError::Owner(SharedOperationError::Snapshot(
                error,
            )))
        })?;
        candidate.ledger = next_ledger;
        validate_shared_alpha_record(&candidate, checkpoint_limits())
            .map_err(SharedItemError::Record)?;
        let capability = SharedV2PickupCapability {
            pickup: &pickup,
            world: &self.world,
        };
        let mining = match player.tracking.as_mut() {
            Some(crate::action_tracking::ActionTracking::Resource(progress)) => progress
                .prepare_shared_pickup_rebase(witness, &capability)
                .map_err(|error| SharedItemError::Play(SharedPlayError::Mining(error)))?,
            _ => return Err(SharedItemError::Shape),
        };
        let collector_entity = player
            .peer
            .as_ref()
            .ok_or(SharedItemError::Shape)?
            .player_entity();
        let preview = SharedPickupPreview {
            inventory: pickup.preview_inventory(),
            report,
            collector_entity,
            resident_entities: &entities[..entity_count],
        };
        let mut outputs = std::array::from_fn(|_| None);
        let permit = canonical[index].ok_or(SharedItemError::Shape)?;
        outputs[index] = Some(ItemOutput::Pickup(
            player
                .peer
                .as_mut()
                .ok_or(SharedItemError::Shape)?
                .prepare_shared_pickup_collector(permit.generation(), &preview)
                .map_err(Self::item_peer_error)?,
        ));
        for (ordinal, observer) in before.iter_mut().enumerate().chain(
            tail.iter_mut()
                .enumerate()
                .map(|(offset, player)| (index + 1 + offset, player)),
        ) {
            let Some(permit) = canonical[ordinal] else {
                continue;
            };
            outputs[ordinal] = Some(ItemOutput::Pickup(
                observer
                    .peer
                    .as_mut()
                    .ok_or(SharedItemError::Shape)?
                    .prepare_shared_pickup_observer(permit.generation(), &preview)
                    .map_err(Self::item_peer_error)?,
            ));
        }
        Ok(PreparedSharedItems {
            model: ItemModel::Pickup {
                pickup,
                ledger: &mut self.ledger,
                next_ledger,
                motion: &mut player.motion,
                next_revision: report.inventory.revision,
                mining,
            },
            outputs,
            fence,
            credit: Some(credit),
            outcome: SharedItemOutcome::Pickup {
                collector: player.identity,
                item_id,
                accepted: report.inventory.accepted,
            },
        })
    }
}

impl SharedAlphaOwner {
    /// Q controls are not dig predictions: repeated sequence-zero 4/all and
    /// 5/one requests are legitimate. Prepared actual revisions fence retries.
    pub fn prepare_v2_selected_drop<'a>(
        &'a mut self,
        permit: &SharedResidentPermit,
        observers: &[&SharedResidentPermit],
        request: ironleaf_java::gameplay::PlayerAction,
    ) -> Result<PreparedSharedItems<'a>, SharedItemError> {
        if !matches!(request.action, 4 | 5) || request.sequence < 0 {
            return Err(SharedItemError::Shape);
        }
        // Preserve original mode and actual permit validation before reading
        // this resident's correction owner. This is not an inference from a
        // later Busy: queue/fence refusals remain separately retryable.
        if self.mode != OwnerMode::V2Operational {
            return Err(SharedItemError::Play(SharedPlayError::Owner(
                SharedOperationError::Frozen,
            )));
        }
        self.validate_permit(permit)
            .map_err(|error| SharedItemError::Play(SharedPlayError::Owner(error)))?;
        let resident = self
            .players
            .iter()
            .find(|resident| resident.identity == permit.player())
            .ok_or(SharedItemError::Play(SharedPlayError::Owner(
                SharedOperationError::UnknownResident,
            )))?;
        let loading = resident
            .v2_loading_permit
            .as_ref()
            .ok_or(SharedItemError::Play(SharedPlayError::Owner(
                SharedOperationError::Stale,
            )))?;
        if loading.correction().pending().is_some() {
            return Err(SharedItemError::CorrectionPending);
        }
        let fence = self
            .begin_v2_play_transaction(permit)
            .map_err(|error| SharedItemError::Play(SharedPlayError::Owner(error)))?;
        let canonical = self
            .validate_v2_item_subscribers(permit, observers)
            .map_err(|error| SharedItemError::Play(SharedPlayError::Owner(error)))?;
        if self.players.iter().enumerate().any(|(index, player)| {
            canonical[index].is_some()
                && (player.native_output.is_some() || player.loading_reservation.is_some())
        }) {
            return Err(SharedItemError::Play(SharedPlayError::Owner(
                SharedOperationError::Busy,
            )));
        }
        let index = self
            .players
            .iter()
            .position(|player| player.identity == permit.player())
            .ok_or(SharedItemError::Shape)?;
        let player = &self.players[index];
        let actor = self.actors.view(player.actor).map_err(|error| {
            SharedItemError::Play(SharedPlayError::Owner(SharedOperationError::Actor(error)))
        })?;
        let selected = match player.tracking.as_ref() {
            Some(crate::action_tracking::ActionTracking::Resource(progress)) => {
                usize::from(progress.selected_slot())
            }
            _ => return Err(SharedItemError::Shape),
        };
        let Some(stack) = actor.inventory.slots().get(selected).copied().flatten() else {
            return Ok(PreparedSharedItems {
                model: ItemModel::None,
                outputs: std::array::from_fn(|_| None),
                fence,
                credit: None,
                outcome: SharedItemOutcome::Noop,
            });
        };
        let count = if request.action == 4 {
            stack.count()
        } else {
            1
        };
        let actor_revision = actor.revision;
        let handle = player.actor;
        let menu_revision = player.cursor.revision();
        let state = self.v2_motion.as_ref().ok_or(SharedItemError::Shape)?;
        let actual = state.residents[index]
            .as_ref()
            .ok_or(SharedItemError::Shape)?;
        let anchor = crate::fractional_survival::motion_cell(
            &self.world,
            state.context,
            actual.motion.snapshot().position,
        )
        .map_err(|error| SharedItemError::Play(SharedPlayError::Boundary(error)))?;
        if anchor != actor.position {
            return Err(SharedItemError::Shape);
        }
        let mut candidate = self.snapshot().map_err(|error| {
            SharedItemError::Play(SharedPlayError::Owner(SharedOperationError::Snapshot(
                error,
            )))
        })?;
        let (entities, entity_count) = self.item_roster()?;
        let ground_revision = self.ground.revision();
        let ground_tick = self.ground.tick();
        let ground_next = self.ground.next_id();
        let (before, after) = self.players.split_at_mut(index);
        let (player, tail) = after.split_first_mut().ok_or(SharedItemError::Shape)?;
        let extraction = self
            .actors
            .prepare_extraction(
                handle,
                actor_revision,
                &mut player.cursor,
                ironleaf_sim::inventory::InventoryExtraction {
                    source: ironleaf_sim::inventory::InventorySource::Slot(selected),
                    expected_stack: stack,
                    count,
                },
                InventoryLayout::player_custody(),
                menu_revision,
                PLAYER_SLOTS,
            )
            .map_err(SharedItemError::Inventory)?;
        let ground = self
            .ground
            .prepare_spawn(
                ground_revision,
                anchor,
                extraction.removed(),
                VOLUNTARY_PICKUP_DELAY,
            )
            .map_err(SharedItemError::Ground)?;
        let item = match ground.change() {
            ironleaf_sim::ground_items::GroundChange::Spawned(item) => item,
            _ => return Err(SharedItemError::Shape),
        };
        let mut next_ledger = self.ledger;
        next_ledger.revision = next_ledger
            .revision
            .checked_add(1)
            .ok_or(SharedItemError::Overflow)?;
        let revision = extraction.actor_revision();
        Self::item_candidate_actor(
            &mut candidate,
            player.identity,
            handle,
            revision,
            extraction.inventory(),
            extraction.cursor(),
        )?;
        candidate.ground = shared_live_ground::capture_entries(
            ground.preview(),
            ground_revision
                .checked_add(1)
                .ok_or(SharedItemError::Overflow)?,
            ground_tick,
            ground_next
                .checked_add(1)
                .ok_or(SharedItemError::Overflow)?,
        )
        .map_err(|error| {
            SharedItemError::Play(SharedPlayError::Owner(SharedOperationError::Snapshot(
                error,
            )))
        })?;
        candidate.ledger = next_ledger;
        validate_shared_alpha_record(&candidate, checkpoint_limits())
            .map_err(SharedItemError::Record)?;
        let collector_entity = player
            .peer
            .as_ref()
            .ok_or(SharedItemError::Shape)?
            .player_entity();
        let preview = SharedDropPreview {
            inventory: extraction.inventory(),
            cursor: extraction.cursor(),
            item,
            collector_entity,
            resident_entities: &entities[..entity_count],
        };
        let mut outputs = std::array::from_fn(|_| None);
        outputs[index] = Some(ItemOutput::Drop(
            player
                .peer
                .as_mut()
                .ok_or(SharedItemError::Shape)?
                .prepare_shared_selected_drop(permit.generation(), &preview)
                .map_err(Self::item_peer_error)?,
        ));
        for (ordinal, observer) in before.iter_mut().enumerate().chain(
            tail.iter_mut()
                .enumerate()
                .map(|(offset, player)| (index + 1 + offset, player)),
        ) {
            let Some((_, generation)) = canonical[ordinal] else {
                continue;
            };
            outputs[ordinal] = Some(ItemOutput::Drop(
                observer
                    .peer
                    .as_mut()
                    .ok_or(SharedItemError::Shape)?
                    .prepare_shared_observed_drop(generation, &preview)
                    .map_err(Self::item_peer_error)?,
            ));
        }
        let mining = match player.tracking.as_mut() {
            Some(crate::action_tracking::ActionTracking::Resource(progress)) => progress,
            _ => return Err(SharedItemError::Shape),
        };
        Ok(PreparedSharedItems {
            model: ItemModel::Drop {
                extraction,
                ground,
                ledger: &mut self.ledger,
                next_ledger,
                motion: &mut player.motion,
                next_revision: revision,
                mining,
            },
            outputs,
            fence,
            credit: None,
            outcome: SharedItemOutcome::Drop {
                player: player.identity,
                item_id: item.id,
                count,
            },
        })
    }
}
