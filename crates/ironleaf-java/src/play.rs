//! Bounded candidate play payloads. No phase, registry, correction or light semantics.
use crate::configuration_nested::{NestedError, NestedLimits};
use core::fmt;
use ironleaf_nbt::{
    NbtError, RootMode, parse_prefix,
    text::{Mutf8Error, Mutf8Limits, ValidationMode, validate_mutf8},
    views::{ValueView, view_exact},
};
use ironleaf_wire::{
    WireError,
    primitive::{Reader, encode_varint},
};

#[derive(Debug, Clone, Copy)]
pub struct PlayLimits {
    pub nested: NestedLimits,
    pub maximum_sections_bytes: usize,
    pub maximum_light_array_bytes: usize,
}
impl PlayLimits {
    pub fn validate(self) -> Result<(), PlayError> {
        self.nested.validate().map_err(PlayError::Nested)?;
        if self.maximum_sections_bytes > self.nested.maximum_payload_bytes
            || self.maximum_light_array_bytes > 2048
        {
            return Err(PlayError::InvalidLimits);
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayError {
    InvalidLimits,
    PayloadLimit,
    EntryLimit,
    SectionsLimit,
    LightArrayLimit,
    TextLimit,
    NbtByteLimit,
    NbtNodeLimit,
    WorkLimit,
    SizeOverflow,
    UnknownPacketId(i32),
    HeightmapKind(i32),
    EntityRoot(u8),
    TrailingPayload,
    Wire(WireError),
    Nested(NestedError),
    Nbt(NbtError),
    Mutf8(Mutf8Error),
    AllocationCapacity,
}
impl From<WireError> for PlayError {
    fn from(e: WireError) -> Self {
        Self::Wire(e)
    }
}
impl From<NbtError> for PlayError {
    fn from(e: NbtError) -> Self {
        Self::Nbt(e)
    }
}
impl From<Mutf8Error> for PlayError {
    fn from(e: Mutf8Error) -> Self {
        Self::Mutf8(e)
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Budget {
    limits: PlayLimits,
    entries: usize,
    text: usize,
    bytes: usize,
    nodes: usize,
    work: usize,
}
impl Budget {
    pub(crate) fn new(limits: PlayLimits) -> Self {
        Self {
            limits,
            entries: limits.nested.maximum_entries,
            text: limits.nested.maximum_text_bytes,
            bytes: limits.nested.maximum_nbt_bytes,
            nodes: limits.nested.maximum_nbt_nodes,
            work: limits.nested.maximum_work_units,
        }
    }
    pub(crate) fn work(&mut self, n: usize) -> Result<(), PlayError> {
        self.work = self.work.checked_sub(n).ok_or(PlayError::WorkLimit)?;
        Ok(())
    }
    pub(crate) fn entries(&mut self, n: usize) -> Result<(), PlayError> {
        self.entries = self.entries.checked_sub(n).ok_or(PlayError::EntryLimit)?;
        self.work(n)
    }
    fn text(&mut self, n: usize) -> Result<(), PlayError> {
        self.text = self.text.checked_sub(n).ok_or(PlayError::TextLimit)?;
        self.work(n)
    }
    pub(crate) fn remaining_work(&self) -> usize {
        self.work
    }
    pub(crate) fn next_pass(&self) -> Self {
        let mut next = Self::new(self.limits);
        next.work = self.work;
        next
    }
}
fn exact(r: &Reader<'_>) -> Result<(), PlayError> {
    if r.remaining().is_empty() {
        Ok(())
    } else {
        Err(PlayError::TrailingPayload)
    }
}
fn length(r: &mut Reader<'_>) -> Result<usize, PlayError> {
    usize::try_from(r.varint()?).map_err(|_| PlayError::Wire(WireError::NegativeLength))
}
fn count(r: &mut Reader<'_>, b: &mut Budget) -> Result<usize, PlayError> {
    let n = length(r)?;
    b.entries(n)?;
    Ok(n)
}
fn fixed<const N: usize>(r: &mut Reader<'_>) -> Result<[u8; N], PlayError> {
    let mut a = [0; N];
    a.copy_from_slice(r.take(N, N)?);
    Ok(a)
}
fn i64_be(r: &mut Reader<'_>) -> Result<i64, PlayError> {
    Ok(i64::from_be_bytes(fixed(r)?))
}
fn u64_be(r: &mut Reader<'_>) -> Result<u64, PlayError> {
    Ok(u64::from_be_bytes(fixed(r)?))
}
fn u32_be(r: &mut Reader<'_>) -> Result<u32, PlayError> {
    Ok(u32::from_be_bytes(fixed(r)?))
}
fn bytes<'a>(
    r: &mut Reader<'a>,
    b: &mut Budget,
    maximum: usize,
    error: PlayError,
) -> Result<&'a [u8], PlayError> {
    let n = length(r)?;
    if n > maximum {
        return Err(error);
    }
    b.work(n)?;
    Ok(r.take(n, maximum)?)
}
fn text(bytes: &[u8], b: &mut Budget) -> Result<(), PlayError> {
    b.text(bytes.len())?;
    validate_mutf8(
        bytes,
        Mutf8Limits {
            maximum_bytes: bytes.len(),
            maximum_utf16_units: bytes.len(),
        },
        ValidationMode::DataInputCompatible,
    )?;
    Ok(())
}
fn walk(value: ValueView<'_>, b: &mut Budget) -> Result<(), PlayError> {
    match value {
        ValueView::String(v) => text(v, b)?,
        ValueView::Compound(v) => {
            for e in v.entries() {
                let e = e?;
                text(e.name, b)?;
                walk(e.value, b)?
            }
        }
        ValueView::List(v) => {
            for e in v.iter() {
                walk(e?, b)?
            }
        }
        _ => {}
    }
    Ok(())
}
pub(crate) fn compound<'a>(
    r: &mut Reader<'a>,
    b: &mut Budget,
) -> Result<Option<&'a [u8]>, PlayError> {
    let tag = *r
        .remaining()
        .first()
        .ok_or(PlayError::Wire(WireError::Incomplete))?;
    if tag == 0 {
        r.take(1, 1)?;
        return Ok(None);
    }
    if tag != 10 {
        return Err(PlayError::EntityRoot(tag));
    }
    let cap = b.limits.nested.nbt.maximum_bytes.min(b.bytes);
    if cap == 0 {
        return Err(PlayError::NbtByteLimit);
    }
    if b.nodes == 0 {
        return Err(PlayError::NbtNodeLimit);
    }
    let window = &r.remaining()[..r.remaining().len().min(cap)];
    let allowance = window
        .len()
        .checked_mul(
            b.limits
                .nested
                .nbt
                .maximum_depth
                .checked_add(3)
                .ok_or(PlayError::SizeOverflow)?,
        )
        .ok_or(PlayError::SizeOverflow)?;
    b.work(allowance)?;
    let mut limits = b.limits.nested.nbt;
    limits.maximum_bytes = window.len();
    limits.maximum_tags = limits.maximum_tags.min(b.nodes);
    limits.maximum_string_bytes = limits.maximum_string_bytes.min(b.text);
    let root = parse_prefix(window, RootMode::UnnamedNetwork, limits)?;
    let raw = &window[..root.consumed];
    b.bytes = b
        .bytes
        .checked_sub(raw.len())
        .ok_or(PlayError::NbtByteLimit)?;
    b.nodes = b
        .nodes
        .checked_sub(root.tag_count)
        .ok_or(PlayError::NbtNodeLimit)?;
    walk(view_exact(raw, RootMode::UnnamedNetwork, limits)?.value, b)?;
    r.take(root.consumed, root.consumed)?;
    Ok(Some(raw))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PositionCorrection {
    pub teleport_id: i32,
    pub position_bits: [u64; 3],
    pub delta_bits: [u64; 3],
    pub rotation_bits: [u32; 2],
    pub flags: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcceptedPosition {
    pub teleport_id: i32,
    pub position_bits: [u64; 3],
    pub rotation_bits: [u32; 2],
}
#[derive(Clone, Copy)]
pub struct Heightmaps<'a> {
    bytes: &'a [u8],
    length: usize,
}
#[derive(Clone, Copy)]
pub struct Heightmap<'a> {
    pub kind: i32,
    pub words: LongWords<'a>,
}
#[derive(Clone, Copy)]
pub struct LongWords<'a> {
    bytes: &'a [u8],
    length: usize,
}
impl<'a> LongWords<'a> {
    pub fn len(self) -> usize {
        self.length
    }
    pub fn is_empty(self) -> bool {
        self.length == 0
    }
    pub fn iter(self) -> impl Iterator<Item = i64> + 'a {
        self.bytes.as_chunks::<8>().0.iter().map(|v| {
            let mut a = [0; 8];
            a.copy_from_slice(v);
            i64::from_be_bytes(a)
        })
    }
}
fn heightmap<'a>(r: &mut Reader<'a>, b: &mut Budget) -> Result<Heightmap<'a>, PlayError> {
    let kind = r.varint()?;
    if !(0..=5).contains(&kind) {
        return Err(PlayError::HeightmapKind(kind));
    }
    let length = count(r, b)?;
    let n = length.checked_mul(8).ok_or(PlayError::SizeOverflow)?;
    b.work(n)?;
    let bytes = r.take(n, n)?;
    Ok(Heightmap {
        kind,
        words: LongWords { bytes, length },
    })
}
impl<'a> Heightmaps<'a> {
    pub fn len(self) -> usize {
        self.length
    }
    pub fn is_empty(self) -> bool {
        self.length == 0
    }
    pub fn iter(self) -> impl Iterator<Item = Result<Heightmap<'a>, PlayError>> {
        let mut r = Reader::new(self.bytes);
        (0..self.length).map(move |_| {
            let kind = r.varint()?;
            let length = length(&mut r)?;
            let n = length.checked_mul(8).ok_or(PlayError::SizeOverflow)?;
            let bytes = r.take(n, n)?;
            Ok(Heightmap {
                kind,
                words: LongWords { bytes, length },
            })
        })
    }
}
#[derive(Clone, Copy)]
pub struct BlockEntity<'a> {
    pub packed_xz: u8,
    pub y: i16,
    pub type_id: i32,
    pub compound: Option<&'a [u8]>,
}
#[derive(Clone, Copy)]
pub struct BlockEntities<'a> {
    bytes: &'a [u8],
    length: usize,
    limits: PlayLimits,
}
fn entity<'a>(r: &mut Reader<'a>, b: &mut Budget) -> Result<BlockEntity<'a>, PlayError> {
    Ok(BlockEntity {
        packed_xz: fixed::<1>(r)?[0],
        y: i16::from_be_bytes(fixed(r)?),
        type_id: r.varint()?,
        compound: compound(r, b)?,
    })
}
impl<'a> BlockEntities<'a> {
    pub fn len(self) -> usize {
        self.length
    }
    pub fn is_empty(self) -> bool {
        self.length == 0
    }
    pub fn iter(self) -> impl Iterator<Item = Result<BlockEntity<'a>, PlayError>> {
        let mut r = Reader::new(self.bytes);
        let mut b = Budget::new(self.limits);
        (0..self.length).map(move |_| entity(&mut r, &mut b))
    }
}
#[derive(Clone, Copy)]
pub struct LightArrays<'a> {
    bytes: &'a [u8],
    length: usize,
}
impl<'a> LightArrays<'a> {
    pub fn len(self) -> usize {
        self.length
    }
    pub fn is_empty(self) -> bool {
        self.length == 0
    }
    pub fn iter(self) -> impl Iterator<Item = Result<&'a [u8], PlayError>> {
        let mut r = Reader::new(self.bytes);
        (0..self.length).map(move |_| {
            let n = length(&mut r)?;
            Ok(r.take(n, n)?)
        })
    }
}
#[derive(Clone, Copy)]
pub struct ChunkData<'a> {
    encoded: &'a [u8],
    x: i32,
    z: i32,
    heightmaps: Heightmaps<'a>,
    sections: &'a [u8],
    entities: BlockEntities<'a>,
    masks: [&'a [u8]; 4],
    sky: LightArrays<'a>,
    block: LightArrays<'a>,
}
impl<'a> ChunkData<'a> {
    pub fn x(self) -> i32 {
        self.x
    }
    pub fn z(self) -> i32 {
        self.z
    }
    pub fn heightmaps(self) -> Heightmaps<'a> {
        self.heightmaps
    }
    pub fn sections(self) -> &'a [u8] {
        self.sections
    }
    pub fn entities(self) -> BlockEntities<'a> {
        self.entities
    }
    pub fn masks(self) -> [&'a [u8]; 4] {
        self.masks
    }
    pub fn sky_arrays(self) -> LightArrays<'a> {
        self.sky
    }
    pub fn block_arrays(self) -> LightArrays<'a> {
        self.block
    }
}
macro_rules! redacted{($($t:ident),+)=>{$(impl fmt::Debug for $t<'_>{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.debug_struct(stringify!($t)).finish_non_exhaustive()}})+};}
redacted!(
    Heightmaps,
    Heightmap,
    LongWords,
    BlockEntities,
    BlockEntity,
    LightArrays,
    ChunkData
);
fn consumed<'a>(start: &'a [u8], r: &Reader<'a>) -> &'a [u8] {
    &start[..start.len() - r.remaining().len()]
}
fn lights<'a>(r: &mut Reader<'a>, b: &mut Budget) -> Result<LightArrays<'a>, PlayError> {
    let length = count(r, b)?;
    let start = r.remaining();
    let maximum = b.limits.maximum_light_array_bytes;
    for _ in 0..length {
        bytes(r, b, maximum, PlayError::LightArrayLimit)?;
    }
    Ok(LightArrays {
        bytes: consumed(start, r),
        length,
    })
}
fn chunk<'a>(payload: &'a [u8], b: &mut Budget) -> Result<ChunkData<'a>, PlayError> {
    let mut r = Reader::new(payload);
    let x = r.i32_be()?;
    let z = r.i32_be()?;
    let n = count(&mut r, b)?;
    let start = r.remaining();
    for _ in 0..n {
        heightmap(&mut r, b)?;
    }
    let heightmaps = Heightmaps {
        bytes: consumed(start, &r),
        length: n,
    };
    let maximum = b.limits.maximum_sections_bytes;
    let sections = bytes(&mut r, b, maximum, PlayError::SectionsLimit)?;
    let n = count(&mut r, b)?;
    let start = r.remaining();
    for _ in 0..n {
        entity(&mut r, b)?;
    }
    let entities = BlockEntities {
        bytes: consumed(start, &r),
        length: n,
        limits: b.limits,
    };
    let maximum = b.limits.nested.maximum_payload_bytes;
    let mut masks = [&[][..]; 4];
    for mask in &mut masks {
        *mask = bytes(&mut r, b, maximum, PlayError::PayloadLimit)?;
    }
    let sky = lights(&mut r, b)?;
    let block = lights(&mut r, b)?;
    exact(&r)?;
    Ok(ChunkData {
        encoded: payload,
        x,
        z,
        heightmaps,
        sections,
        entities,
        masks,
        sky,
        block,
    })
}
#[derive(Debug, Clone, Copy)]
// Keep the validated borrowed envelope allocation-free. The target-independent
// compile-time ceiling below bounds inline custody instead of adding a Box.
#[allow(clippy::large_enum_variant)]
pub enum ClientboundPlay<'a> {
    KeepAlive(i64),
    Position(PositionCorrection),
    ChunkWithLight(ChunkData<'a>),
}
impl ClientboundPlay<'_> {
    pub fn id(self) -> i32 {
        match self {
            Self::KeepAlive(_) => 0x2d,
            Self::Position(_) => 0x49,
            Self::ChunkWithLight(_) => 0x2e,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerboundPlay {
    KeepAlive(i64),
    AcceptPosition(AcceptedPosition),
}
impl ServerboundPlay {
    pub fn id(self) -> i32 {
        match self {
            Self::KeepAlive(_) => 0x1c,
            Self::AcceptPosition(_) => 0,
        }
    }
}
pub fn decode_clientbound<'a>(
    id: i32,
    payload: &'a [u8],
    limits: PlayLimits,
) -> Result<ClientboundPlay<'a>, PlayError> {
    limits.validate()?;
    if payload.len() > limits.nested.maximum_payload_bytes {
        return Err(PlayError::PayloadLimit);
    }
    let mut r = Reader::new(payload);
    let v = match id {
        0x2d => ClientboundPlay::KeepAlive(i64_be(&mut r)?),
        0x49 => {
            let teleport_id = r.varint()?;
            let mut position_bits = [0; 3];
            let mut delta_bits = [0; 3];
            let mut rotation_bits = [0; 2];
            for v in &mut position_bits {
                *v = u64_be(&mut r)?
            }
            for v in &mut delta_bits {
                *v = u64_be(&mut r)?
            }
            for v in &mut rotation_bits {
                *v = u32_be(&mut r)?
            }
            ClientboundPlay::Position(PositionCorrection {
                teleport_id,
                position_bits,
                delta_bits,
                rotation_bits,
                flags: u32_be(&mut r)?,
            })
        }
        0x2e => {
            return Ok(ClientboundPlay::ChunkWithLight(chunk(
                payload,
                &mut Budget::new(limits),
            )?));
        }
        _ => return Err(PlayError::UnknownPacketId(id)),
    };
    exact(&r)?;
    Ok(v)
}
pub fn decode_serverbound(
    id: i32,
    payload: &[u8],
    limits: PlayLimits,
) -> Result<ServerboundPlay, PlayError> {
    limits.validate()?;
    if payload.len() > limits.nested.maximum_payload_bytes {
        return Err(PlayError::PayloadLimit);
    }
    let mut r = Reader::new(payload);
    let v = match id {
        0x1c => ServerboundPlay::KeepAlive(i64_be(&mut r)?),
        0 => {
            let teleport_id = r.varint()?;
            let mut position_bits = [0; 3];
            let mut rotation_bits = [0; 2];
            for v in &mut position_bits {
                *v = u64_be(&mut r)?
            }
            for v in &mut rotation_bits {
                *v = u32_be(&mut r)?
            }
            ServerboundPlay::AcceptPosition(AcceptedPosition {
                teleport_id,
                position_bits,
                rotation_bits,
            })
        }
        _ => return Err(PlayError::UnknownPacketId(id)),
    };
    exact(&r)?;
    Ok(v)
}
struct Sink<'a> {
    out: Option<&'a mut Vec<u8>>,
    length: usize,
    maximum: usize,
    budget: Budget,
}
impl Sink<'_> {
    fn bytes(&mut self, v: &[u8]) -> Result<(), PlayError> {
        let n = self
            .length
            .checked_add(v.len())
            .ok_or(PlayError::SizeOverflow)?;
        if n > self.maximum {
            return Err(PlayError::PayloadLimit);
        }
        if let Some(out) = self.out.as_mut() {
            out.extend_from_slice(v)
        }
        self.length = n;
        Ok(())
    }
    fn varint(&mut self, v: i32) -> Result<(), PlayError> {
        let (a, n) = encode_varint(v);
        self.bytes(&a[..n])
    }
}
fn render_client(p: &ClientboundPlay<'_>, s: &mut Sink<'_>) -> Result<(), PlayError> {
    match *p {
        ClientboundPlay::KeepAlive(v) => s.bytes(&v.to_be_bytes())?,
        ClientboundPlay::Position(v) => {
            s.varint(v.teleport_id)?;
            for n in v.position_bits {
                s.bytes(&n.to_be_bytes())?
            }
            for n in v.delta_bits {
                s.bytes(&n.to_be_bytes())?
            }
            for n in v.rotation_bits {
                s.bytes(&n.to_be_bytes())?
            }
            s.bytes(&v.flags.to_be_bytes())?
        }
        ClientboundPlay::ChunkWithLight(v) => {
            if v.encoded.len() > s.maximum {
                return Err(PlayError::PayloadLimit);
            }
            chunk(v.encoded, &mut s.budget)?;
            s.bytes(v.encoded)?
        }
    }
    Ok(())
}
fn render_server(p: &ServerboundPlay, s: &mut Sink<'_>) -> Result<(), PlayError> {
    match *p {
        ServerboundPlay::KeepAlive(v) => s.bytes(&v.to_be_bytes())?,
        ServerboundPlay::AcceptPosition(v) => {
            s.varint(v.teleport_id)?;
            for n in v.position_bits {
                s.bytes(&n.to_be_bytes())?
            }
            for n in v.rotation_bits {
                s.bytes(&n.to_be_bytes())?
            }
        }
    }
    Ok(())
}
fn encode(
    limits: PlayLimits,
    render: impl Fn(&mut Sink<'_>) -> Result<(), PlayError>,
) -> Result<Vec<u8>, PlayError> {
    limits.validate()?;
    let mut count = Sink {
        out: None,
        length: 0,
        maximum: limits.nested.maximum_payload_bytes,
        budget: Budget::new(limits),
    };
    render(&mut count)?;
    let used = limits.nested.maximum_work_units - count.budget.work;
    if used > count.budget.work {
        return Err(PlayError::WorkLimit);
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(count.length)
        .map_err(|_| PlayError::AllocationCapacity)?;
    let mut budget = Budget::new(limits);
    budget.work = count.budget.work;
    let mut fill = Sink {
        out: Some(&mut output),
        length: 0,
        maximum: limits.nested.maximum_payload_bytes,
        budget,
    };
    render(&mut fill)?;
    Ok(output)
}
pub fn encode_clientbound(
    p: &ClientboundPlay<'_>,
    limits: PlayLimits,
) -> Result<Vec<u8>, PlayError> {
    encode(limits, |s| render_client(p, s))
}
pub fn encode_serverbound(p: &ServerboundPlay, limits: PlayLimits) -> Result<Vec<u8>, PlayError> {
    encode(limits, |s| render_server(p, s))
}
const _: () = assert!(core::mem::size_of::<ClientboundPlay<'static>>() <= 320);
