//! Original in-memory Ironleaf chunk NBT record; no vanilla storage compatibility.

pub mod actors;
pub mod fresh_root;
pub mod host;
pub mod journal;
pub mod playable;
pub mod region_checkpoint;
pub mod resources;
pub mod resume_root;
pub mod shared_alpha_record;
pub mod shared_alpha_v2;
pub mod survival_record;

use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_nbt::{
    NbtError, NbtLimits, RootMode,
    views::{CompoundView, ValueView, view_exact},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

const ROOT_NAME: &[u8] = b"IronleafChunk";
const UNNAMED_BYTES: usize = 86;
const NAMED_BYTES: usize = 101;
const ENTRY_BYTES: usize = 45;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordLimits {
    pub maximum_bytes: usize,
    pub maximum_entries: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordError {
    Nbt(NbtError),
    ByteLimit,
    EntryLimit,
    SizeOverflow,
    AllocationCapacity,
    OutputTooSmall { required: usize, available: usize },
    InvalidRoot,
    InvalidRootName,
    UnknownField,
    MissingField,
    DuplicateField,
    InvalidType,
    UnsupportedVersion,
    InvalidRange,
    InvalidLocalCoordinate,
    DuplicateEntry,
    NonCanonicalOrder,
    RedundantDefaultEntry,
}

impl From<NbtError> for RecordError {
    fn from(error: NbtError) -> Self {
        Self::Nbt(error)
    }
}

fn validate_entry(
    position: LocalBlockPos,
    state: BlockState,
    default: BlockState,
    previous: Option<LocalBlockPos>,
) -> Result<(), RecordError> {
    if position.x >= 16 || position.z >= 16 {
        return Err(RecordError::InvalidLocalCoordinate);
    }
    if state == default {
        return Err(RecordError::RedundantDefaultEntry);
    }
    if let Some(previous) = previous {
        if position == previous {
            return Err(RecordError::DuplicateEntry);
        }
        if position < previous {
            return Err(RecordError::NonCanonicalOrder);
        }
    }
    Ok(())
}

/// Measure and validate every field before changing any byte in the caller buffer.
/// Output uses deterministic schema field order; unused tail bytes are preserved.
pub fn write_chunk_record(
    snapshot: &ChunkSnapshot,
    mode: RootMode,
    limits: RecordLimits,
    output: &mut [u8],
) -> Result<usize, RecordError> {
    let count = snapshot.entries.len();
    if count > limits.maximum_entries {
        return Err(RecordError::EntryLimit);
    }
    let encoded_count = i32::try_from(count).map_err(|_| RecordError::SizeOverflow)?;
    let base = match mode {
        RootMode::NamedFile => NAMED_BYTES,
        RootMode::UnnamedNetwork => UNNAMED_BYTES,
    };
    let size = count
        .checked_mul(ENTRY_BYTES)
        .and_then(|entries| base.checked_add(entries))
        .ok_or(RecordError::SizeOverflow)?;
    if size > limits.maximum_bytes {
        return Err(RecordError::ByteLimit);
    }
    let mut previous = None;
    for &(position, state) in &snapshot.entries {
        validate_entry(position, state, snapshot.default_state, previous)?;
        previous = Some(position);
    }
    if output.len() < size {
        return Err(RecordError::OutputTooSmall {
            required: size,
            available: output.len(),
        });
    }
    // No fallible operation follows: all extents and values are prevalidated.
    let mut writer = Writer {
        output: &mut output[..size],
        offset: 0,
    };
    writer.bytes(&[10]);
    if mode == RootMode::NamedFile {
        writer.name(ROOT_NAME);
    }
    writer.int(b"schemaVersion", 1);
    writer.int(b"chunkX", snapshot.position.x);
    writer.int(b"chunkZ", snapshot.position.z);
    writer.long(b"defaultState", i64::from(snapshot.default_state.0));
    writer.header(9, b"entries");
    writer.bytes(&[10]);
    writer.bytes(&encoded_count.to_be_bytes());
    for &(position, state) in &snapshot.entries {
        writer.byte(b"localX", position.x);
        writer.int(b"y", position.y);
        writer.byte(b"localZ", position.z);
        writer.long(b"state", i64::from(state.0));
        writer.bytes(&[0]);
    }
    writer.bytes(&[0]);
    Ok(size)
}

// Only fixed ASCII schema names reach this writer. Constants fit u16 and measured
// extents exactly cover every write; caller-selected names are never accepted.
struct Writer<'a> {
    output: &'a mut [u8],
    offset: usize,
}
impl Writer<'_> {
    fn bytes(&mut self, bytes: &[u8]) {
        let end = self.offset + bytes.len();
        self.output[self.offset..end].copy_from_slice(bytes);
        self.offset = end;
    }
    fn name(&mut self, name: &[u8]) {
        self.bytes(&(name.len() as u16).to_be_bytes());
        self.bytes(name);
    }
    fn header(&mut self, tag: u8, name: &[u8]) {
        self.bytes(&[tag]);
        self.name(name);
    }
    fn int(&mut self, name: &[u8], value: i32) {
        self.header(3, name);
        self.bytes(&value.to_be_bytes());
    }
    fn long(&mut self, name: &[u8], value: i64) {
        self.header(4, name);
        self.bytes(&value.to_be_bytes());
    }
    fn byte(&mut self, name: &[u8], value: u8) {
        self.header(1, name);
        self.bytes(&[value]);
    }
}

fn field_seen(seen: &mut u8, bit: u8) -> Result<(), RecordError> {
    if *seen & bit != 0 {
        return Err(RecordError::DuplicateField);
    }
    *seen |= bit;
    Ok(())
}

fn int(value: ValueView<'_>) -> Result<i32, RecordError> {
    if let ValueView::Int(value) = value {
        Ok(value)
    } else {
        Err(RecordError::InvalidType)
    }
}
fn state(value: ValueView<'_>) -> Result<BlockState, RecordError> {
    if let ValueView::Long(value) = value {
        Ok(BlockState(
            u32::try_from(value).map_err(|_| RecordError::InvalidRange)?,
        ))
    } else {
        Err(RecordError::InvalidType)
    }
}
fn coordinate(value: ValueView<'_>) -> Result<u8, RecordError> {
    match value {
        ValueView::Byte(value) if (0..=15).contains(&value) => Ok(value as u8),
        ValueView::Byte(_) => Err(RecordError::InvalidLocalCoordinate),
        _ => Err(RecordError::InvalidType),
    }
}

fn entry(compound: CompoundView<'_>) -> Result<(LocalBlockPos, BlockState), RecordError> {
    let mut seen = 0_u8;
    let (mut x, mut y, mut z, mut block) = (None, None, None, None);
    for field in compound.entries() {
        let field = field?;
        match field.name {
            b"localX" => {
                field_seen(&mut seen, 1)?;
                x = Some(coordinate(field.value)?);
            }
            b"y" => {
                field_seen(&mut seen, 2)?;
                y = Some(int(field.value)?);
            }
            b"localZ" => {
                field_seen(&mut seen, 4)?;
                z = Some(coordinate(field.value)?);
            }
            b"state" => {
                field_seen(&mut seen, 8)?;
                block = Some(state(field.value)?);
            }
            _ => return Err(RecordError::UnknownField),
        }
    }
    Ok((
        LocalBlockPos {
            x: x.ok_or(RecordError::MissingField)?,
            y: y.ok_or(RecordError::MissingField)?,
            z: z.ok_or(RecordError::MissingField)?,
        },
        block.ok_or(RecordError::MissingField)?,
    ))
}

/// Read exactly one strict original schema through validated typed borrowed views.
/// Entry output is fallibly reserved only after its independent count check.
pub fn read_chunk_record(
    input: &[u8],
    mode: RootMode,
    limits: RecordLimits,
) -> Result<ChunkSnapshot, RecordError> {
    if input.len() > limits.maximum_bytes {
        return Err(RecordError::ByteLimit);
    }
    let maximum_tags = limits
        .maximum_entries
        .checked_mul(5)
        .and_then(|entries| entries.checked_add(6))
        .ok_or(RecordError::SizeOverflow)?;
    let nbt_limits = NbtLimits {
        maximum_bytes: limits.maximum_bytes,
        maximum_depth: 4,
        maximum_tags,
        maximum_collection_length: limits.maximum_entries.max(5),
        maximum_string_bytes: 13,
    };
    let root = view_exact(input, mode, nbt_limits)?;
    if mode == RootMode::NamedFile && root.name != Some(ROOT_NAME) {
        return Err(RecordError::InvalidRootName);
    }
    let ValueView::Compound(compound) = root.value else {
        return Err(RecordError::InvalidRoot);
    };
    let mut seen = 0_u8;
    let (mut version, mut x, mut z, mut default, mut list) = (None, None, None, None, None);
    for field in compound.entries() {
        let field = field?;
        match field.name {
            b"schemaVersion" => {
                field_seen(&mut seen, 1)?;
                version = Some(int(field.value)?);
            }
            b"chunkX" => {
                field_seen(&mut seen, 2)?;
                x = Some(int(field.value)?);
            }
            b"chunkZ" => {
                field_seen(&mut seen, 4)?;
                z = Some(int(field.value)?);
            }
            b"defaultState" => {
                field_seen(&mut seen, 8)?;
                default = Some(state(field.value)?);
            }
            b"entries" => {
                field_seen(&mut seen, 16)?;
                let ValueView::List(value) = field.value else {
                    return Err(RecordError::InvalidType);
                };
                if value.element_tag() != 10 {
                    return Err(RecordError::InvalidType);
                }
                list = Some(value);
            }
            _ => return Err(RecordError::UnknownField),
        }
    }
    if version.ok_or(RecordError::MissingField)? != 1 {
        return Err(RecordError::UnsupportedVersion);
    }
    let position = ChunkPos {
        x: x.ok_or(RecordError::MissingField)?,
        z: z.ok_or(RecordError::MissingField)?,
    };
    let default_state = default.ok_or(RecordError::MissingField)?;
    let list = list.ok_or(RecordError::MissingField)?;
    if list.len() > limits.maximum_entries {
        return Err(RecordError::EntryLimit);
    }
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(list.len())
        .map_err(|_| RecordError::AllocationCapacity)?;
    let mut previous = None;
    for value in list.iter() {
        let ValueView::Compound(compound) = value? else {
            return Err(RecordError::InvalidType);
        };
        let (position, block) = entry(compound)?;
        validate_entry(position, block, default_state, previous)?;
        entries.push((position, block));
        previous = Some(position);
    }
    Ok(ChunkSnapshot {
        position,
        default_state,
        entries,
    })
}
