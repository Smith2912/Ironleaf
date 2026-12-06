//! Original trusted-operator survival assembly. Network admission remains closed.
//! No packet, authentication, registry or persistence claim is made by this owner.
use ironleaf_integration::{
    actors::{ActorError, ActorState, ActorView},
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        ControlledAction, ControlledError, ControlledRequest, ControlledSessionParts,
        ControlledSnapshot, FractionalAction, FractionalError, FractionalFailure, FractionalMove,
        FractionalRetirementFailure, FractionalSessionParts, FractionalSurvival,
        PreparedControlledInventory, PreparedSurvivalInventory, PreparedSurvivalMiningMotion,
        PreparedSurvivalMotion,
    },
    mining_progress::{MiningProgress, PreparedMiningChange},
};
use ironleaf_model::{BlockPos, BlockState};
use ironleaf_sim::inventory::{InventoryAction, InventoryLayout, InventorySession, ItemId, Stack};
use ironleaf_sim::{
    ground_locomotion::GroundControls,
    player_motion::{MotionProfile, MotionSnapshot, PreparedMotionChange},
};

pub const MAXIMUM_OPERATOR_BYTES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OperatorIntent {
    Move {
        actor_revision: u64,
        position: [f64; 3],
    },
    Place {
        actor_revision: u64,
        world_revision: u64,
        position: BlockPos,
        expected: BlockState,
    },
    Break {
        actor_revision: u64,
        world_revision: u64,
        position: BlockPos,
        expected: BlockState,
    },
}

#[derive(Debug)]
pub enum SliceOutcome {
    Moved(FractionalMove),
    Placed(FractionalAction),
    Broken(FractionalAction),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperatorParseError {
    InputLimit,
    InvalidCommand,
    InvalidNumber,
    NonFinite,
}

#[derive(Debug)]
pub enum SliceInputError {
    Parse(OperatorParseError),
    Action(FractionalFailure),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkRefusal {
    AuthenticationUnavailable,
}

#[derive(Debug)]
pub struct SliceHost {
    owner: FractionalSurvival,
}

impl SliceHost {
    /// Synchronous controlled transaction on this host's existing owner.
    pub fn apply_controlled_peer_inventory(
        &mut self,
        peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
        input: ironleaf_integration::peer_inventory::ControlledPeerInput<'_>,
        context: ironleaf_integration::peer_inventory::ControlledPeerContext<'_>,
    ) -> Result<
        ironleaf_integration::peer_inventory::ControlledPeerTransition,
        ironleaf_integration::peer_inventory::ControlledPeerError,
    > {
        self.owner
            .apply_controlled_peer_inventory(peer, input, context)
    }
    /// Synchronous trusted legacy transaction on this host's existing owner.
    pub fn apply_legacy_peer_inventory(
        &mut self,
        peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
        visible: &mut ironleaf_integration::peer_inventory::VisibleItems,
        input: ironleaf_integration::peer_inventory::LegacyInventoryInput<'_>,
        wire: ironleaf_integration::peer_inventory::LegacyWireContext,
    ) -> Result<
        ironleaf_integration::peer_inventory::LegacyInventoryTransition,
        ironleaf_integration::peer_inventory::LegacyPeerError,
    > {
        self.owner
            .apply_legacy_peer_inventory(peer, visible, input, wire)
    }
    pub fn region_table(&self) -> Option<(i32, BlockPos, &[Option<Stack>; 9])> {
        self.owner.region_table()
    }
    pub fn apply_region_table_open(
        &mut self,
        peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
        visible: &mut ironleaf_integration::peer_inventory::VisibleItems,
        target: BlockPos,
        wire: ironleaf_integration::peer_inventory::LegacyWireContext,
    ) -> Result<i32, ironleaf_integration::peer_inventory::LegacyPeerError> {
        peer.apply_region_table_open(&mut self.owner, visible, target, wire)
    }
    pub fn apply_region_table_close(
        &mut self,
        peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
        visible: &mut ironleaf_integration::peer_inventory::VisibleItems,
        wire: ironleaf_integration::peer_inventory::LegacyWireContext,
    ) -> Result<
        ironleaf_integration::peer_inventory::LegacyInventoryTransition,
        ironleaf_integration::peer_inventory::LegacyPeerError,
    > {
        peer.apply_region_table_close(&mut self.owner, visible, wire)
    }
    /// Adopt the already validated controlled owner without replacing its actor,
    /// connection, source budget or custody. Wrong-mode refusal returns it whole.
    #[allow(clippy::result_large_err)]
    pub fn from_controlled_owner(owner: FractionalSurvival) -> Result<Self, FractionalSurvival> {
        if owner.borrow_controlled_snapshot().is_err() {
            return Err(owner);
        }
        Ok(Self { owner })
    }

    /// Retain this same live owner through fallible bounded checkpoint work.
    pub fn borrow_controlled_snapshot(&self) -> Result<ControlledSnapshot<'_>, ControlledError> {
        self.owner.borrow_controlled_snapshot()
    }

    pub fn end_controlled_connection(&mut self) -> Result<(), ControlledError> {
        self.owner.end_controlled_connection()
    }
    pub fn controlled_request(&self) -> Result<ControlledRequest, ControlledError> {
        self.owner.controlled_request()
    }

    /// Derived preview only; taking it requires the original prepared guard.
    pub fn controlled_recipe_preview(
        &self,
    ) -> Result<Option<ironleaf_sim::crafting::MatchedRecipe>, ControlledError> {
        self.owner.controlled_recipe_preview()
    }

    /// The returned integration guard borrows this owner. Admit required output
    /// before its original commit(self); dropping it publishes no candidate state.
    pub fn prepare_controlled_inventory(
        &mut self,
        request: ControlledRequest,
        action: ControlledAction,
    ) -> Result<PreparedControlledInventory<'_>, ControlledError> {
        self.owner.prepare_controlled_inventory(request, action)
    }

    /// Complete terminal handback; refusal retains the same usable wrapper.
    #[allow(clippy::result_large_err)]
    pub fn into_controlled_parts(self) -> Result<ControlledSessionParts, Self> {
        self.owner
            .into_controlled_parts()
            .map_err(|owner| Self { owner })
    }

    /// Trusted connection initialization only. Retain the same progress across
    /// actions; recreating it per packet would discard sequence/deadline state.
    pub fn controlled_mining_progress(&self) -> Result<MiningProgress, ControlledError> {
        self.owner.controlled_mining_progress()
    }

    pub fn prepare_controlled_start<'a>(
        &self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, ControlledError> {
        self.owner
            .prepare_controlled_start(progress, sequence, target)
    }

    pub fn prepare_controlled_start_in_motion<'a>(
        &self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, ControlledError> {
        self.owner
            .prepare_controlled_start_in_motion(progress, sequence, target)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn prepare_controlled_motion_step_with_mining<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        revisions: (u64, u64),
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
        controls: Option<GroundControls>,
    ) -> Result<PreparedSurvivalMiningMotion<'a>, ControlledError> {
        self.owner.prepare_controlled_motion_step_with_mining(
            progress,
            revisions,
            next_tick,
            horizontal,
            maximum_queries,
            controls,
        )
    }

    pub fn prepare_controlled_pending_finish<'a>(
        &self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, ControlledError> {
        self.owner
            .prepare_controlled_pending_finish(progress, sequence, target)
    }

    pub fn prepare_controlled_cancel<'a>(
        &self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, ControlledError> {
        self.owner
            .prepare_controlled_cancel(progress, sequence, target)
    }

    /// Original combined custody/sequence guard; reserve all required output
    /// before its commit(self), or drop it without publishing candidate state.
    pub fn prepare_controlled_harvest<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        request: ControlledRequest,
        sequence: Option<i32>,
        target: BlockPos,
    ) -> Result<PreparedControlledInventory<'a>, ControlledError> {
        self.owner
            .prepare_controlled_harvest(progress, request, sequence, target)
    }

    pub fn prepare_controlled_pickup<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        request: ControlledRequest,
        id: u64,
    ) -> Result<PreparedControlledInventory<'a>, ControlledError> {
        self.owner.prepare_controlled_pickup(progress, request, id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn prepare_controlled_placement<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        request: ControlledRequest,
        sequence: i32,
        support: BlockPos,
        face: u8,
        offhand: bool,
    ) -> Result<PreparedControlledInventory<'a>, ControlledError> {
        self.owner
            .prepare_controlled_placement(progress, request, sequence, support, face, offhand)
    }

    pub fn restore_resource_mode(
        parts: FractionalSessionParts,
        context: FlatContext,
        config: ironleaf_integration::fractional_survival::ResourceModeConfig,
        motion: Option<(MotionProfile, u64)>,
    ) -> Result<Self, FractionalError> {
        Ok(Self {
            owner: FractionalSurvival::restore_resource_mode(parts, context, config, motion)?,
        })
    }
    pub fn restore_region_resource_mode(
        parts: FractionalSessionParts,
        context: FlatContext,
        config: ironleaf_integration::fractional_survival::ResourceModeConfig,
        motion: Option<(MotionProfile, u64)>,
        issued_wear: u64,
        broken_wear: u64,
    ) -> Result<Self, FractionalError> {
        Ok(Self {
            owner: FractionalSurvival::restore_region_resource_mode(
                parts,
                context,
                config,
                motion,
                issued_wear,
                broken_wear,
            )?,
        })
    }
    pub fn resource_wear_totals(&self) -> Option<(u64, u64)> {
        self.owner.resource_wear_totals()
    }
    pub fn shift_streaming_window(
        &mut self,
        new_center: ironleaf_model::ChunkPos,
        leaving: &[ironleaf_model::ChunkPos],
        entering: Vec<ironleaf_world::ChunkSnapshot>,
    ) -> Result<(), FractionalError> {
        self.owner
            .shift_streaming_window(new_center, leaving, entering)
    }
    pub fn resource_config(
        &self,
    ) -> Option<ironleaf_integration::fractional_survival::ResourceModeConfig> {
        self.owner.resource_config()
    }
    pub fn resource_snapshot(
        &self,
    ) -> Result<
        Option<ironleaf_integration::resource_custody::ResourceSessionSnapshot>,
        ironleaf_integration::resource_custody::ResourceCustodyError,
    > {
        self.owner.resource_snapshot()
    }
    pub fn ground_items(&self) -> &[ironleaf_sim::ground_items::GroundItem] {
        self.owner.ground_items()
    }
    pub fn prepare_mining_start<'a>(
        &mut self,
        progress: &'a mut ironleaf_integration::mining_progress::MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<ironleaf_integration::mining_progress::PreparedMiningChange<'a>, FractionalError>
    {
        self.owner.prepare_mining_start(progress, sequence, target)
    }
    pub fn prepare_mining_cancel<'a>(
        &mut self,
        progress: &'a mut ironleaf_integration::mining_progress::MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<
        ironleaf_integration::mining_progress::PreparedMiningChange<'a>,
        ironleaf_integration::action_sequence::SequenceError,
    > {
        self.owner.prepare_mining_cancel(progress, sequence, target)
    }
    pub fn harvest_intent(
        &self,
        sequence: i32,
        target: BlockPos,
    ) -> Result<ironleaf_integration::mining_harvest::HarvestIntent, FractionalError> {
        self.owner.harvest_intent(sequence, target)
    }
    pub fn prepare_pending_mining_finish<'a>(
        &mut self,
        progress: &'a mut ironleaf_integration::mining_progress::MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<ironleaf_integration::mining_progress::PreparedMiningChange<'a>, FractionalError>
    {
        self.owner
            .prepare_pending_mining_finish(progress, sequence, target)
    }
    pub fn prepare_resource_harvest<'a>(
        &'a mut self,
        progress: &'a mut ironleaf_integration::mining_progress::MiningProgress,
        intent: ironleaf_integration::mining_harvest::HarvestIntent,
    ) -> Result<
        ironleaf_integration::fractional_survival::PreparedResourceHarvest<'a>,
        FractionalError,
    > {
        self.owner.prepare_resource_harvest(progress, intent)
    }
    pub fn prepare_delayed_resource_harvest<'a>(
        &'a mut self,
        progress: &'a mut ironleaf_integration::mining_progress::MiningProgress,
        intent: ironleaf_integration::mining_harvest::HarvestIntent,
    ) -> Result<
        ironleaf_integration::fractional_survival::PreparedResourceHarvest<'a>,
        FractionalError,
    > {
        self.owner
            .prepare_delayed_resource_harvest(progress, intent)
    }
    pub fn prepare_instant_resource_harvest<'a>(
        &'a mut self,
        progress: &'a mut ironleaf_integration::mining_progress::MiningProgress,
        intent: ironleaf_integration::mining_harvest::HarvestIntent,
    ) -> Result<
        ironleaf_integration::fractional_survival::PreparedResourceHarvest<'a>,
        FractionalError,
    > {
        self.owner
            .prepare_instant_resource_harvest(progress, intent)
    }
    /// Capture this owner's actor/menu/ground revisions for a resource pickup.
    /// Packet data cannot substitute an actor handle or supply clock credit.
    pub fn pickup_intent(
        &self,
        id: u64,
    ) -> Result<ironleaf_integration::ground_pickup::PickupIntent, FractionalError> {
        self.owner.pickup_intent(id)
    }
    /// Stage the existing reach, delay, storage and ledger transaction together.
    /// Admit every required output before commit; dropping it publishes nothing.
    pub fn prepare_resource_pickup(
        &mut self,
        intent: ironleaf_integration::ground_pickup::PickupIntent,
    ) -> Result<
        ironleaf_integration::fractional_survival::PreparedResourcePickup<'_>,
        FractionalError,
    > {
        self.owner.prepare_resource_pickup(intent)
    }
    pub fn prepare_resource_pickup_with_mining<'a>(
        &'a mut self,
        progress: &'a mut ironleaf_integration::mining_progress::MiningProgress,
        intent: ironleaf_integration::ground_pickup::PickupIntent,
    ) -> Result<
        ironleaf_integration::fractional_survival::PreparedResourcePickup<'a>,
        FractionalError,
    > {
        self.owner
            .prepare_resource_pickup_with_mining(progress, intent)
    }
    pub fn drop_intent(
        &self,
        source: ironleaf_sim::inventory::InventorySource,
        count: u32,
    ) -> Result<ironleaf_integration::fractional_survival::ResourceDropIntent, FractionalError>
    {
        self.owner.drop_intent(source, count)
    }
    /// Item extraction, ground admission and ledger conservation share one guard.
    pub fn prepare_resource_drop(
        &mut self,
        intent: ironleaf_integration::fractional_survival::ResourceDropIntent,
    ) -> Result<ironleaf_integration::fractional_survival::PreparedResourceDrop<'_>, FractionalError>
    {
        self.owner.prepare_resource_drop(intent)
    }
    pub fn prepare_resource_placement(
        &mut self,
        actor_revision: u64,
        world_revision: u64,
        p: BlockPos,
        expected: BlockState,
        slot: usize,
    ) -> Result<
        ironleaf_integration::fractional_survival::PreparedResourcePlacement<'_>,
        FractionalError,
    > {
        self.owner
            .prepare_resource_placement(actor_revision, world_revision, p, expected, slot)
    }
    pub fn restore_with_motion(
        parts: FractionalSessionParts,
        context: FlatContext,
        fill: BlockState,
        item: ItemId,
        profile: MotionProfile,
        trusted_tick: u64,
    ) -> Result<Self, FractionalError> {
        Ok(Self {
            owner: FractionalSurvival::restore_with_motion(
                parts,
                context,
                fill,
                item,
                profile,
                trusted_tick,
            )?,
        })
    }
    pub fn enable_motion(&mut self, profile: MotionProfile) -> Result<(), FractionalError> {
        self.owner.enable_motion(profile)
    }
    pub fn motion_snapshot(&self) -> Option<MotionSnapshot> {
        self.owner.motion_snapshot()
    }
    pub fn motion_profile(&self) -> Option<MotionProfile> {
        self.owner.motion_profile()
    }
    pub fn motion_tick(&self) -> Option<u64> {
        self.owner.motion_tick()
    }
    pub fn prepare_motion_controls(
        &mut self,
        controls: GroundControls,
    ) -> Result<PreparedMotionChange<'_>, FractionalError> {
        self.owner.prepare_motion_controls(controls)
    }
    pub fn prepare_motion_step(
        &mut self,
        expected_actor: u64,
        expected_world: u64,
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
    ) -> Result<PreparedSurvivalMotion<'_>, FractionalError> {
        self.owner.prepare_motion_step(
            expected_actor,
            expected_world,
            next_tick,
            horizontal,
            maximum_queries,
        )
    }
    pub fn prepare_ordered_motion_step(
        &mut self,
        expected_actor: u64,
        expected_world: u64,
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
        controls: GroundControls,
    ) -> Result<PreparedSurvivalMotion<'_>, FractionalError> {
        self.owner.prepare_ordered_motion_step(
            expected_actor,
            expected_world,
            next_tick,
            horizontal,
            maximum_queries,
            controls,
        )
    }
    pub fn prepare_motion_step_with_mining<'a>(
        &'a mut self,
        progress: &'a mut ironleaf_integration::mining_progress::MiningProgress,
        revisions: (u64, u64),
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
        controls: Option<GroundControls>,
    ) -> Result<PreparedSurvivalMiningMotion<'a>, FractionalError> {
        self.owner.prepare_motion_step_with_mining(
            progress,
            revisions,
            next_tick,
            horizontal,
            maximum_queries,
            controls,
        )
    }
    #[allow(clippy::result_large_err)]
    pub fn into_motion_session_parts(
        self,
    ) -> Result<FractionalSessionParts, FractionalRetirementFailure> {
        self.owner.into_motion_session_parts()
    }
    pub fn restore(
        parts: (ChunkEditor, ActorState, InventorySession),
        context: FlatContext,
        fill: BlockState,
        item: ItemId,
    ) -> Result<Self, FractionalError> {
        Ok(Self {
            owner: FractionalSurvival::restore(parts.0, parts.1, parts.2, context, fill, item)?,
        })
    }
    #[allow(clippy::result_large_err)]
    pub fn into_session_parts(
        self,
    ) -> Result<(ChunkEditor, ActorState, InventorySession), FractionalRetirementFailure> {
        self.owner.into_session_parts()
    }
    #[allow(clippy::result_large_err)]
    pub fn into_world_editor(mut self) -> Result<ChunkEditor, Self> {
        match self.owner.into_world_editor() {
            Ok(editor) => Ok(editor),
            Err(owner) => {
                self.owner = owner;
                Err(self)
            }
        }
    }
    /// Consumes the original world initializer's staged pair and caller assertions.
    /// These opaque state/item rules do not establish lawful Java registry inputs.
    pub fn new(
        world_output: (ChunkEditor, ActorState),
        context: FlatContext,
        fill: BlockState,
        item: ItemId,
    ) -> Result<Self, FractionalError> {
        let (editor, actor) = world_output;
        Ok(Self {
            owner: FractionalSurvival::new(editor, actor, context, fill, item)?,
        })
    }

    /// Opt in to crafting-input and offhand custody for a fresh staged player.
    pub fn new_player_custody(
        world_output: (ChunkEditor, ActorState),
        context: FlatContext,
        fill: BlockState,
        item: ItemId,
    ) -> Result<Self, FractionalError> {
        let (editor, actor) = world_output;
        Ok(Self {
            owner: FractionalSurvival::new_player_custody(editor, actor, context, fill, item)?,
        })
    }

    pub fn with_policy(
        self,
        policy: ironleaf_session_policy::SessionPolicy,
    ) -> Result<Self, FractionalError> {
        Ok(Self {
            owner: self.owner.with_policy(policy)?,
        })
    }
    pub fn policy(&self) -> ironleaf_session_policy::SessionPolicy {
        self.owner.policy()
    }
    pub fn editor(&self) -> &ChunkEditor {
        self.owner.editor()
    }
    pub fn context(&self) -> FlatContext {
        self.owner.context()
    }
    pub fn actor(&self) -> Result<ActorView<'_>, ActorError> {
        self.owner.actor()
    }
    pub fn cursor(&self) -> Option<Stack> {
        self.owner.cursor()
    }
    pub fn inventory_layout(&self) -> InventoryLayout {
        self.owner.inventory_layout()
    }
    pub fn inventory_session_revision(&self) -> u64 {
        self.owner.inventory_session_revision()
    }
    pub fn prepare_inventory(
        &mut self,
        action: InventoryAction,
    ) -> Result<PreparedSurvivalInventory<'_>, FractionalError> {
        self.owner.prepare_inventory(action)
    }
    pub fn place_from_slot(
        &mut self,
        actor_revision: u64,
        world_revision: u64,
        p: BlockPos,
        expected: BlockState,
        slot: usize,
    ) -> Result<FractionalAction, FractionalFailure> {
        self.owner
            .place_from_slot(actor_revision, world_revision, p, expected, slot)
    }
    pub fn position(&self) -> [f64; 3] {
        self.owner.position()
    }
    pub fn fill_state(&self) -> BlockState {
        self.owner.fill_state()
    }
    pub fn starter_item(&self) -> ItemId {
        self.owner.starter_item()
    }
    pub fn accepted_actions(&self) -> u32 {
        self.owner.accepted_actions()
    }

    /// Trusted operator route only. The controller validates revisions, geometry,
    /// lifetime allowance and atomic inventory/world staging before publication.
    pub fn handle(&mut self, intent: OperatorIntent) -> Result<SliceOutcome, FractionalFailure> {
        match intent {
            OperatorIntent::Move {
                actor_revision,
                position,
            } => self
                .owner
                .move_to(actor_revision, position)
                .map(SliceOutcome::Moved),
            OperatorIntent::Place {
                actor_revision,
                world_revision,
                position,
                expected,
            } => self
                .owner
                .place(actor_revision, world_revision, position, expected)
                .map(SliceOutcome::Placed),
            OperatorIntent::Break {
                actor_revision,
                world_revision,
                position,
                expected,
            } => self
                .owner
                .break_block(actor_revision, world_revision, position, expected)
                .map(SliceOutcome::Broken),
        }
    }

    /// Parses exactly one bounded operator command before applying any effects.
    pub fn operator_input(&mut self, input: &[u8]) -> Result<SliceOutcome, SliceInputError> {
        let intent = parse_operator(input).map_err(SliceInputError::Parse)?;
        self.handle(intent).map_err(SliceInputError::Action)
    }

    /// Refuses every network input before decoding or touching the model. This
    /// route has no authentication consumer, activation toggle or promotion hook.
    pub fn network_input(&self, _input: &[u8]) -> Result<(), NetworkRefusal> {
        Err(NetworkRefusal::AuthenticationUnavailable)
    }
}

/// Single-line ASCII operator syntax (no batch, callbacks or allocating token queue):
/// `move actor_revision x y z`; `place|break actor_revision world_revision x y z state`.
/// Fractional coordinates must be finite; further physical rules belong to the owner.
pub fn parse_operator(input: &[u8]) -> Result<OperatorIntent, OperatorParseError> {
    if input.len() > MAXIMUM_OPERATOR_BYTES {
        return Err(OperatorParseError::InputLimit);
    }
    if input
        .iter()
        .any(|b| !b.is_ascii() || (b.is_ascii_control() && *b != b'\t'))
    {
        return Err(OperatorParseError::InvalidCommand);
    }
    let input = std::str::from_utf8(input).map_err(|_| OperatorParseError::InvalidCommand)?;
    let mut fields = input.split_ascii_whitespace();
    let command = fields.next().ok_or(OperatorParseError::InvalidCommand)?;
    let actor_revision = number(fields.next())?;
    let intent = match command {
        "move" => {
            let position: [f64; 3] = [
                number(fields.next())?,
                number(fields.next())?,
                number(fields.next())?,
            ];
            if position.iter().any(|value| !value.is_finite()) {
                return Err(OperatorParseError::NonFinite);
            }
            OperatorIntent::Move {
                actor_revision,
                position,
            }
        }
        "place" | "break" => {
            let world_revision = number(fields.next())?;
            let position = BlockPos {
                x: number(fields.next())?,
                y: number(fields.next())?,
                z: number(fields.next())?,
            };
            let expected = BlockState(number(fields.next())?);
            if command == "place" {
                OperatorIntent::Place {
                    actor_revision,
                    world_revision,
                    position,
                    expected,
                }
            } else {
                OperatorIntent::Break {
                    actor_revision,
                    world_revision,
                    position,
                    expected,
                }
            }
        }
        _ => return Err(OperatorParseError::InvalidCommand),
    };
    if fields.next().is_some() {
        return Err(OperatorParseError::InvalidCommand);
    }
    Ok(intent)
}

fn number<T: std::str::FromStr>(field: Option<&str>) -> Result<T, OperatorParseError> {
    field
        .ok_or(OperatorParseError::InvalidCommand)?
        .parse()
        .map_err(|_| OperatorParseError::InvalidNumber)
}
