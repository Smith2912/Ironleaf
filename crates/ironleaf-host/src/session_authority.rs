//! Original narrow preparation interface for the existing gameplay owner.
//! This interface grants neither authentication nor clock/output admission.
use crate::{
    motion_transaction as MT,
    slice::{NetworkRefusal, OperatorIntent, SliceHost, SliceOutcome},
};
use ironleaf_integration::{
    action_sequence as Seq,
    actors::{ActorError, ActorView},
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        self as F, ControlledAction, ControlledError, ControlledRequest, ControlledSnapshot,
        FractionalAction, FractionalError, FractionalFailure, PreparedControlledInventory,
        PreparedSurvivalInventory, PreparedSurvivalMiningMotion, PreparedSurvivalMotion,
    },
    ground_pickup as GP, mining_harvest as MH,
    mining_progress::{self as MP, MiningProgress, PreparedMiningChange},
    teleport_pending as TP,
};
use ironleaf_model::{BlockPos, BlockState};
use ironleaf_sim::{
    crafting::MatchedRecipe,
    ground_items::GroundItem,
    ground_locomotion::GroundControls,
    inventory::{InventoryAction, InventoryLayout, ItemId, Stack},
    player_motion::{MotionProfile, MotionSnapshot, PreparedMotionChange},
};

pub type OwnedSliceAuthority = SliceHost;
#[derive(Debug)]
pub enum AuthorityError {
    Actor(ActorError),
    Model(FractionalError),
    Controlled(ControlledError),
    Sequence(Seq::SequenceError),
    Action(FractionalFailure),
    Correction(MT::MotionTransactionError),
    Network(NetworkRefusal),
    Mode,
    Frozen,
    Identity,
    Policy,
    Source,
}
type AE = AuthorityError;
/// An operation guard borrows this authority until it is consumed or discarded.
/// Implementations expose no mutable host, replacement or snapshot-adoption API.
/// The driver alone owns time, framing, replay and complete output reservation.
pub trait SessionAuthority: core::fmt::Debug {
    /// Apply a controlled inventory operation through this authority and its
    /// peer. Implementers must preserve their admission and mutation checks.
    fn apply_controlled_peer_inventory(
        &mut self,
        peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
        input: ironleaf_integration::peer_inventory::ControlledPeerInput<'_>,
        context: ironleaf_integration::peer_inventory::ControlledPeerContext<'_>,
    ) -> Result<
        Result<
            ironleaf_integration::peer_inventory::ControlledPeerTransition,
            ironleaf_integration::peer_inventory::ControlledPeerError,
        >,
        AE,
    >;
    /// Apply a legacy inventory or drop operation through this authority.
    /// Implementers must preserve their admission and mutation checks.
    fn apply_legacy_peer_inventory(
        &mut self,
        peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
        visible: &mut ironleaf_integration::peer_inventory::VisibleItems,
        input: ironleaf_integration::peer_inventory::LegacyInventoryInput<'_>,
        wire: ironleaf_integration::peer_inventory::LegacyWireContext,
    ) -> Result<
        Result<
            ironleaf_integration::peer_inventory::LegacyInventoryTransition,
            ironleaf_integration::peer_inventory::LegacyPeerError,
        >,
        AE,
    >;
    fn region_table(&self) -> Option<(i32, BlockPos, &[Option<Stack>; 9])>;
    fn apply_region_table_open(
        &mut self,
        peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
        visible: &mut ironleaf_integration::peer_inventory::VisibleItems,
        target: BlockPos,
        wire: ironleaf_integration::peer_inventory::LegacyWireContext,
    ) -> Result<Result<i32, ironleaf_integration::peer_inventory::LegacyPeerError>, AE>;
    fn apply_region_table_close(
        &mut self,
        peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
        visible: &mut ironleaf_integration::peer_inventory::VisibleItems,
        wire: ironleaf_integration::peer_inventory::LegacyWireContext,
    ) -> Result<
        Result<
            ironleaf_integration::peer_inventory::LegacyInventoryTransition,
            ironleaf_integration::peer_inventory::LegacyPeerError,
        >,
        AE,
    >;
    fn end_controlled_connection(&mut self) -> Result<(), AE>;
    /// Called only when the host has checked the complete bounded connection
    /// is closed. The default preserves existing terminal-release behavior.
    /// A future override must not export or retain this type-bound proof; it
    /// does not identify an instance or qualify any checkpoint.
    fn end_on_closed_release(
        &mut self,
        _proof: crate::diagnostic_connection::ClosedReleaseProof<'_, Self>,
    ) -> Result<(), AE>
    where
        Self: Sized,
    {
        self.end_controlled_connection()
    }
    /// Existing ground/legacy controller only. Borrowed controlled residents
    /// refuse this route; it is not a mutable-host accessor.
    fn legacy_intent(&mut self, intent: OperatorIntent) -> Result<SliceOutcome, AE>;
    fn borrow_controlled_snapshot(&self) -> Result<ControlledSnapshot<'_>, AE>;
    fn controlled_request(&self) -> Result<ControlledRequest, AE>;
    fn controlled_recipe_preview(&self) -> Result<Option<MatchedRecipe>, AE>;
    fn prepare_controlled_inventory(
        &mut self,
        request: ControlledRequest,
        action: ControlledAction,
    ) -> Result<PreparedControlledInventory<'_>, AE>;
    fn controlled_mining_progress(&self) -> Result<MiningProgress, AE>;
    fn prepare_controlled_start<'a>(
        &'a self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, AE>;
    fn prepare_controlled_pending_finish<'a>(
        &'a self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, AE>;
    fn prepare_controlled_cancel<'a>(
        &'a self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, AE>;
    fn prepare_controlled_harvest<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        request: ControlledRequest,
        sequence: Option<i32>,
        target: BlockPos,
    ) -> Result<PreparedControlledInventory<'a>, AE>;
    fn prepare_controlled_pickup<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        request: ControlledRequest,
        id: u64,
    ) -> Result<PreparedControlledInventory<'a>, AE>;
    fn prepare_controlled_placement<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        request: ControlledRequest,
        sequence: i32,
        support: BlockPos,
        face: u8,
        offhand: bool,
    ) -> Result<PreparedControlledInventory<'a>, AE>;
    fn resource_config(&self) -> Option<F::ResourceModeConfig>;
    fn ground_items(&self) -> Result<&[GroundItem], AE>;
    fn prepare_mining_start<'a>(
        &'a mut self,
        progress: &'a mut MP::MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<MP::PreparedMiningChange<'a>, AE>;
    fn prepare_mining_cancel<'a>(
        &'a mut self,
        progress: &'a mut MP::MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<MP::PreparedMiningChange<'a>, AE>;
    fn harvest_intent(&self, sequence: i32, target: BlockPos) -> Result<MH::HarvestIntent, AE>;
    fn prepare_pending_mining_finish<'a>(
        &'a mut self,
        progress: &'a mut MP::MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<MP::PreparedMiningChange<'a>, AE>;
    fn prepare_resource_harvest<'a>(
        &'a mut self,
        progress: &'a mut MP::MiningProgress,
        intent: MH::HarvestIntent,
    ) -> Result<F::PreparedResourceHarvest<'a>, AE>;
    fn prepare_delayed_resource_harvest<'a>(
        &'a mut self,
        progress: &'a mut MP::MiningProgress,
        intent: MH::HarvestIntent,
    ) -> Result<F::PreparedResourceHarvest<'a>, AE>;
    fn prepare_instant_resource_harvest<'a>(
        &'a mut self,
        progress: &'a mut MP::MiningProgress,
        intent: MH::HarvestIntent,
    ) -> Result<F::PreparedResourceHarvest<'a>, AE>;
    fn pickup_intent(&self, id: u64) -> Result<GP::PickupIntent, AE>;
    fn prepare_resource_pickup(
        &mut self,
        intent: GP::PickupIntent,
    ) -> Result<F::PreparedResourcePickup<'_>, AE>;
    fn prepare_resource_pickup_with_mining<'a>(
        &'a mut self,
        progress: &'a mut MP::MiningProgress,
        intent: GP::PickupIntent,
    ) -> Result<F::PreparedResourcePickup<'a>, AE>;
    fn drop_intent(
        &self,
        source: ironleaf_sim::inventory::InventorySource,
        count: u32,
    ) -> Result<F::ResourceDropIntent, AE>;
    fn prepare_resource_drop(
        &mut self,
        intent: F::ResourceDropIntent,
    ) -> Result<F::PreparedResourceDrop<'_>, AE>;
    fn prepare_resource_placement(
        &mut self,
        actor_revision: u64,
        world_revision: u64,
        p: BlockPos,
        expected: BlockState,
        slot: usize,
    ) -> Result<F::PreparedResourcePlacement<'_>, AE>;
    fn motion_snapshot(&self) -> Option<MotionSnapshot>;
    fn motion_profile(&self) -> Option<MotionProfile>;
    fn motion_tick(&self) -> Option<u64>;
    fn prepare_motion_controls(
        &mut self,
        controls: GroundControls,
    ) -> Result<PreparedMotionChange<'_>, AE>;
    fn prepare_motion_step(
        &mut self,
        expected_actor: u64,
        expected_world: u64,
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
    ) -> Result<PreparedSurvivalMotion<'_>, AE>;
    fn prepare_ordered_motion_step(
        &mut self,
        expected_actor: u64,
        expected_world: u64,
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
        controls: GroundControls,
    ) -> Result<PreparedSurvivalMotion<'_>, AE>;
    fn prepare_motion_step_with_mining<'a>(
        &'a mut self,
        progress: &'a mut MP::MiningProgress,
        revisions: (u64, u64),
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
        controls: Option<GroundControls>,
    ) -> Result<PreparedSurvivalMiningMotion<'a>, AE>;
    fn policy(&self) -> ironleaf_session_policy::SessionPolicy;
    fn editor(&self) -> &ChunkEditor;
    fn context(&self) -> FlatContext;
    fn actor(&self) -> Result<ActorView<'_>, AE>;
    fn cursor(&self) -> Option<Stack>;
    fn inventory_layout(&self) -> InventoryLayout;
    fn inventory_session_revision(&self) -> u64;
    fn prepare_inventory(
        &mut self,
        action: InventoryAction,
    ) -> Result<PreparedSurvivalInventory<'_>, AE>;
    fn place_from_slot(
        &mut self,
        actor_revision: u64,
        world_revision: u64,
        p: BlockPos,
        expected: BlockState,
        slot: usize,
    ) -> Result<FractionalAction, AE>;
    fn position(&self) -> [f64; 3];
    fn fill_state(&self) -> BlockState;
    fn starter_item(&self) -> ItemId;
    fn network_input(&self, _input: &[u8]) -> Result<(), AE>;
    fn check_mutation(&self) -> Result<(), AE>;
    fn prepare_current_correction<'op>(
        &'op self,
        pending: &'op mut TP::TeleportPending,
        rotation: [f32; 2],
        intent: MT::CurrentCorrection,
    ) -> Result<MT::PreparedCurrentCorrection<'op>, AE>;
    fn prepare_motion_ack<'op>(
        &'op self,
        pending: &'op mut TP::TeleportPending,
        value: ironleaf_java::teleport::TeleportAccept,
    ) -> Result<MT::PreparedMotionAck<'op>, AE>;
    fn prepare_controlled_start_in_motion<'op>(
        &'op self,
        progress: &'op mut MP::MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<MP::PreparedMiningChange<'op>, AE>;
    fn prepare_controlled_motion_step_with_mining<'op>(
        &'op mut self,
        progress: &'op mut MP::MiningProgress,
        revisions: (u64, u64),
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
        controls: Option<GroundControls>,
    ) -> Result<F::PreparedSurvivalMiningMotion<'op>, AE>;
    fn shift_streaming_window(
        &mut self,
        new_center: ironleaf_model::ChunkPos,
        leaving: &[ironleaf_model::ChunkPos],
        entering: Vec<ironleaf_world::ChunkSnapshot>,
    ) -> Result<(), AE>;
}

impl SessionAuthority for SliceHost {
    fn apply_controlled_peer_inventory(
        &mut self,
        peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
        input: ironleaf_integration::peer_inventory::ControlledPeerInput<'_>,
        context: ironleaf_integration::peer_inventory::ControlledPeerContext<'_>,
    ) -> Result<
        Result<
            ironleaf_integration::peer_inventory::ControlledPeerTransition,
            ironleaf_integration::peer_inventory::ControlledPeerError,
        >,
        AE,
    > {
        self.check_mutation()?;
        Ok(SliceHost::apply_controlled_peer_inventory(
            self, peer, input, context,
        ))
    }
    fn apply_legacy_peer_inventory(
        &mut self,
        peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
        visible: &mut ironleaf_integration::peer_inventory::VisibleItems,
        input: ironleaf_integration::peer_inventory::LegacyInventoryInput<'_>,
        wire: ironleaf_integration::peer_inventory::LegacyWireContext,
    ) -> Result<
        Result<
            ironleaf_integration::peer_inventory::LegacyInventoryTransition,
            ironleaf_integration::peer_inventory::LegacyPeerError,
        >,
        AE,
    > {
        self.check_mutation()?;
        Ok(SliceHost::apply_legacy_peer_inventory(
            self, peer, visible, input, wire,
        ))
    }
    fn region_table(&self) -> Option<(i32, BlockPos, &[Option<Stack>; 9])> {
        SliceHost::region_table(self)
    }
    fn apply_region_table_open(
        &mut self,
        peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
        visible: &mut ironleaf_integration::peer_inventory::VisibleItems,
        target: BlockPos,
        wire: ironleaf_integration::peer_inventory::LegacyWireContext,
    ) -> Result<Result<i32, ironleaf_integration::peer_inventory::LegacyPeerError>, AE> {
        self.check_mutation()?;
        Ok(SliceHost::apply_region_table_open(
            self, peer, visible, target, wire,
        ))
    }
    fn apply_region_table_close(
        &mut self,
        peer: &mut ironleaf_integration::peer_inventory::HostPeerProtocol,
        visible: &mut ironleaf_integration::peer_inventory::VisibleItems,
        wire: ironleaf_integration::peer_inventory::LegacyWireContext,
    ) -> Result<
        Result<
            ironleaf_integration::peer_inventory::LegacyInventoryTransition,
            ironleaf_integration::peer_inventory::LegacyPeerError,
        >,
        AE,
    > {
        self.check_mutation()?;
        Ok(SliceHost::apply_region_table_close(
            self, peer, visible, wire,
        ))
    }
    fn end_controlled_connection(&mut self) -> Result<(), AE> {
        Ok(())
    }
    fn legacy_intent(&mut self, intent: OperatorIntent) -> Result<SliceOutcome, AE> {
        self.check_mutation()?;
        SliceHost::handle(self, intent).map_err(AE::Action)
    }
    fn borrow_controlled_snapshot(&self) -> Result<ControlledSnapshot<'_>, AE> {
        self.check_mutation()?;
        SliceHost::borrow_controlled_snapshot(self).map_err(AE::Controlled)
    }
    fn controlled_request(&self) -> Result<ControlledRequest, AE> {
        self.check_mutation()?;
        SliceHost::controlled_request(self).map_err(AE::Controlled)
    }
    fn controlled_recipe_preview(&self) -> Result<Option<MatchedRecipe>, AE> {
        self.check_mutation()?;
        SliceHost::controlled_recipe_preview(self).map_err(AE::Controlled)
    }
    fn prepare_controlled_inventory(
        &mut self,
        request: ControlledRequest,
        action: ControlledAction,
    ) -> Result<PreparedControlledInventory<'_>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_controlled_inventory(self, request, action).map_err(AE::Controlled)
    }
    fn controlled_mining_progress(&self) -> Result<MiningProgress, AE> {
        self.check_mutation()?;
        SliceHost::controlled_mining_progress(self).map_err(AE::Controlled)
    }
    fn prepare_controlled_start<'a>(
        &'a self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_controlled_start(self, progress, sequence, target)
            .map_err(AE::Controlled)
    }
    fn prepare_controlled_pending_finish<'a>(
        &'a self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_controlled_pending_finish(self, progress, sequence, target)
            .map_err(AE::Controlled)
    }
    fn prepare_controlled_cancel<'a>(
        &'a self,
        progress: &'a mut MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<PreparedMiningChange<'a>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_controlled_cancel(self, progress, sequence, target)
            .map_err(AE::Controlled)
    }
    fn prepare_controlled_harvest<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        request: ControlledRequest,
        sequence: Option<i32>,
        target: BlockPos,
    ) -> Result<PreparedControlledInventory<'a>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_controlled_harvest(self, progress, request, sequence, target)
            .map_err(AE::Controlled)
    }
    fn prepare_controlled_pickup<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        request: ControlledRequest,
        id: u64,
    ) -> Result<PreparedControlledInventory<'a>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_controlled_pickup(self, progress, request, id).map_err(AE::Controlled)
    }
    fn prepare_controlled_placement<'a>(
        &'a mut self,
        progress: &'a mut MiningProgress,
        request: ControlledRequest,
        sequence: i32,
        support: BlockPos,
        face: u8,
        offhand: bool,
    ) -> Result<PreparedControlledInventory<'a>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_controlled_placement(
            self, progress, request, sequence, support, face, offhand,
        )
        .map_err(AE::Controlled)
    }
    fn resource_config(&self) -> Option<F::ResourceModeConfig> {
        SliceHost::resource_config(self)
    }
    fn ground_items(&self) -> Result<&[GroundItem], AE> {
        Ok(SliceHost::ground_items(self))
    }
    fn prepare_mining_start<'a>(
        &'a mut self,
        progress: &'a mut MP::MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<MP::PreparedMiningChange<'a>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_mining_start(self, progress, sequence, target).map_err(AE::Model)
    }
    fn prepare_mining_cancel<'a>(
        &'a mut self,
        progress: &'a mut MP::MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<MP::PreparedMiningChange<'a>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_mining_cancel(self, progress, sequence, target).map_err(AE::Sequence)
    }
    fn harvest_intent(&self, sequence: i32, target: BlockPos) -> Result<MH::HarvestIntent, AE> {
        self.check_mutation()?;
        SliceHost::harvest_intent(self, sequence, target).map_err(AE::Model)
    }
    fn prepare_pending_mining_finish<'a>(
        &'a mut self,
        progress: &'a mut MP::MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<MP::PreparedMiningChange<'a>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_pending_mining_finish(self, progress, sequence, target)
            .map_err(AE::Model)
    }
    fn prepare_resource_harvest<'a>(
        &'a mut self,
        progress: &'a mut MP::MiningProgress,
        intent: MH::HarvestIntent,
    ) -> Result<F::PreparedResourceHarvest<'a>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_resource_harvest(self, progress, intent).map_err(AE::Model)
    }
    fn prepare_delayed_resource_harvest<'a>(
        &'a mut self,
        progress: &'a mut MP::MiningProgress,
        intent: MH::HarvestIntent,
    ) -> Result<F::PreparedResourceHarvest<'a>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_delayed_resource_harvest(self, progress, intent).map_err(AE::Model)
    }
    fn prepare_instant_resource_harvest<'a>(
        &'a mut self,
        progress: &'a mut MP::MiningProgress,
        intent: MH::HarvestIntent,
    ) -> Result<F::PreparedResourceHarvest<'a>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_instant_resource_harvest(self, progress, intent).map_err(AE::Model)
    }
    fn pickup_intent(&self, id: u64) -> Result<GP::PickupIntent, AE> {
        self.check_mutation()?;
        SliceHost::pickup_intent(self, id).map_err(AE::Model)
    }
    fn prepare_resource_pickup(
        &mut self,
        intent: GP::PickupIntent,
    ) -> Result<F::PreparedResourcePickup<'_>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_resource_pickup(self, intent).map_err(AE::Model)
    }
    fn prepare_resource_pickup_with_mining<'a>(
        &'a mut self,
        progress: &'a mut MP::MiningProgress,
        intent: GP::PickupIntent,
    ) -> Result<F::PreparedResourcePickup<'a>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_resource_pickup_with_mining(self, progress, intent).map_err(AE::Model)
    }
    fn drop_intent(
        &self,
        source: ironleaf_sim::inventory::InventorySource,
        count: u32,
    ) -> Result<F::ResourceDropIntent, AE> {
        self.check_mutation()?;
        SliceHost::drop_intent(self, source, count).map_err(AE::Model)
    }
    fn prepare_resource_drop(
        &mut self,
        intent: F::ResourceDropIntent,
    ) -> Result<F::PreparedResourceDrop<'_>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_resource_drop(self, intent).map_err(AE::Model)
    }
    fn prepare_resource_placement(
        &mut self,
        actor_revision: u64,
        world_revision: u64,
        p: BlockPos,
        expected: BlockState,
        slot: usize,
    ) -> Result<F::PreparedResourcePlacement<'_>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_resource_placement(
            self,
            actor_revision,
            world_revision,
            p,
            expected,
            slot,
        )
        .map_err(AE::Model)
    }
    fn motion_snapshot(&self) -> Option<MotionSnapshot> {
        SliceHost::motion_snapshot(self)
    }
    fn motion_profile(&self) -> Option<MotionProfile> {
        SliceHost::motion_profile(self)
    }
    fn motion_tick(&self) -> Option<u64> {
        SliceHost::motion_tick(self)
    }
    fn prepare_motion_controls(
        &mut self,
        controls: GroundControls,
    ) -> Result<PreparedMotionChange<'_>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_motion_controls(self, controls).map_err(AE::Model)
    }
    fn prepare_motion_step(
        &mut self,
        expected_actor: u64,
        expected_world: u64,
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
    ) -> Result<PreparedSurvivalMotion<'_>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_motion_step(
            self,
            expected_actor,
            expected_world,
            next_tick,
            horizontal,
            maximum_queries,
        )
        .map_err(AE::Model)
    }
    fn prepare_ordered_motion_step(
        &mut self,
        expected_actor: u64,
        expected_world: u64,
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
        controls: GroundControls,
    ) -> Result<PreparedSurvivalMotion<'_>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_ordered_motion_step(
            self,
            expected_actor,
            expected_world,
            next_tick,
            horizontal,
            maximum_queries,
            controls,
        )
        .map_err(AE::Model)
    }
    fn prepare_motion_step_with_mining<'a>(
        &'a mut self,
        progress: &'a mut MP::MiningProgress,
        revisions: (u64, u64),
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
        controls: Option<GroundControls>,
    ) -> Result<PreparedSurvivalMiningMotion<'a>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_motion_step_with_mining(
            self,
            progress,
            revisions,
            next_tick,
            horizontal,
            maximum_queries,
            controls,
        )
        .map_err(AE::Model)
    }
    fn policy(&self) -> ironleaf_session_policy::SessionPolicy {
        SliceHost::policy(self)
    }
    fn editor(&self) -> &ChunkEditor {
        SliceHost::editor(self)
    }
    fn context(&self) -> FlatContext {
        SliceHost::context(self)
    }
    fn actor(&self) -> Result<ActorView<'_>, AE> {
        SliceHost::actor(self).map_err(AE::Actor)
    }
    fn cursor(&self) -> Option<Stack> {
        SliceHost::cursor(self)
    }
    fn inventory_layout(&self) -> InventoryLayout {
        SliceHost::inventory_layout(self)
    }
    fn inventory_session_revision(&self) -> u64 {
        SliceHost::inventory_session_revision(self)
    }
    fn prepare_inventory(
        &mut self,
        action: InventoryAction,
    ) -> Result<PreparedSurvivalInventory<'_>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_inventory(self, action).map_err(AE::Model)
    }
    fn place_from_slot(
        &mut self,
        actor_revision: u64,
        world_revision: u64,
        p: BlockPos,
        expected: BlockState,
        slot: usize,
    ) -> Result<FractionalAction, AE> {
        self.check_mutation()?;
        SliceHost::place_from_slot(self, actor_revision, world_revision, p, expected, slot)
            .map_err(AE::Action)
    }
    fn position(&self) -> [f64; 3] {
        SliceHost::position(self)
    }
    fn fill_state(&self) -> BlockState {
        SliceHost::fill_state(self)
    }
    fn starter_item(&self) -> ItemId {
        SliceHost::starter_item(self)
    }
    fn network_input(&self, _input: &[u8]) -> Result<(), AE> {
        SliceHost::network_input(self, _input).map_err(AE::Network)
    }
    fn check_mutation(&self) -> Result<(), AE> {
        SliceHost::actor(self).map(|_| ()).map_err(AE::Actor)
    }
    fn prepare_current_correction<'op>(
        &'op self,
        pending: &'op mut TP::TeleportPending,
        rotation: [f32; 2],
        intent: MT::CurrentCorrection,
    ) -> Result<MT::PreparedCurrentCorrection<'op>, AE> {
        self.check_mutation()?;
        MT::prepare_current_correction(self, pending, rotation, intent).map_err(AE::Correction)
    }
    fn prepare_motion_ack<'op>(
        &'op self,
        pending: &'op mut TP::TeleportPending,
        value: ironleaf_java::teleport::TeleportAccept,
    ) -> Result<MT::PreparedMotionAck<'op>, AE> {
        self.check_mutation()?;
        MT::prepare_motion_ack(self, pending, value).map_err(AE::Correction)
    }
    fn prepare_controlled_start_in_motion<'op>(
        &'op self,
        progress: &'op mut MP::MiningProgress,
        sequence: i32,
        target: BlockPos,
    ) -> Result<MP::PreparedMiningChange<'op>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_controlled_start_in_motion(self, progress, sequence, target)
            .map_err(AE::Controlled)
    }
    fn prepare_controlled_motion_step_with_mining<'op>(
        &'op mut self,
        progress: &'op mut MP::MiningProgress,
        revisions: (u64, u64),
        next_tick: u64,
        horizontal: [f64; 2],
        maximum_queries: usize,
        controls: Option<GroundControls>,
    ) -> Result<F::PreparedSurvivalMiningMotion<'op>, AE> {
        self.check_mutation()?;
        SliceHost::prepare_controlled_motion_step_with_mining(
            self,
            progress,
            revisions,
            next_tick,
            horizontal,
            maximum_queries,
            controls,
        )
        .map_err(AE::Controlled)
    }
    fn shift_streaming_window(
        &mut self,
        new_center: ironleaf_model::ChunkPos,
        leaving: &[ironleaf_model::ChunkPos],
        entering: Vec<ironleaf_world::ChunkSnapshot>,
    ) -> Result<(), AE> {
        self.check_mutation()?;
        SliceHost::shift_streaming_window(self, new_center, leaving, entering).map_err(AE::Model)
    }
}
