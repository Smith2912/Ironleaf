//! Original borrowed nested configuration subset; structural NBT is not registry/component meaning.
pub mod builder;
use core::fmt;
use ironleaf_nbt::{
    NbtError, NbtLimits, RootMode, parse_prefix,
    text::{Mutf8Error, Mutf8Limits, ValidationMode, validate_mutf8},
    views::{ValueView, view_exact},
};
use ironleaf_wire::{
    WireError,
    primitive::{Reader, StringLimits, encode_varint},
};
pub const MAXIMUM_PAYLOAD_BYTES: usize = 2097151;
/// Ceiling for any one count prefix or NBT collection.
pub const MAXIMUM_ENTRIES: usize = 4096;
/// Aggregate across the packet. Protocol 777 tags alone require 20,450
/// entries (15 registries, 773 tags and 19,662 member IDs).
pub const MAXIMUM_TOTAL_ENTRIES: usize = 24_576;
pub const MAXIMUM_NBT_NODES: usize = 65536;
pub const MAXIMUM_WORK_UNITS: usize = 134217728;

#[derive(Debug, Clone, Copy)]
pub struct NestedLimits {
    pub maximum_payload_bytes: usize,
    pub maximum_entries: usize,
    pub maximum_text_bytes: usize,
    pub maximum_nbt_bytes: usize,
    pub maximum_nbt_nodes: usize,
    pub maximum_work_units: usize,
    pub nbt: NbtLimits,
}
impl NestedLimits {
    pub fn validate(self) -> Result<(), NestedError> {
        if self.maximum_payload_bytes == 0
            || self.maximum_payload_bytes > MAXIMUM_PAYLOAD_BYTES
            || self.maximum_entries > MAXIMUM_TOTAL_ENTRIES
            || self.maximum_text_bytes > self.maximum_payload_bytes
            || self.maximum_nbt_bytes > self.maximum_payload_bytes
            || self.maximum_nbt_nodes > MAXIMUM_NBT_NODES
            || self.maximum_work_units > MAXIMUM_WORK_UNITS
            || self.nbt.maximum_bytes > self.maximum_payload_bytes
            || !(1..=64).contains(&self.nbt.maximum_depth)
            || self.nbt.maximum_tags > MAXIMUM_NBT_NODES
            || self.nbt.maximum_collection_length > MAXIMUM_ENTRIES
            || self.nbt.maximum_string_bytes > 65535
        {
            return Err(NestedError::InvalidLimits);
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NestedError {
    InvalidLimits,
    PayloadLimit,
    EntryLimit,
    TextLimit,
    NbtByteLimit,
    NbtNodeLimit,
    WorkLimit,
    SizeOverflow,
    UnknownPacketId(i32),
    TrailingPayload,
    Wire(WireError),
    Nbt(NbtError),
    Mutf8(Mutf8Error),
    AllocationCapacity,
}
impl From<WireError> for NestedError {
    fn from(e: WireError) -> Self {
        Self::Wire(e)
    }
}
impl From<NbtError> for NestedError {
    fn from(e: NbtError) -> Self {
        Self::Nbt(e)
    }
}
impl From<Mutf8Error> for NestedError {
    fn from(e: Mutf8Error) -> Self {
        Self::Mutf8(e)
    }
}
#[derive(Clone, Copy)]
struct Budget {
    limits: NestedLimits,
    entries: usize,
    text: usize,
    nbt_bytes: usize,
    nodes: usize,
    work: usize,
}
impl Budget {
    fn new(limits: NestedLimits) -> Self {
        Self {
            limits,
            entries: limits.maximum_entries,
            text: limits.maximum_text_bytes,
            nbt_bytes: limits.maximum_nbt_bytes,
            nodes: limits.maximum_nbt_nodes,
            work: limits.maximum_work_units,
        }
    }
    fn work(&mut self, n: usize) -> Result<(), NestedError> {
        self.work = self.work.checked_sub(n).ok_or(NestedError::WorkLimit)?;
        Ok(())
    }
    fn entries(&mut self, n: usize) -> Result<(), NestedError> {
        self.entries = self.entries.checked_sub(n).ok_or(NestedError::EntryLimit)?;
        self.work(n)
    }
    fn text(&mut self, n: usize) -> Result<(), NestedError> {
        self.text = self.text.checked_sub(n).ok_or(NestedError::TextLimit)?;
        self.work(n)
    }
}
fn exact(reader: &Reader<'_>) -> Result<(), NestedError> {
    if reader.remaining().is_empty() {
        Ok(())
    } else {
        Err(NestedError::TrailingPayload)
    }
}
fn boolean(reader: &mut Reader<'_>) -> Result<bool, NestedError> {
    Ok(reader.take(1, 1)?[0] != 0)
}
fn count(
    reader: &mut Reader<'_>,
    budget: &mut Budget,
    maximum: usize,
) -> Result<usize, NestedError> {
    let n = usize::try_from(reader.varint()?)
        .map_err(|_| NestedError::Wire(WireError::NegativeLength))?;
    if n > maximum {
        return Err(NestedError::EntryLimit);
    }
    budget.entries(n)?;
    Ok(n)
}
fn text<'a>(
    reader: &mut Reader<'a>,
    budget: &mut Budget,
    units: usize,
) -> Result<&'a str, NestedError> {
    let mut candidate = reader.clone();
    let n = usize::try_from(candidate.varint()?)
        .map_err(|_| NestedError::Wire(WireError::NegativeLength))?;
    if n > units * 3 {
        return Err(NestedError::Wire(WireError::LimitExceeded));
    }
    budget.text(n)?;
    let result = reader.string_utf8(StringLimits {
        maximum_bytes: n,
        maximum_utf16_units: units,
    })?;
    Ok(result)
}
fn uuid(reader: &mut Reader<'_>) -> Result<[u8; 16], NestedError> {
    let mut id = [0; 16];
    id.copy_from_slice(reader.take(16, 16)?);
    Ok(id)
}

/// Validated unnamed root bytes; permitted tag structure does not establish semantic schema.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct NbtValue<'a> {
    bytes: &'a [u8],
    tag: u8,
}
impl fmt::Debug for NbtValue<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NbtValue")
            .field("tag", &self.tag)
            .finish_non_exhaustive()
    }
}
impl<'a> NbtValue<'a> {
    pub fn from_encoded(input: &'a [u8], limits: NestedLimits) -> Result<Self, NestedError> {
        limits.validate()?;
        if input.len() > limits.maximum_payload_bytes {
            return Err(NestedError::PayloadLimit);
        }
        let mut reader = Reader::new(input);
        let result = nbt(&mut reader, &mut Budget::new(limits))?;
        exact(&reader)?;
        Ok(result)
    }
    pub fn bytes(self) -> &'a [u8] {
        self.bytes
    }
    pub fn root_tag(self) -> u8 {
        self.tag
    }
}
fn nbt_text(bytes: &[u8], budget: &mut Budget) -> Result<(), NestedError> {
    budget.text(bytes.len())?;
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
fn walk(value: ValueView<'_>, budget: &mut Budget) -> Result<(), NestedError> {
    match value {
        ValueView::String(bytes) => nbt_text(bytes, budget)?,
        ValueView::Compound(compound) => {
            for entry in compound.entries() {
                let entry = entry?;
                nbt_text(entry.name, budget)?;
                walk(entry.value, budget)?;
            }
        }
        ValueView::List(list) => {
            for value in list.iter() {
                walk(value?, budget)?;
            }
        }
        _ => {}
    }
    Ok(())
}
fn nbt<'a>(reader: &mut Reader<'a>, budget: &mut Budget) -> Result<NbtValue<'a>, NestedError> {
    let cap = budget.limits.nbt.maximum_bytes.min(budget.nbt_bytes);
    if cap == 0 {
        return Err(NestedError::NbtByteLimit);
    }
    if budget.nodes == 0 {
        return Err(NestedError::NbtNodeLimit);
    }
    let window = &reader.remaining()[..reader.remaining().len().min(cap)];
    let work = window
        .len()
        .checked_mul(
            budget
                .limits
                .nbt
                .maximum_depth
                .checked_add(3)
                .ok_or(NestedError::SizeOverflow)?,
        )
        .ok_or(NestedError::SizeOverflow)?;
    budget.work(work)?; // Conservative lazy-view/traversal allowance before any root parse.
    let mut limits = budget.limits.nbt;
    limits.maximum_bytes = window.len();
    limits.maximum_tags = limits.maximum_tags.min(budget.nodes);
    limits.maximum_string_bytes = limits.maximum_string_bytes.min(budget.text);
    let root = parse_prefix(window, RootMode::UnnamedNetwork, limits)?;
    let bytes = &window[..root.consumed];
    budget.nbt_bytes = budget
        .nbt_bytes
        .checked_sub(bytes.len())
        .ok_or(NestedError::NbtByteLimit)?;
    budget.nodes = budget
        .nodes
        .checked_sub(root.tag_count)
        .ok_or(NestedError::NbtNodeLimit)?;
    let view = view_exact(bytes, RootMode::UnnamedNetwork, limits)?;
    walk(view.value, budget)?;
    reader.take(root.consumed, root.consumed)?;
    Ok(NbtValue {
        bytes,
        tag: root.tag_id,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RegistryEntry<'a> {
    pub name: &'a str,
    pub value: Option<NbtValue<'a>>,
}
#[derive(Clone, Copy)]
pub struct RegistryEntries<'a> {
    bytes: &'a [u8],
    length: usize,
    limits: NestedLimits,
}
fn registry_entry<'a>(
    reader: &mut Reader<'a>,
    budget: &mut Budget,
) -> Result<RegistryEntry<'a>, NestedError> {
    Ok(RegistryEntry {
        name: text(reader, budget, 32767)?,
        value: if boolean(reader)? {
            Some(nbt(reader, budget)?)
        } else {
            None
        },
    })
}
impl<'a> RegistryEntries<'a> {
    pub fn len(self) -> usize {
        self.length
    }
    pub fn is_empty(self) -> bool {
        self.length == 0
    }
    pub fn iter(self) -> impl Iterator<Item = Result<RegistryEntry<'a>, NestedError>> {
        let mut reader = Reader::new(self.bytes);
        let mut budget = Budget::new(self.limits);
        (0..self.length).map(move |_| registry_entry(&mut reader, &mut budget))
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct EntryIds<'a> {
    bytes: &'a [u8],
    length: usize,
}
impl EntryIds<'_> {
    pub fn len(self) -> usize {
        self.length
    }
    pub fn is_empty(self) -> bool {
        self.length == 0
    }
    pub fn iter(self) -> impl Iterator<Item = Result<i32, NestedError>> {
        let mut r = Reader::new(self.bytes);
        (0..self.length).map(move |_| r.varint().map_err(NestedError::Wire))
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Tag<'a> {
    pub name: &'a str,
    pub entries: EntryIds<'a>,
}
#[derive(Clone, Copy)]
pub struct Tags<'a> {
    bytes: &'a [u8],
    length: usize,
    limits: NestedLimits,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TagGroup<'a> {
    pub registry: &'a str,
    pub tags: Tags<'a>,
}
#[derive(Clone, Copy)]
pub struct TagGroups<'a> {
    bytes: &'a [u8],
    length: usize,
    limits: NestedLimits,
}
fn tag<'a>(reader: &mut Reader<'a>, budget: &mut Budget) -> Result<Tag<'a>, NestedError> {
    let name = text(reader, budget, 32767)?;
    let length = count(reader, budget, MAXIMUM_ENTRIES)?;
    let start = reader.remaining();
    for _ in 0..length {
        reader.varint()?;
    }
    Ok(Tag {
        name,
        entries: EntryIds {
            bytes: &start[..start.len() - reader.remaining().len()],
            length,
        },
    })
}
fn group<'a>(reader: &mut Reader<'a>, budget: &mut Budget) -> Result<TagGroup<'a>, NestedError> {
    let registry = text(reader, budget, 32767)?;
    let length = count(reader, budget, MAXIMUM_ENTRIES)?;
    let start = reader.remaining();
    for _ in 0..length {
        tag(reader, budget)?;
    }
    Ok(TagGroup {
        registry,
        tags: Tags {
            bytes: &start[..start.len() - reader.remaining().len()],
            length,
            limits: budget.limits,
        },
    })
}
impl<'a> Tags<'a> {
    pub fn len(self) -> usize {
        self.length
    }
    pub fn is_empty(self) -> bool {
        self.length == 0
    }
    pub fn iter(self) -> impl Iterator<Item = Result<Tag<'a>, NestedError>> {
        let mut r = Reader::new(self.bytes);
        let mut b = Budget::new(self.limits);
        (0..self.length).map(move |_| tag(&mut r, &mut b))
    }
}
impl<'a> TagGroups<'a> {
    pub fn len(self) -> usize {
        self.length
    }
    pub fn is_empty(self) -> bool {
        self.length == 0
    }
    pub fn iter(self) -> impl Iterator<Item = Result<TagGroup<'a>, NestedError>> {
        let mut r = Reader::new(self.bytes);
        let mut b = Budget::new(self.limits);
        (0..self.length).map(move |_| group(&mut r, &mut b))
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ReportDetail<'a> {
    pub key: &'a str,
    pub value: &'a str,
}
#[derive(Clone, Copy)]
pub struct ReportDetails<'a> {
    bytes: &'a [u8],
    length: usize,
    limits: NestedLimits,
}
fn detail<'a>(
    reader: &mut Reader<'a>,
    budget: &mut Budget,
) -> Result<ReportDetail<'a>, NestedError> {
    Ok(ReportDetail {
        key: text(reader, budget, 128)?,
        value: text(reader, budget, 4096)?,
    })
}
impl<'a> ReportDetails<'a> {
    pub fn len(self) -> usize {
        self.length
    }
    pub fn is_empty(self) -> bool {
        self.length == 0
    }
    pub fn iter(self) -> impl Iterator<Item = Result<ReportDetail<'a>, NestedError>> {
        let mut r = Reader::new(self.bytes);
        let mut b = Budget::new(self.limits);
        (0..self.length).map(move |_| detail(&mut r, &mut b))
    }
}
macro_rules! redacted {($($name:ident),+)=>{$(impl fmt::Debug for $name<'_>{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {f.debug_struct(stringify!($name)).finish_non_exhaustive()}})+};}
redacted!(
    RegistryEntry,
    RegistryEntries,
    EntryIds,
    Tag,
    Tags,
    TagGroup,
    TagGroups,
    ReportDetail,
    ReportDetails
);
// Equality compares validated encoded representation, not the operator validation policy.
macro_rules! view_eq {($($name:ident),+)=>{$(impl PartialEq for $name<'_>{fn eq(&self,other:&Self)->bool{self.bytes==other.bytes&&self.length==other.length}}impl Eq for $name<'_>{})+};}
view_eq!(RegistryEntries, Tags, TagGroups, ReportDetails);
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ClientboundNested<'a> {
    RegistryData {
        registry: &'a str,
        entries: RegistryEntries<'a>,
    },
    Tags(TagGroups<'a>),
    ResourcePackRemoval {
        id: Option<[u8; 16]>,
    },
    ResourcePackAddition {
        id: [u8; 16],
        url: &'a str,
        hash: &'a str,
        required: bool,
        prompt: Option<NbtValue<'a>>,
    },
    ReportDetails(ReportDetails<'a>),
}
impl ClientboundNested<'_> {
    pub fn id(&self) -> i32 {
        match self {
            Self::RegistryData { .. } => 7,
            Self::Tags(_) => 0x0e,
            Self::ResourcePackRemoval { .. } => 8,
            Self::ResourcePackAddition { .. } => 9,
            Self::ReportDetails(_) => 0x10,
        }
    }
}
impl fmt::Debug for ClientboundNested<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientboundNested")
            .field("id", &self.id())
            .finish_non_exhaustive()
    }
}

pub fn decode_clientbound<'a>(
    id: i32,
    payload: &'a [u8],
    limits: NestedLimits,
) -> Result<ClientboundNested<'a>, NestedError> {
    limits.validate()?;
    if payload.len() > limits.maximum_payload_bytes {
        return Err(NestedError::PayloadLimit);
    }
    let mut reader = Reader::new(payload);
    let mut budget = Budget::new(limits);
    let packet = match id {
        7 => {
            let registry = text(&mut reader, &mut budget, 32767)?;
            let length = count(&mut reader, &mut budget, MAXIMUM_ENTRIES)?;
            let start = reader.remaining();
            for _ in 0..length {
                registry_entry(&mut reader, &mut budget)?;
            }
            ClientboundNested::RegistryData {
                registry,
                entries: RegistryEntries {
                    bytes: &start[..start.len() - reader.remaining().len()],
                    length,
                    limits,
                },
            }
        }
        0x0e => {
            let length = count(&mut reader, &mut budget, MAXIMUM_ENTRIES)?;
            let start = reader.remaining();
            for _ in 0..length {
                group(&mut reader, &mut budget)?;
            }
            ClientboundNested::Tags(TagGroups {
                bytes: &start[..start.len() - reader.remaining().len()],
                length,
                limits,
            })
        }
        8 => ClientboundNested::ResourcePackRemoval {
            id: if boolean(&mut reader)? {
                Some(uuid(&mut reader)?)
            } else {
                None
            },
        },
        9 => ClientboundNested::ResourcePackAddition {
            id: uuid(&mut reader)?,
            url: text(&mut reader, &mut budget, 32767)?,
            hash: text(&mut reader, &mut budget, 40)?,
            required: boolean(&mut reader)?,
            prompt: if boolean(&mut reader)? {
                Some(nbt(&mut reader, &mut budget)?)
            } else {
                None
            },
        },
        0x10 => {
            let length = count(&mut reader, &mut budget, 32)?;
            let start = reader.remaining();
            for _ in 0..length {
                detail(&mut reader, &mut budget)?;
            }
            ClientboundNested::ReportDetails(ReportDetails {
                bytes: &start[..start.len() - reader.remaining().len()],
                length,
                limits,
            })
        }
        _ => return Err(NestedError::UnknownPacketId(id)),
    };
    exact(&reader)?;
    Ok(packet)
}

struct Sink<'a> {
    output: Option<&'a mut Vec<u8>>,
    length: usize,
    maximum: usize,
    budget: Budget,
}
impl Sink<'_> {
    fn bytes(&mut self, bytes: &[u8]) -> Result<(), NestedError> {
        let n = self
            .length
            .checked_add(bytes.len())
            .ok_or(NestedError::SizeOverflow)?;
        if n > self.maximum {
            return Err(NestedError::PayloadLimit);
        }
        if let Some(output) = self.output.as_mut() {
            output.extend_from_slice(bytes);
        }
        self.length = n;
        Ok(())
    }
    fn varint(&mut self, n: i32) -> Result<(), NestedError> {
        let (bytes, n) = encode_varint(n);
        self.bytes(&bytes[..n])
    }
    fn boolean(&mut self, value: bool) -> Result<(), NestedError> {
        self.bytes(&[u8::from(value)])
    }
    fn text(&mut self, value: &str, units: usize) -> Result<(), NestedError> {
        if value.len() > units * 3 {
            return Err(NestedError::Wire(WireError::LimitExceeded));
        }
        self.budget.text(value.len())?;
        let mut remaining = units;
        for c in value.chars() {
            remaining = remaining
                .checked_sub(c.len_utf16())
                .ok_or(NestedError::Wire(WireError::LimitExceeded))?;
        }
        self.validated_text(value)
    }
    fn validated_text(&mut self, value: &str) -> Result<(), NestedError> {
        self.varint(i32::try_from(value.len()).map_err(|_| NestedError::SizeOverflow)?)?;
        self.bytes(value.as_bytes())
    }
    fn count(&mut self, n: usize, maximum: usize) -> Result<(), NestedError> {
        if n > maximum {
            return Err(NestedError::EntryLimit);
        }
        self.budget.entries(n)?;
        self.varint(i32::try_from(n).map_err(|_| NestedError::SizeOverflow)?)
    }
    fn nbt(&mut self, value: NbtValue<'_>) -> Result<(), NestedError> {
        let mut reader = Reader::new(value.bytes);
        nbt(&mut reader, &mut self.budget)?;
        exact(&reader)?;
        self.bytes(value.bytes)
    }
}
fn render(packet: &ClientboundNested<'_>, sink: &mut Sink<'_>) -> Result<(), NestedError> {
    match *packet {
        ClientboundNested::RegistryData { registry, entries } => {
            sink.text(registry, 32767)?;
            sink.count(entries.len(), MAXIMUM_ENTRIES)?;
            let mut reader = Reader::new(entries.bytes);
            for _ in 0..entries.len() {
                let name = text(&mut reader, &mut sink.budget, 32767)?;
                sink.validated_text(name)?;
                let present = boolean(&mut reader)?;
                sink.boolean(present)?;
                if present {
                    let value = nbt(&mut reader, &mut sink.budget)?;
                    sink.bytes(value.bytes)?;
                }
            }
            exact(&reader)?;
        }
        ClientboundNested::Tags(groups) => {
            sink.count(groups.len(), MAXIMUM_ENTRIES)?;
            let mut reader = Reader::new(groups.bytes);
            for _ in 0..groups.len() {
                let registry = text(&mut reader, &mut sink.budget, 32767)?;
                sink.validated_text(registry)?;
                let tags = count(&mut reader, &mut sink.budget, MAXIMUM_ENTRIES)?;
                sink.varint(tags as i32)?;
                for _ in 0..tags {
                    let name = text(&mut reader, &mut sink.budget, 32767)?;
                    sink.validated_text(name)?;
                    let ids = count(&mut reader, &mut sink.budget, MAXIMUM_ENTRIES)?;
                    sink.varint(ids as i32)?;
                    for _ in 0..ids {
                        sink.varint(reader.varint()?)?;
                    }
                }
            }
            exact(&reader)?;
        }
        ClientboundNested::ResourcePackRemoval { id } => {
            sink.boolean(id.is_some())?;
            if let Some(id) = id {
                sink.bytes(&id)?;
            }
        }
        ClientboundNested::ResourcePackAddition {
            id,
            url,
            hash,
            required,
            prompt,
        } => {
            sink.bytes(&id)?;
            sink.text(url, 32767)?;
            sink.text(hash, 40)?;
            sink.boolean(required)?;
            sink.boolean(prompt.is_some())?;
            if let Some(value) = prompt {
                sink.nbt(value)?;
            }
        }
        ClientboundNested::ReportDetails(details) => {
            sink.count(details.len(), 32)?;
            let mut reader = Reader::new(details.bytes);
            for _ in 0..details.len() {
                let key = text(&mut reader, &mut sink.budget, 128)?;
                sink.validated_text(key)?;
                let value = text(&mut reader, &mut sink.budget, 4096)?;
                sink.validated_text(value)?;
            }
            exact(&reader)?;
        }
    }
    Ok(())
}
/// Counts and validates all fields before output allocation; no framing/ID included.
pub fn encode_clientbound(
    packet: &ClientboundNested<'_>,
    limits: NestedLimits,
) -> Result<Vec<u8>, NestedError> {
    limits.validate()?;
    let mut count = Sink {
        output: None,
        length: 0,
        maximum: limits.maximum_payload_bytes,
        budget: Budget::new(limits),
    };
    render(packet, &mut count)?;
    // Both render passes share one logical work account; reject before allocation
    // if the identical immutable second pass cannot fit the remaining allowance.
    let used = limits.maximum_work_units - count.budget.work;
    if used > count.budget.work {
        return Err(NestedError::WorkLimit);
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(count.length)
        .map_err(|_| NestedError::AllocationCapacity)?;
    let mut budget = Budget::new(limits);
    budget.work = count.budget.work;
    let mut fill = Sink {
        output: Some(&mut output),
        length: 0,
        maximum: limits.maximum_payload_bytes,
        budget,
    };
    render(packet, &mut fill)?;
    Ok(output)
}
const _: () = assert!(core::mem::size_of::<ClientboundNested<'static>>() <= 256);
