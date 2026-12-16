//! Original Ironleaf chunk snapshot v1, unrelated to vanilla persistence formats.

use ironleaf_model::{BlockState, ChunkPos};

use crate::{CHUNK_WIDTH, ChunkSnapshot, LocalBlockPos};

const HEADER_BYTES: usize = 24;
const ENTRY_BYTES: usize = 10;
const MAGIC: &[u8; 4] = b"ILCS";
const VERSION: u16 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapshotLimits {
    pub maximum_bytes: usize,
    pub maximum_entries: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecError {
    ByteLimit,
    EntryLimit,
    SizeOverflow,
    AllocationCapacity,
    Truncated,
    LengthMismatch { expected: usize, actual: usize },
    InvalidMagic,
    UnsupportedVersion { version: u16 },
    UnsupportedFlags { flags: u16 },
    InvalidLocalCoordinate { position: LocalBlockPos },
    DuplicateEntry { position: LocalBlockPos },
    NonCanonicalOrder { position: LocalBlockPos },
    RedundantDefaultEntry { position: LocalBlockPos },
}

fn encoded_size(count: usize, limits: SnapshotLimits) -> Result<usize, CodecError> {
    if count > limits.maximum_entries {
        return Err(CodecError::EntryLimit);
    }
    let bytes = count
        .checked_mul(ENTRY_BYTES)
        .and_then(|entries| HEADER_BYTES.checked_add(entries))
        .ok_or(CodecError::SizeOverflow)?;
    if bytes > limits.maximum_bytes {
        return Err(CodecError::ByteLimit);
    }
    Ok(bytes)
}

fn validate_entry(
    position: LocalBlockPos,
    state: BlockState,
    default_state: BlockState,
    previous: Option<LocalBlockPos>,
) -> Result<(), CodecError> {
    if i32::from(position.x) >= CHUNK_WIDTH || i32::from(position.z) >= CHUNK_WIDTH {
        return Err(CodecError::InvalidLocalCoordinate { position });
    }
    if state == default_state {
        return Err(CodecError::RedundantDefaultEntry { position });
    }
    if let Some(previous) = previous {
        if position == previous {
            return Err(CodecError::DuplicateEntry { position });
        }
        if position < previous {
            return Err(CodecError::NonCanonicalOrder { position });
        }
    }
    Ok(())
}

/// Validate all shape, ordering and size constraints without allocation.
/// Returns the exact encoded byte length; does not sort or mutate the snapshot.
pub fn validate_snapshot(
    snapshot: &ChunkSnapshot,
    limits: SnapshotLimits,
) -> Result<usize, CodecError> {
    let size = encoded_size(snapshot.entries.len(), limits)?;
    u32::try_from(snapshot.entries.len()).map_err(|_| CodecError::SizeOverflow)?;
    let mut previous = None;
    for &(position, state) in &snapshot.entries {
        validate_entry(position, state, snapshot.default_state, previous)?;
        previous = Some(position);
    }
    Ok(size)
}

/// Encode canonical entries without sorting or modifying the input snapshot.
/// Validate logical and byte bounds plus all entries before allocating output.
pub fn encode_snapshot(
    snapshot: &ChunkSnapshot,
    limits: SnapshotLimits,
) -> Result<Vec<u8>, CodecError> {
    let size = validate_snapshot(snapshot, limits)?;
    let count = u32::try_from(snapshot.entries.len()).map_err(|_| CodecError::SizeOverflow)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(size)
        .map_err(|_| CodecError::AllocationCapacity)?;
    output.extend_from_slice(MAGIC);
    output.extend_from_slice(&VERSION.to_be_bytes());
    output.extend_from_slice(&0_u16.to_be_bytes());
    output.extend_from_slice(&snapshot.position.x.to_be_bytes());
    output.extend_from_slice(&snapshot.position.z.to_be_bytes());
    output.extend_from_slice(&snapshot.default_state.0.to_be_bytes());
    output.extend_from_slice(&count.to_be_bytes());
    for &(position, state) in &snapshot.entries {
        output.push(position.x);
        output.extend_from_slice(&position.y.to_be_bytes());
        output.push(position.z);
        output.extend_from_slice(&state.0.to_be_bytes());
    }
    Ok(output)
}

fn field<const N: usize>(input: &[u8], offset: usize) -> Result<[u8; N], CodecError> {
    let end = offset.checked_add(N).ok_or(CodecError::SizeOverflow)?;
    input
        .get(offset..end)
        .ok_or(CodecError::Truncated)?
        .try_into()
        .map_err(|_| CodecError::Truncated)
}

/// Validate the complete encoded snapshot, including all entries, without allocation.
pub fn validate_encoded_snapshot(input: &[u8], limits: SnapshotLimits) -> Result<(), CodecError> {
    if input.len() > limits.maximum_bytes {
        return Err(CodecError::ByteLimit);
    }
    if input.len() < HEADER_BYTES {
        return Err(CodecError::Truncated);
    }
    if &field::<4>(input, 0)? != MAGIC {
        return Err(CodecError::InvalidMagic);
    }
    let version = u16::from_be_bytes(field(input, 4)?);
    if version != VERSION {
        return Err(CodecError::UnsupportedVersion { version });
    }
    let flags = u16::from_be_bytes(field(input, 6)?);
    if flags != 0 {
        return Err(CodecError::UnsupportedFlags { flags });
    }
    let default_state = BlockState(u32::from_be_bytes(field(input, 16)?));
    let count = usize::try_from(u32::from_be_bytes(field(input, 20)?))
        .map_err(|_| CodecError::SizeOverflow)?;
    let expected = encoded_size(count, limits)?;
    if input.len() != expected {
        return Err(CodecError::LengthMismatch {
            expected,
            actual: input.len(),
        });
    }
    let mut previous = None;
    for bytes in input[HEADER_BYTES..].as_chunks::<ENTRY_BYTES>().0 {
        let position = LocalBlockPos {
            x: bytes[0],
            y: i32::from_be_bytes(field(bytes, 1)?),
            z: bytes[5],
        };
        let state = BlockState(u32::from_be_bytes(field(bytes, 6)?));
        validate_entry(position, state, default_state, previous)?;
        previous = Some(position);
    }
    Ok(())
}

/// Decode exactly one complete buffer; no trailing bytes or store mutation.
/// Full validation of all bytes precedes the fallible owned staging allocation.
pub fn decode_snapshot(input: &[u8], limits: SnapshotLimits) -> Result<ChunkSnapshot, CodecError> {
    validate_encoded_snapshot(input, limits)?;
    let position = ChunkPos {
        x: i32::from_be_bytes(field(input, 8)?),
        z: i32::from_be_bytes(field(input, 12)?),
    };
    let default_state = BlockState(u32::from_be_bytes(field(input, 16)?));
    let count = usize::try_from(u32::from_be_bytes(field(input, 20)?))
        .map_err(|_| CodecError::SizeOverflow)?;
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(count)
        .map_err(|_| CodecError::AllocationCapacity)?;
    for bytes in input[HEADER_BYTES..].as_chunks::<ENTRY_BYTES>().0 {
        entries.push((
            LocalBlockPos {
                x: bytes[0],
                y: i32::from_be_bytes(field(bytes, 1)?),
                z: bytes[5],
            },
            BlockState(u32::from_be_bytes(field(bytes, 6)?)),
        ));
    }
    Ok(ChunkSnapshot {
        position,
        default_state,
        entries,
    })
}
