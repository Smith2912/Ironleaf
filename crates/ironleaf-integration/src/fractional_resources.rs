//! Resource mode in the existing survival owner. All profiles and timings are
//! explicit original policies; no Minecraft catalog or native admission follows.
use super::*;
use crate::{
    actors::PreparedActorDebit,
    ground_pickup::{PickupIntent, PickupPolicy, PickupReport},
    mining_harvest::{
        HarvestIntent, HarvestPolicy, HarvestReport, InstantHarvestTarget, PreparedAccountedPickup,
        PreparedHarvest, prepare_accounted_pickup_with_table, prepare_delayed_harvest_with_table,
        prepare_harvest_with_table, prepare_instant_harvest_with_table,
    },
    mining_progress::{MiningProgress, MiningTiming, PreparedMiningChange},
    mining_resources::{
        MiningResourceProfile, MiningResources, PreparedResourceTransition, ResourceEffect,
        ResourceView,
    },
    resource_custody::{ResourceCustodyError, ResourceSessionSnapshot},
};
use ironleaf_sim::{
    crafting::{MatchedFullRecipe, RecipeRules},
    crafting_grid::OwnedTableInputs,
    ground_items::{GroundChange, GroundItem, GroundItems, PreparedGroundTick},
    inventory::{
        ClickButton, CollectionDirection, DistributionPolicy, DistributionTargets, InventoryError,
        InventoryExtraction, InventorySource, PreparedInventoryRevision,
    },
};

const REGION_VOLUNTARY_PICKUP_DELAY: u64 = 40;

fn terrain_timing(state: BlockState, held: Option<Stack>) -> Result<MiningTiming, FractionalError> {
    use crate::mining_rates::{
        MiningInterval, MiningModifiers, OrdinaryHardness, ordinary_profile_mining_rate,
    };
    use crate::normal_region::{region_block_mining_spec, region_tool_spec};
    use ironleaf_sim::mining_tools::{
        BlockMiningBehavior, ComponentProfile, HeldTool, KnownFlag, MiningTarget, TargetToolTags,
    };

    let block_spec = region_block_mining_spec(state).ok_or(FractionalError::InvalidStarter)?;
    if matches!(block_spec.hardness, OrdinaryHardness::Instant) {
        return Ok(MiningTiming::instant());
    }
    let tool_spec = held.and_then(|stack| region_tool_spec(stack.item()));
    let timing = |grounded| {
        let requires_correct_tool = if block_spec.requires_correct_tool {
            KnownFlag::Yes
        } else {
            KnownFlag::No
        };
        let modifiers = MiningModifiers {
            grounded,
            ..MiningModifiers::default()
        };
        let hand = ordinary_profile_mining_rate(
            block_spec.hardness,
            HeldTool::Hand,
            MiningTarget {
                behavior: BlockMiningBehavior::Ordinary,
                requires_correct_tool,
                tags: None,
            },
            modifiers,
        );
        let tool = if let Some(spec) = tool_spec {
            let mineable = if block_spec.effective == Some(spec.family) {
                KnownFlag::Yes
            } else {
                KnownFlag::No
            };
            ordinary_profile_mining_rate(
                block_spec.hardness,
                HeldTool::Stock {
                    family: spec.family,
                    tier: spec.tier,
                    components: ComponentProfile::UnmodifiedStock,
                },
                MiningTarget {
                    behavior: BlockMiningBehavior::Ordinary,
                    requires_correct_tool,
                    tags: Some(TargetToolTags {
                        family: spec.family,
                        tier: spec.tier,
                        mineable,
                        incorrect_for_tier: KnownFlag::No,
                    }),
                },
                modifiers,
            )
        } else {
            hand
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
    pub fn maximum_ground_items(self) -> usize {
        self.maximum_ground_items
    }
    pub fn maximum_ground_units(self) -> u64 {
        self.maximum_ground_units
    }

    /// Use the expanded staging allowance only with its disposable editor.
    pub fn for_full_depth_region(mut self, editor: &ChunkEditor) -> Self {
        if editor.entry_ceiling() == crate::edit_owner::FULL_DEPTH_REGION_ENTRIES {
            self.harvest.maximum_staged_entries = editor.entry_ceiling();
            self.maximum_ground_items = 64;
            self.maximum_ground_units = 2048;
        }
        self
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionTableState {
    pub container_id: i32,
    pub position: BlockPos,
    pub cells: OwnedTableInputs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionCraftTakeMode {
    SingleToCursor,
    QuickMoveToInventory,
    HotbarSwap(usize),
}

#[derive(Debug)]
pub(super) struct OwnedResources {
    pub(super) config: ResourceModeConfig,
    pub(super) ground: GroundItems,
    pub(super) ledger: MiningResources,
    pub(super) region_table: Option<RegionTableState>,
    pub(super) next_region_container_id: i32,
}
impl OwnedResources {
    pub(super) fn table_cells(&self) -> &[Option<Stack>] {
        self.region_table
            .as_ref()
            .map_or(&[], |table| table.cells.cells().as_slice())
    }
}

#[must_use = "admit complete menu output before commit, or drop unchanged"]
pub struct PreparedRegionMenuChange<'a> {
    actor: crate::actors::PreparedActorReplacement<'a>,
    region_table: &'a mut Option<RegionTableState>,
    next_table: Option<RegionTableState>,
    next_region_container_id: &'a mut i32,
    next_container_id_after: i32,
    ground: &'a mut GroundItems,
    next_ground: Option<GroundItems>,
    ledger: PreparedResourceTransition<'a>,
    actions: &'a mut u32,
    next_actions: u32,
    dropped: Vec<GroundItem>,
    crafted: Option<MatchedFullRecipe>,
}
impl PreparedRegionMenuChange<'_> {
    pub fn inventory(&self) -> &Inventory {
        self.actor.inventory()
    }
    pub fn cursor(&self) -> Option<Stack> {
        self.actor.cursor()
    }
    pub fn table(&self) -> Option<&RegionTableState> {
        self.next_table.as_ref()
    }
    pub fn ground(&self) -> &[GroundItem] {
        self.next_ground
            .as_ref()
            .map_or_else(|| self.ground.items(), GroundItems::items)
    }
    pub fn dropped(&self) -> &[GroundItem] {
        &self.dropped
    }
    pub fn crafted(&self) -> Option<MatchedFullRecipe> {
        self.crafted
    }
    pub fn recipe_preview(&self) -> Option<MatchedFullRecipe> {
        match &self.next_table {
            Some(table) => match_region_grid(3, table.cells.cells()),
            None => {
                let slots = self.actor.inventory().slots();
                let mut cells = [None; 9];
                cells[..4].copy_from_slice(slots.get(36..40)?);
                match_region_grid(2, &cells)
            }
        }
        .ok()
    }
    pub fn actor_revision(&self) -> u64 {
        self.actor.report().revision
    }
    pub fn menu_revision(&self) -> u64 {
        self.actor.report().menu_revision
    }
    pub fn commit(self) -> ActorInventoryReport {
        let report = self.actor.commit();
        *self.region_table = self.next_table;
        *self.next_region_container_id = self.next_container_id_after;
        if let Some(next_ground) = self.next_ground {
            *self.ground = next_ground;
        }
        self.ledger.commit();
        *self.actions = self.next_actions;
        report
    }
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
        Self::restore_resource_mode_inner(parts, context, config, motion, None)
    }

    /// Restore full disposable-region session custody with explicit issued/broken
    /// wear totals for wooden/stone survival tools.
    pub fn restore_region_resource_mode(
        parts: FractionalSessionParts,
        context: FlatContext,
        config: ResourceModeConfig,
        motion: Option<(MotionProfile, u64)>,
        issued_wear: u64,
        broken_wear: u64,
    ) -> Result<Self, FractionalError> {
        Self::restore_resource_mode_inner(
            parts,
            context,
            config,
            motion,
            Some((issued_wear, broken_wear)),
        )
    }

    fn restore_resource_mode_inner(
        parts: FractionalSessionParts,
        context: FlatContext,
        config: ResourceModeConfig,
        motion: Option<(MotionProfile, u64)>,
        wear: Option<(u64, u64)>,
    ) -> Result<Self, FractionalError> {
        if config.harvest.maximum_staged_entries > parts.editor.entry_ceiling() {
            return Err(FractionalError::InvalidStarter);
        }
        let saved = parts
            .resources
            .as_ref()
            .ok_or(FractionalError::ResourceModeRequired)?;
        let (ground, ledger) = match wear {
            None => saved.restore_owners(
                &parts.editor,
                &parts.actor.inventory,
                parts.cursor.cursor(),
                config.profile,
                config.maximum_ground_items,
                config.maximum_ground_units,
            ),
            Some((issued_wear, broken_wear)) => saved.restore_owners_with_wear(
                &parts.editor,
                &parts.actor.inventory,
                parts.cursor.cursor(),
                config.profile,
                config.maximum_ground_items,
                config.maximum_ground_units,
                issued_wear,
                broken_wear,
            ),
        }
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
                region_table: None,
                next_region_container_id: 1,
            }),
        )
    }
    pub fn resource_config(&self) -> Option<ResourceModeConfig> {
        self.resources.as_ref().map(|value| value.config)
    }
    pub fn resource_wear_totals(&self) -> Option<(u64, u64)> {
        self.resources
            .as_ref()
            .map(|value| (value.ledger.issued_wear(), value.ledger.broken_wear()))
    }
    pub fn resource_tick(&self) -> Option<u64> {
        self.resources.as_ref().map(|value| value.ground.tick())
    }
    pub fn ground_items(&self) -> &[GroundItem] {
        self.resources
            .as_ref()
            .map_or(&[], |value| value.ground.items())
    }
    pub fn is_region_mode(&self) -> bool {
        self.editor.is_disposable_region() && self.resources.is_some()
    }
    pub fn region_table(&self) -> Option<(i32, BlockPos, &[Option<Stack>; 9])> {
        self.resources
            .as_ref()?
            .region_table
            .as_ref()
            .map(|table| (table.container_id, table.position, table.cells.cells()))
    }
    pub fn region_recipe_preview(&self) -> Option<MatchedFullRecipe> {
        if !self.editor.is_disposable_region() {
            return None;
        }
        let resource = self.resources.as_ref()?;
        match &resource.region_table {
            Some(table) => {
                if self.editor.block(table.position).ok()
                    != Some(crate::normal_region::CRAFTING_TABLE)
                    || !region_table_in_reach(self.position, table.position)
                {
                    return None;
                }
                match_region_grid(3, table.cells.cells()).ok()
            }
            None => {
                let actor = self.actor().ok()?;
                let mut cells = [None; 9];
                cells[..4].copy_from_slice(actor.inventory.slots().get(36..40)?);
                match_region_grid(2, &cells).ok()
            }
        }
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
                    .validate_with_table(
                        ResourceView {
                            editor: &self.editor,
                            inventory: actor.inventory,
                            cursor: self.inventory_session.cursor(),
                            ground: value.ground.items(),
                        },
                        value.table_cells(),
                    )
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
        let held = self
            .actor()
            .map_err(FractionalError::Actor)?
            .inventory
            .slots()
            .get(usize::from(progress.selected_slot()))
            .copied()
            .flatten();
        let state = self
            .editor
            .block(target)
            .map_err(|_| FractionalError::Boundary)?;
        let profile =
            resource
                .config
                .profile
                .for_region_target_with_held(&self.editor, state, held);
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
                terrain_timing(state, held)?,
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
        let held = self
            .actor()
            .map_err(FractionalError::Actor)?
            .inventory
            .slots()
            .get(usize::from(progress.selected_slot()))
            .copied()
            .flatten();
        let resource = self
            .resources
            .as_mut()
            .ok_or(FractionalError::ResourceModeRequired)?;
        if progress.profile() != resource.config.profile
            || progress.timing() != resource.config.timing
        {
            return Err(FractionalError::InvalidStarter);
        }
        let table_cells: [Option<Stack>; 9] = resource
            .region_table
            .as_ref()
            .map_or([None; 9], |table| *table.cells.cells());
        let table_slice = if resource.region_table.is_some() {
            &table_cells[..]
        } else {
            &[]
        };
        let harvest = match kind {
            ResourceHarvestKind::Delayed => prepare_delayed_harvest_with_table(
                progress,
                &mut self.actors,
                &mut self.editor,
                &mut resource.ground,
                &mut self.inventory_session,
                &mut resource.ledger,
                intent,
                resource.config.harvest,
                table_slice,
            ),
            ResourceHarvestKind::Standard => prepare_harvest_with_table(
                progress,
                &mut self.actors,
                &mut self.editor,
                &mut resource.ground,
                &mut self.inventory_session,
                &mut resource.ledger,
                intent,
                resource.config.harvest,
                table_slice,
            ),
            ResourceHarvestKind::Instant => {
                let state = self
                    .editor
                    .block(intent.target)
                    .map_err(|_| FractionalError::Boundary)?;
                let profile =
                    resource
                        .config
                        .profile
                        .for_region_target_with_held(&self.editor, state, held);
                let timing = terrain_timing(state, held)?;
                if !timing.is_instant() || profile == resource.config.profile {
                    return Err(FractionalError::Harvest(
                        crate::mining_harvest::HarvestError::Mining(
                            crate::mining_progress::MiningRefusal::Target,
                        ),
                    ));
                }
                prepare_instant_harvest_with_table(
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
                    table_slice,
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
        let policy = if let Some(radius) = self.editor.streaming_radius() {
            let radius = u32::try_from(radius).map_err(|_| FractionalError::Boundary)?;
            policy.with_region_radius(radius)
        } else if self.editor.is_disposable_region() {
            policy.with_region()
        } else {
            policy
        };
        let resource_revision = resource.ledger.revision();
        let table_cells: [Option<Stack>; 9] = resource
            .region_table
            .as_ref()
            .map_or([None; 9], |table| *table.cells.cells());
        let table_slice = if resource.region_table.is_some() {
            &table_cells[..]
        } else {
            &[]
        };
        let pickup = prepare_accounted_pickup_with_table(
            &mut self.actors,
            &mut self.inventory_session,
            &mut resource.ground,
            &self.editor,
            &mut resource.ledger,
            intent,
            policy,
            resource_revision,
            table_slice,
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
        let table_cells: [Option<Stack>; 9] = resource
            .region_table
            .as_ref()
            .map_or([None; 9], |table| *table.cells.cells());
        let table_slice = if resource.region_table.is_some() {
            &table_cells[..]
        } else {
            &[]
        };
        let ledger = resource
            .ledger
            .prepare_transition_with_table(
                resource.ledger.revision(),
                effect,
                ResourceView {
                    editor: &candidate,
                    inventory: debit.preview_inventory(),
                    cursor: self.inventory_session.cursor(),
                    ground: resource.ground.items(),
                },
                table_slice,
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

    pub fn prepare_region_open_table(
        &mut self,
        target: BlockPos,
    ) -> Result<PreparedRegionMenuChange<'_>, FractionalError> {
        if !self.editor.is_disposable_region() || self.controlled.is_some() {
            return Err(FractionalError::Unsupported);
        }
        if self.editor.block(target).ok() != Some(crate::normal_region::CRAFTING_TABLE)
            || !region_table_in_reach(self.position, target)
        {
            return Err(FractionalError::Reach);
        }
        let anchor = self.cell(self.position)?;
        let actor_rev = self.actor().map_err(FractionalError::Actor)?.revision;
        self.revision(actor_rev)?;
        let menu_rev = self.inventory_session.revision();
        let layout = self.inventory_layout;
        let resource = self
            .resources
            .as_ref()
            .ok_or(FractionalError::ResourceModeRequired)?;
        if resource.region_table.is_some() {
            return Err(FractionalError::Unsupported);
        }
        let container_id = resource.next_region_container_id;
        let next_id = if container_id >= 100 {
            1
        } else {
            container_id + 1
        };
        let mut candidate_inv = self
            .actor()
            .map_err(FractionalError::Actor)?
            .inventory
            .clone();
        let (candidate_session, next_ground, dropped) = spill_player_close(
            &mut candidate_inv,
            &self.inventory_session,
            &resource.ground,
            resource.config,
            anchor,
            menu_rev,
            layout,
        )?;
        let next_table = Some(RegionTableState {
            container_id,
            position: target,
            cells: OwnedTableInputs::default(),
        });
        self.stage_region_menu_change(
            actor_rev,
            menu_rev,
            candidate_inv,
            candidate_session,
            next_table,
            next_id,
            Some(next_ground),
            dropped,
            None,
            ResourceEffect::Conserve,
        )
    }

    pub fn prepare_region_close_table(
        &mut self,
    ) -> Result<PreparedRegionMenuChange<'_>, FractionalError> {
        if !self.editor.is_disposable_region() || self.controlled.is_some() {
            return Err(FractionalError::Unsupported);
        }
        let anchor = self.cell(self.position)?;
        let actor_rev = self.actor().map_err(FractionalError::Actor)?.revision;
        self.revision(actor_rev)?;
        let menu_rev = self.inventory_session.revision();
        let resource = self
            .resources
            .as_ref()
            .ok_or(FractionalError::ResourceModeRequired)?;
        let table = resource
            .region_table
            .as_ref()
            .ok_or(FractionalError::Unsupported)?;
        let next_id = resource.next_region_container_id;
        let mut candidate_inv = self
            .actor()
            .map_err(FractionalError::Actor)?
            .inventory
            .clone();
        let mut next_ground = clone_ground(&resource.ground, resource.config)?;
        let mut dropped = Vec::new();
        if let Some(carried) = self.inventory_session.cursor() {
            return_or_spill_stack(
                &mut candidate_inv,
                carried,
                &mut next_ground,
                anchor,
                &mut dropped,
            )?;
        }
        for stack in table.cells.cells().iter().copied().flatten() {
            return_or_spill_stack(
                &mut candidate_inv,
                stack,
                &mut next_ground,
                anchor,
                &mut dropped,
            )?;
        }
        let candidate_session = advance_cleared_session(&self.inventory_session, menu_rev)?;
        self.stage_region_menu_change(
            actor_rev,
            menu_rev,
            candidate_inv,
            candidate_session,
            None,
            next_id,
            Some(next_ground),
            dropped,
            None,
            ResourceEffect::Conserve,
        )
    }

    pub fn prepare_region_player_craft_take(
        &mut self,
        mode: RegionCraftTakeMode,
    ) -> Result<PreparedRegionMenuChange<'_>, FractionalError> {
        if !self.editor.is_disposable_region() || self.controlled.is_some() {
            return Err(FractionalError::Unsupported);
        }
        let actor_rev = self.actor().map_err(FractionalError::Actor)?.revision;
        self.revision(actor_rev)?;
        let menu_rev = self.inventory_session.revision();
        let resource = self
            .resources
            .as_ref()
            .ok_or(FractionalError::ResourceModeRequired)?;
        if resource.region_table.is_some() {
            return Err(FractionalError::Unsupported);
        }
        let next_id = resource.next_region_container_id;
        let mut candidate_inv = self
            .actor()
            .map_err(FractionalError::Actor)?
            .inventory
            .clone();
        let mut cells = [None; 9];
        cells[..4].copy_from_slice(
            candidate_inv
                .slots()
                .get(36..40)
                .ok_or(FractionalError::Unsupported)?,
        );
        let matched = match_region_grid(2, &cells)?;
        let mut candidate_session = self.inventory_session.clone();
        apply_region_craft_take(
            &mut candidate_inv,
            &mut candidate_session,
            menu_rev,
            &[36, 37, 38, 39],
            &matched,
            mode,
        )?;
        let effect = craft_resource_effect(&matched);
        self.stage_region_menu_change(
            actor_rev,
            menu_rev,
            candidate_inv,
            candidate_session,
            None,
            next_id,
            None,
            Vec::new(),
            Some(matched),
            effect,
        )
    }

    pub fn prepare_region_table_click(
        &mut self,
        request: &ironleaf_java::play_inventory_request::InventoryRequest,
    ) -> Result<PreparedRegionMenuChange<'_>, FractionalError> {
        if !self.editor.is_disposable_region() || self.controlled.is_some() {
            return Err(FractionalError::Unsupported);
        }
        let actor_rev = self.actor().map_err(FractionalError::Actor)?.revision;
        self.revision(actor_rev)?;
        let menu_rev = self.inventory_session.revision();
        let anchor = self.cell(self.position)?;
        let resource = self
            .resources
            .as_ref()
            .ok_or(FractionalError::ResourceModeRequired)?;
        let table = resource
            .region_table
            .as_ref()
            .ok_or(FractionalError::Unsupported)?;
        let next_id = resource.next_region_container_id;
        let table_pos = table.position;
        let container_id = table.container_id;
        let mut candidate_inv = self
            .actor()
            .map_err(FractionalError::Actor)?
            .inventory
            .clone();
        if candidate_inv.slots()[36..40].iter().any(Option::is_some) {
            return Err(FractionalError::Unsupported);
        }
        let mut candidate_table = table.cells.clone();
        let mut candidate_session = self.inventory_session.clone();
        let mut next_ground = None;
        let mut dropped = Vec::new();
        let mut crafted = None;
        let mut effect = ResourceEffect::Conserve;

        if request.slot == -999 && matches!(request.mode, 0 | 1) && matches!(request.button, 0 | 1)
        {
            let mut ground = clone_ground(&resource.ground, resource.config)?;
            if let Some(carried) = candidate_session.cursor() {
                let amount = if request.button == 0 {
                    carried.count()
                } else {
                    1
                };
                let mut dummy = Inventory::new(41, 41, candidate_inv.max_count())
                    .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?;
                let extracted = candidate_session
                    .prepare_extraction(
                        &mut dummy,
                        self.inventory_layout,
                        menu_rev,
                        InventoryExtraction {
                            source: InventorySource::Cursor,
                            expected_stack: carried,
                            count: amount,
                        },
                        41,
                    )
                    .map_err(FractionalError::InventoryTransaction)?
                    .commit();
                let change = ground
                    .prepare_spawn(
                        ground.revision(),
                        anchor,
                        extracted.removed,
                        REGION_VOLUNTARY_PICKUP_DELAY,
                    )
                    .map_err(FractionalError::Ground)?
                    .commit();
                if let GroundChange::Spawned(item) = change {
                    dropped.push(item);
                }
            } else {
                candidate_session
                    .advance_revision(menu_rev)
                    .map_err(FractionalError::InventoryTransaction)?;
            }
            next_ground = Some(ground);
        } else if request.slot == 0 {
            if self.editor.block(table_pos).ok() != Some(crate::normal_region::CRAFTING_TABLE)
                || !region_table_in_reach(self.position, table_pos)
            {
                return Err(FractionalError::Reach);
            }
            let mode = match (request.mode, request.button) {
                (0, 0..=1) => RegionCraftTakeMode::SingleToCursor,
                (1, 0..=1) => RegionCraftTakeMode::QuickMoveToInventory,
                (2, hotbar @ 0..=8) => RegionCraftTakeMode::HotbarSwap(hotbar as usize),
                _ => return Err(FractionalError::Unsupported),
            };
            let matched = match_region_grid(3, candidate_table.cells())?;
            let mut logical = build_logical_table_inventory(&candidate_inv, &candidate_table)?;
            apply_region_craft_take(
                &mut logical,
                &mut candidate_session,
                menu_rev,
                &[41, 42, 43, 44, 45, 46, 47, 48, 49],
                &matched,
                mode,
            )?;
            let (player, next_cells) = split_logical_table_inventory(&logical)?;
            candidate_inv = player;
            candidate_table = next_cells;
            crafted = Some(matched);
            effect = craft_resource_effect(&matched);
        } else {
            let logical_slot = region_table_logical_slot(request.slot).ok_or(
                FractionalError::InventoryTransaction(InventoryTransactionError::UnsupportedSlot),
            )?;
            if request.mode == 4 && matches!(request.button, 0 | 1) {
                let mut logical = build_logical_table_inventory(&candidate_inv, &candidate_table)?;
                let layout = region_table_layout()?;
                let mut ground = clone_ground(&resource.ground, resource.config)?;
                if let Some(stack) = logical.slots()[logical_slot] {
                    let count = if request.button == 1 {
                        stack.count()
                    } else {
                        1
                    };
                    let extracted = candidate_session
                        .prepare_extraction(
                            &mut logical,
                            layout,
                            menu_rev,
                            InventoryExtraction {
                                source: InventorySource::Slot(logical_slot),
                                expected_stack: stack,
                                count,
                            },
                            50,
                        )
                        .map_err(FractionalError::InventoryTransaction)?
                        .commit();
                    let change = ground
                        .prepare_spawn(
                            ground.revision(),
                            anchor,
                            extracted.removed,
                            REGION_VOLUNTARY_PICKUP_DELAY,
                        )
                        .map_err(FractionalError::Ground)?
                        .commit();
                    if let GroundChange::Spawned(item) = change {
                        dropped.push(item);
                    }
                    let (player, next_cells) = split_logical_table_inventory(&logical)?;
                    candidate_inv = player;
                    candidate_table = next_cells;
                } else {
                    candidate_session
                        .advance_revision(menu_rev)
                        .map_err(FractionalError::InventoryTransaction)?;
                }
                next_ground = Some(ground);
            } else {
                let action = match (request.mode, request.button) {
                    (0, 0) => InventoryAction::Click {
                        slot: logical_slot,
                        button: ClickButton::Left,
                    },
                    (0, 1) => InventoryAction::Click {
                        slot: logical_slot,
                        button: ClickButton::Right,
                    },
                    (1, 0..=1) => InventoryAction::QuickMove { slot: logical_slot },
                    (2, hotbar @ 0..=8) => InventoryAction::SwapHotbar {
                        slot: logical_slot,
                        hotbar: hotbar as usize,
                    },
                    (2, 40) => InventoryAction::SwapOffhand { slot: logical_slot },
                    (6, button @ 0..=1) => InventoryAction::CollectToCursor {
                        slot: logical_slot,
                        direction: if button == 0 {
                            CollectionDirection::Forward
                        } else {
                            CollectionDirection::Reverse
                        },
                    },
                    _ => return Err(FractionalError::Unsupported),
                };
                let mut logical = build_logical_table_inventory(&candidate_inv, &candidate_table)?;
                let layout = region_table_layout()?;
                candidate_session
                    .prepare(&mut logical, layout, menu_rev, action, 50)
                    .map_err(FractionalError::InventoryTransaction)?
                    .commit();
                let (player, next_cells) = split_logical_table_inventory(&logical)?;
                candidate_inv = player;
                candidate_table = next_cells;
            }
        }
        let next_table = Some(RegionTableState {
            container_id,
            position: table_pos,
            cells: candidate_table,
        });
        self.stage_region_menu_change(
            actor_rev,
            menu_rev,
            candidate_inv,
            candidate_session,
            next_table,
            next_id,
            next_ground,
            dropped,
            crafted,
            effect,
        )
    }

    pub(crate) fn prepare_region_table_distribute(
        &mut self,
        targets: DistributionTargets,
        policy: DistributionPolicy,
    ) -> Result<PreparedRegionMenuChange<'_>, FractionalError> {
        if !self.editor.is_disposable_region() || self.controlled.is_some() {
            return Err(FractionalError::Unsupported);
        }
        let actor_rev = self.actor().map_err(FractionalError::Actor)?.revision;
        self.revision(actor_rev)?;
        let menu_rev = self.inventory_session.revision();
        let resource = self
            .resources
            .as_ref()
            .ok_or(FractionalError::ResourceModeRequired)?;
        let table = resource
            .region_table
            .as_ref()
            .ok_or(FractionalError::Unsupported)?;
        let next_id = resource.next_region_container_id;
        let table_pos = table.position;
        let container_id = table.container_id;
        let candidate_inv = self
            .actor()
            .map_err(FractionalError::Actor)?
            .inventory
            .clone();
        if candidate_inv.slots()[36..40].iter().any(Option::is_some) {
            return Err(FractionalError::Unsupported);
        }
        let mut logical = build_logical_table_inventory(&candidate_inv, &table.cells)?;
        let layout = region_table_layout()?;
        let mut candidate_session = self.inventory_session.clone();
        candidate_session
            .prepare(
                &mut logical,
                layout,
                menu_rev,
                InventoryAction::Distribute { targets, policy },
                50,
            )
            .map_err(FractionalError::InventoryTransaction)?
            .commit();
        let (player, candidate_table) = split_logical_table_inventory(&logical)?;
        let next_table = Some(RegionTableState {
            container_id,
            position: table_pos,
            cells: candidate_table,
        });
        self.stage_region_menu_change(
            actor_rev,
            menu_rev,
            player,
            candidate_session,
            next_table,
            next_id,
            None,
            Vec::new(),
            None,
            ResourceEffect::Conserve,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn stage_region_menu_change(
        &mut self,
        actor_rev: u64,
        menu_rev: u64,
        candidate_inv: Inventory,
        candidate_session: InventorySession,
        next_table: Option<RegionTableState>,
        next_container_id_after: i32,
        next_ground: Option<GroundItems>,
        dropped: Vec<GroundItem>,
        crafted: Option<MatchedFullRecipe>,
        effect: ResourceEffect,
    ) -> Result<PreparedRegionMenuChange<'_>, FractionalError> {
        let next_actions = self
            .actions
            .checked_add(1)
            .ok_or(FractionalError::ActionLimit)?;
        let actor = self
            .actors
            .prepare_replacement(
                self.handle,
                actor_rev,
                &mut self.inventory_session,
                menu_rev,
                candidate_inv,
                candidate_session,
                41,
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
        let table_cells: [Option<Stack>; 9] = next_table
            .as_ref()
            .map_or([None; 9], |table| *table.cells.cells());
        let table_slice = if next_table.is_some() {
            &table_cells[..]
        } else {
            &[]
        };
        let ground_preview = next_ground.as_ref().unwrap_or(&resource.ground);
        let ledger = resource
            .ledger
            .prepare_transition_with_table(
                resource.ledger.revision(),
                effect,
                ResourceView {
                    editor: &self.editor,
                    inventory: actor.inventory(),
                    cursor: actor.cursor(),
                    ground: ground_preview.items(),
                },
                table_slice,
            )
            .map_err(FractionalError::Resource)?;
        Ok(PreparedRegionMenuChange {
            actor,
            region_table: &mut resource.region_table,
            next_table,
            next_region_container_id: &mut resource.next_region_container_id,
            next_container_id_after,
            ground: &mut resource.ground,
            next_ground,
            ledger,
            actions: &mut self.actions,
            next_actions,
            dropped,
            crafted,
        })
    }
}

pub(crate) fn region_table_logical_slot(wire_slot: i16) -> Option<usize> {
    match wire_slot {
        1..=9 => Some(41 + usize::from(wire_slot as u16 - 1)),
        10..=36 => Some(usize::from(wire_slot as u16 - 1)),
        37..=45 => Some(usize::from(wire_slot as u16 - 37)),
        _ => None,
    }
}

fn region_table_in_reach(position: [f64; 3], target: BlockPos) -> bool {
    let delta = [
        f64::from(target.x) + 0.5 - position[0],
        f64::from(target.y) + 0.5 - position[1],
        f64::from(target.z) + 0.5 - position[2],
    ];
    delta.iter().all(|v| v.is_finite()) && delta.iter().map(|v| v * v).sum::<f64>() <= 25.0
}

pub(crate) fn region_player_preview_stack(inventory: &Inventory) -> Option<Stack> {
    let mut cells = [None; 9];
    let slice = inventory.slots().get(36..40)?;
    cells[..4].copy_from_slice(slice);
    match_region_grid(2, &cells)
        .ok()
        .map(|matched| matched.output)
}

pub(crate) fn region_table_preview_stack(cells: &[Option<Stack>; 9]) -> Option<Stack> {
    match_region_grid(3, cells)
        .ok()
        .map(|matched| matched.output)
}

fn match_region_grid(
    width: usize,
    cells: &[Option<Stack>; 9],
) -> Result<MatchedFullRecipe, FractionalError> {
    let grid = ironleaf_sim::crafting::Grid {
        width,
        height: width,
        cells: *cells,
    };
    let rules: RecipeRules = crate::normal_region::region_recipe_rules();
    crate::normal_region::region_full_survival_items()
        .match_grid_with_rules(grid, rules)
        .map_err(FractionalError::Craft)
}

fn craft_resource_effect(matched: &MatchedFullRecipe) -> ResourceEffect {
    let consumed_materials = u64::from(matched.consumed_count);
    let (produced_materials, produced_tool_durability) = match matched.output.wear() {
        Some(wear) => (0, Some(wear.maximum())),
        None => (u64::from(matched.output.count()), None),
    };
    ResourceEffect::RegionCraft {
        consumed_materials,
        produced_materials,
        produced_tool_durability,
    }
}

fn insert_into_storage(inv: &mut Inventory, stack: Stack) -> Result<u32, FractionalError> {
    let mut remaining = stack.count();
    for merge in [true, false] {
        for slot in 0..36 {
            if remaining == 0 {
                break;
            }
            let count = match inv.slots()[slot] {
                Some(before) if merge && before.same_item(stack) => before.count(),
                None if !merge => 0,
                _ => continue,
            };
            let moved = remaining.min(stack.effective_max_count(inv.max_count()) - count);
            if moved > 0 {
                let updated = stack
                    .with_count(count + moved)
                    .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?;
                inv.set_slot(slot, Some(updated))
                    .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?;
                remaining -= moved;
            }
        }
    }
    Ok(stack.count() - remaining)
}

fn apply_region_craft_take(
    inv: &mut Inventory,
    session: &mut InventorySession,
    menu_rev: u64,
    grid_slots: &[usize],
    matched: &MatchedFullRecipe,
    mode: RegionCraftTakeMode,
) -> Result<(), FractionalError> {
    let out = matched.output;
    match mode {
        RegionCraftTakeMode::SingleToCursor => {
            let new_count = match session.cursor() {
                None => out.count(),
                Some(existing) if existing.same_item(out) => existing
                    .count()
                    .checked_add(out.count())
                    .ok_or(FractionalError::InventoryTransaction(
                        InventoryTransactionError::CursorCountCapacity,
                    ))?,
                Some(_) => {
                    return Err(FractionalError::InventoryTransaction(
                        InventoryTransactionError::UnsupportedSlot,
                    ));
                }
            };
            if new_count > out.effective_max_count(inv.max_count()) {
                return Err(FractionalError::InventoryTransaction(
                    InventoryTransactionError::CursorCountCapacity,
                ));
            }
            let mut dummy = Inventory::new(2, 2, inv.max_count())
                .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?;
            let dummy_layout = InventoryLayout::new(2, 0..2, 0..1)
                .map_err(FractionalError::InventoryTransaction)?;
            if session.cursor().is_none() {
                dummy
                    .set_slot(0, Some(out))
                    .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?;
                session
                    .prepare(
                        &mut dummy,
                        dummy_layout,
                        menu_rev,
                        InventoryAction::Click {
                            slot: 0,
                            button: ClickButton::Left,
                        },
                        2,
                    )
                    .map_err(FractionalError::InventoryTransaction)?
                    .commit();
            } else {
                dummy
                    .set_slot(1, Some(out))
                    .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?;
                session
                    .prepare(
                        &mut dummy,
                        dummy_layout,
                        menu_rev,
                        InventoryAction::CollectToCursor {
                            slot: 0,
                            direction: CollectionDirection::Forward,
                        },
                        2,
                    )
                    .map_err(FractionalError::InventoryTransaction)?
                    .commit();
            }
        }
        RegionCraftTakeMode::QuickMoveToInventory => {
            if insert_into_storage(inv, out)? != out.count() {
                return Err(FractionalError::InventoryTransaction(
                    InventoryTransactionError::CraftingReturnCapacity,
                ));
            }
            session
                .advance_revision(menu_rev)
                .map_err(FractionalError::InventoryTransaction)?;
        }
        RegionCraftTakeMode::HotbarSwap(hotbar) => {
            if hotbar >= 9 || inv.slots()[hotbar].is_some() {
                return Err(FractionalError::InventoryTransaction(
                    InventoryTransactionError::UnsupportedSlot,
                ));
            }
            inv.set_slot(hotbar, Some(out))
                .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?;
            session
                .advance_revision(menu_rev)
                .map_err(FractionalError::InventoryTransaction)?;
        }
    }
    for (index, consumed) in matched.consumed.iter().copied().enumerate() {
        if !consumed {
            continue;
        }
        let slot = grid_slots[index];
        let stack = inv.slots()[slot].ok_or(FractionalError::Unsupported)?;
        let after = if stack.count() == 1 {
            None
        } else {
            Some(
                stack
                    .with_count(stack.count() - 1)
                    .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?,
            )
        };
        inv.set_slot(slot, after)
            .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?;
    }
    Ok(())
}

fn clone_ground(
    ground: &GroundItems,
    config: ResourceModeConfig,
) -> Result<GroundItems, FractionalError> {
    let snap = ground.try_snapshot().map_err(FractionalError::Ground)?;
    GroundItems::from_snapshot(
        &snap,
        config.maximum_ground_items,
        config.maximum_ground_units,
    )
    .map_err(FractionalError::Ground)
}

fn return_or_spill_stack(
    inv: &mut Inventory,
    stack: Stack,
    ground: &mut GroundItems,
    anchor: BlockPos,
    dropped: &mut Vec<GroundItem>,
) -> Result<(), FractionalError> {
    let moved = insert_into_storage(inv, stack)?;
    let left = stack.count() - moved;
    if left > 0 {
        let spill = stack
            .with_count(left)
            .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?;
        let change = ground
            .prepare_spawn(
                ground.revision(),
                anchor,
                spill,
                REGION_VOLUNTARY_PICKUP_DELAY,
            )
            .map_err(FractionalError::Ground)?
            .commit();
        if let GroundChange::Spawned(item) = change {
            dropped.push(item);
        }
    }
    Ok(())
}

fn advance_cleared_session(
    session: &InventorySession,
    menu_rev: u64,
) -> Result<InventorySession, FractionalError> {
    let mut candidate = session.clone();
    if let Some(carried) = candidate.cursor() {
        let mut dummy = Inventory::new(41, 41, 64)
            .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?;
        candidate
            .prepare_extraction(
                &mut dummy,
                InventoryLayout::player_custody(),
                menu_rev,
                InventoryExtraction {
                    source: InventorySource::Cursor,
                    expected_stack: carried,
                    count: carried.count(),
                },
                41,
            )
            .map_err(FractionalError::InventoryTransaction)?
            .commit();
    } else {
        candidate
            .advance_revision(menu_rev)
            .map_err(FractionalError::InventoryTransaction)?;
    }
    Ok(candidate)
}

pub(super) fn spill_player_close(
    inv: &mut Inventory,
    session: &InventorySession,
    ground: &GroundItems,
    config: ResourceModeConfig,
    anchor: BlockPos,
    menu_rev: u64,
    layout: InventoryLayout,
) -> Result<(InventorySession, GroundItems, Vec<GroundItem>), FractionalError> {
    let mut next_ground = clone_ground(ground, config)?;
    let mut dropped = Vec::new();
    if let Some(carried) = session.cursor() {
        return_or_spill_stack(inv, carried, &mut next_ground, anchor, &mut dropped)?;
    }
    for slot in layout.crafting_inputs() {
        if let Some(stack) = inv.slots()[slot] {
            return_or_spill_stack(inv, stack, &mut next_ground, anchor, &mut dropped)?;
            inv.set_slot(slot, None)
                .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?;
        }
    }
    let next_session = advance_cleared_session(session, menu_rev)?;
    Ok((next_session, next_ground, dropped))
}

pub(super) fn drain_region_table_for_retirement(
    owner: &mut FractionalSurvival,
) -> Result<(), FractionalRetirementError> {
    if owner.region_table().is_none() {
        return Ok(());
    }
    let anchor = owner.cell(owner.position).map_err(|_| {
        FractionalRetirementError::ResourceSnapshot(ResourceCustodyError::Ledger(
            crate::mining_resources::MiningResourceError::InventoryShape,
        ))
    })?;
    let actor_view = owner.actor().map_err(FractionalRetirementError::Actor)?;
    let actor_rev = actor_view.revision;
    let mut candidate_inv = actor_view.inventory.clone();
    let menu_rev = owner.inventory_session.revision();
    let mut candidate_session = owner.inventory_session.clone();
    let resource = owner
        .resources
        .as_ref()
        .ok_or(FractionalRetirementError::ResourceCustodyRequired)?;
    let table = resource
        .region_table
        .as_ref()
        .ok_or(FractionalRetirementError::ResourceCustodyRequired)?;
    let mut next_ground = GroundItems::from_snapshot(
        &resource.ground.try_snapshot().map_err(|e| {
            FractionalRetirementError::ResourceSnapshot(ResourceCustodyError::Ground(e))
        })?,
        resource.config.maximum_ground_items,
        resource.config.maximum_ground_units,
    )
    .map_err(|e| FractionalRetirementError::ResourceSnapshot(ResourceCustodyError::Ground(e)))?;
    let mut dropped = Vec::new();
    for stack in table.cells.cells().iter().copied().flatten() {
        return_or_spill_stack(
            &mut candidate_inv,
            stack,
            &mut next_ground,
            anchor,
            &mut dropped,
        )
        .map_err(|e| match e {
            FractionalError::Ground(g) => {
                FractionalRetirementError::ResourceSnapshot(ResourceCustodyError::Ground(g))
            }
            FractionalError::Actor(a) => FractionalRetirementError::Actor(a),
            _ => FractionalRetirementError::ResourceSnapshot(ResourceCustodyError::Ledger(
                crate::mining_resources::MiningResourceError::InventoryShape,
            )),
        })?;
    }
    candidate_session.advance_revision(menu_rev).map_err(|_| {
        FractionalRetirementError::Actor(ActorError::Inventory(
            ironleaf_sim::inventory::InventoryError::AllocationCapacity,
        ))
    })?;
    let slot_count = owner.inventory_layout.slot_count();
    let prepared_actor = owner
        .actors
        .prepare_replacement(
            owner.handle,
            actor_rev,
            &mut owner.inventory_session,
            menu_rev,
            candidate_inv,
            candidate_session,
            slot_count,
        )
        .map_err(|e| match e {
            ActorInventoryError::Actor(a) => FractionalRetirementError::Actor(a),
            ActorInventoryError::Transaction(_) => FractionalRetirementError::Actor(
                ActorError::Inventory(ironleaf_sim::inventory::InventoryError::AllocationCapacity),
            ),
        })?;
    let resource = owner
        .resources
        .as_mut()
        .ok_or(FractionalRetirementError::ResourceCustodyRequired)?;
    let prepared_ledger = resource
        .ledger
        .prepare_transition_with_table(
            resource.ledger.revision(),
            ResourceEffect::Conserve,
            ResourceView {
                editor: &owner.editor,
                inventory: prepared_actor.inventory(),
                cursor: prepared_actor.cursor(),
                ground: next_ground.items(),
            },
            &[],
        )
        .map_err(|e| {
            FractionalRetirementError::ResourceSnapshot(ResourceCustodyError::Ledger(e))
        })?;
    prepared_actor.commit();
    prepared_ledger.commit();
    resource.ground = next_ground;
    resource.region_table = None;
    Ok(())
}

fn region_table_layout() -> Result<InventoryLayout, FractionalError> {
    InventoryLayout::new(50, 0..36, 0..9)
        .and_then(|v| v.with_auxiliary_roles(41..50, 40))
        .map_err(FractionalError::InventoryTransaction)
}

fn build_logical_table_inventory(
    player: &Inventory,
    table: &OwnedTableInputs,
) -> Result<Inventory, FractionalError> {
    let mut candidate = Inventory::new(50, 50, player.max_count())
        .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?;
    for (slot, stack) in player
        .slots()
        .iter()
        .copied()
        .chain(table.cells().iter().copied())
        .enumerate()
    {
        candidate
            .set_slot(slot, stack)
            .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?;
    }
    Ok(candidate)
}

fn split_logical_table_inventory(
    candidate: &Inventory,
) -> Result<(Inventory, OwnedTableInputs), FractionalError> {
    let mut player = Inventory::new(41, 41, candidate.max_count())
        .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?;
    for (slot, &stack) in candidate.slots()[..41].iter().enumerate() {
        player
            .set_slot(slot, stack)
            .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?;
    }
    let cells: [Option<Stack>; 9] = candidate.slots()[41..50]
        .try_into()
        .map_err(|_| FractionalError::Actor(ActorError::Inventory(InventoryError::SlotCapacity)))?;
    let table = OwnedTableInputs::from_cells(cells, candidate.max_count())
        .map_err(|e| FractionalError::Actor(ActorError::Inventory(e)))?;
    Ok((player, table))
}
