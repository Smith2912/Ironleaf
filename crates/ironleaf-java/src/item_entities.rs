//! Original bounded encoders from finite pinned26.3 facts. This stationary
//! controlled-drop profile supports zero LP movement and zero rotations only.
//! It does not implement general item physics, entity tracking or send authority.
use crate::gameplay_inventory::{
    self, InventoryCodecError, InventoryLimits, InventoryStack, VANILLA_MAXIMUM_STACK_COUNT,
    VanillaItemStack,
};
use crate::multiplayer_packets::{
    CLIENTBOUND_ADD_ENTITY_ID, CLIENTBOUND_REMOVE_ENTITIES_ID, CLIENTBOUND_SET_ENTITY_DATA_ID,
    CLIENTBOUND_TAKE_ITEM_ENTITY_ID, ENTITY_DATA_EOF_MARKER, EntityDataEntry,
    encode_entity_data_entries, entity_data_idx, entity_data_serializer,
};
use ironleaf_wire::primitive::encode_varint;

pub const MAXIMUM_PAYLOAD_BYTES: usize = 128;
pub const VANILLA_MAXIMUM_PAYLOAD_BYTES: usize = 65_536;
const ITEM_ENTITY_TYPE_ID: i32 = 72;
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ItemEntityPacket {
    Bundle,
    Spawn {
        id: i32,
        uuid: [u8; 16],
        position: [f64; 3],
    },
    /// The explicit stationary profile sends NoGravity=true with the item.
    Stack {
        id: i32,
        stack: InventoryStack,
    },
    Collect {
        id: i32,
        collector: i32,
        amount: u8,
    },
    Remove {
        id: i32,
    },
}
impl ItemEntityPacket {
    pub fn id(self) -> i32 {
        match self {
            Self::Bundle => 0,
            Self::Spawn { .. } => CLIENTBOUND_ADD_ENTITY_ID,
            Self::Stack { .. } => CLIENTBOUND_SET_ENTITY_DATA_ID,
            Self::Collect { .. } => CLIENTBOUND_TAKE_ITEM_ENTITY_ID,
            Self::Remove { .. } => CLIENTBOUND_REMOVE_ENTITIES_ID,
        }
    }
}

/// Vanilla 26.3 item-entity packet encoder supporting full `VanillaItemStack`
/// data components (`0..=121`) via `multiplayer_packets::encode_entity_data_entries`.
#[derive(Debug, Clone, PartialEq)]
pub enum VanillaItemEntityPacket {
    Bundle,
    Spawn {
        id: i32,
        uuid: [u8; 16],
        position: [f64; 3],
    },
    Stack {
        id: i32,
        stack: VanillaItemStack,
        no_gravity: bool,
    },
    Collect {
        id: i32,
        collector: i32,
        amount: u8,
    },
    Remove {
        id: i32,
    },
}

impl VanillaItemEntityPacket {
    pub fn id(&self) -> i32 {
        match self {
            Self::Bundle => 0,
            Self::Spawn { .. } => CLIENTBOUND_ADD_ENTITY_ID,
            Self::Stack { .. } => CLIENTBOUND_SET_ENTITY_DATA_ID,
            Self::Collect { .. } => CLIENTBOUND_TAKE_ITEM_ENTITY_ID,
            Self::Remove { .. } => CLIENTBOUND_REMOVE_ENTITIES_ID,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityCodecError {
    Identity,
    Position,
    Amount,
    Limit,
    Allocation,
    Stack(InventoryCodecError),
}
fn append(out: &mut Vec<u8>, value: i32) {
    let (bytes, n) = encode_varint(value);
    out.extend_from_slice(&bytes[..n]);
}
fn positive(id: i32) -> Result<(), EntityCodecError> {
    if id <= 0 {
        Err(EntityCodecError::Identity)
    } else {
        Ok(())
    }
}
/// Validate the complete restricted payload before reserving or writing bytes.
/// Local positive IDs, nonnil UUIDs, count1..64 and 128 bytes are finite caps.
/// The caller still binds material/tool identity, item limits and source custody.
pub fn encode(packet: ItemEntityPacket, maximum: usize) -> Result<Vec<u8>, EntityCodecError> {
    let size = match packet {
        ItemEntityPacket::Bundle => 0,
        ItemEntityPacket::Spawn { id, uuid, position } => {
            positive(id)?;
            if uuid == [0; 16] {
                return Err(EntityCodecError::Identity);
            }
            if position
                .iter()
                .any(|v| !v.is_finite() || v.abs() > 30_000_000.0)
            {
                return Err(EntityCodecError::Position);
            }
            encode_varint(id).1 + 16 + 1 + 24 + 1 + 3 + 1
        }
        ItemEntityPacket::Stack { id, stack } => {
            positive(id)?;
            encode_varint(id).1
                + 2
                + encode_varint(entity_data_serializer::BOOLEAN).1
                + 1
                + encode_varint(entity_data_serializer::ITEM_STACK).1
                + gameplay_inventory::stack_size(Some(stack)).map_err(EntityCodecError::Stack)?
                + 1
        }
        ItemEntityPacket::Collect {
            id,
            collector,
            amount,
        } => {
            positive(id)?;
            positive(collector)?;
            if id == collector {
                return Err(EntityCodecError::Identity);
            }
            if !(1..=gameplay_inventory::MAXIMUM_STACK_COUNT).contains(&amount) {
                return Err(EntityCodecError::Amount);
            }
            encode_varint(id).1 + encode_varint(collector).1 + 1
        }
        ItemEntityPacket::Remove { id } => {
            positive(id)?;
            1 + encode_varint(id).1
        }
    };
    if maximum > MAXIMUM_PAYLOAD_BYTES || size > maximum {
        return Err(EntityCodecError::Limit);
    }
    let mut out = Vec::new();
    out.try_reserve_exact(size)
        .map_err(|_| EntityCodecError::Allocation)?;
    match packet {
        ItemEntityPacket::Bundle => {}
        ItemEntityPacket::Spawn { id, uuid, position } => {
            append(&mut out, id);
            out.extend_from_slice(&uuid);
            append(&mut out, ITEM_ENTITY_TYPE_ID); // pinned item entity registry ID
            for value in position {
                out.extend_from_slice(&value.to_be_bytes());
            }
            out.extend_from_slice(&[0, 0, 0, 0, 0]); // LP ZERO, x/y/head rotation, data0
        }
        ItemEntityPacket::Stack { id, stack } => {
            append(&mut out, id);
            out.push(entity_data_idx::NO_GRAVITY);
            append(&mut out, entity_data_serializer::BOOLEAN);
            out.push(1);
            out.push(entity_data_idx::ITEM_STACK);
            append(&mut out, entity_data_serializer::ITEM_STACK);
            gameplay_inventory::append_stack(&mut out, Some(stack));
            out.push(ENTITY_DATA_EOF_MARKER);
        }
        ItemEntityPacket::Collect {
            id,
            collector,
            amount,
        } => {
            append(&mut out, id);
            append(&mut out, collector);
            append(&mut out, i32::from(amount));
        }
        ItemEntityPacket::Remove { id } => {
            append(&mut out, 1);
            append(&mut out, id);
        }
    }
    Ok(out)
}

/// Encodes a vanilla MC 26.3 item entity packet, preserving full item data components
/// on `VanillaItemEntityPacket::Stack` via `encode_entity_data_entries`.
pub fn encode_vanilla(
    packet: &VanillaItemEntityPacket,
    maximum: usize,
) -> Result<Vec<u8>, EntityCodecError> {
    if maximum > VANILLA_MAXIMUM_PAYLOAD_BYTES {
        return Err(EntityCodecError::Limit);
    }
    let mut out = Vec::new();
    match packet {
        VanillaItemEntityPacket::Bundle => {}
        VanillaItemEntityPacket::Spawn { id, uuid, position } => {
            positive(*id)?;
            if *uuid == [0; 16] {
                return Err(EntityCodecError::Identity);
            }
            if position
                .iter()
                .any(|v| !v.is_finite() || v.abs() > 30_000_000.0)
            {
                return Err(EntityCodecError::Position);
            }
            let size = encode_varint(*id).1 + 16 + 1 + 24 + 1 + 3 + 1;
            if size > maximum {
                return Err(EntityCodecError::Limit);
            }
            out.try_reserve_exact(size)
                .map_err(|_| EntityCodecError::Allocation)?;
            append(&mut out, *id);
            out.extend_from_slice(uuid);
            append(&mut out, ITEM_ENTITY_TYPE_ID);
            for value in position {
                out.extend_from_slice(&value.to_be_bytes());
            }
            out.extend_from_slice(&[0, 0, 0, 0, 0]);
            return Ok(out);
        }
        VanillaItemEntityPacket::Stack {
            id,
            stack,
            no_gravity,
        } => {
            positive(*id)?;
            let _ = gameplay_inventory::encode_vanilla_optional_stack(
                Some(stack),
                InventoryLimits::vanilla_extended(),
            )
            .map_err(EntityCodecError::Stack)?;
            append(&mut out, *id);
            let entries = [
                EntityDataEntry::no_gravity(*no_gravity),
                EntityDataEntry::item_stack(Some(stack.clone())),
            ];
            encode_entity_data_entries(&mut out, &entries).map_err(|_| EntityCodecError::Limit)?;
        }
        VanillaItemEntityPacket::Collect {
            id,
            collector,
            amount,
        } => {
            positive(*id)?;
            positive(*collector)?;
            if id == collector {
                return Err(EntityCodecError::Identity);
            }
            if !(1..=VANILLA_MAXIMUM_STACK_COUNT).contains(amount) {
                return Err(EntityCodecError::Amount);
            }
            append(&mut out, *id);
            append(&mut out, *collector);
            append(&mut out, i32::from(*amount));
        }
        VanillaItemEntityPacket::Remove { id } => {
            positive(*id)?;
            append(&mut out, 1);
            append(&mut out, *id);
        }
    }
    if out.len() > maximum {
        return Err(EntityCodecError::Limit);
    }
    Ok(out)
}
