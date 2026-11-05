//! Isolated original configuration transcript with explicit caller data.
//! Completion supplies no authentication, registry meaning or live-play permission.
use crate::{
    configuration::{
        self, ClientInformation, ClientboundConfiguration, ConfigurationError, ConfigurationLimits,
        ServerboundConfiguration,
    },
    configuration_frame::CandidateConfigurationPayload,
    configuration_nested::{self, ClientboundNested, NestedError, NestedLimits},
    core_profile::CandidateCoreProfile,
    core_profile_preview::{
        CorePreviewError, CorePreviewLimits, CoreProfilePreview, PREVIEW_FRAMES,
    },
    initialization_tags::GROUPS,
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
    Core(CorePreviewError),
}
#[derive(Debug, Clone, Copy)]
pub enum ExchangeEvent<'a> {
    KnownPacksAccepted,
    ClientInformation(ClientInformation<'a>),
    /// Codec-bounded opaque extension data. Borrowing it supplies no channel
    /// meaning, registry mutation, authentication or phase progression.
    CustomPayload {
        identifier: &'a str,
        payload: &'a [u8],
    },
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
    core_finish_start: Option<usize>,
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
const CORE_PACK: &[u8] = b"\x01\x09minecraft\x04core\x0426.3";
fn debit_name(name: &str, work: &mut usize) -> Result<(), ExchangeError> {
    *work = work
        .checked_sub(name.len().checked_add(1).ok_or(ExchangeError::WorkLimit)?)
        .ok_or(ExchangeError::WorkLimit)?;
    Ok(())
}
fn validate_limits(limits: ExchangeLimits) -> Result<(), ExchangeError> {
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
    Ok(())
}
/// Readonly original output plan metadata, never a transport/cipher receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExchangeOutputPlan {
    pub offer_bytes: usize,
    pub data_bytes: usize,
    pub finish_bytes: usize,
    pub total_bytes: usize,
}
impl ExchangeOutputPlan {
    /// Upper bound when each offer/data/finish group is staged in maximally
    /// sized segments, retaining each segment across partial writes. Smaller
    /// independently staged slices can require more updates. Actual prior and
    /// inbound quotas and socket scheduling remain separate.
    pub fn maximum_cipher_updates(self, segment: usize) -> Result<usize, ExchangeError> {
        if segment == 0 || segment > 4096 {
            return Err(ExchangeError::InvalidLimits);
        }
        [self.offer_bytes, self.data_bytes, self.finish_bytes]
            .into_iter()
            .try_fold(0usize, |sum, n| {
                let calls = n
                    .checked_add(segment - 1)
                    .ok_or(ExchangeError::QueueLimit)?
                    / segment;
                sum.checked_add(calls).ok_or(ExchangeError::QueueLimit)
            })
    }
}
impl ConfigurationExchange {
    /// Fixed reviewed core profile only. All 33 omitted-data frames are planned
    /// through the existing renderer before publication, using an internal pack
    /// tuple solely for allocation planning. They remain hidden until THIS owner's
    /// received framed reply matches that exact single tuple. No identity grant.
    pub fn new_core_profile(limits: ExchangeLimits) -> Result<Self, ExchangeError> {
        validate_limits(limits)?;
        if limits.maximum_plan_frames < PREVIEW_FRAMES {
            return Err(ExchangeError::PlanLimit);
        }
        let profile = CandidateCoreProfile::new()
            .map_err(|_| ExchangeError::Core(CorePreviewError::ProfileInvalid))?;
        // Charge bounded fixed-manifest traversal before codec output allocation.
        let mut work = limits.maximum_validation_work;
        for registry in profile.registries() {
            debit_name(registry.registry, &mut work)?;
            for entry in registry.entries {
                debit_name(entry, &mut work)?;
            }
        }
        for tag in profile.timeline_tags() {
            debit_name(tag.registry, &mut work)?;
            debit_name(tag.name, &mut work)?;
            for entry in tag.entries {
                debit_name(entry, &mut work)?;
            }
        }
        for tag in profile.static_tag_bindings() {
            debit_name(tag.registry, &mut work)?;
            debit_name(tag.name, &mut work)?;
            for member in tag.members {
                debit_name(member.name(), &mut work)?;
            }
        }
        for group in GROUPS {
            debit_name(group.registry, &mut work)?;
            for tag in group.tags {
                debit_name(tag.name, &mut work)?;
                for name in tag
                    .member_names(&profile)
                    .map_err(|_| ExchangeError::Core(CorePreviewError::ProfileInvalid))?
                {
                    debit_name(name, &mut work)?;
                }
            }
        }
        let preview = CoreProfilePreview::new().map_err(ExchangeError::Core)?;
        let preview_limits = CorePreviewLimits {
            maximum_output_bytes: limits.maximum_queued_bytes,
            maximum_frames: PREVIEW_FRAMES,
            frame: limits.frame,
            simple: limits.simple,
            nested: limits.nested,
        };
        let offer = preview.offer(preview_limits).map_err(ExchangeError::Core)?;
        let planning_pack = crate::configuration::KnownPacks::from_encoded(CORE_PACK, 1)
            .map_err(ExchangeError::Simple)?;
        let rendered = preview
            .render(planning_pack, preview_limits)
            .map_err(ExchangeError::Core)?;
        let finish = encode_uncompressed(3, &[], limits.frame).map_err(ExchangeError::Wire)?;
        let total = offer
            .len()
            .checked_add(rendered.total_bytes())
            .and_then(|n| n.checked_add(finish.len()))
            .ok_or(ExchangeError::QueueLimit)?;
        if total > limits.maximum_queued_bytes {
            return Err(ExchangeError::QueueLimit);
        }
        let mut data = Vec::new();
        data.try_reserve_exact(total - offer.len())
            .map_err(|_| ExchangeError::AllocationCapacity)?;
        for frame in rendered.frames() {
            data.extend_from_slice(frame);
        }
        let finish_start = data.len();
        data.extend_from_slice(&finish);
        Ok(Self {
            phase: ExchangePhase::SendingOffer,
            offer,
            data,
            offset: 0,
            accepted: 0,
            limits,
            core_finish_start: Some(finish_start),
        })
    }
    /// Fixed core plan with the mandatory brand/features preamble. No input here
    /// qualifies a reference context or grants permission to send.
    pub fn new_core_profile_with_preamble(
        preamble: &[CandidateConfigurationPayload<'_>],
        limits: ExchangeLimits,
    ) -> Result<Self, ExchangeError> {
        if limits.maximum_plan_frames < PREVIEW_FRAMES + 2 {
            return Err(ExchangeError::PlanLimit);
        }
        let [
            CandidateConfigurationPayload::Simple(
                brand @ ClientboundConfiguration::CustomPayload { identifier, .. },
            ),
            CandidateConfigurationPayload::Simple(features @ ClientboundConfiguration::Features(_)),
        ] = preamble
        else {
            return Err(ExchangeError::InvalidPlan);
        };
        if *identifier != "minecraft:brand" {
            return Err(ExchangeError::InvalidPlan);
        }
        let mut exchange = Self::new_core_profile(limits)?;
        let mut frames = Vec::new();
        for packet in [brand, features] {
            let body = configuration::encode_clientbound(packet, limits.simple)
                .map_err(ExchangeError::Simple)?;
            let frame = encode_uncompressed(packet.id(), &body, limits.frame)
                .map_err(ExchangeError::Wire)?;
            let total = frames
                .len()
                .checked_add(frame.len())
                .and_then(|n| n.checked_add(exchange.offer.len()))
                .and_then(|n| n.checked_add(exchange.data.len()))
                .ok_or(ExchangeError::QueueLimit)?;
            if total > limits.maximum_queued_bytes {
                return Err(ExchangeError::QueueLimit);
            }
            frames
                .try_reserve(frame.len())
                .map_err(|_| ExchangeError::AllocationCapacity)?;
            frames.extend_from_slice(&frame);
        }
        frames
            .try_reserve(exchange.offer.len())
            .map_err(|_| ExchangeError::AllocationCapacity)?;
        frames.extend_from_slice(&exchange.offer);
        exchange.offer = frames;
        Ok(exchange)
    }
    /// Compare the entire initial preamble and offer before transport exposure.
    pub fn compare_digest_pre_offer(
        &self,
        plan: &crate::configuration_digest::DigestPlanV1,
    ) -> Result<bool, ExchangeError> {
        if !self.is_initial_output_boundary() || self.core_finish_start.is_none() {
            return Err(ExchangeError::UnexpectedPacket);
        }
        plan.compare_pre_offer(&self.offer, self.limits.frame)
            .ok_or(ExchangeError::InvalidPlan)
    }
    /// This phase is reachable for core only after this exchange validated its
    /// own exact known-packs reply. No caller claim can advance that phase.
    pub fn compare_digest_sequence(
        &self,
        plan: &crate::configuration_digest::DigestPlanV1,
    ) -> Result<bool, ExchangeError> {
        if self.phase != ExchangePhase::SendingDataAndFinish {
            return Err(ExchangeError::UnexpectedPacket);
        }
        let finish = self.core_finish_start.ok_or(ExchangeError::InvalidPlan)?;
        plan.compare_sequence(
            &self.offer,
            &self.data[..finish],
            &self.data[finish..],
            self.limits.frame,
        )
        .ok_or(ExchangeError::InvalidPlan)
    }
    pub fn output_plan(&self) -> ExchangeOutputPlan {
        let finish_bytes = 2; // fixed original uncompressed [1,3]
        ExchangeOutputPlan {
            offer_bytes: self.offer.len(),
            data_bytes: self.data.len() - finish_bytes,
            finish_bytes,
            total_bytes: self.offer.len() + self.data.len(),
        }
    }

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
        validate_limits(limits)?;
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
            core_finish_start: None,
        })
    }
    /// Compare this owner's complete planned data and finish bytes against a
    /// caller-supplied plan after known-pack negotiation has succeeded. The
    /// supplied offer must match this owner's negotiation context. This does
    /// not expose bytes or establish delivery, client state, or resource identity.
    /// Partial writes do not change the plan being compared.
    pub fn compare_planned_output(
        &self,
        expected_offer: &[u8],
        expected_data_and_finish: &[u8],
    ) -> Result<bool, ExchangeError> {
        if self.phase != ExchangePhase::SendingDataAndFinish {
            return Err(ExchangeError::UnexpectedPacket);
        }
        if expected_offer.len() > MAX_BYTES || expected_data_and_finish.len() > MAX_BYTES {
            return Err(ExchangeError::QueueLimit);
        }
        if self.offer != expected_offer {
            return Err(ExchangeError::InvalidPlan);
        }
        Ok(self.data == expected_data_and_finish)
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
            ExchangePhase::SendingDataAndFinish => {
                let end = self
                    .core_finish_start
                    .filter(|end| self.offset < *end)
                    .unwrap_or(self.data.len());
                Some(&self.data[self.offset..end])
            }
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
            if self.phase == ExchangePhase::SendingDataAndFinish
                && self.core_finish_start == Some(self.offset)
            {
                return Ok(());
            }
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
    /// accepted-frame count. Codec-valid optional settings and opaque custom
    /// payloads are accepted in every active phase, including partial output;
    /// they preserve output offsets and count against the same lifetime cap.
    /// KnownPacks/Finish ACK still require their respective output drain.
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
                if self.core_finish_start.is_some() {
                    let mut entries = packs.iter();
                    let exact = packs.len() == 1
                        && entries.next().is_some_and(|p| {
                            p.namespace == "minecraft" && p.id == "core" && p.version == "26.3"
                        })
                        && entries.next().is_none();
                    if !exact {
                        return Err(ExchangeError::Core(CorePreviewError::PackMismatch));
                    }
                } else if !packs.is_empty() {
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
                phase @ (ExchangePhase::SendingOffer
                | ExchangePhase::AwaitKnownPacks
                | ExchangePhase::SendingDataAndFinish
                | ExchangePhase::AwaitFinishAck),
                ServerboundConfiguration::ClientInformation(info),
            ) => (ExchangeEvent::ClientInformation(info), phase),
            (
                phase @ (ExchangePhase::SendingOffer
                | ExchangePhase::AwaitKnownPacks
                | ExchangePhase::SendingDataAndFinish
                | ExchangePhase::AwaitFinishAck),
                ServerboundConfiguration::CustomPayload {
                    identifier,
                    payload,
                },
            ) => (
                ExchangeEvent::CustomPayload {
                    identifier,
                    payload,
                },
                phase,
            ),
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
