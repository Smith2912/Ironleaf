//! Original inactive, bounded survival record conversion. Callers supply trusted
//! identity/template/source/history and verified external generation context.
//! This module has no filesystem, login, native menu or publication authority.
use ironleaf_host::motion_checkpoint::{MotionCheckpointError, capture_snapshot, retained_motion};
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::{ChunkEditor, EditError, MAXIMUM_STAGED_WORLD_ENTRIES},
    flat_initialization::FlatContext,
    fractional_survival::{
        ControlledError, ControlledSessionParts, ControlledSnapshot, ControlledSurvivalConfig,
        FractionalSurvival,
    },
    survival_resources::{MaterialUnits, SurvivalResourceSnapshot},
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_sim::{
    crafting_grid::OwnedTableInputs,
    ground_items::{GroundItem, GroundItemsSnapshot},
    inventory::{Inventory, InventoryError, InventorySession, ItemId, Stack, ToolWear},
    player_motion::MotionProfile,
};
use ironleaf_storage::{
    actors::{ActorRecord, StoredActor, StoredStack, StoredToolWear},
    playable::{IdentityEntry, PlayableRecord},
    resources::{StoredGroundItem, StoredGroundState},
    survival_record::{self as record, SurvivalLimits, SurvivalRecord},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos, SnapshotCaptureError};

#[derive(Debug)]
pub enum BridgeError {
    Policy,
    Identity,
    Profile,
    SourceBudget,
    ProtectedPositions,
    Shape,
    Fence,
    Generation,
    Context,
    MissingMotionPolicy,
    Allocation,
    Capture(SnapshotCaptureError),
    World(EditError),
    Inventory(InventoryError),
    Record(record::SurvivalError),
    Motion(MotionCheckpointError),
    Authority(ControlledError),
}
/// These are external assertions, not facts derived from a candidate checkpoint.
#[derive(Debug, Clone, Copy)]
pub struct TrustedBridgeInput {
    pub world_id: [u8; 16],
    pub identity: [u8; 16],
    /// Externally trusted mapping to this complete config. The stored opaque ID
    /// cannot prove two independently supplied restore configs are identical.
    pub rule_binding: [u8; 16],
    pub config: ControlledSurvivalConfig,
    pub context: FlatContext,
    pub chunk: ChunkPos,
    pub source_budget: MaterialUnits,
}
pub struct BridgePolicy {
    input: TrustedBridgeInput,
    protected: Vec<(LocalBlockPos, BlockState)>,
    profile: record::SurvivalProfile,
}
#[derive(Debug, Clone, Copy)]
pub struct BridgeLimits {
    pub record: SurvivalLimits,
    pub capture_entries: usize,
}
impl BridgeLimits {
    fn check(self) -> Result<(), BridgeError> {
        if self.capture_entries > MAXIMUM_STAGED_WORLD_ENTRIES
            || self.record.playable.world.maximum_entries > MAXIMUM_STAGED_WORLD_ENTRIES
        {
            return Err(BridgeError::Policy);
        }
        Ok(())
    }
}
fn key(cell: LocalBlockPos) -> (u8, i32, u8) {
    (cell.x, cell.y, cell.z)
}
fn profile(input: TrustedBridgeInput) -> Result<record::SurvivalProfile, BridgeError> {
    let p = input.config.profile();
    let ids = p.items();
    let mut protected = Vec::new();
    protected
        .try_reserve_exact(8)
        .map_err(|_| BridgeError::Allocation)?;
    protected.extend(p.protected_solids().into_iter().flatten());
    Ok(record::SurvivalProfile {
        binding: input.rule_binding,
        items: [
            ids.log.0,
            ids.planks.0,
            ids.stick.0,
            ids.table.0,
            ids.cobblestone.0,
            ids.wooden_pickaxe.0,
            ids.stone_pickaxe.0,
        ],
        states: p.states(),
        tool_durability: [p.rules().wooden_durability(), p.rules().stone_durability()],
        stack_limit: p.stack_limit(),
        protected,
    })
}
impl BridgePolicy {
    /// Validate the supplied canonical protected-position baseline before copying
    /// it. The caller must retain its independent trusted provenance/history.
    pub fn new(
        input: TrustedBridgeInput,
        protected: &[(LocalBlockPos, BlockState)],
    ) -> Result<Self, BridgeError> {
        if input.world_id == [0; 16]
            || input.identity == [0; 16]
            || input.context.minimum_y > input.context.maximum_y
            || protected.len() > MAXIMUM_STAGED_WORLD_ENTRIES
        {
            return Err(BridgeError::Policy);
        }
        for axis in [input.chunk.x, input.chunk.z] {
            axis.checked_mul(16)
                .and_then(|v| v.checked_add(15))
                .ok_or(BridgeError::Context)?;
        }
        let p = profile(input)?;
        let mut previous = None;
        for &(cell, state) in protected {
            if cell.x >= 16
                || cell.z >= 16
                || !(input.context.minimum_y..=input.context.maximum_y).contains(&cell.y)
                || !p.protected.contains(&state)
                || previous.is_some_and(|old| old >= key(cell))
            {
                return Err(BridgeError::ProtectedPositions);
            }
            previous = Some(key(cell));
        }
        let mut cells = Vec::new();
        cells
            .try_reserve_exact(protected.len())
            .map_err(|_| BridgeError::Allocation)?;
        cells.extend_from_slice(protected);
        Ok(Self {
            input,
            protected: cells,
            profile: p,
        })
    }
    pub fn stored_profile(&self) -> &record::SurvivalProfile {
        &self.profile
    }
    fn check_world(&self, world: &ChunkSnapshot) -> Result<(), BridgeError> {
        if world.position != self.input.chunk
            || world.default_state != self.profile.states[0]
            || world.entries.iter().any(|(cell, _)| {
                !(self.input.context.minimum_y..=self.input.context.maximum_y).contains(&cell.y)
            })
        {
            return Err(BridgeError::Context);
        }
        if !world
            .entries
            .iter()
            .copied()
            .filter(|(_, state)| self.profile.protected.contains(state))
            .eq(self.protected.iter().copied())
        {
            return Err(BridgeError::ProtectedPositions);
        }
        Ok(())
    }
    fn check_record(
        &self,
        value: &SurvivalRecord,
        limits: BridgeLimits,
    ) -> Result<(), BridgeError> {
        limits.check()?;
        record::validate_survival_record(value, limits.record).map_err(BridgeError::Record)?;
        if value.playable.world_id != self.input.world_id || value.profile != self.profile {
            return Err(BridgeError::Profile);
        }
        if value.ledger.source.wood != self.input.source_budget.wood
            || value.ledger.source.stone != self.input.source_budget.stone
        {
            return Err(BridgeError::SourceBudget);
        }
        let base = &value.playable;
        if base.actors.entries.len() != 1 || base.identities.len() != 1 || base.resources.is_some()
        {
            return Err(BridgeError::Shape);
        }
        let actor = &base.actors.entries[0];
        let identity = base.identities[0];
        if !(self.input.context.minimum_y..=self.input.context.maximum_y)
            .contains(&actor.position.y)
        {
            return Err(BridgeError::Context);
        }
        if actor.slot != 0
            || actor.revision != 0
            || identity.slot != 0
            || identity.revision != 0
            || identity.key != self.input.identity
            || base.motions.iter().any(|m| m.slot != 0 || m.revision != 0)
        {
            return Err(BridgeError::Identity);
        }
        if actor.inventory.len() != 42
            || (actor.inventory[36..40].iter().any(Option::is_some)
                && value.table.iter().any(Option::is_some))
        {
            return Err(BridgeError::Shape);
        }
        self.check_world(&base.world)
    }
}
/// Optimistic source observations only, never authentication or a save permit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureFence {
    pub actor_revision: u64,
    pub menu_revision: u64,
    pub world_revision: u64,
    pub persisted_generation: Option<u64>,
    pub ground_revision: u64,
    pub tick: u64,
    pub next_id: u64,
    pub resource_revision: u64,
}
impl CaptureFence {
    pub fn observe(view: &ControlledSnapshot<'_>) -> Self {
        Self {
            actor_revision: view.actor().revision,
            menu_revision: view.menu().revision(),
            world_revision: view.world().revision(),
            persisted_generation: view.world().persisted_generation(),
            ground_revision: view.ground().revision(),
            tick: view.ground().tick(),
            next_id: view.ground().next_id(),
            resource_revision: view.resources().revision,
        }
    }
}
/// Positive agreeing externally supplied observations. This validates their
/// consistency; the actual store/session must prove freshness and provenance.
#[derive(Debug, Clone, Copy)]
pub struct ExternalGeneration {
    generation: u64,
}
impl ExternalGeneration {
    pub fn new(expected: u64, observed: u64) -> Result<Self, BridgeError> {
        if expected == 0 || expected != observed {
            return Err(BridgeError::Generation);
        }
        Ok(Self {
            generation: observed,
        })
    }
}
fn stored(stack: Stack) -> StoredStack {
    StoredStack {
        item: stack.item().0,
        count: stack.count(),
        wear: stack.wear().map(|wear| StoredToolWear {
            damage: wear.damage(),
            maximum: wear.maximum(),
        }),
    }
}
fn retained(value: StoredStack) -> Result<Stack, BridgeError> {
    match value.wear {
        Some(wear) if value.count == 1 => Ok(Stack::tool(
            ItemId(value.item),
            ToolWear::new(wear.damage, wear.maximum).map_err(BridgeError::Inventory)?,
        )),
        Some(_) => Err(BridgeError::Shape),
        None => Stack::new(ItemId(value.item), value.count).map_err(BridgeError::Inventory),
    }
}
fn single<T>(value: T) -> Result<Vec<T>, BridgeError> {
    let mut output = Vec::new();
    output
        .try_reserve_exact(1)
        .map_err(|_| BridgeError::Allocation)?;
    output.push(value);
    Ok(output)
}
/// Complete bounded source capture. Retain the C0 view through any subsequent
/// fallible encoding, or use capture_encoded to perform both under its borrow.
fn capture_record(
    view: &ControlledSnapshot<'_>,
    policy: &BridgePolicy,
    fence: CaptureFence,
    limits: BridgeLimits,
) -> Result<SurvivalRecord, BridgeError> {
    limits.check()?;
    if CaptureFence::observe(view) != fence {
        return Err(BridgeError::Fence);
    }
    let resources = view.resources();
    if view.config() != policy.input.config || resources.profile != policy.input.config.profile() {
        return Err(BridgeError::Profile);
    }
    if resources.source != policy.input.source_budget {
        return Err(BridgeError::SourceBudget);
    }
    let actor = view.actor();
    if actor.inventory.slots().len() != 41
        || view.ground().items().len() > limits.record.maximum_ground_items
    {
        return Err(BridgeError::Shape);
    }
    let world = view
        .world()
        .capture_projection_source(limits.capture_entries)
        .map_err(BridgeError::Capture)?;
    policy.check_world(&world)?;
    let mut inventory = Vec::new();
    inventory
        .try_reserve_exact(42)
        .map_err(|_| BridgeError::Allocation)?;
    inventory.extend(
        actor
            .inventory
            .slots()
            .iter()
            .copied()
            .chain([view.menu().cursor()])
            .map(|value| value.map(stored)),
    );
    let actors = ActorRecord {
        entries: single(StoredActor {
            slot: 0,
            revision: 0,
            position: actor.position,
            maximum_stack_count: actor.inventory.max_count(),
            inventory,
        })?,
    };
    let identities = single(IdentityEntry {
        key: policy.input.identity,
        slot: 0,
        revision: 0,
    })?;
    let motions = match view.motion() {
        Some(motion) => single(capture_snapshot(0, 0, motion))?,
        None => Vec::new(),
    };
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(view.ground().items().len())
        .map_err(|_| BridgeError::Allocation)?;
    entries.extend(view.ground().items().iter().map(|entry| StoredGroundItem {
        id: entry.id,
        position: entry.position,
        stack: stored(entry.stack),
        available_at: entry.available_at,
    }));
    let value = SurvivalRecord {
        playable: PlayableRecord {
            world_id: policy.input.world_id,
            world,
            actors,
            identities,
            motions,
            resources: None,
        },
        profile: profile(policy.input)?,
        ledger: record::SurvivalLedger {
            revision: resources.revision,
            source: record::MaterialUnits {
                wood: resources.source.wood,
                stone: resources.source.stone,
            },
            destroyed: record::MaterialUnits {
                wood: resources.destroyed.wood,
                stone: resources.destroyed.stone,
            },
            tools: resources.tools.map(|tool| record::ToolBudget {
                issued: tool.issued,
                broken: tool.broken,
                issued_wear: tool.issued_wear,
                spent_wear: tool.spent_wear,
            }),
        },
        table: view.table().cells().map(|value| value.map(stored)),
        ground: StoredGroundState {
            revision: view.ground().revision(),
            tick: view.ground().tick(),
            next_id: view.ground().next_id(),
            entries,
        },
    };
    policy.check_record(&value, limits)?;
    Ok(value)
}
/// All fallible capture/encoding runs while the original live C0 source is
/// shared. Returned bytes are candidate data, not a durable publication receipt.
pub fn capture_encoded(
    view: &ControlledSnapshot<'_>,
    policy: &BridgePolicy,
    fence: CaptureFence,
    limits: BridgeLimits,
) -> Result<Vec<u8>, BridgeError> {
    record::encode_survival_record(&capture_record(view, policy, fence, limits)?, limits.record)
        .map_err(BridgeError::Record)
}
/// Borrowed record -> private authority projection only. Failure retains the
/// exact source record. No fresh source, refill, migration or normalization path.
pub fn restore_record(
    value: &SurvivalRecord,
    policy: &BridgePolicy,
    generation: ExternalGeneration,
    limits: BridgeLimits,
    motion_profile: Option<MotionProfile>,
) -> Result<FractionalSurvival, BridgeError> {
    policy.check_record(value, limits)?;
    let motion =
        retained_motion(&value.playable, limits.record.playable, 0).map_err(BridgeError::Motion)?;
    if motion.is_some() && motion_profile.is_none() {
        return Err(BridgeError::MissingMotionPolicy);
    }
    let source = &value.playable.actors.entries[0];
    let mut inventory =
        Inventory::new(41, 41, source.maximum_stack_count).map_err(BridgeError::Inventory)?;
    for (slot, stack) in source.inventory[..41].iter().enumerate() {
        inventory
            .set_slot(slot, stack.map(retained).transpose()?)
            .map_err(BridgeError::Inventory)?;
    }
    let cursor = InventorySession::with_cursor(source.inventory[41].map(retained).transpose()?);
    let mut cells = [None; 9];
    for (cell, value) in cells.iter_mut().zip(value.table) {
        *cell = value.map(retained).transpose()?;
    }
    let table = OwnedTableInputs::from_cells(cells, source.maximum_stack_count)
        .map_err(BridgeError::Inventory)?;
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(value.ground.entries.len())
        .map_err(|_| BridgeError::Allocation)?;
    for entry in &value.ground.entries {
        entries.push(GroundItem {
            id: entry.id,
            position: entry.position,
            stack: retained(entry.stack)?,
            available_at: entry.available_at,
        });
    }
    let mut world_entries = Vec::new();
    world_entries
        .try_reserve_exact(value.playable.world.entries.len())
        .map_err(|_| BridgeError::Allocation)?;
    world_entries.extend_from_slice(&value.playable.world.entries);
    let editor = ChunkEditor::from_stored(
        ChunkSnapshot {
            position: value.playable.world.position,
            default_state: value.playable.world.default_state,
            entries: world_entries,
        },
        generation.generation,
        limits.capture_entries,
    )
    .map_err(BridgeError::World)?;
    let ledger = value.ledger;
    let parts = ControlledSessionParts {
        editor,
        actor: ActorState {
            position: source.position,
            inventory,
        },
        cursor,
        table,
        ground: GroundItemsSnapshot {
            revision: value.ground.revision,
            tick: value.ground.tick,
            next_id: value.ground.next_id,
            entries,
        },
        resources: SurvivalResourceSnapshot {
            profile: policy.input.config.profile(),
            revision: ledger.revision,
            source: MaterialUnits {
                wood: ledger.source.wood,
                stone: ledger.source.stone,
            },
            destroyed: MaterialUnits {
                wood: ledger.destroyed.wood,
                stone: ledger.destroyed.stone,
            },
            tools: ledger.tools.map(
                |tool| ironleaf_integration::survival_resources::ToolBudget {
                    issued: tool.issued,
                    broken: tool.broken,
                    issued_wear: tool.issued_wear,
                    spent_wear: tool.spent_wear,
                },
            ),
        },
        motion,
    };
    match (motion, motion_profile) {
        (Some(_), Some(profile)) => FractionalSurvival::restore_controlled_with_motion(
            parts,
            policy.input.context,
            policy.input.config,
            profile,
        ),
        _ => {
            FractionalSurvival::restore_controlled(parts, policy.input.context, policy.input.config)
        }
    }
    .map_err(BridgeError::Authority)
}
