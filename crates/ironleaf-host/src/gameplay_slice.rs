//! Original trusted-host payload/model bridge. This is not network admission.
//! Fixed payload handoff is not framing, socket delivery or authenticated send authority.
use crate::slice::{NetworkRefusal, OperatorIntent, SliceHost, SliceOutcome};
use ironleaf_integration::{
    action_sequence::{ActionSequence, SequenceError},
    fractional_survival::FractionalFailure,
};
use ironleaf_java::{
    gameplay::{self, ClientboundGameplay, GameplayLimits, ServerboundGameplay},
    gameplay_inventory::{
        self, ContainerContent, InventoryLimits, InventoryPayload, InventoryStack, MENU_SLOTS,
    },
};
use ironleaf_model::BlockState;
use ironleaf_sim::inventory::ItemId;

pub const MAXIMUM_INPUTS: u16 = 256;
pub const OUTBOX_SLOTS: usize = 4;

#[derive(Debug, Clone, Copy)]
pub struct GameplayMapping {
    pub default_state: BlockState,
    pub fill_state: BlockState,
    pub default_id: i32,
    pub fill_id: i32,
    pub item: ItemId,
    pub item_id: i32,
}
#[derive(Debug, Clone, Copy)]
pub struct GameplaySliceLimits {
    pub gameplay: GameplayLimits,
    pub inventory: InventoryLimits,
}
#[derive(Debug)]
pub enum GameplaySliceError {
    Mapping,
    OutputPending,
    InputLimit,
    CounterOverflow,
    ActorUnavailable,
    Unsupported,
    PackedLayoutUnavailable,
    Gameplay(gameplay::GameplayError),
    Inventory(gameplay_inventory::InventoryCodecError),
    Sequence(SequenceError),
}
#[derive(Debug)]
pub enum GameplayReport {
    Movement {
        result: Result<Option<SliceOutcome>, FractionalFailure>,
        position: [f64; 3],
        rotation: [f32; 2],
        flags: u8,
    },
    Selected(u8),
}

/// Fixed original payload custody, excluding packet ID/framing. Popping transfers
/// owned bytes to the trusted caller; it proves neither write nor peer receipt.
#[derive(Debug, Clone, Copy)]
pub struct OutputPacket {
    pub id: i32,
    bytes: [u8; 512],
    length: usize,
}
impl OutputPacket {
    const EMPTY: Self = Self {
        id: 0,
        bytes: [0; 512],
        length: 0,
    };
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
    fn inventory(
        value: &InventoryPayload,
        limits: InventoryLimits,
    ) -> Result<Self, GameplaySliceError> {
        let encoded = gameplay_inventory::encode_inventory_payload(value, limits)
            .map_err(GameplaySliceError::Inventory)?;
        let mut packet = Self {
            id: value.id(),
            ..Self::EMPTY
        };
        packet.bytes[..encoded.len()].copy_from_slice(&encoded);
        packet.length = encoded.len();
        Ok(packet)
    }
    fn gameplay(
        value: ClientboundGameplay,
        limits: GameplayLimits,
    ) -> Result<Self, GameplaySliceError> {
        let encoded =
            gameplay::encode_clientbound(&value, limits).map_err(GameplaySliceError::Gameplay)?;
        let mut packet = Self {
            id: value.id(),
            ..Self::EMPTY
        };
        packet.bytes[..encoded.as_bytes().len()].copy_from_slice(encoded.as_bytes());
        packet.length = encoded.as_bytes().len();
        Ok(packet)
    }
}

#[derive(Debug)]
pub struct GameplaySlice {
    host: SliceHost,
    mapping: GameplayMapping,
    limits: GameplaySliceLimits,
    sequence: ActionSequence,
    rotation: [f32; 2],
    flags: u8,
    selected: u8,
    inventory_state: i32,
    inputs: u16,
    outbox: [OutputPacket; OUTBOX_SLOTS],
    queued: usize,
}
impl GameplaySlice {
    pub fn new(
        host: SliceHost,
        mapping: GameplayMapping,
        limits: GameplaySliceLimits,
    ) -> Result<Self, GameplaySliceError> {
        if mapping.default_state != host.editor().default_state()
            || mapping.fill_state != host.fill_state()
            || mapping.item != host.starter_item()
            || mapping.default_id < 0
            || mapping.fill_id < 0
            || mapping.item_id < 0
            || mapping.default_id == mapping.fill_id
        {
            return Err(GameplaySliceError::Mapping);
        }
        let owner = Self {
            host,
            mapping,
            limits,
            sequence: ActionSequence::new(),
            rotation: [0.0; 2],
            flags: 0,
            selected: 0,
            inventory_state: 0,
            inputs: 0,
            outbox: [OutputPacket::EMPTY; OUTBOX_SLOTS],
            queued: 0,
        };
        let count = owner.count()?;
        let snapshot = owner.snapshot(0, count)?;
        let selected = OutputPacket::inventory(&InventoryPayload::Selected(0), limits.inventory)?;
        // Validate the outbound gameplay policy now, without fabricating a receipt.
        OutputPacket::gameplay(ClientboundGameplay::Acknowledgement(0), limits.gameplay)?;
        let mut owner = owner;
        owner.install(&[snapshot, selected]);
        Ok(owner)
    }
    pub fn host(&self) -> &SliceHost {
        &self.host
    }
    pub fn rotation(&self) -> [f32; 2] {
        self.rotation
    }
    pub fn flags(&self) -> u8 {
        self.flags
    }
    pub fn selected(&self) -> u8 {
        self.selected
    }
    pub fn inventory_state(&self) -> i32 {
        self.inventory_state
    }
    pub fn accepted_inputs(&self) -> u16 {
        self.inputs
    }
    pub fn pending_ack(&self) -> Option<i32> {
        self.sequence.pending_ack()
    }
    pub fn queued_outputs(&self) -> usize {
        self.queued
    }
    pub fn pop_output(&mut self) -> Option<OutputPacket> {
        if self.queued == 0 {
            return None;
        }
        let first = self.outbox[0];
        self.outbox.copy_within(1..self.queued, 0);
        self.queued -= 1;
        self.outbox[self.queued] = OutputPacket::EMPTY;
        Some(first)
    }
    pub fn network_input(&self, input: &[u8]) -> Result<(), NetworkRefusal> {
        self.host.network_input(input)
    }
    fn install(&mut self, packets: &[OutputPacket]) {
        // Private callers only: empty queue and fixed <=4 packet plans preflighted.
        self.outbox[..packets.len()].copy_from_slice(packets);
        self.queued = packets.len();
    }
    fn count(&self) -> Result<u8, GameplaySliceError> {
        let actor = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?;
        if actor.inventory.slots().len() != 1 {
            return Err(GameplaySliceError::Mapping);
        }
        match actor.inventory.slots()[0] {
            None => Ok(0),
            Some(stack) if stack.item() == self.mapping.item && stack.count() <= 8 => {
                Ok(stack.count() as u8)
            }
            _ => Err(GameplaySliceError::Mapping),
        }
    }
    fn snapshot(&self, state: i32, count: u8) -> Result<OutputPacket, GameplaySliceError> {
        let mut slots = [None; MENU_SLOTS];
        if count > 0 {
            slots[36] = Some(InventoryStack {
                count,
                item_id: self.mapping.item_id,
            });
        }
        OutputPacket::inventory(
            &InventoryPayload::Content(ContainerContent {
                state_id: state,
                slots,
            }),
            self.limits.inventory,
        )
    }
    /// Explicit listener tick only. No action receipt is generated while the
    /// packed-coordinate gate is closed, so this slice currently produces no ack.
    /// Preencode before consuming any future reviewed pending receipt.
    pub fn tick(&mut self) -> Result<bool, GameplaySliceError> {
        if self.queued != 0 {
            return Err(GameplaySliceError::OutputPending);
        }
        let Some(sequence) = self.sequence.pending_ack() else {
            return Ok(false);
        };
        let packet = OutputPacket::gameplay(
            ClientboundGameplay::Acknowledgement(sequence),
            self.limits.gameplay,
        )?;
        self.sequence.take_tick_ack();
        self.install(&[packet]);
        Ok(true)
    }
    /// Original trusted-host fixture/adapter entry, never a network promotion.
    /// Malformed payloads/backpressure do not consume any model or receipt state.
    pub fn trusted_payload(
        &mut self,
        id: i32,
        payload: &[u8],
    ) -> Result<GameplayReport, GameplaySliceError> {
        if self.queued != 0 {
            return Err(GameplaySliceError::OutputPending);
        }
        if self.inputs == MAXIMUM_INPUTS {
            return Err(GameplaySliceError::InputLimit);
        }
        let value = gameplay::decode_serverbound(id, payload, self.limits.gameplay)
            .map_err(GameplaySliceError::Gameplay)?;
        let report = match value {
            ServerboundGameplay::Move(value) => {
                let result = match value.position {
                    Some(position) => {
                        let revision = self
                            .host
                            .actor()
                            .map_err(|_| GameplaySliceError::ActorUnavailable)?
                            .revision;
                        self.host
                            .handle(OperatorIntent::Move {
                                actor_revision: revision,
                                position,
                            })
                            .map(Some)
                    }
                    None => Ok(None),
                };
                if result.is_ok() {
                    self.rotation = value.rotation.unwrap_or(self.rotation);
                    self.flags = value.flags;
                }
                GameplayReport::Movement {
                    result,
                    position: self.host.position(),
                    rotation: self.rotation,
                    flags: self.flags,
                }
            }
            ServerboundGameplay::SelectedSlot(slot) => {
                let selected = slot as u8;
                let packet = OutputPacket::inventory(
                    &InventoryPayload::Selected(selected),
                    self.limits.inventory,
                )?;
                self.selected = selected;
                self.install(&[packet]);
                GameplayReport::Selected(selected)
            }
            ServerboundGameplay::Action(_) | ServerboundGameplay::UseItemOn(_) => {
                return Err(GameplaySliceError::PackedLayoutUnavailable);
            }
        };
        self.inputs += 1;
        Ok(report)
    }
}
