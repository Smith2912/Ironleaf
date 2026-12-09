//! Finite candidate palette layouts from the parent relay; no direct-width,
//! registry-membership, dimension, lighting, authentication or send authority.
//! Structural palettes use opaque nonnegative IDs. The section adapter alone
//! legacy wrappers restrict blocks to air0/stone1 or explicit air0/cobblestone14.
//! A separate checked finite-catalogue entry derives original zero-fluid counts;
//! neither route qualifies native registry membership or material properties.
use ironleaf_wire::{
    WireError,
    primitive::{decode_varint, encode_varint},
};

pub const BLOCK_CELLS: usize = 4096;
pub const BIOME_CELLS: usize = 64;
pub const MAXIMUM_BYTES: usize = 8192;
pub const MAXIMUM_CELLS: usize = BLOCK_CELLS + BIOME_CELLS;
pub const MAXIMUM_COMPARISONS: usize = BLOCK_CELLS * 256 + BIOME_CELLS * 8;
pub const MAXIMUM_FINITE_STATES: usize = 256;
pub const MAXIMUM_FINITE_SECTION_BYTES: usize =
    4 + (2 + MAXIMUM_FINITE_STATES * 5 + BLOCK_CELLS.div_ceil(64 / 8) * 8) + (2 + 8 * 5 + 4 * 8);
pub const MAXIMUM_FINITE_COMPARISONS: usize = 3 * BLOCK_CELLS * MAXIMUM_FINITE_STATES
    + 2 * BIOME_CELLS * 8
    + MAXIMUM_FINITE_STATES * MAXIMUM_FINITE_STATES
    + 64;
#[derive(Debug, Clone, Copy)]
pub struct SectionLimits {
    pub maximum_bytes: usize,
    pub maximum_cells: usize,
    pub maximum_comparisons: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionError {
    InvalidLimits,
    ByteLimit,
    CellLimit,
    ComparisonLimit,
    NegativeId,
    PaletteLimit,
    DuplicateId,
    UnsupportedBits,
    PaletteIndex,
    Padding,
    NonCanonical,
    Count,
    UnsupportedBlock,
    TrailingPayload,
    AllocationCapacity,
    Wire(WireError),
}
pub struct SectionInput<'a> {
    pub blocks: &'a [i32; BLOCK_CELLS],
    pub biomes: &'a [i32; BIOME_CELLS],
}
#[derive(Debug, PartialEq, Eq)]
pub struct SectionData {
    pub nonair_count: u16,
    pub fluid_count: u16,
    pub blocks: [i32; BLOCK_CELLS],
    pub biomes: [i32; BIOME_CELLS],
}
fn limits_with(
    policy: SectionLimits,
    cells: usize,
    comparisons: usize,
    maximum_comparisons: usize,
) -> Result<(), SectionError> {
    if policy.maximum_bytes > MAXIMUM_BYTES
        || policy.maximum_cells > MAXIMUM_CELLS
        || policy.maximum_comparisons > maximum_comparisons
    {
        return Err(SectionError::InvalidLimits);
    }
    if policy.maximum_cells < cells {
        return Err(SectionError::CellLimit);
    }
    if policy.maximum_comparisons < comparisons {
        return Err(SectionError::ComparisonLimit);
    }
    Ok(())
}
fn limits(policy: SectionLimits, cells: usize, comparisons: usize) -> Result<(), SectionError> {
    limits_with(policy, cells, comparisons, MAXIMUM_COMPARISONS)
}
fn finite_limits(
    policy: SectionLimits,
    cells: usize,
    comparisons: usize,
) -> Result<(), SectionError> {
    limits_with(policy, cells, comparisons, MAXIMUM_FINITE_COMPARISONS)
}
struct Palette<const N: usize> {
    ids: [i32; 256],
    indices: [u8; N],
    length: usize,
    bits: u8,
    bytes: usize,
}
fn stage<const N: usize>(
    cells: &[i32; N],
    capacity: usize,
    minimum: u8,
) -> Result<Palette<N>, SectionError> {
    let mut plan = Palette {
        ids: [0; 256],
        indices: [0; N],
        length: 0,
        bits: 0,
        bytes: 0,
    };
    for (offset, id) in cells.iter().copied().enumerate() {
        if id < 0 {
            return Err(SectionError::NegativeId);
        }
        let index = match plan.ids[..plan.length].iter().position(|old| *old == id) {
            Some(index) => index,
            None => {
                if plan.length == capacity {
                    return Err(SectionError::PaletteLimit);
                }
                let index = plan.length;
                plan.ids[index] = id;
                plan.length += 1;
                index
            }
        };
        plan.indices[offset] = index as u8;
    }
    if plan.length == 1 {
        plan.bytes = 1 + encode_varint(plan.ids[0]).1;
    } else {
        plan.bits = minimum;
        while (1_usize << plan.bits) < plan.length {
            plan.bits += 1;
        }
        plan.bytes = 1 + encode_varint(plan.length as i32).1;
        for id in &plan.ids[..plan.length] {
            plan.bytes += encode_varint(*id).1;
        }
        plan.bytes += N.div_ceil(64 / usize::from(plan.bits)) * 8;
    }
    Ok(plan)
}
fn append_int(output: &mut Vec<u8>, value: i32) {
    let (bytes, length) = encode_varint(value);
    output.extend_from_slice(&bytes[..length]);
}
fn render<const N: usize>(plan: &Palette<N>, output: &mut Vec<u8>) {
    output.push(plan.bits);
    if plan.bits == 0 {
        append_int(output, plan.ids[0]);
        return;
    }
    append_int(output, plan.length as i32);
    for id in &plan.ids[..plan.length] {
        append_int(output, *id);
    }
    let lanes = 64 / usize::from(plan.bits);
    for indices in plan.indices.chunks(lanes) {
        let mut word = 0_u64;
        for (lane, index) in indices.iter().enumerate() {
            word |= u64::from(*index) << (lane * usize::from(plan.bits));
        }
        output.extend_from_slice(&word.to_be_bytes());
    }
}
fn reserve(size: usize, policy: SectionLimits) -> Result<Vec<u8>, SectionError> {
    if size > policy.maximum_bytes {
        return Err(SectionError::ByteLimit);
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(size)
        .map_err(|_| SectionError::AllocationCapacity)?;
    Ok(output)
}
fn encode_palette<const N: usize>(
    cells: &[i32; N],
    capacity: usize,
    minimum: u8,
    policy: SectionLimits,
) -> Result<Vec<u8>, SectionError> {
    limits(policy, N, N * capacity)?;
    let plan = stage(cells, capacity, minimum)?;
    let mut output = reserve(plan.bytes, policy)?;
    render(&plan, &mut output);
    Ok(output)
}
pub fn encode_block_palette(
    cells: &[i32; BLOCK_CELLS],
    policy: SectionLimits,
) -> Result<Vec<u8>, SectionError> {
    encode_palette(cells, 256, 4, policy)
}
pub fn encode_biome_palette(
    cells: &[i32; BIOME_CELLS],
    policy: SectionLimits,
) -> Result<Vec<u8>, SectionError> {
    encode_palette(cells, 8, 1, policy)
}
fn take<'a>(input: &mut &'a [u8], count: usize) -> Result<&'a [u8], SectionError> {
    let bytes = input
        .get(..count)
        .ok_or(SectionError::Wire(WireError::Incomplete))?;
    *input = &input[count..];
    Ok(bytes)
}
fn integer(input: &mut &[u8]) -> Result<i32, SectionError> {
    let (value, count) = decode_varint(input).map_err(SectionError::Wire)?;
    let (encoded, length) = encode_varint(value);
    if count != length || input[..count] != encoded[..length] {
        return Err(SectionError::NonCanonical);
    }
    *input = &input[count..];
    Ok(value)
}
fn id(input: &mut &[u8]) -> Result<i32, SectionError> {
    let value = integer(input)?;
    if value < 0 {
        return Err(SectionError::NegativeId);
    }
    Ok(value)
}
fn decode<const N: usize>(
    input: &mut &[u8],
    capacity: usize,
    minimum: u8,
    maximum: u8,
) -> Result<[i32; N], SectionError> {
    let bits = take(input, 1)?[0];
    if bits == 0 {
        return Ok([id(input)?; N]);
    }
    if !(minimum..=maximum).contains(&bits) {
        return Err(SectionError::UnsupportedBits);
    }
    let length = integer(input)?;
    if length <= 0 || length as usize > capacity || length as usize > (1_usize << bits) {
        return Err(SectionError::PaletteLimit);
    }
    let length = length as usize;
    let mut ids = [0_i32; 256];
    for index in 0..length {
        let value = id(input)?;
        if ids[..index].contains(&value) {
            return Err(SectionError::DuplicateId);
        }
        ids[index] = value;
    }
    let mut cells = [0_i32; N];
    let lanes = 64 / usize::from(bits);
    let mask = (1_u64 << bits) - 1;
    for chunk in cells.chunks_mut(lanes) {
        let raw = take(input, 8)?;
        let mut bytes = [0_u8; 8];
        bytes.copy_from_slice(raw);
        let word = u64::from_be_bytes(bytes);
        let used = chunk.len() * usize::from(bits);
        if used < 64 && word >> used != 0 {
            return Err(SectionError::Padding);
        }
        for (lane, cell) in chunk.iter_mut().enumerate() {
            let index = ((word >> (lane * usize::from(bits))) & mask) as usize;
            if index >= length {
                return Err(SectionError::PaletteIndex);
            }
            *cell = ids[index];
        }
    }
    Ok(cells)
}
fn decode_palette<const N: usize>(
    payload: &[u8],
    capacity: usize,
    minimum: u8,
    maximum: u8,
    policy: SectionLimits,
) -> Result<[i32; N], SectionError> {
    limits(policy, N, N * capacity)?;
    if payload.len() > policy.maximum_bytes {
        return Err(SectionError::ByteLimit);
    }
    let mut input = payload;
    let cells = decode(&mut input, capacity, minimum, maximum)?;
    if !input.is_empty() {
        return Err(SectionError::TrailingPayload);
    }
    Ok(cells)
}
pub fn decode_block_palette(
    payload: &[u8],
    policy: SectionLimits,
) -> Result<[i32; BLOCK_CELLS], SectionError> {
    decode_palette(payload, 256, 4, 8, policy)
}
pub fn decode_biome_palette(
    payload: &[u8],
    policy: SectionLimits,
) -> Result<[i32; BIOME_CELLS], SectionError> {
    decode_palette(payload, 8, 1, 3, policy)
}
fn nonair(blocks: &[i32; BLOCK_CELLS], fill_id: i32) -> Result<u16, SectionError> {
    let mut count = 0_u16;
    for block in blocks {
        match block {
            0 => {}
            value if *value == fill_id => count += 1,
            _ => return Err(SectionError::UnsupportedBlock),
        }
    }
    Ok(count)
}
/// Narrow air0/stone1 section, zero fluids. Biome IDs remain caller-qualified.
/// Both complete plans and derived counts precede the sole fallible allocation.
pub fn encode_section(
    input: SectionInput<'_>,
    policy: SectionLimits,
) -> Result<Vec<u8>, SectionError> {
    encode_section_with_fill_id(input, 1, policy)
}
/// Explicit two-state section for the finite nonfluid stone1 or cobblestone14
/// profile. This admits neither mixed materials nor arbitrary registry IDs.
/// The legacy encoder continues to admit only air0/stone1.
pub fn encode_section_with_fill_id(
    input: SectionInput<'_>,
    fill_id: i32,
    policy: SectionLimits,
) -> Result<Vec<u8>, SectionError> {
    limits(policy, MAXIMUM_CELLS, MAXIMUM_COMPARISONS)?;
    if !matches!(fill_id, 1 | 14) {
        return Err(SectionError::UnsupportedBlock);
    }
    let nonair = nonair(input.blocks, fill_id)?;
    let blocks = stage(input.blocks, 256, 4)?;
    let biomes = stage(input.biomes, 8, 1)?;
    let mut output = reserve(4 + blocks.bytes + biomes.bytes, policy)?;
    output.extend_from_slice(&(nonair as i16).to_be_bytes());
    output.extend_from_slice(&0_i16.to_be_bytes());
    render(&blocks, &mut output);
    render(&biomes, &mut output);
    Ok(output)
}
/// Decode without heap allocation, then verify narrow state/count semantics.
/// Zero padding, distinct palette IDs and canonical VarInts are original policy.
pub fn decode_section(payload: &[u8], policy: SectionLimits) -> Result<SectionData, SectionError> {
    decode_section_with_fill_id(payload, 1, policy)
}
/// Decode the caller's explicit finite two-state profile and validate its
/// nonair/zero-fluid counts. The legacy decoder remains air0/stone1 only.
pub fn decode_section_with_fill_id(
    payload: &[u8],
    fill_id: i32,
    policy: SectionLimits,
) -> Result<SectionData, SectionError> {
    limits(policy, MAXIMUM_CELLS, MAXIMUM_COMPARISONS)?;
    if !matches!(fill_id, 1 | 14) {
        return Err(SectionError::UnsupportedBlock);
    }
    if payload.len() > policy.maximum_bytes {
        return Err(SectionError::ByteLimit);
    }
    let mut input = payload;
    let bytes = take(&mut input, 4)?;
    let nonair_count = i16::from_be_bytes([bytes[0], bytes[1]]);
    let fluid_count = i16::from_be_bytes([bytes[2], bytes[3]]);
    if !(0..=4096).contains(&nonair_count) || fluid_count != 0 {
        return Err(SectionError::Count);
    }
    let blocks = decode(&mut input, 256, 4, 8)?;
    let biomes = decode(&mut input, 8, 1, 3)?;
    if !input.is_empty() {
        return Err(SectionError::TrailingPayload);
    }
    if nonair(&blocks, fill_id)? != nonair_count as u16 {
        return Err(SectionError::Count);
    }
    Ok(SectionData {
        nonair_count: nonair_count as u16,
        fluid_count: 0,
        blocks,
        biomes,
    })
}
const _: () = assert!(core::mem::size_of::<SectionData>() <= 16648);

/// Explicit original caller-declared air/solid/optional-fluid catalogue. These IDs
/// carry no registry-membership,material-property or lighting qualification.
/// Existing air0/1|14 wrappers remain unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FiniteBlockCatalogue {
    ids: [i32; MAXIMUM_FINITE_STATES],
    length: usize,
    air: i32,
    fluid: Option<i32>,
    secondary_fluid: Option<i32>,
    extra_fluids: [i32; 8],
    extra_fluid_len: usize,
}
impl FiniteBlockCatalogue {
    pub fn new(air: i32, ids: &[i32]) -> Result<Self, SectionError> {
        if ids.is_empty() || ids.len() > MAXIMUM_FINITE_STATES {
            return Err(SectionError::PaletteLimit);
        }
        if air < 0 || ids.iter().any(|&id| id < 0) {
            return Err(SectionError::NegativeId);
        }
        if !ids.contains(&air) {
            return Err(SectionError::UnsupportedBlock);
        }
        for (index, id) in ids.iter().enumerate() {
            if ids[..index].contains(id) {
                return Err(SectionError::DuplicateId);
            }
        }
        let mut result = Self {
            ids: [0; MAXIMUM_FINITE_STATES],
            length: ids.len(),
            air,
            fluid: None,
            secondary_fluid: None,
            extra_fluids: [0; 8],
            extra_fluid_len: 0,
        };
        result.ids[..ids.len()].copy_from_slice(ids);
        Ok(result)
    }
    pub fn with_fluid_id(mut self, fluid_id: i32) -> Result<Self, SectionError> {
        if fluid_id < 0 {
            return Err(SectionError::NegativeId);
        }
        if fluid_id == self.air || !self.ids().contains(&fluid_id) {
            return Err(SectionError::UnsupportedBlock);
        }
        self.fluid = Some(fluid_id);
        Ok(self)
    }
    pub fn with_secondary_fluid_id(mut self, fluid_id: i32) -> Result<Self, SectionError> {
        if fluid_id < 0 {
            return Err(SectionError::NegativeId);
        }
        if fluid_id == self.air || !self.ids().contains(&fluid_id) {
            return Err(SectionError::UnsupportedBlock);
        }
        self.secondary_fluid = Some(fluid_id);
        Ok(self)
    }
    pub fn with_extra_fluid_id(mut self, fluid_id: i32) -> Result<Self, SectionError> {
        if fluid_id < 0 {
            return Err(SectionError::NegativeId);
        }
        if fluid_id == self.air || !self.ids().contains(&fluid_id) {
            return Err(SectionError::UnsupportedBlock);
        }
        if self.is_fluid(fluid_id) {
            return Err(SectionError::DuplicateId);
        }
        if self.extra_fluid_len >= self.extra_fluids.len() {
            return Err(SectionError::PaletteLimit);
        }
        self.extra_fluids[self.extra_fluid_len] = fluid_id;
        self.extra_fluid_len += 1;
        Ok(self)
    }
    pub fn ids(&self) -> &[i32] {
        &self.ids[..self.length]
    }
    pub fn air(&self) -> i32 {
        self.air
    }
    pub fn fluid_id(&self) -> Option<i32> {
        self.fluid
    }
    pub fn secondary_fluid_id(&self) -> Option<i32> {
        self.secondary_fluid
    }
    pub fn has_any_fluid(&self) -> bool {
        self.fluid.is_some() || self.secondary_fluid.is_some() || self.extra_fluid_len > 0
    }
    pub fn is_fluid(&self, id: i32) -> bool {
        self.fluid == Some(id)
            || self.secondary_fluid == Some(id)
            || self.extra_fluids[..self.extra_fluid_len].contains(&id)
    }
    /// Covers membership/replanning and palette searches for both directions.
    /// Constructor's at-most256 squared identity comparisons are separate.
    pub fn comparison_ceiling(&self) -> usize {
        3 * BLOCK_CELLS * self.length
            + 2 * BIOME_CELLS * 8
            + MAXIMUM_FINITE_STATES * MAXIMUM_FINITE_STATES
            + 8 * 8
    }
    fn counts(&self, blocks: &[i32; BLOCK_CELLS]) -> Result<(u16, u16), SectionError> {
        let mut nonair = 0_u16;
        let mut fluids = 0_u16;
        for &id in blocks {
            if !self.ids().contains(&id) {
                return Err(SectionError::UnsupportedBlock);
            }
            if id != self.air {
                nonair += 1;
            }
            if self.is_fluid(id) {
                fluids += 1;
            }
        }
        Ok((nonair, fluids))
    }
}
/// New finite entry, not a widening of the old restricted section wrappers.
/// Counts and complete plans precede the sole output allocation.
pub fn encode_section_with_catalogue(
    input: SectionInput<'_>,
    catalogue: &FiniteBlockCatalogue,
    policy: SectionLimits,
) -> Result<Vec<u8>, SectionError> {
    finite_limits(policy, MAXIMUM_CELLS, catalogue.comparison_ceiling())?;
    let (nonair, fluids) = catalogue.counts(input.blocks)?;
    let blocks = stage(input.blocks, catalogue.length, 4)?;
    let biomes = stage(input.biomes, 8, 1)?;
    let mut output = reserve(4 + blocks.bytes + biomes.bytes, policy)?;
    output.extend_from_slice(&(nonair as i16).to_be_bytes());
    output.extend_from_slice(&(fluids as i16).to_be_bytes());
    render(&blocks, &mut output);
    render(&biomes, &mut output);
    Ok(output)
}
/// Canonical finite decoding includes exact first-use palette order and no
/// unused palette entries. A bounded private re-encoding checks this condition;
/// unlike the old decoder, this new entry can allocate that private byte vector.
pub fn decode_section_with_catalogue(
    payload: &[u8],
    catalogue: &FiniteBlockCatalogue,
    policy: SectionLimits,
) -> Result<SectionData, SectionError> {
    finite_limits(policy, MAXIMUM_CELLS, catalogue.comparison_ceiling())?;
    if payload.len() > policy.maximum_bytes {
        return Err(SectionError::ByteLimit);
    }
    let mut input = payload;
    let bytes = take(&mut input, 4)?;
    let count = i16::from_be_bytes([bytes[0], bytes[1]]);
    let fluid = i16::from_be_bytes([bytes[2], bytes[3]]);
    if !(0..=4096).contains(&count)
        || !(0..=4096).contains(&fluid)
        || (!catalogue.has_any_fluid() && fluid != 0)
    {
        return Err(SectionError::Count);
    }
    let blocks = decode(&mut input, catalogue.length, 4, 8)?;
    let biomes = decode(&mut input, 8, 1, 3)?;
    if !input.is_empty() {
        return Err(SectionError::TrailingPayload);
    }
    if catalogue.counts(&blocks)? != (count as u16, fluid as u16) {
        return Err(SectionError::Count);
    }
    let canonical = encode_section_with_catalogue(
        SectionInput {
            blocks: &blocks,
            biomes: &biomes,
        },
        catalogue,
        policy,
    )?;
    if canonical != payload {
        return Err(SectionError::NonCanonical);
    }
    Ok(SectionData {
        nonair_count: count as u16,
        fluid_count: fluid as u16,
        blocks,
        biomes,
    })
}
