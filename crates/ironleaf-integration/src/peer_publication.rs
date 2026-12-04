//! Finite encoded publication plans for the in-progress peer owner.
//!
//! These plans do not reserve a peer, authorize an action, commit a model or
//! frame or deliver output.
use ironleaf_java::{
    gameplay::{self, ClientboundGameplay, GameplayError, GameplayLimits},
    gameplay_inventory::{
        self, ContainerContent, ContainerContentEnvelope, ContainerSlot, InventoryCodecError,
        InventoryLimits, InventoryPayload, InventoryStack,
    },
    item_entities::{self, EntityCodecError, ItemEntityPacket},
    menu_lifecycle::{self, CloseContainer, MenuLifecycleError, MenuLifecycleLimits, OpenScreen},
    teleport::{self, TeleportCorrection, TeleportError, TeleportLimits, TeleportState},
};

pub(crate) const MAX_PACKETS: usize = 8;
const MAX_PAYLOAD: usize = 512;

#[derive(Debug)]
pub enum PlanError {
    Inventory(InventoryCodecError),
    Gameplay(GameplayError),
    Entity(EntityCodecError),
    Teleport(TeleportError),
    PayloadLimit,
    PacketLimit,
    InvalidCombination,
    Menu(MenuLifecycleError),
    InvalidMenuDeclaration,
    RecoveryMismatch,
}

/// Packet ID and payload, not a transport frame.
#[derive(Debug, Clone, Copy)]
pub struct EncodedPacket {
    pub id: i32,
    bytes: [u8; MAX_PAYLOAD],
    length: usize,
}
impl EncodedPacket {
    pub(crate) const EMPTY: Self = Self {
        id: 0,
        bytes: [0; MAX_PAYLOAD],
        length: 0,
    };
    pub fn id(&self) -> i32 {
        self.id
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    // No raw constructor crosses this module boundary.
    fn encoded(id: i32, bytes: &[u8]) -> Result<Self, PlanError> {
        if bytes.len() > MAX_PAYLOAD {
            return Err(PlanError::PayloadLimit);
        }
        let mut packet = Self { id, ..Self::EMPTY };
        packet.bytes[..bytes.len()].copy_from_slice(bytes);
        packet.length = bytes.len();
        Ok(packet)
    }
    fn inventory(value: &InventoryPayload, limits: InventoryLimits) -> Result<Self, PlanError> {
        let encoded = gameplay_inventory::encode_inventory_payload(value, limits)
            .map_err(PlanError::Inventory)?;
        Self::encoded(value.id(), &encoded)
    }
    fn gameplay(value: ClientboundGameplay, limits: GameplayLimits) -> Result<Self, PlanError> {
        let encoded = gameplay::encode_clientbound(&value, limits).map_err(PlanError::Gameplay)?;
        Self::encoded(value.id(), encoded.as_bytes())
    }
    fn entity(value: ItemEntityPacket) -> Result<Self, PlanError> {
        let encoded = item_entities::encode(value, 128).map_err(PlanError::Entity)?;
        Self::encoded(value.id(), &encoded)
    }
    fn correction(
        id: i32,
        position: [f64; 3],
        rotation: [f32; 2],
        velocity: [f64; 3],
    ) -> Result<Self, PlanError> {
        let encoded = teleport::encode_correction(
            TeleportCorrection {
                id,
                state: TeleportState {
                    position,
                    delta: velocity,
                    yaw: rotation[0],
                    pitch: rotation[1],
                },
                flags: 0,
            },
            TeleportLimits {
                maximum_payload_bytes: 80,
            },
        )
        .map_err(PlanError::Teleport)?;
        Self::encoded(teleport::CORRECTION_ID, encoded.as_bytes())
    }
}

/// Server-derived finite projections; these types themselves grant no authority.
#[derive(Debug, Clone, Copy)]
pub struct BlockProjection {
    pub packed_position: i64,
    pub state_id: i32,
}
#[derive(Clone, Copy)]
pub struct SpawnProjection {
    pub id: i32,
    pub uuid: [u8; 16],
    pub position: [f64; 3],
    pub stack: InventoryStack,
}
#[derive(Clone, Copy)]
pub(crate) struct CorrectionProjection {
    pub id: i32,
    pub position: [f64; 3],
    pub rotation: [f32; 2],
    pub velocity: [f64; 3],
}
/// The pickup path cannot synthesize a new item or omit its ground change.
pub enum PickupGround {
    Remaining { id: i32, stack: InventoryStack },
    Collected { id: i32, collector: i32, amount: u8 },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuWireDeclaration {
    open_clientbound: i32,
    close_clientbound: i32,
    close_serverbound: i32,
    table_menu_type: i32,
}
impl MenuWireDeclaration {
    pub fn new(
        open_clientbound: i32,
        close_clientbound: i32,
        close_serverbound: i32,
        table_menu_type: i32,
    ) -> Result<Self, PlanError> {
        if open_clientbound < 0
            || close_clientbound < 0
            || close_serverbound < 0
            || table_menu_type < 0
            || open_clientbound == close_clientbound
            || [0x12, 0x49, 0x6b].contains(&open_clientbound)
            || [0x12, 0x49, 0x6b].contains(&close_clientbound)
            || [
                0, 0x0b, 0x12, 0x1e, 0x1f, 0x20, 0x21, 0x28, 0x29, 0x2a, 0x2c, 0x2e, 0x2f, 0x3b,
                0x3c, 0x3d, 0x40,
            ]
            .contains(&close_serverbound)
        {
            return Err(PlanError::InvalidMenuDeclaration);
        }
        Ok(Self {
            open_clientbound,
            close_clientbound,
            close_serverbound,
            table_menu_type,
        })
    }
    pub fn close_serverbound(self) -> i32 {
        self.close_serverbound
    }
    /// Encode before committing the staged recovery binding. The token is
    /// opaque and cannot publish or expose its packet bytes.
    pub fn prepare_recovery_open(
        self,
        publication: crate::controlled_menu_binding::ControlledMenuPublication,
    ) -> Result<RecoveryOpen, PlanError> {
        if publication.kind() != crate::survival_projection::ControlledMenuKind::Recovery {
            return Err(PlanError::RecoveryMismatch);
        }
        Ok(RecoveryOpen {
            packet: self.open(publication.container_id())?,
            publication,
        })
    }
    fn open(self, container_id: i32) -> Result<EncodedPacket, PlanError> {
        let bytes = menu_lifecycle::encode_open_screen(
            OpenScreen {
                container_id,
                menu_type_id: self.table_menu_type,
                literal_title: "Crafting",
            },
            MenuLifecycleLimits {
                maximum_payload_bytes: MAX_PAYLOAD,
            },
        )
        .map_err(PlanError::Menu)?;
        EncodedPacket::encoded(self.open_clientbound, &bytes)
    }
    fn close(self, container_id: i32) -> Result<EncodedPacket, PlanError> {
        let bytes = menu_lifecycle::encode_close_container(
            CloseContainer { container_id },
            MenuLifecycleLimits {
                maximum_payload_bytes: MAX_PAYLOAD,
            },
        )
        .map_err(PlanError::Menu)?;
        EncodedPacket::encoded(self.close_clientbound, &bytes)
    }
}

/// Owned encoded recovery opening; not a peer reservation or send capability.
#[must_use]
pub struct RecoveryOpen {
    packet: EncodedPacket,
    publication: crate::controlled_menu_binding::ControlledMenuPublication,
}

pub enum GroundDelta {
    None,
    Remaining { id: i32, stack: InventoryStack },
    Collected { id: i32, collector: i32, amount: u8 },
    Spawned(SpawnProjection),
}
/// Placement projections borrow content only until preparation returns; the
/// resulting packet guard owns its encoded data and does not borrow this input.
#[derive(Clone)]
pub enum PlacementInventory<'a> {
    Content(&'a ContainerContent),
    Slot(ContainerSlot),
}
/// Initial content uses the actual menu envelope for controlled owners.
pub(crate) enum InitialContent {
    Player(ContainerContent),
    Controlled(ContainerContentEnvelope),
}
/// Both branches are encoded before the caller selects the actual model outcome.
pub(crate) struct PlacementPlans {
    success: PacketPlan,
    refusal: PacketPlan,
}
impl PlacementPlans {
    pub(crate) fn replace_success(&mut self, plan: PacketPlan) {
        self.success = plan;
    }
    pub(crate) fn success(self) -> PacketPlan {
        self.success
    }
    pub(crate) fn refusal(self) -> PacketPlan {
        self.refusal
    }
}

/// A closed value returned only by a finite constructor; no queue admission.
pub(crate) struct PacketPlan {
    packets: [EncodedPacket; MAX_PACKETS],
    length: usize,
}
impl PacketPlan {
    pub(crate) fn with_correction(
        mut self,
        correction: Option<CorrectionProjection>,
    ) -> Result<Self, PlanError> {
        if let Some(correction) = correction {
            self.push(EncodedPacket::correction(
                correction.id,
                correction.position,
                correction.rotation,
                correction.velocity,
            )?)?;
        }
        Ok(self)
    }

    fn new() -> Self {
        Self {
            packets: [EncodedPacket::EMPTY; MAX_PACKETS],
            length: 0,
        }
    }
    fn push(&mut self, packet: EncodedPacket) -> Result<(), PlanError> {
        if self.length >= MAX_PACKETS {
            return Err(PlanError::PacketLimit);
        }
        self.packets[self.length] = packet;
        self.length += 1;
        Ok(())
    }
    pub(crate) fn packets(&self) -> &[EncodedPacket] {
        &self.packets[..self.length]
    }
    pub(crate) fn selected(slot: u8, limits: InventoryLimits) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        plan.push(EncodedPacket::inventory(
            &InventoryPayload::Selected(slot),
            limits,
        )?)?;
        Ok(plan)
    }
    pub(crate) fn correction(
        id: i32,
        position: [f64; 3],
        rotation: [f32; 2],
        velocity: [f64; 3],
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        plan.push(EncodedPacket::correction(id, position, rotation, velocity)?)?;
        Ok(plan)
    }
    pub(crate) fn acknowledgement(
        sequence: i32,
        limits: GameplayLimits,
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        plan.push(EncodedPacket::gameplay(
            ClientboundGameplay::Acknowledgement(sequence),
            limits,
        )?)?;
        Ok(plan)
    }
    pub(crate) fn block_update(
        packed_position: i64,
        state_id: i32,
        limits: GameplayLimits,
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        plan.push(EncodedPacket::gameplay(
            ClientboundGameplay::BlockUpdate {
                packed_position,
                state_id,
            },
            limits,
        )?)?;
        Ok(plan)
    }
    pub(crate) fn spawn_item(
        id: i32,
        uuid: [u8; 16],
        position: [f64; 3],
        stack: InventoryStack,
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        plan.push(EncodedPacket::entity(ItemEntityPacket::Bundle)?)?;
        plan.push(EncodedPacket::entity(ItemEntityPacket::Spawn {
            id,
            uuid,
            position,
        })?)?;
        plan.push(EncodedPacket::entity(ItemEntityPacket::Stack {
            id,
            stack,
        })?)?;
        plan.push(EncodedPacket::entity(ItemEntityPacket::Bundle)?)?;
        Ok(plan)
    }
    fn put_block(
        &mut self,
        block: BlockProjection,
        limits: GameplayLimits,
    ) -> Result<(), PlanError> {
        self.push(EncodedPacket::gameplay(
            ClientboundGameplay::BlockUpdate {
                packed_position: block.packed_position,
                state_id: block.state_id,
            },
            limits,
        )?)
    }
    fn put_inventory(
        &mut self,
        value: &PlacementInventory,
        limits: InventoryLimits,
    ) -> Result<(), PlanError> {
        let value = match value {
            PlacementInventory::Content(content) => InventoryPayload::Content((**content).clone()),
            PlacementInventory::Slot(slot) => InventoryPayload::Slot(*slot),
        };
        self.push(EncodedPacket::inventory(&value, limits)?)
    }
    fn put_controlled_content(
        &mut self,
        content: &ContainerContentEnvelope,
        limits: InventoryLimits,
    ) -> Result<(), PlanError> {
        let encoded = gameplay_inventory::encode_container_content(content, limits)
            .map_err(PlanError::Inventory)?;
        self.push(EncodedPacket::encoded(0x12, &encoded)?)
    }
    fn put_ground(&mut self, ground: GroundDelta) -> Result<(), PlanError> {
        match ground {
            GroundDelta::None => {}
            GroundDelta::Remaining { id, stack } => {
                self.push(EncodedPacket::entity(ItemEntityPacket::Stack {
                    id,
                    stack,
                })?)?
            }
            GroundDelta::Collected {
                id,
                collector,
                amount,
            } => {
                self.push(EncodedPacket::entity(ItemEntityPacket::Collect {
                    id,
                    collector,
                    amount,
                })?)?;
                self.push(EncodedPacket::entity(ItemEntityPacket::Remove { id })?)?;
            }
            GroundDelta::Spawned(item) => {
                self.push(EncodedPacket::entity(ItemEntityPacket::Spawn {
                    id: item.id,
                    uuid: item.uuid,
                    position: item.position,
                })?)?;
                self.push(EncodedPacket::entity(ItemEntityPacket::Stack {
                    id: item.id,
                    stack: item.stack,
                })?)?;
            }
        }
        Ok(())
    }
    /// An empty plan is a publication with drag-clearing semantics, not a dropped plan.
    pub(crate) fn motion_tick(
        ack: Option<i32>,
        correction: Option<CorrectionProjection>,
        limits: GameplayLimits,
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        if let Some(sequence) = ack {
            plan.push(EncodedPacket::gameplay(
                ClientboundGameplay::Acknowledgement(sequence),
                limits,
            )?)?;
        }
        if let Some(c) = correction {
            plan.push(EncodedPacket::correction(
                c.id, c.position, c.rotation, c.velocity,
            )?)?;
        }
        Ok(plan)
    }
    /// Check one typed inventory projection without publishing or exposing bytes.
    pub(crate) fn preflight_inventory(
        inventory: &PlacementInventory,
        limits: InventoryLimits,
    ) -> Result<(), PlanError> {
        let mut plan = Self::new();
        plan.put_inventory(inventory, limits)
    }
    /// Fully encode the actual staged success branch before model commit.
    pub(crate) fn placement_success(
        hit: Option<BlockProjection>,
        success: Option<BlockProjection>,
        inventory: &PlacementInventory,
        gl: GameplayLimits,
        il: InventoryLimits,
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        if let Some(block) = hit {
            plan.put_block(block, gl)?;
        }
        if let Some(block) = success {
            plan.put_block(block, gl)?;
        }
        plan.put_inventory(inventory, il)?;
        Ok(plan)
    }
    pub(crate) fn placement_alternatives(
        hit: Option<BlockProjection>,
        success: Option<BlockProjection>,
        actual: Option<BlockProjection>,
        success_inventory: PlacementInventory,
        current_inventory: PlacementInventory,
        gameplay_limits: GameplayLimits,
        inventory_limits: InventoryLimits,
    ) -> Result<PlacementPlans, PlanError> {
        fn branch(
            hit: Option<BlockProjection>,
            block: Option<BlockProjection>,
            inventory: &PlacementInventory,
            gl: GameplayLimits,
            il: InventoryLimits,
        ) -> Result<PacketPlan, PlanError> {
            let mut plan = PacketPlan::new();
            if let Some(block) = hit {
                plan.put_block(block, gl)?;
            }
            if let Some(block) = block {
                plan.put_block(block, gl)?;
            }
            plan.put_inventory(inventory, il)?;
            Ok(plan)
        }
        Ok(PlacementPlans {
            success: branch(
                hit,
                success,
                &success_inventory,
                gameplay_limits,
                inventory_limits,
            )?,
            refusal: branch(
                hit,
                actual,
                &current_inventory,
                gameplay_limits,
                inventory_limits,
            )?,
        })
    }
    /// Partial pickup: stack update; full pickup: collect then remove.
    pub(crate) fn pickup(
        inventory: &ContainerContent,
        ground: PickupGround,
        limits: InventoryLimits,
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        plan.push(EncodedPacket::entity(ItemEntityPacket::Bundle)?)?;
        plan.put_inventory(&PlacementInventory::Content(inventory), limits)?;
        match ground {
            PickupGround::Remaining { id, stack } => {
                plan.put_ground(GroundDelta::Remaining { id, stack })?
            }
            PickupGround::Collected {
                id,
                collector,
                amount,
            } => plan.put_ground(GroundDelta::Collected {
                id,
                collector,
                amount,
            })?,
        }
        plan.push(EncodedPacket::entity(ItemEntityPacket::Bundle)?)?;
        Ok(plan)
    }
    /// Same owned ground debit for a subscriber, without collector inventory.
    pub(crate) fn observed_pickup(ground: PickupGround) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        plan.push(EncodedPacket::entity(ItemEntityPacket::Bundle)?)?;
        match ground {
            PickupGround::Remaining { id, stack } => {
                plan.put_ground(GroundDelta::Remaining { id, stack })?
            }
            PickupGround::Collected {
                id,
                collector,
                amount,
            } => plan.put_ground(GroundDelta::Collected {
                id,
                collector,
                amount,
            })?,
        }
        plan.push(EncodedPacket::entity(ItemEntityPacket::Bundle)?)?;
        Ok(plan)
    }
    /// Bundles when either inventory (tool update) or a ground drop is emitted.
    pub(crate) fn harvest(
        block: BlockProjection,
        inventory: Option<&ContainerContent>,
        drop: Option<SpawnProjection>,
        gl: GameplayLimits,
        il: InventoryLimits,
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        let bundled = inventory.is_some() || drop.is_some();
        if bundled {
            plan.push(EncodedPacket::entity(ItemEntityPacket::Bundle)?)?;
        }
        plan.put_block(block, gl)?;
        if let Some(inventory) = inventory {
            plan.put_inventory(&PlacementInventory::Content(inventory), il)?;
        }
        if let Some(item) = drop {
            plan.put_ground(GroundDelta::Spawned(item))?;
        }
        if bundled {
            plan.push(EncodedPacket::entity(ItemEntityPacket::Bundle)?)?;
        }
        Ok(plan)
    }
    /// Observer publication has no access to the initiating player's inventory.
    pub(crate) fn observed_harvest(
        block: BlockProjection,
        drop: Option<SpawnProjection>,
        limits: GameplayLimits,
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        if drop.is_some() {
            plan.push(EncodedPacket::entity(ItemEntityPacket::Bundle)?)?;
        }
        plan.put_block(block, limits)?;
        if let Some(item) = drop {
            plan.put_ground(GroundDelta::Spawned(item))?;
            plan.push(EncodedPacket::entity(ItemEntityPacket::Bundle)?)?;
        }
        Ok(plan)
    }
    /// Positive voluntary drop keeps the existing inventory-before-bundle order.
    pub(crate) fn voluntary_drop(
        inventory: &ContainerContent,
        drop: Option<SpawnProjection>,
        il: InventoryLimits,
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        plan.put_inventory(&PlacementInventory::Content(inventory), il)?;
        if let Some(item) = drop {
            plan.push(EncodedPacket::entity(ItemEntityPacket::Bundle)?)?;
            plan.put_ground(GroundDelta::Spawned(item))?;
            plan.push(EncodedPacket::entity(ItemEntityPacket::Bundle)?)?;
        }
        Ok(plan)
    }
    pub(crate) fn controlled_effect(
        content: &ContainerContentEnvelope,
        block: Option<BlockProjection>,
        ground: GroundDelta,
        gl: GameplayLimits,
        il: InventoryLimits,
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        plan.push(EncodedPacket::entity(ItemEntityPacket::Bundle)?)?;
        plan.put_controlled_content(content, il)?;
        if let Some(block) = block {
            plan.put_block(block, gl)?;
        }
        plan.put_ground(ground)?;
        plan.push(EncodedPacket::entity(ItemEntityPacket::Bundle)?)?;
        Ok(plan)
    }

    /// Initial unopened peer: content then slot zero. The ack canary is not sent.
    pub(crate) fn initial(
        content: &InitialContent,
        il: InventoryLimits,
        gl: GameplayLimits,
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        match content {
            InitialContent::Player(content) => {
                plan.put_inventory(&PlacementInventory::Content(content), il)?
            }
            InitialContent::Controlled(content) => plan.put_controlled_content(content, il)?,
        }
        plan.push(EncodedPacket::inventory(
            &InventoryPayload::Selected(0),
            il,
        )?)?;
        let _canary = EncodedPacket::gameplay(ClientboundGameplay::Acknowledgement(0), gl)?;
        Ok(plan)
    }
    /// Consume the already encoded opening; never re-encode it after commit.
    pub(crate) fn initial_with_recovery(
        open: RecoveryOpen,
        stamp: crate::controlled_menu_binding::ControlledMenuPublication,
        content: &ContainerContentEnvelope,
        il: InventoryLimits,
        gl: GameplayLimits,
    ) -> Result<Self, PlanError> {
        if open.publication != stamp
            || stamp.container_id() != content.container_id
            || stamp.state_id() != content.content.state_id
        {
            return Err(PlanError::RecoveryMismatch);
        }
        let mut plan = Self::new();
        plan.push(open.packet)?;
        plan.put_controlled_content(content, il)?;
        plan.push(EncodedPacket::inventory(
            &InventoryPayload::Selected(0),
            il,
        )?)?;
        let _canary = EncodedPacket::gameplay(ClientboundGameplay::Acknowledgement(0), gl)?;
        Ok(plan)
    }
    pub(crate) fn menu_open(
        wire: MenuWireDeclaration,
        content: &ContainerContentEnvelope,
        il: InventoryLimits,
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        plan.push(wire.open(content.container_id)?)?;
        plan.put_controlled_content(content, il)?;
        Ok(plan)
    }
    pub(crate) fn menu_close(
        wire: MenuWireDeclaration,
        closed_container_id: Option<i32>,
        content: &ContainerContentEnvelope,
        il: InventoryLimits,
    ) -> Result<Self, PlanError> {
        // Preserve legacy failure precedence: content is encoded first even
        // though the close packet, when present, is published before content.
        let mut content_plan = Self::new();
        content_plan.put_controlled_content(content, il)?;
        let close = closed_container_id.map(|id| wire.close(id)).transpose()?;
        let mut plan = Self::new();
        if let Some(close) = close {
            plan.push(close)?;
        }
        plan.push(content_plan.packets[0])?;
        Ok(plan)
    }
    pub(crate) fn region_menu_open(
        wire: MenuWireDeclaration,
        container_id: i32,
        content: &ContainerContent,
        il: InventoryLimits,
    ) -> Result<Vec<EncodedPacket>, PlanError> {
        let envelope = ContainerContentEnvelope {
            container_id,
            content: content.clone(),
        };
        let plan = Self::menu_open(wire, &envelope, il)?;
        Ok(plan.packets().to_vec())
    }
    pub(crate) fn region_content_packet(
        container_id: i32,
        content: &ContainerContent,
        il: InventoryLimits,
    ) -> Result<EncodedPacket, PlanError> {
        if container_id == 0 {
            EncodedPacket::inventory(&InventoryPayload::Content(content.clone()), il)
        } else {
            let envelope = ContainerContentEnvelope {
                container_id,
                content: content.clone(),
            };
            let mut plan = Self::new();
            plan.put_controlled_content(&envelope, il)?;
            Ok(plan.packets[0])
        }
    }
    pub(crate) fn region_menu_close_with_spills(
        wire: MenuWireDeclaration,
        closed_container_id: Option<i32>,
        content: &ContainerContent,
        spills: &[SpawnProjection],
        il: InventoryLimits,
    ) -> Result<Vec<EncodedPacket>, PlanError> {
        let content_packet = Self::region_content_packet(0, content, il)?;
        let close = closed_container_id.map(|id| wire.close(id)).transpose()?;
        let mut packets = Vec::new();
        if let Some(close) = close {
            packets.push(close);
        }
        packets.push(content_packet);
        append_spill_packets(&mut packets, spills)?;
        Ok(packets)
    }
    pub(crate) fn region_content_with_spills(
        container_id: i32,
        content: &ContainerContent,
        spills: &[SpawnProjection],
        il: InventoryLimits,
    ) -> Result<Vec<EncodedPacket>, PlanError> {
        let content_packet = Self::region_content_packet(container_id, content, il)?;
        let mut packets = vec![content_packet];
        append_spill_packets(&mut packets, spills)?;
        Ok(packets)
    }
    pub(crate) fn controlled_resync(
        content: &ContainerContentEnvelope,
        il: InventoryLimits,
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        plan.put_controlled_content(content, il)?;
        Ok(plan)
    }
    pub(crate) fn inventory_resync(
        content: &ContainerContent,
        il: InventoryLimits,
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        plan.put_inventory(&PlacementInventory::Content(content), il)?;
        Ok(plan)
    }
    /// Sequence refusal may deliberately install an empty plan and clear drag.
    pub(crate) fn action_refusal(
        block: Option<BlockProjection>,
        inventory: Option<&ContainerContent>,
        gl: GameplayLimits,
        il: InventoryLimits,
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        if let Some(block) = block {
            plan.put_block(block, gl)?;
        }
        if let Some(content) = inventory {
            plan.put_inventory(&PlacementInventory::Content(content), il)?;
        }
        Ok(plan)
    }
    pub(crate) fn controlled_placement_refusal(
        hit: Option<BlockProjection>,
        inventory: &ContainerContentEnvelope,
        gl: GameplayLimits,
        il: InventoryLimits,
    ) -> Result<Self, PlanError> {
        let mut plan = Self::new();
        if let Some(block) = hit {
            plan.put_block(block, gl)?;
        }
        plan.put_controlled_content(inventory, il)?;
        Ok(plan)
    }
}

fn append_spill_packets(
    packets: &mut Vec<EncodedPacket>,
    spills: &[SpawnProjection],
) -> Result<(), PlanError> {
    if spills.is_empty() {
        return Ok(());
    }
    packets.push(EncodedPacket::entity(ItemEntityPacket::Bundle)?);
    for item in spills {
        packets.push(EncodedPacket::entity(ItemEntityPacket::Spawn {
            id: item.id,
            uuid: item.uuid,
            position: item.position,
        })?);
        packets.push(EncodedPacket::entity(ItemEntityPacket::Stack {
            id: item.id,
            stack: item.stack,
        })?);
    }
    packets.push(EncodedPacket::entity(ItemEntityPacket::Bundle)?);
    Ok(())
}

#[cfg(test)]
mod packet_capacity_tests {
    use super::*;

    #[test]
    fn full_packet_plan_refuses_ninth_without_mutating_existing_packets() -> Result<(), String> {
        let mut plan = PacketPlan::new();
        for id in 0..MAX_PACKETS {
            let packet = EncodedPacket::encoded(id as i32, &[id as u8])
                .map_err(|error| format!("{error:?}"))?;
            plan.push(packet).map_err(|error| format!("{error:?}"))?;
        }
        let before = plan.packets().to_vec();
        let ninth = EncodedPacket::encoded(8, &[8]).map_err(|error| format!("{error:?}"))?;
        assert!(matches!(plan.push(ninth), Err(PlanError::PacketLimit)));
        assert_eq!(plan.packets().len(), MAX_PACKETS);
        for (actual, expected) in plan.packets().iter().zip(before.iter()) {
            assert_eq!(actual.id(), expected.id());
            assert_eq!(actual.as_bytes(), expected.as_bytes());
        }
        Ok(())
    }
}
