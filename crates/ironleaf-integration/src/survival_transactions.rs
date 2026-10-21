//! Explicit original survival custody in the existing fractional owner.
//! This semantic layer does not activate native packets, profiles or save codecs.
use super::*;
use crate::survival_resources::{
    MaterialUnits, SurvivalResourceEffect, SurvivalResourceError, SurvivalResourceProfile,
    SurvivalResourceSnapshot, SurvivalResourceView, SurvivalResources,
};
use crate::{
    action_sequence::{PreparedAction, SequenceError},
    mining_progress::{MiningProgress, MiningRefusal, MiningTiming, PreparedMiningChange},
    mining_resources::MiningResourceProfile,
};
use ironleaf_sim::{
    crafting::{GridSlots, MatchedRecipe, RecipeTakeSpec},
    crafting_grid::OwnedTableInputs,
    ground_items::{GroundItem, GroundItems, GroundItemsSnapshot},
    inventory::{InventoryError, RecipeTakeError},
};
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT_MENU: AtomicU64 = AtomicU64::new(1);

/// Minted only after the actual controlled owner stages its movement and clock.
/// Neither a caller revision nor a detached snapshot can construct this proof.
pub(crate) struct ControlledMotionCapability<'view, 'motion> {
    movement: &'view PreparedSurvivalMotion<'motion>,
}
impl<'motion> ControlledMotionCapability<'_, 'motion> {
    pub(crate) fn movement(&self) -> &PreparedSurvivalMotion<'motion> {
        self.movement
    }
}

#[path = "controlled_mining_policy.rs"]
mod mining_policy;
pub use mining_policy::{
    ControlledBreakability, ControlledHeldClass, ControlledMiningCell, ControlledMiningPolicy,
    ControlledMiningPolicyError, ControlledMiningState,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlledSurvivalConfig {
    profile: SurvivalResourceProfile,
    mining: Option<ControlledMiningRules>,
    policy: Option<ControlledMiningPolicy>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlledMiningRules {
    pub log: MiningTiming,
    pub wooden_stone: MiningTiming,
    pub stone_stone: MiningTiming,
    pub pickup_delay: u64,
}
impl ControlledSurvivalConfig {
    pub fn new(profile: SurvivalResourceProfile) -> Self {
        Self {
            profile,
            mining: None,
            policy: None,
        }
    }
    pub fn with_mining(mut self, rules: ControlledMiningRules) -> Self {
        self.mining = Some(rules);
        self.policy = None;
        self
    }
    /// Explicit immutable selection only; no native/default policy is inferred.
    pub fn with_mining_policy(
        mut self,
        policy: ControlledMiningPolicy,
    ) -> Result<Self, ControlledError> {
        if policy.profile() != self.profile {
            return Err(ControlledError::MiningPolicy(
                ControlledMiningPolicyError::Profile,
            ));
        }
        self.policy = Some(policy);
        self.mining = None;
        Ok(self)
    }
    pub fn profile(self) -> SurvivalResourceProfile {
        self.profile
    }
}
struct ControlledMiningBinding {
    profile: MiningResourceProfile,
    timing: MiningTiming,
    collectible: Option<bool>,
    wear_cost: u32,
    deadlines: Option<(u32, u32)>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlledMenuContext {
    Player,
    Table(BlockPos),
    RetainedTable,
}
/// Connection-local semantic token. No native menu number can construct it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlledRequest {
    connection: u64,
    context: u64,
    pub actor_revision: u64,
    pub menu_revision: u64,
    pub resource_revision: u64,
}
#[derive(Debug)]
pub enum ControlledError {
    Mode,
    Shape,
    FreshItems,
    Context,
    Table,
    Reach,
    Stale,
    Overflow,
    Actor(ActorInventoryError),
    ActorOwner(ActorError),
    Fractional(FractionalError),
    Inventory(InventoryError),
    Transaction(InventoryTransactionError),
    Recipe(RecipeTakeError),
    Resource(SurvivalResourceError),
    Ground(ironleaf_sim::ground_items::GroundItemError),
    Sequence(SequenceError),
    Mining(MiningRefusal),
    MiningPolicy(ControlledMiningPolicyError),
    Target,
    Tool,
    Edit(StagedEditError),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlledAction {
    Inventory(InventoryAction),
    TakeRecipe,
    QuickTakeRecipe,
    OpenTable(BlockPos),
    Close,
}

#[derive(Debug)]
pub(super) struct ControlledState {
    config: ControlledSurvivalConfig,
    table: OwnedTableInputs,
    context: ControlledMenuContext,
    context_revision: u64,
    ground: GroundItems,
    resources: SurvivalResources,
}
#[derive(Debug)]
pub(super) struct OwnedSurvival {
    connection: u64,
    state: ControlledState,
}
impl OwnedSurvival {
    pub(super) fn profile(&self) -> SurvivalResourceProfile {
        self.state.config.profile
    }
    pub(super) fn tick(&self) -> u64 {
        self.state.ground.tick()
    }
    pub(super) fn prepare_tick(
        &mut self,
        tick: u64,
    ) -> Result<
        ironleaf_sim::ground_items::PreparedGroundTick<'_>,
        ironleaf_sim::ground_items::GroundItemError,
    > {
        self.state.ground.prepare_tick(tick)
    }
}

/// Complete typed handback. No codec/schema selection or disk receipt follows.
/// Active menu permission never survives terminal handback/restoration.
#[must_use = "retain all actor, table, cursor, world and resource custody together"]
pub struct ControlledSessionParts {
    pub editor: ChunkEditor,
    pub actor: ActorState,
    pub cursor: InventorySession,
    pub table: OwnedTableInputs,
    pub ground: GroundItemsSnapshot,
    pub resources: SurvivalResourceSnapshot,
    pub motion: Option<MotionSnapshot>,
}

/// O(1) shared view of the actual live controlled owner. Construction neither
/// captures/clones data nor retires an actor. The source stays immutably borrowed
/// while consumers perform their own bounded private conversion or encoding.
/// This observes current custody, not identity, protected-world history or a
/// store generation receipt. It grants no mutation, save or send permission.
#[must_use = "retain the shared source through conversion; dropping the view changes nothing"]
pub struct ControlledSnapshot<'a> {
    source: &'a FractionalSurvival,
    state: &'a ControlledState,
    actor: ActorView<'a>,
}
impl<'a> ControlledSnapshot<'a> {
    /// Complete immutable live configuration, including optional mining rules.
    /// A resource-profile match alone does not establish this policy's identity.
    pub fn config(&self) -> ControlledSurvivalConfig {
        self.state.config
    }
    /// Observed semantic context only; it grants no native or result authority.
    pub fn context(&self) -> ControlledMenuContext {
        self.state.context
    }
    /// Derived from this live owner's actual grid and table permission.
    pub fn recipe_preview(&self) -> Result<Option<MatchedRecipe>, ControlledError> {
        preview_recipe(
            self.state,
            self.actor.inventory,
            matches!(
                self.state.context,
                ControlledMenuContext::Table(position)
                    if table_reachable(self.source, position, self.state.config.profile)
            ),
        )
    }
    pub fn world(&self) -> &'a ChunkEditor {
        &self.source.editor
    }
    pub fn actor(&self) -> ActorView<'a> {
        ActorView {
            position: self.actor.position,
            revision: self.actor.revision,
            inventory: self.actor.inventory,
        }
    }
    pub fn menu(&self) -> &'a InventorySession {
        &self.source.inventory_session
    }
    pub fn table(&self) -> &'a OwnedTableInputs {
        &self.state.table
    }
    pub fn ground(&self) -> &'a GroundItems {
        &self.state.ground
    }
    pub fn resources(&self) -> SurvivalResourceSnapshot {
        self.state.resources.snapshot()
    }
    pub fn motion(&self) -> Option<MotionSnapshot> {
        self.source.motion_snapshot()
    }
}
const _: () = assert!(core::mem::size_of::<ControlledSnapshot<'static>>() <= 128);

#[must_use = "admit all player/table/cursor/result output before committing, or discard unchanged"]
pub struct PreparedControlledInventory<'a> {
    actor: crate::actors::PreparedActorReplacement<'a>,
    state: &'a mut ControlledState,
    candidate: ControlledState,
    actions: &'a mut u16,
    next_actions: u16,
    matched: Option<MatchedRecipe>,
    // Captured from the candidate world and reconciled position under the
    // original owner borrow; no caller can supply table-result permission.
    table_preview_allowed: bool,
    world: &'a mut ChunkEditor,
    candidate_world: Option<ChunkEditor>,
    event: Option<BlockEvent>,
    motion: Option<PreparedMotionChange<'a>>,
    control: Option<ControlledGuard<'a>>,
    pickup_mining: Option<crate::mining_progress::PreparedMiningPickup<'a>>,
}
// Finite borrowed guards deliberately stay inline: preparing an admitted action
// must not add an infallible heap-allocation assumption for its proof token.
#[allow(
    clippy::large_enum_variant,
    reason = "bounded inline prepared proof, no heap allocation"
)]
enum ControlledGuard<'a> {
    Mining(PreparedMiningChange<'a>),
    Action(PreparedAction<'a>),
}
const _: () = assert!(core::mem::size_of::<ControlledGuard<'static>>() <= 1024);
impl ControlledGuard<'_> {
    fn commit(self) {
        match self {
            Self::Mining(guard) => {
                let _ = guard.commit();
            }
            Self::Action(guard) => guard.commit(),
        }
    }
}
impl PreparedControlledInventory<'_> {
    pub fn inventory(&self) -> &Inventory {
        self.actor.inventory()
    }
    pub fn cursor(&self) -> Option<Stack> {
        self.actor.cursor()
    }
    pub fn table(&self) -> &OwnedTableInputs {
        &self.candidate.table
    }
    pub fn context(&self) -> ControlledMenuContext {
        self.candidate.context
    }
    /// Recipe consumed by this action, not the next candidate result display.
    pub fn matched(&self) -> Option<MatchedRecipe> {
        self.matched
    }
    /// Post-action derived display only. No output stack is newly owned;
    /// discarding the guard publishes neither this preview nor its inputs.
    pub fn recipe_preview(&self) -> Result<Option<MatchedRecipe>, ControlledError> {
        preview_recipe(
            &self.candidate,
            self.actor.inventory(),
            self.table_preview_allowed,
        )
    }
    pub fn actor_report(&self) -> ActorInventoryReport {
        self.actor.report()
    }
    pub fn resource_snapshot(&self) -> SurvivalResourceSnapshot {
        self.candidate.resources.snapshot()
    }
    pub fn block_event(&self) -> Option<BlockEvent> {
        self.event
    }
    /// The host must encode any reconciled motion together with the block,
    /// inventory and entity output before admitting the same prepared action.
    pub fn motion(&self) -> Option<MotionSnapshot> {
        self.motion.as_ref().map(|value| value.preview().snapshot)
    }
    pub fn ground(&self) -> &[GroundItem] {
        self.candidate.ground.items()
    }
    pub fn commit(self) -> ActorInventoryReport {
        let report = self.actor.commit();
        if let Some(world) = self.candidate_world {
            *self.world = world;
        }
        if let Some(motion) = self.motion {
            motion.commit();
        }
        *self.state = self.candidate;
        if let Some(mining) = self.pickup_mining {
            mining.commit();
        }
        if let Some(control) = self.control {
            control.commit();
        }
        *self.actions = self.next_actions;
        report
    }
}

/// Borrowed only from the actual complete staged pickup. Private construction
/// prevents recipes, replacements, restoration or menu moves minting a rebase.
pub(crate) struct ControlledPickupCapability<'view, 'owner> {
    staged: &'view PreparedControlledInventory<'owner>,
    removed: Stack,
    previous_ground: u64,
}
impl ControlledPickupCapability<'_, '_> {
    pub(crate) fn report(&self) -> ActorInventoryReport {
        self.staged.actor.report()
    }
    pub(crate) fn removed(&self) -> Stack {
        self.removed
    }
    pub(crate) fn held(&self, slot: usize) -> Option<Option<Stack>> {
        self.staged.actor.inventory().slots().get(slot).copied()
    }
    pub(crate) fn world_revision(&self) -> u64 {
        self.staged.world.revision()
    }
    pub(crate) fn valid_decrement(&self) -> bool {
        self.removed.count() > 0
            && self.previous_ground.checked_add(1) == Some(self.staged.candidate.ground.revision())
    }
}

fn connection() -> Result<u64, ControlledError> {
    #[allow(deprecated, reason = "try_update requires Rust 1.95; retain MSRV 1.85")]
    NEXT_MENU
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
            value.checked_add(1)
        })
        .map_err(|_| ControlledError::Overflow)
}
fn ground_copy(ground: &GroundItems) -> Result<GroundItems, ControlledError> {
    GroundItems::from_snapshot(
        &ground.try_snapshot().map_err(ControlledError::Ground)?,
        256,
        16384,
    )
    .map_err(ControlledError::Ground)
}
impl ControlledState {
    fn staged(&self) -> Result<Self, ControlledError> {
        Ok(Self {
            config: self.config,
            table: self.table.clone(),
            context: self.context,
            context_revision: self.context_revision,
            ground: ground_copy(&self.ground)?,
            resources: self.resources,
        })
    }
}
fn view<'a>(
    editor: &'a ChunkEditor,
    inventory: &'a Inventory,
    menu: &InventorySession,
    state: &'a ControlledState,
) -> SurvivalResourceView<'a> {
    SurvivalResourceView {
        editor,
        inventory,
        cursor: menu.cursor(),
        table: &state.table,
        ground: state.ground.items(),
    }
}
fn table_reachable(
    owner: &FractionalSurvival,
    position: BlockPos,
    profile: SurvivalResourceProfile,
) -> bool {
    table_reachable_in(
        &owner.editor,
        owner.context,
        owner.position,
        position,
        profile,
    )
}
fn table_reachable_in(
    editor: &ChunkEditor,
    context: FlatContext,
    actor_position: [f64; 3],
    position: BlockPos,
    profile: SurvivalResourceProfile,
) -> bool {
    check_survival_boundary(editor.position(), context, position).is_ok()
        && editor.block(position).ok() == Some(profile.states()[5])
        && [
            f64::from(position.x) + 0.5 - actor_position[0],
            f64::from(position.y) + 0.5 - actor_position[1],
            f64::from(position.z) + 0.5 - actor_position[2],
        ]
        .iter()
        .all(|v| v.abs() <= 3.0)
}
fn preview_recipe(
    state: &ControlledState,
    inventory: &Inventory,
    table_allowed: bool,
) -> Result<Option<MatchedRecipe>, ControlledError> {
    let profile = state.config.profile;
    let input = match state.context {
        ControlledMenuContext::Player => grid(false, profile)
            .grid
            .read(inventory)
            .map_err(|_| ControlledError::Shape)?,
        ControlledMenuContext::Table(_) if table_allowed => ironleaf_sim::crafting::Grid {
            width: 3,
            height: 3,
            cells: *state.table.cells(),
        },
        _ => return Ok(None),
    };
    match profile
        .items()
        .match_grid_with_rules(input, profile.rules())
    {
        Ok(matched) => Ok(Some(matched)),
        Err(ironleaf_sim::crafting::CraftError::NoRecipe) => Ok(None),
        Err(_) => Err(ControlledError::Shape),
    }
}
fn grid(table: bool, profile: SurvivalResourceProfile) -> RecipeTakeSpec {
    let mut slots = [None; 9];
    for (i, slot) in slots.iter_mut().enumerate().take(if table { 9 } else { 4 }) {
        *slot = Some(if table { 41 } else { 36 } + i);
    }
    RecipeTakeSpec {
        grid: GridSlots {
            width: if table { 3 } else { 2 },
            height: if table { 3 } else { 2 },
            slots,
        },
        items: profile.items(),
        rules: profile.rules(),
    }
}
fn logical_inventory(
    inventory: &Inventory,
    table: &OwnedTableInputs,
) -> Result<Inventory, ControlledError> {
    // Transient staging geometry only. The authoritative player stays 41 slots.
    let mut candidate =
        Inventory::new(50, 50, inventory.max_count()).map_err(ControlledError::Inventory)?;
    for (slot, stack) in inventory
        .slots()
        .iter()
        .copied()
        .chain(table.cells().iter().copied())
        .enumerate()
    {
        candidate
            .set_slot(slot, stack)
            .map_err(ControlledError::Inventory)?;
    }
    Ok(candidate)
}
fn table_layout() -> Result<InventoryLayout, ControlledError> {
    InventoryLayout::new(50, 0..36, 0..9)
        .and_then(|v| v.with_auxiliary_roles(41..50, 40))
        .map_err(ControlledError::Transaction)
}
fn split_logical(candidate: &Inventory) -> Result<(Inventory, OwnedTableInputs), ControlledError> {
    let mut player =
        Inventory::new(41, 41, candidate.max_count()).map_err(ControlledError::Inventory)?;
    for (slot, &stack) in candidate.slots()[..41].iter().enumerate() {
        player
            .set_slot(slot, stack)
            .map_err(ControlledError::Inventory)?;
    }
    let cells = candidate.slots()[41..50]
        .try_into()
        .map_err(|_| ControlledError::Shape)?;
    Ok((
        player,
        OwnedTableInputs::from_cells(cells, candidate.max_count())
            .map_err(ControlledError::Inventory)?,
    ))
}
fn withdrawal_only(before: &OwnedTableInputs, after: &OwnedTableInputs) -> bool {
    before
        .cells()
        .iter()
        .zip(after.cells())
        .all(|(before, after)| match (before, after) {
            (_, None) => true,
            (Some(before), Some(after)) => {
                before.same_item(*after) && after.count() <= before.count()
            }
            _ => false,
        })
}
impl FractionalSurvival {
    /// Revoke a closed connection's menu permission without moving custody.
    /// Every fallible check precedes the private nonce allocation; the suffix
    /// cannot fail and changes neither materials, actor nor scheduler state.
    pub fn end_controlled_connection(&mut self) -> Result<(), ControlledError> {
        let owned = self.controlled.as_mut().ok_or(ControlledError::Mode)?;
        let revision = owned
            .state
            .context_revision
            .checked_add(1)
            .ok_or(ControlledError::Overflow)?;
        let context = if owned.state.table.is_empty() {
            ControlledMenuContext::Player
        } else {
            ControlledMenuContext::RetainedTable
        };
        let next = connection()?;
        owned.connection = next;
        owned.state.context_revision = revision;
        owned.state.context = context;
        Ok(())
    }
    pub fn borrow_controlled_snapshot(&self) -> Result<ControlledSnapshot<'_>, ControlledError> {
        let state = &self.controlled.as_ref().ok_or(ControlledError::Mode)?.state;
        let actor = self
            .actors
            .view(self.handle)
            .map_err(ControlledError::ActorOwner)?;
        Ok(ControlledSnapshot {
            source: self,
            state,
            actor,
        })
    }
    /// Explicit fresh private staging only: player, cursor, table and ground are
    /// empty. Resource source is captured from the authored world, never refilled.
    pub fn new_controlled(
        editor: ChunkEditor,
        actor: ActorState,
        context: FlatContext,
        config: ControlledSurvivalConfig,
    ) -> Result<Self, ControlledError> {
        if actor.inventory.slots().iter().any(Option::is_some) {
            return Err(ControlledError::FreshItems);
        }
        let table = OwnedTableInputs::default();
        let ground = GroundItems::new(256, 16384).map_err(ControlledError::Ground)?;
        let menu = InventorySession::new();
        let resources = SurvivalResources::fresh(
            config.profile,
            SurvivalResourceView {
                editor: &editor,
                inventory: &actor.inventory,
                cursor: None,
                table: &table,
                ground: ground.items(),
            },
        )
        .map_err(ControlledError::Resource)?;
        Self::admit_controlled(
            editor, actor, menu, context, config, table, ground, resources, None,
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn admit_controlled(
        editor: ChunkEditor,
        actor: ActorState,
        inventory_session: InventorySession,
        context: FlatContext,
        config: ControlledSurvivalConfig,
        table: OwnedTableInputs,
        ground: GroundItems,
        resources: SurvivalResources,
        motion_restore: Option<(MotionProfile, Option<MotionSnapshot>)>,
    ) -> Result<Self, ControlledError> {
        resources
            .validate(SurvivalResourceView {
                editor: &editor,
                inventory: &actor.inventory,
                cursor: inventory_session.cursor(),
                table: &table,
                ground: ground.items(),
            })
            .map_err(ControlledError::Resource)?;
        // Valid table opening returns player-grid inputs first. Refuse an
        // inconsistent private checkpoint rather than admitting inaccessible
        // simultaneous grids or silently relocating either side's custody.
        if !table.is_empty() && actor.inventory.slots()[36..40].iter().any(Option::is_some) {
            return Err(ControlledError::Shape);
        }
        check_survival_boundary(editor.position(), context, actor.position)
            .map_err(|_| ControlledError::Shape)?;
        let legacy_position = [
            f64::from(actor.position.x) + 0.5,
            f64::from(actor.position.y),
            f64::from(actor.position.z) + 0.5,
        ];
        let motion = motion_restore
            .map(|(motion_profile, snapshot)| {
                match snapshot {
                    Some(snapshot) => {
                        if motion_cell(&editor, context, snapshot.position)
                            .map_err(ControlledError::Fractional)?
                            != actor.position
                        {
                            return Err(ControlledError::Shape);
                        }
                        PlayerMotionState::restore(
                            motion_profile,
                            snapshot,
                            ground.tick(),
                            |cell| controlled_occupancy(&editor, context, config.profile, cell),
                        )
                    }
                    None => PlayerMotionState::new(
                        motion_profile,
                        legacy_position,
                        ground.tick(),
                        |cell| controlled_occupancy(&editor, context, config.profile, cell),
                    ),
                }
                .map_err(|error| ControlledError::Fractional(FractionalError::Motion(error)))
            })
            .transpose()?;
        let position = motion
            .as_ref()
            .map_or(legacy_position, |value| value.snapshot().position);
        let ground_y = actor.position.y;
        let mut actors = Actors::new(ActorLimits {
            maximum_actors: 1,
            maximum_inventory_slots: 41,
            maximum_stack_count: config.profile.stack_limit(),
        })
        .map_err(ControlledError::ActorOwner)?;
        let handle = actors
            .admit(actor)
            .map_err(|v| ControlledError::ActorOwner(v.error))?;
        let context_kind = if table.is_empty() {
            ControlledMenuContext::Player
        } else {
            ControlledMenuContext::RetainedTable
        };
        let owner = Self {
            editor,
            actors,
            handle,
            context,
            fill: config.profile.states()[2],
            item: config.profile.items().cobblestone,
            position,
            ground_y,
            actions: 0,
            policy: ironleaf_session_policy::SessionPolicy::Diagnostic,
            inventory_session,
            inventory_layout: InventoryLayout::player_custody(),
            motion,
            resources: None,
            controlled: Some(OwnedSurvival {
                connection: connection()?,
                state: ControlledState {
                    config,
                    table,
                    context: context_kind,
                    context_revision: 0,
                    ground,
                    resources,
                },
            }),
        };
        if owner.motion.is_none() {
            owner
                .inspect_cell(owner.cell(position).map_err(ControlledError::Fractional)?)
                .map_err(ControlledError::Fractional)?;
        }
        Ok(owner)
    }
    /// Typed restore requires the trusted same profile and complete source
    /// snapshot. Missing/invalid custody is an error, never fresh-source capture.
    pub fn restore_controlled(
        parts: ControlledSessionParts,
        context: FlatContext,
        config: ControlledSurvivalConfig,
    ) -> Result<Self, ControlledError> {
        Self::restore_controlled_inner(parts, context, config, None)
    }
    /// Trusted explicit motion policy; the exact retained fractional snapshot
    /// and the owned ground clock are restored through the existing kernel.
    pub fn restore_controlled_with_motion(
        parts: ControlledSessionParts,
        context: FlatContext,
        config: ControlledSurvivalConfig,
        motion_profile: MotionProfile,
    ) -> Result<Self, ControlledError> {
        Self::restore_controlled_inner(parts, context, config, Some(motion_profile))
    }
    fn restore_controlled_inner(
        parts: ControlledSessionParts,
        context: FlatContext,
        config: ControlledSurvivalConfig,
        motion_profile: Option<MotionProfile>,
    ) -> Result<Self, ControlledError> {
        if parts.resources.profile != config.profile
            || (parts.motion.is_some() && motion_profile.is_none())
        {
            return Err(ControlledError::Mode);
        }
        let ground = GroundItems::from_snapshot(&parts.ground, 256, 16384)
            .map_err(ControlledError::Ground)?;
        let resources = SurvivalResources::restore(
            parts.resources,
            SurvivalResourceView {
                editor: &parts.editor,
                inventory: &parts.actor.inventory,
                cursor: parts.cursor.cursor(),
                table: &parts.table,
                ground: ground.items(),
            },
        )
        .map_err(ControlledError::Resource)?;
        Self::admit_controlled(
            parts.editor,
            parts.actor,
            parts.cursor,
            context,
            config,
            parts.table,
            ground,
            resources,
            motion_profile.map(|profile| (profile, parts.motion)),
        )
    }
    #[allow(clippy::result_large_err)]
    pub fn into_controlled_parts(mut self) -> Result<ControlledSessionParts, Self> {
        let Some(value) = &self.controlled else {
            return Err(self);
        };
        let Ok(ground) = value.state.ground.try_snapshot() else {
            return Err(self);
        };
        let Ok(actor) = self.actors.retire(self.handle) else {
            return Err(self);
        };
        let Some(value) = self.controlled.take() else {
            unreachable!()
        };
        Ok(ControlledSessionParts {
            editor: self.editor,
            actor,
            cursor: self.inventory_session,
            table: value.state.table,
            ground,
            resources: value.state.resources.snapshot(),
            motion: self.motion.map(|v| v.snapshot()),
        })
    }
    pub fn controlled_request(&self) -> Result<ControlledRequest, ControlledError> {
        let value = self.controlled.as_ref().ok_or(ControlledError::Mode)?;
        Ok(ControlledRequest {
            connection: value.connection,
            context: value.state.context_revision,
            actor_revision: self.actor().map_err(ControlledError::ActorOwner)?.revision,
            menu_revision: self.inventory_session.revision(),
            resource_revision: value.state.resources.snapshot().revision,
        })
    }
    pub fn controlled_context(&self) -> Result<ControlledMenuContext, ControlledError> {
        Ok(self
            .controlled
            .as_ref()
            .ok_or(ControlledError::Mode)?
            .state
            .context)
    }
    pub fn controlled_table(&self) -> Result<&OwnedTableInputs, ControlledError> {
        Ok(&self
            .controlled
            .as_ref()
            .ok_or(ControlledError::Mode)?
            .state
            .table)
    }
    pub fn controlled_resources(&self) -> Result<SurvivalResourceSnapshot, ControlledError> {
        Ok(self
            .controlled
            .as_ref()
            .ok_or(ControlledError::Mode)?
            .state
            .resources
            .snapshot())
    }
    pub fn controlled_ground(&self) -> Result<&[GroundItem], ControlledError> {
        Ok(self
            .controlled
            .as_ref()
            .ok_or(ControlledError::Mode)?
            .state
            .ground
            .items())
    }
    pub fn controlled_tick(&self) -> Result<u64, ControlledError> {
        Ok(self
            .controlled
            .as_ref()
            .ok_or(ControlledError::Mode)?
            .state
            .ground
            .tick())
    }
    pub fn controlled_ground_revision(&self) -> Result<u64, ControlledError> {
        Ok(self
            .controlled
            .as_ref()
            .ok_or(ControlledError::Mode)?
            .state
            .ground
            .revision())
    }
    /// Derived preview only: no result stack is owned, saved or counted before
    /// an actual admitted take. Retained/unreachable table custody has no result.
    pub fn controlled_recipe_preview(&self) -> Result<Option<MatchedRecipe>, ControlledError> {
        self.borrow_controlled_snapshot()?.recipe_preview()
    }
    pub fn prepare_controlled_inventory(
        &mut self,
        request: ControlledRequest,
        action: ControlledAction,
    ) -> Result<PreparedControlledInventory<'_>, ControlledError> {
        if request != self.controlled_request()? {
            return Err(ControlledError::Stale);
        }
        self.revision(request.actor_revision)
            .map_err(ControlledError::Fractional)?;
        let value = self.controlled.as_ref().ok_or(ControlledError::Mode)?;
        let mut candidate = value.state.staged()?;
        let profile = candidate.config.profile;
        let table_mode = candidate.context != ControlledMenuContext::Player;
        let result_permission = matches!(candidate.context, ControlledMenuContext::Table(position) if table_reachable(self, position, profile));
        let mut inventory = self
            .actor()
            .map_err(ControlledError::ActorOwner)?
            .inventory
            .clone();
        let mut menu = self.inventory_session.clone();
        let mut matched = None;
        let mut effect = SurvivalResourceEffect::Conserve;
        let action = match action {
            ControlledAction::Inventory(InventoryAction::Close) => ControlledAction::Close,
            action => action,
        };
        match action {
            ControlledAction::OpenTable(position) => {
                if !candidate.table.is_empty() || !table_reachable(self, position, profile) {
                    return Err(ControlledError::Table);
                }
                menu.prepare(
                    &mut inventory,
                    InventoryLayout::player_custody(),
                    request.menu_revision,
                    InventoryAction::Close,
                    41,
                )
                .map_err(ControlledError::Transaction)?
                .commit();
                candidate.context = ControlledMenuContext::Table(position);
                candidate.context_revision = candidate
                    .context_revision
                    .checked_add(1)
                    .ok_or(ControlledError::Overflow)?;
            }
            ControlledAction::TakeRecipe if !table_mode => {
                let report = menu
                    .prepare_recipe_take(
                        &mut inventory,
                        InventoryLayout::player_custody(),
                        request.menu_revision,
                        grid(false, profile),
                        41,
                    )
                    .map_err(ControlledError::Recipe)?
                    .commit();
                matched = Some(report.matched);
                effect = SurvivalResourceEffect::Craft(report.matched.recipe);
            }
            ControlledAction::QuickTakeRecipe if !table_mode => {
                let result = quick_take(
                    &mut inventory,
                    InventoryLayout::player_custody(),
                    grid(false, profile),
                    41,
                )?;
                menu.advance_revision(request.menu_revision)
                    .map_err(ControlledError::Transaction)?;
                matched = Some(result);
                effect = SurvivalResourceEffect::Craft(result.recipe);
            }
            ControlledAction::Inventory(action) if !table_mode => {
                menu.prepare(
                    &mut inventory,
                    InventoryLayout::player_custody(),
                    request.menu_revision,
                    action,
                    41,
                )
                .map_err(ControlledError::Transaction)?
                .commit();
            }
            ControlledAction::Close if !table_mode => {
                menu.prepare(
                    &mut inventory,
                    InventoryLayout::player_custody(),
                    request.menu_revision,
                    InventoryAction::Close,
                    41,
                )
                .map_err(ControlledError::Transaction)?
                .commit();
            }
            action => {
                if table_mode && inventory.slots()[36..40].iter().any(Option::is_some) {
                    return Err(ControlledError::Shape);
                }
                let mut logical = logical_inventory(&inventory, &candidate.table)?;
                let layout = table_layout()?;
                match action {
                    ControlledAction::TakeRecipe => {
                        if !result_permission {
                            return Err(ControlledError::Table);
                        }
                        let report = menu
                            .prepare_recipe_take(
                                &mut logical,
                                layout,
                                request.menu_revision,
                                grid(true, profile),
                                50,
                            )
                            .map_err(ControlledError::Recipe)?
                            .commit();
                        matched = Some(report.matched);
                        effect = SurvivalResourceEffect::Craft(report.matched.recipe);
                    }
                    ControlledAction::QuickTakeRecipe => {
                        if !result_permission {
                            return Err(ControlledError::Table);
                        }
                        let result = quick_take(&mut logical, layout, grid(true, profile), 50)?;
                        menu.advance_revision(request.menu_revision)
                            .map_err(ControlledError::Transaction)?;
                        matched = Some(result);
                        effect = SurvivalResourceEffect::Craft(result.recipe);
                    }
                    ControlledAction::Inventory(action) => {
                        menu.prepare(&mut logical, layout, request.menu_revision, action, 50)
                            .map_err(ControlledError::Transaction)?
                            .commit();
                    }
                    ControlledAction::Close => {
                        menu.prepare(
                            &mut logical,
                            layout,
                            request.menu_revision,
                            InventoryAction::Close,
                            50,
                        )
                        .map_err(ControlledError::Transaction)?
                        .commit();
                        candidate.context = ControlledMenuContext::Player;
                        candidate.context_revision = candidate
                            .context_revision
                            .checked_add(1)
                            .ok_or(ControlledError::Overflow)?;
                    }
                    ControlledAction::OpenTable(_) => return Err(ControlledError::Context),
                }
                let (player, table) = split_logical(&logical)?;
                if table_mode && !result_permission && !withdrawal_only(&candidate.table, &table) {
                    return Err(ControlledError::Table);
                }
                inventory = player;
                candidate.table = table;
            }
        }
        self.stage_controlled(
            request, candidate, inventory, menu, effect, matched, None, None,
        )
    }
    fn controlled_binding(
        &self,
        target: BlockPos,
        held: Option<Stack>,
    ) -> Result<ControlledMiningBinding, ControlledError> {
        let value = self.controlled.as_ref().ok_or(ControlledError::Mode)?;
        let profile = value.state.config.profile;
        if value.state.config.policy.is_none() && value.state.config.mining.is_none() {
            return Err(ControlledError::Mode);
        }
        if let Some(stack) = held {
            profile
                .stack_units(stack)
                .map_err(ControlledError::Resource)?;
        }
        let state = self
            .editor
            .block(target)
            .map_err(|_| ControlledError::Target)?;
        let states = profile.states();
        let items = profile.items();
        let wooden = held.is_some_and(|stack| stack.item() == items.wooden_pickaxe);
        let (tool, durability) = if wooden {
            (items.wooden_pickaxe, profile.rules().wooden_durability())
        } else {
            (items.stone_pickaxe, profile.rules().stone_durability())
        };
        let resource = if state == states[1] {
            items.log
        } else if state == states[4] {
            items.planks
        } else if state == states[5] {
            items.table
        } else if state == states[2] || state == states[3] {
            items.cobblestone
        } else {
            return Err(ControlledError::Target);
        };
        let (timing, collectible, wear_cost, deadlines) =
            if let Some(policy) = value.state.config.policy {
                let cell = policy
                    .resolve(state, held)
                    .map_err(ControlledError::MiningPolicy)?;
                if cell.breakability() == ControlledBreakability::Refuse {
                    return Err(ControlledError::Target);
                }
                (
                    cell.timing().map_err(ControlledError::MiningPolicy)?,
                    Some(cell.collectible()),
                    cell.wear_cost(),
                    Some((cell.stop_ticks(), cell.full_ticks())),
                )
            } else {
                let rules = value.state.config.mining.ok_or(ControlledError::Mode)?;
                let timing = if state == states[2] || state == states[3] {
                    if wooden {
                        rules.wooden_stone
                    } else {
                        rules.stone_stone
                    }
                } else {
                    rules.log
                };
                (timing, None, 1, None)
            };
        let binding =
            MiningResourceProfile::new(state, resource, profile.stack_limit(), tool, durability)
                .map_err(|_| ControlledError::Tool)?;
        Ok(ControlledMiningBinding {
            profile: binding,
            timing,
            collectible,
            wear_cost,
            deadlines,
        })
    }
    pub fn controlled_mining_progress(&self) -> Result<MiningProgress, ControlledError> {
        let value = self.controlled.as_ref().ok_or(ControlledError::Mode)?;
        let profile = value.state.config.profile;
        let timing = match value.state.config.policy {
            Some(policy) => policy
                .cell(
                    ControlledMiningState::NaturalStone,
                    ControlledHeldClass::StonePickaxe,
                )
                .timing()
                .map_err(ControlledError::MiningPolicy)?,
            None => {
                value
                    .state
                    .config
                    .mining
                    .ok_or(ControlledError::Mode)?
                    .stone_stone
            }
        };
        let base = MiningResourceProfile::new(
            profile.states()[2],
            profile.items().cobblestone,
            profile.stack_limit(),
            profile.items().stone_pickaxe,
            profile.rules().stone_durability(),
        )
        .map_err(|_| ControlledError::Tool)?;
        Ok(MiningProgress::new(base, timing))
    }
    fn check_controlled_progress(&self, progress: &MiningProgress) -> Result<(), ControlledError> {
        let expected = self.controlled_mining_progress()?;
        if progress.profile() != expected.profile() || progress.timing() != expected.timing() {
            return Err(ControlledError::Mode);
        }
        Ok(())
    }
    pub fn prepare_controlled_start<'a>(
        &self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, ControlledError> {
        self.prepare_controlled_start_context(progress, sequence, target, true)
    }
    /// Network motion uses the real owner state, never the standalone grounded
    /// contract or a client-supplied timing/grounded override.
    pub fn prepare_controlled_start_in_motion<'a>(
        &self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, ControlledError> {
        let grounded = self
            .motion_snapshot()
            .ok_or(ControlledError::Mode)?
            .grounded;
        self.prepare_controlled_start_context(progress, sequence, target, grounded)
    }
    fn prepare_controlled_start_context<'a>(
        &self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
        grounded: bool,
    ) -> Result<PreparedMiningChange<'a>, ControlledError> {
        self.check_controlled_progress(progress)?;
        let actor = self.actor().map_err(ControlledError::ActorOwner)?;
        self.target(actor.revision, self.editor.revision(), target)
            .map_err(ControlledError::Fractional)?;
        let held = actor
            .inventory
            .slots()
            .get(usize::from(progress.selected_slot()))
            .copied()
            .ok_or(ControlledError::Tool)?;
        let binding = self.controlled_binding(target, held)?;
        if !grounded && !binding.timing.supports_airborne() {
            return Err(ControlledError::Mining(MiningRefusal::InvalidTiming));
        }
        let state = &self.controlled.as_ref().ok_or(ControlledError::Mode)?.state;
        if grounded {
            return progress
                .prepare_bound_start(
                    sequence,
                    target,
                    &self.actors,
                    self.handle,
                    &self.editor,
                    &state.ground,
                    self.context,
                    binding.profile,
                    binding.timing,
                    true,
                )
                .map_err(ControlledError::Sequence);
        }
        progress
            .prepare_bound_start_in_motion(
                sequence,
                target,
                &self.actors,
                self.handle,
                &self.editor,
                &state.ground,
                self.context,
                binding.profile,
                binding.timing,
                true,
                grounded,
            )
            .map_err(ControlledError::Sequence)
    }
    /// One real scheduler interval stages the same controlled actor, world,
    /// ground clock and target-bound mining intent before any publication.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_controlled_motion_step_with_mining<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        revisions: (u64, u64),
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
        controls: Option<ironleaf_sim::ground_locomotion::GroundControls>,
    ) -> Result<PreparedSurvivalMiningMotion<'a>, ControlledError> {
        self.check_controlled_progress(progress)?;
        let ground = &self
            .controlled
            .as_ref()
            .ok_or(ControlledError::Mode)?
            .state
            .ground;
        if self.motion_tick() != Some(ground.tick()) {
            return Err(ControlledError::Mode);
        }
        let witness = progress.pickup_witness(&self.actors, &self.editor, ground);
        let movement = self
            .prepare_motion_step_inner(
                revisions.0,
                revisions.1,
                next_tick,
                horizontal,
                maximum_queries,
                controls,
            )
            .map_err(ControlledError::Fractional)?;
        let capability = ControlledMotionCapability {
            movement: &movement,
        };
        let mining = progress
            .prepare_controlled_motion_continuity(witness, &capability)
            .map_err(ControlledError::Mining)?;
        Ok(PreparedSurvivalMiningMotion { movement, mining })
    }
    pub fn prepare_controlled_pending_finish<'a>(
        &self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, ControlledError> {
        self.check_controlled_progress(progress)?;
        let revision = self.actor().map_err(ControlledError::ActorOwner)?.revision;
        self.target(revision, self.editor.revision(), target)
            .map_err(ControlledError::Fractional)?;
        progress
            .prepare_pending_finish(
                sequence,
                target,
                &self.actors,
                &self.editor,
                &self
                    .controlled
                    .as_ref()
                    .ok_or(ControlledError::Mode)?
                    .state
                    .ground,
            )
            .map_err(ControlledError::Sequence)
    }
    pub fn prepare_controlled_cancel<'a>(
        &self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, ControlledError> {
        self.check_controlled_progress(progress)?;
        progress
            .prepare_cancel(sequence, target, &self.actors, &self.editor)
            .map_err(ControlledError::Sequence)
    }
    /// Trusted scheduler only; packets cannot mint intervals. With motion, use
    /// the combined fractional physics/ground step instead of a second clock.
    pub fn prepare_controlled_tick(
        &mut self,
        next_tick: u64,
    ) -> Result<ironleaf_sim::ground_items::PreparedGroundTick<'_>, ControlledError> {
        if self.motion.is_some() {
            return Err(ControlledError::Mode);
        }
        self.controlled
            .as_mut()
            .ok_or(ControlledError::Mode)?
            .state
            .ground
            .prepare_tick(next_tick)
            .map_err(ControlledError::Ground)
    }
    pub fn prepare_controlled_harvest<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        request: ControlledRequest,
        sequence: Option<i32>,
        target: BlockPos,
    ) -> Result<PreparedControlledInventory<'a>, ControlledError> {
        if request != self.controlled_request()? {
            return Err(ControlledError::Stale);
        }
        self.check_controlled_progress(progress)?;
        self.target(request.actor_revision, self.editor.revision(), target)
            .map_err(ControlledError::Fractional)?;
        let value = self.controlled.as_ref().ok_or(ControlledError::Mode)?;
        let mut candidate = value.state.staged()?;
        let profile = candidate.config.profile;
        let pickup_delay = match candidate.config.policy {
            Some(policy) => policy.pickup_delay(),
            None => {
                candidate
                    .config
                    .mining
                    .ok_or(ControlledError::Mode)?
                    .pickup_delay
            }
        };
        let mut inventory = self
            .actor()
            .map_err(ControlledError::ActorOwner)?
            .inventory
            .clone();
        let mut menu = self.inventory_session.clone();
        let guard = match sequence {
            Some(sequence) => progress
                .prepare_finish(
                    sequence,
                    target,
                    &self.actors,
                    &self.editor,
                    &candidate.ground,
                )
                .map_err(ControlledError::Sequence)?,
            None => progress
                .prepare_delayed_completion(&self.actors, &self.editor, &candidate.ground)
                .map_err(ControlledError::Mining)?,
        };
        let proof = guard
            .outcome()
            .map_err(ControlledError::Mining)?
            .ok_or(ControlledError::Target)?;
        if proof.attempt().actor() != self.handle || proof.attempt().custody().target != target {
            return Err(ControlledError::Target);
        }
        let held = proof.attempt().held();
        let binding = self.controlled_binding(target, held)?;
        if proof.profile() != binding.profile {
            return Err(ControlledError::Tool);
        }
        if let Some((stop, full)) = binding.deadlines {
            let started = proof.attempt().started_at();
            let ready = started
                .checked_add(u64::from(stop))
                .ok_or(ControlledError::Overflow)?;
            let completion = started
                .checked_add(u64::from(full))
                .ok_or(ControlledError::Overflow)?;
            if proof.attempt().ready_at() != ready
                || proof.attempt().completion_at() != Some(completion)
            {
                return Err(ControlledError::MiningPolicy(
                    ControlledMiningPolicyError::Timing,
                ));
            }
        }
        let state = self
            .editor
            .block(target)
            .map_err(|_| ControlledError::Target)?;
        let stone = state == profile.states()[2] || state == profile.states()[3];
        let drop = binding
            .collectible
            .unwrap_or(!stone || proof.attempt().suitable_tool());
        let mut lost = if drop {
            MaterialUnits::default()
        } else {
            profile.block_units(state)
        };
        let mut tool_use = None;
        if let Some(stack) = held.filter(|stack| stack.wear().is_some()) {
            let wear = stack.wear().ok_or(ControlledError::Tool)?;
            let remaining = wear
                .maximum()
                .checked_sub(wear.damage())
                .ok_or(ControlledError::Tool)?;
            let spent = binding.wear_cost.min(remaining);
            let broke = spent > 0 && spent == remaining;
            tool_use = Some((
                usize::from(stack.item() == profile.items().stone_pickaxe),
                spent,
                broke,
            ));
            let after = if broke {
                lost = material_sum(
                    lost,
                    profile
                        .stack_units(stack)
                        .map_err(ControlledError::Resource)?,
                )?;
                None
            } else {
                Some(Stack::tool(
                    stack.item(),
                    ironleaf_sim::inventory::ToolWear::new(
                        wear.damage()
                            .checked_add(spent)
                            .ok_or(ControlledError::Overflow)?,
                        wear.maximum(),
                    )
                    .map_err(ControlledError::Inventory)?,
                ))
            };
            inventory
                .set_slot(proof.attempt().selected_slot(), after)
                .map_err(ControlledError::Inventory)?;
        }
        if drop {
            let drop_stack =
                Stack::new(binding.profile.resource(), 1).map_err(ControlledError::Inventory)?;
            candidate
                .ground
                .prepare_spawn(
                    candidate.ground.revision(),
                    target,
                    drop_stack,
                    pickup_delay,
                )
                .map_err(ControlledError::Ground)?
                .commit();
        }
        let staged = self
            .editor
            .stage_changed(
                BlockCommand {
                    position: target,
                    expected: state,
                    replacement: profile.states()[0],
                },
                4096,
            )
            .map_err(ControlledError::Edit)?;
        let (world, event, _, _) = staged.into_parts();
        menu.advance_revision(request.menu_revision)
            .map_err(ControlledError::Transaction)?;
        self.stage_controlled(
            request,
            candidate,
            inventory,
            menu,
            SurvivalResourceEffect::Harvest { lost, tool_use },
            None,
            Some((world, event)),
            Some(ControlledGuard::Mining(guard)),
        )
    }
    pub fn prepare_controlled_placement<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        request: ControlledRequest,
        sequence: i32,
        support: BlockPos,
        face: u8,
        offhand: bool,
    ) -> Result<PreparedControlledInventory<'a>, ControlledError> {
        if request != self.controlled_request()? {
            return Err(ControlledError::Stale);
        }
        self.check_controlled_progress(progress)?;
        let candidate = self
            .controlled
            .as_ref()
            .ok_or(ControlledError::Mode)?
            .state
            .staged()?;
        let profile = candidate.config.profile;
        self.target(request.actor_revision, self.editor.revision(), support)
            .map_err(ControlledError::Fractional)?;
        let support_state = self
            .editor
            .block(support)
            .map_err(|_| ControlledError::Target)?;
        if !profile.solid(support_state) {
            return Err(ControlledError::Target);
        }
        let delta = match face {
            0 => [0, -1, 0],
            1 => [0, 1, 0],
            2 => [0, 0, -1],
            3 => [0, 0, 1],
            4 => [-1, 0, 0],
            5 => [1, 0, 0],
            _ => return Err(ControlledError::Target),
        };
        let target = BlockPos {
            x: support
                .x
                .checked_add(delta[0])
                .ok_or(ControlledError::Overflow)?,
            y: support
                .y
                .checked_add(delta[1])
                .ok_or(ControlledError::Overflow)?,
            z: support
                .z
                .checked_add(delta[2])
                .ok_or(ControlledError::Overflow)?,
        };
        self.check_placement(
            request.actor_revision,
            self.editor.revision(),
            target,
            profile.states()[0],
        )
        .map_err(ControlledError::Fractional)?;
        let mut inventory = self
            .actor()
            .map_err(ControlledError::ActorOwner)?
            .inventory
            .clone();
        let mut menu = self.inventory_session.clone();
        let slot = if offhand {
            40
        } else {
            usize::from(progress.selected_slot())
        };
        let stack = inventory.slots()[slot].ok_or(ControlledError::Tool)?;
        let replacement = profile.placement(stack).ok_or(ControlledError::Tool)?;
        inventory
            .set_slot(
                slot,
                if stack.count() == 1 {
                    None
                } else {
                    Some(
                        stack
                            .with_count(stack.count() - 1)
                            .map_err(ControlledError::Inventory)?,
                    )
                },
            )
            .map_err(ControlledError::Inventory)?;
        menu.advance_revision(request.menu_revision)
            .map_err(ControlledError::Transaction)?;
        let staged = self
            .editor
            .stage_changed(
                BlockCommand {
                    position: target,
                    expected: profile.states()[0],
                    replacement,
                },
                4096,
            )
            .map_err(ControlledError::Edit)?;
        let (world, event, _, _) = staged.into_parts();
        let guard = progress
            .prepare_placement(sequence)
            .map_err(ControlledError::Sequence)?;
        self.stage_controlled(
            request,
            candidate,
            inventory,
            menu,
            SurvivalResourceEffect::Conserve,
            None,
            Some((world, event)),
            Some(ControlledGuard::Action(guard)),
        )
    }
    pub fn prepare_controlled_pickup<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        request: ControlledRequest,
        id: u64,
    ) -> Result<PreparedControlledInventory<'a>, ControlledError> {
        if request != self.controlled_request()? {
            return Err(ControlledError::Stale);
        }
        self.check_controlled_progress(progress)?;
        let state = &self.controlled.as_ref().ok_or(ControlledError::Mode)?.state;
        let witness = progress.pickup_witness(&self.actors, &self.editor, &state.ground);
        let mut candidate = state.staged()?;
        let ground_item = candidate
            .ground
            .items()
            .iter()
            .find(|v| v.id == id)
            .copied()
            .ok_or(ControlledError::Target)?;
        let distance = [
            f64::from(ground_item.position.x) + 0.5 - self.position[0],
            f64::from(ground_item.position.y) + 0.5 - self.position[1],
            f64::from(ground_item.position.z) + 0.5 - self.position[2],
        ];
        if distance.iter().map(|v| v * v).sum::<f64>() > 4.0 {
            return Err(ControlledError::Reach);
        }
        candidate
            .config
            .profile
            .stack_units(ground_item.stack)
            .map_err(ControlledError::Resource)?;
        let mut inventory = self
            .actor()
            .map_err(ControlledError::ActorOwner)?
            .inventory
            .clone();
        let mut menu = self.inventory_session.clone();
        let accepted = insert_storage(&mut inventory, ground_item.stack)?;
        if accepted == 0 {
            return Err(ControlledError::Inventory(InventoryError::CountCapacity));
        }
        let previous_ground = candidate.ground.revision();
        let taken = candidate
            .ground
            .prepare_take(previous_ground, id, ground_item.stack, accepted)
            .map_err(ControlledError::Ground)?
            .commit();
        let ironleaf_sim::ground_items::GroundChange::Taken { removed, .. } = taken else {
            return Err(ControlledError::Shape);
        };
        menu.advance_revision(request.menu_revision)
            .map_err(ControlledError::Transaction)?;
        let mut staged = self.stage_controlled(
            request,
            candidate,
            inventory,
            menu,
            SurvivalResourceEffect::Conserve,
            None,
            None,
            None,
        )?;
        let capability = ControlledPickupCapability {
            staged: &staged,
            removed,
            previous_ground,
        };
        let mining = progress
            .prepare_survival_pickup_rebase(witness, &capability)
            .map_err(ControlledError::Mining)?;
        staged.pickup_mining = mining;
        Ok(staged)
    }
    #[allow(clippy::too_many_arguments)]
    fn stage_controlled<'a>(
        &'a mut self,
        request: ControlledRequest,
        mut candidate: ControlledState,
        inventory: Inventory,
        menu: InventorySession,
        effect: SurvivalResourceEffect,
        matched: Option<MatchedRecipe>,
        world: Option<(ChunkEditor, BlockEvent)>,
        control: Option<ControlledGuard<'a>>,
    ) -> Result<PreparedControlledInventory<'a>, ControlledError> {
        if request != self.controlled_request()? {
            return Err(ControlledError::Stale);
        }
        self.revision(request.actor_revision)
            .map_err(ControlledError::Fractional)?;
        let next_actions = self
            .actions
            .checked_add(1)
            .ok_or(ControlledError::Overflow)?;
        let world_view = world.as_ref().map_or(&self.editor, |v| &v.0);
        candidate.resources = candidate
            .resources
            .transition(
                request.resource_revision,
                effect,
                view(world_view, &inventory, &menu, &candidate),
            )
            .map_err(ControlledError::Resource)?;
        let profile = candidate.config.profile;
        let motion = if world.is_some() {
            self.motion
                .as_mut()
                .map(|motion| {
                    motion.prepare_world_reconciliation(|cell| {
                        controlled_occupancy(world_view, self.context, profile, cell)
                    })
                })
                .transpose()
                .map_err(|error| ControlledError::Fractional(FractionalError::Motion(error)))?
        } else {
            None
        };
        let preview_position = motion
            .as_ref()
            .map_or(self.position, |value| value.preview().snapshot.position);
        let table_preview_allowed = matches!(
            candidate.context,
            ControlledMenuContext::Table(position)
                if table_reachable_in(world_view, self.context, preview_position, position, profile)
        );
        let actor = self
            .actors
            .prepare_replacement(
                self.handle,
                request.actor_revision,
                &mut self.inventory_session,
                request.menu_revision,
                inventory,
                menu,
                41,
            )
            .map_err(ControlledError::Actor)?;
        let state = &mut self.controlled.as_mut().ok_or(ControlledError::Mode)?.state;
        let (candidate_world, event) = match world {
            Some((world, event)) => (Some(world), Some(event)),
            None => (None, None),
        };
        Ok(PreparedControlledInventory {
            actor,
            state,
            candidate,
            actions: &mut self.actions,
            next_actions,
            matched,
            table_preview_allowed,
            world: &mut self.editor,
            candidate_world,
            event,
            motion,
            control,
            pickup_mining: None,
        })
    }
}

fn material_sum(
    left: MaterialUnits,
    right: MaterialUnits,
) -> Result<MaterialUnits, ControlledError> {
    Ok(MaterialUnits {
        wood: left
            .wood
            .checked_add(right.wood)
            .ok_or(ControlledError::Overflow)?,
        stone: left
            .stone
            .checked_add(right.stone)
            .ok_or(ControlledError::Overflow)?,
    })
}

fn insert_storage(inventory: &mut Inventory, stack: Stack) -> Result<u32, ControlledError> {
    let mut remaining = stack.count();
    for merge in [true, false] {
        for slot in 0..36 {
            if remaining == 0 {
                break;
            }
            let count = match inventory.slots()[slot] {
                Some(before) if merge && before.same_item(stack) => before.count(),
                None if !merge => 0,
                _ => continue,
            };
            let moved = remaining.min(stack.effective_max_count(inventory.max_count()) - count);
            if moved > 0 {
                inventory
                    .set_slot(
                        slot,
                        Some(
                            stack
                                .with_count(count + moved)
                                .map_err(ControlledError::Inventory)?,
                        ),
                    )
                    .map_err(ControlledError::Inventory)?;
                remaining -= moved;
            }
        }
    }
    Ok(stack.count() - remaining)
}
fn quick_take(
    inventory: &mut Inventory,
    layout: InventoryLayout,
    spec: RecipeTakeSpec,
    bound: usize,
) -> Result<MatchedRecipe, ControlledError> {
    // Reuse the exact recipe consumption guard on private staging. Its derived
    // output is transferred completely to storage; the actual cursor is untouched.
    let mut scratch = InventorySession::new();
    let result = scratch
        .prepare_recipe_take(inventory, layout, 0, spec, bound)
        .map_err(ControlledError::Recipe)?
        .commit()
        .matched;
    if insert_storage(inventory, result.output)? != result.output.count() {
        return Err(ControlledError::Inventory(InventoryError::CountCapacity));
    }
    Ok(result)
}

pub(super) fn controlled_occupancy(
    editor: &ChunkEditor,
    context: FlatContext,
    profile: SurvivalResourceProfile,
    cell: BlockPos,
) -> Option<bool> {
    if cell.y < context.minimum_y || cell.y > context.maximum_y {
        return None;
    }
    let state = editor.block(cell).ok()?;
    if state == profile.states()[0] {
        Some(false)
    } else if profile.solid(state) {
        Some(true)
    } else {
        None
    }
}
