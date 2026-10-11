//! Original typed payload builders for configuration Registry Data (0x07) and Tags (0x0e).
//! Names and IDs are opaque: structural encoding proves no registry schema, membership,
//! authentication, or game compatibility. Registry values are always present, suitable
//! for a caller that selected no known packs; this module implements no value elision.
use super::{Budget, NbtValue, NestedError, NestedLimits, Sink};

/// Conservative original builder policy, independent of the decoder's grammar ceiling.
pub const MAXIMUM_BUILDER_COUNT: usize = 256;

#[derive(Debug, Clone, Copy)]
pub struct RegistryEntryInput<'a> {
    pub name: &'a str,
    pub value: NbtValue<'a>,
}
#[derive(Debug, Clone, Copy)]
pub struct RegistryInput<'a> {
    pub registry: &'a str,
    pub entries: &'a [RegistryEntryInput<'a>],
}
#[derive(Debug, Clone, Copy)]
pub struct TagInput<'a> {
    pub name: &'a str,
    pub entries: &'a [i32],
}
#[derive(Debug, Clone, Copy)]
pub struct TagGroupInput<'a> {
    pub registry: &'a str,
    pub tags: &'a [TagInput<'a>],
}
#[derive(Debug, Clone, Copy)]
pub struct TagsInput<'a> {
    pub groups: &'a [TagGroupInput<'a>],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuilderError {
    Nested(NestedError),
    DuplicateRegistryEntry,
    DuplicateRegistryGroup,
    DuplicateTag,
    NegativeEntryId(i32),
}
impl From<NestedError> for BuilderError {
    fn from(error: NestedError) -> Self {
        Self::Nested(error)
    }
}

// Every pair costs a comparison plus the maximum bytes equality can examine.
// Both passes charge the same work; no unmetered quadratic name scan occurs.
fn equal(sink: &mut Sink<'_>, left: &str, right: &str) -> Result<bool, BuilderError> {
    let bytes = left.len().min(right.len());
    sink.budget.work(bytes + 1)?;
    Ok(left == right)
}

fn encode(
    limits: NestedLimits,
    render: impl Fn(&mut Sink<'_>) -> Result<(), BuilderError>,
) -> Result<Vec<u8>, BuilderError> {
    limits.validate()?;
    let mut count = Sink {
        output: None,
        length: 0,
        maximum: limits.maximum_payload_bytes,
        budget: Budget::new(limits),
    };
    render(&mut count)?;
    let used = limits.maximum_work_units - count.budget.work;
    if used > count.budget.work {
        return Err(NestedError::WorkLimit.into());
    }
    // Complete immutable shape, NBT, duplication, byte and two-pass work validation
    // precedes the sole output allocation. No callback supplies mutable input.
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
    render(&mut fill)?;
    Ok(output)
}

/// Encode the payload only, preserving supplied entry order and explicit presence.
pub fn encode_registry_data(
    input: RegistryInput<'_>,
    limits: NestedLimits,
) -> Result<Vec<u8>, BuilderError> {
    encode(limits, |sink| {
        sink.text(input.registry, 32767)?;
        sink.count(input.entries.len(), MAXIMUM_BUILDER_COUNT)?;
        for (index, entry) in input.entries.iter().enumerate() {
            sink.text(entry.name, 32767)?;
            for previous in &input.entries[..index] {
                if equal(sink, previous.name, entry.name)? {
                    return Err(BuilderError::DuplicateRegistryEntry);
                }
            }
            sink.boolean(true)?;
            sink.nbt(entry.value)?;
        }
        Ok(())
    })
}

/// Encode the payload only. Duplicate IDs remain opaque list data; negative IDs
/// and duplicate group/tag names are refused by this original builder policy.
pub fn encode_tags(input: TagsInput<'_>, limits: NestedLimits) -> Result<Vec<u8>, BuilderError> {
    encode(limits, |sink| {
        sink.count(input.groups.len(), MAXIMUM_BUILDER_COUNT)?;
        for (group_index, group) in input.groups.iter().enumerate() {
            sink.text(group.registry, 32767)?;
            for previous in &input.groups[..group_index] {
                if equal(sink, previous.registry, group.registry)? {
                    return Err(BuilderError::DuplicateRegistryGroup);
                }
            }
            sink.count(group.tags.len(), MAXIMUM_BUILDER_COUNT)?;
            for (tag_index, tag) in group.tags.iter().enumerate() {
                sink.text(tag.name, 32767)?;
                for previous in &group.tags[..tag_index] {
                    if equal(sink, previous.name, tag.name)? {
                        return Err(BuilderError::DuplicateTag);
                    }
                }
                sink.count(tag.entries.len(), MAXIMUM_BUILDER_COUNT)?;
                for &id in tag.entries {
                    if id < 0 {
                        return Err(BuilderError::NegativeEntryId(id));
                    }
                    sink.varint(id)?;
                }
            }
        }
        Ok(())
    })
}
