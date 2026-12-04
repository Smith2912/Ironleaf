//! Resource mode in the existing survival owner. All profiles and timings are
//! explicit original policies; no Minecraft catalog or native admission follows.
use super::*;
use crate::{
    actors::PreparedActorDebit,
    ground_pickup::{PickupIntent, PickupPolicy, PickupReport},
    mining_harvest::{
        HarvestIntent, HarvestPolicy, HarvestReport, InstantHarvestTarget, PreparedAccountedPickup,
        PreparedHarvest, prepare_accounted_pickup, prepare_delayed_harvest, prepare_harvest,
        prepare_instant_harvest,
    },
    mining_progress::{MiningProgress, MiningTiming, PreparedMiningChange},
    mining_resources::{
        MiningResourceProfile, MiningResources, PreparedResourceTransition, ResourceEffect,
        ResourceView,
    },
    resource_custody::{ResourceCustodyError, ResourceSessionSnapshot},
};
use ironleaf_sim::{
    ground_items::{GroundItem, GroundItems, PreparedGroundTick},
    inventory::PreparedInventoryRevision,
};

fn terrain_timing(state: BlockState) -> Result<MiningTiming, FractionalError> {
    use crate::mining_rates::{
        CobblestoneTool, MiningInterval, OrdinaryHardness, hand_mining_rate, stone_rate,
    };
    use crate::normal_region::{DIRT, GRASS, OAK_LEAVES, OAK_LOG, SHORT_GRASS};
    if state == SHORT_GRASS {
        return Ok(MiningTiming::instant());
    }
    let hand_hardness = match state {
        s if s == GRASS => Some(0.6),
        s if s == DIRT => Some(0.5),
        s if s == OAK_LOG => Some(2.0),
        s if s == OAK_LEAVES => Some(0.2),
        _ => None,
    };
    let timing = |grounded| {
        let (hand, tool) = if let Some(hardness) = hand_hardness {
            let rate = hand_mining_rate(OrdinaryHardness::Timed(hardness), grounded);
            (rate, rate)
        } else {
            (
                stone_rate(CobblestoneTool::Hand, grounded),
                stone_rate(CobblestoneTool::StonePickaxe, grounded),
            )
        };
        let intervals = |rate: Result<crate::mining_rates::MiningRate, _>| {
            rate.and_then(|rate| rate.intervals(1000))
                .map_err(|_| FractionalError::InvalidStarter)
        };
        let delta = |interval| match interval {
            MiningInterval::Reached {
                start_tick_delta, ..
            } => Ok(start_tick_delta),
            _ => Err(FractionalError::InvalidStarter),
        };
        let (hand, tool) = (intervals(hand)?, intervals(tool)?);
        let ready = MiningTiming::new(delta(hand.stop_acceptance)?, delta(tool.stop_acceptance)?)
            .map_err(|_| FractionalError::InvalidStarter)?;
        ready
            .with_delayed_completion(delta(hand.full)?, delta(tool.full)?)
            .map_err(|_| FractionalError::InvalidStarter)
    };
    timing(true)?
        .with_airborne_timing(timing(false)?)
        .map_err(|_| FractionalError::InvalidStarter)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResourceModeConfig {
    profile: MiningResourceProfile,
    timing: MiningTiming,
    harvest: HarvestPolicy,
    maximum_ground_items: usize,
    maximum_ground_units: u64,
    pickup_radius: f64,
}
impl ResourceModeConfig {
    pub fn new(
        profile: MiningResourceProfile,
        timing: MiningTiming,
        harvest: HarvestPolicy,
        maximum_ground_items: usize,
        maximum_ground_units: u64,
        pickup_radius: f64,
    ) -> Result<Self, FractionalError> {
        if maximum_ground_items > 256
            || harvest.wear_cost == 0
            || harvest.maximum_staged_slots > 256
            || harvest.maximum_staged_entries > 4096
            || !pickup_radius.is_finite()
            || !(0.0..=2.0).contains(&pickup_radius)
        {
            return Err(FractionalError::InvalidStarter);
        }
        Ok(Self {
            profile,
            timing,
            harvest,
            maximum_ground_items,
            maximum_ground_units,
            pickup_radius,
        })
    }
    pub fn profile(self) -> MiningResourceProfile {
        self.profile
    }
    pub fn timing(self) -> MiningTiming {
        self.timing
    }
    pub fn harvest(self) -> HarvestPolicy {
        self.harvest
    }

    /// Use the expanded staging allowance only with its disposable editor.
    pub fn for_full_depth_region(mut self, editor: &ChunkEditor) -> Self {
        if editor.entry_ceiling() == crate::edit_owner::FULL_DEPTH_REGION_ENTRIES {
            self.harvest.maximum_staged_entries = editor.entry_ceiling();
        }
        self
    }
}
#[derive(Debug)]
pub(super) struct OwnedResources {
    pub(super) config: ResourceModeConfig,
    pub(super) ground: GroundItems,
    pub(super) ledger: MiningResources,
}

#[must_use = "admit the complete harvest output before committing any owner"]
pub struct PreparedResourceHarvest<'a> {
    harvest: PreparedHarvest<'a>,
    motion: Option<PreparedMotionChange<'a>>,
    actions: &'a mut u32,
    next_actions: u32,
}
impl PreparedResourceHarvest<'_> {
    pub fn report(&self) -> HarvestReport {
        self.harvest.report()
    }
    pub fn inventory(&self) -> &Inventory {
        self.harvest.preview_inventory()
    }
    pub fn ground(&self) -> &[GroundItem] {
        self.harvest.preview_ground()
    }
    pub fn motion(&self) -> Option<MotionSnapshot> {
        self.motion.as_ref().map(|value| value.preview().snapshot)
    }
    pub fn commit(self) -> HarvestReport {
        let report = self.harvest.commit();
        if let Some(motion) = self.motion {
            motion.commit();
        }
        *self.actions = self.next_actions;
        report
    }
}
#[must_use = "admit the complete pickup output before committing any owner"]
pub struct PreparedResourcePickup<'a> {
    pickup: PreparedAccountedPickup<'a>,
    mining: Option<crate::mining_progress::PreparedMiningPickup<'a>>,
    actions: &'a mut u32,
    next_actions: u32,
}
impl PreparedResourcePickup<'_> {
    pub fn report(&self) -> PickupReport {
        self.pickup.report()
    }
    pub fn inventory(&self) -> &Inventory {
        self.pickup.preview_inventory()
    }
    pub fn ground(&self) -> &[GroundItem] {
        self.pickup.preview_ground()
    }
    pub fn commit(self) -> PickupReport {
        let report = self.pickup.commit();
        if let Some(mining) = self.mining {
            mining.commit();
        }
        *self.actions = self.next_actions;
        report
    }
}
#[must_use = "admit complete placement output before commit, or discard all owners"]
pub struct PreparedResourcePlacement<'a> {
    editor: &'a mut ChunkEditor,
    candidate: ChunkEditor,
    debit: PreparedActorDebit<'a>,
    motion: Option<PreparedMotionChange<'a>>,
    ledger: PreparedResourceTransition<'a>,
    menu: PreparedInventoryRevision<'a>,
    _ground: &'a GroundItems,
    actions: &'a mut u32,
    next_actions: u32,
    report: FractionalAction,
}
impl PreparedResourcePlacement<'_> {
    pub fn report(&self) -> &FractionalAction {
        &self.report
    }
    pub fn inventory(&self) -> &Inventory {
        self.debit.preview_inventory()
    }
    pub fn menu_revision(&self) -> u64 {
        self.menu.revision()
    }
    pub fn commit(self) -> FractionalAction {
        *self.editor = self.candidate;
        self.debit.commit();
        if let Some(motion) = self.motion {
            motion.commit();
        }
        self.ledger.commit();
        self.menu.commit();
        *self.actions = self.next_actions;
        self.report
    }
}
enum ResourceHarvestKind {
    Standard,
    Delayed,
    Instant,
}
impl FractionalSurvival {
    /// Explicit private staging only. Absence of saved resource custody is not a
    /// fresh-budget grant. Native callers must retain their authoritative source.
    pub fn restore_resource_mode(
        parts: FractionalSessionParts,
        context: FlatContext,
        config: ResourceModeConfig,
        motion: Option<(MotionProfile, u64)>,
    ) -> Result<Self, FractionalError> {
        if config.harvest.maximum_staged_entries > parts.editor.entry_ceiling() {
            return Err(FractionalError::InvalidStarter);
        }
        let saved = parts
            .resources
            .as_ref()
            .ok_or(FractionalError::ResourceModeRequired)?;
        let (ground, ledger) = saved
            .restore_owners(
                &parts.editor,
                &parts.actor.inventory,
                parts.cursor.cursor(),
                config.profile,
                config.maximum_ground_items,
                config.maximum_ground_units,
            )
            .map_err(FractionalError::ResourceCustody)?;
        if parts.motion.is_some() && motion.is_none() {
            return Err(FractionalError::Unsupported);
        }
        let motion = match motion {
            Some((profile, tick)) => {
                if tick != ground.tick() {
                    return Err(FractionalError::Ground(
                        ironleaf_sim::ground_items::GroundItemError::UnexpectedTick {
                            expected: ground.tick(),
                            supplied: tick,
                        },
                    ));
                }
                Some(MotionRestore {
                    profile,
                    tick,
                    snapshot: parts.motion,
                })
            }
            None => None,
        };
        Self::restore_inner(
            parts.editor,
            parts.actor,
            parts.cursor,
            context,
            config.profile.material(),
            config.profile.resource(),
            true,
            motion,
            Some(OwnedResources {
                config,
                ground,
                ledger,
            }),
        )
    }
    pub fn resource_config(&self) -> Option<ResourceModeConfig> {
        self.resources.as_ref().map(|value| value.config)
    }
    pub fn resource_tick(&self) -> Option<u64> {
        self.resources.as_ref().map(|value| value.ground.tick())
    }
    pub fn ground_items(&self) -> &[GroundItem] {
        self.resources
            .as_ref()
            .map_or(&[], |value| value.ground.items())
    }
    pub fn resource_snapshot(
        &self,
    ) -> Result<Option<ResourceSessionSnapshot>, ResourceCustodyError> {
        self.resources
            .as_ref()
            .map(|value| {
                let actor = self.actors.view(self.handle).map_err(|_| {
                    ResourceCustodyError::Ledger(
                        crate::mining_resources::MiningResourceError::InventoryShape,
                    )
                })?;
                value
                    .ledger
                    .validate(ResourceView {
                        editor: &self.editor,
                        inventory: actor.inventory,
                        cursor: self.inventory_session.cursor(),
                        ground: value.ground.items(),
                    })
                    .map_err(ResourceCustodyError::Ledger)?;
                ResourceSessionSnapshot::capture(&value.ground, &value.ledger)
            })
            .transpose()
    }
    /// Ground-only resource clock. Physics mode advances the same clock through
    /// prepare_motion_step; a packet or correction acknowledgement grants no tick.
    pub fn prepare_resource_tick(
        &mut self,
        next: u64,
    ) -> Result<PreparedGroundTick<'_>, FractionalError> {
        if self.motion.is_some() {
            return Err(FractionalError::Unsupported);
        }
        self.resources
            .as_mut()
            .ok_or(FractionalError::ResourceModeRequired)?
            .ground
            .prepare_tick(next)
            .map_err(FractionalError::Ground)
    }
    pub fn prepare_mining_start<'a>(
        &mut self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, FractionalError> {
        let resource = self
            .resources
            .as_ref()
            .ok_or(FractionalError::ResourceModeRequired)?;
        if progress.profile() != resource.config.profile
            || progress.timing() != resource.config.timing
        {
            return Err(FractionalError::InvalidStarter);
        }
        let revision = self.actor().map_err(FractionalError::Actor)?.revision;
        self.target(revision, self.editor.revision(), target)?;
        let grounded = self
            .motion_snapshot()
            .is_none_or(|snapshot| snapshot.grounded);
        let state = self
            .editor
            .block(target)
            .map_err(|_| FractionalError::Boundary)?;
        let profile = resource
            .config
            .profile
            .for_region_target(&self.editor, state);
        let prepared = if profile != resource.config.profile {
            progress.prepare_bound_start_in_motion(
                sequence,
                target,
                &self.actors,
                self.handle,
                &self.editor,
                &resource.ground,
                self.context,
                profile,
                terrain_timing(state)?,
                false,
                grounded,
            )
        } else {
            progress.prepare_start_in_motion(
                sequence,
                target,
                &self.actors,
                self.handle,
                &self.editor,
                &resource.ground,
                self.context,
                grounded,
            )
        };
        prepared.map_err(|value| {
            FractionalError::Harvest(crate::mining_harvest::HarvestError::Sequence(value))
        })
    }
    pub fn prepare_mining_cancel<'a>(
        &mut self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, crate::action_sequence::SequenceError> {
        progress.prepare_cancel(sequence, target, &self.actors, &self.editor)
    }
    pub fn prepare_pending_mining_finish<'a>(
        &mut self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, FractionalError> {
        let resource = self
            .resources
            .as_ref()
            .ok_or(FractionalError::ResourceModeRequired)?;
        if progress.profile() != resource.config.profile
            || progress.timing() != resource.config.timing
        {
            return Err(FractionalError::InvalidStarter);
        }
        let revision = self.actor().map_err(FractionalError::Actor)?.revision;
        self.target(revision, self.editor.revision(), target)?;
        progress
            .prepare_pending_finish(
                sequence,
                target,
                &self.actors,
                &self.editor,
                &resource.ground,
            )
            .map_err(|error| {
                FractionalError::Harvest(crate::mining_harvest::HarvestError::Sequence(error))
            })
    }
    pub fn harvest_intent(
        &self,
        sequence: i32,
        target: BlockPos,
    ) -> Result<HarvestIntent, FractionalError> {
        let resource = self
            .resources
            .as_ref()
            .ok_or(FractionalError::ResourceModeRequired)?;
        Ok(HarvestIntent {
            sequence,
            target,
            menu_revision: self.inventory_session.revision(),
            ground_revision: resource.ground.revision(),
            resource_revision: resource.ledger.revision(),
        })
    }
    pub fn prepare_resource_harvest<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        intent: HarvestIntent,
    ) -> Result<PreparedResourceHarvest<'a>, FractionalError> {
        self.prepare_resource_harvest_inner(progress, intent, ResourceHarvestKind::Standard)
    }
    pub fn prepare_delayed_resource_harvest<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        intent: HarvestIntent,
    ) -> Result<PreparedResourceHarvest<'a>, FractionalError> {
        self.prepare_resource_harvest_inner(progress, intent, ResourceHarvestKind::Delayed)
    }
    pub fn prepare_instant_resource_harvest<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        intent: HarvestIntent,
    ) -> Result<PreparedResourceHarvest<'a>, FractionalError> {
        self.prepare_resource_harvest_inner(progress, intent, ResourceHarvestKind::Instant)
    }
    fn prepare_resource_harvest_inner<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        intent: HarvestIntent,
        kind: ResourceHarvestKind,
    ) -> Result<PreparedResourceHarvest<'a>, FractionalError> {
        let revision = self.actor().map_err(FractionalError::Actor)?.revision;
        self.target(revision, self.editor.revision(), intent.target)?;
        let feet = self.cell(self.position)?;
        if self.motion.is_none()
            && intent.target.x == feet.x
            && intent.target.z == feet.z
            && Some(intent.target.y) == feet.y.checked_sub(1)
        {
            return Err(FractionalError::Unsupported);
        }
        let next_actions = self
            .actions
            .checked_add(1)
            .ok_or(FractionalError::ActionLimit)?;
        let grounded = self
            .motion_snapshot()
            .is_none_or(|snapshot| snapshot.grounded);
        let resource = self
            .resources
            .as_mut()
            .ok_or(FractionalError::ResourceModeRequired)?;
        if progress.profile() != resource.config.profile
            || progress.timing() != resource.config.timing
        {
            return Err(FractionalError::InvalidStarter);
        }
        let harvest = match kind {
            ResourceHarvestKind::Delayed => prepare_delayed_harvest(
                progress,
                &mut self.actors,
                &mut self.editor,
                &mut resource.ground,
                &mut self.inventory_session,
                &mut resource.ledger,
                intent,
                resource.config.harvest,
            ),
            ResourceHarvestKind::Standard => prepare_harvest(
                progress,
                &mut self.actors,
                &mut self.editor,
                &mut resource.ground,
                &mut self.inventory_session,
                &mut resource.ledger,
                intent,
                resource.config.harvest,
            ),
            ResourceHarvestKind::Instant => {
                let state = self
                    .editor
                    .block(intent.target)
                    .map_err(|_| FractionalError::Boundary)?;
                let profile = resource
                    .config
                    .profile
                    .for_region_target(&self.editor, state);
                let timing = terrain_timing(state)?;
                if !timing.is_instant() || profile == resource.config.profile {
                    return Err(FractionalError::Harvest(
                        crate::mining_harvest::HarvestError::Mining(
                            crate::mining_progress::MiningRefusal::Target,
                        ),
                    ));
                }
                prepare_instant_harvest(
                    progress,
                    &mut self.actors,
                    &mut self.editor,
                    &mut resource.ground,
                    &mut self.inventory_session,
                    &mut resource.ledger,
                    intent,
                    resource.config.harvest,
                    InstantHarvestTarget {
                        actor: self.handle,
                        context: self.context,
                        profile,
                        timing,
                        other_held_materials: false,
                        grounded,
                    },
                )
            }
        }
        .map_err(FractionalError::Harvest)?;
        let motion = self
            .motion
            .as_mut()
            .map(|motion| {
                motion.prepare_world_reconciliation(|cell| {
                    motion_occupancy(harvest.preview_editor(), self.context, self.fill, cell)
                })
            })
            .transpose()
            .map_err(FractionalError::Motion)?;
        Ok(PreparedResourceHarvest {
            harvest,
            motion,
            actions: &mut self.actions,
            next_actions,
        })
    }
    pub fn pickup_intent(&self, id: u64) -> Result<PickupIntent, FractionalError> {
        let resource = self
            .resources
            .as_ref()
            .ok_or(FractionalError::ResourceModeRequired)?;
        let item = resource
            .ground
            .items()
            .iter()
            .find(|item| item.id == id)
            .ok_or(FractionalError::Harvest(
                crate::mining_harvest::HarvestError::Pickup(
                    crate::ground_pickup::PickupError::MissingItem,
                ),
            ))?;
        Ok(PickupIntent {
            actor: self.handle,
            actor_revision: self.actor().map_err(FractionalError::Actor)?.revision,
            menu_revision: self.inventory_session.revision(),
            ground_revision: resource.ground.revision(),
            item_id: id,
            expected_stack: item.stack,
        })
    }
    pub fn prepare_resource_pickup(
        &mut self,
        intent: PickupIntent,
    ) -> Result<PreparedResourcePickup<'_>, FractionalError> {
        if intent.actor != self.handle {
            return Err(FractionalError::Actor(ActorError::InvalidHandle));
        }
        self.revision(intent.actor_revision)?;
        let next_actions = self
            .actions
            .checked_add(1)
            .ok_or(FractionalError::ActionLimit)?;
        let resource = self
            .resources
            .as_mut()
            .ok_or(FractionalError::ResourceModeRequired)?;
        let item = resource
            .ground
            .items()
            .iter()
            .find(|item| item.id == intent.item_id)
            .ok_or(FractionalError::Harvest(
                crate::mining_harvest::HarvestError::Pickup(
                    crate::ground_pickup::PickupError::MissingItem,
                ),
            ))?;
        let squared = [
            f64::from(item.position.x) - self.position[0],
            f64::from(item.position.y) - self.position[1],
            f64::from(item.position.z) - self.position[2],
        ]
        .iter()
        .map(|value| value * value)
        .sum::<f64>();
        if squared > resource.config.pickup_radius * resource.config.pickup_radius {
            return Err(FractionalError::Reach);
        }
        // Exact fractional preflight above grants reach. Radius4 is only a broad
        // integer-anchor enclosure: configured radius<=2 plus sqrt(3) rounding.
        let policy = PickupPolicy::new(
            self.editor.position(),
            self.context.minimum_y,
            self.context.maximum_y,
            4.0,
            self.inventory_layout,
            resource.config.harvest.maximum_staged_slots,
        )
        .map_err(|value| {
            FractionalError::Harvest(crate::mining_harvest::HarvestError::Pickup(value))
        })?;
        let policy = if self.editor.is_disposable_region() {
            policy.with_region()
        } else {
            policy
        };
        let resource_revision = resource.ledger.revision();
        let pickup = prepare_accounted_pickup(
            &mut self.actors,
            &mut self.inventory_session,
            &mut resource.ground,
            &self.editor,
            &mut resource.ledger,
            intent,
            policy,
            resource_revision,
        )
        .map_err(FractionalError::Harvest)?;
        Ok(PreparedResourcePickup {
            pickup,
            mining: None,
            actions: &mut self.actions,
            next_actions,
        })
    }
    /// Preserve an already-valid timed attempt only through this actual staged
    /// accounted pickup. The unchanged pickup guard locks actor inventory,
    /// position, world, menu, ground and ledger until the paired commit/drop.
    /// No caller-supplied revision can refresh a stale proof.
    pub fn prepare_resource_pickup_with_mining<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        intent: PickupIntent,
    ) -> Result<PreparedResourcePickup<'a>, FractionalError> {
        let resource = self
            .resources
            .as_ref()
            .ok_or(FractionalError::ResourceModeRequired)?;
        let witness = if progress.profile() == resource.config.profile
            && progress.timing() == resource.config.timing
        {
            progress.pickup_witness(&self.actors, &self.editor, &resource.ground)
        } else {
            None
        };
        let mut prepared = self.prepare_resource_pickup(intent)?;
        prepared.mining = progress
            .prepare_pickup_rebase(witness, &prepared.pickup)
            .map_err(|error| {
                FractionalError::Harvest(crate::mining_harvest::HarvestError::Mining(error))
            })?;
        Ok(prepared)
    }
    pub fn prepare_resource_placement(
        &mut self,
        actor_revision: u64,
        world_revision: u64,
        p: BlockPos,
        expected: BlockState,
        slot: usize,
    ) -> Result<PreparedResourcePlacement<'_>, FractionalError> {
        self.check_placement(actor_revision, world_revision, p, expected)?;
        let next_actions = self
            .actions
            .checked_add(1)
            .ok_or(FractionalError::ActionLimit)?;
        let stack = self
            .actor()
            .map_err(FractionalError::Actor)?
            .inventory
            .slots()
            .get(slot)
            .copied()
            .flatten()
            .ok_or(FractionalError::InvalidStarter)?;
        let (replacement, debit_item) = if stack.item() == self.item {
            (self.fill, self.item)
        } else if self.editor.is_disposable_region() {
            let (state, _) = crate::normal_region::region_placeable_block(stack.item())
                .ok_or(FractionalError::InvalidStarter)?;
            (state, stack.item())
        } else {
            return Err(FractionalError::InvalidStarter);
        };
        let resource = self
            .resources
            .as_mut()
            .ok_or(FractionalError::ResourceModeRequired)?;
        let staged = self
            .editor
            .stage_changed(
                BlockCommand {
                    position: p,
                    expected,
                    replacement,
                },
                resource.config.harvest.maximum_staged_entries,
            )
            .map_err(FractionalError::Edit)?;
        let (candidate, event, _, _) = staged.into_parts();
        let motion = self
            .motion
            .as_mut()
            .map(|motion| {
                motion.prepare_world_reconciliation(|cell| {
                    motion_occupancy(&candidate, self.context, self.fill, cell)
                })
            })
            .transpose()
            .map_err(FractionalError::Motion)?;
        let debit = self
            .actors
            .prepare_debit(
                self.handle,
                actor_revision,
                slot,
                stack,
                debit_item,
                1,
                resource.config.harvest.maximum_staged_slots,
            )
            .map_err(FractionalError::Debit)?;
        let effect = if expected == self.editor.default_state() {
            ResourceEffect::Conserve
        } else {
            // Replacing SHORT_GRASS destroys one accounted ground-cover unit
            // while debiting one placement block from inventory.
            ResourceEffect::HandBreak
        };
        let ledger = resource
            .ledger
            .prepare_transition(
                resource.ledger.revision(),
                effect,
                ResourceView {
                    editor: &candidate,
                    inventory: debit.preview_inventory(),
                    cursor: self.inventory_session.cursor(),
                    ground: resource.ground.items(),
                },
            )
            .map_err(FractionalError::Resource)?;
        let menu = self
            .inventory_session
            .prepare_external_revision(self.inventory_session.revision())
            .map_err(FractionalError::InventoryTransaction)?;
        let report = FractionalAction {
            world: event,
            actor_revision: debit.report().revision,
            remaining_items: debit.report().after.map_or(0, |stack| stack.count()),
        };
        Ok(PreparedResourcePlacement {
            editor: &mut self.editor,
            candidate,
            debit,
            motion,
            ledger,
            menu,
            _ground: &resource.ground,
            actions: &mut self.actions,
            next_actions,
            report,
        })
    }
}
