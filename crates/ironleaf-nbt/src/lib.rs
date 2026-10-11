//! Original bounded, borrowed NBT structural traversal; no AST or heap allocation.
//! Historical format evidence does not establish Java 26.3 packet compatibility.

pub mod text;
pub mod text_write;
pub mod views;

use ironleaf_wire::{WireError, primitive::Reader};

const HARD_MAXIMUM_DEPTH: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootMode {
    NamedFile,
    UnnamedNetwork,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NbtLimits {
    pub maximum_bytes: usize,
    pub maximum_depth: usize,
    pub maximum_tags: usize,
    pub maximum_collection_length: usize,
    pub maximum_string_bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedRoot<'a> {
    pub tag_id: u8,
    pub name: Option<&'a [u8]>,
    pub payload: &'a [u8],
    pub consumed: usize,
    pub tag_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NbtError {
    Wire(WireError),
    InputLimit,
    InvalidLimits,
    UnknownTag(u8),
    InvalidRoot,
    NegativeLength,
    CollectionLimit,
    StringLimit,
    TagLimit,
    DepthLimit,
    SizeOverflow,
    InvalidListType,
    TrailingData,
}

impl From<WireError> for NbtError {
    fn from(error: WireError) -> Self {
        Self::Wire(error)
    }
}

/// Parse one prefix. The byte limit applies to the entire supplied input,
/// including any trailing bytes; the returned slices borrow that input.
pub fn parse_prefix(
    input: &[u8],
    mode: RootMode,
    limits: NbtLimits,
) -> Result<ParsedRoot<'_>, NbtError> {
    parse_reader(&mut Reader::new(input), mode, limits)
}

/// Parse one root and reject any trailing bytes in the supplied buffer.
pub fn parse_exact(
    input: &[u8],
    mode: RootMode,
    limits: NbtLimits,
) -> Result<ParsedRoot<'_>, NbtError> {
    let parsed = parse_prefix(input, mode, limits)?;
    if parsed.consumed != input.len() {
        return Err(NbtError::TrailingData);
    }
    Ok(parsed)
}

/// Transactional prefix parsing: every error preserves the reader's position.
/// Byte limits apply to all remaining input, not just the parsed root prefix.
pub fn parse_reader<'a>(
    reader: &mut Reader<'a>,
    mode: RootMode,
    limits: NbtLimits,
) -> Result<ParsedRoot<'a>, NbtError> {
    if limits.maximum_depth == 0 || limits.maximum_depth > HARD_MAXIMUM_DEPTH {
        return Err(NbtError::InvalidLimits);
    }
    if reader.remaining().len() > limits.maximum_bytes {
        return Err(NbtError::InputLimit);
    }
    let mut candidate = reader.clone();
    let parsed = parse_candidate(&mut candidate, mode, limits)?;
    *reader = candidate;
    Ok(parsed)
}

fn parse_candidate<'a>(
    reader: &mut Reader<'a>,
    mode: RootMode,
    limits: NbtLimits,
) -> Result<ParsedRoot<'a>, NbtError> {
    let initial_length = reader.remaining().len();
    let mut traversal = Traversal {
        reader,
        limits,
        tag_count: 0,
    };
    let tag_id = traversal.byte()?;
    if tag_id == 0 {
        return Err(NbtError::InvalidRoot);
    }
    known_tag(tag_id)?;
    if mode == RootMode::NamedFile && tag_id != 10 {
        return Err(NbtError::InvalidRoot);
    }
    traversal.check_tag(1)?;
    let name = if mode == RootMode::NamedFile {
        Some(traversal.string_bytes()?)
    } else {
        None
    };
    let payload_start = traversal.reader.remaining();
    traversal.payload(tag_id, 1)?;
    let remaining = traversal.reader.remaining().len();
    let payload_length = payload_start.len() - remaining;
    Ok(ParsedRoot {
        tag_id,
        name,
        payload: &payload_start[..payload_length],
        consumed: initial_length - remaining,
        tag_count: traversal.tag_count,
    })
}

fn known_tag(tag_id: u8) -> Result<(), NbtError> {
    if !(1..=12).contains(&tag_id) {
        return Err(NbtError::UnknownTag(tag_id));
    }
    Ok(())
}

struct Traversal<'reader, 'input> {
    reader: &'reader mut Reader<'input>,
    limits: NbtLimits,
    tag_count: usize,
}

impl<'input> Traversal<'_, 'input> {
    fn byte(&mut self) -> Result<u8, NbtError> {
        Ok(self.reader.take(1, 1)?[0])
    }

    fn string_bytes(&mut self) -> Result<&'input [u8], NbtError> {
        let length = usize::from(self.reader.u16_be()?);
        if length > self.limits.maximum_string_bytes {
            return Err(NbtError::StringLimit);
        }
        Ok(self.reader.take(length, length)?)
    }

    fn collection_length(&mut self) -> Result<usize, NbtError> {
        let length =
            usize::try_from(self.reader.i32_be()?).map_err(|_| NbtError::NegativeLength)?;
        if length > self.limits.maximum_collection_length {
            return Err(NbtError::CollectionLimit);
        }
        Ok(length)
    }

    fn check_tag(&self, depth: usize) -> Result<(), NbtError> {
        if depth > self.limits.maximum_depth || depth > HARD_MAXIMUM_DEPTH {
            return Err(NbtError::DepthLimit);
        }
        if self.tag_count >= self.limits.maximum_tags {
            return Err(NbtError::TagLimit);
        }
        Ok(())
    }

    fn payload(&mut self, tag_id: u8, depth: usize) -> Result<(), NbtError> {
        known_tag(tag_id)?;
        self.check_tag(depth)?;
        self.tag_count = self
            .tag_count
            .checked_add(1)
            .ok_or(NbtError::SizeOverflow)?;
        match tag_id {
            1 => {
                self.reader.take(1, 1)?;
            }
            2 => {
                self.reader.take(2, 2)?;
            }
            3 | 5 => {
                self.reader.take(4, 4)?;
            }
            4 | 6 => {
                self.reader.take(8, 8)?;
            }
            7 => self.array(1)?,
            8 => {
                self.string_bytes()?;
            }
            9 => self.list(depth)?,
            10 => self.compound(depth)?,
            11 => self.array(4)?,
            12 => self.array(8)?,
            _ => return Err(NbtError::UnknownTag(tag_id)),
        }
        Ok(())
    }

    fn array(&mut self, width: usize) -> Result<(), NbtError> {
        let count = self.collection_length()?;
        let bytes = count.checked_mul(width).ok_or(NbtError::SizeOverflow)?;
        self.reader.take(bytes, bytes)?;
        Ok(())
    }

    fn list(&mut self, depth: usize) -> Result<(), NbtError> {
        let tag_id = self.byte()?;
        // Unknown element types are invalid even when the list is empty.
        if tag_id > 12 {
            return Err(NbtError::InvalidListType);
        }
        let count = self.collection_length()?;
        if tag_id == 0 && count != 0 {
            return Err(NbtError::InvalidListType);
        }
        if count == 0 {
            return Ok(());
        }
        let child_depth = depth.checked_add(1).ok_or(NbtError::SizeOverflow)?;
        self.check_tag(child_depth)?;
        let available = self
            .limits
            .maximum_tags
            .checked_sub(self.tag_count)
            .ok_or(NbtError::TagLimit)?;
        if count > available {
            return Err(NbtError::TagLimit);
        }
        for _ in 0..count {
            self.payload(tag_id, child_depth)?;
        }
        Ok(())
    }

    fn compound(&mut self, depth: usize) -> Result<(), NbtError> {
        let mut children = 0_usize;
        loop {
            let tag_id = self.byte()?;
            if tag_id == 0 {
                return Ok(());
            }
            known_tag(tag_id)?;
            children = children.checked_add(1).ok_or(NbtError::SizeOverflow)?;
            if children > self.limits.maximum_collection_length {
                return Err(NbtError::CollectionLimit);
            }
            let child_depth = depth.checked_add(1).ok_or(NbtError::SizeOverflow)?;
            // Reject bounds before traversing the child's name or payload.
            self.check_tag(child_depth)?;
            self.string_bytes()?;
            self.payload(tag_id, child_depth)?;
        }
    }
}
