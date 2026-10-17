//! Original single-chunk world/actor/identity body, without auth or durability proof.
use crate::actors::{
    ActorRecord, ActorRecordError, ActorRecordLimits, decode_actor_record, encode_actor_record,
    validate_actor_record, validate_encoded_actor_record,
};
use ironleaf_model::{BlockPos, ChunkPos};
use ironleaf_wire::{WireError, primitive::Reader};
use ironleaf_world::{
    ChunkSnapshot, chunk_position,
    snapshot::{
        CodecError, SnapshotLimits, decode_snapshot, encode_snapshot, validate_encoded_snapshot,
        validate_snapshot,
    },
};

const MAGIC: &[u8; 4] = b"ILPR";
const VERSION: u8 = 1;
const HEADER_BYTES: usize = 33;
const IDENTITY_BYTES: usize = 28;
pub const MAXIMUM_PLAYABLE_BYTES: usize = 1_048_576;
pub const MAXIMUM_PLAYABLE_IDENTITIES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdentityEntry {
    pub key: [u8; 16],
    pub slot: u32,
    pub revision: u64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayableRecord {
    pub world_id: [u8; 16],
    pub world: ChunkSnapshot,
    pub actors: ActorRecord,
    pub identities: Vec<IdentityEntry>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayableLimits {
    pub maximum_bytes: usize,
    pub maximum_identities: usize,
    pub world: SnapshotLimits,
    pub actors: ActorRecordLimits,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayableError {
    InvalidLimits,
    ByteLimit,
    IdentityLimit,
    SizeOverflow,
    AllocationCapacity,
    InvalidMagic,
    UnsupportedVersion(u8),
    TrailingData,
    DuplicateIdentity,
    NonCanonicalIdentityOrder,
    DuplicateActor,
    IncompleteAssociations,
    StaleAssociation,
    CoordinateOverflow,
    ActorOutsideWorld,
    InvalidActorSlot,
    World(CodecError),
    Actors(ActorRecordError),
    Wire(WireError),
}
impl From<WireError> for PlayableError {
    fn from(error: WireError) -> Self {
        Self::Wire(error)
    }
}
fn policy(limits: PlayableLimits) -> Result<(), PlayableError> {
    if limits.maximum_bytes > MAXIMUM_PLAYABLE_BYTES
        || limits.maximum_identities > MAXIMUM_PLAYABLE_IDENTITIES
        || limits.world.maximum_bytes > MAXIMUM_PLAYABLE_BYTES
        || limits.world.maximum_entries > 4096
        || limits.actors.maximum_bytes > MAXIMUM_PLAYABLE_BYTES
        || limits.actors.maximum_actors > MAXIMUM_PLAYABLE_IDENTITIES
        || limits.actors.maximum_slots_per_actor > 4096
        || limits.actors.maximum_total_slots > 4096
    {
        return Err(PlayableError::InvalidLimits);
    }
    Ok(())
}
fn extent(position: ChunkPos) -> Result<(), PlayableError> {
    for coordinate in [position.x, position.z] {
        let base = i64::from(coordinate) * 16;
        i32::try_from(base).map_err(|_| PlayableError::CoordinateOverflow)?;
        i32::try_from(base + 15).map_err(|_| PlayableError::CoordinateOverflow)?;
    }
    Ok(())
}
fn identities(count: usize, limits: PlayableLimits) -> Result<usize, PlayableError> {
    if count > limits.maximum_identities {
        return Err(PlayableError::IdentityLimit);
    }
    count
        .checked_mul(IDENTITY_BYTES)
        .ok_or(PlayableError::SizeOverflow)
}
fn key_order(key: [u8; 16], previous: Option<[u8; 16]>) -> Result<(), PlayableError> {
    match previous {
        Some(previous) if previous == key => Err(PlayableError::DuplicateIdentity),
        Some(previous) if previous > key => Err(PlayableError::NonCanonicalIdentityOrder),
        _ => Ok(()),
    }
}
fn size(
    world: usize,
    actors: usize,
    ids: usize,
    limits: PlayableLimits,
) -> Result<usize, PlayableError> {
    let size = HEADER_BYTES
        .checked_add(world)
        .and_then(|size| size.checked_add(actors))
        .and_then(|size| size.checked_add(ids))
        .ok_or(PlayableError::SizeOverflow)?;
    if size > limits.maximum_bytes {
        return Err(PlayableError::ByteLimit);
    }
    Ok(size)
}

/// Validate complete bounded shape and bijection without allocating or sorting.
pub fn validate_playable_record(
    record: &PlayableRecord,
    limits: PlayableLimits,
) -> Result<usize, PlayableError> {
    policy(limits)?;
    let id_bytes = identities(record.identities.len(), limits)?;
    let world_bytes =
        validate_snapshot(&record.world, limits.world).map_err(PlayableError::World)?;
    let actor_bytes =
        validate_actor_record(&record.actors, limits.actors).map_err(PlayableError::Actors)?;
    let size = size(world_bytes, actor_bytes, id_bytes, limits)?;
    extent(record.world.position)?;
    if record.identities.len() != record.actors.entries.len() {
        return Err(PlayableError::IncompleteAssociations);
    }
    for actor in &record.actors.entries {
        if actor.slot >= MAXIMUM_PLAYABLE_IDENTITIES as u32 {
            return Err(PlayableError::InvalidActorSlot);
        }
        if chunk_position(actor.position) != record.world.position {
            return Err(PlayableError::ActorOutsideWorld);
        }
    }
    let mut previous = None;
    for (index, entry) in record.identities.iter().enumerate() {
        key_order(entry.key, previous)?;
        previous = Some(entry.key);
        if record.identities[..index]
            .iter()
            .any(|prior| prior.slot == entry.slot)
        {
            return Err(PlayableError::DuplicateActor);
        }
        if !record
            .actors
            .entries
            .iter()
            .any(|actor| actor.slot == entry.slot && actor.revision == entry.revision)
        {
            return Err(PlayableError::StaleAssociation);
        }
    }
    Ok(size)
}

pub fn encode_playable_record(
    record: &PlayableRecord,
    limits: PlayableLimits,
) -> Result<Vec<u8>, PlayableError> {
    let size = validate_playable_record(record, limits)?;
    let world = encode_snapshot(&record.world, limits.world).map_err(PlayableError::World)?;
    let actors =
        encode_actor_record(&record.actors, limits.actors).map_err(PlayableError::Actors)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(size)
        .map_err(|_| PlayableError::AllocationCapacity)?;
    output.extend_from_slice(MAGIC);
    output.push(VERSION);
    output.extend_from_slice(&record.world_id);
    output.extend_from_slice(&(world.len() as u32).to_be_bytes());
    output.extend_from_slice(&world);
    output.extend_from_slice(&(actors.len() as u32).to_be_bytes());
    output.extend_from_slice(&actors);
    output.extend_from_slice(&(record.identities.len() as u32).to_be_bytes());
    for entry in &record.identities {
        output.extend_from_slice(&entry.key);
        output.extend_from_slice(&entry.slot.to_be_bytes());
        output.extend_from_slice(&entry.revision.to_be_bytes());
    }
    Ok(output)
}
fn u32_field(reader: &mut Reader<'_>) -> Result<u32, PlayableError> {
    Ok(reader.i32_be()? as u32)
}
fn field<const N: usize>(input: &[u8], offset: usize) -> Result<[u8; N], PlayableError> {
    let end = offset.checked_add(N).ok_or(PlayableError::SizeOverflow)?;
    input
        .get(offset..end)
        .ok_or(PlayableError::Wire(WireError::Incomplete))?
        .try_into()
        .map_err(|_| PlayableError::Wire(WireError::Incomplete))
}
fn raw_identity(input: &[u8]) -> Result<IdentityEntry, PlayableError> {
    Ok(IdentityEntry {
        key: field(input, 0)?,
        slot: u32::from_be_bytes(field(input, 16)?),
        revision: u64::from_be_bytes(field(input, 20)?),
    })
}
struct Parts<'a> {
    world_id: [u8; 16],
    world: &'a [u8],
    actors: &'a [u8],
    identities: &'a [u8],
}

/// Scan every nested field and cross-record association before decode allocations.
fn scan(input: &[u8], limits: PlayableLimits) -> Result<Parts<'_>, PlayableError> {
    policy(limits)?;
    if input.len() > limits.maximum_bytes {
        return Err(PlayableError::ByteLimit);
    }
    let mut reader = Reader::new(input);
    if reader.take(4, 4)? != MAGIC {
        return Err(PlayableError::InvalidMagic);
    }
    let version = reader.take(1, 1)?[0];
    if version != VERSION {
        return Err(PlayableError::UnsupportedVersion(version));
    }
    let world_id = field(reader.take(16, 16)?, 0)?;
    let world_length =
        usize::try_from(u32_field(&mut reader)?).map_err(|_| PlayableError::SizeOverflow)?;
    let world = reader.take(world_length, limits.world.maximum_bytes)?;
    let actor_length =
        usize::try_from(u32_field(&mut reader)?).map_err(|_| PlayableError::SizeOverflow)?;
    let actors = reader.take(actor_length, limits.actors.maximum_bytes)?;
    let count =
        usize::try_from(u32_field(&mut reader)?).map_err(|_| PlayableError::SizeOverflow)?;
    let identities = reader.take(identities(count, limits)?, limits.maximum_bytes)?;
    if !reader.remaining().is_empty() {
        return Err(PlayableError::TrailingData);
    }
    validate_encoded_snapshot(world, limits.world).map_err(PlayableError::World)?;
    validate_encoded_actor_record(actors, limits.actors).map_err(PlayableError::Actors)?;
    let position = ChunkPos {
        x: i32::from_be_bytes(field(world, 8)?),
        z: i32::from_be_bytes(field(world, 12)?),
    };
    extent(position)?;
    // Fixed stack staging only; no heap allocation during cross-reference checks.
    let mut actor_keys = [None; MAXIMUM_PLAYABLE_IDENTITIES];
    let mut actor_reader = Reader::new(actors);
    actor_reader.take(5, 5)?;
    let actor_count =
        usize::try_from(u32_field(&mut actor_reader)?).map_err(|_| PlayableError::SizeOverflow)?;
    if count != actor_count {
        return Err(PlayableError::IncompleteAssociations);
    }
    for target in &mut actor_keys[..actor_count] {
        let slot = u32_field(&mut actor_reader)?;
        if slot >= MAXIMUM_PLAYABLE_IDENTITIES as u32 {
            return Err(PlayableError::InvalidActorSlot);
        }
        let revision = actor_reader.i64_be()? as u64;
        let actor_position = BlockPos {
            x: actor_reader.i32_be()?,
            y: actor_reader.i32_be()?,
            z: actor_reader.i32_be()?,
        };
        if chunk_position(actor_position) != position {
            return Err(PlayableError::ActorOutsideWorld);
        }
        u32_field(&mut actor_reader)?;
        let slots = usize::try_from(u32_field(&mut actor_reader)?)
            .map_err(|_| PlayableError::SizeOverflow)?;
        for _ in 0..slots {
            if actor_reader.take(1, 1)?[0] == 1 {
                actor_reader.take(8, 8)?;
            }
        }
        *target = Some((slot, revision));
    }
    let mut previous = None;
    for (index, raw) in identities.chunks_exact(IDENTITY_BYTES).enumerate() {
        let entry = raw_identity(raw)?;
        key_order(entry.key, previous)?;
        previous = Some(entry.key);
        for prior in identities[..index * IDENTITY_BYTES].chunks_exact(IDENTITY_BYTES) {
            if raw_identity(prior)?.slot == entry.slot {
                return Err(PlayableError::DuplicateActor);
            }
        }
        if !actor_keys[..actor_count].contains(&Some((entry.slot, entry.revision))) {
            return Err(PlayableError::StaleAssociation);
        }
    }
    Ok(Parts {
        world_id,
        world,
        actors,
        identities,
    })
}

pub fn validate_encoded_playable_record(
    input: &[u8],
    limits: PlayableLimits,
) -> Result<(), PlayableError> {
    scan(input, limits).map(|_| ())
}
pub fn decode_playable_record(
    input: &[u8],
    limits: PlayableLimits,
) -> Result<PlayableRecord, PlayableError> {
    let parts = scan(input, limits)?;
    let world = decode_snapshot(parts.world, limits.world).map_err(PlayableError::World)?;
    let actors = decode_actor_record(parts.actors, limits.actors).map_err(PlayableError::Actors)?;
    let mut identities = Vec::new();
    identities
        .try_reserve_exact(parts.identities.len() / IDENTITY_BYTES)
        .map_err(|_| PlayableError::AllocationCapacity)?;
    for raw in parts.identities.chunks_exact(IDENTITY_BYTES) {
        identities.push(raw_identity(raw)?);
    }
    Ok(PlayableRecord {
        world_id: parts.world_id,
        world,
        actors,
        identities,
    })
}
