//! Original coherent single-chunk world/actor/identity/motion record.
//! Versioned motion custody supplies no authentication, physics or durability proof.
use crate::actors::{
    ActorRecord, ActorRecordError, ActorRecordLimits, decode_actor_record, encode_actor_record,
    validate_actor_record, validate_encoded_actor_record,
};
use crate::resources::{self, ResourceRecordError, StoredResources};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_wire::{WireError, primitive::Reader};
use ironleaf_world::{
    ChunkSnapshot, chunk_position,
    snapshot::{
        CodecError, SnapshotLimits, decode_snapshot, encode_snapshot, validate_encoded_snapshot,
        validate_snapshot,
    },
};

const MAGIC: &[u8; 4] = b"ILPR";
const LEGACY_VERSION: u8 = 1;
const LEGACY_MOTION_VERSION: u8 = 2;
const LEGACY_RESOURCE_VERSION: u8 = 3;
const MOTION_VERSION: u8 = 4;
const RESOURCE_VERSION: u8 = 5;
const LEGACY_MOTION_BYTES: usize = 45;
const MOTION_BYTES: usize = 46;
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
/// Exact original motion custody associated with one actor and its identity.
/// Flags: grounded, previous-tick jump held, crouching, sprinting, jump requested.
/// These persisted values grant neither protocol nor movement authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionEntry {
    pub slot: u32,
    pub revision: u64,
    pub position_bits: [u64; 3],
    pub vertical_velocity_bits: u64,
    pub flags: u8,
    /// Remaining jump cooldown, bounded to 0..=10, independently of held input.
    pub jump_delay: u8,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayableRecord {
    pub world_id: [u8; 16],
    pub world: ChunkSnapshot,
    pub actors: ActorRecord,
    pub identities: Vec<IdentityEntry>,
    pub motions: Vec<MotionEntry>,
    pub resources: Option<StoredResources>,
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
    MotionLimit,
    DuplicateMotion,
    NonCanonicalMotionOrder,
    NonCanonicalMotionTrailer,
    StaleMotionAssociation,
    InvalidMotionPosition,
    InvalidMotionVelocity,
    InvalidMotionFlags,
    InvalidMotionJumpDelay,
    InvalidGroundedMotion,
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
    Resources(ResourceRecordError),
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
    motions: usize,
    resources: usize,
    limits: PlayableLimits,
) -> Result<usize, PlayableError> {
    let size = HEADER_BYTES
        .checked_add(world)
        .and_then(|size| size.checked_add(actors))
        .and_then(|size| size.checked_add(ids))
        .and_then(|size| size.checked_add(motions))
        .and_then(|size| size.checked_add(resources))
        .ok_or(PlayableError::SizeOverflow)?;
    if size > limits.maximum_bytes {
        return Err(PlayableError::ByteLimit);
    }
    Ok(size)
}

fn motion_bytes(
    count: usize,
    actor_count: usize,
    width: usize,
    limits: PlayableLimits,
) -> Result<usize, PlayableError> {
    if count > actor_count || count > limits.maximum_identities {
        return Err(PlayableError::MotionLimit);
    }
    if count == 0 {
        return Ok(0);
    }
    count
        .checked_mul(width)
        .and_then(|bytes| bytes.checked_add(4))
        .ok_or(PlayableError::SizeOverflow)
}
fn motion_order(slot: u32, previous: Option<u32>) -> Result<(), PlayableError> {
    match previous {
        Some(previous) if previous == slot => Err(PlayableError::DuplicateMotion),
        Some(previous) if previous > slot => Err(PlayableError::NonCanonicalMotionOrder),
        _ => Ok(()),
    }
}
fn motion_values(entry: MotionEntry, anchor: BlockPos) -> Result<(), PlayableError> {
    if entry.jump_delay > 10 {
        return Err(PlayableError::InvalidMotionJumpDelay);
    }
    if entry.flags & !0x1f != 0 {
        return Err(PlayableError::InvalidMotionFlags);
    }
    let position = entry.position_bits.map(f64::from_bits);
    for (coordinate, cell) in position.into_iter().zip([anchor.x, anchor.y, anchor.z]) {
        // Compare in floating point before any conversion; saturating casts must
        // never turn out-of-range finite coordinates into a matching anchor.
        if !coordinate.is_finite() || coordinate.floor() != f64::from(cell) {
            return Err(PlayableError::InvalidMotionPosition);
        }
    }
    let velocity = f64::from_bits(entry.vertical_velocity_bits);
    if !velocity.is_finite() || velocity.abs() > 4.0 {
        return Err(PlayableError::InvalidMotionVelocity);
    }
    if entry.flags & 1 != 0 && (position[1] != position[1].floor() || velocity != 0.0) {
        return Err(PlayableError::InvalidGroundedMotion);
    }
    Ok(())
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
    let mut motion_bytes = motion_bytes(
        record.motions.len(),
        record.actors.entries.len(),
        MOTION_BYTES,
        limits,
    )?;
    if record.resources.is_some() && record.motions.is_empty() {
        motion_bytes = 4;
    }
    let resource_bytes = match &record.resources {
        None => 0,
        Some(resource) => resources::encoded_size(resource.ground.entries.len())
            .map_err(PlayableError::Resources)?,
    };
    let size = size(
        world_bytes,
        actor_bytes,
        id_bytes,
        motion_bytes,
        resource_bytes,
        limits,
    )?;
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
    let mut previous = None;
    for entry in &record.motions {
        motion_order(entry.slot, previous)?;
        previous = Some(entry.slot);
        let actor = record
            .actors
            .entries
            .iter()
            .find(|actor| actor.slot == entry.slot && actor.revision == entry.revision)
            .ok_or(PlayableError::StaleMotionAssociation)?;
        motion_values(*entry, actor.position)?;
    }
    if let Some(resource) = &record.resources {
        let mut validation = resources::Validation::new(
            resource.profile,
            resource.ledger,
            record.world.position,
            record.world.default_state,
            resource.ground.next_id,
            resource.ground.entries.len(),
        )
        .map_err(PlayableError::Resources)?;
        if record.actors.entries.len() != 1 {
            return Err(PlayableError::Resources(ResourceRecordError::ActorShape));
        }
        let actor = &record.actors.entries[0];
        validation
            .actor(
                record.actors.entries.len(),
                record.identities.len(),
                actor.maximum_stack_count,
                actor.inventory.len(),
            )
            .map_err(PlayableError::Resources)?;
        for (_, state) in &record.world.entries {
            validation
                .material_cell(*state)
                .map_err(PlayableError::Resources)?;
        }
        for stack in actor.inventory.iter().flatten() {
            validation.stack(*stack).map_err(PlayableError::Resources)?;
        }
        for item in &resource.ground.entries {
            validation.ground(*item).map_err(PlayableError::Resources)?;
        }
        validation.finish().map_err(PlayableError::Resources)?;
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
    output.push(if record.resources.is_some() {
        RESOURCE_VERSION
    } else if record.motions.is_empty() {
        LEGACY_VERSION
    } else {
        MOTION_VERSION
    });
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
    if !record.motions.is_empty() || record.resources.is_some() {
        output.extend_from_slice(&(record.motions.len() as u32).to_be_bytes());
        for entry in &record.motions {
            output.extend_from_slice(&entry.slot.to_be_bytes());
            output.extend_from_slice(&entry.revision.to_be_bytes());
            for coordinate in entry.position_bits {
                output.extend_from_slice(&coordinate.to_be_bytes());
            }
            output.extend_from_slice(&entry.vertical_velocity_bits.to_be_bytes());
            output.push(entry.flags);
            output.push(entry.jump_delay);
        }
    }
    if let Some(resource) = &record.resources {
        resources::encode(resource, &mut output);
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
fn raw_motion(input: &[u8], width: usize) -> Result<MotionEntry, PlayableError> {
    let flags = field::<1>(input, 44)?[0];
    // Old motion records retained input but had no timer. Its exact value is
    // unrecoverable: conservatively prevent a previously held jump from receiving
    // a fresh immediate jump. This does not reinterpret any reserved flag bit.
    let jump_delay = if width == MOTION_BYTES {
        field::<1>(input, 45)?[0]
    } else if flags & 2 != 0 {
        10
    } else {
        0
    };
    if jump_delay > 10 {
        return Err(PlayableError::InvalidMotionJumpDelay);
    }
    Ok(MotionEntry {
        slot: u32::from_be_bytes(field(input, 0)?),
        revision: u64::from_be_bytes(field(input, 4)?),
        position_bits: [
            u64::from_be_bytes(field(input, 12)?),
            u64::from_be_bytes(field(input, 20)?),
            u64::from_be_bytes(field(input, 28)?),
        ],
        vertical_velocity_bits: u64::from_be_bytes(field(input, 36)?),
        flags,
        jump_delay,
    })
}
struct Parts<'a> {
    world_id: [u8; 16],
    world: &'a [u8],
    actors: &'a [u8],
    identities: &'a [u8],
    motions: &'a [u8],
    motion_width: usize,
    resources: Option<&'a [u8]>,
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
    if !matches!(
        version,
        LEGACY_VERSION
            | LEGACY_MOTION_VERSION
            | LEGACY_RESOURCE_VERSION
            | MOTION_VERSION
            | RESOURCE_VERSION
    ) {
        return Err(PlayableError::UnsupportedVersion(version));
    }
    let motion_width = if matches!(version, LEGACY_MOTION_VERSION | LEGACY_RESOURCE_VERSION) {
        LEGACY_MOTION_BYTES
    } else {
        MOTION_BYTES
    };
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
    let motions = if version != LEGACY_VERSION {
        let motion_count =
            usize::try_from(u32_field(&mut reader)?).map_err(|_| PlayableError::SizeOverflow)?;
        if motion_count == 0 && matches!(version, LEGACY_MOTION_VERSION | MOTION_VERSION) {
            return Err(PlayableError::NonCanonicalMotionTrailer);
        }
        // Actor/identity counts must match below. Bounding by the already
        // bounded identity count prevents an attacker-sized loop or allocation.
        let bytes = if motion_count == 0 {
            0
        } else {
            motion_bytes(motion_count, count, motion_width, limits)? - 4
        };
        reader.take(bytes, limits.maximum_bytes)?
    } else {
        &[]
    };
    let resource_bytes = if matches!(version, LEGACY_RESOURCE_VERSION | RESOURCE_VERSION) {
        let bytes = reader.remaining();
        resources::header(bytes).map_err(PlayableError::Resources)?;
        Some(reader.take(bytes.len(), limits.maximum_bytes)?)
    } else {
        None
    };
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
    let mut resource_validation = match resource_bytes {
        None => None,
        Some(bytes) => {
            let header = resources::header(bytes).map_err(PlayableError::Resources)?;
            let mut validation = resources::Validation::new(
                header.profile,
                header.ledger,
                position,
                BlockState(u32::from_be_bytes(field(world, 16)?)),
                header.next_id,
                header.count,
            )
            .map_err(PlayableError::Resources)?;
            for entry in world[24..].as_chunks::<10>().0 {
                validation
                    .material_cell(BlockState(u32::from_be_bytes(field(entry, 6)?)))
                    .map_err(PlayableError::Resources)?;
            }
            Some(validation)
        }
    };
    // Fixed stack staging only; no heap allocation during cross-reference checks.
    let mut actor_keys = [None; MAXIMUM_PLAYABLE_IDENTITIES];
    let mut actor_reader = Reader::new(actors);
    let actor_version = actor_reader.take(5, 5)?[4];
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
        let maximum_stack_count = u32_field(&mut actor_reader)?;
        let slots = usize::try_from(u32_field(&mut actor_reader)?)
            .map_err(|_| PlayableError::SizeOverflow)?;
        if let Some(validation) = &mut resource_validation {
            validation
                .actor(actor_count, count, maximum_stack_count, slots)
                .map_err(PlayableError::Resources)?;
        }
        for _ in 0..slots {
            let stack = crate::actors::read_stored_stack(
                &mut actor_reader,
                maximum_stack_count,
                actor_version,
            )
            .map_err(PlayableError::Actors)?;
            if let (Some(validation), Some(stack)) = (&mut resource_validation, stack) {
                validation.stack(stack).map_err(PlayableError::Resources)?;
            }
        }
        *target = Some((slot, revision, actor_position));
    }
    let mut previous = None;
    for (index, raw) in identities
        .as_chunks::<IDENTITY_BYTES>()
        .0
        .iter()
        .enumerate()
    {
        let entry = raw_identity(raw)?;
        key_order(entry.key, previous)?;
        previous = Some(entry.key);
        for prior in identities[..index * IDENTITY_BYTES]
            .as_chunks::<IDENTITY_BYTES>()
            .0
        {
            if raw_identity(prior)?.slot == entry.slot {
                return Err(PlayableError::DuplicateActor);
            }
        }
        if !actor_keys[..actor_count]
            .iter()
            .flatten()
            .any(|&(slot, revision, _)| slot == entry.slot && revision == entry.revision)
        {
            return Err(PlayableError::StaleAssociation);
        }
    }
    let mut previous = None;
    for raw in motions.chunks_exact(motion_width) {
        let entry = raw_motion(raw, motion_width)?;
        motion_order(entry.slot, previous)?;
        previous = Some(entry.slot);
        let (_, _, anchor) = actor_keys[..actor_count]
            .iter()
            .flatten()
            .find(|&&(slot, revision, _)| slot == entry.slot && revision == entry.revision)
            .ok_or(PlayableError::StaleMotionAssociation)?;
        motion_values(entry, *anchor)?;
    }
    if let Some(mut validation) = resource_validation {
        // Zero actors would never enter the actor loop; reject explicitly.
        if actor_count != 1 || count != 1 {
            return Err(PlayableError::Resources(ResourceRecordError::ActorShape));
        }
        let bytes = resource_bytes.ok_or(PlayableError::Resources(ResourceRecordError::Length))?;
        for raw in bytes[resources::HEADER_BYTES..]
            .as_chunks::<{ resources::ITEM_BYTES }>()
            .0
        {
            validation
                .ground(resources::ground(raw).map_err(PlayableError::Resources)?)
                .map_err(PlayableError::Resources)?;
        }
        validation.finish().map_err(PlayableError::Resources)?;
    }
    Ok(Parts {
        world_id,
        world,
        actors,
        identities,
        motions,
        motion_width,
        resources: resource_bytes,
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
    for raw in parts.identities.as_chunks::<IDENTITY_BYTES>().0 {
        identities.push(raw_identity(raw)?);
    }
    let mut motions = Vec::new();
    motions
        .try_reserve_exact(parts.motions.len() / parts.motion_width)
        .map_err(|_| PlayableError::AllocationCapacity)?;
    for raw in parts.motions.chunks_exact(parts.motion_width) {
        motions.push(raw_motion(raw, parts.motion_width)?);
    }
    Ok(PlayableRecord {
        world_id: parts.world_id,
        world,
        actors,
        identities,
        motions,
        resources: parts
            .resources
            .map(resources::decode)
            .transpose()
            .map_err(PlayableError::Resources)?,
    })
}
