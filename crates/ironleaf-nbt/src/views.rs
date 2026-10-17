//! Typed borrowed views constructed only after complete structural validation.

use core::iter::FusedIterator;
use ironleaf_wire::{WireError, primitive::Reader};

use crate::{NbtError, NbtLimits, RootMode, Traversal, parse_exact, parse_reader};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RootView<'a> {
    pub name: Option<&'a [u8]>,
    pub value: ValueView<'a>,
    pub consumed: usize,
    pub tag_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueView<'a> {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    FloatBits(u32),
    DoubleBits(u64),
    ByteArray(&'a [u8]),
    String(&'a [u8]),
    List(ListView<'a>),
    Compound(CompoundView<'a>),
    IntArray(IntArrayView<'a>),
    LongArray(LongArrayView<'a>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NamedValue<'a> {
    pub name: &'a [u8],
    pub value: ValueView<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookupError {
    Nbt(NbtError),
    DuplicateName,
}

/// Validate an exact root before constructing any typed container wrapper.
pub fn view_exact(
    input: &[u8],
    mode: RootMode,
    limits: NbtLimits,
) -> Result<RootView<'_>, NbtError> {
    let root = parse_exact(input, mode, limits)?;
    Ok(RootView {
        name: root.name,
        value: typed_payload(root.tag_id, root.payload, 1, limits)?,
        consumed: root.consumed,
        tag_count: root.tag_count,
    })
}

/// Advance the caller Reader only after validation and typed construction succeed.
pub fn view_reader<'a>(
    reader: &mut Reader<'a>,
    mode: RootMode,
    limits: NbtLimits,
) -> Result<RootView<'a>, NbtError> {
    let mut candidate = reader.clone();
    let root = parse_reader(&mut candidate, mode, limits)?;
    let view = RootView {
        name: root.name,
        value: typed_payload(root.tag_id, root.payload, 1, limits)?,
        consumed: root.consumed,
        tag_count: root.tag_count,
    };
    *reader = candidate;
    Ok(view)
}

// Only called on payload slices validated by the structural parser. There is no
// public conversion from the caller-forgeable ParsedRoot into container views.
fn typed_payload<'a>(
    tag_id: u8,
    payload: &'a [u8],
    depth: usize,
    limits: NbtLimits,
) -> Result<ValueView<'a>, NbtError> {
    let mut reader = Reader::new(payload);
    Ok(match tag_id {
        1 => ValueView::Byte(reader.take(1, 1)?[0] as i8),
        2 => ValueView::Short(reader.u16_be()? as i16),
        3 => ValueView::Int(reader.i32_be()?),
        4 => ValueView::Long(reader.i64_be()?),
        5 => ValueView::FloatBits(reader.i32_be()? as u32),
        6 => ValueView::DoubleBits(reader.i64_be()? as u64),
        7 => ValueView::ByteArray(array_bytes(&mut reader, 1)?),
        8 => {
            let count = usize::from(reader.u16_be()?);
            ValueView::String(reader.take(count, count)?)
        }
        9 => {
            let element_tag = reader.take(1, 1)?[0];
            let count = usize::try_from(reader.i32_be()?).map_err(|_| NbtError::NegativeLength)?;
            ValueView::List(ListView {
                bytes: reader.remaining(),
                count,
                element_tag,
                depth,
                limits,
            })
        }
        10 => ValueView::Compound(CompoundView {
            bytes: payload,
            depth,
            limits,
        }),
        11 => ValueView::IntArray(IntArrayView {
            bytes: array_bytes(&mut reader, 4)?,
        }),
        12 => ValueView::LongArray(LongArrayView {
            bytes: array_bytes(&mut reader, 8)?,
        }),
        _ => return Err(NbtError::UnknownTag(tag_id)),
    })
}

fn array_bytes<'a>(reader: &mut Reader<'a>, width: usize) -> Result<&'a [u8], NbtError> {
    let count = usize::try_from(reader.i32_be()?).map_err(|_| NbtError::NegativeLength)?;
    let length = count.checked_mul(width).ok_or(NbtError::SizeOverflow)?;
    Ok(reader.take(length, length)?)
}

// Reuse the authored structural traversal for each lazy child boundary. Original
// root limits and absolute depth survive nesting; this does not reset depth to 1.
fn next_payload<'a>(
    reader: &mut Reader<'a>,
    tag_id: u8,
    depth: usize,
    limits: NbtLimits,
) -> Result<ValueView<'a>, NbtError> {
    let mut candidate = reader.clone();
    let start = candidate.remaining();
    let mut traversal = Traversal {
        reader: &mut candidate,
        limits,
        tag_count: 0,
    };
    traversal.payload(tag_id, depth)?;
    let length = start.len() - candidate.remaining().len();
    let value = typed_payload(tag_id, &start[..length], depth, limits)?;
    *reader = candidate;
    Ok(value)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListView<'a> {
    bytes: &'a [u8],
    count: usize,
    element_tag: u8,
    depth: usize,
    limits: NbtLimits,
}

impl<'a> ListView<'a> {
    pub fn len(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
    pub fn element_tag(&self) -> u8 {
        self.element_tag
    }
    pub fn iter(&self) -> ListIter<'a> {
        ListIter {
            reader: Reader::new(self.bytes),
            remaining: self.count,
            element_tag: self.element_tag,
            depth: self.depth,
            limits: self.limits,
            failed: false,
        }
    }
}

#[derive(Clone)]
pub struct ListIter<'a> {
    reader: Reader<'a>,
    remaining: usize,
    element_tag: u8,
    depth: usize,
    limits: NbtLimits,
    failed: bool,
}

impl<'a> Iterator for ListIter<'a> {
    type Item = Result<ValueView<'a>, NbtError>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.failed || self.remaining == 0 {
            return None;
        }
        let result = self
            .depth
            .checked_add(1)
            .ok_or(NbtError::SizeOverflow)
            .and_then(|depth| next_payload(&mut self.reader, self.element_tag, depth, self.limits));
        if result.is_err() {
            self.failed = true;
        } else {
            self.remaining -= 1;
        }
        Some(result)
    }
}

impl FusedIterator for ListIter<'_> {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompoundView<'a> {
    bytes: &'a [u8],
    depth: usize,
    limits: NbtLimits,
}

impl<'a> CompoundView<'a> {
    pub fn entries(&self) -> CompoundIter<'a> {
        CompoundIter {
            reader: Reader::new(self.bytes),
            depth: self.depth,
            limits: self.limits,
            done: false,
        }
    }

    /// First physical exact-byte name match; no text decoding or deduplication.
    pub fn find_first(&self, rawname: &[u8]) -> Result<Option<ValueView<'a>>, NbtError> {
        for entry in self.entries() {
            let entry = entry?;
            if entry.name == rawname {
                return Ok(Some(entry.value));
            }
        }
        Ok(None)
    }

    /// Scan all children and reject multiple exact-byte matches.
    pub fn find_unique(&self, rawname: &[u8]) -> Result<Option<ValueView<'a>>, LookupError> {
        let mut found = None;
        let mut duplicate = false;
        for entry in self.entries() {
            let entry = entry.map_err(LookupError::Nbt)?;
            if entry.name == rawname {
                if found.is_some() {
                    duplicate = true;
                } else {
                    found = Some(entry.value);
                }
            }
        }
        if duplicate {
            return Err(LookupError::DuplicateName);
        }
        Ok(found)
    }
}

#[derive(Clone)]
pub struct CompoundIter<'a> {
    reader: Reader<'a>,
    depth: usize,
    limits: NbtLimits,
    done: bool,
}

impl<'a> CompoundIter<'a> {
    fn entry(&mut self) -> Result<Option<NamedValue<'a>>, NbtError> {
        let tag_id = self.reader.take(1, 1)?[0];
        if tag_id == 0 {
            return Ok(None);
        }
        let name_length = usize::from(self.reader.u16_be()?);
        if name_length > self.limits.maximum_string_bytes {
            return Err(NbtError::StringLimit);
        }
        let name = self.reader.take(name_length, name_length)?;
        let depth = self.depth.checked_add(1).ok_or(NbtError::SizeOverflow)?;
        let value = next_payload(&mut self.reader, tag_id, depth, self.limits)?;
        Ok(Some(NamedValue { name, value }))
    }
}

impl<'a> Iterator for CompoundIter<'a> {
    type Item = Result<NamedValue<'a>, NbtError>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        match self.entry() {
            Ok(Some(entry)) => Some(Ok(entry)),
            Ok(None) => {
                self.done = true;
                None
            }
            Err(error) => {
                self.done = true;
                Some(Err(error))
            }
        }
    }
}

impl FusedIterator for CompoundIter<'_> {}

macro_rules! integer_array {
    ($view:ident, $iter:ident, $integer:ty, $width:expr) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct $view<'a> {
            bytes: &'a [u8],
        }
        impl<'a> $view<'a> {
            pub fn len(&self) -> usize {
                self.bytes.len() / $width
            }
            pub fn is_empty(&self) -> bool {
                self.bytes.is_empty()
            }
            pub fn get(&self, index: usize) -> Option<$integer> {
                let start = index.checked_mul($width)?;
                let end = start.checked_add($width)?;
                let bytes = self.bytes.get(start..end)?;
                Some(<$integer>::from_be_bytes(bytes.try_into().ok()?))
            }
            pub fn iter(&self) -> $iter<'a> {
                $iter {
                    remaining: self.bytes,
                }
            }
        }
        #[derive(Clone)]
        pub struct $iter<'a> {
            remaining: &'a [u8],
        }
        impl Iterator for $iter<'_> {
            type Item = Result<$integer, NbtError>;
            fn next(&mut self) -> Option<Self::Item> {
                if self.remaining.is_empty() {
                    return None;
                }
                let result = self
                    .remaining
                    .get(..$width)
                    .and_then(|bytes| bytes.try_into().ok())
                    .map(<$integer>::from_be_bytes)
                    .ok_or(NbtError::Wire(WireError::Incomplete));
                if result.is_err() {
                    self.remaining = &[];
                } else {
                    self.remaining = &self.remaining[$width..];
                }
                Some(result)
            }
        }
        impl FusedIterator for $iter<'_> {}
    };
}

integer_array!(IntArrayView, IntArrayIter, i32, 4);
integer_array!(LongArrayView, LongArrayIter, i64, 8);
