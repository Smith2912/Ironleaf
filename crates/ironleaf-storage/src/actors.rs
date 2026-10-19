//! Original internal actor record, unrelated to game saves or player identities.
use ironleaf_model::BlockPos;
use ironleaf_wire::{WireError, primitive::Reader};

const MAGIC: &[u8; 4] = b"ILAR";
const LEGACY_VERSION: u8 = 1;
const TOOL_VERSION: u8 = 2;
const HEADER: usize = 9;
const ACTOR_BYTES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorRecordLimits {
    pub maximum_bytes: usize,
    pub maximum_actors: usize,
    pub maximum_slots_per_actor: usize,
    pub maximum_total_slots: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredStack {
    pub item: u32,
    pub count: u32,
    pub wear: Option<StoredToolWear>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredToolWear {
    pub damage: u32,
    pub maximum: u32,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredActor {
    pub slot: u32,
    pub revision: u64,
    pub position: BlockPos,
    pub maximum_stack_count: u32,
    pub inventory: Vec<Option<StoredStack>>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActorRecord {
    pub entries: Vec<StoredActor>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorRecordError {
    Wire(WireError),
    ByteLimit,
    ActorLimit,
    SlotLimit,
    TotalSlotLimit,
    SizeOverflow,
    AllocationCapacity,
    InvalidMagic,
    UnsupportedVersion(u8),
    DuplicateSlot,
    NonCanonicalOrder,
    InvalidMaximumCount,
    InvalidCount,
    InvalidPresence(u8),
    InvalidWearPresence(u8),
    InvalidToolWear,
    InvalidToolCount,
    NonCanonicalToolVersion,
    TrailingData,
}
impl From<WireError> for ActorRecordError {
    fn from(error: WireError) -> Self {
        Self::Wire(error)
    }
}

fn add(value: usize, increment: usize) -> Result<usize, ActorRecordError> {
    value
        .checked_add(increment)
        .ok_or(ActorRecordError::SizeOverflow)
}
fn order(slot: u32, previous: Option<u32>) -> Result<(), ActorRecordError> {
    if let Some(previous) = previous {
        if slot == previous {
            return Err(ActorRecordError::DuplicateSlot);
        }
        if slot < previous {
            return Err(ActorRecordError::NonCanonicalOrder);
        }
    }
    Ok(())
}
fn count(count: u32, maximum: u32) -> Result<(), ActorRecordError> {
    if count == 0 || count > maximum {
        return Err(ActorRecordError::InvalidCount);
    }
    Ok(())
}
fn tool_wear(stack: StoredStack) -> Result<(), ActorRecordError> {
    if let Some(wear) = stack.wear {
        if wear.maximum == 0 || wear.damage >= wear.maximum {
            return Err(ActorRecordError::InvalidToolWear);
        }
        if stack.count != 1 {
            return Err(ActorRecordError::InvalidToolCount);
        }
    }
    Ok(())
}
fn version(record: &ActorRecord) -> u8 {
    if record.entries.iter().any(|actor| {
        actor
            .inventory
            .iter()
            .flatten()
            .any(|stack| stack.wear.is_some())
    }) {
        TOOL_VERSION
    } else {
        LEGACY_VERSION
    }
}
fn slots(
    length: usize,
    total: &mut usize,
    limits: ActorRecordLimits,
) -> Result<(), ActorRecordError> {
    if length > limits.maximum_slots_per_actor {
        return Err(ActorRecordError::SlotLimit);
    }
    *total = add(*total, length)?;
    if *total > limits.maximum_total_slots {
        return Err(ActorRecordError::TotalSlotLimit);
    }
    Ok(())
}

/// Complete shape/size validation without allocation; returns exact encoded bytes.
pub fn validate_actor_record(
    record: &ActorRecord,
    limits: ActorRecordLimits,
) -> Result<usize, ActorRecordError> {
    if record.entries.len() > limits.maximum_actors {
        return Err(ActorRecordError::ActorLimit);
    }
    u32::try_from(record.entries.len()).map_err(|_| ActorRecordError::SizeOverflow)?;
    let mut size = HEADER;
    let mut total_slots = 0;
    let mut previous = None;
    for actor in &record.entries {
        order(actor.slot, previous)?;
        previous = Some(actor.slot);
        if actor.maximum_stack_count == 0 {
            return Err(ActorRecordError::InvalidMaximumCount);
        }
        u32::try_from(actor.inventory.len()).map_err(|_| ActorRecordError::SizeOverflow)?;
        slots(actor.inventory.len(), &mut total_slots, limits)?;
    }
    // Shape bounds precede any complete inventory scan, including the canonical
    // version prepass. No allocation occurs until all size/value checks pass.
    let version = version(record);
    for actor in &record.entries {
        size = add(size, ACTOR_BYTES)?;
        for stack in &actor.inventory {
            size = add(size, 1)?;
            if let Some(stack) = stack {
                count(stack.count, actor.maximum_stack_count)?;
                tool_wear(*stack)?;
                size = add(size, 8)?;
                if version == TOOL_VERSION {
                    size = add(size, 1 + if stack.wear.is_some() { 8 } else { 0 })?;
                }
            }
        }
    }
    if size > limits.maximum_bytes {
        return Err(ActorRecordError::ByteLimit);
    }
    Ok(size)
}

pub fn encode_actor_record(
    record: &ActorRecord,
    limits: ActorRecordLimits,
) -> Result<Vec<u8>, ActorRecordError> {
    let size = validate_actor_record(record, limits)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(size)
        .map_err(|_| ActorRecordError::AllocationCapacity)?;
    output.extend_from_slice(MAGIC);
    let version = version(record);
    output.push(version);
    output.extend_from_slice(&(record.entries.len() as u32).to_be_bytes());
    for actor in &record.entries {
        output.extend_from_slice(&actor.slot.to_be_bytes());
        output.extend_from_slice(&actor.revision.to_be_bytes());
        for coordinate in [actor.position.x, actor.position.y, actor.position.z] {
            output.extend_from_slice(&coordinate.to_be_bytes());
        }
        output.extend_from_slice(&actor.maximum_stack_count.to_be_bytes());
        output.extend_from_slice(&(actor.inventory.len() as u32).to_be_bytes());
        for stack in &actor.inventory {
            match stack {
                None => output.push(0),
                Some(stack) => {
                    output.push(1);
                    output.extend_from_slice(&stack.item.to_be_bytes());
                    output.extend_from_slice(&stack.count.to_be_bytes());
                    if version == TOOL_VERSION {
                        match stack.wear {
                            None => output.push(0),
                            Some(wear) => {
                                output.push(1);
                                output.extend_from_slice(&wear.damage.to_be_bytes());
                                output.extend_from_slice(&wear.maximum.to_be_bytes());
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(output)
}

fn u32_field(reader: &mut Reader<'_>) -> Result<u32, ActorRecordError> {
    Ok(reader.i32_be()? as u32)
}
fn header(
    reader: &mut Reader<'_>,
    limits: ActorRecordLimits,
) -> Result<(u8, usize), ActorRecordError> {
    if reader.take(4, 4)? != MAGIC {
        return Err(ActorRecordError::InvalidMagic);
    }
    let version = reader.take(1, 1)?[0];
    if version != LEGACY_VERSION && version != TOOL_VERSION {
        return Err(ActorRecordError::UnsupportedVersion(version));
    }
    let count = usize::try_from(u32_field(reader)?).map_err(|_| ActorRecordError::SizeOverflow)?;
    if count > limits.maximum_actors {
        return Err(ActorRecordError::ActorLimit);
    }
    let minimum = count
        .checked_mul(ACTOR_BYTES)
        .ok_or(ActorRecordError::SizeOverflow)?;
    if minimum > reader.remaining().len() {
        return Err(ActorRecordError::Wire(WireError::Incomplete));
    }
    Ok((version, count))
}
fn actor_fields(
    reader: &mut Reader<'_>,
) -> Result<(u32, u64, BlockPos, u32, usize), ActorRecordError> {
    let slot = u32_field(reader)?;
    let revision = reader.i64_be()? as u64;
    let position = BlockPos {
        x: reader.i32_be()?,
        y: reader.i32_be()?,
        z: reader.i32_be()?,
    };
    let maximum = u32_field(reader)?;
    if maximum == 0 {
        return Err(ActorRecordError::InvalidMaximumCount);
    }
    let length = usize::try_from(u32_field(reader)?).map_err(|_| ActorRecordError::SizeOverflow)?;
    Ok((slot, revision, position, maximum, length))
}
pub(crate) fn read_stored_stack(
    reader: &mut Reader<'_>,
    maximum: u32,
    version: u8,
) -> Result<Option<StoredStack>, ActorRecordError> {
    match reader.take(1, 1)?[0] {
        0 => Ok(None),
        1 => {
            let item = u32_field(reader)?;
            let count_value = u32_field(reader)?;
            count(count_value, maximum)?;
            let wear = if version == TOOL_VERSION {
                match reader.take(1, 1)?[0] {
                    0 => None,
                    1 => Some(StoredToolWear {
                        damage: u32_field(reader)?,
                        maximum: u32_field(reader)?,
                    }),
                    other => return Err(ActorRecordError::InvalidWearPresence(other)),
                }
            } else {
                None
            };
            let stack = StoredStack {
                item,
                count: count_value,
                wear,
            };
            tool_wear(stack)?;
            Ok(Some(stack))
        }
        other => Err(ActorRecordError::InvalidPresence(other)),
    }
}

/// Validate the entire byte record and all nested counts before any allocation.
/// Complete validation of encoded actor bytes without allocation.
pub fn validate_encoded_actor_record(
    input: &[u8],
    limits: ActorRecordLimits,
) -> Result<(), ActorRecordError> {
    scan(input, limits)
}

fn scan(input: &[u8], limits: ActorRecordLimits) -> Result<(), ActorRecordError> {
    if input.len() > limits.maximum_bytes {
        return Err(ActorRecordError::ByteLimit);
    }
    let mut reader = Reader::new(input);
    let (version, actor_count) = header(&mut reader, limits)?;
    let mut total_slots = 0;
    let mut previous = None;
    let mut has_wear = false;
    for _ in 0..actor_count {
        let (slot, _, _, maximum, length) = actor_fields(&mut reader)?;
        order(slot, previous)?;
        previous = Some(slot);
        slots(length, &mut total_slots, limits)?;
        if length > reader.remaining().len() {
            return Err(ActorRecordError::Wire(WireError::Incomplete));
        }
        for _ in 0..length {
            has_wear |= read_stored_stack(&mut reader, maximum, version)?
                .is_some_and(|stack| stack.wear.is_some());
        }
    }
    if !reader.remaining().is_empty() {
        return Err(ActorRecordError::TrailingData);
    }
    if version == TOOL_VERSION && !has_wear {
        return Err(ActorRecordError::NonCanonicalToolVersion);
    }
    Ok(())
}

pub fn decode_actor_record(
    input: &[u8],
    limits: ActorRecordLimits,
) -> Result<ActorRecord, ActorRecordError> {
    scan(input, limits)?;
    let mut reader = Reader::new(input);
    let (version, actor_count) = header(&mut reader, limits)?;
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(actor_count)
        .map_err(|_| ActorRecordError::AllocationCapacity)?;
    for _ in 0..actor_count {
        let (slot, revision, position, maximum_stack_count, length) = actor_fields(&mut reader)?;
        let mut inventory = Vec::new();
        inventory
            .try_reserve_exact(length)
            .map_err(|_| ActorRecordError::AllocationCapacity)?;
        for _ in 0..length {
            inventory.push(read_stored_stack(
                &mut reader,
                maximum_stack_count,
                version,
            )?);
        }
        entries.push(StoredActor {
            slot,
            revision,
            position,
            maximum_stack_count,
            inventory,
        });
    }
    Ok(ActorRecord { entries })
}
