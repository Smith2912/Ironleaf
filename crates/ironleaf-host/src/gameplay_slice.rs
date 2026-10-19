//! Original trusted-host payload/model bridge. This is not network admission.
//! Fixed payload handoff is not framing, socket delivery or authenticated send authority.
use crate::slice::{NetworkRefusal, OperatorIntent, SliceHost, SliceOutcome};
use ironleaf_integration::{
    action_sequence::{ActionDecision, ActionSequence, SequenceError},
    fractional_survival::{FractionalError, FractionalFailure},
    teleport_pending::{PendingTeleport, TeleportPending, TeleportPendingError},
};
use ironleaf_java::{
    gameplay::{self, ClientboundGameplay, GameplayLimits, ServerboundGameplay},
    gameplay_inventory::{
        self, ContainerContent, ContainerSlot, InventoryLimits, InventoryPayload, InventoryStack,
        MENU_SLOTS,
    },
    packed_position, play_inventory_request,
    teleport::{self, TeleportAccept, TeleportCorrection, TeleportLimits, TeleportState},
};
use ironleaf_model::{BlockPos, BlockState};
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
    PendingPosition,
    Teleport(teleport::TeleportError),
    Pending(TeleportPendingError),
    Gameplay(gameplay::GameplayError),
    Inventory(gameplay_inventory::InventoryCodecError),
    Sequence(SequenceError),
    InventoryRequest(play_inventory_request::InventoryRequestError),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementDeferral {
    Loading,
    AwaitingCorrection,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementRefusal {
    GroundHeight,
    StepLimit,
    Collision,
    Boundary,
    NonFinite,
    ActionLimit,
    Other,
}
impl MovementRefusal {
    pub fn label(self) -> &'static str {
        match self {
            Self::GroundHeight => "ground-height",
            Self::StepLimit => "step-limit",
            Self::Collision => "collision",
            Self::Boundary => "chunk-boundary",
            Self::NonFinite => "nonfinite",
            Self::ActionLimit => "action-limit",
            Self::Other => "model-refused",
        }
    }
}
#[derive(Debug)]
pub enum GameplayReport {
    /// Valid envelope consumed without accepting any movement metadata or model
    /// effect. Loading/ACK custody remains unchanged; this is not a credit refund.
    DeferredMovement {
        reason: MovementDeferral,
    },
    Movement {
        result: Result<Option<SliceOutcome>, FractionalFailure>,
        position: [f64; 3],
        rotation: [f32; 2],
        flags: u8,
    },
    Selected(u8),
    /// A parsed inventory prediction was refused; the queued full snapshot owns
    /// all slot and empty-cursor correction bytes. No client claim is authority.
    InventoryRefused {
        state_id: i32,
    },
    Teleport {
        result: Result<SliceOutcome, FractionalFailure>,
        pending_id: Option<i32>,
    },
    Action {
        sequence: i32,
        result: Result<Option<SliceOutcome>, ActionRefusal>,
    },
}

#[derive(Debug)]
pub enum ActionRefusal {
    Sequence(SequenceError),
    UnsupportedHand,
    UnsupportedItemUse,
    SelectedEmptySlot,
    WorldBorder,
    TargetUnavailable,
    Model(FractionalFailure),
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
    fn correction(
        id: i32,
        position: [f64; 3],
        rotation: [f32; 2],
    ) -> Result<Self, GameplaySliceError> {
        let encoded = teleport::encode_correction(
            TeleportCorrection {
                id,
                state: TeleportState {
                    position,
                    delta: [0.0; 3],
                    yaw: rotation[0],
                    pitch: rotation[1],
                },
                flags: 0,
            },
            TeleportLimits {
                maximum_payload_bytes: 80,
            },
        )
        .map_err(GameplaySliceError::Teleport)?;
        let mut packet = Self {
            id: teleport::CORRECTION_ID,
            ..Self::EMPTY
        };
        packet.bytes[..encoded.as_bytes().len()].copy_from_slice(encoded.as_bytes());
        packet.length = encoded.as_bytes().len();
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
    // Historical witness: later success does not erase the last refusal; this
    // need not identify the most recent frame or a later terminal error.
    last_movement_refusal: Option<MovementRefusal>,
    host: SliceHost,
    mapping: GameplayMapping,
    limits: GameplaySliceLimits,
    sequence: ActionSequence,
    teleport: TeleportPending,
    rotation: [f32; 2],
    flags: u8,
    selected: u8,
    inventory_state: i32,
    inputs: u16,
    outbox: [OutputPacket; OUTBOX_SLOTS],
    queued: usize,
}
impl GameplaySlice {
    /// Consuming terminal transfer, never an acknowledgement or save.
    pub fn into_world_editor(self) -> ironleaf_integration::edit_owner::ChunkEditor {
        self.host.into_world_editor()
    }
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
            teleport: TeleportPending::new(),
            last_movement_refusal: None,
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
    pub fn mapping(&self) -> GameplayMapping {
        self.mapping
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
    pub fn pending_teleport(&self) -> Option<PendingTeleport> {
        self.teleport.pending()
    }
    pub fn queued_outputs(&self) -> usize {
        self.queued
    }
    pub fn last_movement_refusal(&self) -> Option<MovementRefusal> {
        self.last_movement_refusal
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
    /// Explicit listener tick only: a maximum receipt sequence, never success.
    /// Preencode before consuming the pending receipt.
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
    /// Queue the current authoritative position as an absolute correction. This
    /// is caller-owned payload custody, not proof of delivery or login admission.
    pub fn queue_initial_position(&mut self) -> Result<i32, GameplaySliceError> {
        if self.queued != 0 {
            return Err(GameplaySliceError::OutputPending);
        }
        let revision = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let candidate = self
            .teleport
            .stage_new(
                self.host.position(),
                self.rotation,
                revision,
                self.host.editor().revision(),
            )
            .map_err(GameplaySliceError::Pending)?;
        let pending = candidate.pending();
        let packet =
            OutputPacket::correction(pending.id(), pending.position(), pending.rotation())?;
        candidate.commit();
        self.install(&[packet]);
        Ok(pending.id())
    }
    fn slot(&self, state: i32, count: u8) -> Result<OutputPacket, GameplaySliceError> {
        OutputPacket::inventory(
            &InventoryPayload::Slot(ContainerSlot {
                state_id: state,
                slot: 36,
                stack: if count == 0 {
                    None
                } else {
                    Some(InventoryStack {
                        count,
                        item_id: self.mapping.item_id,
                    })
                },
            }),
            self.limits.inventory,
        )
    }
    fn block_id(&self, target: BlockPos) -> Option<i32> {
        let context = self.host.context();
        if target.y < context.minimum_y || target.y > context.maximum_y {
            return None;
        }
        match self.host.editor().block(target).ok()? {
            state if state == self.mapping.default_state => Some(self.mapping.default_id),
            state if state == self.mapping.fill_state => Some(self.mapping.fill_id),
            _ => None,
        }
    }
    fn update(
        &self,
        packed_position: i64,
        state_id: i32,
    ) -> Result<OutputPacket, GameplaySliceError> {
        OutputPacket::gameplay(
            ClientboundGameplay::BlockUpdate {
                packed_position,
                state_id,
            },
            self.limits.gameplay,
        )
    }
    /// Optional movement metadata is published only with the whole accepted
    /// packet. Pitch clamp is original policy; flags remain advisory, not physics.
    fn movement(
        &mut self,
        value: gameplay::Movement,
    ) -> Result<GameplayReport, GameplaySliceError> {
        let revision = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        // Reserve/encode the possible refusal correction before touching the model.
        let candidate = self
            .teleport
            .stage_new(
                self.host.position(),
                self.rotation,
                revision,
                self.host.editor().revision(),
            )
            .map_err(GameplaySliceError::Pending)?;
        let pending = candidate.pending();
        let correction =
            OutputPacket::correction(pending.id(), pending.position(), pending.rotation())?;
        let result = match value.position {
            Some(position) => self
                .host
                .handle(OperatorIntent::Move {
                    actor_revision: revision,
                    position,
                })
                .map(Some),
            None => Ok(None),
        };
        if result.is_ok() {
            drop(candidate);
            if let Some(rotation) = value.rotation {
                self.rotation = [rotation[0], rotation[1].clamp(-90.0, 90.0)];
            }
            self.flags = value.flags;
        } else {
            if let Err(failure) = &result {
                self.last_movement_refusal = Some(match failure.error {
                    FractionalError::GroundHeight => MovementRefusal::GroundHeight,
                    FractionalError::StepLimit => MovementRefusal::StepLimit,
                    FractionalError::Collision => MovementRefusal::Collision,
                    FractionalError::Boundary => MovementRefusal::Boundary,
                    FractionalError::NonFinite => MovementRefusal::NonFinite,
                    FractionalError::ActionLimit => MovementRefusal::ActionLimit,
                    _ => MovementRefusal::Other,
                });
            }
            candidate.commit();
            self.install(&[correction]);
        }
        Ok(GameplayReport::Movement {
            result,
            position: self.host.position(),
            rotation: self.rotation,
            flags: self.flags,
        })
    }
    fn acknowledge(&mut self, value: TeleportAccept) -> Result<GameplayReport, GameplaySliceError> {
        let actor_revision = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let world_revision = self.host.editor().revision();
        // A fresh replacement is preencoded even on the success path. Terminal
        // ID exhaustion conservatively refuses before any accepted model effect.
        let replacement_id =
            self.teleport
                .last_id()
                .checked_add(1)
                .ok_or(GameplaySliceError::Pending(
                    TeleportPendingError::IdExhausted,
                ))?;
        let position = self.host.position();
        let rotation = self.rotation;
        let correction = OutputPacket::correction(replacement_id, position, rotation)?;
        let candidate = self
            .teleport
            .stage_ack(value.id, actor_revision, world_revision)
            .map_err(GameplaySliceError::Pending)?;
        let result = self.host.handle(OperatorIntent::Move {
            actor_revision,
            position: value.position,
        });
        if result.is_ok() {
            candidate.commit();
            self.rotation = [value.yaw, value.pitch.clamp(-90.0, 90.0)];
        } else {
            // Model refusal is unchanged. A replacement error changes neither
            // old pending custody nor model; no fallible step follows success.
            drop(candidate);
            self.teleport
                .stage_replacement(position, rotation, actor_revision, world_revision)
                .map_err(GameplaySliceError::Pending)?
                .commit();
            self.install(&[correction]);
        }
        Ok(GameplayReport::Teleport {
            result,
            pending_id: self.teleport.pending().map(|p| p.id()),
        })
    }
    fn action(
        &mut self,
        value: gameplay::PlayerAction,
    ) -> Result<GameplayReport, GameplaySliceError> {
        if value.sequence == 0 && matches!(value.action, 1 | 2 | 4..=8) {
            return self.unsequenced_action(value);
        }
        let p = packed_position::unpack(value.packed_position);
        let target = BlockPos {
            x: p.x,
            y: p.y,
            z: p.z,
        };
        let actor_revision = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let world_revision = self.host.editor().revision();
        // Validate without committing; exclusive guard dropped before output work.
        let decision = match self.sequence.stage_action(
            value.sequence,
            value.action,
            target,
            actor_revision,
            world_revision,
        ) {
            Ok(candidate) => {
                let result = candidate.decision();
                drop(candidate);
                Ok(result)
            }
            Err(SequenceError::NegativeSequence) => {
                return Err(GameplaySliceError::Sequence(
                    SequenceError::NegativeSequence,
                ));
            }
            Err(SequenceError::StaleSequence) => {
                return Err(GameplaySliceError::Sequence(SequenceError::StaleSequence));
            }
            Err(error) => Err(error),
        };
        let current_id = self.block_id(target);
        let current = current_id
            .map(|id| self.update(value.packed_position, id))
            .transpose()?;
        let success = self.update(value.packed_position, self.mapping.default_id)?;
        if let Err(error) = decision {
            let inventory = if value.action >= 4 {
                let state = self
                    .inventory_state
                    .checked_add(1)
                    .ok_or(GameplaySliceError::CounterOverflow)?;
                Some((state, self.snapshot(state, self.count()?)?))
            } else {
                None
            };
            self.sequence
                .stage_receipt(value.sequence)
                .map_err(GameplaySliceError::Sequence)?
                .commit();
            let mut packets = [OutputPacket::EMPTY; 2];
            let mut length = 0;
            if let Some((state, _)) = inventory {
                self.inventory_state = state;
            }
            for packet in [current, inventory.map(|(_, packet)| packet)]
                .into_iter()
                .flatten()
            {
                packets[length] = packet;
                length += 1;
            }
            self.install(&packets[..length]);
            return Ok(GameplayReport::Action {
                sequence: value.sequence,
                result: Err(ActionRefusal::Sequence(error)),
            });
        }
        let position = self.host.position();
        let in_reach = [
            (f64::from(target.x) - position[0]).abs(),
            (f64::from(target.y) - position[1]).abs(),
            (f64::from(target.z) - position[2]).abs(),
        ]
        .iter()
        .all(|distance| *distance <= 3.0);
        let context = self.host.context();
        let in_action_boundary = target.y >= context.minimum_y
            && target
                .y
                .checked_add(1)
                .is_some_and(|head| head <= context.maximum_y);
        if value.action != 2
            && (current_id.is_none() || (value.action == 0 && (!in_reach || !in_action_boundary)))
        {
            self.sequence
                .stage_receipt(value.sequence)
                .map_err(GameplaySliceError::Sequence)?
                .commit();
            if let Some(packet) = current {
                self.install(&[packet]);
            }
            return Ok(GameplayReport::Action {
                sequence: value.sequence,
                result: Err(ActionRefusal::TargetUnavailable),
            });
        }
        let candidate = self
            .sequence
            .stage_action(
                value.sequence,
                value.action,
                target,
                actor_revision,
                world_revision,
            )
            .map_err(GameplaySliceError::Sequence)?;
        let result = match candidate.decision() {
            ActionDecision::Break(_) => self
                .host
                .handle(OperatorIntent::Break {
                    actor_revision,
                    world_revision,
                    position: target,
                    expected: self.mapping.fill_state,
                })
                .map(Some)
                .map_err(ActionRefusal::Model),
            ActionDecision::Started
            | ActionDecision::Aborted
            | ActionDecision::DirectionChanged => Ok(None),
            _ => return Err(GameplaySliceError::Unsupported),
        };
        let changed = matches!(&result, Ok(Some(SliceOutcome::Broken(_))));
        let refused = result.is_err();
        candidate.commit();
        if changed {
            self.install(&[success]);
        } else if let Some(packet) = current.filter(|_| refused) {
            self.install(&[packet]);
        }
        Ok(GameplayReport::Action {
            sequence: value.sequence,
            result,
        })
    }
    /// The pinned client uses the no-sequence constructor for these controls.
    /// Zero is not a new prediction: preserve both high-water and pending ACK.
    fn unsequenced_action(
        &mut self,
        value: gameplay::PlayerAction,
    ) -> Result<GameplayReport, GameplaySliceError> {
        let p = packed_position::unpack(value.packed_position);
        let target = BlockPos {
            x: p.x,
            y: p.y,
            z: p.z,
        };
        let actor_revision = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let world_revision = self.host.editor().revision();
        if matches!(value.action, 1 | 2) {
            let decision =
                self.sequence
                    .stage_control(value.action, target, actor_revision, world_revision);
            let refusal = match decision {
                Ok(candidate) => {
                    candidate.commit();
                    return Ok(GameplayReport::Action {
                        sequence: 0,
                        result: Ok(None),
                    });
                }
                Err(error) => error,
            };
            // A stale/mismatched control receives only current block correction.
            // Its failure changes neither custody nor any receipt/actor/world.
            if let Some(id) = self.block_id(target) {
                let packet = self.update(value.packed_position, id)?;
                self.install(&[packet]);
            }
            return Ok(GameplayReport::Action {
                sequence: 0,
                result: Err(ActionRefusal::Sequence(refusal)),
            });
        }
        let state = self
            .inventory_state
            .checked_add(1)
            .ok_or(GameplaySliceError::CounterOverflow)?;
        let inventory = self.snapshot(state, self.count()?)?;
        let current = self
            .block_id(target)
            .map(|id| self.update(value.packed_position, id))
            .transpose()?;
        let mut packets = [OutputPacket::EMPTY; 2];
        let mut length = 0;
        if let Some(packet) = current {
            packets[length] = packet;
            length += 1;
        }
        packets[length] = inventory;
        length += 1;
        self.inventory_state = state;
        self.install(&packets[..length]);
        Ok(GameplayReport::Action {
            sequence: 0,
            result: Err(ActionRefusal::Sequence(SequenceError::UnsupportedAction)),
        })
    }
    fn placement(
        &mut self,
        value: gameplay::UseItemOn,
    ) -> Result<GameplayReport, GameplaySliceError> {
        // Negative/stale requests cannot cause output, receipts, counters or work.
        drop(
            self.sequence
                .stage_placement(value.sequence)
                .map_err(GameplaySliceError::Sequence)?,
        );
        let p = packed_position::unpack(value.packed_position);
        let hit = BlockPos {
            x: p.x,
            y: p.y,
            z: p.z,
        };
        let delta = match value.face {
            0 => [0, -1, 0],
            1 => [0, 1, 0],
            2 => [0, 0, -1],
            3 => [0, 0, 1],
            4 => [-1, 0, 0],
            5 => [1, 0, 0],
            _ => return Err(GameplaySliceError::Unsupported),
        };
        let adjacent = hit
            .x
            .checked_add(delta[0])
            .zip(hit.y.checked_add(delta[1]))
            .zip(hit.z.checked_add(delta[2]))
            .map(|((x, y), z)| BlockPos { x, y, z });
        let packed = adjacent.and_then(|p| packed_position::pack(p.x, p.y, p.z).ok());
        let hit_id = self.block_id(hit);
        let adjacent_id = adjacent.and_then(|p| self.block_id(p));
        let hit_packet = hit_id
            .map(|id| self.update(value.packed_position, id))
            .transpose()?;
        let actual_packet = packed
            .zip(adjacent_id)
            .map(|(p, id)| self.update(p, id))
            .transpose()?;
        let success_packet = packed
            .map(|p| self.update(p, self.mapping.fill_id))
            .transpose()?;
        let count = self.count()?;
        let next_state = self
            .inventory_state
            .checked_add(1)
            .ok_or(GameplaySliceError::CounterOverflow)?;
        let success_slot = self.slot(next_state, count.saturating_sub(1))?;
        let current_slot = self.slot(self.inventory_state, count)?;
        let refusal = if value.hand != 0 {
            Some(ActionRefusal::UnsupportedHand)
        } else if self.selected != 0 {
            Some(ActionRefusal::SelectedEmptySlot)
        } else if value.world_border_hit {
            Some(ActionRefusal::WorldBorder)
        } else if hit_id != Some(self.mapping.fill_id) || adjacent_id.is_none() || packed.is_none()
        {
            Some(ActionRefusal::TargetUnavailable)
        } else {
            None
        };
        let actor_revision = self
            .host
            .actor()
            .map_err(|_| GameplaySliceError::ActorUnavailable)?
            .revision;
        let world_revision = self.host.editor().revision();
        let placement_target = adjacent.unwrap_or(hit); // Unavailable branch refuses before use.
        let candidate = self
            .sequence
            .stage_placement(value.sequence)
            .map_err(GameplaySliceError::Sequence)?;
        let result = match refusal {
            Some(error) => Err(error),
            None => self
                .host
                .handle(OperatorIntent::Place {
                    actor_revision,
                    world_revision,
                    position: placement_target,
                    expected: self.mapping.default_state,
                })
                .map(Some)
                .map_err(ActionRefusal::Model),
        };
        let changed = matches!(&result, Ok(Some(SliceOutcome::Placed(_))));
        candidate.commit();
        self.sequence
            .invalidate_world(self.host.editor().revision());
        if changed {
            self.inventory_state = next_state;
        }
        let mut packets = [OutputPacket::EMPTY; 3];
        let mut length = 0;
        if let Some(packet) = hit_packet {
            packets[length] = packet;
            length += 1;
        }
        if let Some(packet) = if changed {
            success_packet
        } else {
            actual_packet
        } {
            packets[length] = packet;
            length += 1;
        }
        packets[length] = if changed { success_slot } else { current_slot };
        length += 1;
        self.install(&packets[..length]);
        Ok(GameplayReport::Action {
            sequence: value.sequence,
            result,
        })
    }
    /// Explicit inventory correction only. The fixed snapshot includes all46
    /// menu slots and an empty carried stack; it never imports predictions.
    /// Only the parsed trusted entry may request this plan under its quota.
    fn resync_inventory(&mut self) -> Result<(), GameplaySliceError> {
        if self.queued != 0 {
            return Err(GameplaySliceError::OutputPending);
        }
        let state = self
            .inventory_state
            .checked_add(1)
            .ok_or(GameplaySliceError::CounterOverflow)?;
        let packet = self.snapshot(state, self.count()?)?;
        self.inventory_state = state;
        self.install(&[packet]);
        Ok(())
    }
    fn use_item(&mut self, value: gameplay::UseItem) -> Result<GameplayReport, GameplaySliceError> {
        // No usable item behavior exists in this milestone. Preencode complete
        // correction before receipt state: finite rotation is not movement.
        let state = self
            .inventory_state
            .checked_add(1)
            .ok_or(GameplaySliceError::CounterOverflow)?;
        let packet = self.snapshot(state, self.count()?)?;
        self.sequence
            .stage_receipt(value.sequence)
            .map_err(GameplaySliceError::Sequence)?
            .commit();
        self.inventory_state = state;
        self.install(&[packet]);
        Ok(GameplayReport::Action {
            sequence: value.sequence,
            result: Err(ActionRefusal::UnsupportedItemUse),
        })
    }
    pub(crate) fn defer_movement(
        &mut self,
        id: i32,
        payload: &[u8],
        reason: MovementDeferral,
    ) -> Result<GameplayReport, GameplaySliceError> {
        if self.queued != 0 {
            return Err(GameplaySliceError::OutputPending);
        }
        if self.inputs >= self.host.policy().model_inputs() {
            return Err(GameplaySliceError::InputLimit);
        }
        let value = gameplay::decode_serverbound(id, payload, self.limits.gameplay)
            .map_err(GameplaySliceError::Gameplay)?;
        if !matches!(value, ServerboundGameplay::Move(_)) {
            return Err(GameplaySliceError::Unsupported);
        }
        self.inputs += 1;
        Ok(GameplayReport::DeferredMovement { reason })
    }
    /// Trusted-host payload entry only. Malformed, stale, nonmovement pending-position and
    /// backpressured inputs consume no model/receipt state or input allowance.
    /// Structurally accepted model/policy refusals count once, and may queue only
    /// preencoded authoritative corrections. No output is a send/acceptance proof.
    pub fn trusted_payload(
        &mut self,
        id: i32,
        payload: &[u8],
    ) -> Result<GameplayReport, GameplaySliceError> {
        if self.queued != 0 {
            return Err(GameplaySliceError::OutputPending);
        }
        if self.inputs >= self.host.policy().model_inputs() {
            return Err(GameplaySliceError::InputLimit);
        }
        let report = if id == play_inventory_request::PACKET_ID {
            let _request = play_inventory_request::decode(payload)
                .map_err(GameplaySliceError::InventoryRequest)?;
            if self.teleport.pending().is_some() {
                return Err(GameplaySliceError::PendingPosition);
            }
            // State IDs and prediction hashes grant no authority. Even a matching
            // client state is corrected until real cursor/menu transactions exist.
            self.resync_inventory()?;
            GameplayReport::InventoryRefused {
                state_id: self.inventory_state,
            }
        } else if id == teleport::ACCEPT_ID {
            let value = teleport::decode_accept(
                payload,
                TeleportLimits {
                    maximum_payload_bytes: 80,
                },
            )
            .map_err(GameplaySliceError::Teleport)?;
            self.acknowledge(value)?
        } else {
            let value = gameplay::decode_serverbound(id, payload, self.limits.gameplay)
                .map_err(GameplaySliceError::Gameplay)?;
            let unsequenced_control = matches!(value, ServerboundGameplay::Action(v)
                if v.sequence == 0 && matches!(v.action, 1 | 2 | 4..=8));
            if self.teleport.pending().is_some() && !unsequenced_control {
                if matches!(value, ServerboundGameplay::Move(_)) {
                    self.inputs += 1;
                    return Ok(GameplayReport::DeferredMovement {
                        reason: MovementDeferral::AwaitingCorrection,
                    });
                }
                return Err(GameplaySliceError::PendingPosition);
            }
            match value {
                ServerboundGameplay::Move(value) => self.movement(value)?,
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
                ServerboundGameplay::Action(value) => self.action(value)?,
                ServerboundGameplay::UseItemOn(value) => self.placement(value)?,
                ServerboundGameplay::UseItem(value) => self.use_item(value)?,
            }
        };
        self.inputs += 1;
        Ok(report)
    }
}
