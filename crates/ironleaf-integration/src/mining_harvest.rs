//! Original integer-anchor harvest composition, not a native/fractional session.
//! The host must bind these owners and explicit synthetic profiles to one session.
use crate::ground_pickup::{
    PickupError, PickupIntent, PickupPolicy, PickupReport, PreparedGroundPickup,
    prepare_ground_pickup,
};
use crate::{
    action_sequence::SequenceError,
    actors::{
        ActorError, ActorHandle, ActorToolWearError, ActorToolWearReport, ActorView, Actors,
        PreparedActorToolWear,
    },
    edit_owner::{ChunkEditor, StagedEditError},
    flat_initialization::FlatContext,
    mining_progress::{
        MiningProgress, MiningProof, MiningRefusal, MiningTiming, PreparedMiningChange,
    },
    mining_resources::{
        MiningResourceError, MiningResourceProfile, MiningResourceSnapshot, MiningResources,
        PreparedResourceTransition, ResourceEffect, ResourceView,
    },
};
use ironleaf_model::BlockPos;
use ironleaf_sim::{
    BlockCommand, BlockEvent,
    ground_items::{GroundChange, GroundItem, GroundItemError, GroundItems, PreparedGroundChange},
    inventory::{
        Inventory, InventorySession, InventoryTransactionError, PreparedInventoryRevision, Stack,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarvestPolicy {
    pub wear_cost: u32,
    pub pickup_delay: u64,
    pub maximum_staged_slots: usize,
    pub maximum_staged_entries: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarvestIntent {
    pub sequence: i32,
    pub target: BlockPos,
    pub menu_revision: u64,
    pub ground_revision: u64,
    pub resource_revision: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarvestError {
    Policy,
    Profile,
    Invariant,
    Sequence(SequenceError),
    Mining(MiningRefusal),
    Actor(ActorError),
    Tool(ActorToolWearError),
    World(StagedEditError),
    Ground(GroundItemError),
    Menu(InventoryTransactionError),
    Resource(MiningResourceError),
    StaleGround,
    Pickup(PickupError),
}

/// The same ledger is retained across collection; no block-derived unit is
/// created, lost or credited separately from its actual ground/storage guards.
#[must_use = "admit all pickup output before commit, or discard unchanged"]
pub struct PreparedAccountedPickup<'a> {
    pickup: PreparedGroundPickup<'a>,
    resources: PreparedResourceTransition<'a>,
    _editor: &'a ChunkEditor,
}
impl PreparedAccountedPickup<'_> {
    pub fn report(&self) -> PickupReport {
        self.pickup.report()
    }
    pub fn preview_inventory(&self) -> &Inventory {
        self.pickup.preview_inventory()
    }
    pub fn preview_ground(&self) -> &[GroundItem] {
        self.pickup.preview_ground()
    }
    pub fn commit(self) -> PickupReport {
        self.resources.commit();
        self.pickup.commit()
    }
}
#[allow(clippy::too_many_arguments)]
pub fn prepare_accounted_pickup<'a>(
    actors: &'a mut Actors,
    menu: &'a mut InventorySession,
    ground: &'a mut GroundItems,
    editor: &'a ChunkEditor,
    resources: &'a mut MiningResources,
    intent: PickupIntent,
    policy: PickupPolicy,
    expected_resource_revision: u64,
) -> Result<PreparedAccountedPickup<'a>, HarvestError> {
    prepare_accounted_pickup_with_table(
        actors,
        menu,
        ground,
        editor,
        resources,
        intent,
        policy,
        expected_resource_revision,
        &[],
    )
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_accounted_pickup_with_table<'a>(
    actors: &'a mut Actors,
    menu: &'a mut InventorySession,
    ground: &'a mut GroundItems,
    editor: &'a ChunkEditor,
    resources: &'a mut MiningResources,
    intent: PickupIntent,
    policy: PickupPolicy,
    expected_resource_revision: u64,
    table: &[Option<Stack>],
) -> Result<PreparedAccountedPickup<'a>, HarvestError> {
    let actor = actors.view(intent.actor).map_err(HarvestError::Actor)?;
    resources
        .validate_with_table(
            ResourceView {
                editor,
                inventory: actor.inventory,
                cursor: menu.cursor(),
                ground: ground.items(),
            },
            table,
        )
        .map_err(HarvestError::Resource)?;
    let pickup = prepare_ground_pickup(actors, menu, ground, intent, policy)
        .map_err(HarvestError::Pickup)?;
    let resources = resources
        .prepare_transition_with_table(
            expected_resource_revision,
            ResourceEffect::Conserve,
            ResourceView {
                editor,
                inventory: pickup.preview_inventory(),
                cursor: pickup.report().inventory.cursor,
                ground: pickup.preview_ground(),
            },
            table,
        )
        .map_err(HarvestError::Resource)?;
    Ok(PreparedAccountedPickup {
        pickup,
        resources,
        _editor: editor,
    })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarvestReport {
    pub proof: MiningProof,
    pub block: BlockEvent,
    pub tool: Option<ActorToolWearReport>,
    pub drop: Option<GroundItem>,
    pub menu_revision: u64,
    pub resources: MiningResourceSnapshot,
}
enum ActorStage<'a> {
    Hand(ActorView<'a>),
    Tool(PreparedActorToolWear<'a>),
}
impl ActorStage<'_> {
    fn inventory(&self) -> &Inventory {
        match self {
            Self::Hand(actor) => actor.inventory,
            Self::Tool(tool) => tool.preview_inventory(),
        }
    }
    fn tool(&self) -> Option<ActorToolWearReport> {
        match self {
            Self::Hand(_) => None,
            Self::Tool(tool) => Some(tool.report()),
        }
    }
    fn commit(self) {
        if let Self::Tool(tool) = self {
            tool.commit();
        }
    }
}
enum GroundStage<'a> {
    Hand(&'a GroundItems),
    Drop(PreparedGroundChange<'a>),
}
impl GroundStage<'_> {
    fn preview(&self) -> &[GroundItem] {
        match self {
            Self::Hand(ground) => ground.items(),
            Self::Drop(ground) => ground.preview(),
        }
    }
    fn commit(self) {
        if let Self::Drop(ground) = self {
            ground.commit();
        }
    }
}
enum MenuStage<'a> {
    Hand(&'a InventorySession),
    Tool(PreparedInventoryRevision<'a>),
}
impl MenuStage<'_> {
    fn revision(&self) -> u64 {
        match self {
            Self::Hand(menu) => menu.revision(),
            Self::Tool(menu) => menu.revision(),
        }
    }
    fn commit(self) {
        if let Self::Tool(menu) = self {
            menu.commit();
        }
    }
}
/// All owner guards remain borrowed until complete preview output is admitted.
/// No fallible operation, allocation or callback occurs during publication.
#[must_use = "reserve the complete harvest output before commit, or discard unchanged"]
pub struct PreparedHarvest<'a> {
    progress: PreparedMiningChange<'a>,
    actor: ActorStage<'a>,
    ground: GroundStage<'a>,
    menu: MenuStage<'a>,
    resources: PreparedResourceTransition<'a>,
    editor: &'a mut ChunkEditor,
    candidate: ChunkEditor,
    report: HarvestReport,
}
impl PreparedHarvest<'_> {
    pub fn report(&self) -> HarvestReport {
        self.report
    }
    pub fn preview_inventory(&self) -> &Inventory {
        self.actor.inventory()
    }
    pub fn preview_editor(&self) -> &ChunkEditor {
        &self.candidate
    }
    pub fn preview_ground(&self) -> &[GroundItem] {
        self.ground.preview()
    }
    pub fn commit(self) -> HarvestReport {
        *self.editor = self.candidate;
        self.actor.commit();
        self.ground.commit();
        self.menu.commit();
        self.resources.commit();
        // Successful preparation fixed the result; this cannot now refuse.
        let _ = self.progress.commit();
        self.report
    }
}
const _: () = assert!(core::mem::size_of::<PreparedHarvest<'static>>() <= 4096);

pub(crate) struct InstantHarvestTarget {
    pub(crate) actor: ActorHandle,
    pub(crate) context: FlatContext,
    pub(crate) profile: MiningResourceProfile,
    pub(crate) timing: MiningTiming,
    pub(crate) other_held_materials: bool,
    pub(crate) grounded: bool,
}
enum HarvestStart {
    Standard,
    Delayed,
    Instant(InstantHarvestTarget),
}

/// One material block is replaced by the editor's explicit default. The matching
/// tool spends its configured cost and creates exactly one resource; hand mining
/// destroys exactly one material unit and creates none. This is an original
/// finite policy, not qualified Minecraft hardness/loot/reach behavior.
#[allow(clippy::too_many_arguments)]
pub fn prepare_harvest<'a>(
    progress: &'a mut MiningProgress,
    actors: &'a mut Actors,
    editor: &'a mut ChunkEditor,
    ground: &'a mut GroundItems,
    menu: &'a mut InventorySession,
    resources: &'a mut MiningResources,
    intent: HarvestIntent,
    policy: HarvestPolicy,
) -> Result<PreparedHarvest<'a>, HarvestError> {
    prepare_harvest_with_table(
        progress,
        actors,
        editor,
        ground,
        menu,
        resources,
        intent,
        policy,
        &[],
    )
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_harvest_with_table<'a>(
    progress: &'a mut MiningProgress,
    actors: &'a mut Actors,
    editor: &'a mut ChunkEditor,
    ground: &'a mut GroundItems,
    menu: &'a mut InventorySession,
    resources: &'a mut MiningResources,
    intent: HarvestIntent,
    policy: HarvestPolicy,
    table: &[Option<Stack>],
) -> Result<PreparedHarvest<'a>, HarvestError> {
    prepare_harvest_inner(
        progress,
        actors,
        editor,
        ground,
        menu,
        resources,
        intent,
        policy,
        HarvestStart::Standard,
        table,
    )
}
/// The same harvest guards, using only an already-received pending finish.
#[allow(clippy::too_many_arguments)]
pub fn prepare_delayed_harvest<'a>(
    progress: &'a mut MiningProgress,
    actors: &'a mut Actors,
    editor: &'a mut ChunkEditor,
    ground: &'a mut GroundItems,
    menu: &'a mut InventorySession,
    resources: &'a mut MiningResources,
    intent: HarvestIntent,
    policy: HarvestPolicy,
) -> Result<PreparedHarvest<'a>, HarvestError> {
    prepare_delayed_harvest_with_table(
        progress,
        actors,
        editor,
        ground,
        menu,
        resources,
        intent,
        policy,
        &[],
    )
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_delayed_harvest_with_table<'a>(
    progress: &'a mut MiningProgress,
    actors: &'a mut Actors,
    editor: &'a mut ChunkEditor,
    ground: &'a mut GroundItems,
    menu: &'a mut InventorySession,
    resources: &'a mut MiningResources,
    intent: HarvestIntent,
    policy: HarvestPolicy,
    table: &[Option<Stack>],
) -> Result<PreparedHarvest<'a>, HarvestError> {
    prepare_harvest_inner(
        progress,
        actors,
        editor,
        ground,
        menu,
        resources,
        intent,
        policy,
        HarvestStart::Delayed,
        table,
    )
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_instant_harvest_with_table<'a>(
    progress: &'a mut MiningProgress,
    actors: &'a mut Actors,
    editor: &'a mut ChunkEditor,
    ground: &'a mut GroundItems,
    menu: &'a mut InventorySession,
    resources: &'a mut MiningResources,
    intent: HarvestIntent,
    policy: HarvestPolicy,
    target: InstantHarvestTarget,
    table: &[Option<Stack>],
) -> Result<PreparedHarvest<'a>, HarvestError> {
    prepare_harvest_inner(
        progress,
        actors,
        editor,
        ground,
        menu,
        resources,
        intent,
        policy,
        HarvestStart::Instant(target),
        table,
    )
}
#[allow(clippy::too_many_arguments)]
fn prepare_harvest_inner<'a>(
    progress: &'a mut MiningProgress,
    actors: &'a mut Actors,
    editor: &'a mut ChunkEditor,
    ground: &'a mut GroundItems,
    menu: &'a mut InventorySession,
    resources: &'a mut MiningResources,
    intent: HarvestIntent,
    policy: HarvestPolicy,
    start: HarvestStart,
    table: &[Option<Stack>],
) -> Result<PreparedHarvest<'a>, HarvestError> {
    if policy.wear_cost == 0
        || policy.maximum_staged_slots > ironleaf_sim::inventory::MAXIMUM_TRANSACTION_SLOTS
        || policy.maximum_staged_entries > editor.entry_ceiling()
    {
        return Err(HarvestError::Policy);
    }
    if intent.ground_revision != ground.revision() {
        return Err(HarvestError::StaleGround);
    }
    if intent.menu_revision != menu.revision() {
        return Err(HarvestError::Menu(
            InventoryTransactionError::StaleRevision {
                expected: intent.menu_revision,
                actual: menu.revision(),
            },
        ));
    }
    let cursor = menu.cursor();
    let prepared_progress = match start {
        HarvestStart::Delayed => {
            if progress
                .pending_finish()
                .map(|(sequence, attempt)| (sequence, attempt.custody().target))
                != Some((intent.sequence, intent.target))
            {
                return Err(HarvestError::Mining(MiningRefusal::MissingAttempt));
            }
            progress
                .prepare_delayed_completion(actors, editor, ground)
                .map_err(HarvestError::Mining)?
        }
        HarvestStart::Standard => progress
            .prepare_finish(intent.sequence, intent.target, actors, editor, ground)
            .map_err(HarvestError::Sequence)?,
        HarvestStart::Instant(target) => progress
            .prepare_bound_instant_finish(
                intent.sequence,
                intent.target,
                actors,
                target.actor,
                editor,
                ground,
                target.context,
                target.profile,
                target.timing,
                target.other_held_materials,
                target.grounded,
            )
            .map_err(HarvestError::Sequence)?,
    };
    let proof = prepared_progress
        .outcome()
        .map_err(HarvestError::Mining)?
        .ok_or(HarvestError::Invariant)?;
    let attempt = proof.attempt();
    if proof.profile()
        != resources.snapshot().profile.for_region_target_with_held(
            editor,
            proof.profile().material(),
            attempt.held(),
        )
    {
        return Err(HarvestError::Profile);
    }
    let actor = actors.view(attempt.actor()).map_err(HarvestError::Actor)?;
    resources
        .validate_with_table(
            ResourceView {
                editor,
                inventory: actor.inventory,
                cursor,
                ground: ground.items(),
            },
            table,
        )
        .map_err(HarvestError::Resource)?;
    let (candidate, event, _, _) = editor
        .stage_changed(
            BlockCommand {
                position: intent.target,
                expected: proof.profile().material(),
                replacement: editor.default_state(),
            },
            policy.maximum_staged_entries,
        )
        .map_err(HarvestError::World)?
        .into_parts();
    let actor = if attempt.suitable_tool() {
        ActorStage::Tool(
            actors
                .prepare_tool_wear(
                    attempt.actor(),
                    attempt.custody().actor_revision,
                    attempt.selected_slot(),
                    attempt.held().ok_or(HarvestError::Invariant)?,
                    policy.wear_cost,
                    policy.maximum_staged_slots,
                )
                .map_err(HarvestError::Tool)?,
        )
    } else {
        ActorStage::Hand(actors.view(attempt.actor()).map_err(HarvestError::Actor)?)
    };
    let tool = actor.tool();
    let (drop_item, effect) = if editor.is_disposable_region() {
        let drop_item = crate::normal_region::region_harvest_drop(
            proof.profile().material(),
            attempt.held().map(Stack::item),
            intent.target,
            intent.resource_revision,
        );
        let effect = match tool {
            Some(tool) => ResourceEffect::RegionToolBreak {
                spent: tool.spent,
                max_durability: proof.profile().tool_durability(),
                broke: tool.after.is_none(),
                destroyed_material: drop_item.is_none(),
            },
            None if drop_item.is_some() => ResourceEffect::Conserve,
            None => ResourceEffect::HandBreak,
        };
        (drop_item, effect)
    } else {
        let drop_item = tool.map(|_| proof.profile().resource());
        let effect = match tool {
            Some(tool) => ResourceEffect::ToolBreak {
                spent: tool.spent,
                broke: tool.after.is_none(),
            },
            None => ResourceEffect::HandBreak,
        };
        (drop_item, effect)
    };
    let ground = if let Some(item) = drop_item {
        GroundStage::Drop(
            ground
                .prepare_spawn(
                    intent.ground_revision,
                    intent.target,
                    Stack::new(item, 1).map_err(|_| HarvestError::Invariant)?,
                    policy.pickup_delay,
                )
                .map_err(HarvestError::Ground)?,
        )
    } else {
        GroundStage::Hand(ground)
    };
    let dropped = match &ground {
        GroundStage::Drop(guard) => match guard.change() {
            GroundChange::Spawned(item) => Some(item),
            _ => return Err(HarvestError::Invariant),
        },
        GroundStage::Hand(_) => None,
    };
    let resources = resources
        .prepare_transition_with_table(
            intent.resource_revision,
            effect,
            ResourceView {
                editor: &candidate,
                inventory: actor.inventory(),
                cursor,
                ground: ground.preview(),
            },
            table,
        )
        .map_err(HarvestError::Resource)?;
    let menu = if tool.is_some() {
        MenuStage::Tool(
            menu.prepare_external_revision(intent.menu_revision)
                .map_err(HarvestError::Menu)?,
        )
    } else {
        MenuStage::Hand(menu)
    };
    let report = HarvestReport {
        proof,
        block: event,
        tool,
        drop: dropped,
        menu_revision: menu.revision(),
        resources: resources.preview(),
    };
    Ok(PreparedHarvest {
        progress: prepared_progress,
        actor,
        ground,
        menu,
        resources,
        editor,
        candidate,
        report,
    })
}
