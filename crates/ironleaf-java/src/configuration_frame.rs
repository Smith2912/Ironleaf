//! Explicit pure reference-candidate frame decoding, never a phase transition.
use crate::{
    configuration::{ClientboundConfiguration, ConfigurationError, ConfigurationLimits},
    configuration_nested::{ClientboundNested, NestedError, NestedLimits},
};
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, decode_uncompressed},
};

#[derive(Debug, Clone, Copy)]
pub enum CandidateConfigurationPayload<'a> {
    Simple(ClientboundConfiguration<'a>),
    Nested(ClientboundNested<'a>),
}
#[derive(Debug, Clone, Copy)]
pub struct CandidateConfigurationFrame<'a> {
    pub consumed: usize,
    pub payload: CandidateConfigurationPayload<'a>,
}
const _: () = assert!(core::mem::size_of::<CandidateConfigurationFrame<'static>>() <= 512);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateConfigurationFrameError {
    Wire(WireError),
    Simple(ConfigurationError),
    Nested(NestedError),
}

/// Callers explicitly opt into the pinned candidate table. Only the first frame
/// is inspected; coalesced bytes remain caller-owned. No reader/phase/owner is
/// mutated on incomplete, malformed or unsupported input. Successful parsing
/// gives no send permission, authenticated identity or bootstrap acceptance.
pub fn decode_candidate_clientbound_configuration_frame(
    input: &[u8],
    frame: FrameLimits,
    simple: ConfigurationLimits,
    nested: NestedLimits,
) -> Result<Option<CandidateConfigurationFrame<'_>>, CandidateConfigurationFrameError> {
    // Validate both policies even when an incomplete frame or another family is
    // supplied. Policy acceptance never depends on the selected packet ID.
    simple
        .validate()
        .map_err(CandidateConfigurationFrameError::Simple)?;
    nested
        .validate()
        .map_err(CandidateConfigurationFrameError::Nested)?;
    let Some(packet) =
        decode_uncompressed(input, frame).map_err(CandidateConfigurationFrameError::Wire)?
    else {
        return Ok(None);
    };
    let payload = if matches!(packet.id, 7 | 8 | 9 | 0x0e | 0x10) {
        CandidateConfigurationPayload::Nested(
            crate::configuration_nested::decode_clientbound(packet.id, packet.payload, nested)
                .map_err(CandidateConfigurationFrameError::Nested)?,
        )
    } else {
        CandidateConfigurationPayload::Simple(
            crate::configuration::decode_clientbound(packet.id, packet.payload, simple)
                .map_err(CandidateConfigurationFrameError::Simple)?,
        )
    };
    Ok(Some(CandidateConfigurationFrame {
        consumed: packet.consumed,
        payload,
    }))
}

/// Borrowed validated first serverbound candidate frame; no phase authority.
#[derive(Debug, Clone, Copy)]
pub struct CandidateServerboundConfigurationFrame<'a> {
    pub consumed: usize,
    pub payload: crate::configuration::ServerboundConfiguration<'a>,
}

pub fn decode_candidate_serverbound_configuration_frame(
    input: &[u8],
    frame: FrameLimits,
    simple: ConfigurationLimits,
) -> Result<Option<CandidateServerboundConfigurationFrame<'_>>, CandidateConfigurationFrameError> {
    simple
        .validate()
        .map_err(CandidateConfigurationFrameError::Simple)?;
    let Some(packet) =
        decode_uncompressed(input, frame).map_err(CandidateConfigurationFrameError::Wire)?
    else {
        return Ok(None);
    };
    let payload = crate::configuration::decode_serverbound(packet.id, packet.payload, simple)
        .map_err(CandidateConfigurationFrameError::Simple)?;
    Ok(Some(CandidateServerboundConfigurationFrame {
        consumed: packet.consumed,
        payload,
    }))
}

/// Encode one established candidate packet role with explicit policy for both
/// families. Payload validation precedes framing; it establishes no send permit.
pub fn encode_candidate_clientbound_configuration_frame(
    packet: &CandidateConfigurationPayload<'_>,
    frame: FrameLimits,
    simple: ConfigurationLimits,
    nested: NestedLimits,
) -> Result<Vec<u8>, CandidateConfigurationFrameError> {
    simple
        .validate()
        .map_err(CandidateConfigurationFrameError::Simple)?;
    nested
        .validate()
        .map_err(CandidateConfigurationFrameError::Nested)?;
    let (id, payload) = match packet {
        CandidateConfigurationPayload::Simple(value) => (
            value.id(),
            crate::configuration::encode_clientbound(value, simple)
                .map_err(CandidateConfigurationFrameError::Simple)?,
        ),
        CandidateConfigurationPayload::Nested(value) => (
            value.id(),
            crate::configuration_nested::encode_clientbound(value, nested)
                .map_err(CandidateConfigurationFrameError::Nested)?,
        ),
    };
    ironleaf_wire::frame::encode_uncompressed(id, &payload, frame)
        .map_err(CandidateConfigurationFrameError::Wire)
}

const _: () =
    assert!(core::mem::size_of::<CandidateServerboundConfigurationFrame<'static>>() <= 512);
