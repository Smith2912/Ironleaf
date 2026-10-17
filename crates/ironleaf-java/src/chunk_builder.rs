//! Typed candidate outer construction; sections, masks and entity semantics remain opaque.
use crate::play::{Budget, PlayError, PlayLimits, compound};
use ironleaf_wire::primitive::{Reader, encode_varint};
#[derive(Debug, Clone, Copy)]
pub struct HeightmapInput<'a> {
    pub kind: i32,
    pub words: &'a [i64],
}
#[derive(Clone, Copy)]
pub struct EntityInput<'a> {
    pub packed_xz: u8,
    pub y: i16,
    pub type_id: i32,
    pub compound: Option<&'a [u8]>,
}
#[derive(Clone, Copy)]
pub struct ChunkInput<'a> {
    pub x: i32,
    pub z: i32,
    pub heightmaps: &'a [HeightmapInput<'a>],
    pub sections: &'a [u8],
    pub entities: &'a [EntityInput<'a>],
    pub masks: [&'a [u8]; 4],
    pub sky_arrays: &'a [&'a [u8]],
    pub block_arrays: &'a [&'a [u8]],
}
impl core::fmt::Debug for EntityInput<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("EntityInput").finish_non_exhaustive()
    }
}
impl core::fmt::Debug for ChunkInput<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ChunkInput")
            .field("x", &self.x)
            .field("z", &self.z)
            .finish_non_exhaustive()
    }
}
struct Sink<'a> {
    output: Option<&'a mut Vec<u8>>,
    length: usize,
    limits: PlayLimits,
    budget: Budget,
}
impl Sink<'_> {
    fn future(&self, n: usize) -> Result<usize, PlayError> {
        let n = self.length.checked_add(n).ok_or(PlayError::SizeOverflow)?;
        if n > self.limits.nested.maximum_payload_bytes {
            return Err(PlayError::PayloadLimit);
        }
        Ok(n)
    }
    fn bytes(&mut self, raw: &[u8]) -> Result<(), PlayError> {
        let n = self.future(raw.len())?;
        if let Some(v) = self.output.as_mut() {
            v.extend_from_slice(raw)
        }
        self.length = n;
        Ok(())
    }
    fn varint(&mut self, value: i32) -> Result<(), PlayError> {
        let (v, n) = encode_varint(value);
        self.bytes(&v[..n])
    }
    fn length(&mut self, n: usize) -> Result<(), PlayError> {
        self.varint(i32::try_from(n).map_err(|_| PlayError::SizeOverflow)?)
    }
    fn count(&mut self, n: usize) -> Result<(), PlayError> {
        self.budget.entries(n)?;
        self.length(n)
    }
    fn array(&mut self, raw: &[u8], maximum: usize, error: PlayError) -> Result<(), PlayError> {
        if raw.len() > maximum {
            return Err(error);
        }
        let (_, prefix) =
            encode_varint(i32::try_from(raw.len()).map_err(|_| PlayError::SizeOverflow)?);
        self.future(
            prefix
                .checked_add(raw.len())
                .ok_or(PlayError::SizeOverflow)?,
        )?;
        self.budget.work(raw.len())?;
        self.length(raw.len())?;
        self.bytes(raw)
    }
    fn entity_nbt(&mut self, raw: Option<&[u8]>) -> Result<(), PlayError> {
        match raw {
            None => self.bytes(&[0]),
            Some(raw) => {
                self.future(raw.len())?;
                let tag = *raw
                    .first()
                    .ok_or(PlayError::Wire(ironleaf_wire::WireError::Incomplete))?;
                if tag != 10 {
                    return Err(PlayError::EntityRoot(tag));
                }
                let mut r = Reader::new(raw);
                compound(&mut r, &mut self.budget)?;
                if !r.remaining().is_empty() {
                    return Err(PlayError::TrailingPayload);
                }
                self.bytes(raw)
            }
        }
    }
}
fn render(input: &ChunkInput<'_>, s: &mut Sink<'_>) -> Result<(), PlayError> {
    s.bytes(&input.x.to_be_bytes())?;
    s.bytes(&input.z.to_be_bytes())?;
    s.count(input.heightmaps.len())?;
    for height in input.heightmaps {
        if !(0..=5).contains(&height.kind) {
            return Err(PlayError::HeightmapKind(height.kind));
        }
        s.varint(height.kind)?;
        s.count(height.words.len())?;
        let bytes = height
            .words
            .len()
            .checked_mul(8)
            .ok_or(PlayError::SizeOverflow)?;
        s.future(bytes)?;
        s.budget.work(bytes)?;
        for word in height.words {
            s.bytes(&word.to_be_bytes())?
        }
    }
    s.array(
        input.sections,
        s.limits.maximum_sections_bytes,
        PlayError::SectionsLimit,
    )?;
    s.count(input.entities.len())?;
    for entity in input.entities {
        s.bytes(&[entity.packed_xz])?;
        s.bytes(&entity.y.to_be_bytes())?;
        s.varint(entity.type_id)?;
        s.entity_nbt(entity.compound)?;
    }
    for mask in input.masks {
        s.array(
            mask,
            s.limits.nested.maximum_payload_bytes,
            PlayError::PayloadLimit,
        )?;
    }
    for list in [input.sky_arrays, input.block_arrays] {
        s.count(list.len())?;
        for array in list {
            s.array(
                array,
                s.limits.maximum_light_array_bytes,
                PlayError::LightArrayLimit,
            )?;
        }
    }
    Ok(())
}
/// Every input is validated before output reservation. Both passes share work.
pub fn encode_chunk_outer(
    input: &ChunkInput<'_>,
    limits: PlayLimits,
) -> Result<Vec<u8>, PlayError> {
    limits.validate()?;
    let mut count = Sink {
        output: None,
        length: 0,
        limits,
        budget: Budget::new(limits),
    };
    render(input, &mut count)?;
    let used = limits.nested.maximum_work_units - count.budget.remaining_work();
    if used > count.budget.remaining_work() {
        return Err(PlayError::WorkLimit);
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(count.length)
        .map_err(|_| PlayError::AllocationCapacity)?;
    let mut fill = Sink {
        output: Some(&mut output),
        length: 0,
        limits,
        budget: count.budget.next_pass(),
    };
    render(input, &mut fill)?;
    Ok(output)
}
