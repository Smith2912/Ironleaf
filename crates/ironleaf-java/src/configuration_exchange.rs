//! Isolated original configuration transcript with explicit caller data.
//! Completion supplies no authentication, registry meaning or live-play permission.
use crate::{
    configuration::{
        self, ClientInformation, ClientboundConfiguration, ConfigurationError, ConfigurationLimits,
        ServerboundConfiguration,
    },
    configuration_frame::CandidateConfigurationPayload,
    configuration_nested::{self, ClientboundNested, NestedError, NestedLimits},
};
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, decode_uncompressed, encode_uncompressed},
    primitive::encode_varint,
};

const MAX_BYTES: usize = 1_048_576;
const MAX_PLAN: usize = 64;
const MAX_INBOUND: usize = 64;
const MAX_WORK: usize = 1_048_576;
#[derive(Debug, Clone, Copy)]
pub struct ExchangeLimits {
    pub frame: FrameLimits,
    pub simple: ConfigurationLimits,
    pub nested: NestedLimits,
    /// Preamble plus caller data packets; fixed offer and finish add two frames.
    pub maximum_plan_frames: usize,
    pub maximum_queued_bytes: usize,
    pub maximum_inbound_frames: usize,
    /// Semantic traversal and conservative string comparison bytes, separate
    /// from the existing codecs' independently bounded structural work.
    pub maximum_validation_work: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExchangePhase {
    SendingOffer,
    AwaitKnownPacks,
    SendingDataAndFinish,
    AwaitFinishAck,
    CandidateComplete,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExchangeError {
    InvalidLimits,
    PlanLimit,
    QueueLimit,
    WorkLimit,
    AllocationCapacity,
    InvalidPlan,
    DuplicateName,
    MissingRegistryValue,
    UnknownTagRegistry,
    InvalidTagId,
    UnexpectedPacket,
    SelectedPacks,
    InboundLimit,
    NoOutput,
    WriteCount,
    Complete,
    Wire(WireError),
    Simple(ConfigurationError),
    Nested(NestedError),
}
#[derive(Debug, Clone, Copy)]
pub enum ExchangeEvent<'a> {
    KnownPacksAccepted,
    ClientInformation(ClientInformation<'a>),
    FinishAcknowledged,
}
#[derive(Debug, Clone, Copy)]
pub struct ExchangeStep<'a> {
    pub consumed: usize,
    pub event: ExchangeEvent<'a>,
}
#[derive(Debug)]
pub struct ConfigurationExchange {
    phase: ExchangePhase,
    offer: Vec<u8>,
    data: Vec<u8>,
    offset: usize,
    accepted: usize,
    limits: ExchangeLimits,
}
fn same(a: &str, b: &str, work: &mut usize) -> Result<bool, ExchangeError> {
    let cost = a
        .len()
        .checked_add(b.len())
        .and_then(|v| v.checked_add(1))
        .ok_or(ExchangeError::WorkLimit)?;
    *work = work.checked_sub(cost).ok_or(ExchangeError::WorkLimit)?;
    Ok(a == b)
}
fn unique<'a>(
    names: &mut Vec<&'a str>,
    name: &'a str,
    work: &mut usize,
) -> Result<(), ExchangeError> {
    *work = work.checked_sub(1).ok_or(ExchangeError::WorkLimit)?;
    for previous in names.iter() {
        if same(previous, name, work)? {
            return Err(ExchangeError::DuplicateName);
        }
    }
    names
        .try_reserve(1)
        .map_err(|_| ExchangeError::AllocationCapacity)?;
    names.push(name);
    Ok(())
}
impl ConfigurationExchange {
    /// All frames and semantic policy validate before any transcript is exposed.
    /// Empty known-pack negotiation never elides any registry entry values.
    pub fn new(
        plan: &[CandidateConfigurationPayload<'_>],
        limits: ExchangeLimits,
    ) -> Result<Self, ExchangeError> {
        Self::new_with_preamble(&[], plan, limits)
    }

    /// The optional caller-ordered preamble permits one opaque minecraft:brand
    /// custom payload and one Features packet before the fixed empty-pack offer.
    /// This narrow identifier/order policy is original, not a mandatory release
    /// sequence or a validation of the brand payload's inner meaning. The legacy
    /// constructor keeps Features in its existing post-reply plan position.
    /// All preamble, offer and plan bytes share the queued-byte cap; the combined
    /// caller packet count excludes only the fixed offer and Finish.
    pub fn new_with_preamble(
        preamble: &[CandidateConfigurationPayload<'_>],
        plan: &[CandidateConfigurationPayload<'_>],
        limits: ExchangeLimits,
    ) -> Result<Self, ExchangeError> {
        limits.simple.validate().map_err(ExchangeError::Simple)?;
        limits.nested.validate().map_err(ExchangeError::Nested)?;
        if limits.maximum_plan_frames > MAX_PLAN
            || limits.maximum_queued_bytes > MAX_BYTES
            || limits.maximum_inbound_frames > MAX_INBOUND
            || limits.maximum_inbound_frames < 2
            || limits.maximum_validation_work > MAX_WORK
            || limits.frame.maximum_body_bytes > MAX_BYTES
            || limits.frame.maximum_body_bytes == 0
            || !(1..=5).contains(&limits.frame.maximum_length_prefix_bytes)
            || limits.simple.maximum_payload_bytes > MAX_BYTES
            || limits.nested.maximum_payload_bytes > MAX_BYTES
        {
            return Err(ExchangeError::InvalidLimits);
        }
        let caller_frames = preamble
            .len()
            .checked_add(plan.len())
            .ok_or(ExchangeError::PlanLimit)?;
        if caller_frames > limits.maximum_plan_frames {
            return Err(ExchangeError::PlanLimit);
        }
        if preamble.len() > 2 {
            return Err(ExchangeError::InvalidPlan);
        }
        let fixed_offer =
            encode_uncompressed(0x0f, &[0], limits.frame).map_err(ExchangeError::Wire)?;
        let finish = encode_uncompressed(3, &[], limits.frame).map_err(ExchangeError::Wire)?;
        let mut total = fixed_offer
            .len()
            .checked_add(finish.len())
            .ok_or(ExchangeError::QueueLimit)?;
        if total > limits.maximum_queued_bytes {
            return Err(ExchangeError::QueueLimit);
        }
        let mut preamble_frames = Vec::new();
        preamble_frames
            .try_reserve_exact(preamble.len())
            .map_err(|_| ExchangeError::AllocationCapacity)?;
        let mut brand_seen = false;
        let mut preamble_features = false;
        for packet in preamble {
            let simple = match packet {
                CandidateConfigurationPayload::Simple(
                    value @ ClientboundConfiguration::CustomPayload { identifier, .. },
                ) if *identifier == "minecraft:brand" && !brand_seen => {
                    brand_seen = true;
                    value
                }
                CandidateConfigurationPayload::Simple(
                    value @ ClientboundConfiguration::Features(_),
                ) if !preamble_features => {
                    preamble_features = true;
                    value
                }
                _ => return Err(ExchangeError::InvalidPlan),
            };
            let body = configuration::encode_clientbound(simple, limits.simple)
                .map_err(ExchangeError::Simple)?;
            let (_, id_bytes) = encode_varint(simple.id());
            let frame_body = body
                .len()
                .checked_add(id_bytes)
                .ok_or(ExchangeError::QueueLimit)?;
            let (_, prefix_bytes) =
                encode_varint(i32::try_from(frame_body).map_err(|_| ExchangeError::QueueLimit)?);
            let frame_size = frame_body
                .checked_add(prefix_bytes)
                .ok_or(ExchangeError::QueueLimit)?;
            total = total
                .checked_add(frame_size)
                .ok_or(ExchangeError::QueueLimit)?;
            if total > limits.maximum_queued_bytes {
                return Err(ExchangeError::QueueLimit);
            }
            let frame = encode_uncompressed(simple.id(), &body, limits.frame)
                .map_err(ExchangeError::Wire)?;
            preamble_frames.push(frame);
        }
        let mut offer = Vec::new();
        offer
            .try_reserve_exact(total - finish.len())
            .map_err(|_| ExchangeError::AllocationCapacity)?;
        for frame in preamble_frames {
            offer.extend_from_slice(&frame);
        }
        offer.extend_from_slice(&fixed_offer);
        let mut frames = Vec::new();
        frames
            .try_reserve_exact(plan.len())
            .map_err(|_| ExchangeError::AllocationCapacity)?;
        let mut registries: Vec<(&str, usize)> = Vec::new();
        registries
            .try_reserve_exact(plan.len())
            .map_err(|_| ExchangeError::AllocationCapacity)?;
        let mut work = limits.maximum_validation_work;
        let mut tags_seen = false;
        for (index, packet) in plan.iter().enumerate() {
            let (id, body) =
                match packet {
                    CandidateConfigurationPayload::Simple(ClientboundConfiguration::Features(
                        _,
                    )) if index == 0 && !preamble_features => (
                        0x0d,
                        configuration::encode_clientbound(
                            match packet {
                                CandidateConfigurationPayload::Simple(v) => v,
                                _ => return Err(ExchangeError::InvalidPlan),
                            },
                            limits.simple,
                        )
                        .map_err(ExchangeError::Simple)?,
                    ),
                    CandidateConfigurationPayload::Nested(
                        v @ ClientboundNested::RegistryData { .. },
                    ) if !tags_seen => (
                        7,
                        configuration_nested::encode_clientbound(v, limits.nested)
                            .map_err(ExchangeError::Nested)?,
                    ),
                    CandidateConfigurationPayload::Nested(v @ ClientboundNested::Tags(_))
                        if !registries.is_empty() && index + 1 == plan.len() =>
                    {
                        tags_seen = true;
                        (
                            0x0e,
                            configuration_nested::encode_clientbound(v, limits.nested)
                                .map_err(ExchangeError::Nested)?,
                        )
                    }
                    _ => return Err(ExchangeError::InvalidPlan),
                };
            // Reparse with CURRENT limits before invoking any captured-budget view.
            if id == 7 || id == 0x0e {
                let validated = configuration_nested::decode_clientbound(id, &body, limits.nested)
                    .map_err(ExchangeError::Nested)?;
                match validated {
                    ClientboundNested::RegistryData { registry, entries } => {
                        for (prior, _) in &registries {
                            if same(prior, registry, &mut work)? {
                                return Err(ExchangeError::DuplicateName);
                            }
                        }
                        let mut names = Vec::new();
                        names
                            .try_reserve_exact(entries.len())
                            .map_err(|_| ExchangeError::AllocationCapacity)?;
                        for entry in entries.iter() {
                            let entry = entry.map_err(ExchangeError::Nested)?;
                            if entry.value.is_none() {
                                return Err(ExchangeError::MissingRegistryValue);
                            }
                            unique(&mut names, entry.name, &mut work)?;
                        }
                        // Original input text equals current validated/encoded text.
                        let original = match packet {
                            CandidateConfigurationPayload::Nested(
                                ClientboundNested::RegistryData { registry, .. },
                            ) => *registry,
                            _ => return Err(ExchangeError::InvalidPlan),
                        };
                        registries.push((original, entries.len()));
                    }
                    ClientboundNested::Tags(groups) => {
                        let mut group_names = Vec::new();
                        group_names
                            .try_reserve_exact(groups.len())
                            .map_err(|_| ExchangeError::AllocationCapacity)?;
                        for group in groups.iter() {
                            let group = group.map_err(ExchangeError::Nested)?;
                            unique(&mut group_names, group.registry, &mut work)?;
                            let mut count = None;
                            for (registry, length) in &registries {
                                if same(registry, group.registry, &mut work)? {
                                    count = Some(*length);
                                    break;
                                }
                            }
                            let count = count.ok_or(ExchangeError::UnknownTagRegistry)?;
                            let mut names = Vec::new();
                            names
                                .try_reserve_exact(group.tags.len())
                                .map_err(|_| ExchangeError::AllocationCapacity)?;
                            for tag in group.tags.iter() {
                                let tag = tag.map_err(ExchangeError::Nested)?;
                                unique(&mut names, tag.name, &mut work)?;
                                for entry in tag.entries.iter() {
                                    work = work.checked_sub(1).ok_or(ExchangeError::WorkLimit)?;
                                    let id = entry.map_err(ExchangeError::Nested)?;
                                    if id < 0 || id as usize >= count {
                                        return Err(ExchangeError::InvalidTagId);
                                    }
                                }
                            }
                        }
                    }
                    _ => return Err(ExchangeError::InvalidPlan),
                }
            }
            let (_, id_bytes) = encode_varint(id);
            let frame_body = body
                .len()
                .checked_add(id_bytes)
                .ok_or(ExchangeError::QueueLimit)?;
            let (_, prefix_bytes) =
                encode_varint(i32::try_from(frame_body).map_err(|_| ExchangeError::QueueLimit)?);
            let frame_size = frame_body
                .checked_add(prefix_bytes)
                .ok_or(ExchangeError::QueueLimit)?;
            total = total
                .checked_add(frame_size)
                .ok_or(ExchangeError::QueueLimit)?;
            if total > limits.maximum_queued_bytes {
                return Err(ExchangeError::QueueLimit);
            }
            let frame =
                encode_uncompressed(id, &body, limits.frame).map_err(ExchangeError::Wire)?;
            frames.push(frame);
        }
        if registries.is_empty() {
            return Err(ExchangeError::InvalidPlan);
        }
        let mut data = Vec::new();
        data.try_reserve_exact(total - offer.len())
            .map_err(|_| ExchangeError::AllocationCapacity)?;
        for frame in frames {
            data.extend_from_slice(&frame);
        }
        data.extend_from_slice(&finish);
        Ok(Self {
            phase: ExchangePhase::SendingOffer,
            offer,
            data,
            offset: 0,
            accepted: 0,
            limits,
        })
    }
    pub fn phase(&self) -> ExchangePhase {
        self.phase
    }
    /// Fresh output boundary only, not identity, peer or admission evidence.
    /// A partially consumed initial offer must not be attached to a new transport.
    pub fn is_initial_output_boundary(&self) -> bool {
        self.phase == ExchangePhase::SendingOffer && self.offset == 0 && self.accepted == 0
    }
    pub fn accepted_frames(&self) -> usize {
        self.accepted
    }
    pub fn peek_output(&self) -> Option<&[u8]> {
        match self.phase {
            ExchangePhase::SendingOffer => Some(&self.offer[self.offset..]),
            ExchangePhase::SendingDataAndFinish => Some(&self.data[self.offset..]),
            _ => None,
        }
    }
    /// Caller-reported written counts only; this does not prove peer receipt.
    pub fn consume_written(&mut self, count: usize) -> Result<(), ExchangeError> {
        let length = self.peek_output().ok_or(ExchangeError::NoOutput)?.len();
        if count > length {
            return Err(ExchangeError::WriteCount);
        }
        self.offset += count;
        if count == length {
            self.offset = 0;
            self.phase = match self.phase {
                ExchangePhase::SendingOffer => ExchangePhase::AwaitKnownPacks,
                ExchangePhase::SendingDataAndFinish => ExchangePhase::AwaitFinishAck,
                _ => return Err(ExchangeError::NoOutput),
            };
        }
        Ok(())
    }
    /// Inspect one uncompressed frame. Errors/incomplete input preserve phase and
    /// accepted-frame count. Successful optional settings count against lifetime cap.
    pub fn receive<'a>(
        &mut self,
        input: &'a [u8],
    ) -> Result<Option<ExchangeStep<'a>>, ExchangeError> {
        if self.phase == ExchangePhase::CandidateComplete {
            return Err(ExchangeError::Complete);
        }
        if self.accepted >= self.limits.maximum_inbound_frames {
            return Err(ExchangeError::InboundLimit);
        }
        let Some(frame) =
            decode_uncompressed(input, self.limits.frame).map_err(ExchangeError::Wire)?
        else {
            return Ok(None);
        };
        let packet = configuration::decode_serverbound(frame.id, frame.payload, self.limits.simple)
            .map_err(ExchangeError::Simple)?;
        let (event, phase) = match (self.phase, packet) {
            (ExchangePhase::AwaitKnownPacks, ServerboundConfiguration::KnownPacks(packs)) => {
                if !packs.is_empty() {
                    return Err(ExchangeError::SelectedPacks);
                }
                (
                    ExchangeEvent::KnownPacksAccepted,
                    ExchangePhase::SendingDataAndFinish,
                )
            }
            (ExchangePhase::AwaitFinishAck, ServerboundConfiguration::FinishAcknowledged) => (
                ExchangeEvent::FinishAcknowledged,
                ExchangePhase::CandidateComplete,
            ),
            (
                phase @ (ExchangePhase::AwaitKnownPacks | ExchangePhase::AwaitFinishAck),
                ServerboundConfiguration::ClientInformation(info),
            ) => (ExchangeEvent::ClientInformation(info), phase),
            _ => return Err(ExchangeError::UnexpectedPacket),
        };
        self.phase = phase;
        self.accepted += 1;
        Ok(Some(ExchangeStep {
            consumed: frame.consumed,
            event,
        }))
    }
}

const _: () = assert!(core::mem::size_of::<ConfigurationExchange>() <= 512);
const _: () = assert!(core::mem::size_of::<ExchangeStep<'static>>() <= 256);
