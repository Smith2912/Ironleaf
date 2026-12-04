//! Pure-POD V1 region checkpoint codec with IEEE CRC32 framing.
//! No network, protocol, or integration dependencies.

use crate::actors::{StoredStack, StoredToolWear};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_wire::{WireError, primitive::Reader};

pub const REGION_CHECKPOINT_MAGIC: &[u8; 5] = b"ILRG\x01";
pub const MAX_REGION_CHECKPOINT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_REGION_DELTAS: usize = 262_144;
pub const MAX_REGION_GROUND_ITEMS: usize = 256;
pub const REGION_INVENTORY_SLOTS: usize = 41;

const HEADER_BYTES: usize = 21;
const CRC32_POLY_REVERSED: u32 = 0xEDB8_8320;

const MOTION_FLAG_GROUNDED: u8 = 1 << 0;
const MOTION_FLAG_JUMP_HELD: u8 = 1 << 1;
const MOTION_FLAG_CROUCHING: u8 = 1 << 2;
const MOTION_FLAG_SPRINTING: u8 = 1 << 3;
const MOTION_FLAG_JUMP_REQUESTED: u8 = 1 << 4;
const ALL_MOTION_FLAGS: u8 = MOTION_FLAG_GROUNDED
    | MOTION_FLAG_JUMP_HELD
    | MOTION_FLAG_CROUCHING
    | MOTION_FLAG_SPRINTING
    | MOTION_FLAG_JUMP_REQUESTED;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredRegionLedger {
    pub material_state: u32,
    pub resource_item: u32,
    pub resource_stack_limit: u32,
    pub tool_item: u32,
    pub tool_durability: u32,
    pub revision: u64,
    pub material_budget: u64,
    pub destroyed_material: u64,
    pub tool_budget: u64,
    pub spent_wear: u64,
    pub broken_tools: u64,
    pub issued_wear: u64,
    pub broken_wear: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StoredRegionMotion {
    pub position: [f64; 3],
    pub vertical_velocity: f64,
    pub grounded: bool,
    pub jump_held: bool,
    pub jump_delay: u8,
    pub crouching: bool,
    pub sprinting: bool,
    pub jump_requested: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredRegionGroundItem {
    pub id: u64,
    pub position: BlockPos,
    pub stack: StoredStack,
    pub available_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRegionGround {
    pub revision: u64,
    pub tick: u64,
    pub next_id: u64,
    pub entries: Vec<StoredRegionGroundItem>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RegionCheckpointV1 {
    pub generation: u64,
    pub seed: i64,
    pub center: ChunkPos,
    pub world_revision: u64,
    pub player_uuid: [u8; 16],
    pub actor_position: BlockPos,
    pub selected_slot: u8,
    pub rotation: [f32; 2],
    pub motion: Option<StoredRegionMotion>,
    pub inventory_max_count: u32,
    pub slots: [Option<StoredStack>; REGION_INVENTORY_SLOTS],
    pub cursor: Option<StoredStack>,
    pub ground: StoredRegionGround,
    pub ledger: StoredRegionLedger,
    pub block_deltas: Vec<(BlockPos, BlockState)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionCheckpointError {
    Truncated,
    InvalidMagic,
    PayloadLengthMismatch,
    CrcMismatch { expected: u32, actual: u32 },
    ByteLimit,
    TrailingBytes,
    InvalidGeneration,
    InvalidSelectedSlot,
    InvalidRotation,
    InvalidMotion,
    InvalidMotionFlags,
    InvalidInventoryMaxCount,
    InvalidStack,
    GroundItemLimit,
    BlockDeltaLimit,
    UnsortedBlockDeltas,
    DuplicateBlockDelta,
    InvalidTag,
    SizeOverflow,
    AllocationCapacity,
    Wire(WireError),
}

impl From<WireError> for RegionCheckpointError {
    fn from(error: WireError) -> Self {
        Self::Wire(error)
    }
}

/// Standard IEEE CRC32 (reflected polynomial `0xEDB88320`).
pub fn crc32_ieee(bytes: &[u8]) -> u32 {
    crc32_update(0, bytes)
}

fn crc32_update(initial: u32, bytes: &[u8]) -> u32 {
    let mut crc = !initial;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (CRC32_POLY_REVERSED & mask);
        }
    }
    !crc
}

fn header_and_payload_crc32(header_prefix: &[u8], payload: &[u8]) -> u32 {
    let partial = crc32_update(0, header_prefix);
    crc32_update(partial, payload)
}

fn validate_stack(stack: StoredStack, max_count: Option<u32>) -> Result<(), RegionCheckpointError> {
    if stack.count == 0 {
        return Err(RegionCheckpointError::InvalidStack);
    }
    if let Some(limit) = max_count
        && stack.count > limit
    {
        return Err(RegionCheckpointError::InvalidStack);
    }
    if let Some(wear) = stack.wear
        && (wear.maximum == 0 || wear.damage >= wear.maximum || stack.count != 1)
    {
        return Err(RegionCheckpointError::InvalidStack);
    }
    Ok(())
}

fn block_pos_key(pos: BlockPos) -> (i32, i32, i32) {
    (pos.x, pos.y, pos.z)
}

fn validate_checkpoint(checkpoint: &RegionCheckpointV1) -> Result<(), RegionCheckpointError> {
    if checkpoint.generation < 1 {
        return Err(RegionCheckpointError::InvalidGeneration);
    }
    if checkpoint.selected_slot >= 9 {
        return Err(RegionCheckpointError::InvalidSelectedSlot);
    }
    let [yaw, pitch] = checkpoint.rotation;
    if !yaw.is_finite() || !pitch.is_finite() || !(-90.0..=90.0).contains(&pitch) {
        return Err(RegionCheckpointError::InvalidRotation);
    }
    if let Some(motion) = checkpoint.motion
        && (!motion.position.iter().all(|v| v.is_finite()) || !motion.vertical_velocity.is_finite())
    {
        return Err(RegionCheckpointError::InvalidMotion);
    }
    if checkpoint.inventory_max_count == 0 {
        return Err(RegionCheckpointError::InvalidInventoryMaxCount);
    }
    for stack in checkpoint.slots.iter().flatten() {
        validate_stack(*stack, Some(checkpoint.inventory_max_count))?;
    }
    if let Some(cursor) = checkpoint.cursor {
        validate_stack(cursor, Some(checkpoint.inventory_max_count))?;
    }
    if checkpoint.ground.entries.len() > MAX_REGION_GROUND_ITEMS {
        return Err(RegionCheckpointError::GroundItemLimit);
    }
    for entry in &checkpoint.ground.entries {
        validate_stack(entry.stack, None)?;
    }
    if checkpoint.block_deltas.len() > MAX_REGION_DELTAS {
        return Err(RegionCheckpointError::BlockDeltaLimit);
    }
    let mut previous: Option<(i32, i32, i32)> = None;
    for &(pos, _) in &checkpoint.block_deltas {
        let key = block_pos_key(pos);
        if let Some(prev) = previous {
            if key == prev {
                return Err(RegionCheckpointError::DuplicateBlockDelta);
            }
            if key < prev {
                return Err(RegionCheckpointError::UnsortedBlockDeltas);
            }
        }
        previous = Some(key);
    }
    Ok(())
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_i32(out: &mut Vec<u8>, value: i32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_i64(out: &mut Vec<u8>, value: i64) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_block_pos(out: &mut Vec<u8>, pos: BlockPos) {
    push_i32(out, pos.x);
    push_i32(out, pos.y);
    push_i32(out, pos.z);
}

fn push_stack(out: &mut Vec<u8>, stack: StoredStack) {
    push_u32(out, stack.item);
    push_u32(out, stack.count);
    match stack.wear {
        None => out.push(0),
        Some(wear) => {
            out.push(1);
            push_u32(out, wear.damage);
            push_u32(out, wear.maximum);
        }
    }
}

fn push_opt_stack(out: &mut Vec<u8>, stack: Option<StoredStack>) {
    match stack {
        None => out.push(0),
        Some(stack) => {
            out.push(1);
            push_stack(out, stack);
        }
    }
}

fn push_motion(out: &mut Vec<u8>, motion: Option<StoredRegionMotion>) {
    match motion {
        None => out.push(0),
        Some(m) => {
            out.push(1);
            for coord in m.position {
                push_u64(out, coord.to_bits());
            }
            push_u64(out, m.vertical_velocity.to_bits());
            let mut flags = 0u8;
            if m.grounded {
                flags |= MOTION_FLAG_GROUNDED;
            }
            if m.jump_held {
                flags |= MOTION_FLAG_JUMP_HELD;
            }
            if m.crouching {
                flags |= MOTION_FLAG_CROUCHING;
            }
            if m.sprinting {
                flags |= MOTION_FLAG_SPRINTING;
            }
            if m.jump_requested {
                flags |= MOTION_FLAG_JUMP_REQUESTED;
            }
            out.push(flags);
            out.push(m.jump_delay);
        }
    }
}

pub fn encode_region_checkpoint(
    checkpoint: &RegionCheckpointV1,
) -> Result<Vec<u8>, RegionCheckpointError> {
    validate_checkpoint(checkpoint)?;

    let mut payload = Vec::new();
    push_i64(&mut payload, checkpoint.seed);
    push_i32(&mut payload, checkpoint.center.x);
    push_i32(&mut payload, checkpoint.center.z);
    push_u64(&mut payload, checkpoint.world_revision);
    payload.extend_from_slice(&checkpoint.player_uuid);
    push_block_pos(&mut payload, checkpoint.actor_position);
    payload.push(checkpoint.selected_slot);
    push_u32(&mut payload, checkpoint.rotation[0].to_bits());
    push_u32(&mut payload, checkpoint.rotation[1].to_bits());
    push_motion(&mut payload, checkpoint.motion);
    push_u32(&mut payload, checkpoint.inventory_max_count);
    for slot in checkpoint.slots {
        push_opt_stack(&mut payload, slot);
    }
    push_opt_stack(&mut payload, checkpoint.cursor);
    push_u64(&mut payload, checkpoint.ground.revision);
    push_u64(&mut payload, checkpoint.ground.tick);
    push_u64(&mut payload, checkpoint.ground.next_id);
    let ground_len = u32::try_from(checkpoint.ground.entries.len())
        .map_err(|_| RegionCheckpointError::SizeOverflow)?;
    push_u32(&mut payload, ground_len);
    for entry in &checkpoint.ground.entries {
        push_u64(&mut payload, entry.id);
        push_block_pos(&mut payload, entry.position);
        push_stack(&mut payload, entry.stack);
        push_u64(&mut payload, entry.available_at);
    }
    let ledger = checkpoint.ledger;
    push_u32(&mut payload, ledger.material_state);
    push_u32(&mut payload, ledger.resource_item);
    push_u32(&mut payload, ledger.resource_stack_limit);
    push_u32(&mut payload, ledger.tool_item);
    push_u32(&mut payload, ledger.tool_durability);
    push_u64(&mut payload, ledger.revision);
    push_u64(&mut payload, ledger.material_budget);
    push_u64(&mut payload, ledger.destroyed_material);
    push_u64(&mut payload, ledger.tool_budget);
    push_u64(&mut payload, ledger.spent_wear);
    push_u64(&mut payload, ledger.broken_tools);
    push_u64(&mut payload, ledger.issued_wear);
    push_u64(&mut payload, ledger.broken_wear);
    let deltas_len = u32::try_from(checkpoint.block_deltas.len())
        .map_err(|_| RegionCheckpointError::SizeOverflow)?;
    push_u32(&mut payload, deltas_len);
    for &(pos, state) in &checkpoint.block_deltas {
        push_block_pos(&mut payload, pos);
        push_u32(&mut payload, state.0);
    }

    if payload.len() > MAX_REGION_CHECKPOINT_BYTES {
        return Err(RegionCheckpointError::ByteLimit);
    }
    let payload_len =
        u32::try_from(payload.len()).map_err(|_| RegionCheckpointError::SizeOverflow)?;

    let total_len = HEADER_BYTES
        .checked_add(payload.len())
        .ok_or(RegionCheckpointError::SizeOverflow)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(total_len)
        .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
    output.extend_from_slice(REGION_CHECKPOINT_MAGIC);
    output.extend_from_slice(&checkpoint.generation.to_be_bytes());
    output.extend_from_slice(&payload_len.to_be_bytes());
    let crc = header_and_payload_crc32(&output[..17], &payload);
    output.extend_from_slice(&crc.to_be_bytes());
    output.extend_from_slice(&payload);
    Ok(output)
}

fn read_u8(reader: &mut Reader<'_>) -> Result<u8, RegionCheckpointError> {
    Ok(reader.take(1, 1)?[0])
}

fn read_u32(reader: &mut Reader<'_>) -> Result<u32, RegionCheckpointError> {
    let bytes = reader.take(4, 4)?;
    Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_u64(reader: &mut Reader<'_>) -> Result<u64, RegionCheckpointError> {
    Ok(reader.i64_be()? as u64)
}

fn read_f32(reader: &mut Reader<'_>) -> Result<f32, RegionCheckpointError> {
    Ok(f32::from_bits(read_u32(reader)?))
}

fn read_f64(reader: &mut Reader<'_>) -> Result<f64, RegionCheckpointError> {
    Ok(f64::from_bits(read_u64(reader)?))
}

fn read_block_pos(reader: &mut Reader<'_>) -> Result<BlockPos, RegionCheckpointError> {
    let x = reader.i32_be()?;
    let y = reader.i32_be()?;
    let z = reader.i32_be()?;
    Ok(BlockPos { x, y, z })
}

fn read_stack(reader: &mut Reader<'_>) -> Result<StoredStack, RegionCheckpointError> {
    let item = read_u32(reader)?;
    let count = read_u32(reader)?;
    let wear = match read_u8(reader)? {
        0 => None,
        1 => {
            let damage = read_u32(reader)?;
            let maximum = read_u32(reader)?;
            Some(StoredToolWear { damage, maximum })
        }
        _ => return Err(RegionCheckpointError::InvalidTag),
    };
    Ok(StoredStack { item, count, wear })
}

fn read_opt_stack(reader: &mut Reader<'_>) -> Result<Option<StoredStack>, RegionCheckpointError> {
    match read_u8(reader)? {
        0 => Ok(None),
        1 => Ok(Some(read_stack(reader)?)),
        _ => Err(RegionCheckpointError::InvalidTag),
    }
}

fn read_motion(
    reader: &mut Reader<'_>,
) -> Result<Option<StoredRegionMotion>, RegionCheckpointError> {
    match read_u8(reader)? {
        0 => Ok(None),
        1 => {
            let position = [read_f64(reader)?, read_f64(reader)?, read_f64(reader)?];
            let vertical_velocity = read_f64(reader)?;
            let flags = read_u8(reader)?;
            if flags & !ALL_MOTION_FLAGS != 0 {
                return Err(RegionCheckpointError::InvalidMotionFlags);
            }
            let jump_delay = read_u8(reader)?;
            Ok(Some(StoredRegionMotion {
                position,
                vertical_velocity,
                grounded: (flags & MOTION_FLAG_GROUNDED) != 0,
                jump_held: (flags & MOTION_FLAG_JUMP_HELD) != 0,
                jump_delay,
                crouching: (flags & MOTION_FLAG_CROUCHING) != 0,
                sprinting: (flags & MOTION_FLAG_SPRINTING) != 0,
                jump_requested: (flags & MOTION_FLAG_JUMP_REQUESTED) != 0,
            }))
        }
        _ => Err(RegionCheckpointError::InvalidTag),
    }
}

pub fn decode_region_checkpoint(bytes: &[u8]) -> Result<RegionCheckpointV1, RegionCheckpointError> {
    if bytes.len() < HEADER_BYTES {
        return Err(RegionCheckpointError::Truncated);
    }
    if &bytes[..5] != REGION_CHECKPOINT_MAGIC {
        return Err(RegionCheckpointError::InvalidMagic);
    }
    let generation = u64::from_be_bytes([
        bytes[5], bytes[6], bytes[7], bytes[8], bytes[9], bytes[10], bytes[11], bytes[12],
    ]);
    let payload_len = usize::try_from(u32::from_be_bytes([
        bytes[13], bytes[14], bytes[15], bytes[16],
    ]))
    .map_err(|_| RegionCheckpointError::SizeOverflow)?;
    if payload_len > MAX_REGION_CHECKPOINT_BYTES {
        return Err(RegionCheckpointError::ByteLimit);
    }
    let expected_crc = u32::from_be_bytes([bytes[17], bytes[18], bytes[19], bytes[20]]);
    let payload = &bytes[HEADER_BYTES..];
    if payload.len() < payload_len {
        return Err(RegionCheckpointError::Truncated);
    }
    if payload.len() != payload_len {
        return Err(RegionCheckpointError::PayloadLengthMismatch);
    }
    let actual_crc = header_and_payload_crc32(&bytes[..17], payload);
    if actual_crc != expected_crc {
        return Err(RegionCheckpointError::CrcMismatch {
            expected: expected_crc,
            actual: actual_crc,
        });
    }

    let mut reader = Reader::new(payload);
    let seed = reader.i64_be()?;
    let center = ChunkPos {
        x: reader.i32_be()?,
        z: reader.i32_be()?,
    };
    let world_revision = read_u64(&mut reader)?;
    let uuid_slice = reader.take(16, 16)?;
    let mut player_uuid = [0u8; 16];
    player_uuid.copy_from_slice(uuid_slice);
    let actor_position = read_block_pos(&mut reader)?;
    let selected_slot = read_u8(&mut reader)?;
    let rotation = [read_f32(&mut reader)?, read_f32(&mut reader)?];
    let motion = read_motion(&mut reader)?;
    let inventory_max_count = read_u32(&mut reader)?;
    let mut slots: [Option<StoredStack>; REGION_INVENTORY_SLOTS] = [None; REGION_INVENTORY_SLOTS];
    for slot in &mut slots {
        *slot = read_opt_stack(&mut reader)?;
    }
    let cursor = read_opt_stack(&mut reader)?;
    let ground_revision = read_u64(&mut reader)?;
    let ground_tick = read_u64(&mut reader)?;
    let ground_next_id = read_u64(&mut reader)?;
    let ground_count =
        usize::try_from(read_u32(&mut reader)?).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    if ground_count > MAX_REGION_GROUND_ITEMS {
        return Err(RegionCheckpointError::GroundItemLimit);
    }
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(ground_count)
        .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
    for _ in 0..ground_count {
        let id = read_u64(&mut reader)?;
        let position = read_block_pos(&mut reader)?;
        let stack = read_stack(&mut reader)?;
        let available_at = read_u64(&mut reader)?;
        entries.push(StoredRegionGroundItem {
            id,
            position,
            stack,
            available_at,
        });
    }
    let ledger = StoredRegionLedger {
        material_state: read_u32(&mut reader)?,
        resource_item: read_u32(&mut reader)?,
        resource_stack_limit: read_u32(&mut reader)?,
        tool_item: read_u32(&mut reader)?,
        tool_durability: read_u32(&mut reader)?,
        revision: read_u64(&mut reader)?,
        material_budget: read_u64(&mut reader)?,
        destroyed_material: read_u64(&mut reader)?,
        tool_budget: read_u64(&mut reader)?,
        spent_wear: read_u64(&mut reader)?,
        broken_tools: read_u64(&mut reader)?,
        issued_wear: read_u64(&mut reader)?,
        broken_wear: read_u64(&mut reader)?,
    };
    let delta_count =
        usize::try_from(read_u32(&mut reader)?).map_err(|_| RegionCheckpointError::SizeOverflow)?;
    if delta_count > MAX_REGION_DELTAS {
        return Err(RegionCheckpointError::BlockDeltaLimit);
    }
    // Check lower bound (16 bytes per block delta) before reserving memory.
    let minimum_delta_bytes = delta_count
        .checked_mul(16)
        .ok_or(RegionCheckpointError::SizeOverflow)?;
    if minimum_delta_bytes > reader.remaining().len() {
        return Err(RegionCheckpointError::Truncated);
    }
    let mut block_deltas = Vec::new();
    block_deltas
        .try_reserve_exact(delta_count)
        .map_err(|_| RegionCheckpointError::AllocationCapacity)?;
    for _ in 0..delta_count {
        let pos = read_block_pos(&mut reader)?;
        let state = BlockState(read_u32(&mut reader)?);
        block_deltas.push((pos, state));
    }
    if !reader.remaining().is_empty() {
        return Err(RegionCheckpointError::TrailingBytes);
    }

    let checkpoint = RegionCheckpointV1 {
        generation,
        seed,
        center,
        world_revision,
        player_uuid,
        actor_position,
        selected_slot,
        rotation,
        motion,
        inventory_max_count,
        slots,
        cursor,
        ground: StoredRegionGround {
            revision: ground_revision,
            tick: ground_tick,
            next_id: ground_next_id,
            entries,
        },
        ledger,
        block_deltas,
    };
    validate_checkpoint(&checkpoint)?;
    Ok(checkpoint)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_checkpoint() -> RegionCheckpointV1 {
        let mut slots = [None; REGION_INVENTORY_SLOTS];
        slots[0] = Some(StoredStack {
            item: 42,
            count: 1,
            wear: Some(StoredToolWear {
                damage: 7,
                maximum: 59,
            }),
        });
        slots[3] = Some(StoredStack {
            item: 17,
            count: 64,
            wear: None,
        });
        RegionCheckpointV1 {
            generation: 1,
            seed: -123_456_789,
            center: ChunkPos { x: -2, z: 5 },
            world_revision: 99,
            player_uuid: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
            actor_position: BlockPos { x: 8, y: 65, z: -3 },
            selected_slot: 3,
            rotation: [-135.5, 22.25],
            motion: Some(StoredRegionMotion {
                position: [8.5, 65.0, -2.5],
                vertical_velocity: -0.0784,
                grounded: true,
                jump_held: false,
                jump_delay: 4,
                crouching: true,
                sprinting: false,
                jump_requested: true,
            }),
            inventory_max_count: 64,
            slots,
            cursor: Some(StoredStack {
                item: 99,
                count: 3,
                wear: None,
            }),
            ground: StoredRegionGround {
                revision: 12,
                tick: 400,
                next_id: 2,
                entries: vec![StoredRegionGroundItem {
                    id: 1,
                    position: BlockPos { x: 9, y: 65, z: -3 },
                    stack: StoredStack {
                        item: 17,
                        count: 2,
                        wear: None,
                    },
                    available_at: 420,
                }],
            },
            ledger: StoredRegionLedger {
                material_state: 10,
                resource_item: 17,
                resource_stack_limit: 64,
                tool_item: 42,
                tool_durability: 59,
                revision: 15,
                material_budget: 100,
                destroyed_material: 12,
                tool_budget: 200,
                spent_wear: 7,
                broken_tools: 1,
                issued_wear: 59,
                broken_wear: 59,
            },
            block_deltas: vec![
                (BlockPos { x: -1, y: 64, z: 0 }, BlockState(0)),
                (BlockPos { x: -1, y: 65, z: 0 }, BlockState(9)),
                (BlockPos { x: 2, y: 63, z: -4 }, BlockState(12)),
            ],
        }
    }

    #[test]
    fn crc32_matches_ieee_check_vector() {
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn encode_decode_roundtrip() -> Result<(), String> {
        let checkpoint = sample_checkpoint();
        let encoded = encode_region_checkpoint(&checkpoint).map_err(|e| format!("{e:?}"))?;
        let decoded = decode_region_checkpoint(&encoded).map_err(|e| format!("{e:?}"))?;
        if decoded != checkpoint {
            return Err("decoded checkpoint mismatch".into());
        }
        Ok(())
    }

    #[test]
    fn bit_flip_fails_crc_check() -> Result<(), String> {
        let checkpoint = sample_checkpoint();
        let mut encoded = encode_region_checkpoint(&checkpoint).map_err(|e| format!("{e:?}"))?;
        let last = encoded.len() - 1;
        encoded[last] ^= 0x01;
        assert!(matches!(
            decode_region_checkpoint(&encoded),
            Err(RegionCheckpointError::CrcMismatch { .. })
        ));
        let mut header_corrupt =
            encode_region_checkpoint(&checkpoint).map_err(|e| format!("{e:?}"))?;
        header_corrupt[6] ^= 0x01;
        assert!(matches!(
            decode_region_checkpoint(&header_corrupt),
            Err(RegionCheckpointError::CrcMismatch { .. })
        ));
        Ok(())
    }

    #[test]
    fn truncation_and_trailing_bytes_fail_closed() -> Result<(), String> {
        let checkpoint = sample_checkpoint();
        let encoded = encode_region_checkpoint(&checkpoint).map_err(|e| format!("{e:?}"))?;
        assert!(matches!(
            decode_region_checkpoint(&encoded[..encoded.len() - 1]),
            Err(RegionCheckpointError::Truncated)
        ));
        let mut with_trailing = encoded.clone();
        with_trailing.push(0);
        assert!(matches!(
            decode_region_checkpoint(&with_trailing),
            Err(RegionCheckpointError::PayloadLengthMismatch)
        ));
        Ok(())
    }

    #[test]
    fn rejects_unsorted_and_duplicate_block_deltas() {
        let mut unsorted = sample_checkpoint();
        unsorted.block_deltas.swap(0, 1);
        assert_eq!(
            encode_region_checkpoint(&unsorted),
            Err(RegionCheckpointError::UnsortedBlockDeltas)
        );

        let mut duplicate = sample_checkpoint();
        duplicate.block_deltas[1].0 = duplicate.block_deltas[0].0;
        assert_eq!(
            encode_region_checkpoint(&duplicate),
            Err(RegionCheckpointError::DuplicateBlockDelta)
        );
    }

    #[test]
    fn rejects_invalid_fields_on_encode_and_decode() -> Result<(), String> {
        let mut zero_gen = sample_checkpoint();
        zero_gen.generation = 0;
        assert_eq!(
            encode_region_checkpoint(&zero_gen),
            Err(RegionCheckpointError::InvalidGeneration)
        );

        let mut bad_slot = sample_checkpoint();
        bad_slot.selected_slot = 9;
        assert_eq!(
            encode_region_checkpoint(&bad_slot),
            Err(RegionCheckpointError::InvalidSelectedSlot)
        );

        let mut bad_pitch = sample_checkpoint();
        bad_pitch.rotation = [0.0, 90.5];
        assert_eq!(
            encode_region_checkpoint(&bad_pitch),
            Err(RegionCheckpointError::InvalidRotation)
        );

        let mut nan_motion = sample_checkpoint();
        if let Some(motion) = &mut nan_motion.motion {
            motion.position[1] = f64::NAN;
        }
        assert_eq!(
            encode_region_checkpoint(&nan_motion),
            Err(RegionCheckpointError::InvalidMotion)
        );

        let mut bad_stack = sample_checkpoint();
        bad_stack.slots[1] = Some(StoredStack {
            item: 1,
            count: 2,
            wear: Some(StoredToolWear {
                damage: 0,
                maximum: 10,
            }),
        });
        assert_eq!(
            encode_region_checkpoint(&bad_stack),
            Err(RegionCheckpointError::InvalidStack)
        );
        Ok(())
    }
}
