//! Original finite heightmap/light semantics from the parent facts relay.
//! No dimension binding, physical lighting, section palette, outer packet or
//! authenticated delivery is established by these pure helpers. Canonical
//! VarInts and minimal byte masks are local fail-closed encoding policies.
use ironleaf_wire::{
    WireError,
    primitive::{decode_varint, encode_varint},
};

pub const HEIGHTMAP_COLUMNS: usize = 256;
pub const MAXIMUM_HEIGHTMAP_WORDS: usize = 37;
pub const LIGHT_ARRAY_BYTES: usize = 2048;
pub const MAXIMUM_LIGHT_LAYERS: usize = 26;
pub const MAXIMUM_SEMANTIC_BYTES: usize = 131_072;

#[derive(Debug, Clone, Copy)]
pub struct SemanticLimits {
    pub maximum_bytes: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticError {
    InvalidLimits,
    ByteLimit,
    Geometry,
    HeightmapKind,
    DuplicateKind,
    HeightmapCount,
    HeightValue,
    WordCount,
    Padding,
    MaskRange,
    MaskOverlap,
    MaskEncoding,
    ArrayCount,
    ArrayLength,
    NonCanonical,
    TrailingPayload,
    AllocationCapacity,
    Wire(WireError),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkGeometry {
    min_y: i32,
    height: u16,
}
impl ChunkGeometry {
    pub fn new(min_y: i32, height: u16) -> Result<Self, SemanticError> {
        if min_y.rem_euclid(16) != 0
            || !(16..=384).contains(&height)
            || !height.is_multiple_of(16)
            || min_y.checked_add(i32::from(height)).is_none()
        {
            return Err(SemanticError::Geometry);
        }
        Ok(Self { min_y, height })
    }
    pub fn min_y(self) -> i32 {
        self.min_y
    }
    pub fn height(self) -> u16 {
        self.height
    }
    pub fn sections(self) -> usize {
        usize::from(self.height / 16)
    }
    pub fn light_layers(self) -> usize {
        self.sections() + 2
    }
    pub fn height_bits(self) -> u8 {
        (u16::BITS - self.height.leading_zeros()) as u8
    }
    fn word_count(self) -> usize {
        HEIGHTMAP_COLUMNS.div_ceil(64 / usize::from(self.height_bits()))
    }
    fn layer_mask(self) -> u32 {
        (1_u32 << self.light_layers()) - 1
    }
}
fn policy(limits: SemanticLimits, bytes: usize) -> Result<(), SemanticError> {
    if limits.maximum_bytes > MAXIMUM_SEMANTIC_BYTES {
        return Err(SemanticError::InvalidLimits);
    }
    if bytes > limits.maximum_bytes {
        return Err(SemanticError::ByteLimit);
    }
    Ok(())
}
fn kind(value: i32) -> Result<(), SemanticError> {
    if !matches!(value, 1 | 4 | 5) {
        return Err(SemanticError::HeightmapKind);
    }
    Ok(())
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackedHeightmap {
    kind: i32,
    words: [u64; MAXIMUM_HEIGHTMAP_WORDS],
    count: usize,
}
impl PackedHeightmap {
    pub fn kind(&self) -> i32 {
        self.kind
    }
    pub fn words(&self) -> &[u64] {
        &self.words[..self.count]
    }
    /// Recover normalized first-available heights, in x+16*z order.
    pub fn values(
        &self,
        geometry: ChunkGeometry,
    ) -> Result<[u16; HEIGHTMAP_COLUMNS], SemanticError> {
        validate_words(self, geometry)?;
        let bits = usize::from(geometry.height_bits());
        let lanes = 64 / bits;
        let mask = (1_u64 << bits) - 1;
        let mut values = [0; HEIGHTMAP_COLUMNS];
        for (index, value) in values.iter_mut().enumerate() {
            *value = ((self.words[index / lanes] >> ((index % lanes) * bits)) & mask) as u16;
        }
        Ok(values)
    }
}
fn validate_words(map: &PackedHeightmap, geometry: ChunkGeometry) -> Result<(), SemanticError> {
    kind(map.kind)?;
    if map.count != geometry.word_count() {
        return Err(SemanticError::WordCount);
    }
    let bits = usize::from(geometry.height_bits());
    let lanes = 64 / bits;
    let mask = (1_u64 << bits) - 1;
    for (index, word) in map.words().iter().copied().enumerate() {
        let used = (HEIGHTMAP_COLUMNS - index * lanes).min(lanes);
        let occupied = used * bits;
        if occupied < 64 && word >> occupied != 0 {
            return Err(SemanticError::Padding);
        }
        for lane in 0..used {
            if ((word >> (lane * bits)) & mask) > u64::from(geometry.height) {
                return Err(SemanticError::HeightValue);
            }
        }
    }
    Ok(())
}
/// Values are normalized first-available Y minus min_y, inclusive 0..height.
/// Low lanes first; each word is independently padded, never crossing a word.
pub fn pack_heightmap(
    kind_id: i32,
    values: &[u16; HEIGHTMAP_COLUMNS],
    geometry: ChunkGeometry,
) -> Result<PackedHeightmap, SemanticError> {
    kind(kind_id)?;
    if values.iter().any(|value| *value > geometry.height) {
        return Err(SemanticError::HeightValue);
    }
    let mut map = PackedHeightmap {
        kind: kind_id,
        words: [0; MAXIMUM_HEIGHTMAP_WORDS],
        count: geometry.word_count(),
    };
    let bits = usize::from(geometry.height_bits());
    let lanes = 64 / bits;
    for (index, value) in values.iter().copied().enumerate() {
        map.words[index / lanes] |= u64::from(value) << ((index % lanes) * bits);
    }
    Ok(map)
}
#[derive(Debug)]
pub struct HeightmapSet {
    maps: [PackedHeightmap; 3],
    count: usize,
}
impl HeightmapSet {
    pub fn maps(&self) -> &[PackedHeightmap] {
        &self.maps[..self.count]
    }
}
fn append_int(output: &mut Vec<u8>, value: i32) {
    let (bytes, count) = encode_varint(value);
    output.extend_from_slice(&bytes[..count]);
}
fn reserve(bytes: usize, limits: SemanticLimits) -> Result<Vec<u8>, SemanticError> {
    policy(limits, bytes)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(bytes)
        .map_err(|_| SemanticError::AllocationCapacity)?;
    Ok(output)
}
/// Complete heightmap map: count, then kind/count/BE words for each entry.
pub fn encode_heightmaps(
    maps: &[PackedHeightmap],
    geometry: ChunkGeometry,
    limits: SemanticLimits,
) -> Result<Vec<u8>, SemanticError> {
    policy(limits, 0)?;
    if maps.len() > 3 {
        return Err(SemanticError::HeightmapCount);
    }
    let mut bytes = 1;
    for (index, map) in maps.iter().enumerate() {
        validate_words(map, geometry)?;
        if maps[..index].iter().any(|old| old.kind == map.kind) {
            return Err(SemanticError::DuplicateKind);
        }
        bytes += 2 + map.count * 8;
    }
    let mut output = reserve(bytes, limits)?;
    append_int(&mut output, maps.len() as i32);
    for map in maps {
        append_int(&mut output, map.kind);
        append_int(&mut output, map.count as i32);
        for word in map.words() {
            output.extend_from_slice(&word.to_be_bytes());
        }
    }
    Ok(output)
}
struct Reader<'a> {
    input: &'a [u8],
    offset: usize,
}
impl<'a> Reader<'a> {
    fn int(&mut self) -> Result<i32, SemanticError> {
        let (value, length) =
            decode_varint(&self.input[self.offset..]).map_err(SemanticError::Wire)?;
        let (canonical, expected) = encode_varint(value);
        if length != expected
            || self.input[self.offset..self.offset + length] != canonical[..expected]
        {
            return Err(SemanticError::NonCanonical);
        }
        self.offset += length;
        Ok(value)
    }
    fn take(&mut self, count: usize) -> Result<&'a [u8], SemanticError> {
        let end = self
            .offset
            .checked_add(count)
            .ok_or(SemanticError::ByteLimit)?;
        let bytes = self
            .input
            .get(self.offset..end)
            .ok_or(SemanticError::Wire(WireError::Incomplete))?;
        self.offset = end;
        Ok(bytes)
    }
    fn finish(self) -> Result<(), SemanticError> {
        if self.offset != self.input.len() {
            return Err(SemanticError::TrailingPayload);
        }
        Ok(())
    }
}
pub fn decode_heightmaps(
    input: &[u8],
    geometry: ChunkGeometry,
    limits: SemanticLimits,
) -> Result<HeightmapSet, SemanticError> {
    policy(limits, input.len())?;
    let mut reader = Reader { input, offset: 0 };
    let count = reader.int()?;
    if !(0..=3).contains(&count) {
        return Err(SemanticError::HeightmapCount);
    }
    let empty = PackedHeightmap {
        kind: 1,
        words: [0; MAXIMUM_HEIGHTMAP_WORDS],
        count: 0,
    };
    let mut set = HeightmapSet {
        maps: [empty; 3],
        count: count as usize,
    };
    for index in 0..set.count {
        let kind_id = reader.int()?;
        kind(kind_id)?;
        if set.maps[..index].iter().any(|old| old.kind == kind_id) {
            return Err(SemanticError::DuplicateKind);
        }
        let count = reader.int()?;
        if count != geometry.word_count() as i32 {
            return Err(SemanticError::WordCount);
        }
        let mut map = PackedHeightmap {
            kind: kind_id,
            words: [0; MAXIMUM_HEIGHTMAP_WORDS],
            count: count as usize,
        };
        for word in &mut map.words[..map.count] {
            let bytes = reader.take(8)?;
            *word = u64::from_be_bytes(bytes.try_into().map_err(|_| SemanticError::WordCount)?);
        }
        validate_words(&map, geometry)?;
        set.maps[index] = map;
    }
    reader.finish()?;
    Ok(set)
}

/// Mask order: sky-present, block-present, sky-empty, block-empty. Arrays
/// correspond to ascending set-bit indices; their values are caller assertions.
pub struct LightInput<'a> {
    pub masks: [u32; 4],
    pub sky: &'a [[u8; LIGHT_ARRAY_BYTES]],
    pub block: &'a [[u8; LIGHT_ARRAY_BYTES]],
}
#[derive(Debug, Clone, Copy)]
pub struct LightData<'a> {
    masks: [u32; 4],
    sky: &'a [u8],
    block: &'a [u8],
    sky_count: usize,
    block_count: usize,
}
impl<'a> LightData<'a> {
    pub fn masks(self) -> [u32; 4] {
        self.masks
    }
    pub fn sky_arrays(self) -> impl Iterator<Item = &'a [u8]> {
        self.sky
            .as_chunks::<{ LIGHT_ARRAY_BYTES + 2 }>()
            .0
            .iter()
            .map(|array| &array[2..])
    }
    pub fn block_arrays(self) -> impl Iterator<Item = &'a [u8]> {
        self.block
            .as_chunks::<{ LIGHT_ARRAY_BYTES + 2 }>()
            .0
            .iter()
            .map(|array| &array[2..])
    }
    pub fn sky_count(self) -> usize {
        self.sky_count
    }
    pub fn block_count(self) -> usize {
        self.block_count
    }
}
fn masks(
    masks: [u32; 4],
    geometry: ChunkGeometry,
    sky: usize,
    block: usize,
) -> Result<(), SemanticError> {
    if masks.iter().any(|mask| *mask & !geometry.layer_mask() != 0) {
        return Err(SemanticError::MaskRange);
    }
    if masks[0] & masks[2] != 0 || masks[1] & masks[3] != 0 {
        return Err(SemanticError::MaskOverlap);
    }
    if sky != masks[0].count_ones() as usize || block != masks[1].count_ones() as usize {
        return Err(SemanticError::ArrayCount);
    }
    Ok(())
}
fn mask_bytes(mask: u32) -> usize {
    (u32::BITS - mask.leading_zeros()).div_ceil(8) as usize
}
fn append_masks(output: &mut Vec<u8>, masks: [u32; 4]) {
    for mask in masks {
        let length = mask_bytes(mask);
        append_int(output, length as i32);
        output.extend_from_slice(&mask.to_le_bytes()[..length]);
    }
}
fn light_size(masks: [u32; 4], sky: usize, block: usize) -> usize {
    masks
        .iter()
        .map(|mask| 1 + mask_bytes(*mask))
        .sum::<usize>()
        + 2
        + (sky + block) * (LIGHT_ARRAY_BYTES + 2)
}
pub fn encode_light(
    input: LightInput<'_>,
    geometry: ChunkGeometry,
    limits: SemanticLimits,
) -> Result<Vec<u8>, SemanticError> {
    policy(limits, 0)?;
    masks(input.masks, geometry, input.sky.len(), input.block.len())?;
    let mut output = reserve(
        light_size(input.masks, input.sky.len(), input.block.len()),
        limits,
    )?;
    append_masks(&mut output, input.masks);
    for arrays in [input.sky, input.block] {
        append_int(&mut output, arrays.len() as i32);
        for array in arrays {
            append_int(&mut output, LIGHT_ARRAY_BYTES as i32);
            output.extend_from_slice(array);
        }
    }
    Ok(output)
}
pub fn decode_light(
    input: &[u8],
    geometry: ChunkGeometry,
    limits: SemanticLimits,
) -> Result<LightData<'_>, SemanticError> {
    policy(limits, input.len())?;
    let mut reader = Reader { input, offset: 0 };
    let mut values = [0; 4];
    for mask in &mut values {
        let length = reader.int()?;
        if !(0..=4).contains(&length) {
            return Err(SemanticError::MaskEncoding);
        }
        let bytes = reader.take(length as usize)?;
        let mut raw = [0; 4];
        raw[..bytes.len()].copy_from_slice(bytes);
        *mask = u32::from_le_bytes(raw);
        if mask_bytes(*mask) != bytes.len() {
            return Err(SemanticError::MaskEncoding);
        }
    }
    // Validate mask geometry/overlap before reading any declared array bodies.
    masks(
        values,
        geometry,
        values[0].count_ones() as usize,
        values[1].count_ones() as usize,
    )?;
    let mut lists = [&[][..]; 2];
    let mut counts = [0; 2];
    for index in 0..2 {
        let count = reader.int()?;
        if count < 0 || count as u32 != values[index].count_ones() {
            return Err(SemanticError::ArrayCount);
        }
        counts[index] = count as usize;
        let start = reader.offset;
        for _ in 0..count {
            if reader.int()? != LIGHT_ARRAY_BYTES as i32 {
                return Err(SemanticError::ArrayLength);
            }
            reader.take(LIGHT_ARRAY_BYTES)?;
        }
        lists[index] = &input[start..reader.offset];
    }
    reader.finish()?;
    Ok(LightData {
        masks: values,
        sky: lists[0],
        block: lists[1],
        sky_count: counts[0],
        block_count: counts[1],
    })
}
/// Original candidate lighting policy: every including-boundary layer has sky
/// nibble15, with block-light explicitly empty. No physical-light proof follows.
pub fn encode_uniform_light(
    geometry: ChunkGeometry,
    limits: SemanticLimits,
) -> Result<Vec<u8>, SemanticError> {
    let values = [geometry.layer_mask(), 0, 0, geometry.layer_mask()];
    let count = geometry.light_layers();
    let mut output = reserve(light_size(values, count, 0), limits)?;
    append_masks(&mut output, values);
    append_int(&mut output, count as i32);
    for _ in 0..count {
        append_int(&mut output, LIGHT_ARRAY_BYTES as i32);
        output.extend_from_slice(&[0xff; LIGHT_ARRAY_BYTES]);
    }
    append_int(&mut output, 0);
    Ok(output)
}
