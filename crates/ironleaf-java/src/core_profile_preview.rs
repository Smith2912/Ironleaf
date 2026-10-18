//! Immutable original core-profile byte preview, not a configuration transcript.
//! Matching caller-decoded input proves no authenticated/same-connection delivery.
//! This module emits no FinishConfiguration or activation grant.
use crate::{
    configuration::{
        self, ClientboundConfiguration, ConfigurationError, ConfigurationLimits, KnownPacks,
    },
    configuration_nested::{self, NestedError, NestedLimits},
    core_profile::CandidateCoreProfile,
    initialization_tags::GROUPS,
};
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, encode_uncompressed},
    primitive::encode_varint,
};

pub const MAXIMUM_PREVIEW_BYTES: usize = 1_048_576;
pub const PREVIEW_FRAMES: usize = 33;
const PACK_OFFER: &[u8] = b"\x01\x09minecraft\x04core\x0426.3";

#[derive(Debug, Clone, Copy)]
pub struct CorePreviewLimits {
    pub maximum_output_bytes: usize,
    pub maximum_frames: usize,
    pub frame: FrameLimits,
    pub simple: ConfigurationLimits,
    pub nested: NestedLimits,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorePreviewError {
    InvalidLimits,
    ProfileInvalid,
    PackMismatch,
    OutputLimit,
    FrameLimit,
    AllocationCapacity,
    Simple(ConfigurationError),
    Nested(NestedError),
    Wire(WireError),
}
impl CorePreviewLimits {
    fn validate(self) -> Result<(), CorePreviewError> {
        if self.maximum_output_bytes > MAXIMUM_PREVIEW_BYTES
            || self.maximum_frames > PREVIEW_FRAMES
            || self.frame.maximum_body_bytes == 0
            || self.frame.maximum_body_bytes > MAXIMUM_PREVIEW_BYTES
            || !(1..=5).contains(&self.frame.maximum_length_prefix_bytes)
            || self.simple.maximum_payload_bytes > MAXIMUM_PREVIEW_BYTES
            || self.nested.maximum_payload_bytes > MAXIMUM_PREVIEW_BYTES
        {
            return Err(CorePreviewError::InvalidLimits);
        }
        self.simple.validate().map_err(CorePreviewError::Simple)?;
        self.nested.validate().map_err(CorePreviewError::Nested)?;
        Ok(())
    }
}

/// Owned complete preview. Frame0..31 are Registry Data, frame32 is Tags.
/// No partially built frame list is exposed on any failure.
#[derive(Debug)]
pub struct RenderedCorePreview {
    frames: Vec<Vec<u8>>,
    total_bytes: usize,
}
impl RenderedCorePreview {
    pub fn frames(&self) -> &[Vec<u8>] {
        &self.frames
    }
    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }
}

pub struct CoreProfilePreview {
    profile: CandidateCoreProfile,
}
impl core::fmt::Debug for CoreProfilePreview {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CoreProfilePreview").finish_non_exhaustive()
    }
}
impl CoreProfilePreview {
    /// Only the fixed reviewed manifest is admitted; no caller-supplied override.
    pub fn new() -> Result<Self, CorePreviewError> {
        Ok(Self {
            profile: CandidateCoreProfile::new().map_err(|_| CorePreviewError::ProfileInvalid)?,
        })
    }
    /// Exact one-pack offer artifact. This call does not send or record a packet.
    pub fn offer(&self, limits: CorePreviewLimits) -> Result<Vec<u8>, CorePreviewError> {
        limits.validate()?;
        if limits.maximum_frames < 1 {
            return Err(CorePreviewError::FrameLimit);
        }
        let size = frame_size(PACK_OFFER.len(), limits.frame)?;
        if size > limits.maximum_output_bytes {
            return Err(CorePreviewError::OutputLimit);
        }
        let packs = KnownPacks::from_encoded(PACK_OFFER, 1).map_err(CorePreviewError::Simple)?;
        let payload = configuration::encode_clientbound(
            &ClientboundConfiguration::KnownPacks(packs),
            limits.simple,
        )
        .map_err(CorePreviewError::Simple)?;
        encode_uncompressed(0x0f, &payload, limits.frame).map_err(CorePreviewError::Wire)
    }
    fn echo(
        &self,
        echo: KnownPacks<'_>,
        limits: CorePreviewLimits,
    ) -> Result<(), CorePreviewError> {
        if limits.simple.maximum_list_entries < 1 {
            return Err(CorePreviewError::Simple(ConfigurationError::ListLimit));
        }
        if PACK_OFFER.len() > limits.simple.maximum_payload_bytes {
            return Err(CorePreviewError::Simple(ConfigurationError::PayloadLimit));
        }
        if echo.len() != 1 {
            return Err(CorePreviewError::PackMismatch);
        }
        let mut entries = echo.iter();
        let Some(pack) = entries.next() else {
            return Err(CorePreviewError::PackMismatch);
        };
        if echo.len() != 1
            || entries.next().is_some()
            || pack.namespace != "minecraft"
            || pack.id != "core"
            || pack.version != "26.3"
        {
            return Err(CorePreviewError::PackMismatch);
        }
        Ok(())
    }
    /// Render only this immutable profile after an exact semantic tuple echo.
    /// Limits cover the retained 33-frame artifact, excluding the separate offer.
    /// Temporary codec buffers coexist; this is no peak-memory/RSS bound.
    pub fn render(
        &self,
        echo: KnownPacks<'_>,
        limits: CorePreviewLimits,
    ) -> Result<RenderedCorePreview, CorePreviewError> {
        limits.validate()?;
        self.echo(echo, limits)?;
        if limits.maximum_frames < PREVIEW_FRAMES {
            return Err(CorePreviewError::FrameLimit);
        }
        let registries = self.profile.registries();
        let dynamic = self.profile.timeline_tags();
        let statics = self.profile.static_tag_bindings();
        if registries.len() != 32 || dynamic.len() != 2 || statics.len() != 1 {
            return Err(CorePreviewError::ProfileInvalid);
        }
        // Fixed-family provenance and all complete raw lengths precede output
        // allocations. No callback or caller-supplied profile can alter the plan.
        let mut lengths = [0; PREVIEW_FRAMES];
        for (index, registry) in registries.iter().enumerate() {
            let mut size =
                text_size(registry.registry)? + encode_varint(registry.entries.len() as i32).1;
            for entry in registry.entries {
                size += text_size(entry)? + 1;
            }
            lengths[index] = size;
        }
        let mut ids = [[0_i32; 4]; 2];
        let mut tag_size = 1 + text_size(dynamic[0].registry)? + 1;
        for (index, tag) in dynamic.iter().enumerate() {
            if tag.registry != dynamic[0].registry || tag.entries.len() > 4 {
                return Err(CorePreviewError::ProfileInvalid);
            }
            let derived = self
                .profile
                .timeline_tag_ids(tag.name)
                .map_err(|_| CorePreviewError::ProfileInvalid)?;
            if derived.as_slice().len() != tag.entries.len() {
                return Err(CorePreviewError::ProfileInvalid);
            }
            tag_size += text_size(tag.name)? + 1;
            for (member_index, id) in derived.as_slice().iter().enumerate() {
                if self
                    .profile
                    .resolve_for(tag.registry, *id)
                    .map_err(|_| CorePreviewError::ProfileInvalid)?
                    != tag.entries[member_index]
                {
                    return Err(CorePreviewError::ProfileInvalid);
                }
                ids[index][member_index] = id.wire_id();
                tag_size += encode_varint(id.wire_id()).1;
            }
        }
        let static_tag = &statics[0];
        tag_size += text_size(static_tag.registry)?
            + 1
            + text_size(static_tag.name)?
            + encode_varint(static_tag.members.len() as i32).1;
        for member in static_tag.members {
            tag_size += encode_varint(member.raw_block_id()).1;
        }
        for group in GROUPS {
            // The static block header was already counted for infiniburn.
            if group.registry != static_tag.registry {
                tag_size += text_size(group.registry)? + 1;
            }
            for tag in group.tags {
                let members = tag
                    .resolve(group.registry, &self.profile)
                    .map_err(|_| CorePreviewError::ProfileInvalid)?;
                tag_size += text_size(tag.name)? + encode_varint(members.as_slice().len() as i32).1;
                for member in members.as_slice() {
                    tag_size += encode_varint(*member).1;
                }
            }
        }
        lengths[32] = tag_size;
        let mut total_bytes = 0_usize;
        for length in lengths {
            if length > limits.nested.maximum_payload_bytes {
                return Err(CorePreviewError::Nested(NestedError::PayloadLimit));
            }
            total_bytes = total_bytes
                .checked_add(frame_size(length, limits.frame)?)
                .ok_or(CorePreviewError::OutputLimit)?;
        }
        if total_bytes > limits.maximum_output_bytes {
            return Err(CorePreviewError::OutputLimit);
        }
        let mut frames = Vec::new();
        frames
            .try_reserve_exact(PREVIEW_FRAMES)
            .map_err(|_| CorePreviewError::AllocationCapacity)?;
        for (index, registry) in registries.iter().enumerate() {
            let mut payload = reserve(lengths[index])?;
            append_text(&mut payload, registry.registry);
            append_int(&mut payload, registry.entries.len() as i32);
            for entry in registry.entries {
                append_text(&mut payload, entry);
                payload.push(0);
            }
            frames.push(nested_frame(7, &payload, limits)?);
        }
        let mut payload = reserve(tag_size)?;
        append_int(&mut payload, 1 + GROUPS.len() as i32);
        append_text(&mut payload, dynamic[0].registry);
        append_int(&mut payload, 2);
        for (index, tag) in dynamic.iter().enumerate() {
            append_text(&mut payload, tag.name);
            append_int(&mut payload, tag.entries.len() as i32);
            for id in &ids[index][..tag.entries.len()] {
                append_int(&mut payload, *id);
            }
        }
        for group in GROUPS {
            append_text(&mut payload, group.registry);
            let has_static = group.registry == static_tag.registry;
            append_int(
                &mut payload,
                (group.tags.len() + usize::from(has_static)) as i32,
            );
            for tag in group.tags {
                let members = tag
                    .resolve(group.registry, &self.profile)
                    .map_err(|_| CorePreviewError::ProfileInvalid)?;
                append_text(&mut payload, tag.name);
                append_int(&mut payload, members.as_slice().len() as i32);
                for member in members.as_slice() {
                    append_int(&mut payload, *member);
                }
            }
            if has_static {
                append_text(&mut payload, static_tag.name);
                append_int(&mut payload, static_tag.members.len() as i32);
                for member in static_tag.members {
                    append_int(&mut payload, member.raw_block_id());
                }
            }
        }
        if payload.len() != tag_size {
            return Err(CorePreviewError::ProfileInvalid);
        }
        frames.push(nested_frame(0x0e, &payload, limits)?);
        Ok(RenderedCorePreview {
            frames,
            total_bytes,
        })
    }
}

fn nested_frame(
    id: i32,
    payload: &[u8],
    limits: CorePreviewLimits,
) -> Result<Vec<u8>, CorePreviewError> {
    // Current decoder policy, then current encoder policy: no inherited borrowed
    // validation limits or unparsed omission values can bypass this operation.
    let decoded = configuration_nested::decode_clientbound(id, payload, limits.nested)
        .map_err(CorePreviewError::Nested)?;
    let encoded = configuration_nested::encode_clientbound(&decoded, limits.nested)
        .map_err(CorePreviewError::Nested)?;
    encode_uncompressed(id, &encoded, limits.frame).map_err(CorePreviewError::Wire)
}

fn frame_size(payload: usize, limits: FrameLimits) -> Result<usize, CorePreviewError> {
    let body = payload
        .checked_add(1)
        .ok_or(CorePreviewError::OutputLimit)?;
    if body > limits.maximum_body_bytes {
        return Err(CorePreviewError::Wire(WireError::LimitExceeded));
    }
    let body = i32::try_from(body).map_err(|_| CorePreviewError::OutputLimit)?;
    let prefix = encode_varint(body).1;
    if prefix > limits.maximum_length_prefix_bytes {
        return Err(CorePreviewError::Wire(WireError::LimitExceeded));
    }
    prefix
        .checked_add(body as usize)
        .ok_or(CorePreviewError::OutputLimit)
}
fn text_size(text: &str) -> Result<usize, CorePreviewError> {
    if !text.is_ascii() || text.len() > 64 {
        return Err(CorePreviewError::ProfileInvalid);
    }
    Ok(encode_varint(text.len() as i32).1 + text.len())
}
fn append_int(output: &mut Vec<u8>, value: i32) {
    let (bytes, len) = encode_varint(value);
    output.extend_from_slice(&bytes[..len]);
}
fn append_text(output: &mut Vec<u8>, text: &str) {
    append_int(output, text.len() as i32);
    output.extend_from_slice(text.as_bytes());
}
fn reserve(size: usize) -> Result<Vec<u8>, CorePreviewError> {
    let mut output = Vec::new();
    output
        .try_reserve_exact(size)
        .map_err(|_| CorePreviewError::AllocationCapacity)?;
    Ok(output)
}
