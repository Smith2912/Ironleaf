//! Isolated original configuration transcript with explicit caller data.
//! Completion supplies no authentication, registry meaning or live-play permission.
mod inline;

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
use ironleaf_nbt::NbtLimits;
use ironleaf_wire::{
    WireError,
    frame::{
        FrameLimits, decode_compressed, decode_uncompressed, encode_compressed, encode_uncompressed,
    },
    primitive::{Reader, StringLimits, decode_varint, encode_varint},
};

const MAX_BYTES: usize = 1_048_576;
const MAX_PLAN: usize = 64;
const MAX_INBOUND: usize = 64;
const MAX_WORK: usize = 1_048_576;

/// Additional `minecraft:damage_type` registry entries appended after the 26
/// core entries (`0..=25`) in MC 26.3 so combat attacks (`player_attack`,
/// `mob_attack`, etc.) exist in client registries during multiplayer sessions.
pub const MULTIPLAYER_EXTRA_DAMAGE_TYPES: [&str; 25] = [
    "minecraft:player_attack",
    "minecraft:mob_attack",
    "minecraft:mob_attack_no_aggro",
    "minecraft:sulfur_cube_hot",
    "minecraft:falling_block",
    "minecraft:falling_anvil",
    "minecraft:falling_stalactite",
    "minecraft:sting",
    "minecraft:arrow",
    "minecraft:trident",
    "minecraft:mob_projectile",
    "minecraft:spit",
    "minecraft:wind_charge",
    "minecraft:fireworks",
    "minecraft:fireball",
    "minecraft:unattributed_fireball",
    "minecraft:wither_skull",
    "minecraft:thrown",
    "minecraft:indirect_magic",
    "minecraft:thorns",
    "minecraft:explosion",
    "minecraft:player_explosion",
    "minecraft:sonic_boom",
    "minecraft:bad_respawn_point",
    "minecraft:mace_smash",
];
pub const PLAYER_ATTACK_DAMAGE_TYPE_ID: i32 = 26;
pub const MOB_ATTACK_DAMAGE_TYPE_ID: i32 = 27;

/// All 55 non-plains MC 26.3 Overworld biomes (`Biomes.java` at `70d65961`)
/// appended after `minecraft:plains` (`0`) during multiplayer configuration.
pub const MULTIPLAYER_EXTRA_BIOMES: [&str; 55] = [
    "minecraft:sunflower_plains",
    "minecraft:snowy_plains",
    "minecraft:ice_spikes",
    "minecraft:desert",
    "minecraft:swamp",
    "minecraft:mangrove_swamp",
    "minecraft:forest",
    "minecraft:flower_forest",
    "minecraft:birch_forest",
    "minecraft:dappled_forest",
    "minecraft:dark_forest",
    "minecraft:pale_garden",
    "minecraft:old_growth_birch_forest",
    "minecraft:old_growth_pine_taiga",
    "minecraft:old_growth_spruce_taiga",
    "minecraft:taiga",
    "minecraft:snowy_taiga",
    "minecraft:savanna",
    "minecraft:savanna_plateau",
    "minecraft:windswept_hills",
    "minecraft:windswept_gravelly_hills",
    "minecraft:windswept_forest",
    "minecraft:windswept_savanna",
    "minecraft:jungle",
    "minecraft:sparse_jungle",
    "minecraft:bamboo_jungle",
    "minecraft:badlands",
    "minecraft:eroded_badlands",
    "minecraft:wooded_badlands",
    "minecraft:meadow",
    "minecraft:cherry_grove",
    "minecraft:grove",
    "minecraft:snowy_slopes",
    "minecraft:frozen_peaks",
    "minecraft:jagged_peaks",
    "minecraft:stony_peaks",
    "minecraft:river",
    "minecraft:frozen_river",
    "minecraft:beach",
    "minecraft:snowy_beach",
    "minecraft:stony_shore",
    "minecraft:warm_ocean",
    "minecraft:lukewarm_ocean",
    "minecraft:deep_lukewarm_ocean",
    "minecraft:ocean",
    "minecraft:deep_ocean",
    "minecraft:cold_ocean",
    "minecraft:deep_cold_ocean",
    "minecraft:frozen_ocean",
    "minecraft:deep_frozen_ocean",
    "minecraft:mushroom_fields",
    "minecraft:dripstone_caves",
    "minecraft:lush_caves",
    "minecraft:deep_dark",
    "minecraft:sulfur_caves",
];

/// Wire ID for any of the 56 Overworld biomes registered by `with_multiplayer_runtime_additions`.
pub fn multiplayer_biome_wire_id(entry: &str) -> Option<i32> {
    if entry == "minecraft:plains" {
        return Some(0);
    }
    MULTIPLAYER_EXTRA_BIOMES
        .iter()
        .position(|&candidate| candidate == entry)
        .map(|idx| 1 + idx as i32)
}

/// Lookup wire ID for an extra multiplayer `minecraft:damage_type` entry (`26..=50`).
pub fn multiplayer_extra_damage_type_id(entry: &str) -> Option<i32> {
    MULTIPLAYER_EXTRA_DAMAGE_TYPES
        .iter()
        .position(|&candidate| candidate == entry)
        .map(|idx| 26 + idx as i32)
}

/// Additional MC 26.3 Nether, End, and Void biomes (`56..=66`) appended after
/// `MULTIPLAYER_EXTRA_BIOMES` (`1..=55`) and `minecraft:plains` (`0`).
pub const VANILLA_EXTRA_NETHER_END_BIOMES: [&str; 11] = [
    "minecraft:nether_wastes",
    "minecraft:soul_sand_valley",
    "minecraft:crimson_forest",
    "minecraft:warped_forest",
    "minecraft:basalt_deltas",
    "minecraft:the_end",
    "minecraft:small_end_islands",
    "minecraft:end_midlands",
    "minecraft:end_highlands",
    "minecraft:end_barrens",
    "minecraft:the_void",
];

/// Wire ID for any of the 67 MC 26.3 biomes registered by `with_full_vanilla_runtime_additions`.
pub fn vanilla_biome_wire_id(entry: &str) -> Option<i32> {
    if let Some(id) = multiplayer_biome_wire_id(entry) {
        return Some(id);
    }
    VANILLA_EXTRA_NETHER_END_BIOMES
        .iter()
        .position(|&candidate| candidate == entry)
        .map(|idx| 56 + idx as i32)
}

/// Wire ID for any of the 4 MC 26.3 `minecraft:dimension_type` entries (`0..=3`).
pub fn vanilla_dimension_type_wire_id(entry: &str) -> Option<i32> {
    match entry {
        "minecraft:overworld" => Some(0),
        "minecraft:overworld_caves" => Some(1),
        "minecraft:the_nether" => Some(2),
        "minecraft:the_end" => Some(3),
        _ => None,
    }
}

/// Wire ID for any of the 43 MC 26.3 `minecraft:enchantment` entries (`0..=42`).
pub fn vanilla_enchantment_wire_id(entry: &str) -> Option<i32> {
    VANILLA_EXTRA_ENCHANTMENT
        .iter()
        .position(|&candidate| candidate == entry)
        .map(|idx| idx as i32)
}

/// Wire ID for any of the 18 MC 26.3 `minecraft:trim_pattern` entries (`0..=17`).
pub fn vanilla_trim_pattern_wire_id(entry: &str) -> Option<i32> {
    VANILLA_EXTRA_TRIM_PATTERN
        .iter()
        .position(|&candidate| candidate == entry)
        .map(|idx| idx as i32)
}

/// Wire ID for any of the 43 MC 26.3 `minecraft:banner_pattern` entries (`0..=42`).
pub fn vanilla_banner_pattern_wire_id(entry: &str) -> Option<i32> {
    VANILLA_EXTRA_BANNER_PATTERN
        .iter()
        .position(|&candidate| candidate == entry)
        .map(|idx| idx as i32)
}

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
impl ExchangeLimits {
    /// Limits sized to admit `ConfigurationExchange::new_core_profile` followed
    /// by `with_full_vanilla_runtime_additions` and optional compression.
    pub fn vanilla_full() -> Self {
        Self {
            frame: FrameLimits {
                maximum_body_bytes: 262_144,
                maximum_length_prefix_bytes: 3,
            },
            simple: ConfigurationLimits {
                maximum_payload_bytes: 4096,
                maximum_rest_bytes: 1024,
                maximum_cookie_bytes: 512,
                maximum_list_entries: 64,
            },
            // Aggregate limits for one inline RegistryData packet. Each unnamed
            // root is separately limited, including during lazy view iteration.
            nested: NestedLimits {
                maximum_payload_bytes: 131_072,
                maximum_entries: VANILLA_TAG_GROUPS.len()
                    + VANILLA_TAGS.len()
                    + VANILLA_TAG_MEMBERS.len(),
                maximum_text_bytes: 131_072,
                maximum_nbt_bytes: 131_072,
                maximum_nbt_nodes: 16_384,
                maximum_work_units: 32_000_000,
                nbt: NbtLimits {
                    maximum_bytes: 65_536,
                    maximum_depth: 16,
                    maximum_tags: 8192,
                    maximum_collection_length: 256,
                    maximum_string_bytes: 1024,
                },
            },
            maximum_plan_frames: 36,
            maximum_queued_bytes: 524_288,
            maximum_inbound_frames: 64,
            maximum_validation_work: MAX_WORK,
        }
    }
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
/// Owned copy of [`ClientInformation`] returned when a compressed frame
/// requires heap decompression during `ConfigurationExchange::receive`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedClientInformation {
    pub language: String,
    pub view_distance: i8,
    pub chat_visibility: i32,
    pub chat_colors: bool,
    pub model_customization: u8,
    pub main_hand: i32,
    pub text_filtering: bool,
    pub allows_listing: bool,
    pub particles: i32,
}
impl OwnedClientInformation {
    pub fn from_borrowed(info: ClientInformation<'_>) -> Self {
        Self {
            language: info.language.to_owned(),
            view_distance: info.view_distance,
            chat_visibility: info.chat_visibility,
            chat_colors: info.chat_colors,
            model_customization: info.model_customization,
            main_hand: info.main_hand,
            text_filtering: info.text_filtering,
            allows_listing: info.allows_listing,
            particles: info.particles,
        }
    }

    pub fn as_borrowed(&self) -> ClientInformation<'_> {
        ClientInformation {
            language: &self.language,
            view_distance: self.view_distance,
            chat_visibility: self.chat_visibility,
            chat_colors: self.chat_colors,
            model_customization: self.model_customization,
            main_hand: self.main_hand,
            text_filtering: self.text_filtering,
            allows_listing: self.allows_listing,
            particles: self.particles,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExchangeEvent<'a> {
    KnownPacksAccepted,
    ClientInformation(ClientInformation<'a>),
    OwnedClientInformation(OwnedClientInformation),
    /// Codec-bounded opaque extension data. Borrowing it supplies no channel
    /// meaning, registry mutation, authentication or phase progression.
    CustomPayload {
        identifier: &'a str,
        payload: &'a [u8],
    },
    OwnedCustomPayload {
        identifier: String,
        payload: Vec<u8>,
    },
    FinishAcknowledged,
}
impl ExchangeEvent<'_> {
    pub fn as_client_information(&self) -> Option<ClientInformation<'_>> {
        match self {
            Self::ClientInformation(info) => Some(*info),
            Self::OwnedClientInformation(info) => Some(info.as_borrowed()),
            _ => None,
        }
    }

    pub fn as_custom_payload(&self) -> Option<(&str, &[u8])> {
        match self {
            Self::CustomPayload {
                identifier,
                payload,
            } => Some((identifier, payload)),
            Self::OwnedCustomPayload {
                identifier,
                payload,
            } => Some((identifier.as_str(), payload.as_slice())),
            _ => None,
        }
    }
}
#[derive(Debug, Clone)]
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
    compression_threshold: Option<usize>,
    full_vanilla: bool,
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
            compression_threshold: None,
            full_vanilla: false,
        })
    }
    /// Fixed core plan with the mandatory brand/features preamble. No input here
    /// qualifies a reference context or grants permission to send.
    pub fn new_core_profile_with_preamble(
        preamble: &[CandidateConfigurationPayload<'_>],
        limits: ExchangeLimits,
    ) -> Result<Self, ExchangeError> {
        use CandidateConfigurationPayload::Simple;
        use ClientboundConfiguration::{CustomPayload, Features, ServerLinks};

        if limits.maximum_plan_frames < PREVIEW_FRAMES + preamble.len() {
            return Err(ExchangeError::PlanLimit);
        }
        // Vanilla sends configured server links between the brand and features.
        let [
            Simple(CustomPayload {
                identifier: "minecraft:brand",
                ..
            }),
            middle @ ..,
            Simple(Features(_)),
        ] = preamble
        else {
            return Err(ExchangeError::InvalidPlan);
        };
        if !middle.is_empty()
            && !matches!(middle, [Simple(ServerLinks(links))] if !links.is_empty())
        {
            return Err(ExchangeError::InvalidPlan);
        }
        let mut exchange = Self::new_core_profile(limits)?;
        let mut frames = Vec::new();
        for value in preamble {
            let Simple(packet) = value else {
                return Err(ExchangeError::InvalidPlan);
            };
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
        if self.compression_threshold.is_some() {
            return Err(ExchangeError::InvalidPlan);
        }
        if !self.is_initial_output_boundary() || self.core_finish_start.is_none() {
            return Err(ExchangeError::UnexpectedPacket);
        }
        plan.compare_pre_offer(&self.offer, self.limits.frame)
            .ok_or(ExchangeError::InvalidPlan)
    }
    /// Compare the selected stream only after this exchange validated the peer's
    /// reply. An inline fallback cannot match an omitted-data digest.
    pub fn compare_digest_sequence(
        &self,
        plan: &crate::configuration_digest::DigestPlanV1,
    ) -> Result<bool, ExchangeError> {
        if self.compression_threshold.is_some() {
            return Err(ExchangeError::InvalidPlan);
        }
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
    /// Size of the currently selected stream. Full vanilla exchanges initially
    /// plan for core and replan on a non-matching reply, before any data drains.
    pub fn output_plan(&self) -> ExchangeOutputPlan {
        let finish_bytes = match (self.core_finish_start, self.compression_threshold) {
            (Some(start), _) => self.data.len() - start,
            (None, Some(_)) => 3,
            (None, None) => 2,
        };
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
            compression_threshold: None,
            full_vanilla: false,
        })
    }

    pub fn compression_threshold(&self) -> Option<usize> {
        self.compression_threshold
    }

    /// Appends runtime-required MC 26.3 multiplayer registry entries (`damage_type`
    /// `26..=50`, including `minecraft:player_attack`) and fluid tags (`minecraft:fluid`:
    /// `water`, `lava`, `entity_floatable`) to the uncompressed core profile before
    /// `with_compression_threshold`. Preserves existing registry indices `0..=25`.
    pub fn with_multiplayer_runtime_additions(mut self) -> Result<Self, ExchangeError> {
        if !self.is_initial_output_boundary()
            || self.compression_threshold.is_some()
            || self.full_vanilla
        {
            return Err(ExchangeError::UnexpectedPacket);
        }
        let Some(finish_start) = self.core_finish_start else {
            return Err(ExchangeError::InvalidPlan);
        };

        let mut rebuilt = Vec::new();
        let mut offset = 0_usize;
        let mut saw_damage_type = false;
        let mut saw_biome = false;
        let mut saw_update_tags = false;

        while offset < finish_start {
            let packet = decode_uncompressed(&self.data[offset..finish_start], self.limits.frame)
                .map_err(ExchangeError::Wire)?
                .ok_or(ExchangeError::InvalidPlan)?;

            match packet.id {
                0x07 => {
                    let mut r = Reader::new(packet.payload);
                    let reg_name = r
                        .string_utf8(StringLimits {
                            maximum_bytes: 128,
                            maximum_utf16_units: 128,
                        })
                        .map_err(ExchangeError::Wire)?;
                    let extra_entries: Option<&[&str]> = match reg_name {
                        "minecraft:damage_type" => {
                            saw_damage_type = true;
                            Some(&MULTIPLAYER_EXTRA_DAMAGE_TYPES)
                        }
                        "minecraft:worldgen/biome" => {
                            saw_biome = true;
                            Some(&MULTIPLAYER_EXTRA_BIOMES)
                        }
                        _ => None,
                    };
                    if let Some(extras) = extra_entries {
                        let existing_count = r.varint().map_err(ExchangeError::Wire)?;
                        let existing_entries = r.remaining();
                        let extra_count =
                            i32::try_from(extras.len()).map_err(|_| ExchangeError::QueueLimit)?;
                        let new_count = existing_count
                            .checked_add(extra_count)
                            .ok_or(ExchangeError::QueueLimit)?;

                        let mut new_payload = Vec::new();
                        let (name_len, name_len_n) = encode_varint(reg_name.len() as i32);
                        let (cnt_bytes, cnt_n) = encode_varint(new_count);
                        new_payload.extend_from_slice(&name_len[..name_len_n]);
                        new_payload.extend_from_slice(reg_name.as_bytes());
                        new_payload.extend_from_slice(&cnt_bytes[..cnt_n]);
                        new_payload.extend_from_slice(existing_entries);
                        for entry in extras {
                            let (elen, elen_n) = encode_varint(entry.len() as i32);
                            new_payload.extend_from_slice(&elen[..elen_n]);
                            new_payload.extend_from_slice(entry.as_bytes());
                            new_payload.push(0); // Optional.empty() NBT -> load from known pack
                        }
                        let frame = encode_uncompressed(0x07, &new_payload, self.limits.frame)
                            .map_err(ExchangeError::Wire)?;
                        rebuilt
                            .try_reserve(frame.len())
                            .map_err(|_| ExchangeError::AllocationCapacity)?;
                        rebuilt.extend_from_slice(&frame);
                    } else {
                        let slice = &self.data[offset..offset + packet.consumed];
                        rebuilt
                            .try_reserve(slice.len())
                            .map_err(|_| ExchangeError::AllocationCapacity)?;
                        rebuilt.extend_from_slice(slice);
                    }
                }
                0x0e => {
                    let (group_count, count_consumed) =
                        decode_varint(packet.payload).map_err(ExchangeError::Wire)?;
                    let rest = &packet.payload[count_consumed..];
                    let new_group_count = group_count
                        .checked_add(1)
                        .ok_or(ExchangeError::QueueLimit)?;

                    let mut new_payload = Vec::new();
                    let (gc_bytes, gc_n) = encode_varint(new_group_count);
                    new_payload.extend_from_slice(&gc_bytes[..gc_n]);
                    new_payload.extend_from_slice(rest);

                    // Append `minecraft:fluid` tag group (`Fluids.java`: EMPTY=0, FLOWING_WATER=1,
                    // WATER=2, FLOWING_LAVA=3, LAVA=4).
                    let append_str = |buf: &mut Vec<u8>, s: &str| {
                        let (lb, ln) = encode_varint(s.len() as i32);
                        buf.extend_from_slice(&lb[..ln]);
                        buf.extend_from_slice(s.as_bytes());
                    };
                    let append_int = |buf: &mut Vec<u8>, v: i32| {
                        let (vb, vn) = encode_varint(v);
                        buf.extend_from_slice(&vb[..vn]);
                    };
                    append_str(&mut new_payload, "minecraft:fluid");
                    append_int(&mut new_payload, 3);
                    for (tag_name, members) in [
                        ("minecraft:water", &[1_i32, 2_i32][..]),
                        ("minecraft:lava", &[3_i32, 4_i32][..]),
                        ("minecraft:entity_floatable", &[1_i32, 2_i32][..]),
                    ] {
                        append_str(&mut new_payload, tag_name);
                        append_int(&mut new_payload, members.len() as i32);
                        for &m in members {
                            append_int(&mut new_payload, m);
                        }
                    }

                    let frame = encode_uncompressed(0x0e, &new_payload, self.limits.frame)
                        .map_err(ExchangeError::Wire)?;
                    rebuilt
                        .try_reserve(frame.len())
                        .map_err(|_| ExchangeError::AllocationCapacity)?;
                    rebuilt.extend_from_slice(&frame);
                    saw_update_tags = true;
                }
                _ => {
                    let slice = &self.data[offset..offset + packet.consumed];
                    rebuilt
                        .try_reserve(slice.len())
                        .map_err(|_| ExchangeError::AllocationCapacity)?;
                    rebuilt.extend_from_slice(slice);
                }
            }
            offset += packet.consumed;
        }

        if !saw_damage_type || !saw_biome || !saw_update_tags {
            return Err(ExchangeError::InvalidPlan);
        }

        let new_finish_start = rebuilt.len();
        let finish_slice = &self.data[finish_start..];
        rebuilt
            .try_reserve(finish_slice.len())
            .map_err(|_| ExchangeError::AllocationCapacity)?;
        rebuilt.extend_from_slice(finish_slice);

        let total = self
            .offer
            .len()
            .checked_add(rebuilt.len())
            .ok_or(ExchangeError::QueueLimit)?;
        if total > self.limits.maximum_queued_bytes {
            return Err(ExchangeError::QueueLimit);
        }

        self.data = rebuilt;
        self.core_finish_start = Some(new_finish_start);
        Ok(self)
    }

    /// Expands the core profile with all MC 26.3 configuration registries (`dimension_type`
    /// `4`, `worldgen/biome` `67`, `damage_type` `51`, `enchantment` `43`, animal/sound
    /// variants, `painting_variant` `51`, `banner_pattern` `43`, `trim_pattern` `18`,
    /// `trim_material` `11`, `chat_type` `7`, `jukebox_song` `22`, `instrument` `8`,
    /// `decorated_pot_pattern` `23`, `world_clock` `2`, `timeline` `4`, `dialog` `3`,
    /// `sulfur_cube_archetype` `12`, `worldgen/block_state_provider` `8`,
    /// `test_environment` `1`, `test_instance` `1`) and all 15
    /// vanilla tag groups (`block`, `item`, `fluid`, `entity_type`, `damage_type`,
    /// `enchantment`, `worldgen/biome`, `banner_pattern`, `painting_variant`, `instrument`,
    /// `timeline`, `potion`, `game_event`, `dialog`, `point_of_interest_type`),
    /// preserving all core indices.
    pub fn with_full_vanilla_runtime_additions(mut self) -> Result<Self, ExchangeError> {
        if !self.is_initial_output_boundary()
            || self.compression_threshold.is_some()
            || self.full_vanilla
        {
            return Err(ExchangeError::UnexpectedPacket);
        }
        let Some(finish_start) = self.core_finish_start else {
            return Err(ExchangeError::InvalidPlan);
        };

        let mut rebuilt = Vec::new();
        let mut offset = 0_usize;
        let mut updated_registries = 0_usize;
        let mut saw_update_tags = false;

        let append_str = |buf: &mut Vec<u8>, s: &str| -> Result<(), ExchangeError> {
            let len = i32::try_from(s.len()).map_err(|_| ExchangeError::QueueLimit)?;
            let (lb, ln) = encode_varint(len);
            buf.extend_from_slice(&lb[..ln]);
            buf.extend_from_slice(s.as_bytes());
            Ok(())
        };
        let append_int = |buf: &mut Vec<u8>, v: i32| {
            let (vb, vn) = encode_varint(v);
            buf.extend_from_slice(&vb[..vn]);
        };

        while offset < finish_start {
            let packet = decode_uncompressed(&self.data[offset..finish_start], self.limits.frame)
                .map_err(ExchangeError::Wire)?
                .ok_or(ExchangeError::InvalidPlan)?;

            match packet.id {
                0x07 => {
                    let mut r = Reader::new(packet.payload);
                    let reg_name = r
                        .string_utf8(StringLimits {
                            maximum_bytes: 128,
                            maximum_utf16_units: 128,
                        })
                        .map_err(ExchangeError::Wire)?;
                    if let Some((_, extras)) = VANILLA_REGISTRY_EXTRAS
                        .iter()
                        .find(|(name, _)| *name == reg_name)
                    {
                        updated_registries += 1;
                        let existing_count = r.varint().map_err(ExchangeError::Wire)?;
                        let existing_entries = r.remaining();
                        let extra_count =
                            i32::try_from(extras.len()).map_err(|_| ExchangeError::QueueLimit)?;
                        let new_count = existing_count
                            .checked_add(extra_count)
                            .ok_or(ExchangeError::QueueLimit)?;

                        let mut new_payload = Vec::new();
                        append_str(&mut new_payload, reg_name)?;
                        append_int(&mut new_payload, new_count);
                        new_payload.extend_from_slice(existing_entries);
                        for entry in *extras {
                            append_str(&mut new_payload, entry)?;
                            new_payload.push(0); // Optional.empty() NBT -> load from minecraft:core 26.3
                        }
                        let frame = encode_uncompressed(0x07, &new_payload, self.limits.frame)
                            .map_err(ExchangeError::Wire)?;
                        rebuilt
                            .try_reserve(frame.len())
                            .map_err(|_| ExchangeError::AllocationCapacity)?;
                        rebuilt.extend_from_slice(&frame);
                    } else {
                        let slice = &self.data[offset..offset + packet.consumed];
                        rebuilt
                            .try_reserve(slice.len())
                            .map_err(|_| ExchangeError::AllocationCapacity)?;
                        rebuilt.extend_from_slice(slice);
                    }
                }
                0x0e => {
                    let mut new_payload = Vec::new();
                    let group_count = i32::try_from(VANILLA_TAG_GROUPS.len())
                        .map_err(|_| ExchangeError::QueueLimit)?;
                    append_int(&mut new_payload, group_count);
                    for &(reg_name, start_tag, end_tag) in VANILLA_TAG_GROUPS.iter() {
                        append_str(&mut new_payload, reg_name)?;
                        let tag_slice = VANILLA_TAGS
                            .get(start_tag..end_tag)
                            .ok_or(ExchangeError::InvalidPlan)?;
                        let tag_count = i32::try_from(tag_slice.len())
                            .map_err(|_| ExchangeError::QueueLimit)?;
                        append_int(&mut new_payload, tag_count);
                        for &(tag_name, member_start, member_len) in tag_slice {
                            append_str(&mut new_payload, tag_name)?;
                            let ms = member_start as usize;
                            let me = ms + usize::from(member_len);
                            let members = VANILLA_TAG_MEMBERS
                                .get(ms..me)
                                .ok_or(ExchangeError::InvalidPlan)?;
                            append_int(&mut new_payload, members.len() as i32);
                            for &member_id in members {
                                append_int(&mut new_payload, i32::from(member_id));
                            }
                        }
                    }
                    configuration_nested::decode_clientbound(
                        0x0e,
                        &new_payload,
                        self.limits.nested,
                    )
                    .map_err(ExchangeError::Nested)?;
                    let frame = encode_uncompressed(0x0e, &new_payload, self.limits.frame)
                        .map_err(ExchangeError::Wire)?;
                    rebuilt
                        .try_reserve(frame.len())
                        .map_err(|_| ExchangeError::AllocationCapacity)?;
                    rebuilt.extend_from_slice(&frame);
                    saw_update_tags = true;
                }
                _ => {
                    let slice = &self.data[offset..offset + packet.consumed];
                    rebuilt
                        .try_reserve(slice.len())
                        .map_err(|_| ExchangeError::AllocationCapacity)?;
                    rebuilt.extend_from_slice(slice);
                }
            }
            offset += packet.consumed;
        }

        if updated_registries != VANILLA_REGISTRY_EXTRAS.len() || !saw_update_tags {
            return Err(ExchangeError::InvalidPlan);
        }

        let new_finish_start = rebuilt.len();
        let finish_slice = &self.data[finish_start..];
        rebuilt
            .try_reserve(finish_slice.len())
            .map_err(|_| ExchangeError::AllocationCapacity)?;
        rebuilt.extend_from_slice(finish_slice);

        let total = self
            .offer
            .len()
            .checked_add(rebuilt.len())
            .ok_or(ExchangeError::QueueLimit)?;
        if total > self.limits.maximum_queued_bytes {
            return Err(ExchangeError::QueueLimit);
        }

        self.full_vanilla = true;
        self.data = rebuilt;
        self.core_finish_start = Some(new_finish_start);
        Ok(self)
    }

    /// Re-frames the initial offer, data, and finish transcripts with Minecraft
    /// Java compressed framing (`threshold`). Must be called at the initial boundary.
    pub fn with_compression_threshold(mut self, threshold: usize) -> Result<Self, ExchangeError> {
        if threshold > i32::MAX as usize {
            return Err(ExchangeError::InvalidLimits);
        }
        if !self.is_initial_output_boundary() {
            return Err(ExchangeError::UnexpectedPacket);
        }
        if self.compression_threshold.is_some() {
            return Err(ExchangeError::InvalidPlan);
        }
        let new_offer = reframe_uncompressed_stream(&self.offer, threshold, self.limits.frame)?;
        let (new_data, new_finish_start) = if let Some(finish_start) = self.core_finish_start {
            let mut prefix = reframe_uncompressed_stream(
                &self.data[..finish_start],
                threshold,
                self.limits.frame,
            )?;
            let new_start = prefix.len();
            let finish = reframe_uncompressed_stream(
                &self.data[finish_start..],
                threshold,
                self.limits.frame,
            )?;
            prefix
                .try_reserve(finish.len())
                .map_err(|_| ExchangeError::AllocationCapacity)?;
            prefix.extend_from_slice(&finish);
            (prefix, Some(new_start))
        } else {
            (
                reframe_uncompressed_stream(&self.data, threshold, self.limits.frame)?,
                None,
            )
        };
        let total = new_offer
            .len()
            .checked_add(new_data.len())
            .ok_or(ExchangeError::QueueLimit)?;
        if total > self.limits.maximum_queued_bytes {
            return Err(ExchangeError::QueueLimit);
        }
        self.offer = new_offer;
        self.data = new_data;
        self.core_finish_start = new_finish_start;
        self.compression_threshold = Some(threshold);
        Ok(self)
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
    /// Inspect one frame (uncompressed or compressed according to configuration).
    /// Errors/incomplete input preserve phase and accepted-frame count.
    pub fn receive<'a>(
        &mut self,
        input: &'a [u8],
    ) -> Result<Option<ExchangeStep<'a>>, ExchangeError> {
        self.receive_inner(input)
    }

    /// Validates and advances phase for one inbound frame without borrowing payload
    /// slices across decompression allocations.
    pub fn receive_consumed(&mut self, input: &[u8]) -> Result<Option<usize>, ExchangeError> {
        if self.phase == ExchangePhase::CandidateComplete {
            return Err(ExchangeError::Complete);
        }
        if self.accepted >= self.limits.maximum_inbound_frames {
            return Err(ExchangeError::InboundLimit);
        }
        let (id, payload, consumed) = match self.compression_threshold {
            None => {
                let Some(frame) =
                    decode_uncompressed(input, self.limits.frame).map_err(ExchangeError::Wire)?
                else {
                    return Ok(None);
                };
                (
                    frame.id,
                    std::borrow::Cow::Borrowed(frame.payload),
                    frame.consumed,
                )
            }
            Some(threshold) => {
                let Some(frame) = decode_compressed(input, threshold, self.limits.frame)
                    .map_err(ExchangeError::Wire)?
                else {
                    return Ok(None);
                };
                (frame.id, frame.payload, frame.consumed)
            }
        };
        let packet = configuration::decode_serverbound(id, &payload, self.limits.simple)
            .map_err(ExchangeError::Simple)?;
        let phase = self.transition_phase(&packet)?;
        self.phase = phase;
        self.accepted += 1;
        Ok(Some(consumed))
    }

    fn transition_phase(
        &mut self,
        packet: &ServerboundConfiguration<'_>,
    ) -> Result<ExchangePhase, ExchangeError> {
        match (self.phase, packet) {
            (ExchangePhase::AwaitKnownPacks, ServerboundConfiguration::KnownPacks(packs)) => {
                if self.core_finish_start.is_some() {
                    let mut entries = packs.iter();
                    let exact = packs.len() == 1
                        && entries.next().is_some_and(|p| {
                            p.namespace == "minecraft" && p.id == "core" && p.version == "26.3"
                        })
                        && entries.next().is_none();
                    if !exact {
                        if !self.full_vanilla {
                            return Err(ExchangeError::Core(CorePreviewError::PackMismatch));
                        }
                        // Only the exact offered tuple authorizes elision. Treat
                        // all other well-formed replies as an empty trusted set.
                        self.inline_registry_values()?;
                    }
                } else if !packs.is_empty() {
                    return Err(ExchangeError::SelectedPacks);
                }
                Ok(ExchangePhase::SendingDataAndFinish)
            }
            (ExchangePhase::AwaitFinishAck, ServerboundConfiguration::FinishAcknowledged) => {
                Ok(ExchangePhase::CandidateComplete)
            }
            (
                phase @ (ExchangePhase::SendingOffer
                | ExchangePhase::AwaitKnownPacks
                | ExchangePhase::SendingDataAndFinish
                | ExchangePhase::AwaitFinishAck),
                ServerboundConfiguration::ClientInformation(_)
                | ServerboundConfiguration::CustomPayload { .. },
            ) => Ok(phase),
            _ => Err(ExchangeError::UnexpectedPacket),
        }
    }

    fn receive_inner<'a>(
        &mut self,
        input: &'a [u8],
    ) -> Result<Option<ExchangeStep<'a>>, ExchangeError> {
        if self.phase == ExchangePhase::CandidateComplete {
            return Err(ExchangeError::Complete);
        }
        if self.accepted >= self.limits.maximum_inbound_frames {
            return Err(ExchangeError::InboundLimit);
        }
        let (id, payload, consumed) = match self.compression_threshold {
            None => {
                let Some(frame) =
                    decode_uncompressed(input, self.limits.frame).map_err(ExchangeError::Wire)?
                else {
                    return Ok(None);
                };
                (
                    frame.id,
                    std::borrow::Cow::Borrowed(frame.payload),
                    frame.consumed,
                )
            }
            Some(threshold) => {
                let Some(frame) = decode_compressed(input, threshold, self.limits.frame)
                    .map_err(ExchangeError::Wire)?
                else {
                    return Ok(None);
                };
                (frame.id, frame.payload, frame.consumed)
            }
        };
        match payload {
            std::borrow::Cow::Borrowed(slice) => {
                let packet = configuration::decode_serverbound(id, slice, self.limits.simple)
                    .map_err(ExchangeError::Simple)?;
                let phase = self.transition_phase(&packet)?;
                let event = match packet {
                    ServerboundConfiguration::KnownPacks(_) => ExchangeEvent::KnownPacksAccepted,
                    ServerboundConfiguration::FinishAcknowledged => {
                        ExchangeEvent::FinishAcknowledged
                    }
                    ServerboundConfiguration::ClientInformation(info) => {
                        ExchangeEvent::ClientInformation(info)
                    }
                    ServerboundConfiguration::CustomPayload {
                        identifier,
                        payload,
                    } => ExchangeEvent::CustomPayload {
                        identifier,
                        payload,
                    },
                    _ => return Err(ExchangeError::UnexpectedPacket),
                };
                self.phase = phase;
                self.accepted += 1;
                Ok(Some(ExchangeStep { consumed, event }))
            }
            std::borrow::Cow::Owned(owned) => {
                let packet = configuration::decode_serverbound(id, &owned, self.limits.simple)
                    .map_err(ExchangeError::Simple)?;
                let phase = self.transition_phase(&packet)?;
                let event = match packet {
                    ServerboundConfiguration::KnownPacks(_) => ExchangeEvent::KnownPacksAccepted,
                    ServerboundConfiguration::FinishAcknowledged => {
                        ExchangeEvent::FinishAcknowledged
                    }
                    ServerboundConfiguration::ClientInformation(info) => {
                        ExchangeEvent::OwnedClientInformation(
                            OwnedClientInformation::from_borrowed(info),
                        )
                    }
                    ServerboundConfiguration::CustomPayload {
                        identifier,
                        payload,
                    } => ExchangeEvent::OwnedCustomPayload {
                        identifier: identifier.to_owned(),
                        payload: payload.to_vec(),
                    },
                    _ => return Err(ExchangeError::UnexpectedPacket),
                };
                self.phase = phase;
                self.accepted += 1;
                Ok(Some(ExchangeStep { consumed, event }))
            }
        }
    }
}

fn reframe_uncompressed_stream(
    stream: &[u8],
    threshold: usize,
    limits: FrameLimits,
) -> Result<Vec<u8>, ExchangeError> {
    let mut reframed = Vec::new();
    let mut offset = 0_usize;
    while offset < stream.len() {
        let packet = decode_uncompressed(&stream[offset..], limits)
            .map_err(ExchangeError::Wire)?
            .ok_or(ExchangeError::InvalidPlan)?;
        let compressed = encode_compressed(packet.id, packet.payload, threshold, limits)
            .map_err(ExchangeError::Wire)?;
        reframed
            .try_reserve(compressed.len())
            .map_err(|_| ExchangeError::AllocationCapacity)?;
        reframed.extend_from_slice(&compressed);
        offset += packet.consumed;
    }
    Ok(reframed)
}

const _: () = assert!(core::mem::size_of::<ConfigurationExchange>() <= 512);
const _: () = assert!(core::mem::size_of::<ExchangeStep<'static>>() <= 256);

// Generated clean-room static tables from MC 26.3 registry/tag schema.
const VANILLA_EXTRA_BANNER_PATTERN: &[&str] = &[
    "minecraft:base",
    "minecraft:border",
    "minecraft:bricks",
    "minecraft:circle",
    "minecraft:creeper",
    "minecraft:cross",
    "minecraft:curly_border",
    "minecraft:diagonal_left",
    "minecraft:diagonal_right",
    "minecraft:diagonal_up_left",
    "minecraft:diagonal_up_right",
    "minecraft:flow",
    "minecraft:flower",
    "minecraft:globe",
    "minecraft:gradient",
    "minecraft:gradient_up",
    "minecraft:guster",
    "minecraft:half_horizontal",
    "minecraft:half_horizontal_bottom",
    "minecraft:half_vertical",
    "minecraft:half_vertical_right",
    "minecraft:mojang",
    "minecraft:piglin",
    "minecraft:rhombus",
    "minecraft:skull",
    "minecraft:small_stripes",
    "minecraft:square_bottom_left",
    "minecraft:square_bottom_right",
    "minecraft:square_top_left",
    "minecraft:square_top_right",
    "minecraft:straight_cross",
    "minecraft:stripe_bottom",
    "minecraft:stripe_center",
    "minecraft:stripe_downleft",
    "minecraft:stripe_downright",
    "minecraft:stripe_left",
    "minecraft:stripe_middle",
    "minecraft:stripe_right",
    "minecraft:stripe_top",
    "minecraft:triangle_bottom",
    "minecraft:triangle_top",
    "minecraft:triangles_bottom",
    "minecraft:triangles_top",
];
const VANILLA_EXTRA_CAT_SOUND_VARIANT: &[&str] = &["minecraft:royal"];
const VANILLA_EXTRA_CAT_VARIANT: &[&str] = &[
    "minecraft:all_black",
    "minecraft:black",
    "minecraft:british_shorthair",
    "minecraft:calico",
    "minecraft:jellie",
    "minecraft:persian",
    "minecraft:ragdoll",
    "minecraft:red",
    "minecraft:siamese",
    "minecraft:white",
];
const VANILLA_EXTRA_CHAT_TYPE: &[&str] = &[
    "minecraft:chat",
    "minecraft:emote_command",
    "minecraft:msg_command_incoming",
    "minecraft:msg_command_outgoing",
    "minecraft:say_command",
    "minecraft:team_msg_command_incoming",
    "minecraft:team_msg_command_outgoing",
];
const VANILLA_EXTRA_CHICKEN_SOUND_VARIANT: &[&str] = &["minecraft:picky"];
const VANILLA_EXTRA_COW_SOUND_VARIANT: &[&str] = &["minecraft:moody"];
const VANILLA_EXTRA_COW_VARIANT: &[&str] = &["minecraft:cold", "minecraft:warm"];
const VANILLA_EXTRA_DAMAGE_TYPE: &[&str] = &[
    "minecraft:player_attack",
    "minecraft:mob_attack",
    "minecraft:mob_attack_no_aggro",
    "minecraft:sulfur_cube_hot",
    "minecraft:falling_block",
    "minecraft:falling_anvil",
    "minecraft:falling_stalactite",
    "minecraft:sting",
    "minecraft:arrow",
    "minecraft:trident",
    "minecraft:mob_projectile",
    "minecraft:spit",
    "minecraft:wind_charge",
    "minecraft:fireworks",
    "minecraft:fireball",
    "minecraft:unattributed_fireball",
    "minecraft:wither_skull",
    "minecraft:thrown",
    "minecraft:indirect_magic",
    "minecraft:thorns",
    "minecraft:explosion",
    "minecraft:player_explosion",
    "minecraft:sonic_boom",
    "minecraft:bad_respawn_point",
    "minecraft:mace_smash",
];
const VANILLA_EXTRA_DIALOG: &[&str] = &[
    "minecraft:custom_options",
    "minecraft:quick_actions",
    "minecraft:server_links",
];
const VANILLA_EXTRA_DIMENSION_TYPE: &[&str] = &[
    "minecraft:overworld_caves",
    "minecraft:the_nether",
    "minecraft:the_end",
];
const VANILLA_EXTRA_ENCHANTMENT: &[&str] = &[
    "minecraft:aqua_affinity",
    "minecraft:bane_of_arthropods",
    "minecraft:binding_curse",
    "minecraft:blast_protection",
    "minecraft:breach",
    "minecraft:channeling",
    "minecraft:density",
    "minecraft:depth_strider",
    "minecraft:efficiency",
    "minecraft:feather_falling",
    "minecraft:fire_aspect",
    "minecraft:fire_protection",
    "minecraft:flame",
    "minecraft:fortune",
    "minecraft:frost_walker",
    "minecraft:impaling",
    "minecraft:infinity",
    "minecraft:knockback",
    "minecraft:looting",
    "minecraft:loyalty",
    "minecraft:luck_of_the_sea",
    "minecraft:lunge",
    "minecraft:lure",
    "minecraft:mending",
    "minecraft:multishot",
    "minecraft:piercing",
    "minecraft:power",
    "minecraft:projectile_protection",
    "minecraft:protection",
    "minecraft:punch",
    "minecraft:quick_charge",
    "minecraft:respiration",
    "minecraft:riptide",
    "minecraft:sharpness",
    "minecraft:silk_touch",
    "minecraft:smite",
    "minecraft:soul_speed",
    "minecraft:sweeping_edge",
    "minecraft:swift_sneak",
    "minecraft:thorns",
    "minecraft:unbreaking",
    "minecraft:vanishing_curse",
    "minecraft:wind_burst",
];
const VANILLA_EXTRA_FROG_VARIANT: &[&str] = &["minecraft:cold", "minecraft:warm"];
const VANILLA_EXTRA_INSTRUMENT: &[&str] = &[
    "minecraft:admire_goat_horn",
    "minecraft:call_goat_horn",
    "minecraft:dream_goat_horn",
    "minecraft:feel_goat_horn",
    "minecraft:seek_goat_horn",
    "minecraft:sing_goat_horn",
    "minecraft:yearn_goat_horn",
];
const VANILLA_EXTRA_PAINTING_VARIANT: &[&str] = &[
    "minecraft:alban",
    "minecraft:aztec",
    "minecraft:aztec2",
    "minecraft:backyard",
    "minecraft:baroque",
    "minecraft:bomb",
    "minecraft:bouquet",
    "minecraft:burning_skull",
    "minecraft:bust",
    "minecraft:cavebird",
    "minecraft:changing",
    "minecraft:cotan",
    "minecraft:courbet",
    "minecraft:creebet",
    "minecraft:dennis",
    "minecraft:donkey_kong",
    "minecraft:earth",
    "minecraft:endboss",
    "minecraft:fern",
    "minecraft:fighters",
    "minecraft:finding",
    "minecraft:fire",
    "minecraft:graham",
    "minecraft:humble",
    "minecraft:lowmist",
    "minecraft:match",
    "minecraft:meditative",
    "minecraft:orb",
    "minecraft:owlemons",
    "minecraft:passage",
    "minecraft:pigscene",
    "minecraft:plant",
    "minecraft:pointer",
    "minecraft:pond",
    "minecraft:pool",
    "minecraft:prairie_ride",
    "minecraft:sea",
    "minecraft:skeleton",
    "minecraft:skull_and_roses",
    "minecraft:stage",
    "minecraft:sunflowers",
    "minecraft:sunset",
    "minecraft:tides",
    "minecraft:unpacked",
    "minecraft:void",
    "minecraft:wanderer",
    "minecraft:wasteland",
    "minecraft:water",
    "minecraft:wind",
    "minecraft:wither",
];
const VANILLA_EXTRA_PIG_SOUND_VARIANT: &[&str] = &["minecraft:big", "minecraft:mini"];
const VANILLA_EXTRA_PIG_VARIANT: &[&str] = &["minecraft:cold", "minecraft:warm"];
const VANILLA_EXTRA_SULFUR_CUBE_ARCHETYPE: &[&str] = &[
    "minecraft:bouncy",
    "minecraft:explosive",
    "minecraft:fast_flat",
    "minecraft:fast_sliding",
    "minecraft:high_resistance",
    "minecraft:hot",
    "minecraft:light",
    "minecraft:regular",
    "minecraft:slow_bouncy",
    "minecraft:slow_flat",
    "minecraft:slow_sliding",
    "minecraft:sticky",
];
const VANILLA_EXTRA_TEST_ENVIRONMENT: &[&str] = &["minecraft:default"];
const VANILLA_EXTRA_TEST_INSTANCE: &[&str] = &["minecraft:always_pass"];
const VANILLA_EXTRA_TRIM_PATTERN: &[&str] = &[
    "minecraft:bolt",
    "minecraft:coast",
    "minecraft:dune",
    "minecraft:eye",
    "minecraft:flow",
    "minecraft:host",
    "minecraft:raiser",
    "minecraft:rib",
    "minecraft:sentry",
    "minecraft:shaper",
    "minecraft:silence",
    "minecraft:snout",
    "minecraft:spire",
    "minecraft:tide",
    "minecraft:vex",
    "minecraft:ward",
    "minecraft:wayfinder",
    "minecraft:wild",
];
const VANILLA_EXTRA_WOLF_SOUND_VARIANT: &[&str] = &[
    "minecraft:angry",
    "minecraft:big",
    "minecraft:cute",
    "minecraft:grumpy",
    "minecraft:puglin",
    "minecraft:sad",
];
const VANILLA_EXTRA_WOLF_VARIANT: &[&str] = &[
    "minecraft:ashen",
    "minecraft:black",
    "minecraft:chestnut",
    "minecraft:rusty",
    "minecraft:snowy",
    "minecraft:spotted",
    "minecraft:striped",
    "minecraft:woods",
];
const VANILLA_EXTRA_WORLD_CLOCK: &[&str] = &["minecraft:the_end"];
const VANILLA_EXTRA_WORLDGEN_BIOME: &[&str] = &[
    "minecraft:sunflower_plains",
    "minecraft:snowy_plains",
    "minecraft:ice_spikes",
    "minecraft:desert",
    "minecraft:swamp",
    "minecraft:mangrove_swamp",
    "minecraft:forest",
    "minecraft:flower_forest",
    "minecraft:birch_forest",
    "minecraft:dappled_forest",
    "minecraft:dark_forest",
    "minecraft:pale_garden",
    "minecraft:old_growth_birch_forest",
    "minecraft:old_growth_pine_taiga",
    "minecraft:old_growth_spruce_taiga",
    "minecraft:taiga",
    "minecraft:snowy_taiga",
    "minecraft:savanna",
    "minecraft:savanna_plateau",
    "minecraft:windswept_hills",
    "minecraft:windswept_gravelly_hills",
    "minecraft:windswept_forest",
    "minecraft:windswept_savanna",
    "minecraft:jungle",
    "minecraft:sparse_jungle",
    "minecraft:bamboo_jungle",
    "minecraft:badlands",
    "minecraft:eroded_badlands",
    "minecraft:wooded_badlands",
    "minecraft:meadow",
    "minecraft:cherry_grove",
    "minecraft:grove",
    "minecraft:snowy_slopes",
    "minecraft:frozen_peaks",
    "minecraft:jagged_peaks",
    "minecraft:stony_peaks",
    "minecraft:river",
    "minecraft:frozen_river",
    "minecraft:beach",
    "minecraft:snowy_beach",
    "minecraft:stony_shore",
    "minecraft:warm_ocean",
    "minecraft:lukewarm_ocean",
    "minecraft:deep_lukewarm_ocean",
    "minecraft:ocean",
    "minecraft:deep_ocean",
    "minecraft:cold_ocean",
    "minecraft:deep_cold_ocean",
    "minecraft:frozen_ocean",
    "minecraft:deep_frozen_ocean",
    "minecraft:mushroom_fields",
    "minecraft:dripstone_caves",
    "minecraft:lush_caves",
    "minecraft:deep_dark",
    "minecraft:sulfur_caves",
    "minecraft:nether_wastes",
    "minecraft:soul_sand_valley",
    "minecraft:crimson_forest",
    "minecraft:warped_forest",
    "minecraft:basalt_deltas",
    "minecraft:the_end",
    "minecraft:small_end_islands",
    "minecraft:end_midlands",
    "minecraft:end_highlands",
    "minecraft:end_barrens",
    "minecraft:the_void",
];
const VANILLA_EXTRA_WORLDGEN_BLOCK_STATE_PROVIDER: &[&str] = &[
    "minecraft:cave_vines_body",
    "minecraft:cave_vines_head",
    "minecraft:flower_flower_forest",
    "minecraft:flower_meadow",
    "minecraft:flower_plain",
    "minecraft:mangrove_propagule",
    "minecraft:podzol_beneath_tree",
    "minecraft:soil_beneath_tree",
];
const VANILLA_EXTRA_ZOMBIE_NAUTILUS_VARIANT: &[&str] = &["minecraft:warm"];
const VANILLA_REGISTRY_EXTRAS: &[(&str, &[&str])] = &[
    ("minecraft:banner_pattern", VANILLA_EXTRA_BANNER_PATTERN),
    (
        "minecraft:cat_sound_variant",
        VANILLA_EXTRA_CAT_SOUND_VARIANT,
    ),
    ("minecraft:cat_variant", VANILLA_EXTRA_CAT_VARIANT),
    ("minecraft:chat_type", VANILLA_EXTRA_CHAT_TYPE),
    (
        "minecraft:chicken_sound_variant",
        VANILLA_EXTRA_CHICKEN_SOUND_VARIANT,
    ),
    (
        "minecraft:cow_sound_variant",
        VANILLA_EXTRA_COW_SOUND_VARIANT,
    ),
    ("minecraft:cow_variant", VANILLA_EXTRA_COW_VARIANT),
    ("minecraft:damage_type", VANILLA_EXTRA_DAMAGE_TYPE),
    ("minecraft:dialog", VANILLA_EXTRA_DIALOG),
    ("minecraft:dimension_type", VANILLA_EXTRA_DIMENSION_TYPE),
    ("minecraft:enchantment", VANILLA_EXTRA_ENCHANTMENT),
    ("minecraft:frog_variant", VANILLA_EXTRA_FROG_VARIANT),
    ("minecraft:instrument", VANILLA_EXTRA_INSTRUMENT),
    ("minecraft:painting_variant", VANILLA_EXTRA_PAINTING_VARIANT),
    (
        "minecraft:pig_sound_variant",
        VANILLA_EXTRA_PIG_SOUND_VARIANT,
    ),
    ("minecraft:pig_variant", VANILLA_EXTRA_PIG_VARIANT),
    (
        "minecraft:sulfur_cube_archetype",
        VANILLA_EXTRA_SULFUR_CUBE_ARCHETYPE,
    ),
    ("minecraft:test_environment", VANILLA_EXTRA_TEST_ENVIRONMENT),
    ("minecraft:test_instance", VANILLA_EXTRA_TEST_INSTANCE),
    ("minecraft:trim_pattern", VANILLA_EXTRA_TRIM_PATTERN),
    (
        "minecraft:wolf_sound_variant",
        VANILLA_EXTRA_WOLF_SOUND_VARIANT,
    ),
    ("minecraft:wolf_variant", VANILLA_EXTRA_WOLF_VARIANT),
    ("minecraft:world_clock", VANILLA_EXTRA_WORLD_CLOCK),
    ("minecraft:worldgen/biome", VANILLA_EXTRA_WORLDGEN_BIOME),
    (
        "minecraft:worldgen/block_state_provider",
        VANILLA_EXTRA_WORLDGEN_BLOCK_STATE_PROVIDER,
    ),
    (
        "minecraft:zombie_nautilus_variant",
        VANILLA_EXTRA_ZOMBIE_NAUTILUS_VARIANT,
    ),
];

static VANILLA_TAG_MEMBERS: [u16; 19662] = [
    3, 3, 3, 0, 2, 1, 3, 26, 27, 28, 29, 31, 38, 35, 37, 32, 36, 34, 33, 25, 5, 30, 39, 40, 41, 42,
    7, 10, 9, 8, 3, 23, 19, 17, 20, 18, 1, 14, 15, 6, 4, 2, 11, 12, 13, 16, 21, 22, 24, 39, 46, 47,
    49, 34, 35, 40, 42, 38, 14, 16, 16, 45, 39, 46, 47, 49, 1, 5, 29, 3, 3, 6, 7, 8, 13, 15, 17,
    18, 9, 11, 12, 21, 22, 16, 44, 14, 24, 48, 23, 9, 48, 14, 24, 14, 24, 3, 6, 7, 8, 13, 15, 17,
    18, 9, 11, 12, 21, 22, 16, 44, 14, 24, 48, 23, 10, 1, 19, 31, 32, 5, 29, 0, 4, 2, 20, 14, 24,
    7, 8, 19, 21, 6, 44, 16, 23, 9, 45, 17, 47, 26, 25, 50, 31, 30, 32, 0, 1, 8, 39, 46, 47, 49,
    11, 12, 22, 0, 1, 3, 4, 5, 29, 41, 40, 21, 2, 26, 25, 50, 34, 35, 36, 41, 40, 42, 43, 38, 50,
    28, 8, 46, 47, 49, 0, 2, 3, 4, 5, 29, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20,
    21, 22, 23, 24, 1, 25, 29, 10, 21, 5, 29, 0, 4, 2, 3, 34, 18, 46, 40, 39, 44, 16, 27, 36, 47,
    48, 33, 43, 35, 41, 38, 17, 42, 26, 25, 50, 10, 21, 5, 29, 0, 4, 2, 3, 34, 10, 19, 11, 31, 30,
    32, 21, 50, 5, 27, 28, 36, 26, 25, 37, 22, 33, 29, 20, 43, 35, 38, 39, 46, 47, 49, 16, 44, 48,
    45, 8, 28, 141, 7, 64, 41, 27, 110, 113, 140, 36, 130, 62, 134, 89, 156, 6, 126, 11, 43, 117,
    127, 22, 39, 64, 41, 140, 110, 113, 27, 130, 62, 134, 11, 90, 128, 12, 75, 0, 23, 34, 95, 82,
    9, 106, 118, 131, 150, 16, 154, 155, 157, 39, 156, 100, 118, 131, 150, 119, 16, 98, 155, 20,
    154, 157, 158, 153, 39, 68, 156, 149, 100, 7, 56, 64, 41, 141, 62, 27, 110, 113, 130, 140, 134,
    5, 28, 89, 59, 67, 119, 155, 37, 88, 101, 132, 19, 20, 89, 156, 67, 155, 88, 37, 19, 20, 17,
    67, 155, 89, 156, 143, 28, 155, 119, 143, 70, 159, 41, 27, 110, 113, 140, 36, 130, 62, 134, 31,
    89, 156, 133, 17, 19, 26, 37, 59, 67, 79, 88, 101, 112, 127, 132, 138, 155, 28, 71, 124, 115,
    2, 10, 11, 14, 21, 26, 58, 59, 100, 81, 92, 99, 149, 17, 4, 11, 19, 21, 26, 30, 37, 55, 63, 59,
    67, 119, 79, 88, 92, 97, 99, 101, 105, 111, 114, 122, 132, 143, 152, 132, 14, 81, 131, 105,
    124, 149, 120, 81, 118, 131, 150, 119, 16, 98, 155, 20, 154, 157, 158, 153, 39, 68, 156, 149,
    100, 47, 69, 104, 144, 47, 69, 104, 144, 117, 120, 6, 126, 54, 123, 53, 121, 40, 139, 38, 151,
    147, 18, 118, 131, 150, 119, 16, 98, 155, 20, 154, 157, 158, 153, 39, 68, 156, 149, 100, 110,
    17, 118, 16, 131, 154, 68, 127, 22, 120, 120, 81, 133, 44, 141, 64, 41, 27, 110, 113, 140, 36,
    130, 62, 134, 89, 156, 133, 111, 43, 117, 55, 47, 104, 112, 144, 69, 148, 53, 147, 18, 11, 43,
    117, 127, 22, 141, 7, 64, 41, 27, 110, 113, 140, 36, 130, 62, 134, 89, 156, 118, 131, 150, 119,
    16, 98, 155, 20, 154, 157, 158, 153, 39, 68, 156, 149, 100, 118, 131, 150, 119, 16, 98, 118,
    131, 150, 119, 16, 98, 155, 20, 154, 157, 158, 153, 39, 68, 156, 149, 100, 118, 131, 150, 119,
    16, 98, 155, 20, 154, 157, 158, 153, 39, 68, 156, 149, 100, 155, 20, 154, 157, 158, 153, 39,
    68, 156, 167, 207, 182, 194, 553, 554, 555, 1272, 1009, 1444, 1443, 1053, 1038, 1043, 1058,
    1028, 1048, 1033, 1138, 177, 202, 1417, 1418, 1419, 1420, 1421, 1422, 1423, 1424, 1425, 1426,
    1427, 1428, 1429, 1430, 1431, 1432, 464, 465, 466, 467, 468, 469, 470, 471, 472, 1023, 1013,
    1012, 1022, 1018, 1219, 1220, 1221, 1222, 1223, 1224, 1225, 1226, 1227, 1228, 1229, 1230, 1231,
    1232, 1233, 1234, 298, 300, 302, 303, 304, 305, 306, 307, 308, 309, 310, 311, 312, 313, 314,
    599, 600, 602, 601, 315, 228, 243, 85, 220, 329, 330, 398, 316, 414, 165, 205, 180, 192, 975,
    977, 979, 981, 983, 987, 989, 991, 995, 985, 993, 976, 978, 980, 982, 984, 988, 990, 992, 996,
    986, 994, 1371, 1146, 1372, 1395, 1371, 1458, 1050, 1035, 1040, 1055, 1025, 1045, 1030, 1053,
    1038, 1043, 1058, 1028, 1048, 1033, 1052, 1037, 1042, 1057, 1027, 1047, 1032, 1051, 1036, 1041,
    1056, 1026, 1046, 1031, 1054, 1039, 1044, 1059, 1029, 1049, 1034, 1483, 1374, 1271, 1442, 1445,
    1270, 1153, 1154, 1155, 1156, 1157, 1158, 1159, 1160, 1161, 1162, 1163, 1164, 1165, 1166, 1167,
    1168, 1169, 858, 859, 860, 861, 862, 864, 865, 869, 870, 866, 868, 863, 867, 856, 857, 413,
    1403, 1550, 1551, 1552, 1553, 1554, 1555, 1556, 1557, 1558, 1559, 1560, 1561, 1562, 1563, 1564,
    1565, 1566, 1199, 1200, 1201, 1202, 1203, 1204, 1205, 1206, 1207, 1208, 1209, 1210, 1211, 1212,
    1213, 1214, 1190, 1191, 1068, 1069, 1070, 1071, 1411, 1004, 473, 474, 475, 476, 477, 478, 479,
    480, 481, 168, 208, 183, 195, 1069, 1073, 1077, 1089, 1081, 1085, 1093, 976, 978, 980, 982,
    984, 988, 990, 992, 996, 986, 994, 1065, 1259, 1258, 1439, 1436, 1437, 1238, 1239, 1240, 1241,
    1242, 1243, 1244, 1245, 1246, 1247, 1248, 1249, 1250, 1251, 1252, 1253, 1254, 1052, 1042, 1047,
    1057, 1037, 1027, 1032, 93, 94, 1010, 1011, 1151, 1152, 170, 210, 184, 196, 169, 209, 185, 197,
    163, 203, 178, 190, 167, 207, 182, 194, 165, 205, 180, 192, 166, 206, 181, 193, 164, 204, 179,
    191, 171, 211, 186, 198, 168, 208, 183, 195, 172, 212, 187, 199, 175, 188, 213, 200, 176, 189,
    214, 201, 218, 215, 216, 222, 221, 219, 217, 227, 228, 223, 220, 224, 225, 226, 651, 652, 689,
    690, 691, 692, 693, 694, 695, 696, 697, 698, 699, 700, 701, 702, 703, 704, 737, 738, 739, 740,
    741, 742, 743, 744, 745, 746, 747, 748, 749, 750, 751, 752, 721, 722, 723, 724, 725, 726, 727,
    728, 729, 730, 731, 732, 733, 734, 735, 736, 705, 706, 707, 708, 709, 710, 711, 712, 713, 714,
    715, 716, 717, 718, 719, 720, 120, 121, 122, 123, 124, 125, 126, 127, 1637, 1638, 1639, 1640,
    1641, 1642, 1643, 1644, 1645, 1646, 1647, 1648, 1649, 1650, 1651, 1652, 97, 98, 1020, 1066,
    1460, 1461, 1462, 1464, 1467, 1469, 1470, 1471, 1472, 1473, 1474, 1475, 1005, 1369, 175, 188,
    213, 200, 1170, 1171, 1172, 1173, 1174, 1175, 1176, 1177, 1178, 1179, 1180, 1181, 1182, 1183,
    1184, 1185, 250, 251, 252, 253, 254, 255, 256, 257, 258, 259, 260, 261, 262, 263, 264, 265,
    580, 581, 582, 583, 584, 585, 586, 587, 588, 589, 590, 591, 592, 593, 594, 595, 282, 283, 284,
    285, 286, 287, 288, 289, 290, 291, 292, 293, 294, 295, 296, 297, 266, 267, 268, 269, 270, 271,
    272, 273, 274, 275, 276, 277, 278, 279, 280, 281, 170, 210, 184, 196, 1142, 1598, 1599, 1600,
    1601, 1602, 1603, 1604, 1605, 1607, 1609, 1610, 1611, 1612, 1613, 1614, 1615, 1617, 1618, 1619,
    1620, 1606, 1608, 1616, 1598, 1599, 1600, 1601, 1602, 1603, 1604, 1605, 1607, 1609, 1610, 1611,
    1612, 1613, 1614, 1615, 1617, 1618, 1619, 1620, 1606, 1608, 1616, 107, 108, 1012, 55, 56, 58,
    889, 890, 891, 892, 893, 895, 896, 900, 901, 897, 899, 894, 898, 902, 903, 904, 905, 906, 907,
    908, 909, 888, 1051, 1036, 1041, 1056, 1026, 1046, 1031, 1483, 1016, 1199, 1200, 1201, 1202,
    1203, 1204, 1205, 1206, 1207, 1208, 1209, 1210, 1211, 1212, 1213, 1214, 1148, 1149, 1150, 103,
    104, 1071, 1075, 1079, 1091, 1083, 1087, 1095, 1070, 1074, 1078, 1090, 1082, 1086, 1094, 1069,
    1073, 1077, 1089, 1081, 1085, 1093, 1068, 1072, 1076, 1088, 1080, 1084, 1092, 1001, 1008, 1069,
    1073, 1077, 1089, 1081, 1085, 1093, 1491, 1071, 1075, 1079, 1091, 1083, 1087, 1095, 1070, 1074,
    1078, 1090, 1082, 1086, 1094, 1069, 1073, 1077, 1089, 1081, 1085, 1093, 1068, 1072, 1076, 1088,
    1080, 1084, 1092, 1001, 974, 1446, 1050, 1035, 1040, 1055, 1025, 1045, 1030, 1053, 1038, 1043,
    1058, 1028, 1048, 1033, 1052, 1037, 1042, 1057, 1027, 1047, 1032, 1051, 1036, 1041, 1056, 1026,
    1046, 1031, 1054, 1039, 1044, 1059, 1029, 1049, 1034, 1008, 1491, 1483, 1005, 1255, 1578, 1186,
    971, 972, 1374, 1452, 1448, 1451, 1453, 1447, 1450, 1449, 1071, 1075, 1079, 1091, 1083, 1087,
    1095, 1070, 1074, 1078, 1090, 1082, 1086, 1094, 1069, 1073, 1077, 1089, 1081, 1085, 1093, 1068,
    1072, 1076, 1088, 1080, 1084, 1092, 1001, 974, 1386, 1388, 1387, 1384, 1385, 1389, 1390, 431,
    1050, 1035, 1040, 1055, 1025, 1045, 1030, 1452, 1448, 1451, 1453, 1447, 1450, 1449, 1374, 1186,
    1071, 1075, 1079, 1091, 1083, 1087, 1095, 1068, 1072, 1076, 1088, 1080, 1084, 1092, 1001, 1070,
    1074, 1078, 1090, 1082, 1086, 1094, 1452, 1448, 1451, 1453, 1447, 1450, 1449, 1374, 1050, 1035,
    1040, 1055, 1025, 1045, 1030, 1452, 1448, 1451, 1453, 1447, 1450, 1449, 1053, 1038, 1043, 1058,
    1028, 1048, 1033, 1052, 1037, 1042, 1057, 1027, 1047, 1032, 1051, 1036, 1041, 1056, 1026, 1046,
    1031, 1054, 1039, 1044, 1059, 1029, 1049, 1034, 1255, 1053, 1038, 1043, 1058, 1028, 1048, 1033,
    1052, 1037, 1042, 1057, 1027, 1047, 1032, 1051, 1036, 1041, 1056, 1026, 1046, 1031, 1054, 1039,
    1044, 1059, 1029, 1049, 1034, 1050, 1035, 1040, 1055, 1025, 1045, 1030, 1452, 1448, 1451, 1453,
    1447, 1450, 1449, 1053, 1038, 1043, 1058, 1028, 1048, 1033, 1050, 1035, 1040, 1055, 1025, 1045,
    1030, 1483, 1071, 1075, 1079, 1091, 1083, 1087, 1095, 1070, 1074, 1078, 1090, 1082, 1086, 1094,
    1069, 1073, 1077, 1089, 1081, 1085, 1093, 1068, 1072, 1076, 1088, 1080, 1084, 1092, 1001, 974,
    1446, 1050, 1035, 1040, 1055, 1025, 1045, 1030, 1053, 1038, 1043, 1058, 1028, 1048, 1033, 1052,
    1037, 1042, 1057, 1027, 1047, 1032, 1051, 1036, 1041, 1056, 1026, 1046, 1031, 1054, 1039, 1044,
    1059, 1029, 1049, 1034, 1008, 1491, 1483, 1005, 1255, 1578, 1186, 971, 972, 1374, 1452, 1448,
    1451, 1453, 1447, 1450, 1449, 1151, 431, 1386, 1388, 1387, 1384, 1385, 1389, 1390, 1050, 1035,
    1040, 1055, 1025, 1045, 1030, 1452, 1448, 1451, 1453, 1447, 1450, 1449, 1053, 1038, 1043, 1058,
    1028, 1048, 1033, 1374, 1238, 936, 934, 938, 939, 935, 932, 933, 943, 944, 940, 942, 937, 941,
    417, 421, 423, 424, 418, 419, 420, 428, 429, 425, 427, 422, 426, 501, 1190, 1194, 1191, 1195,
    1193, 1192, 298, 300, 302, 303, 304, 305, 306, 307, 308, 309, 310, 311, 312, 313, 314, 301,
    299, 599, 600, 602, 601, 315, 228, 243, 85, 220, 329, 330, 398, 316, 414, 1071, 1075, 1079,
    1091, 1083, 1087, 1095, 1525, 1526, 1071, 1070, 1069, 1068, 1411, 1147, 1129, 1128, 1010, 1011,
    431, 673, 674, 675, 676, 677, 678, 679, 680, 681, 682, 683, 684, 685, 686, 687, 688, 1066, 99,
    109, 100, 1022, 54, 57, 496, 1115, 1116, 1117, 1119, 1120, 1118, 1121, 1122, 1126, 1127, 1123,
    1124, 1125, 1132, 1132, 950, 951, 952, 953, 954, 955, 956, 957, 958, 959, 960, 961, 962, 963,
    964, 965, 950, 951, 952, 953, 954, 955, 956, 957, 958, 959, 960, 961, 962, 963, 964, 965, 1068,
    1072, 1076, 1088, 1080, 1084, 1092, 1001, 1054, 1039, 1044, 1059, 1029, 1049, 1034, 320, 1066,
    1217, 579, 1007, 1378, 1383, 1100, 1101, 1383, 1100, 1101, 1133, 95, 96, 1018, 166, 206, 181,
    193, 1515, 1516, 1517, 1518, 1519, 1520, 1521, 1522, 1523, 1524, 105, 106, 218, 215, 216, 222,
    221, 219, 217, 227, 228, 223, 220, 224, 225, 226, 1372, 1371, 1070, 1074, 1078, 1090, 1082,
    1086, 1094, 840, 841, 842, 843, 844, 845, 846, 847, 1066, 579, 579, 170, 210, 184, 196, 169,
    209, 185, 197, 163, 203, 178, 190, 167, 207, 182, 194, 165, 205, 180, 192, 166, 206, 181, 193,
    164, 204, 179, 191, 171, 211, 186, 198, 168, 208, 183, 195, 172, 212, 187, 199, 175, 188, 213,
    200, 176, 189, 214, 201, 170, 210, 184, 196, 169, 209, 185, 197, 163, 203, 178, 190, 167, 207,
    182, 194, 165, 205, 180, 192, 166, 206, 181, 193, 164, 204, 179, 191, 171, 211, 186, 198, 168,
    208, 183, 195, 172, 212, 187, 199, 1199, 1200, 1201, 1202, 1203, 1204, 1205, 1206, 1207, 1208,
    1209, 1210, 1211, 1212, 1213, 1214, 1494, 1495, 1496, 1497, 1498, 1499, 1500, 1501, 1502, 1503,
    171, 211, 186, 198, 431, 1260, 1262, 1261, 1263, 1416, 1098, 1401, 1415, 1097, 1400, 1264,
    1457, 1456, 1268, 333, 336, 59, 174, 317, 318, 319, 1135, 1137, 1136, 1138, 1190, 1194, 1191,
    1195, 1193, 1192, 1135, 1137, 1136, 1138, 1135, 1193, 1023, 176, 189, 214, 201, 175, 188, 213,
    200, 74, 75, 353, 354, 886, 887, 428, 429, 922, 923, 943, 944, 527, 528, 869, 870, 900, 901,
    1113, 1114, 1127, 1126, 389, 381, 1387, 1384, 1388, 1389, 1385, 1390, 1386, 163, 203, 178, 190,
    1190, 1191, 97, 98, 99, 109, 100, 95, 96, 93, 94, 107, 108, 103, 104, 105, 106, 101, 102, 110,
    169, 209, 185, 197, 340, 1218, 340, 1065, 1259, 1258, 1439, 1436, 1437, 1236, 1052, 1037, 1042,
    1057, 1027, 1047, 1032, 1378, 1379, 1438, 1097, 1098, 99, 109, 100, 128, 1540, 873, 1022, 1514,
    1187, 1383, 1279, 1100, 1101, 1088, 1089, 1090, 1091, 1408, 1486, 1040, 1451, 1042, 1041, 1043,
    1044, 1021, 115, 299, 1491, 1451, 439, 1516, 1528, 1088, 1089, 1090, 1091, 1491, 63, 64, 65,
    66, 67, 69, 70, 74, 75, 71, 73, 68, 72, 172, 212, 187, 199, 1378, 1383, 298, 947, 945, 946,
    948, 101, 102, 1018, 1020, 1012, 1022, 1018, 1133, 1023, 1002, 1003, 88, 91, 89, 77, 78, 79,
    80, 81, 83, 84, 242, 243, 85, 82, 86, 302, 1066, 1051, 1036, 1041, 1056, 1026, 1046, 1031, 656,
    657, 658, 659, 660, 661, 662, 663, 664, 665, 666, 667, 668, 669, 670, 671, 672, 1102, 1103,
    1104, 1106, 1105, 1108, 1109, 1113, 1114, 1110, 1111, 1112, 1107, 1008, 1386, 1388, 1387, 1384,
    1385, 1389, 1390, 341, 342, 343, 344, 345, 347, 348, 353, 354, 349, 351, 346, 350, 355, 356,
    362, 357, 360, 361, 364, 365, 366, 369, 370, 371, 368, 811, 359, 358, 812, 367, 807, 813, 810,
    808, 814, 806, 818, 809, 815, 817, 816, 1538, 1542, 1546, 155, 156, 157, 158, 159, 160, 161,
    162, 819, 820, 821, 822, 363, 352, 13, 18, 22, 490, 41, 45, 49, 28, 32, 36, 282, 283, 284, 285,
    286, 287, 288, 289, 290, 291, 292, 293, 294, 295, 296, 297, 721, 722, 723, 724, 725, 726, 727,
    728, 729, 730, 731, 732, 733, 734, 735, 736, 298, 300, 302, 303, 304, 305, 306, 307, 308, 309,
    310, 311, 312, 313, 314, 301, 299, 88, 91, 1436, 434, 435, 1452, 1448, 1451, 1453, 1447, 1450,
    1449, 164, 204, 179, 191, 515, 516, 517, 518, 519, 521, 522, 527, 528, 523, 525, 520, 524, 409,
    512, 493, 494, 502, 560, 647, 640, 641, 642, 401, 793, 794, 795, 789, 796, 792, 790, 797, 788,
    801, 791, 798, 800, 799, 1539, 1543, 1547, 147, 148, 149, 150, 151, 152, 153, 154, 802, 803,
    804, 805, 495, 526, 14, 19, 23, 489, 42, 46, 50, 29, 33, 37, 266, 267, 268, 269, 270, 271, 272,
    273, 274, 275, 276, 277, 278, 279, 280, 281, 705, 706, 707, 708, 709, 710, 711, 712, 713, 714,
    715, 716, 717, 718, 719, 720, 449, 450, 451, 452, 856, 857, 62, 1537, 9, 62, 1537, 9, 321, 321,
    972, 63, 64, 65, 66, 67, 69, 70, 74, 75, 71, 73, 68, 72, 76, 170, 210, 184, 196, 169, 209, 185,
    197, 163, 203, 178, 190, 167, 207, 182, 194, 165, 205, 180, 192, 166, 206, 181, 193, 164, 204,
    179, 191, 171, 211, 186, 198, 168, 208, 183, 195, 172, 212, 187, 199, 175, 188, 213, 200, 176,
    189, 214, 201, 177, 202, 853, 761, 762, 763, 764, 765, 756, 757, 758, 759, 760, 229, 230, 1144,
    333, 336, 487, 488, 492, 483, 579, 430, 431, 432, 1573, 1575, 1574, 786, 597, 412, 434, 435,
    650, 250, 251, 252, 253, 254, 255, 256, 257, 258, 259, 260, 261, 262, 263, 264, 265, 737, 738,
    739, 740, 741, 742, 743, 744, 745, 746, 747, 748, 749, 750, 751, 752, 59, 174, 453, 112, 55,
    56, 58, 57, 54, 415, 654, 117, 6, 436, 1537, 376, 11, 52, 459, 500, 1544, 556, 645, 235, 452,
    39, 16, 25, 40, 48, 9, 62, 456, 458, 499, 1548, 451, 60, 1536, 646, 236, 639, 8, 455, 457, 129,
    4, 53, 514, 509, 510, 1540, 441, 2, 233, 393, 450, 454, 498, 433, 833, 394, 7, 437, 1541, 1545,
    44, 10, 5, 3, 31, 17, 637, 638, 399, 400, 557, 558, 110, 559, 653, 644, 854, 234, 643, 438,
    372, 373, 374, 375, 1, 449, 26, 35, 12, 21, 61, 689, 690, 691, 692, 693, 694, 695, 696, 697,
    698, 699, 700, 701, 702, 703, 704, 93, 94, 105, 106, 101, 102, 107, 108, 103, 104, 596, 561,
    562, 563, 564, 565, 566, 567, 568, 569, 570, 571, 572, 573, 574, 575, 576, 673, 674, 675, 676,
    677, 678, 679, 680, 681, 682, 683, 684, 685, 686, 687, 688, 119, 128, 114, 115, 113, 99, 109,
    100, 95, 96, 97, 98, 130, 111, 120, 121, 122, 123, 124, 125, 126, 127, 1629, 1630, 1631, 1632,
    1633, 1634, 1635, 1636, 139, 140, 141, 142, 143, 144, 145, 146, 131, 132, 133, 134, 135, 136,
    137, 138, 461, 462, 463, 496, 651, 652, 1529, 1534, 1147, 63, 64, 65, 66, 67, 69, 70, 74, 75,
    71, 73, 68, 72, 76, 170, 210, 184, 196, 169, 209, 185, 197, 163, 203, 178, 190, 167, 207, 182,
    194, 165, 205, 180, 192, 166, 206, 181, 193, 164, 204, 179, 191, 171, 211, 186, 198, 168, 208,
    183, 195, 172, 212, 187, 199, 175, 188, 213, 200, 176, 189, 214, 201, 177, 202, 737, 738, 739,
    740, 741, 742, 743, 744, 745, 746, 747, 748, 749, 750, 751, 752, 59, 174, 453, 112, 55, 56, 58,
    57, 54, 415, 654, 119, 128, 114, 115, 113, 99, 109, 100, 95, 96, 97, 98, 130, 111, 120, 121,
    122, 123, 124, 125, 126, 127, 1629, 1630, 1631, 1632, 1633, 1634, 1635, 1636, 139, 140, 141,
    142, 143, 144, 145, 146, 131, 132, 133, 134, 135, 136, 137, 138, 761, 762, 763, 764, 765, 756,
    757, 758, 759, 760, 229, 230, 1144, 333, 336, 487, 488, 492, 483, 579, 430, 431, 432, 1573,
    1575, 1574, 250, 251, 252, 253, 254, 255, 256, 257, 258, 259, 260, 261, 262, 263, 264, 265,
    786, 597, 412, 461, 462, 463, 496, 651, 652, 1529, 1534, 434, 435, 853, 650, 117, 6, 436, 1537,
    376, 11, 52, 459, 500, 1544, 556, 645, 235, 452, 39, 16, 25, 40, 48, 9, 62, 456, 458, 499,
    1548, 451, 60, 1536, 646, 236, 639, 8, 455, 457, 129, 4, 53, 514, 509, 510, 1540, 441, 2, 233,
    393, 450, 454, 498, 433, 833, 394, 7, 437, 1541, 1545, 44, 10, 5, 3, 31, 17, 637, 638, 399,
    400, 557, 558, 110, 559, 653, 644, 854, 234, 643, 438, 372, 373, 374, 375, 1, 449, 26, 35, 12,
    21, 61, 689, 690, 691, 692, 693, 694, 695, 696, 697, 698, 699, 700, 701, 702, 703, 704, 93, 94,
    105, 106, 101, 102, 107, 108, 103, 104, 596, 561, 562, 563, 564, 565, 566, 567, 568, 569, 570,
    571, 572, 573, 574, 575, 576, 673, 674, 675, 676, 677, 678, 679, 680, 681, 682, 683, 684, 685,
    686, 687, 688, 1050, 1035, 1040, 1055, 1025, 1045, 1030, 596, 561, 562, 563, 564, 565, 566,
    567, 568, 569, 570, 571, 572, 573, 574, 575, 576, 915, 913, 917, 918, 914, 911, 912, 922, 923,
    919, 921, 916, 920, 910, 924, 925, 926, 927, 928, 929, 930, 931, 1016, 1020, 1012, 1013, 1022,
    1018, 1014, 1023, 1015, 824, 1397, 1071, 1075, 1079, 1091, 1083, 1087, 1095, 1070, 1074, 1078,
    1090, 1082, 1086, 1094, 1069, 1073, 1077, 1089, 1081, 1085, 1093, 1068, 1072, 1076, 1088, 1080,
    1084, 1092, 1001, 248, 1065, 1379, 1378, 1439, 1436, 1437, 1067, 1066, 1438, 1065, 1379, 1378,
    1439, 1436, 1437, 531, 532, 533, 534, 535, 536, 537, 538, 540, 541, 542, 543, 544, 545, 546,
    548, 547, 549, 550, 552, 551, 539, 15, 20, 24, 491, 43, 47, 51, 30, 34, 38, 176, 189, 214, 201,
    651, 652, 1008, 1491, 1199, 1200, 1201, 1202, 1203, 1204, 1205, 1206, 1207, 1208, 1209, 1210,
    1211, 1212, 1213, 1214, 1260, 1262, 1261, 1263, 1416, 1098, 1401, 1415, 1097, 1400, 1264, 1190,
    1194, 1191, 1195, 1192, 1193, 1402, 858, 859, 860, 861, 862, 864, 865, 869, 870, 866, 868, 863,
    867, 889, 890, 891, 892, 893, 895, 896, 900, 901, 897, 899, 894, 898, 417, 421, 423, 424, 418,
    419, 420, 428, 429, 425, 427, 422, 426, 875, 876, 877, 878, 879, 881, 882, 886, 887, 883, 885,
    880, 884, 377, 378, 379, 380, 381, 382, 383, 384, 386, 387, 388, 389, 385, 341, 342, 343, 344,
    345, 347, 348, 353, 354, 349, 351, 346, 350, 515, 516, 517, 518, 519, 521, 522, 527, 528, 523,
    525, 520, 524, 63, 64, 65, 66, 67, 69, 70, 74, 75, 71, 73, 68, 72, 915, 913, 917, 918, 914,
    911, 912, 922, 923, 919, 921, 916, 920, 250, 251, 252, 253, 254, 255, 256, 257, 258, 259, 260,
    261, 262, 263, 264, 265, 580, 581, 582, 583, 584, 585, 586, 587, 588, 589, 590, 591, 592, 593,
    594, 595, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292, 293, 294, 295, 296, 297, 266,
    267, 268, 269, 270, 271, 272, 273, 274, 275, 276, 277, 278, 279, 280, 281, 318, 5, 6, 53, 26,
    9, 31, 10, 8, 7, 30, 13, 14, 15, 12, 18, 17, 25, 5, 16, 22, 29, 54, 58, 56, 57, 59, 39, 40, 4,
    64, 63, 17, 2, 33, 26, 24, 50, 48, 46, 44, 49, 45, 47, 43, 42, 37, 38, 39, 40, 30, 34, 35, 36,
    33, 31, 20, 22, 21, 16, 17, 14, 15, 26, 24, 25, 7, 8, 9, 13, 10, 11, 12, 32, 41, 51, 3, 23, 4,
    18, 2, 0, 1, 5, 6, 19, 52, 53, 55, 27, 28, 29, 56, 57, 58, 59, 60, 57, 50, 48, 46, 44, 49, 47,
    45, 50, 48, 46, 43, 42, 44, 4, 0, 18, 2, 16, 30, 34, 35, 36, 33, 31, 32, 4, 26, 24, 25, 27, 28,
    29, 20, 22, 21, 19, 23, 41, 30, 34, 35, 36, 33, 31, 56, 57, 58, 59, 60, 50, 48, 46, 44, 49, 45,
    47, 43, 42, 39, 40, 37, 38, 16, 17, 14, 15, 7, 8, 9, 13, 10, 11, 12, 32, 51, 3, 52, 53, 55, 18,
    2, 0, 1, 5, 6, 50, 48, 46, 44, 49, 45, 47, 43, 42, 39, 40, 51, 50, 49, 48, 47, 46, 45, 44, 43,
    42, 41, 5, 6, 33, 2, 40, 21, 32, 20, 17, 22, 16, 0, 30, 39, 7, 15, 8, 9, 11, 12, 19, 18, 24,
    27, 4, 29, 35, 36, 38, 37, 3, 10, 14, 1, 13, 25, 26, 28, 23, 31, 34, 52, 53, 55, 54, 5, 16, 17,
    14, 15, 13, 24, 51, 50, 49, 48, 47, 46, 45, 44, 43, 42, 41, 5, 6, 33, 2, 40, 21, 32, 20, 17,
    22, 16, 0, 30, 39, 7, 15, 8, 9, 11, 12, 19, 18, 24, 27, 4, 29, 35, 36, 38, 37, 3, 10, 14, 1,
    13, 25, 26, 28, 23, 31, 34, 52, 53, 55, 4, 0, 30, 18, 2, 16, 11, 12, 27, 28, 29, 39, 40, 50,
    48, 46, 44, 61, 64, 63, 62, 65, 7, 8, 9, 13, 10, 11, 12, 32, 20, 22, 21, 26, 24, 25, 30, 34,
    35, 36, 33, 31, 56, 57, 58, 59, 60, 50, 48, 46, 44, 49, 45, 47, 43, 42, 51, 50, 49, 48, 47, 46,
    45, 44, 43, 42, 41, 5, 6, 33, 2, 40, 21, 32, 20, 17, 22, 16, 0, 30, 39, 7, 15, 8, 9, 11, 12,
    19, 18, 24, 27, 4, 29, 35, 36, 38, 37, 3, 10, 14, 1, 13, 25, 26, 28, 23, 31, 34, 52, 53, 55,
    54, 37, 38, 18, 19, 23, 16, 17, 14, 15, 54, 37, 38, 49, 50, 42, 37, 38, 50, 48, 46, 44, 49, 45,
    47, 43, 42, 37, 38, 2, 3, 34, 35, 33, 49, 50, 32, 54, 38, 17, 40, 61, 64, 63, 62, 65, 47, 48,
    14, 15, 16, 22, 21, 20, 36, 10, 2, 3, 34, 35, 33, 49, 50, 32, 54, 38, 17, 40, 61, 64, 63, 62,
    65, 42, 4, 2, 3, 49, 17, 38, 40, 34, 35, 33, 32, 4, 42, 26, 24, 25, 18, 19, 23, 56, 57, 58, 59,
    60, 27, 28, 29, 6, 44, 43, 4, 42, 26, 24, 25, 18, 19, 23, 56, 57, 58, 59, 60, 27, 28, 29, 6, 2,
    3, 49, 17, 38, 40, 34, 35, 33, 32, 0, 1, 2, 3, 4, 7, 8, 9, 11, 12, 13, 14, 15, 16, 17, 18, 19,
    20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 51, 52, 53, 55, 50, 48, 46,
    44, 49, 45, 47, 43, 42, 37, 38, 5, 6, 66, 51, 55, 79, 67, 88, 0, 884, 885, 280, 281, 282, 283,
    284, 285, 286, 287, 288, 289, 290, 291, 292, 293, 294, 295, 296, 297, 298, 299, 300, 303, 304,
    301, 305, 302, 254, 255, 256, 257, 259, 260, 261, 991, 992, 262, 263, 264, 258, 269, 270, 271,
    272, 274, 275, 276, 993, 994, 277, 279, 273, 278, 280, 281, 282, 283, 284, 285, 286, 287, 288,
    289, 290, 291, 292, 293, 294, 295, 296, 297, 298, 299, 300, 303, 304, 301, 305, 302, 1241,
    1254, 1250, 1256, 1252, 1255, 1253, 1257, 1242, 1259, 1260, 158, 8, 520, 521, 522, 8, 608, 537,
    541, 538, 551, 549, 545, 41, 10, 330, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423, 39, 41,
    40, 608, 537, 538, 539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550, 551, 552, 327,
    1117, 1, 2, 4, 6, 1074, 1241, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423, 608, 537, 538,
    539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550, 551, 552, 41, 330, 42, 39, 327,
    1117, 608, 537, 541, 538, 551, 549, 545, 63, 74, 617, 618, 619, 620, 621, 622, 623, 624, 625,
    626, 627, 628, 629, 630, 631, 632, 633, 634, 635, 636, 637, 638, 639, 640, 641, 642, 643, 644,
    645, 646, 647, 648, 391, 392, 393, 394, 395, 396, 397, 398, 399, 334, 337, 1014, 1, 2, 4, 6,
    1074, 1241, 1, 2, 4, 6, 1074, 1241, 1005, 454, 249, 217, 218, 119, 120, 121, 122, 123, 124,
    125, 126, 127, 128, 129, 130, 131, 132, 133, 134, 200, 1281, 203, 204, 205, 206, 207, 208, 209,
    210, 211, 212, 214, 213, 202, 611, 612, 614, 613, 722, 107, 1229, 34, 99, 1231, 1232, 714,
    1227, 329, 723, 493, 494, 251, 415, 414, 720, 721, 951, 1225, 1226, 1001, 1002, 9, 10, 1239,
    1240, 62, 1234, 1278, 8, 11, 423, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423, 53, 77, 65,
    86, 280, 281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292, 293, 294, 295, 296, 297,
    298, 299, 300, 303, 304, 301, 305, 302, 400, 401, 402, 403, 404, 405, 406, 407, 408, 617, 618,
    619, 620, 621, 622, 623, 624, 625, 626, 627, 628, 629, 630, 631, 632, 633, 634, 635, 636, 637,
    638, 639, 640, 641, 642, 643, 644, 645, 646, 647, 648, 735, 736, 737, 738, 739, 740, 741, 742,
    743, 744, 745, 746, 747, 748, 749, 750, 751, 939, 940, 941, 942, 943, 944, 945, 946, 947, 948,
    1051, 1052, 1053, 1054, 1055, 1056, 1057, 1058, 1059, 1060, 1061, 1062, 1063, 1064, 1065, 1066,
    1067, 1214, 1215, 1216, 1217, 1218, 1219, 1220, 1221, 119, 120, 121, 122, 123, 124, 125, 126,
    127, 128, 129, 130, 131, 132, 133, 134, 151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161,
    162, 163, 164, 165, 166, 391, 392, 393, 394, 395, 396, 397, 398, 399, 437, 438, 439, 440, 608,
    537, 538, 539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550, 551, 552, 752, 753, 754,
    755, 756, 757, 758, 759, 760, 761, 762, 763, 764, 765, 766, 767, 768, 769, 770, 771, 772, 773,
    774, 775, 776, 777, 778, 779, 780, 781, 782, 783, 816, 817, 818, 819, 820, 821, 822, 823, 824,
    825, 826, 827, 828, 829, 830, 831, 1124, 1125, 1126, 1127, 1128, 1129, 1130, 1131, 1198, 1199,
    1200, 1201, 1202, 1203, 1204, 1205, 524, 525, 309, 310, 311, 312, 313, 315, 316, 977, 978, 317,
    319, 314, 318, 307, 1028, 333, 695, 697, 698, 692, 693, 694, 979, 980, 699, 701, 696, 700, 432,
    685, 683, 687, 688, 684, 419, 682, 983, 984, 689, 691, 686, 690, 460, 461, 914, 915, 916, 917,
    918, 919, 921, 922, 923, 924, 925, 926, 1016, 1024, 1030, 1245, 1249, 1253, 1257, 920, 1077,
    1081, 1086, 429, 1105, 1109, 1113, 1092, 1096, 1100, 843, 844, 845, 846, 847, 13, 14, 15, 16,
    17, 19, 21, 973, 974, 22, 24, 18, 23, 57, 81, 69, 90, 58, 20, 70, 91, 51, 75, 71, 84, 55, 79,
    67, 88, 53, 77, 65, 86, 54, 78, 66, 87, 52, 76, 64, 85, 59, 82, 72, 92, 56, 80, 68, 89, 60, 83,
    73, 93, 961, 962, 963, 964, 952, 953, 954, 955, 63, 74, 223, 224, 225, 226, 227, 228, 229, 230,
    231, 232, 234, 235, 233, 244, 455, 456, 457, 569, 571, 572, 985, 986, 573, 575, 570, 574, 268,
    448, 420, 421, 433, 534, 652, 584, 585, 586, 718, 892, 893, 894, 888, 895, 891, 889, 896, 887,
    900, 890, 897, 899, 898, 1015, 1026, 1023, 1150, 1151, 1152, 1153, 1154, 1155, 1156, 1157,
    1243, 1247, 1255, 1251, 422, 576, 1076, 1080, 1085, 427, 1104, 1108, 1112, 1091, 1095, 1099,
    167, 168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180, 181, 182, 784, 785, 786,
    787, 788, 789, 790, 791, 792, 793, 794, 795, 796, 797, 798, 799, 653, 654, 655, 656, 657, 659,
    660, 975, 976, 661, 663, 658, 662, 665, 678, 671, 666, 669, 670, 673, 674, 675, 587, 588, 589,
    716, 906, 668, 667, 907, 676, 902, 908, 905, 903, 909, 901, 913, 904, 910, 912, 911, 1017,
    1027, 1022, 1158, 1159, 1160, 1161, 1162, 1163, 1164, 1165, 1244, 1248, 1256, 1252, 672, 664,
    1075, 1079, 1084, 428, 1103, 1107, 1111, 1090, 1094, 1098, 183, 184, 185, 186, 187, 188, 189,
    190, 191, 192, 193, 194, 195, 196, 197, 198, 800, 801, 802, 803, 804, 805, 806, 807, 808, 809,
    810, 811, 812, 813, 814, 815, 265, 702, 703, 704, 705, 707, 708, 989, 990, 709, 711, 706, 710,
    1166, 1167, 1168, 1169, 1170, 1171, 1172, 1173, 308, 369, 367, 371, 372, 368, 365, 366, 981,
    982, 373, 375, 370, 374, 580, 1174, 1175, 1176, 1177, 1178, 1179, 1180, 1181, 1132, 1133, 44,
    50, 45, 46, 47, 48, 49, 247, 248, 449, 450, 111, 112, 320, 321, 529, 1223, 1224, 8, 11, 423, 9,
    10, 1239, 39, 41, 40, 326, 610, 879, 728, 376, 377, 378, 379, 520, 521, 522, 349, 350, 351,
    352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 363, 364, 553, 554, 555, 556, 557, 558,
    559, 560, 561, 562, 563, 564, 565, 566, 567, 568, 1134, 1135, 1136, 1137, 1138, 1139, 1140,
    1141, 1142, 1143, 1144, 1145, 1146, 1147, 1148, 1149, 1182, 1183, 1184, 1185, 1186, 1187, 1188,
    1189, 1190, 1191, 1192, 1193, 1194, 1195, 1196, 1197, 868, 869, 870, 871, 872, 199, 150, 347,
    835, 837, 838, 839, 840, 841, 842, 848, 849, 850, 851, 852, 858, 859, 860, 861, 862, 880, 882,
    938, 1070, 1071, 1072, 1073, 1121, 1, 2, 3, 4, 5, 6, 7, 12, 25, 36, 42, 43, 61, 62, 108, 109,
    110, 113, 114, 115, 116, 117, 118, 138, 149, 217, 218, 219, 220, 221, 222, 236, 237, 242, 243,
    245, 249, 250, 252, 253, 327, 328, 330, 332, 334, 335, 336, 337, 338, 343, 345, 346, 380, 381,
    382, 383, 384, 385, 386, 387, 388, 389, 390, 409, 410, 411, 425, 426, 430, 431, 435, 436, 442,
    443, 444, 445, 451, 454, 458, 459, 523, 527, 528, 530, 531, 532, 533, 536, 577, 578, 581, 582,
    583, 590, 591, 609, 649, 650, 651, 677, 679, 680, 681, 715, 717, 719, 724, 726, 727, 729, 730,
    731, 732, 734, 834, 836, 928, 929, 930, 931, 932, 933, 934, 935, 936, 937, 949, 950, 956, 958,
    965, 967, 995, 996, 997, 998, 999, 1000, 1001, 1002, 1003, 1004, 1005, 1006, 1007, 1008, 1013,
    1014, 1018, 1019, 1020, 1021, 1025, 1031, 1032, 1033, 1068, 1069, 1074, 1078, 1082, 1083, 1087,
    1088, 1089, 1093, 1097, 1101, 1102, 1106, 1110, 1114, 1115, 1116, 1118, 1119, 1120, 1122, 1123,
    1222, 1234, 1240, 1241, 1242, 1246, 1250, 1254, 1258, 1259, 1260, 1261, 1262, 1263, 1264, 1265,
    1268, 1269, 1270, 1272, 1273, 1274, 1275, 1276, 1278, 135, 97, 94, 95, 101, 100, 98, 96, 106,
    107, 102, 99, 103, 104, 105, 280, 281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292,
    293, 294, 295, 296, 297, 298, 299, 300, 303, 304, 301, 305, 302, 400, 401, 402, 403, 404, 405,
    406, 407, 408, 617, 618, 619, 620, 621, 622, 623, 624, 625, 626, 627, 628, 629, 630, 631, 632,
    633, 634, 635, 636, 637, 638, 639, 640, 641, 642, 643, 644, 645, 646, 647, 648, 735, 736, 737,
    738, 739, 740, 741, 742, 743, 744, 745, 746, 747, 748, 749, 750, 751, 939, 940, 941, 942, 943,
    944, 945, 946, 947, 948, 1051, 1052, 1053, 1054, 1055, 1056, 1057, 1058, 1059, 1060, 1061,
    1062, 1063, 1064, 1065, 1066, 1067, 1214, 1215, 1216, 1217, 1218, 1219, 1220, 1221, 119, 120,
    121, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134, 151, 152, 153, 154, 155,
    156, 157, 158, 159, 160, 161, 162, 163, 164, 165, 166, 391, 392, 393, 394, 395, 396, 397, 398,
    399, 437, 438, 439, 440, 608, 537, 538, 539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549,
    550, 551, 552, 752, 753, 754, 755, 756, 757, 758, 759, 760, 761, 762, 763, 764, 765, 766, 767,
    768, 769, 770, 771, 772, 773, 774, 775, 776, 777, 778, 779, 780, 781, 782, 783, 816, 817, 818,
    819, 820, 821, 822, 823, 824, 825, 826, 827, 828, 829, 830, 831, 1124, 1125, 1126, 1127, 1128,
    1129, 1130, 1131, 1198, 1199, 1200, 1201, 1202, 1203, 1204, 1205, 524, 525, 309, 310, 311, 312,
    313, 315, 316, 977, 978, 317, 319, 314, 318, 307, 1028, 333, 695, 697, 698, 692, 693, 694, 979,
    980, 699, 701, 696, 700, 432, 685, 683, 687, 688, 684, 419, 682, 983, 984, 689, 691, 686, 690,
    460, 461, 914, 915, 916, 917, 918, 919, 921, 922, 923, 924, 925, 926, 1016, 1024, 1030, 1245,
    1249, 1253, 1257, 920, 1077, 1081, 1086, 429, 1105, 1109, 1113, 1092, 1096, 1100, 843, 844,
    845, 846, 847, 13, 14, 15, 16, 17, 19, 21, 973, 974, 22, 24, 18, 23, 57, 81, 69, 90, 58, 20,
    70, 91, 51, 75, 71, 84, 55, 79, 67, 88, 53, 77, 65, 86, 54, 78, 66, 87, 52, 76, 64, 85, 59, 82,
    72, 92, 56, 80, 68, 89, 60, 83, 73, 93, 961, 962, 963, 964, 952, 953, 954, 955, 63, 74, 223,
    224, 225, 226, 227, 228, 229, 230, 231, 232, 234, 235, 233, 244, 455, 456, 457, 569, 571, 572,
    985, 986, 573, 575, 570, 574, 268, 448, 420, 421, 433, 534, 652, 584, 585, 586, 718, 892, 893,
    894, 888, 895, 891, 889, 896, 887, 900, 890, 897, 899, 898, 1015, 1026, 1023, 1150, 1151, 1152,
    1153, 1154, 1155, 1156, 1157, 1243, 1247, 1255, 1251, 422, 576, 1076, 1080, 1085, 427, 1104,
    1108, 1112, 1091, 1095, 1099, 167, 168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179,
    180, 181, 182, 784, 785, 786, 787, 788, 789, 790, 791, 792, 793, 794, 795, 796, 797, 798, 799,
    653, 654, 655, 656, 657, 659, 660, 975, 976, 661, 663, 658, 662, 665, 678, 671, 666, 669, 670,
    673, 674, 675, 587, 588, 589, 716, 906, 668, 667, 907, 676, 902, 908, 905, 903, 909, 901, 913,
    904, 910, 912, 911, 1017, 1027, 1022, 1158, 1159, 1160, 1161, 1162, 1163, 1164, 1165, 1244,
    1248, 1256, 1252, 672, 664, 1075, 1079, 1084, 428, 1103, 1107, 1111, 1090, 1094, 1098, 183,
    184, 185, 186, 187, 188, 189, 190, 191, 192, 193, 194, 195, 196, 197, 198, 800, 801, 802, 803,
    804, 805, 806, 807, 808, 809, 810, 811, 812, 813, 814, 815, 265, 702, 703, 704, 705, 707, 708,
    989, 990, 709, 711, 706, 710, 1166, 1167, 1168, 1169, 1170, 1171, 1172, 1173, 308, 369, 367,
    371, 372, 368, 365, 366, 981, 982, 373, 375, 370, 374, 580, 1174, 1175, 1176, 1177, 1178, 1179,
    1180, 1181, 1132, 1133, 44, 50, 45, 46, 47, 48, 49, 247, 248, 449, 450, 111, 112, 320, 321,
    529, 1223, 1224, 8, 11, 423, 9, 10, 1239, 39, 41, 40, 326, 610, 879, 728, 376, 377, 378, 379,
    520, 521, 522, 349, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 363, 364,
    553, 554, 555, 556, 557, 558, 559, 560, 561, 562, 563, 564, 565, 566, 567, 568, 1134, 1135,
    1136, 1137, 1138, 1139, 1140, 1141, 1142, 1143, 1144, 1145, 1146, 1147, 1148, 1149, 1182, 1183,
    1184, 1185, 1186, 1187, 1188, 1189, 1190, 1191, 1192, 1193, 1194, 1195, 1196, 1197, 868, 869,
    870, 871, 872, 199, 150, 347, 835, 837, 838, 839, 840, 841, 842, 848, 849, 850, 851, 852, 858,
    859, 860, 861, 862, 880, 882, 938, 1070, 1071, 1072, 1073, 1121, 1, 2, 3, 4, 5, 6, 7, 12, 25,
    36, 42, 43, 61, 62, 108, 109, 110, 113, 114, 115, 116, 117, 118, 138, 149, 217, 218, 219, 220,
    221, 222, 236, 237, 242, 243, 245, 249, 250, 252, 253, 327, 328, 330, 332, 334, 335, 336, 337,
    338, 343, 345, 346, 380, 381, 382, 383, 384, 385, 386, 387, 388, 389, 390, 409, 410, 411, 425,
    426, 430, 431, 435, 436, 442, 443, 444, 445, 451, 454, 458, 459, 523, 527, 528, 530, 531, 532,
    533, 536, 577, 578, 581, 582, 583, 590, 591, 609, 649, 650, 651, 677, 679, 680, 681, 715, 717,
    719, 724, 726, 727, 729, 730, 731, 732, 734, 834, 836, 928, 929, 930, 931, 932, 933, 934, 935,
    936, 937, 949, 950, 956, 958, 965, 967, 995, 996, 997, 998, 999, 1000, 1001, 1002, 1003, 1004,
    1005, 1006, 1007, 1008, 1013, 1014, 1018, 1019, 1020, 1021, 1025, 1031, 1032, 1033, 1068, 1069,
    1074, 1078, 1082, 1083, 1087, 1088, 1089, 1093, 1097, 1101, 1102, 1106, 1110, 1114, 1115, 1116,
    1118, 1119, 1120, 1122, 1123, 1222, 1234, 1240, 1241, 1242, 1246, 1250, 1254, 1258, 1259, 1260,
    1261, 1262, 1263, 1264, 1265, 1268, 1269, 1270, 1272, 1273, 1274, 1275, 1276, 1278, 135, 97,
    94, 95, 101, 100, 98, 96, 106, 107, 102, 99, 103, 104, 105, 254, 255, 256, 257, 259, 260, 261,
    991, 992, 262, 263, 264, 258, 269, 270, 271, 272, 274, 275, 276, 993, 994, 277, 279, 273, 278,
    280, 281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292, 293, 294, 295, 296, 297, 298,
    299, 300, 303, 304, 301, 305, 302, 400, 401, 402, 403, 404, 405, 406, 407, 408, 617, 618, 619,
    620, 621, 622, 623, 624, 625, 626, 627, 628, 629, 630, 631, 632, 633, 634, 635, 636, 637, 638,
    639, 640, 641, 642, 643, 644, 645, 646, 647, 648, 735, 736, 737, 738, 739, 740, 741, 742, 743,
    744, 745, 746, 747, 748, 749, 750, 751, 939, 940, 941, 942, 943, 944, 945, 946, 947, 948, 1051,
    1052, 1053, 1054, 1055, 1056, 1057, 1058, 1059, 1060, 1061, 1062, 1063, 1064, 1065, 1066, 1067,
    1214, 1215, 1216, 1217, 1218, 1219, 1220, 1221, 119, 120, 121, 122, 123, 124, 125, 126, 127,
    128, 129, 130, 131, 132, 133, 134, 151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161, 162,
    163, 164, 165, 166, 391, 392, 393, 394, 395, 396, 397, 398, 399, 437, 438, 439, 440, 608, 537,
    538, 539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550, 551, 552, 752, 753, 754, 755,
    756, 757, 758, 759, 760, 761, 762, 763, 764, 765, 766, 767, 768, 769, 770, 771, 772, 773, 774,
    775, 776, 777, 778, 779, 780, 781, 782, 783, 816, 817, 818, 819, 820, 821, 822, 823, 824, 825,
    826, 827, 828, 829, 830, 831, 1124, 1125, 1126, 1127, 1128, 1129, 1130, 1131, 1198, 1199, 1200,
    1201, 1202, 1203, 1204, 1205, 524, 525, 309, 310, 311, 312, 313, 315, 316, 977, 978, 317, 319,
    314, 318, 307, 1028, 333, 695, 697, 698, 692, 693, 694, 979, 980, 699, 701, 696, 700, 432, 685,
    683, 687, 688, 684, 419, 682, 983, 984, 689, 691, 686, 690, 460, 461, 914, 915, 916, 917, 918,
    919, 921, 922, 923, 924, 925, 926, 1016, 1024, 1030, 1245, 1249, 1253, 1257, 920, 1077, 1081,
    1086, 429, 1105, 1109, 1113, 1092, 1096, 1100, 843, 844, 845, 846, 847, 13, 14, 15, 16, 17, 19,
    21, 973, 974, 22, 24, 18, 23, 57, 81, 69, 90, 58, 20, 70, 91, 51, 75, 71, 84, 55, 79, 67, 88,
    53, 77, 65, 86, 54, 78, 66, 87, 52, 76, 64, 85, 59, 82, 72, 92, 56, 80, 68, 89, 60, 83, 73, 93,
    961, 962, 963, 964, 952, 953, 954, 955, 63, 74, 223, 224, 225, 226, 227, 228, 229, 230, 231,
    232, 234, 235, 233, 244, 455, 456, 457, 569, 571, 572, 985, 986, 573, 575, 570, 574, 268, 448,
    420, 421, 433, 534, 652, 584, 585, 586, 718, 892, 893, 894, 888, 895, 891, 889, 896, 887, 900,
    890, 897, 899, 898, 1015, 1026, 1023, 1150, 1151, 1152, 1153, 1154, 1155, 1156, 1157, 1243,
    1247, 1255, 1251, 422, 576, 1076, 1080, 1085, 427, 1104, 1108, 1112, 1091, 1095, 1099, 167,
    168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180, 181, 182, 784, 785, 786, 787,
    788, 789, 790, 791, 792, 793, 794, 795, 796, 797, 798, 799, 653, 654, 655, 656, 657, 659, 660,
    975, 976, 661, 663, 658, 662, 665, 678, 671, 666, 669, 670, 673, 674, 675, 587, 588, 589, 716,
    906, 668, 667, 907, 676, 902, 908, 905, 903, 909, 901, 913, 904, 910, 912, 911, 1017, 1027,
    1022, 1158, 1159, 1160, 1161, 1162, 1163, 1164, 1165, 1244, 1248, 1256, 1252, 672, 664, 1075,
    1079, 1084, 428, 1103, 1107, 1111, 1090, 1094, 1098, 183, 184, 185, 186, 187, 188, 189, 190,
    191, 192, 193, 194, 195, 196, 197, 198, 800, 801, 802, 803, 804, 805, 806, 807, 808, 809, 810,
    811, 812, 813, 814, 815, 265, 702, 703, 704, 705, 707, 708, 989, 990, 709, 711, 706, 710, 1166,
    1167, 1168, 1169, 1170, 1171, 1172, 1173, 308, 369, 367, 371, 372, 368, 365, 366, 981, 982,
    373, 375, 370, 374, 580, 1174, 1175, 1176, 1177, 1178, 1179, 1180, 1181, 1132, 1133, 44, 50,
    45, 46, 47, 48, 49, 247, 248, 449, 450, 111, 112, 320, 321, 529, 1223, 1224, 8, 11, 423, 9, 10,
    1239, 39, 41, 40, 326, 610, 879, 728, 376, 377, 378, 379, 520, 521, 522, 349, 350, 351, 352,
    353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 363, 364, 553, 554, 555, 556, 557, 558, 559,
    560, 561, 562, 563, 564, 565, 566, 567, 568, 1134, 1135, 1136, 1137, 1138, 1139, 1140, 1141,
    1142, 1143, 1144, 1145, 1146, 1147, 1148, 1149, 1182, 1183, 1184, 1185, 1186, 1187, 1188, 1189,
    1190, 1191, 1192, 1193, 1194, 1195, 1196, 1197, 868, 869, 870, 871, 872, 199, 150, 347, 835,
    837, 838, 839, 840, 841, 842, 848, 849, 850, 851, 852, 858, 859, 860, 861, 862, 880, 882, 938,
    1070, 1071, 1072, 1073, 1121, 1, 2, 3, 4, 5, 6, 7, 12, 25, 36, 42, 43, 61, 62, 108, 109, 110,
    113, 114, 115, 116, 117, 118, 138, 149, 217, 218, 219, 220, 221, 222, 236, 237, 242, 243, 245,
    249, 250, 252, 253, 327, 328, 330, 332, 334, 335, 336, 337, 338, 343, 345, 346, 380, 381, 382,
    383, 384, 385, 386, 387, 388, 389, 390, 409, 410, 411, 425, 426, 430, 431, 435, 436, 442, 443,
    444, 445, 451, 454, 458, 459, 523, 527, 528, 530, 531, 532, 533, 536, 577, 578, 581, 582, 583,
    590, 591, 609, 649, 650, 651, 677, 679, 680, 681, 715, 717, 719, 724, 726, 727, 729, 730, 731,
    732, 734, 834, 836, 928, 929, 930, 931, 932, 933, 934, 935, 936, 937, 949, 950, 956, 958, 965,
    967, 995, 996, 997, 998, 999, 1000, 1001, 1002, 1003, 1004, 1005, 1006, 1007, 1008, 1013, 1014,
    1018, 1019, 1020, 1021, 1025, 1031, 1032, 1033, 1068, 1069, 1074, 1078, 1082, 1083, 1087, 1088,
    1089, 1093, 1097, 1101, 1102, 1106, 1110, 1114, 1115, 1116, 1118, 1119, 1120, 1122, 1123, 1222,
    1234, 1240, 1241, 1242, 1246, 1250, 1254, 1258, 1259, 1260, 1261, 1262, 1263, 1264, 1265, 1268,
    1269, 1270, 1272, 1273, 1274, 1275, 1276, 1278, 135, 97, 94, 95, 101, 100, 98, 96, 106, 107,
    102, 99, 103, 104, 105, 280, 281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292, 293,
    294, 295, 296, 297, 298, 299, 300, 303, 304, 301, 305, 302, 400, 401, 402, 403, 404, 405, 406,
    407, 408, 617, 618, 619, 620, 621, 622, 623, 624, 625, 626, 627, 628, 629, 630, 631, 632, 633,
    634, 635, 636, 637, 638, 639, 640, 641, 642, 643, 644, 645, 646, 647, 648, 735, 736, 737, 738,
    739, 740, 741, 742, 743, 744, 745, 746, 747, 748, 749, 750, 751, 939, 940, 941, 942, 943, 944,
    945, 946, 947, 948, 1051, 1052, 1053, 1054, 1055, 1056, 1057, 1058, 1059, 1060, 1061, 1062,
    1063, 1064, 1065, 1066, 1067, 1214, 1215, 1216, 1217, 1218, 1219, 1220, 1221, 119, 120, 121,
    122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134, 151, 152, 153, 154, 155, 156,
    157, 158, 159, 160, 161, 162, 163, 164, 165, 166, 391, 392, 393, 394, 395, 396, 397, 398, 399,
    437, 438, 439, 440, 608, 537, 538, 539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550,
    551, 552, 752, 753, 754, 755, 756, 757, 758, 759, 760, 761, 762, 763, 764, 765, 766, 767, 768,
    769, 770, 771, 772, 773, 774, 775, 776, 777, 778, 779, 780, 781, 782, 783, 816, 817, 818, 819,
    820, 821, 822, 823, 824, 825, 826, 827, 828, 829, 830, 831, 1124, 1125, 1126, 1127, 1128, 1129,
    1130, 1131, 1198, 1199, 1200, 1201, 1202, 1203, 1204, 1205, 524, 525, 309, 310, 311, 312, 313,
    315, 316, 977, 978, 317, 319, 314, 318, 307, 1028, 333, 695, 697, 698, 692, 693, 694, 979, 980,
    699, 701, 696, 700, 432, 685, 683, 687, 688, 684, 419, 682, 983, 984, 689, 691, 686, 690, 460,
    461, 914, 915, 916, 917, 918, 919, 921, 922, 923, 924, 925, 926, 1016, 1024, 1030, 1245, 1249,
    1253, 1257, 920, 1077, 1081, 1086, 429, 1105, 1109, 1113, 1092, 1096, 1100, 843, 844, 845, 846,
    847, 13, 14, 15, 16, 17, 19, 21, 973, 974, 22, 24, 18, 23, 57, 81, 69, 90, 58, 20, 70, 91, 51,
    75, 71, 84, 55, 79, 67, 88, 53, 77, 65, 86, 54, 78, 66, 87, 52, 76, 64, 85, 59, 82, 72, 92, 56,
    80, 68, 89, 60, 83, 73, 93, 961, 962, 963, 964, 952, 953, 954, 955, 63, 74, 223, 224, 225, 226,
    227, 228, 229, 230, 231, 232, 234, 235, 233, 244, 455, 456, 457, 569, 571, 572, 985, 986, 573,
    575, 570, 574, 268, 448, 420, 421, 433, 534, 652, 584, 585, 586, 718, 892, 893, 894, 888, 895,
    891, 889, 896, 887, 900, 890, 897, 899, 898, 1015, 1026, 1023, 1150, 1151, 1152, 1153, 1154,
    1155, 1156, 1157, 1243, 1247, 1255, 1251, 422, 576, 1076, 1080, 1085, 427, 1104, 1108, 1112,
    1091, 1095, 1099, 167, 168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180, 181,
    182, 784, 785, 786, 787, 788, 789, 790, 791, 792, 793, 794, 795, 796, 797, 798, 799, 653, 654,
    655, 656, 657, 659, 660, 975, 976, 661, 663, 658, 662, 665, 678, 671, 666, 669, 670, 673, 674,
    675, 587, 588, 589, 716, 906, 668, 667, 907, 676, 902, 908, 905, 903, 909, 901, 913, 904, 910,
    912, 911, 1017, 1027, 1022, 1158, 1159, 1160, 1161, 1162, 1163, 1164, 1165, 1244, 1248, 1256,
    1252, 672, 664, 1075, 1079, 1084, 428, 1103, 1107, 1111, 1090, 1094, 1098, 183, 184, 185, 186,
    187, 188, 189, 190, 191, 192, 193, 194, 195, 196, 197, 198, 800, 801, 802, 803, 804, 805, 806,
    807, 808, 809, 810, 811, 812, 813, 814, 815, 265, 702, 703, 704, 705, 707, 708, 989, 990, 709,
    711, 706, 710, 1166, 1167, 1168, 1169, 1170, 1171, 1172, 1173, 308, 369, 367, 371, 372, 368,
    365, 366, 981, 982, 373, 375, 370, 374, 580, 1174, 1175, 1176, 1177, 1178, 1179, 1180, 1181,
    1132, 1133, 44, 50, 45, 46, 47, 48, 49, 247, 248, 449, 450, 111, 112, 320, 321, 529, 1223,
    1224, 8, 11, 423, 9, 10, 1239, 39, 41, 40, 326, 610, 879, 728, 376, 377, 378, 379, 520, 521,
    522, 349, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 363, 364, 553, 554,
    555, 556, 557, 558, 559, 560, 561, 562, 563, 564, 565, 566, 567, 568, 1134, 1135, 1136, 1137,
    1138, 1139, 1140, 1141, 1142, 1143, 1144, 1145, 1146, 1147, 1148, 1149, 1182, 1183, 1184, 1185,
    1186, 1187, 1188, 1189, 1190, 1191, 1192, 1193, 1194, 1195, 1196, 1197, 868, 869, 870, 871,
    872, 199, 150, 347, 835, 837, 838, 839, 840, 841, 842, 848, 849, 850, 851, 852, 858, 859, 860,
    861, 862, 880, 882, 938, 1070, 1071, 1072, 1073, 1121, 1, 2, 3, 4, 5, 6, 7, 12, 25, 36, 42, 43,
    61, 62, 108, 109, 110, 113, 114, 115, 116, 117, 118, 138, 149, 217, 218, 219, 220, 221, 222,
    236, 237, 242, 243, 245, 249, 250, 252, 253, 327, 328, 330, 332, 334, 335, 336, 337, 338, 343,
    345, 346, 380, 381, 382, 383, 384, 385, 386, 387, 388, 389, 390, 409, 410, 411, 425, 426, 430,
    431, 435, 436, 442, 443, 444, 445, 451, 454, 458, 459, 523, 527, 528, 530, 531, 532, 533, 536,
    577, 578, 581, 582, 583, 590, 591, 609, 649, 650, 651, 677, 679, 680, 681, 715, 717, 719, 724,
    726, 727, 729, 730, 731, 732, 734, 834, 836, 928, 929, 930, 931, 932, 933, 934, 935, 936, 937,
    949, 950, 956, 958, 965, 967, 995, 996, 997, 998, 999, 1000, 1001, 1002, 1003, 1004, 1005,
    1006, 1007, 1008, 1013, 1014, 1018, 1019, 1020, 1021, 1025, 1031, 1032, 1033, 1068, 1069, 1074,
    1078, 1082, 1083, 1087, 1088, 1089, 1093, 1097, 1101, 1102, 1106, 1110, 1114, 1115, 1116, 1118,
    1119, 1120, 1122, 1123, 1222, 1234, 1240, 1241, 1242, 1246, 1250, 1254, 1258, 1259, 1260, 1261,
    1262, 1263, 1264, 1265, 1268, 1269, 1270, 1272, 1273, 1274, 1275, 1276, 1278, 135, 97, 94, 95,
    101, 100, 98, 96, 106, 107, 102, 99, 103, 104, 105, 280, 281, 282, 283, 284, 285, 286, 287,
    288, 289, 290, 291, 292, 293, 294, 295, 296, 297, 298, 299, 300, 303, 304, 301, 305, 302, 400,
    401, 402, 403, 404, 405, 406, 407, 408, 617, 618, 619, 620, 621, 622, 623, 624, 625, 626, 627,
    628, 629, 630, 631, 632, 633, 634, 635, 636, 637, 638, 639, 640, 641, 642, 643, 644, 645, 646,
    647, 648, 735, 736, 737, 738, 739, 740, 741, 742, 743, 744, 745, 746, 747, 748, 749, 750, 751,
    939, 940, 941, 942, 943, 944, 945, 946, 947, 948, 1051, 1052, 1053, 1054, 1055, 1056, 1057,
    1058, 1059, 1060, 1061, 1062, 1063, 1064, 1065, 1066, 1067, 1214, 1215, 1216, 1217, 1218, 1219,
    1220, 1221, 119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134,
    151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161, 162, 163, 164, 165, 166, 391, 392, 393,
    394, 395, 396, 397, 398, 399, 437, 438, 439, 440, 608, 537, 538, 539, 540, 541, 542, 543, 544,
    545, 546, 547, 548, 549, 550, 551, 552, 752, 753, 754, 755, 756, 757, 758, 759, 760, 761, 762,
    763, 764, 765, 766, 767, 768, 769, 770, 771, 772, 773, 774, 775, 776, 777, 778, 779, 780, 781,
    782, 783, 816, 817, 818, 819, 820, 821, 822, 823, 824, 825, 826, 827, 828, 829, 830, 831, 1124,
    1125, 1126, 1127, 1128, 1129, 1130, 1131, 1198, 1199, 1200, 1201, 1202, 1203, 1204, 1205, 524,
    525, 309, 310, 311, 312, 313, 315, 316, 977, 978, 317, 319, 314, 318, 307, 1028, 333, 695, 697,
    698, 692, 693, 694, 979, 980, 699, 701, 696, 700, 432, 685, 683, 687, 688, 684, 419, 682, 983,
    984, 689, 691, 686, 690, 460, 461, 914, 915, 916, 917, 918, 919, 921, 922, 923, 924, 925, 926,
    1016, 1024, 1030, 1245, 1249, 1253, 1257, 920, 1077, 1081, 1086, 429, 1105, 1109, 1113, 1092,
    1096, 1100, 843, 844, 845, 846, 847, 13, 14, 15, 16, 17, 19, 21, 973, 974, 22, 24, 18, 23, 57,
    81, 69, 90, 58, 20, 70, 91, 51, 75, 71, 84, 55, 79, 67, 88, 53, 77, 65, 86, 54, 78, 66, 87, 52,
    76, 64, 85, 59, 82, 72, 92, 56, 80, 68, 89, 60, 83, 73, 93, 961, 962, 963, 964, 952, 953, 954,
    955, 63, 74, 223, 224, 225, 226, 227, 228, 229, 230, 231, 232, 234, 235, 233, 244, 455, 456,
    457, 569, 571, 572, 985, 986, 573, 575, 570, 574, 268, 448, 420, 421, 433, 534, 652, 584, 585,
    586, 718, 892, 893, 894, 888, 895, 891, 889, 896, 887, 900, 890, 897, 899, 898, 1015, 1026,
    1023, 1150, 1151, 1152, 1153, 1154, 1155, 1156, 1157, 1243, 1247, 1255, 1251, 422, 576, 1076,
    1080, 1085, 427, 1104, 1108, 1112, 1091, 1095, 1099, 167, 168, 169, 170, 171, 172, 173, 174,
    175, 176, 177, 178, 179, 180, 181, 182, 784, 785, 786, 787, 788, 789, 790, 791, 792, 793, 794,
    795, 796, 797, 798, 799, 653, 654, 655, 656, 657, 659, 660, 975, 976, 661, 663, 658, 662, 665,
    678, 671, 666, 669, 670, 673, 674, 675, 587, 588, 589, 716, 906, 668, 667, 907, 676, 902, 908,
    905, 903, 909, 901, 913, 904, 910, 912, 911, 1017, 1027, 1022, 1158, 1159, 1160, 1161, 1162,
    1163, 1164, 1165, 1244, 1248, 1256, 1252, 672, 664, 1075, 1079, 1084, 428, 1103, 1107, 1111,
    1090, 1094, 1098, 183, 184, 185, 186, 187, 188, 189, 190, 191, 192, 193, 194, 195, 196, 197,
    198, 800, 801, 802, 803, 804, 805, 806, 807, 808, 809, 810, 811, 812, 813, 814, 815, 265, 702,
    703, 704, 705, 707, 708, 989, 990, 709, 711, 706, 710, 1166, 1167, 1168, 1169, 1170, 1171,
    1172, 1173, 308, 369, 367, 371, 372, 368, 365, 366, 981, 982, 373, 375, 370, 374, 580, 1174,
    1175, 1176, 1177, 1178, 1179, 1180, 1181, 1132, 1133, 44, 50, 45, 46, 47, 48, 49, 247, 248,
    449, 450, 111, 112, 320, 321, 529, 1223, 1224, 8, 11, 423, 9, 10, 1239, 39, 41, 40, 326, 610,
    879, 728, 376, 377, 378, 379, 520, 521, 522, 349, 350, 351, 352, 353, 354, 355, 356, 357, 358,
    359, 360, 361, 362, 363, 364, 553, 554, 555, 556, 557, 558, 559, 560, 561, 562, 563, 564, 565,
    566, 567, 568, 1134, 1135, 1136, 1137, 1138, 1139, 1140, 1141, 1142, 1143, 1144, 1145, 1146,
    1147, 1148, 1149, 1182, 1183, 1184, 1185, 1186, 1187, 1188, 1189, 1190, 1191, 1192, 1193, 1194,
    1195, 1196, 1197, 868, 869, 870, 871, 872, 199, 150, 347, 835, 837, 838, 839, 840, 841, 842,
    848, 849, 850, 851, 852, 858, 859, 860, 861, 862, 880, 882, 938, 1070, 1071, 1072, 1073, 1121,
    1, 2, 3, 4, 5, 6, 7, 12, 25, 36, 42, 43, 61, 62, 108, 109, 110, 113, 114, 115, 116, 117, 118,
    138, 149, 217, 218, 219, 220, 221, 222, 236, 237, 242, 243, 245, 249, 250, 252, 253, 327, 328,
    330, 332, 334, 335, 336, 337, 338, 343, 345, 346, 380, 381, 382, 383, 384, 385, 386, 387, 388,
    389, 390, 409, 410, 411, 425, 426, 430, 431, 435, 436, 442, 443, 444, 445, 451, 454, 458, 459,
    523, 527, 528, 530, 531, 532, 533, 536, 577, 578, 581, 582, 583, 590, 591, 609, 649, 650, 651,
    677, 679, 680, 681, 715, 717, 719, 724, 726, 727, 729, 730, 731, 732, 734, 834, 836, 928, 929,
    930, 931, 932, 933, 934, 935, 936, 937, 949, 950, 956, 958, 965, 967, 995, 996, 997, 998, 999,
    1000, 1001, 1002, 1003, 1004, 1005, 1006, 1007, 1008, 1013, 1014, 1018, 1019, 1020, 1021, 1025,
    1031, 1032, 1033, 1068, 1069, 1074, 1078, 1082, 1083, 1087, 1088, 1089, 1093, 1097, 1101, 1102,
    1106, 1110, 1114, 1115, 1116, 1118, 1119, 1120, 1122, 1123, 1222, 1234, 1240, 1241, 1242, 1246,
    1250, 1254, 1258, 1259, 1260, 1261, 1262, 1263, 1264, 1265, 1268, 1269, 1270, 1272, 1273, 1274,
    1275, 1276, 1278, 135, 97, 94, 95, 101, 100, 98, 96, 106, 107, 102, 99, 103, 104, 105, 280,
    281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292, 293, 294, 295, 296, 297, 298, 299,
    300, 303, 304, 301, 305, 302, 400, 401, 402, 403, 404, 405, 406, 407, 408, 617, 618, 619, 620,
    621, 622, 623, 624, 625, 626, 627, 628, 629, 630, 631, 632, 633, 634, 635, 636, 637, 638, 639,
    640, 641, 642, 643, 644, 645, 646, 647, 648, 735, 736, 737, 738, 739, 740, 741, 742, 743, 744,
    745, 746, 747, 748, 749, 750, 751, 939, 940, 941, 942, 943, 944, 945, 946, 947, 948, 1051,
    1052, 1053, 1054, 1055, 1056, 1057, 1058, 1059, 1060, 1061, 1062, 1063, 1064, 1065, 1066, 1067,
    1214, 1215, 1216, 1217, 1218, 1219, 1220, 1221, 119, 120, 121, 122, 123, 124, 125, 126, 127,
    128, 129, 130, 131, 132, 133, 134, 151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161, 162,
    163, 164, 165, 166, 391, 392, 393, 394, 395, 396, 397, 398, 399, 437, 438, 439, 440, 608, 537,
    538, 539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550, 551, 552, 752, 753, 754, 755,
    756, 757, 758, 759, 760, 761, 762, 763, 764, 765, 766, 767, 768, 769, 770, 771, 772, 773, 774,
    775, 776, 777, 778, 779, 780, 781, 782, 783, 816, 817, 818, 819, 820, 821, 822, 823, 824, 825,
    826, 827, 828, 829, 830, 831, 1124, 1125, 1126, 1127, 1128, 1129, 1130, 1131, 1198, 1199, 1200,
    1201, 1202, 1203, 1204, 1205, 524, 525, 309, 310, 311, 312, 313, 315, 316, 977, 978, 317, 319,
    314, 318, 307, 1028, 333, 695, 697, 698, 692, 693, 694, 979, 980, 699, 701, 696, 700, 432, 685,
    683, 687, 688, 684, 419, 682, 983, 984, 689, 691, 686, 690, 460, 461, 914, 915, 916, 917, 918,
    919, 921, 922, 923, 924, 925, 926, 1016, 1024, 1030, 1245, 1249, 1253, 1257, 920, 1077, 1081,
    1086, 429, 1105, 1109, 1113, 1092, 1096, 1100, 843, 844, 845, 846, 847, 13, 14, 15, 16, 17, 19,
    21, 973, 974, 22, 24, 18, 23, 57, 81, 69, 90, 58, 20, 70, 91, 51, 75, 71, 84, 55, 79, 67, 88,
    53, 77, 65, 86, 54, 78, 66, 87, 52, 76, 64, 85, 59, 82, 72, 92, 56, 80, 68, 89, 60, 83, 73, 93,
    961, 962, 963, 964, 952, 953, 954, 955, 63, 74, 223, 224, 225, 226, 227, 228, 229, 230, 231,
    232, 234, 235, 233, 244, 455, 456, 457, 569, 571, 572, 985, 986, 573, 575, 570, 574, 268, 448,
    420, 421, 433, 534, 652, 584, 585, 586, 718, 892, 893, 894, 888, 895, 891, 889, 896, 887, 900,
    890, 897, 899, 898, 1015, 1026, 1023, 1150, 1151, 1152, 1153, 1154, 1155, 1156, 1157, 1243,
    1247, 1255, 1251, 422, 576, 1076, 1080, 1085, 427, 1104, 1108, 1112, 1091, 1095, 1099, 167,
    168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180, 181, 182, 784, 785, 786, 787,
    788, 789, 790, 791, 792, 793, 794, 795, 796, 797, 798, 799, 653, 654, 655, 656, 657, 659, 660,
    975, 976, 661, 663, 658, 662, 665, 678, 671, 666, 669, 670, 673, 674, 675, 587, 588, 589, 716,
    906, 668, 667, 907, 676, 902, 908, 905, 903, 909, 901, 913, 904, 910, 912, 911, 1017, 1027,
    1022, 1158, 1159, 1160, 1161, 1162, 1163, 1164, 1165, 1244, 1248, 1256, 1252, 672, 664, 1075,
    1079, 1084, 428, 1103, 1107, 1111, 1090, 1094, 1098, 183, 184, 185, 186, 187, 188, 189, 190,
    191, 192, 193, 194, 195, 196, 197, 198, 800, 801, 802, 803, 804, 805, 806, 807, 808, 809, 810,
    811, 812, 813, 814, 815, 265, 702, 703, 704, 705, 707, 708, 989, 990, 709, 711, 706, 710, 1166,
    1167, 1168, 1169, 1170, 1171, 1172, 1173, 308, 369, 367, 371, 372, 368, 365, 366, 981, 982,
    373, 375, 370, 374, 580, 1174, 1175, 1176, 1177, 1178, 1179, 1180, 1181, 1132, 1133, 44, 50,
    45, 46, 47, 48, 49, 247, 248, 449, 450, 111, 112, 320, 321, 529, 1223, 1224, 8, 11, 423, 9, 10,
    1239, 39, 41, 40, 326, 610, 879, 728, 376, 377, 378, 379, 520, 521, 522, 349, 350, 351, 352,
    353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 363, 364, 553, 554, 555, 556, 557, 558, 559,
    560, 561, 562, 563, 564, 565, 566, 567, 568, 1134, 1135, 1136, 1137, 1138, 1139, 1140, 1141,
    1142, 1143, 1144, 1145, 1146, 1147, 1148, 1149, 1182, 1183, 1184, 1185, 1186, 1187, 1188, 1189,
    1190, 1191, 1192, 1193, 1194, 1195, 1196, 1197, 868, 869, 870, 871, 872, 199, 150, 347, 835,
    837, 838, 839, 840, 841, 842, 848, 849, 850, 851, 852, 858, 859, 860, 861, 862, 880, 882, 938,
    1070, 1071, 1072, 1073, 1121, 1, 2, 3, 4, 5, 6, 7, 12, 25, 36, 42, 43, 61, 62, 108, 109, 110,
    113, 114, 115, 116, 117, 118, 138, 149, 217, 218, 219, 220, 221, 222, 236, 237, 242, 243, 245,
    249, 250, 252, 253, 327, 328, 330, 332, 334, 335, 336, 337, 338, 343, 345, 346, 380, 381, 382,
    383, 384, 385, 386, 387, 388, 389, 390, 409, 410, 411, 425, 426, 430, 431, 435, 436, 442, 443,
    444, 445, 451, 454, 458, 459, 523, 527, 528, 530, 531, 532, 533, 536, 577, 578, 581, 582, 583,
    590, 591, 609, 649, 650, 651, 677, 679, 680, 681, 715, 717, 719, 724, 726, 727, 729, 730, 731,
    732, 734, 834, 836, 928, 929, 930, 931, 932, 933, 934, 935, 936, 937, 949, 950, 956, 958, 965,
    967, 995, 996, 997, 998, 999, 1000, 1001, 1002, 1003, 1004, 1005, 1006, 1007, 1008, 1013, 1014,
    1018, 1019, 1020, 1021, 1025, 1031, 1032, 1033, 1068, 1069, 1074, 1078, 1082, 1083, 1087, 1088,
    1089, 1093, 1097, 1101, 1102, 1106, 1110, 1114, 1115, 1116, 1118, 1119, 1120, 1122, 1123, 1222,
    1234, 1240, 1241, 1242, 1246, 1250, 1254, 1258, 1259, 1260, 1261, 1262, 1263, 1264, 1265, 1268,
    1269, 1270, 1272, 1273, 1274, 1275, 1276, 1278, 135, 280, 281, 282, 283, 284, 285, 286, 287,
    288, 289, 290, 291, 292, 293, 294, 295, 296, 297, 298, 299, 300, 303, 304, 301, 305, 302, 400,
    401, 402, 403, 404, 405, 406, 407, 408, 617, 618, 619, 620, 621, 622, 623, 624, 625, 626, 627,
    628, 629, 630, 631, 632, 633, 634, 635, 636, 637, 638, 639, 640, 641, 642, 643, 644, 645, 646,
    647, 648, 735, 736, 737, 738, 739, 740, 741, 742, 743, 744, 745, 746, 747, 748, 749, 750, 751,
    939, 940, 941, 942, 943, 944, 945, 946, 947, 948, 1051, 1052, 1053, 1054, 1055, 1056, 1057,
    1058, 1059, 1060, 1061, 1062, 1063, 1064, 1065, 1066, 1067, 1214, 1215, 1216, 1217, 1218, 1219,
    1220, 1221, 119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134,
    151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161, 162, 163, 164, 165, 166, 391, 392, 393,
    394, 395, 396, 397, 398, 399, 437, 438, 439, 440, 608, 537, 538, 539, 540, 541, 542, 543, 544,
    545, 546, 547, 548, 549, 550, 551, 552, 752, 753, 754, 755, 756, 757, 758, 759, 760, 761, 762,
    763, 764, 765, 766, 767, 768, 769, 770, 771, 772, 773, 774, 775, 776, 777, 778, 779, 780, 781,
    782, 783, 816, 817, 818, 819, 820, 821, 822, 823, 824, 825, 826, 827, 828, 829, 830, 831, 1124,
    1125, 1126, 1127, 1128, 1129, 1130, 1131, 1198, 1199, 1200, 1201, 1202, 1203, 1204, 1205, 524,
    525, 309, 310, 311, 312, 313, 315, 316, 977, 978, 317, 319, 314, 318, 307, 1028, 333, 695, 697,
    698, 692, 693, 694, 979, 980, 699, 701, 696, 700, 432, 685, 683, 687, 688, 684, 419, 682, 983,
    984, 689, 691, 686, 690, 460, 461, 914, 915, 916, 917, 918, 919, 921, 922, 923, 924, 925, 926,
    1016, 1024, 1030, 1245, 1249, 1253, 1257, 920, 1077, 1081, 1086, 429, 1105, 1109, 1113, 1092,
    1096, 1100, 843, 844, 845, 846, 847, 13, 14, 15, 16, 17, 19, 21, 973, 974, 22, 24, 18, 23, 57,
    81, 69, 90, 58, 20, 70, 91, 51, 75, 71, 84, 55, 79, 67, 88, 53, 77, 65, 86, 54, 78, 66, 87, 52,
    76, 64, 85, 59, 82, 72, 92, 56, 80, 68, 89, 60, 83, 73, 93, 961, 962, 963, 964, 952, 953, 954,
    955, 63, 74, 223, 224, 225, 226, 227, 228, 229, 230, 231, 232, 234, 235, 233, 244, 455, 456,
    457, 569, 571, 572, 985, 986, 573, 575, 570, 574, 268, 448, 420, 421, 433, 534, 652, 584, 585,
    586, 718, 892, 893, 894, 888, 895, 891, 889, 896, 887, 900, 890, 897, 899, 898, 1015, 1026,
    1023, 1150, 1151, 1152, 1153, 1154, 1155, 1156, 1157, 1243, 1247, 1255, 1251, 422, 576, 1076,
    1080, 1085, 427, 1104, 1108, 1112, 1091, 1095, 1099, 167, 168, 169, 170, 171, 172, 173, 174,
    175, 176, 177, 178, 179, 180, 181, 182, 784, 785, 786, 787, 788, 789, 790, 791, 792, 793, 794,
    795, 796, 797, 798, 799, 653, 654, 655, 656, 657, 659, 660, 975, 976, 661, 663, 658, 662, 665,
    678, 671, 666, 669, 670, 673, 674, 675, 587, 588, 589, 716, 906, 668, 667, 907, 676, 902, 908,
    905, 903, 909, 901, 913, 904, 910, 912, 911, 1017, 1027, 1022, 1158, 1159, 1160, 1161, 1162,
    1163, 1164, 1165, 1244, 1248, 1256, 1252, 672, 664, 1075, 1079, 1084, 428, 1103, 1107, 1111,
    1090, 1094, 1098, 183, 184, 185, 186, 187, 188, 189, 190, 191, 192, 193, 194, 195, 196, 197,
    198, 800, 801, 802, 803, 804, 805, 806, 807, 808, 809, 810, 811, 812, 813, 814, 815, 265, 702,
    703, 704, 705, 707, 708, 989, 990, 709, 711, 706, 710, 1166, 1167, 1168, 1169, 1170, 1171,
    1172, 1173, 308, 369, 367, 371, 372, 368, 365, 366, 981, 982, 373, 375, 370, 374, 580, 1174,
    1175, 1176, 1177, 1178, 1179, 1180, 1181, 1132, 1133, 44, 50, 45, 46, 47, 48, 49, 247, 248,
    449, 450, 111, 112, 320, 321, 529, 1223, 1224, 8, 11, 423, 9, 10, 1239, 39, 41, 40, 326, 610,
    879, 728, 376, 377, 378, 379, 520, 521, 522, 349, 350, 351, 352, 353, 354, 355, 356, 357, 358,
    359, 360, 361, 362, 363, 364, 553, 554, 555, 556, 557, 558, 559, 560, 561, 562, 563, 564, 565,
    566, 567, 568, 1134, 1135, 1136, 1137, 1138, 1139, 1140, 1141, 1142, 1143, 1144, 1145, 1146,
    1147, 1148, 1149, 1182, 1183, 1184, 1185, 1186, 1187, 1188, 1189, 1190, 1191, 1192, 1193, 1194,
    1195, 1196, 1197, 868, 869, 870, 871, 872, 199, 150, 347, 835, 837, 838, 839, 840, 841, 842,
    848, 849, 850, 851, 852, 858, 859, 860, 861, 862, 880, 882, 938, 1070, 1071, 1072, 1073, 1121,
    1, 2, 3, 4, 5, 6, 7, 12, 25, 36, 42, 43, 61, 62, 108, 109, 110, 113, 114, 115, 116, 117, 118,
    138, 149, 217, 218, 219, 220, 221, 222, 236, 237, 242, 243, 245, 249, 250, 252, 253, 327, 328,
    330, 332, 334, 335, 336, 337, 338, 343, 345, 346, 380, 381, 382, 383, 384, 385, 386, 387, 388,
    389, 390, 409, 410, 411, 425, 426, 430, 431, 435, 436, 442, 443, 444, 445, 451, 454, 458, 459,
    523, 527, 528, 530, 531, 532, 533, 536, 577, 578, 581, 582, 583, 590, 591, 609, 649, 650, 651,
    677, 679, 680, 681, 715, 717, 719, 724, 726, 727, 729, 730, 731, 732, 734, 834, 836, 928, 929,
    930, 931, 932, 933, 934, 935, 936, 937, 949, 950, 956, 958, 965, 967, 995, 996, 997, 998, 999,
    1000, 1001, 1002, 1003, 1004, 1005, 1006, 1007, 1008, 1013, 1014, 1018, 1019, 1020, 1021, 1025,
    1031, 1032, 1033, 1068, 1069, 1074, 1078, 1082, 1083, 1087, 1088, 1089, 1093, 1097, 1101, 1102,
    1106, 1110, 1114, 1115, 1116, 1118, 1119, 1120, 1122, 1123, 1222, 1234, 1240, 1241, 1242, 1246,
    1250, 1254, 1258, 1259, 1260, 1261, 1262, 1263, 1264, 1265, 1268, 1269, 1270, 1272, 1273, 1274,
    1275, 1276, 1278, 135, 578, 36, 495, 496, 497, 498, 499, 501, 502, 987, 988, 503, 505, 500,
    504, 324, 1029, 39, 41, 40, 816, 817, 818, 819, 820, 821, 822, 823, 824, 825, 826, 827, 828,
    829, 830, 831, 39, 41, 40, 949, 950, 416, 970, 971, 968, 969, 1226, 1225, 1051, 1052, 1053,
    1054, 1055, 1056, 1057, 1058, 1059, 1060, 1061, 1062, 1063, 1064, 1065, 1066, 1067, 1034, 1035,
    1036, 1037, 1038, 1039, 1040, 1041, 1042, 1043, 1044, 1045, 1046, 1047, 1048, 1049, 1050, 38,
    36, 729, 335, 431, 432, 433, 434, 245, 242, 9, 10, 1239, 1240, 62, 1234, 1278, 11, 729, 729,
    326, 610, 578, 240, 241, 439, 949, 950, 328, 729, 951, 213, 1223, 1117, 119, 120, 121, 122,
    123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134, 253, 245, 119, 120, 121, 122, 123,
    124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134, 437, 438, 439, 440, 38, 729, 280, 281,
    282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292, 293, 294, 295, 296, 297, 298, 299, 300,
    303, 304, 301, 305, 302, 400, 401, 402, 403, 404, 405, 406, 407, 408, 617, 618, 619, 620, 621,
    622, 623, 624, 625, 626, 627, 628, 629, 630, 631, 632, 633, 634, 635, 636, 637, 638, 639, 640,
    641, 642, 643, 644, 645, 646, 647, 648, 735, 736, 737, 738, 739, 740, 741, 742, 743, 744, 745,
    746, 747, 748, 749, 750, 751, 939, 940, 941, 942, 943, 944, 945, 946, 947, 948, 1051, 1052,
    1053, 1054, 1055, 1056, 1057, 1058, 1059, 1060, 1061, 1062, 1063, 1064, 1065, 1066, 1067, 1214,
    1215, 1216, 1217, 1218, 1219, 1220, 1221, 119, 120, 121, 122, 123, 124, 125, 126, 127, 128,
    129, 130, 131, 132, 133, 134, 151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161, 162, 163,
    164, 165, 166, 391, 392, 393, 394, 395, 396, 397, 398, 399, 437, 438, 439, 440, 608, 537, 538,
    539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550, 551, 552, 752, 753, 754, 755, 756,
    757, 758, 759, 760, 761, 762, 763, 764, 765, 766, 767, 768, 769, 770, 771, 772, 773, 774, 775,
    776, 777, 778, 779, 780, 781, 782, 783, 816, 817, 818, 819, 820, 821, 822, 823, 824, 825, 826,
    827, 828, 829, 830, 831, 1124, 1125, 1126, 1127, 1128, 1129, 1130, 1131, 1198, 1199, 1200,
    1201, 1202, 1203, 1204, 1205, 524, 525, 309, 310, 311, 312, 313, 315, 316, 977, 978, 317, 319,
    314, 318, 307, 1028, 333, 695, 697, 698, 692, 693, 694, 979, 980, 699, 701, 696, 700, 432, 685,
    683, 687, 688, 684, 419, 682, 983, 984, 689, 691, 686, 690, 460, 461, 914, 915, 916, 917, 918,
    919, 921, 922, 923, 924, 925, 926, 1016, 1024, 1030, 1245, 1249, 1253, 1257, 920, 1077, 1081,
    1086, 429, 1105, 1109, 1113, 1092, 1096, 1100, 843, 844, 845, 846, 847, 13, 14, 15, 16, 17, 19,
    21, 973, 974, 22, 24, 18, 23, 57, 81, 69, 90, 58, 20, 70, 91, 51, 75, 71, 84, 55, 79, 67, 88,
    53, 77, 65, 86, 54, 78, 66, 87, 52, 76, 64, 85, 59, 82, 72, 92, 56, 80, 68, 89, 60, 83, 73, 93,
    961, 962, 963, 964, 952, 953, 954, 955, 63, 74, 223, 224, 225, 226, 227, 228, 229, 230, 231,
    232, 234, 235, 233, 244, 455, 456, 457, 569, 571, 572, 985, 986, 573, 575, 570, 574, 268, 448,
    420, 421, 433, 534, 652, 584, 585, 586, 718, 892, 893, 894, 888, 895, 891, 889, 896, 887, 900,
    890, 897, 899, 898, 1015, 1026, 1023, 1150, 1151, 1152, 1153, 1154, 1155, 1156, 1157, 1243,
    1247, 1255, 1251, 422, 576, 1076, 1080, 1085, 427, 1104, 1108, 1112, 1091, 1095, 1099, 167,
    168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180, 181, 182, 784, 785, 786, 787,
    788, 789, 790, 791, 792, 793, 794, 795, 796, 797, 798, 799, 653, 654, 655, 656, 657, 659, 660,
    975, 976, 661, 663, 658, 662, 665, 678, 671, 666, 669, 670, 673, 674, 675, 587, 588, 589, 716,
    906, 668, 667, 907, 676, 902, 908, 905, 903, 909, 901, 913, 904, 910, 912, 911, 1017, 1027,
    1022, 1158, 1159, 1160, 1161, 1162, 1163, 1164, 1165, 1244, 1248, 1256, 1252, 672, 664, 1075,
    1079, 1084, 428, 1103, 1107, 1111, 1090, 1094, 1098, 183, 184, 185, 186, 187, 188, 189, 190,
    191, 192, 193, 194, 195, 196, 197, 198, 800, 801, 802, 803, 804, 805, 806, 807, 808, 809, 810,
    811, 812, 813, 814, 815, 265, 702, 703, 704, 705, 707, 708, 989, 990, 709, 711, 706, 710, 1166,
    1167, 1168, 1169, 1170, 1171, 1172, 1173, 308, 369, 367, 371, 372, 368, 365, 366, 981, 982,
    373, 375, 370, 374, 580, 1174, 1175, 1176, 1177, 1178, 1179, 1180, 1181, 1132, 1133, 44, 50,
    45, 46, 47, 48, 49, 247, 248, 449, 450, 111, 112, 320, 321, 529, 1223, 1224, 8, 11, 423, 9, 10,
    1239, 39, 41, 40, 326, 610, 879, 728, 376, 377, 378, 379, 520, 521, 522, 349, 350, 351, 352,
    353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 363, 364, 553, 554, 555, 556, 557, 558, 559,
    560, 561, 562, 563, 564, 565, 566, 567, 568, 1134, 1135, 1136, 1137, 1138, 1139, 1140, 1141,
    1142, 1143, 1144, 1145, 1146, 1147, 1148, 1149, 1182, 1183, 1184, 1185, 1186, 1187, 1188, 1189,
    1190, 1191, 1192, 1193, 1194, 1195, 1196, 1197, 868, 869, 870, 871, 872, 199, 150, 347, 835,
    837, 838, 839, 840, 841, 842, 848, 849, 850, 851, 852, 858, 859, 860, 861, 862, 880, 882, 938,
    1070, 1071, 1072, 1073, 1121, 1, 2, 3, 4, 5, 6, 7, 12, 25, 36, 42, 43, 61, 62, 108, 109, 110,
    113, 114, 115, 116, 117, 118, 138, 149, 217, 218, 219, 220, 221, 222, 236, 237, 242, 243, 245,
    249, 250, 252, 253, 327, 328, 330, 332, 334, 335, 336, 337, 338, 343, 345, 346, 380, 381, 382,
    383, 384, 385, 386, 387, 388, 389, 390, 409, 410, 411, 425, 426, 430, 431, 435, 436, 442, 443,
    444, 445, 451, 454, 458, 459, 523, 527, 528, 530, 531, 532, 533, 536, 577, 578, 581, 582, 583,
    590, 591, 609, 649, 650, 651, 677, 679, 680, 681, 715, 717, 719, 724, 726, 727, 729, 730, 731,
    732, 734, 834, 836, 928, 929, 930, 931, 932, 933, 934, 935, 936, 937, 949, 950, 956, 958, 965,
    967, 995, 996, 997, 998, 999, 1000, 1001, 1002, 1003, 1004, 1005, 1006, 1007, 1008, 1013, 1014,
    1018, 1019, 1020, 1021, 1025, 1031, 1032, 1033, 1068, 1069, 1074, 1078, 1082, 1083, 1087, 1088,
    1089, 1093, 1097, 1101, 1102, 1106, 1110, 1114, 1115, 1116, 1118, 1119, 1120, 1122, 1123, 1222,
    1234, 1240, 1241, 1242, 1246, 1250, 1254, 1258, 1259, 1260, 1261, 1262, 1263, 1264, 1265, 1268,
    1269, 1270, 1272, 1273, 1274, 1275, 1276, 1278, 135, 97, 94, 95, 101, 100, 98, 96, 106, 107,
    102, 99, 103, 104, 105, 1226, 1225, 280, 281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291,
    292, 400, 401, 402, 403, 404, 405, 406, 407, 408, 56, 80, 68, 89, 266, 416, 927, 968, 969, 970,
    971, 1225, 1226, 48, 49, 592, 593, 594, 595, 596, 597, 598, 599, 600, 601, 602, 603, 604, 605,
    606, 607, 1230, 1279, 325, 960, 959, 972, 418, 57, 81, 69, 90, 58, 20, 70, 91, 51, 75, 71, 84,
    55, 79, 67, 88, 53, 77, 65, 86, 54, 78, 66, 87, 52, 76, 64, 85, 59, 82, 72, 92, 56, 80, 68, 89,
    60, 83, 73, 93, 961, 962, 963, 964, 952, 953, 954, 955, 97, 94, 95, 101, 100, 98, 96, 106, 107,
    102, 99, 103, 104, 105, 730, 958, 768, 769, 770, 771, 772, 773, 774, 775, 776, 777, 778, 779,
    780, 781, 782, 783, 816, 817, 818, 819, 820, 821, 822, 823, 824, 825, 826, 827, 828, 829, 830,
    831, 800, 801, 802, 803, 804, 805, 806, 807, 808, 809, 810, 811, 812, 813, 814, 815, 784, 785,
    786, 787, 788, 789, 790, 791, 792, 793, 794, 795, 796, 797, 798, 799, 581, 582, 590, 583, 9,
    10, 1239, 1124, 1125, 1126, 1127, 1128, 1129, 1130, 1131, 1198, 1199, 1200, 1201, 1202, 1203,
    1204, 1205, 1206, 1207, 1208, 1209, 1210, 1211, 1212, 1213, 1132, 1133, 843, 844, 845, 846,
    847, 853, 854, 855, 856, 857, 853, 854, 855, 856, 857, 863, 864, 865, 866, 867, 961, 962, 963,
    964, 723, 493, 494, 251, 415, 414, 720, 721, 1068, 1069, 437, 438, 439, 440, 530, 999, 151,
    152, 153, 154, 155, 156, 157, 158, 159, 160, 161, 162, 163, 164, 165, 166, 592, 593, 594, 595,
    596, 597, 598, 599, 600, 601, 602, 603, 604, 605, 606, 607, 183, 184, 185, 186, 187, 188, 189,
    190, 191, 192, 193, 194, 195, 196, 197, 198, 167, 168, 169, 170, 171, 172, 173, 174, 175, 176,
    177, 178, 179, 180, 181, 182, 240, 241, 439, 949, 950, 328, 729, 951, 213, 1223, 1117, 57, 81,
    69, 90, 1241, 247, 248, 9, 10, 1239, 1001, 1002, 265, 702, 703, 704, 705, 707, 708, 989, 990,
    709, 711, 706, 710, 1166, 1167, 1168, 1169, 1170, 1171, 1172, 1173, 308, 578, 36, 441, 442,
    725, 458, 726, 727, 995, 996, 199, 237, 1007, 443, 391, 1008, 1272, 997, 998, 579, 240, 241, 1,
    2, 4, 6, 1074, 1241, 140, 145, 146, 141, 449, 450, 729, 335, 221, 0, 37, 38, 140, 141, 142,
    143, 144, 145, 146, 147, 148, 240, 241, 325, 416, 417, 418, 579, 615, 616, 733, 884, 885, 886,
    959, 960, 972, 1233, 1238, 240, 241, 439, 949, 950, 328, 729, 951, 213, 1223, 1117, 36, 200,
    1281, 203, 204, 205, 206, 207, 208, 209, 210, 211, 212, 214, 213, 202, 1282, 201, 9, 10, 1239,
    1240, 62, 1234, 1278, 8, 11, 423, 39, 41, 42, 215, 216, 220, 328, 330, 410, 345, 411, 966, 965,
    972, 957, 956, 959, 329, 280, 281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292, 293,
    294, 295, 296, 297, 298, 299, 300, 303, 304, 301, 305, 302, 400, 401, 402, 403, 404, 405, 406,
    407, 408, 617, 618, 619, 620, 621, 622, 623, 624, 625, 626, 627, 628, 629, 630, 631, 632, 633,
    634, 635, 636, 637, 638, 639, 640, 641, 642, 643, 644, 645, 646, 647, 648, 735, 736, 737, 738,
    739, 740, 741, 742, 743, 744, 745, 746, 747, 748, 749, 750, 751, 939, 940, 941, 942, 943, 944,
    945, 946, 947, 948, 1051, 1052, 1053, 1054, 1055, 1056, 1057, 1058, 1059, 1060, 1061, 1062,
    1063, 1064, 1065, 1066, 1067, 1214, 1215, 1216, 1217, 1218, 1219, 1220, 1221, 119, 120, 121,
    122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134, 151, 152, 153, 154, 155, 156,
    157, 158, 159, 160, 161, 162, 163, 164, 165, 166, 391, 392, 393, 394, 395, 396, 397, 398, 399,
    437, 438, 439, 440, 608, 537, 538, 539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550,
    551, 552, 752, 753, 754, 755, 756, 757, 758, 759, 760, 761, 762, 763, 764, 765, 766, 767, 768,
    769, 770, 771, 772, 773, 774, 775, 776, 777, 778, 779, 780, 781, 782, 783, 816, 817, 818, 819,
    820, 821, 822, 823, 824, 825, 826, 827, 828, 829, 830, 831, 1124, 1125, 1126, 1127, 1128, 1129,
    1130, 1131, 1198, 1199, 1200, 1201, 1202, 1203, 1204, 1205, 524, 525, 309, 310, 311, 312, 313,
    315, 316, 977, 978, 317, 319, 314, 318, 307, 1028, 333, 695, 697, 698, 692, 693, 694, 979, 980,
    699, 701, 696, 700, 432, 685, 683, 687, 688, 684, 419, 682, 983, 984, 689, 691, 686, 690, 460,
    461, 914, 915, 916, 917, 918, 919, 921, 922, 923, 924, 925, 926, 1016, 1024, 1030, 1245, 1249,
    1253, 1257, 920, 1077, 1081, 1086, 429, 1105, 1109, 1113, 1092, 1096, 1100, 843, 844, 845, 846,
    847, 13, 14, 15, 16, 17, 19, 21, 973, 974, 22, 24, 18, 23, 57, 81, 69, 90, 58, 20, 70, 91, 51,
    75, 71, 84, 55, 79, 67, 88, 53, 77, 65, 86, 54, 78, 66, 87, 52, 76, 64, 85, 59, 82, 72, 92, 56,
    80, 68, 89, 60, 83, 73, 93, 961, 962, 963, 964, 952, 953, 954, 955, 63, 74, 223, 224, 225, 226,
    227, 228, 229, 230, 231, 232, 234, 235, 233, 244, 455, 456, 457, 569, 571, 572, 985, 986, 573,
    575, 570, 574, 268, 448, 420, 421, 433, 534, 652, 584, 585, 586, 718, 892, 893, 894, 888, 895,
    891, 889, 896, 887, 900, 890, 897, 899, 898, 1015, 1026, 1023, 1150, 1151, 1152, 1153, 1154,
    1155, 1156, 1157, 1243, 1247, 1255, 1251, 422, 576, 1076, 1080, 1085, 427, 1104, 1108, 1112,
    1091, 1095, 1099, 167, 168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180, 181,
    182, 784, 785, 786, 787, 788, 789, 790, 791, 792, 793, 794, 795, 796, 797, 798, 799, 653, 654,
    655, 656, 657, 659, 660, 975, 976, 661, 663, 658, 662, 665, 678, 671, 666, 669, 670, 673, 674,
    675, 587, 588, 589, 716, 906, 668, 667, 907, 676, 902, 908, 905, 903, 909, 901, 913, 904, 910,
    912, 911, 1017, 1027, 1022, 1158, 1159, 1160, 1161, 1162, 1163, 1164, 1165, 1244, 1248, 1256,
    1252, 672, 664, 1075, 1079, 1084, 428, 1103, 1107, 1111, 1090, 1094, 1098, 183, 184, 185, 186,
    187, 188, 189, 190, 191, 192, 193, 194, 195, 196, 197, 198, 800, 801, 802, 803, 804, 805, 806,
    807, 808, 809, 810, 811, 812, 813, 814, 815, 265, 702, 703, 704, 705, 707, 708, 989, 990, 709,
    711, 706, 710, 1166, 1167, 1168, 1169, 1170, 1171, 1172, 1173, 308, 369, 367, 371, 372, 368,
    365, 366, 981, 982, 373, 375, 370, 374, 580, 1174, 1175, 1176, 1177, 1178, 1179, 1180, 1181,
    1132, 1133, 44, 50, 45, 46, 47, 48, 49, 247, 248, 449, 450, 111, 112, 320, 321, 529, 1223,
    1224, 8, 11, 423, 9, 10, 1239, 39, 41, 40, 326, 610, 879, 728, 376, 377, 378, 379, 520, 521,
    522, 349, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 363, 364, 553, 554,
    555, 556, 557, 558, 559, 560, 561, 562, 563, 564, 565, 566, 567, 568, 1134, 1135, 1136, 1137,
    1138, 1139, 1140, 1141, 1142, 1143, 1144, 1145, 1146, 1147, 1148, 1149, 1182, 1183, 1184, 1185,
    1186, 1187, 1188, 1189, 1190, 1191, 1192, 1193, 1194, 1195, 1196, 1197, 868, 869, 870, 871,
    872, 199, 150, 347, 835, 837, 838, 839, 840, 841, 842, 848, 849, 850, 851, 852, 858, 859, 860,
    861, 862, 880, 882, 938, 1070, 1071, 1072, 1073, 1121, 1, 2, 3, 4, 5, 6, 7, 12, 25, 36, 42, 43,
    61, 62, 108, 109, 110, 113, 114, 115, 116, 117, 118, 138, 149, 217, 218, 219, 220, 221, 222,
    236, 237, 242, 243, 245, 249, 250, 252, 253, 327, 328, 330, 332, 334, 335, 336, 337, 338, 343,
    345, 346, 380, 381, 382, 383, 384, 385, 386, 387, 388, 389, 390, 409, 410, 411, 425, 426, 430,
    431, 435, 436, 442, 443, 444, 445, 451, 454, 458, 459, 523, 527, 528, 530, 531, 532, 533, 536,
    577, 578, 581, 582, 583, 590, 591, 609, 649, 650, 651, 677, 679, 680, 681, 715, 717, 719, 724,
    726, 727, 729, 730, 731, 732, 734, 834, 836, 928, 929, 930, 931, 932, 933, 934, 935, 936, 937,
    949, 950, 956, 958, 965, 967, 995, 996, 997, 998, 999, 1000, 1001, 1002, 1003, 1004, 1005,
    1006, 1007, 1008, 1013, 1014, 1018, 1019, 1020, 1021, 1025, 1031, 1032, 1033, 1068, 1069, 1074,
    1078, 1082, 1083, 1087, 1088, 1089, 1093, 1097, 1101, 1102, 1106, 1110, 1114, 1115, 1116, 1118,
    1119, 1120, 1122, 1123, 1222, 1234, 1240, 1241, 1242, 1246, 1250, 1254, 1258, 1259, 1260, 1261,
    1262, 1263, 1264, 1265, 1268, 1269, 1270, 1272, 1273, 1274, 1275, 1276, 1278, 135, 97, 94, 95,
    101, 100, 98, 96, 106, 107, 102, 99, 103, 104, 105, 266, 416, 927, 968, 969, 970, 971, 1225,
    1226, 951, 139, 36, 242, 245, 442, 1272, 1275, 1276, 685, 683, 687, 688, 684, 419, 682, 983,
    984, 689, 691, 686, 690, 333, 695, 697, 698, 692, 693, 694, 979, 980, 699, 701, 696, 700, 432,
    240, 241, 462, 1283, 1284, 477, 478, 479, 480, 481, 482, 483, 484, 485, 475, 464, 465, 466,
    467, 468, 470, 471, 489, 490, 491, 474, 492, 486, 487, 488, 883, 1009, 1010, 1011, 1012, 1266,
    1267, 473, 469, 463, 476, 472, 200, 1281, 203, 204, 205, 206, 207, 208, 209, 210, 211, 212,
    214, 213, 202, 1282, 201, 611, 612, 614, 613, 722, 107, 1229, 34, 99, 1231, 1232, 714, 1227,
    329, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423, 1, 2, 4, 6, 1074, 1241, 951, 8, 325, 327,
    11, 10, 424, 1235, 8, 1240, 61, 62, 36, 37, 38, 326, 610, 879, 752, 753, 754, 755, 756, 757,
    758, 759, 760, 761, 762, 763, 764, 765, 766, 767, 8, 1, 325, 327, 610, 42, 44, 50, 45, 8, 11,
    423, 252, 1198, 1199, 1200, 1201, 1202, 1203, 1204, 1205, 217, 929, 245, 451, 1025, 523, 1265,
    735, 736, 737, 738, 739, 740, 741, 742, 743, 744, 745, 746, 747, 748, 749, 750, 751, 44, 50,
    45, 951, 328, 213, 729, 240, 1223, 1224, 1074, 957, 1010, 344, 1008, 9, 10, 1239, 1240, 62,
    1234, 1278, 8, 11, 423, 965, 956, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423, 965, 956, 326,
    610, 879, 728, 280, 281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292, 293, 294, 295,
    296, 297, 298, 299, 300, 303, 304, 301, 305, 302, 400, 401, 402, 403, 404, 405, 406, 407, 408,
    617, 618, 619, 620, 621, 622, 623, 624, 625, 626, 627, 628, 629, 630, 631, 632, 633, 634, 635,
    636, 637, 638, 639, 640, 641, 642, 643, 644, 645, 646, 647, 648, 735, 736, 737, 738, 739, 740,
    741, 742, 743, 744, 745, 746, 747, 748, 749, 750, 751, 939, 940, 941, 942, 943, 944, 945, 946,
    947, 948, 1051, 1052, 1053, 1054, 1055, 1056, 1057, 1058, 1059, 1060, 1061, 1062, 1063, 1064,
    1065, 1066, 1067, 1214, 1215, 1216, 1217, 1218, 1219, 1220, 1221, 119, 120, 121, 122, 123, 124,
    125, 126, 127, 128, 129, 130, 131, 132, 133, 134, 151, 152, 153, 154, 155, 156, 157, 158, 159,
    160, 161, 162, 163, 164, 165, 166, 391, 392, 393, 394, 395, 396, 397, 398, 399, 437, 438, 439,
    440, 608, 537, 538, 539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550, 551, 552, 752,
    753, 754, 755, 756, 757, 758, 759, 760, 761, 762, 763, 764, 765, 766, 767, 768, 769, 770, 771,
    772, 773, 774, 775, 776, 777, 778, 779, 780, 781, 782, 783, 816, 817, 818, 819, 820, 821, 822,
    823, 824, 825, 826, 827, 828, 829, 830, 831, 1124, 1125, 1126, 1127, 1128, 1129, 1130, 1131,
    1198, 1199, 1200, 1201, 1202, 1203, 1204, 1205, 524, 525, 309, 310, 311, 312, 313, 315, 316,
    977, 978, 317, 319, 314, 318, 307, 1028, 333, 695, 697, 698, 692, 693, 694, 979, 980, 699, 701,
    696, 700, 432, 685, 683, 687, 688, 684, 419, 682, 983, 984, 689, 691, 686, 690, 460, 461, 914,
    915, 916, 917, 918, 919, 921, 922, 923, 924, 925, 926, 1016, 1024, 1030, 1245, 1249, 1253,
    1257, 920, 1077, 1081, 1086, 429, 1105, 1109, 1113, 1092, 1096, 1100, 843, 844, 845, 846, 847,
    13, 14, 15, 16, 17, 19, 21, 973, 974, 22, 24, 18, 23, 57, 81, 69, 90, 58, 20, 70, 91, 51, 75,
    71, 84, 55, 79, 67, 88, 53, 77, 65, 86, 54, 78, 66, 87, 52, 76, 64, 85, 59, 82, 72, 92, 56, 80,
    68, 89, 60, 83, 73, 93, 961, 962, 963, 964, 952, 953, 954, 955, 63, 74, 223, 224, 225, 226,
    227, 228, 229, 230, 231, 232, 234, 235, 233, 244, 455, 456, 457, 569, 571, 572, 985, 986, 573,
    575, 570, 574, 268, 448, 420, 421, 433, 534, 652, 584, 585, 586, 718, 892, 893, 894, 888, 895,
    891, 889, 896, 887, 900, 890, 897, 899, 898, 1015, 1026, 1023, 1150, 1151, 1152, 1153, 1154,
    1155, 1156, 1157, 1243, 1247, 1255, 1251, 422, 576, 1076, 1080, 1085, 427, 1104, 1108, 1112,
    1091, 1095, 1099, 167, 168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180, 181,
    182, 784, 785, 786, 787, 788, 789, 790, 791, 792, 793, 794, 795, 796, 797, 798, 799, 653, 654,
    655, 656, 657, 659, 660, 975, 976, 661, 663, 658, 662, 665, 678, 671, 666, 669, 670, 673, 674,
    675, 587, 588, 589, 716, 906, 668, 667, 907, 676, 902, 908, 905, 903, 909, 901, 913, 904, 910,
    912, 911, 1017, 1027, 1022, 1158, 1159, 1160, 1161, 1162, 1163, 1164, 1165, 1244, 1248, 1256,
    1252, 672, 664, 1075, 1079, 1084, 428, 1103, 1107, 1111, 1090, 1094, 1098, 183, 184, 185, 186,
    187, 188, 189, 190, 191, 192, 193, 194, 195, 196, 197, 198, 800, 801, 802, 803, 804, 805, 806,
    807, 808, 809, 810, 811, 812, 813, 814, 815, 265, 702, 703, 704, 705, 707, 708, 989, 990, 709,
    711, 706, 710, 1166, 1167, 1168, 1169, 1170, 1171, 1172, 1173, 308, 369, 367, 371, 372, 368,
    365, 366, 981, 982, 373, 375, 370, 374, 580, 1174, 1175, 1176, 1177, 1178, 1179, 1180, 1181,
    1132, 1133, 44, 50, 45, 46, 47, 48, 49, 247, 248, 449, 450, 111, 112, 320, 321, 529, 1223,
    1224, 8, 11, 423, 9, 10, 1239, 39, 41, 40, 326, 610, 879, 728, 376, 377, 378, 379, 520, 521,
    522, 349, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 363, 364, 553, 554,
    555, 556, 557, 558, 559, 560, 561, 562, 563, 564, 565, 566, 567, 568, 1134, 1135, 1136, 1137,
    1138, 1139, 1140, 1141, 1142, 1143, 1144, 1145, 1146, 1147, 1148, 1149, 1182, 1183, 1184, 1185,
    1186, 1187, 1188, 1189, 1190, 1191, 1192, 1193, 1194, 1195, 1196, 1197, 868, 869, 870, 871,
    872, 199, 150, 347, 835, 837, 838, 839, 840, 841, 842, 848, 849, 850, 851, 852, 858, 859, 860,
    861, 862, 880, 882, 938, 1070, 1071, 1072, 1073, 1121, 1, 2, 3, 4, 5, 6, 7, 12, 25, 36, 42, 43,
    61, 62, 108, 109, 110, 113, 114, 115, 116, 117, 118, 138, 149, 217, 218, 219, 220, 221, 222,
    236, 237, 242, 243, 245, 249, 250, 252, 253, 327, 328, 330, 332, 334, 335, 336, 337, 338, 343,
    345, 346, 380, 381, 382, 383, 384, 385, 386, 387, 388, 389, 390, 409, 410, 411, 425, 426, 430,
    431, 435, 436, 442, 443, 444, 445, 451, 454, 458, 459, 523, 527, 528, 530, 531, 532, 533, 536,
    577, 578, 581, 582, 583, 590, 591, 609, 649, 650, 651, 677, 679, 680, 681, 715, 717, 719, 724,
    726, 727, 729, 730, 731, 732, 734, 834, 836, 928, 929, 930, 931, 932, 933, 934, 935, 936, 937,
    949, 950, 956, 958, 965, 967, 995, 996, 997, 998, 999, 1000, 1001, 1002, 1003, 1004, 1005,
    1006, 1007, 1008, 1013, 1014, 1018, 1019, 1020, 1021, 1025, 1031, 1032, 1033, 1068, 1069, 1074,
    1078, 1082, 1083, 1087, 1088, 1089, 1093, 1097, 1101, 1102, 1106, 1110, 1114, 1115, 1116, 1118,
    1119, 1120, 1122, 1123, 1222, 1234, 1240, 1241, 1242, 1246, 1250, 1254, 1258, 1259, 1260, 1261,
    1262, 1263, 1264, 1265, 1268, 1269, 1270, 1272, 1273, 1274, 1275, 1276, 1278, 135, 97, 94, 95,
    101, 100, 98, 96, 106, 107, 102, 99, 103, 104, 105, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11,
    423, 327, 326, 349, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 363, 364,
    110, 1116, 578, 237, 1007, 1005, 1008, 1006, 249, 247, 248, 449, 450, 454, 217, 1265, 44, 45,
    320, 321, 237, 1007, 1005, 1008, 1006, 249, 247, 248, 449, 450, 454, 217, 1265, 44, 45, 320,
    321, 218, 1263, 46, 47, 113, 111, 112, 1264, 1132, 1133, 1274, 1198, 1199, 1200, 1201, 1202,
    1203, 1204, 1205, 1214, 1215, 1216, 1217, 1218, 1219, 1220, 1221, 1124, 1125, 1126, 1127, 1128,
    1129, 1130, 1131, 1190, 1191, 1192, 1193, 1194, 1195, 1196, 1197, 1134, 1135, 1136, 1137, 1138,
    1139, 1140, 1141, 1142, 1143, 1144, 1145, 1146, 1147, 1148, 1149, 1150, 1151, 1152, 1153, 1154,
    1155, 1156, 1157, 1158, 1159, 1160, 1161, 1162, 1163, 1164, 1165, 1174, 1175, 1176, 1177, 1178,
    1179, 1180, 1181, 1182, 1183, 1184, 1185, 1186, 1187, 1188, 1189, 237, 1007, 1005, 1008, 1006,
    237, 1007, 1005, 1008, 1006, 249, 247, 248, 449, 450, 454, 217, 1265, 44, 45, 320, 321, 237,
    1007, 1005, 1008, 1006, 249, 247, 248, 449, 450, 454, 217, 1265, 44, 45, 320, 321, 218, 1263,
    46, 47, 113, 111, 112, 1264, 1132, 1133, 1274, 1198, 1199, 1200, 1201, 1202, 1203, 1204, 1205,
    1214, 1215, 1216, 1217, 1218, 1219, 1220, 1221, 1124, 1125, 1126, 1127, 1128, 1129, 1130, 1131,
    1190, 1191, 1192, 1193, 1194, 1195, 1196, 1197, 1134, 1135, 1136, 1137, 1138, 1139, 1140, 1141,
    1142, 1143, 1144, 1145, 1146, 1147, 1148, 1149, 1150, 1151, 1152, 1153, 1154, 1155, 1156, 1157,
    1158, 1159, 1160, 1161, 1162, 1163, 1164, 1165, 1174, 1175, 1176, 1177, 1178, 1179, 1180, 1181,
    1182, 1183, 1184, 1185, 1186, 1187, 1188, 1189, 334, 729, 36, 334, 729, 334, 729, 1117, 1121,
    417, 424, 1073, 1231, 1232, 1233, 441, 725, 46, 47, 54, 78, 66, 87, 939, 940, 941, 942, 943,
    944, 945, 946, 947, 948, 111, 112, 36, 242, 245, 442, 1272, 1275, 1276, 97, 94, 95, 101, 100,
    98, 96, 106, 107, 102, 99, 103, 104, 105, 57, 81, 69, 90, 58, 20, 70, 91, 51, 75, 71, 84, 55,
    79, 67, 88, 53, 77, 65, 86, 54, 78, 66, 87, 52, 76, 64, 85, 59, 82, 72, 92, 56, 80, 68, 89, 60,
    83, 73, 93, 961, 962, 963, 964, 952, 953, 954, 955, 97, 94, 95, 101, 100, 98, 96, 106, 107,
    102, 99, 103, 104, 105, 1214, 1215, 1216, 1217, 1218, 1219, 1220, 1221, 57, 81, 69, 90, 58, 20,
    70, 91, 51, 75, 71, 84, 55, 79, 67, 88, 53, 77, 65, 86, 54, 78, 66, 87, 52, 76, 64, 85, 59, 82,
    72, 92, 56, 80, 68, 89, 60, 83, 73, 93, 961, 962, 963, 964, 952, 953, 954, 955, 57, 81, 69, 90,
    58, 20, 70, 91, 51, 75, 71, 84, 55, 79, 67, 88, 53, 77, 65, 86, 54, 78, 66, 87, 52, 76, 64, 85,
    59, 82, 72, 92, 56, 80, 68, 89, 60, 83, 73, 93, 1, 2, 4, 6, 1074, 1241, 1226, 1225, 9, 10,
    1239, 1240, 62, 1234, 1278, 8, 11, 423, 330, 42, 39, 414, 412, 415, 413, 723, 493, 494, 720,
    202, 721, 251, 199, 685, 683, 687, 688, 684, 419, 682, 983, 984, 689, 691, 686, 690, 59, 82,
    72, 92, 1240, 62, 61, 102, 59, 34, 1230, 416, 1240, 62, 61, 1230, 416, 34, 325, 118, 882, 929,
    1001, 1002, 1236, 1235, 221, 388, 949, 932, 345, 245, 714, 713, 446, 999, 250, 527, 933, 417,
    346, 332, 266, 935, 928, 411, 390, 410, 389, 936, 950, 523, 416, 617, 618, 619, 620, 621, 622,
    623, 624, 625, 626, 627, 628, 629, 630, 631, 632, 633, 634, 635, 636, 637, 638, 639, 640, 641,
    642, 643, 644, 645, 646, 647, 648, 685, 683, 687, 688, 684, 419, 682, 983, 984, 689, 691, 686,
    690, 57, 81, 69, 90, 58, 20, 70, 91, 51, 75, 71, 84, 55, 79, 67, 88, 53, 77, 65, 86, 54, 78,
    66, 87, 52, 76, 64, 85, 59, 82, 72, 92, 56, 80, 68, 89, 60, 83, 73, 93, 961, 962, 963, 964,
    952, 953, 954, 955, 13, 14, 15, 16, 17, 19, 21, 973, 974, 22, 24, 18, 23, 254, 255, 256, 257,
    259, 260, 261, 991, 992, 262, 263, 264, 258, 269, 270, 271, 272, 274, 275, 276, 993, 994, 277,
    279, 273, 278, 495, 496, 497, 498, 499, 501, 502, 987, 988, 503, 505, 500, 504, 265, 702, 703,
    704, 705, 707, 708, 989, 990, 709, 711, 706, 710, 333, 695, 697, 698, 692, 693, 694, 979, 980,
    699, 701, 696, 700, 309, 310, 311, 312, 313, 315, 316, 977, 978, 317, 319, 314, 318, 653, 654,
    655, 656, 657, 659, 660, 975, 976, 661, 663, 658, 662, 244, 455, 456, 457, 569, 571, 572, 985,
    986, 573, 575, 570, 574, 369, 367, 371, 372, 368, 365, 366, 981, 982, 373, 375, 370, 374, 61,
    280, 281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292, 293, 294, 295, 296, 297, 298,
    299, 300, 303, 304, 301, 305, 302, 25, 664, 576, 63, 74, 222, 223, 224, 225, 226, 227, 228,
    229, 230, 231, 232, 234, 235, 233, 243, 97, 94, 95, 101, 100, 98, 96, 106, 107, 102, 99, 103,
    104, 105, 730, 958, 591, 834, 1000, 967, 108, 109, 1118, 1119, 1234, 1230, 1278, 1279, 1120,
    1122, 1121, 1123, 135, 1, 2, 3, 4, 5, 6, 7, 12, 44, 45, 46, 47, 48, 49, 50, 111, 112, 113, 114,
    115, 116, 117, 217, 218, 219, 236, 237, 242, 247, 248, 249, 253, 268, 307, 308, 320, 321, 334,
    337, 338, 376, 377, 378, 379, 420, 421, 431, 432, 433, 435, 436, 443, 448, 449, 450, 451, 454,
    524, 525, 528, 529, 530, 531, 532, 533, 534, 536, 580, 581, 582, 583, 584, 585, 586, 587, 588,
    589, 608, 609, 649, 650, 651, 652, 665, 678, 666, 667, 668, 669, 670, 671, 673, 674, 675, 676,
    716, 677, 679, 680, 681, 715, 717, 718, 719, 729, 731, 732, 734, 838, 839, 840, 841, 842, 843,
    844, 845, 846, 847, 848, 849, 850, 851, 852, 858, 859, 860, 861, 862, 868, 869, 870, 871, 872,
    887, 888, 889, 890, 891, 892, 893, 894, 895, 896, 897, 898, 899, 900, 901, 902, 903, 904, 905,
    906, 907, 908, 909, 910, 911, 912, 913, 930, 931, 934, 937, 938, 956, 965, 1005, 1006, 1007,
    1008, 1013, 1014, 1015, 1017, 1018, 1019, 1020, 1021, 1022, 1023, 1025, 1026, 1027, 1028, 1031,
    1032, 1033, 1074, 1115, 1132, 1133, 1222, 1241, 1242, 1243, 1244, 1246, 1247, 1248, 1250, 1251,
    1252, 1254, 1255, 1256, 1258, 1259, 1260, 1262, 1263, 1264, 1265, 326, 610, 879, 149, 138, 150,
    1070, 1073, 1072, 1071, 1068, 1069, 383, 387, 386, 1261, 382, 385, 384, 324, 1029, 460, 461,
    914, 915, 916, 917, 918, 919, 921, 922, 923, 924, 925, 926, 1016, 1024, 1030, 1245, 1249, 1253,
    1257, 920, 1077, 1081, 1086, 429, 1105, 1109, 1113, 1092, 1096, 1100, 735, 736, 737, 738, 739,
    740, 741, 742, 743, 744, 745, 746, 747, 748, 749, 750, 751, 520, 521, 522, 437, 438, 439, 440,
    267, 136, 137, 535, 880, 381, 422, 672, 380, 1274, 1075, 1076, 1082, 1078, 1079, 1080, 1083,
    1084, 1085, 1087, 1277, 426, 428, 427, 430, 1102, 1103, 1104, 1106, 1107, 1108, 1110, 1111,
    1112, 1114, 1088, 1089, 1090, 1091, 1093, 1094, 1095, 1097, 1098, 1099, 1101, 1198, 1199, 1200,
    1201, 1202, 1203, 1204, 1205, 1206, 1207, 1208, 1209, 1210, 1211, 1212, 1213, 1214, 1215, 1216,
    1217, 1218, 1219, 1220, 1221, 939, 940, 941, 942, 943, 944, 945, 946, 947, 948, 400, 401, 402,
    403, 404, 405, 406, 407, 408, 391, 392, 393, 394, 395, 396, 397, 398, 399, 1124, 1125, 1126,
    1127, 1128, 1129, 1130, 1131, 1190, 1191, 1192, 1193, 1194, 1195, 1196, 1197, 1134, 1135, 1136,
    1137, 1138, 1139, 1140, 1141, 1142, 1143, 1144, 1145, 1146, 1147, 1148, 1149, 1150, 1151, 1152,
    1153, 1154, 1155, 1156, 1157, 1158, 1159, 1160, 1161, 1162, 1163, 1164, 1165, 1166, 1167, 1168,
    1169, 1170, 1171, 1172, 1173, 1174, 1175, 1176, 1177, 1178, 1179, 1180, 1181, 1182, 1183, 1184,
    1185, 1186, 1187, 1188, 1189, 752, 753, 754, 755, 756, 757, 758, 759, 760, 761, 762, 763, 764,
    765, 766, 767, 537, 538, 539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550, 551, 552,
    768, 769, 770, 771, 772, 773, 774, 775, 776, 777, 778, 779, 780, 781, 782, 783, 1223, 1224,
    784, 785, 786, 787, 788, 789, 790, 791, 792, 793, 794, 795, 796, 797, 798, 799, 800, 801, 802,
    803, 804, 805, 806, 807, 808, 809, 810, 811, 812, 813, 814, 815, 330, 9, 10, 11, 252, 8, 42,
    423, 39, 41, 327, 325, 335, 724, 336, 1239, 62, 1240, 40, 43, 816, 817, 818, 819, 820, 821,
    822, 823, 824, 825, 826, 827, 828, 829, 830, 831, 265, 702, 703, 704, 705, 707, 708, 989, 990,
    709, 711, 706, 710, 1166, 1167, 1168, 1169, 1170, 1171, 1172, 1173, 423, 1234, 1278, 1, 2, 4,
    6, 1074, 1241, 1226, 1225, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423, 1240, 62, 237, 1007,
    1005, 1008, 1006, 249, 247, 248, 449, 450, 454, 217, 1265, 44, 45, 320, 321, 218, 1263, 46, 47,
    113, 111, 112, 1264, 1132, 1133, 1274, 1198, 1199, 1200, 1201, 1202, 1203, 1204, 1205, 1214,
    1215, 1216, 1217, 1218, 1219, 1220, 1221, 1124, 1125, 1126, 1127, 1128, 1129, 1130, 1131, 1190,
    1191, 1192, 1193, 1194, 1195, 1196, 1197, 1134, 1135, 1136, 1137, 1138, 1139, 1140, 1141, 1142,
    1143, 1144, 1145, 1146, 1147, 1148, 1149, 1150, 1151, 1152, 1153, 1154, 1155, 1156, 1157, 1158,
    1159, 1160, 1161, 1162, 1163, 1164, 1165, 1174, 1175, 1176, 1177, 1178, 1179, 1180, 1181, 1182,
    1183, 1184, 1185, 1186, 1187, 1188, 1189, 237, 965, 956, 51, 75, 71, 84, 151, 152, 153, 154,
    155, 156, 157, 158, 159, 160, 161, 162, 163, 164, 165, 166, 1132, 1133, 44, 50, 45, 46, 47, 48,
    49, 247, 248, 449, 450, 111, 112, 320, 321, 529, 423, 11, 965, 956, 55, 53, 51, 54, 52, 57, 58,
    59, 56, 60, 58, 20, 70, 91, 8, 0, 97, 94, 95, 101, 100, 98, 96, 106, 107, 102, 99, 103, 104,
    105, 57, 81, 69, 90, 58, 20, 70, 91, 51, 75, 71, 84, 55, 79, 67, 88, 53, 77, 65, 86, 54, 78,
    66, 87, 52, 76, 64, 85, 59, 82, 72, 92, 56, 80, 68, 89, 60, 83, 73, 93, 961, 962, 963, 964,
    952, 953, 954, 955, 241, 339, 940, 340, 950, 13, 14, 15, 16, 17, 19, 21, 973, 974, 22, 24, 18,
    23, 1117, 326, 60, 83, 73, 93, 344, 441, 725, 524, 525, 309, 310, 311, 312, 313, 315, 316, 977,
    978, 317, 319, 314, 318, 307, 1028, 267, 136, 137, 535, 57, 81, 69, 90, 58, 20, 70, 91, 51, 75,
    71, 84, 55, 79, 67, 88, 53, 77, 65, 86, 54, 78, 66, 87, 52, 76, 64, 85, 59, 82, 72, 92, 56, 80,
    68, 89, 60, 83, 73, 93, 961, 962, 963, 964, 952, 953, 954, 955, 8, 325, 327, 39, 267, 136, 137,
    535, 320, 321, 0, 37, 38, 140, 141, 142, 143, 144, 145, 146, 147, 148, 240, 241, 325, 416, 417,
    418, 579, 615, 616, 733, 884, 885, 886, 959, 960, 972, 1233, 1238, 97, 94, 95, 101, 100, 98,
    96, 106, 107, 102, 99, 103, 104, 105, 200, 1281, 203, 204, 205, 206, 207, 208, 209, 210, 211,
    212, 214, 213, 202, 1282, 201, 1279, 140, 141, 142, 416, 417, 611, 612, 613, 614, 615, 616,
    1238, 722, 37, 147, 148, 215, 216, 388, 389, 959, 960, 972, 1233, 145, 146, 143, 144, 1285, 97,
    94, 95, 101, 100, 98, 96, 106, 107, 102, 99, 103, 104, 105, 200, 1281, 203, 204, 205, 206, 207,
    208, 209, 210, 211, 212, 214, 213, 202, 1282, 201, 1279, 140, 141, 142, 416, 417, 611, 612,
    613, 614, 615, 616, 1238, 722, 37, 147, 148, 143, 1285, 959, 960, 972, 1233, 145, 146, 447, 55,
    53, 51, 54, 52, 57, 58, 59, 56, 60, 39, 41, 40, 26, 27, 28, 29, 30, 32, 33, 1228, 1229, 34, 31,
    35, 1118, 1123, 1, 2, 4, 6, 1074, 1241, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423, 608,
    537, 538, 539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550, 551, 552, 965, 956, 334,
    337, 1014, 39, 41, 42, 335, 336, 1115, 1262, 330, 1222, 443, 649, 115, 1088, 1102, 1, 2, 4, 6,
    1074, 1241, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423, 608, 537, 538, 539, 540, 541, 542,
    543, 544, 545, 546, 547, 548, 549, 550, 551, 552, 965, 956, 334, 337, 1014, 39, 41, 42, 335,
    336, 1115, 1262, 330, 1222, 443, 649, 115, 1088, 1102, 1254, 1250, 1242, 1259, 1260, 1246, 97,
    94, 95, 101, 100, 98, 96, 106, 107, 102, 99, 103, 104, 105, 151, 152, 153, 154, 155, 156, 157,
    158, 159, 160, 161, 162, 163, 164, 165, 166, 183, 184, 185, 186, 187, 188, 189, 190, 191, 192,
    193, 194, 195, 196, 197, 198, 167, 168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179,
    180, 181, 182, 417, 416, 735, 736, 737, 738, 739, 740, 741, 742, 743, 744, 745, 746, 747, 748,
    749, 750, 751, 36, 254, 255, 256, 257, 259, 260, 261, 991, 992, 262, 263, 264, 258, 269, 270,
    271, 272, 274, 275, 276, 993, 994, 277, 279, 273, 278, 512, 514, 510, 506, 508, 516, 518, 653,
    654, 655, 656, 657, 659, 660, 975, 976, 661, 663, 658, 662, 665, 678, 671, 666, 669, 670, 673,
    674, 675, 587, 588, 589, 716, 906, 668, 667, 907, 676, 902, 908, 905, 903, 909, 901, 913, 904,
    910, 912, 911, 1017, 1027, 1022, 1158, 1159, 1160, 1161, 1162, 1163, 1164, 1165, 1244, 1248,
    1256, 1252, 672, 664, 1075, 1079, 1084, 428, 1103, 1107, 1111, 1090, 1094, 1098, 183, 184, 185,
    186, 187, 188, 189, 190, 191, 192, 193, 194, 195, 196, 197, 198, 800, 801, 802, 803, 804, 805,
    806, 807, 808, 809, 810, 811, 812, 813, 814, 815, 200, 1281, 203, 204, 205, 206, 207, 208, 209,
    210, 211, 212, 214, 213, 202, 1282, 201, 39, 41, 55, 53, 51, 54, 52, 57, 58, 59, 56, 60, 1,
    610, 46, 48, 1132, 449, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 1234, 325, 327, 1117, 1117,
    335, 336, 335, 336, 391, 119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132,
    133, 134, 1223, 1224, 52, 76, 64, 85, 244, 455, 456, 457, 569, 571, 572, 985, 986, 573, 575,
    570, 574, 268, 448, 420, 421, 433, 534, 652, 584, 585, 586, 718, 892, 893, 894, 888, 895, 891,
    889, 896, 887, 900, 890, 897, 899, 898, 1015, 1026, 1023, 1150, 1151, 1152, 1153, 1154, 1155,
    1156, 1157, 1243, 1247, 1255, 1251, 422, 576, 1076, 1080, 1085, 427, 1104, 1108, 1112, 1091,
    1095, 1099, 167, 168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180, 181, 182,
    784, 785, 786, 787, 788, 789, 790, 791, 792, 793, 794, 795, 796, 797, 798, 799, 254, 255, 256,
    257, 259, 260, 261, 991, 992, 262, 263, 264, 258, 376, 377, 378, 379, 324, 1029, 1, 2, 4, 6,
    307, 1028, 1117, 38, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423, 1088, 1102, 328, 252, 1003,
    335, 1240, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423, 252, 330, 39, 41, 40, 9, 10, 1239,
    1240, 62, 1234, 1278, 8, 11, 423, 882, 881, 42, 43, 330, 1234, 9, 8, 11, 10, 423, 1239, 1240,
    62, 252, 39, 41, 40, 443, 443, 54, 78, 66, 87, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423,
    252, 965, 956, 336, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423, 252, 965, 956, 336, 252, 39,
    41, 40, 608, 537, 538, 539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550, 551, 552, 9,
    10, 1239, 1240, 62, 1234, 1278, 8, 11, 423, 252, 102, 326, 728, 9, 10, 1239, 1240, 62, 1234,
    1278, 8, 11, 423, 252, 330, 252, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423, 252, 9, 10,
    1239, 1240, 62, 1234, 1278, 8, 11, 423, 252, 965, 956, 336, 335, 252, 9, 10, 1239, 1240, 62,
    1234, 1278, 8, 11, 423, 252, 330, 1234, 252, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423,
    252, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423, 39, 41, 40, 728, 9, 10, 1239, 1240, 62,
    1234, 1278, 8, 11, 423, 252, 9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423, 252, 965, 956, 336,
    9, 10, 1239, 1240, 62, 1234, 1278, 8, 11, 423, 252, 965, 956, 336, 9, 10, 1239, 1240, 62, 1234,
    1278, 8, 11, 423, 252, 334, 335, 336, 1003, 97, 94, 95, 101, 100, 98, 96, 106, 107, 102, 99,
    103, 104, 105, 416, 417, 410, 345, 346, 411, 446, 1235, 1236, 713, 714, 882, 881, 608, 537,
    538, 539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550, 551, 552, 42, 369, 367, 371,
    372, 368, 365, 366, 981, 982, 373, 375, 370, 374, 580, 1174, 1175, 1176, 1177, 1178, 1179,
    1180, 1181, 608, 537, 538, 539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550, 551,
    552, 39, 41, 39, 41, 335, 336, 8, 9, 11, 10, 423, 1239, 8, 724, 9, 36, 147, 853, 854, 855, 856,
    857, 863, 864, 865, 866, 867, 873, 874, 875, 876, 877, 685, 683, 687, 688, 684, 419, 682, 983,
    984, 689, 691, 686, 690, 8, 11, 1068, 119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129,
    130, 131, 132, 133, 134, 119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132,
    133, 134, 873, 874, 875, 876, 877, 293, 294, 295, 296, 297, 298, 299, 300, 303, 304, 301, 305,
    302, 238, 339, 322, 341, 453, 254, 255, 256, 257, 259, 260, 261, 991, 992, 262, 263, 264, 258,
    269, 270, 271, 272, 274, 275, 276, 993, 994, 277, 279, 273, 278, 617, 618, 619, 620, 621, 622,
    623, 624, 625, 626, 627, 628, 629, 630, 631, 632, 633, 634, 635, 636, 637, 638, 639, 640, 641,
    642, 643, 644, 645, 646, 647, 648, 524, 525, 309, 310, 311, 312, 313, 315, 316, 977, 978, 317,
    319, 314, 318, 307, 1028, 329, 269, 270, 271, 272, 274, 275, 276, 993, 994, 277, 279, 273, 278,
    460, 461, 914, 915, 916, 917, 918, 919, 921, 922, 923, 924, 925, 926, 1016, 1024, 1030, 1245,
    1249, 1253, 1257, 920, 1077, 1081, 1086, 429, 1105, 1109, 1113, 1092, 1096, 1100, 952, 953,
    954, 955, 730, 958, 240, 241, 26, 27, 28, 29, 30, 32, 33, 1228, 1229, 34, 31, 35, 853, 854,
    855, 856, 857, 863, 864, 865, 866, 867, 873, 874, 875, 876, 877, 0, 884, 885, 462, 1283, 1284,
    477, 478, 479, 480, 481, 482, 483, 484, 485, 475, 464, 465, 466, 467, 468, 470, 471, 489, 490,
    491, 474, 492, 486, 487, 488, 883, 1009, 1010, 1011, 1012, 1266, 1267, 473, 469, 463, 476, 472,
    495, 496, 497, 498, 499, 501, 502, 987, 988, 503, 505, 500, 504, 324, 1029, 592, 593, 594, 595,
    596, 597, 598, 599, 600, 601, 602, 603, 604, 605, 606, 607, 1034, 1035, 1036, 1037, 1038, 1039,
    1040, 1041, 1042, 1043, 1044, 1045, 1046, 1047, 1048, 1049, 1050, 267, 136, 137, 535, 512, 514,
    510, 506, 508, 516, 518, 1206, 1207, 1208, 1209, 1210, 1211, 1212, 1213, 37, 38, 148, 239, 323,
    340, 342, 412, 413, 833, 969, 971, 1226, 1236, 507, 509, 511, 513, 515, 517, 519, 881, 139,
    325, 712, 713, 714, 1235, 927, 1117, 140, 141, 142, 143, 145, 146, 147, 200, 201, 202, 203,
    204, 205, 206, 207, 208, 209, 210, 211, 212, 213, 214, 215, 216, 238, 246, 251, 306, 322, 329,
    339, 341, 414, 415, 416, 417, 418, 434, 452, 453, 493, 494, 579, 611, 612, 613, 614, 615, 616,
    720, 721, 722, 723, 832, 951, 957, 959, 960, 966, 968, 970, 972, 1225, 1227, 1231, 1232, 1233,
    1237, 1238, 1271, 1280, 1281, 1282, 1285, 348, 424, 446, 526, 878, 1230, 1277, 1279, 144, 447,
    135, 578, 36, 441, 442, 725, 458, 726, 727, 995, 996, 199, 579, 1272, 997, 998, 213, 213, 335,
    336, 8, 325, 327, 10, 11, 495, 496, 497, 498, 499, 501, 502, 987, 988, 503, 505, 500, 504, 265,
    702, 703, 704, 705, 707, 708, 989, 990, 709, 711, 706, 710, 333, 695, 697, 698, 692, 693, 694,
    979, 980, 699, 701, 696, 700, 309, 310, 311, 312, 313, 315, 316, 977, 978, 317, 319, 314, 318,
    223, 224, 225, 226, 227, 228, 229, 230, 231, 232, 234, 235, 233, 653, 654, 655, 656, 657, 659,
    660, 975, 976, 661, 663, 658, 662, 244, 455, 456, 457, 569, 571, 572, 985, 986, 573, 575, 570,
    574, 369, 367, 371, 372, 368, 365, 366, 981, 982, 373, 375, 370, 374, 151, 152, 153, 154, 155,
    156, 157, 158, 159, 160, 161, 162, 163, 164, 165, 166, 592, 593, 594, 595, 596, 597, 598, 599,
    600, 601, 602, 603, 604, 605, 606, 607, 183, 184, 185, 186, 187, 188, 189, 190, 191, 192, 193,
    194, 195, 196, 197, 198, 167, 168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180,
    181, 182, 2, 2, 2, 2, 1, 2, 4, 3, 2, 2, 2, 1, 2, 1, 2, 41, 2, 41, 38, 36, 14, 23, 42, 28, 3,
    11, 27, 14, 7, 16, 23, 24, 25, 33, 35, 1, 15, 6, 4, 13, 34, 19, 5, 28, 11, 9, 3, 27, 31, 0, 39,
    7, 33, 35, 1, 17, 10, 18, 37, 8, 34, 40, 13, 26, 29, 12, 16, 20, 22, 19, 15, 32, 5, 24, 30, 25,
    6, 4, 21, 28, 11, 9, 3, 27, 31, 0, 39, 7, 33, 35, 1, 17, 10, 18, 37, 8, 34, 40, 13, 26, 29, 12,
    16, 20, 22, 19, 15, 32, 5, 24, 30, 25, 6, 4, 21, 28, 11, 9, 3, 27, 31, 0, 39, 7, 33, 35, 1, 17,
    10, 18, 37, 8, 34, 40, 13, 26, 29, 12, 16, 20, 22, 19, 15, 32, 5, 24, 30, 25, 6, 4, 21, 28, 11,
    9, 3, 27, 31, 0, 39, 7, 33, 35, 1, 17, 10, 18, 37, 8, 34, 40, 13, 26, 29, 12, 16, 20, 22, 19,
    15, 32, 5, 24, 30, 25, 6, 4, 21, 2, 41, 14, 23, 28, 11, 9, 3, 27, 31, 0, 39, 7, 33, 35, 1, 17,
    10, 18, 37, 8, 34, 40, 13, 26, 29, 12, 16, 20, 22, 19, 15, 32, 5, 24, 30, 25, 6, 4, 21, 34, 34,
    34, 34, 10, 2, 41, 32, 5, 42, 14, 21, 33, 35, 1, 15, 26, 6, 4, 25, 37, 24, 10, 12, 17, 29, 28,
    3, 11, 27, 9, 13, 18, 34, 20, 8, 30, 22, 31, 0, 36, 38, 7, 39, 19, 40, 16, 23, 28, 11, 9, 3,
    27, 31, 0, 39, 7, 33, 35, 1, 17, 10, 18, 37, 8, 34, 40, 13, 26, 29, 12, 16, 20, 22, 19, 15, 32,
    5, 24, 30, 25, 6, 4, 21, 2, 41, 14, 23, 2, 41, 38, 36, 14, 23, 42, 0, 2, 1, 3, 6, 32, 47, 35,
    13, 37, 42, 14, 46, 23, 26, 9, 40, 45, 39, 50, 20, 33, 31, 8, 38, 16, 5, 24, 27, 36, 44, 4, 7,
    10, 11, 12, 18, 19, 21, 25, 28, 29, 30, 34, 41, 43, 15, 0, 6, 5, 4, 1, 2, 7, 3, 0, 6, 5, 4, 1,
    2, 7, 3, 0, 0, 0, 0, 42, 44, 45, 43, 4, 5, 6, 7, 11, 12, 8, 9, 10, 16, 17, 18, 19, 20, 21, 13,
    14, 15, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 40, 41, 34, 27, 37,
    42, 43, 30, 29, 38, 1, 2, 3, 5, 6, 7, 8, 0, 4, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20,
    21, 22, 23, 25, 26, 27, 28, 29, 33, 34, 35, 36, 37, 39, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50,
    51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 24, 1, 2, 3, 5, 6, 7, 8, 0, 4, 9, 10, 11, 12, 13, 14,
    15, 16, 17, 18, 19, 20, 21, 22, 23, 25, 26, 27, 28, 29, 33, 34, 35, 36, 37, 39, 41, 42, 43, 44,
    45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 40, 38,
    // minecraft:point_of_interest_type tags:
    // acquirable_job_site (13), bee_home (2), village (15)
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 15, 16, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13,
    14,
];

static VANILLA_TAGS: [(&str, u32, u16); 773] = [
    ("minecraft:in_end", 0, 1),
    ("minecraft:in_nether", 1, 1),
    ("minecraft:in_overworld", 2, 4),
    ("minecraft:universal", 6, 1),
    ("minecraft:no_item_required", 7, 32),
    ("minecraft:pattern_item/bordure_indented", 39, 1),
    ("minecraft:pattern_item/creeper", 40, 1),
    ("minecraft:pattern_item/field_masoned", 41, 1),
    ("minecraft:pattern_item/flow", 42, 1),
    ("minecraft:pattern_item/flower", 43, 1),
    ("minecraft:pattern_item/globe", 44, 1),
    ("minecraft:pattern_item/guster", 45, 1),
    ("minecraft:pattern_item/mojang", 46, 1),
    ("minecraft:pattern_item/piglin", 47, 1),
    ("minecraft:pattern_item/skull", 48, 1),
    ("minecraft:always_hurts_ender_dragons", 49, 4),
    ("minecraft:always_kills_armor_stands", 53, 5),
    ("minecraft:always_most_significant_fall", 58, 1),
    ("minecraft:always_triggers_silverfish", 59, 1),
    ("minecraft:avoids_guardian_thorns", 60, 6),
    ("minecraft:burn_from_stepping", 66, 3),
    ("minecraft:burns_armor_stands", 69, 1),
    ("minecraft:bypasses_armor", 70, 19),
    ("minecraft:bypasses_cooldown", 89, 0),
    ("minecraft:bypasses_effects", 89, 1),
    ("minecraft:bypasses_enchantments", 90, 1),
    ("minecraft:bypasses_invulnerability", 91, 2),
    ("minecraft:bypasses_resistance", 93, 2),
    ("minecraft:bypasses_shield", 95, 30),
    ("minecraft:bypasses_wolf_armor", 125, 13),
    ("minecraft:can_break_armor_stand", 138, 4),
    ("minecraft:damages_helmet", 142, 3),
    ("minecraft:ignites_armor_stands", 145, 2),
    ("minecraft:is_drowning", 147, 1),
    ("minecraft:is_explosion", 148, 4),
    ("minecraft:is_fall", 152, 3),
    ("minecraft:is_fire", 155, 8),
    ("minecraft:is_freezing", 163, 1),
    ("minecraft:is_lightning", 164, 1),
    ("minecraft:is_player_attack", 165, 3),
    ("minecraft:is_projectile", 168, 8),
    ("minecraft:mace_smash", 176, 1),
    ("minecraft:no_anger", 177, 1),
    ("minecraft:no_impact", 178, 1),
    ("minecraft:no_knockback", 179, 30),
    ("minecraft:no_wolf_retaliation", 209, 1),
    ("minecraft:panic_causes", 210, 29),
    ("minecraft:panic_environmental_causes", 239, 8),
    ("minecraft:sulfur_cube_with_block_immune_to", 247, 27),
    ("minecraft:witch_resistant_to", 274, 4),
    ("minecraft:wither_immune_to", 278, 1),
    ("minecraft:accepts_iron_golem_gift", 279, 1),
    ("minecraft:aquatic", 280, 14),
    ("minecraft:arrows", 294, 2),
    ("minecraft:arthropod", 296, 5),
    ("minecraft:axolotl_always_hostiles", 301, 3),
    ("minecraft:axolotl_hunt_targets", 304, 7),
    ("minecraft:beehive_inhabitors", 311, 1),
    ("minecraft:boat", 312, 11),
    ("minecraft:burn_in_daylight", 323, 10),
    ("minecraft:can_breathe_under_water", 333, 32),
    ("minecraft:can_equip_harness", 365, 1),
    ("minecraft:can_equip_saddle", 366, 11),
    ("minecraft:can_float_while_ridden", 377, 6),
    ("minecraft:can_turn_in_boats", 383, 1),
    ("minecraft:can_wear_horse_armor", 384, 2),
    ("minecraft:can_wear_nautilus_armor", 386, 2),
    ("minecraft:candidate_for_iron_golem_gift", 388, 2),
    ("minecraft:cannot_be_age_locked", 390, 3),
    ("minecraft:cannot_be_dismounted_by_item_usage", 393, 1),
    ("minecraft:cannot_be_pushed_onto_boats", 394, 14),
    ("minecraft:deflects_projectiles", 408, 1),
    ("minecraft:dismounts_underwater", 409, 13),
    ("minecraft:fall_damage_immune", 422, 18),
    ("minecraft:followable_friendly_mobs", 440, 25),
    ("minecraft:freeze_hurts_extra_types", 465, 3),
    ("minecraft:freeze_immune_entity_types", 468, 4),
    ("minecraft:frog_food", 472, 2),
    ("minecraft:ignores_poison_and_regen", 474, 17),
    ("minecraft:illager", 491, 4),
    ("minecraft:illager_friends", 495, 4),
    ("minecraft:immune_to_infested", 499, 1),
    ("minecraft:immune_to_oozing", 500, 1),
    ("minecraft:impact_projectiles", 501, 12),
    ("minecraft:inverted_healing_and_harm", 513, 17),
    ("minecraft:nautilus_hostiles", 530, 1),
    ("minecraft:no_anger_from_wind_charge", 531, 9),
    ("minecraft:non_controlling_rider", 540, 3),
    ("minecraft:not_affected_by_geysers", 543, 1),
    ("minecraft:not_scary_for_pufferfish", 544, 14),
    ("minecraft:powder_snow_walkable_mobs", 558, 4),
    ("minecraft:raiders", 562, 6),
    ("minecraft:redirectable_projectile", 568, 3),
    ("minecraft:sensitive_to_bane_of_arthropods", 571, 5),
    ("minecraft:sensitive_to_impaling", 576, 14),
    ("minecraft:sensitive_to_smite", 590, 17),
    ("minecraft:skeletons", 607, 6),
    ("minecraft:undead", 613, 17),
    ("minecraft:wither_friends", 630, 17),
    ("minecraft:zombies", 647, 9),
    ("minecraft:acacia_logs", 656, 4),
    ("minecraft:anvil", 660, 3),
    ("minecraft:armadillo_food", 663, 1),
    ("minecraft:arrows", 664, 3),
    ("minecraft:axes", 667, 7),
    ("minecraft:axolotl_food", 674, 1),
    ("minecraft:bamboo_blocks", 675, 2),
    ("minecraft:banners", 677, 16),
    ("minecraft:bars", 693, 9),
    ("minecraft:beacon_payment_items", 702, 5),
    ("minecraft:beds", 707, 16),
    ("minecraft:bee_food", 723, 29),
    ("minecraft:birch_logs", 752, 4),
    ("minecraft:boats", 756, 22),
    ("minecraft:book_cloning_target", 778, 1),
    ("minecraft:bookshelf_books", 779, 5),
    ("minecraft:breaks_decorated_pots", 784, 37),
    ("minecraft:brewing_potion_inputs", 821, 4),
    ("minecraft:bundles", 825, 17),
    ("minecraft:buttons", 842, 15),
    ("minecraft:camel_food", 857, 1),
    ("minecraft:camel_husk_food", 858, 1),
    ("minecraft:candles", 859, 17),
    ("minecraft:cat_collar_dyes", 876, 16),
    ("minecraft:cat_food", 892, 2),
    ("minecraft:cauldron_can_remove_dye", 894, 6),
    ("minecraft:chains", 900, 9),
    ("minecraft:cherry_logs", 909, 4),
    ("minecraft:chest_armor", 913, 7),
    ("minecraft:chest_boats", 920, 11),
    ("minecraft:chicken_food", 931, 6),
    ("minecraft:clonable_maps", 937, 17),
    ("minecraft:cluster_max_harvestables", 954, 7),
    ("minecraft:coal_ores", 961, 2),
    ("minecraft:coals", 963, 2),
    ("minecraft:compasses", 965, 2),
    ("minecraft:completes_find_tree_tutorial", 967, 64),
    ("minecraft:concrete", 1031, 16),
    ("minecraft:concrete_powders", 1047, 16),
    ("minecraft:concrete_slabs", 1063, 16),
    ("minecraft:concrete_stairs", 1079, 16),
    ("minecraft:copper", 1095, 8),
    ("minecraft:copper_chests", 1103, 8),
    ("minecraft:copper_golem_statues", 1111, 8),
    ("minecraft:copper_ores", 1119, 2),
    ("minecraft:copper_tool_materials", 1121, 1),
    ("minecraft:cow_food", 1122, 1),
    ("minecraft:creeper_drop_music_discs", 1123, 12),
    ("minecraft:creeper_igniters", 1135, 2),
    ("minecraft:crimson_stems", 1137, 4),
    ("minecraft:cushions", 1141, 16),
    ("minecraft:dampens_vibrations", 1157, 64),
    ("minecraft:dark_oak_logs", 1221, 4),
    ("minecraft:decorated_pot_ingredients", 1225, 24),
    ("minecraft:decorated_pot_sherds", 1249, 23),
    ("minecraft:diamond_ores", 1272, 2),
    ("minecraft:diamond_tool_materials", 1274, 1),
    ("minecraft:dirt", 1275, 3),
    ("minecraft:doors", 1278, 22),
    ("minecraft:douses_campfires", 1300, 7),
    ("minecraft:drowned_preferred_weapons", 1307, 1),
    ("minecraft:duplicates_allays", 1308, 1),
    ("minecraft:dyes", 1309, 16),
    ("minecraft:eggs", 1325, 3),
    ("minecraft:emerald_ores", 1328, 2),
    ("minecraft:enchantable/armor", 1330, 29),
    ("minecraft:enchantable/bow", 1359, 1),
    ("minecraft:enchantable/chest_armor", 1360, 7),
    ("minecraft:enchantable/crossbow", 1367, 1),
    ("minecraft:enchantable/durability", 1368, 83),
    ("minecraft:enchantable/equippable", 1451, 38),
    ("minecraft:enchantable/fire_aspect", 1489, 15),
    ("minecraft:enchantable/fishing", 1504, 1),
    ("minecraft:enchantable/foot_armor", 1505, 7),
    ("minecraft:enchantable/head_armor", 1512, 8),
    ("minecraft:enchantable/leg_armor", 1520, 7),
    ("minecraft:enchantable/lunge", 1527, 7),
    ("minecraft:enchantable/mace", 1534, 1),
    ("minecraft:enchantable/melee_weapon", 1535, 14),
    ("minecraft:enchantable/mining", 1549, 29),
    ("minecraft:enchantable/mining_loot", 1578, 28),
    ("minecraft:enchantable/sharp_weapon", 1606, 21),
    ("minecraft:enchantable/sweeping", 1627, 7),
    ("minecraft:enchantable/trident", 1634, 1),
    ("minecraft:enchantable/vanishing", 1635, 92),
    ("minecraft:enchantable/weapon", 1727, 22),
    ("minecraft:extendable_maps", 1749, 1),
    ("minecraft:fence_gates", 1750, 13),
    ("minecraft:fences", 1763, 14),
    ("minecraft:fishes", 1777, 6),
    ("minecraft:flowers", 1783, 31),
    ("minecraft:foot_armor", 1814, 7),
    ("minecraft:fox_food", 1821, 2),
    ("minecraft:freeze_immune_wearables", 1823, 5),
    ("minecraft:frog_food", 1828, 1),
    ("minecraft:furnace_fuel_bottom_takeable", 1829, 2),
    ("minecraft:furnace_minecart_fuel", 1831, 2),
    ("minecraft:gaze_disguise_equipment", 1833, 1),
    ("minecraft:glazed_terracotta", 1834, 16),
    ("minecraft:goat_food", 1850, 1),
    ("minecraft:gold_ores", 1851, 3),
    ("minecraft:gold_tool_materials", 1854, 1),
    ("minecraft:grass_blocks", 1855, 3),
    ("minecraft:hanging_signs", 1858, 13),
    ("minecraft:happy_ghast_food", 1871, 1),
    ("minecraft:happy_ghast_tempt_items", 1872, 17),
    ("minecraft:harnesses", 1889, 16),
    ("minecraft:head_armor", 1905, 8),
    ("minecraft:hoes", 1913, 7),
    ("minecraft:hoglin_food", 1920, 1),
    ("minecraft:horse_food", 1921, 8),
    ("minecraft:horse_tempt_items", 1929, 3),
    ("minecraft:ignored_by_piglin_babies", 1932, 1),
    ("minecraft:iron_ores", 1933, 2),
    ("minecraft:iron_tool_materials", 1935, 1),
    ("minecraft:jungle_logs", 1936, 4),
    ("minecraft:lanterns", 1940, 10),
    ("minecraft:lapis_ores", 1950, 2),
    ("minecraft:leaves", 1952, 14),
    ("minecraft:lectern_books", 1966, 2),
    ("minecraft:leg_armor", 1968, 7),
    ("minecraft:lightning_rods", 1975, 8),
    ("minecraft:llama_food", 1983, 2),
    ("minecraft:llama_tempt_items", 1985, 1),
    ("minecraft:logs", 1986, 48),
    ("minecraft:logs_that_burn", 2034, 40),
    ("minecraft:loom_dyes", 2074, 16),
    ("minecraft:loom_patterns", 2090, 10),
    ("minecraft:mangrove_logs", 2100, 4),
    ("minecraft:map_invisibility_equipment", 2104, 1),
    ("minecraft:meat", 2105, 11),
    ("minecraft:metal_nuggets", 2116, 3),
    ("minecraft:moss_blocks", 2119, 2),
    ("minecraft:mud", 2121, 2),
    ("minecraft:mushrooms", 2123, 3),
    ("minecraft:nautilus_bucket_food", 2126, 4),
    ("minecraft:nautilus_food", 2130, 10),
    ("minecraft:nautilus_taming_items", 2140, 2),
    ("minecraft:netherite_tool_materials", 2142, 1),
    ("minecraft:non_flammable_wood", 2143, 32),
    ("minecraft:noteblock_top_instruments", 2175, 7),
    ("minecraft:oak_logs", 2182, 4),
    ("minecraft:ocelot_food", 2186, 2),
    ("minecraft:ores", 2188, 18),
    ("minecraft:pale_oak_logs", 2206, 4),
    ("minecraft:panda_eats_from_ground", 2210, 2),
    ("minecraft:panda_food", 2212, 1),
    ("minecraft:parrot_food", 2213, 6),
    ("minecraft:parrot_poisonous_food", 2219, 1),
    ("minecraft:pickaxes", 2220, 7),
    ("minecraft:pig_food", 2227, 3),
    ("minecraft:piglin_food", 2230, 2),
    ("minecraft:piglin_loved", 2232, 28),
    ("minecraft:piglin_preferred_weapons", 2260, 2),
    ("minecraft:piglin_repellents", 2262, 3),
    ("minecraft:piglin_safe_armor", 2265, 4),
    ("minecraft:pillager_preferred_weapons", 2269, 1),
    ("minecraft:planks", 2270, 13),
    ("minecraft:poplar_logs", 2283, 4),
    ("minecraft:rabbit_food", 2287, 3),
    ("minecraft:rails", 2290, 4),
    ("minecraft:redstone_ores", 2294, 2),
    ("minecraft:repairs_chain_armor", 2296, 1),
    ("minecraft:repairs_copper_armor", 2297, 1),
    ("minecraft:repairs_diamond_armor", 2298, 1),
    ("minecraft:repairs_gold_armor", 2299, 1),
    ("minecraft:repairs_iron_armor", 2300, 1),
    ("minecraft:repairs_leather_armor", 2301, 1),
    ("minecraft:repairs_netherite_armor", 2302, 1),
    ("minecraft:repairs_turtle_helmet", 2303, 1),
    ("minecraft:repairs_wolf_armor", 2304, 1),
    ("minecraft:sand", 2305, 3),
    ("minecraft:saplings", 2308, 12),
    ("minecraft:shearable_from_copper_golem", 2320, 1),
    ("minecraft:sheep_food", 2321, 1),
    ("minecraft:shovels", 2322, 7),
    ("minecraft:shulker_boxes", 2329, 17),
    ("minecraft:signs", 2346, 13),
    ("minecraft:skeleton_preferred_weapons", 2359, 1),
    ("minecraft:skulls", 2360, 7),
    ("minecraft:slabs", 2367, 101),
    ("minecraft:small_flowers", 2468, 17),
    ("minecraft:smelts_to_glass", 2485, 2),
    ("minecraft:sniffer_food", 2487, 1),
    ("minecraft:soul_fire_base_blocks", 2488, 2),
    ("minecraft:spears", 2490, 7),
    ("minecraft:spruce_logs", 2497, 4),
    ("minecraft:stairs", 2501, 97),
    ("minecraft:stone_bricks", 2598, 4),
    ("minecraft:stone_buttons", 2602, 2),
    ("minecraft:stone_crafting_materials", 2604, 3),
    ("minecraft:stone_tool_materials", 2607, 3),
    ("minecraft:strider_food", 2610, 1),
    ("minecraft:strider_tempt_items", 2611, 2),
    ("minecraft:sulfur_cube_archetype/bouncy", 2613, 64),
    ("minecraft:sulfur_cube_archetype/explosive", 2677, 1),
    ("minecraft:sulfur_cube_archetype/fast_flat", 2678, 26),
    ("minecraft:sulfur_cube_archetype/fast_sliding", 2704, 3),
    ("minecraft:sulfur_cube_archetype/high_resistance", 2707, 2),
    ("minecraft:sulfur_cube_archetype/hot", 2709, 1),
    ("minecraft:sulfur_cube_archetype/light", 2710, 16),
    ("minecraft:sulfur_cube_archetype/regular", 2726, 27),
    ("minecraft:sulfur_cube_archetype/slow_bouncy", 2753, 145),
    ("minecraft:sulfur_cube_archetype/slow_flat", 2898, 46),
    ("minecraft:sulfur_cube_archetype/slow_sliding", 2944, 7),
    ("minecraft:sulfur_cube_archetype/sticky", 2951, 1),
    ("minecraft:sulfur_cube_food", 2952, 1),
    ("minecraft:sulfur_cube_swallowable", 2953, 339),
    ("minecraft:swords", 3292, 7),
    ("minecraft:terracotta", 3299, 17),
    ("minecraft:trapdoors", 3316, 22),
    ("minecraft:trim_materials", 3338, 11),
    ("minecraft:trimmable_armor", 3349, 29),
    ("minecraft:turtle_food", 3378, 1),
    ("minecraft:villager_picks_up", 3379, 9),
    ("minecraft:villager_plantable_seeds", 3388, 6),
    ("minecraft:walls", 3394, 32),
    ("minecraft:warped_stems", 3426, 4),
    ("minecraft:wart_blocks", 3430, 2),
    ("minecraft:wither_skeleton_disliked_weapons", 3432, 2),
    ("minecraft:wolf_collar_dyes", 3434, 16),
    ("minecraft:wolf_food", 3450, 18),
    ("minecraft:wooden_buttons", 3468, 13),
    ("minecraft:wooden_doors", 3481, 13),
    ("minecraft:wooden_fences", 3494, 13),
    ("minecraft:wooden_pressure_plates", 3507, 13),
    ("minecraft:wooden_shelves", 3520, 13),
    ("minecraft:wooden_slabs", 3533, 13),
    ("minecraft:wooden_stairs", 3546, 13),
    ("minecraft:wooden_tool_materials", 3559, 13),
    ("minecraft:wooden_trapdoors", 3572, 13),
    ("minecraft:wool", 3585, 16),
    ("minecraft:wool_carpets", 3601, 16),
    ("minecraft:wool_slabs", 3617, 16),
    ("minecraft:wool_stairs", 3633, 16),
    ("minecraft:zombie_horse_food", 3649, 1),
    ("minecraft:allows_surface_slime_spawns", 3650, 2),
    (
        "minecraft:allows_tropical_fish_spawns_at_any_height",
        3652,
        1,
    ),
    (
        "minecraft:has_structure/abandoned_camp_bamboo_jungle",
        3653,
        1,
    ),
    (
        "minecraft:has_structure/abandoned_camp_birch_forest",
        3654,
        1,
    ),
    (
        "minecraft:has_structure/abandoned_camp_cherry_grove",
        3655,
        1,
    ),
    (
        "minecraft:has_structure/abandoned_camp_dappled_forest",
        3656,
        1,
    ),
    (
        "minecraft:has_structure/abandoned_camp_flower_forest",
        3657,
        1,
    ),
    ("minecraft:has_structure/abandoned_camp_forest", 3658, 1),
    ("minecraft:has_structure/abandoned_camp_meadow", 3659, 1),
    (
        "minecraft:has_structure/abandoned_camp_old_growth_birch_forest",
        3660,
        1,
    ),
    (
        "minecraft:has_structure/abandoned_camp_old_growth_pine_taiga",
        3661,
        1,
    ),
    (
        "minecraft:has_structure/abandoned_camp_old_growth_spruce_taiga",
        3662,
        1,
    ),
    (
        "minecraft:has_structure/abandoned_camp_pale_garden",
        3663,
        1,
    ),
    ("minecraft:has_structure/abandoned_camp_savanna", 3664, 1),
    (
        "minecraft:has_structure/abandoned_camp_snowy_taiga",
        3665,
        1,
    ),
    (
        "minecraft:has_structure/abandoned_camp_sparse_jungle",
        3666,
        1,
    ),
    ("minecraft:has_structure/abandoned_camp_swamp", 3667, 1),
    ("minecraft:has_structure/abandoned_camp_taiga", 3668, 1),
    (
        "minecraft:has_structure/abandoned_camp_windswept_forest",
        3669,
        1,
    ),
    (
        "minecraft:has_structure/abandoned_camp_wooded_badlands",
        3670,
        1,
    ),
    ("minecraft:has_structure/ancient_city", 3671, 1),
    ("minecraft:has_structure/bastion_remnant", 3672, 4),
    ("minecraft:has_structure/buried_treasure", 3676, 2),
    ("minecraft:has_structure/desert_pyramid", 3678, 1),
    ("minecraft:has_structure/end_city", 3679, 2),
    ("minecraft:has_structure/igloo", 3681, 3),
    ("minecraft:has_structure/jungle_temple", 3684, 2),
    ("minecraft:has_structure/mineshaft", 3686, 52),
    ("minecraft:has_structure/mineshaft_mesa", 3738, 3),
    ("minecraft:has_structure/nether_fortress", 3741, 5),
    ("minecraft:has_structure/nether_fossil", 3746, 1),
    ("minecraft:has_structure/ocean_monument", 3747, 4),
    ("minecraft:has_structure/ocean_ruin_cold", 3751, 6),
    ("minecraft:has_structure/ocean_ruin_warm", 3757, 3),
    ("minecraft:has_structure/pillager_outpost", 3760, 12),
    ("minecraft:has_structure/ruined_portal_desert", 3772, 1),
    ("minecraft:has_structure/ruined_portal_jungle", 3773, 3),
    ("minecraft:has_structure/ruined_portal_mountain", 3776, 15),
    ("minecraft:has_structure/ruined_portal_nether", 3791, 5),
    ("minecraft:has_structure/ruined_portal_ocean", 3796, 9),
    ("minecraft:has_structure/ruined_portal_standard", 3805, 25),
    ("minecraft:has_structure/ruined_portal_swamp", 3830, 2),
    ("minecraft:has_structure/shipwreck", 3832, 9),
    ("minecraft:has_structure/shipwreck_beached", 3841, 2),
    ("minecraft:has_structure/stronghold", 3843, 56),
    ("minecraft:has_structure/swamp_hut", 3899, 1),
    ("minecraft:has_structure/trail_ruins", 3900, 6),
    ("minecraft:has_structure/trial_chambers", 3906, 55),
    ("minecraft:has_structure/village_desert", 3961, 1),
    ("minecraft:has_structure/village_plains", 3962, 2),
    ("minecraft:has_structure/village_savanna", 3964, 1),
    ("minecraft:has_structure/village_snowy", 3965, 1),
    ("minecraft:has_structure/village_taiga", 3966, 1),
    ("minecraft:has_structure/woodland_mansion", 3967, 2),
    ("minecraft:is_badlands", 3969, 3),
    ("minecraft:is_beach", 3972, 2),
    ("minecraft:is_deep_ocean", 3974, 4),
    ("minecraft:is_end", 3978, 5),
    ("minecraft:is_forest", 3983, 8),
    ("minecraft:is_hill", 3991, 3),
    ("minecraft:is_jungle", 3994, 3),
    ("minecraft:is_mountain", 3997, 6),
    ("minecraft:is_nether", 4003, 5),
    ("minecraft:is_ocean", 4008, 9),
    ("minecraft:is_overworld", 4017, 56),
    ("minecraft:is_river", 4073, 2),
    ("minecraft:is_savanna", 4075, 3),
    ("minecraft:is_taiga", 4078, 4),
    ("minecraft:mineshaft_blocking", 4082, 1),
    ("minecraft:more_frequent_drowned_spawns", 4083, 2),
    ("minecraft:polar_bears_spawn_on_alternate_blocks", 4085, 2),
    ("minecraft:produces_corals_from_bonemeal", 4087, 1),
    ("minecraft:reduce_water_ambient_spawns", 4088, 2),
    ("minecraft:required_ocean_monument_surrounding", 4090, 11),
    ("minecraft:spawns_cold_variant_farm_animals", 4101, 27),
    ("minecraft:spawns_cold_variant_frogs", 4128, 17),
    ("minecraft:spawns_coral_variant_zombie_nautilus", 4145, 1),
    ("minecraft:spawns_gold_rabbits", 4146, 1),
    ("minecraft:spawns_snow_foxes", 4147, 10),
    ("minecraft:spawns_warm_variant_farm_animals", 4157, 19),
    ("minecraft:spawns_warm_variant_frogs", 4176, 17),
    ("minecraft:spawns_white_rabbits", 4193, 10),
    ("minecraft:stronghold_biased_to", 4203, 38),
    ("minecraft:water_on_map_outlines", 4241, 13),
    ("minecraft:without_wandering_trader_spawns", 4254, 1),
    ("minecraft:without_zombie_sieges", 4255, 1),
    ("minecraft:acacia_logs", 4256, 4),
    ("minecraft:air", 4260, 3),
    ("minecraft:all_hanging_signs", 4263, 26),
    ("minecraft:all_signs", 4289, 52),
    ("minecraft:ancient_city_replaceable", 4341, 12),
    ("minecraft:animals_spawnable_on", 4353, 1),
    ("minecraft:anvil", 4354, 3),
    ("minecraft:armadillo_spawnable_on", 4357, 10),
    ("minecraft:axolotls_spawnable_on", 4367, 1),
    ("minecraft:azalea_grows_on", 4368, 32),
    ("minecraft:azalea_root_replaceable", 4400, 39),
    ("minecraft:badlands_terracotta", 4439, 7),
    ("minecraft:bamboo_blocks", 4446, 2),
    ("minecraft:banners", 4448, 32),
    ("minecraft:bars", 4480, 9),
    ("minecraft:base_stone_nether", 4489, 3),
    ("minecraft:base_stone_overworld", 4492, 6),
    ("minecraft:bats_spawnable_on", 4498, 6),
    ("minecraft:beacon_base_blocks", 4504, 5),
    ("minecraft:beds", 4509, 16),
    ("minecraft:bee_attractive", 4525, 29),
    ("minecraft:bee_growables", 4554, 11),
    ("minecraft:beehives", 4565, 2),
    ("minecraft:beneath_bamboo_podzol_replaceable", 4567, 10),
    ("minecraft:beneath_tree_podzol_replaceable", 4577, 10),
    ("minecraft:birch_logs", 4587, 4),
    ("minecraft:blocks_dolphin_jump", 4591, 1000),
    ("minecraft:blocks_fluid_flow", 5591, 1026),
    ("minecraft:blocks_lava_fire_spread", 6617, 1000),
    ("minecraft:blocks_motion", 7617, 1000),
    ("minecraft:blocks_motion_in_heightmap", 8617, 1000),
    ("minecraft:blocks_motion_in_heightmap_no_leaves", 9617, 986),
    ("minecraft:blocks_motion_no_leaves", 10603, 986),
    ("minecraft:blocks_wind_charge_explosions", 11589, 2),
    ("minecraft:buttons", 11591, 15),
    ("minecraft:camel_sand_step_sound_blocks", 11606, 19),
    ("minecraft:camels_spawnable_on", 11625, 3),
    ("minecraft:campfires", 11628, 2),
    ("minecraft:can_glide_through", 11630, 7),
    ("minecraft:candle_cakes", 11637, 17),
    ("minecraft:candles", 11654, 17),
    ("minecraft:cannot_place_basalt_pillar_on", 11671, 10),
    ("minecraft:cannot_replace_below_tree_trunk", 11681, 8),
    ("minecraft:cannot_support_kelp", 11689, 1),
    ("minecraft:cannot_support_seagrass", 11690, 1),
    ("minecraft:cannot_support_snow_layer", 11691, 3),
    ("minecraft:cat_does_not_teleport_to", 11694, 11),
    ("minecraft:cats_can_lie_on", 11705, 16),
    ("minecraft:cats_can_sit_on", 11721, 18),
    ("minecraft:cauldrons", 11739, 4),
    ("minecraft:causes_continuous_geyser_eruptions", 11743, 1),
    ("minecraft:causes_periodic_geyser_eruptions", 11744, 1),
    ("minecraft:causes_suffocation", 11745, 1000),
    ("minecraft:cave_vines", 12745, 2),
    ("minecraft:ceiling_hanging_signs", 12747, 13),
    ("minecraft:chains", 12760, 9),
    ("minecraft:cherry_logs", 12769, 4),
    ("minecraft:climbable", 12773, 9),
    ("minecraft:coal_ores", 12782, 2),
    ("minecraft:combination_step_sound_blocks", 12784, 23),
    ("minecraft:completes_find_tree_tutorial", 12807, 64),
    ("minecraft:concrete", 12871, 16),
    ("minecraft:concrete_powders", 12887, 16),
    ("minecraft:concrete_slabs", 12903, 16),
    ("minecraft:concrete_stairs", 12919, 16),
    ("minecraft:conduit_effect_block", 12935, 4),
    ("minecraft:convertible_to_mud", 12939, 3),
    ("minecraft:copper", 12942, 8),
    ("minecraft:copper_chests", 12950, 8),
    ("minecraft:copper_golem_statues", 12958, 8),
    ("minecraft:copper_ores", 12966, 2),
    ("minecraft:coral_blocks", 12968, 5),
    ("minecraft:coral_plants", 12973, 5),
    ("minecraft:corals", 12978, 10),
    ("minecraft:crimson_stems", 12988, 4),
    ("minecraft:crops", 12992, 8),
    ("minecraft:crystal_sound_blocks", 13000, 2),
    ("minecraft:cushion_uses_collision_shape", 13002, 6),
    ("minecraft:dampens_vibrations", 13008, 64),
    ("minecraft:dangerous_for_teleportation", 13072, 11),
    ("minecraft:dark_oak_logs", 13083, 4),
    ("minecraft:deepslate_ore_replaceables", 13087, 1),
    ("minecraft:default_immune_to", 13088, 0),
    ("minecraft:diamond_ores", 13088, 2),
    ("minecraft:dirt", 13090, 3),
    ("minecraft:does_not_block_hoppers", 13093, 2),
    ("minecraft:doors", 13095, 22),
    ("minecraft:dragon_immune", 13117, 19),
    ("minecraft:dragon_transparent", 13136, 3),
    ("minecraft:dripstone_replaceable_blocks", 13139, 6),
    ("minecraft:edible_for_sheep", 13145, 4),
    ("minecraft:emerald_ores", 13149, 2),
    ("minecraft:enables_bubble_column_drag_down", 13151, 1),
    ("minecraft:enables_bubble_column_push_up", 13152, 1),
    ("minecraft:enchantment_power_provider", 13153, 1),
    ("minecraft:enchantment_power_transmitter", 13154, 30),
    ("minecraft:enderman_does_not_teleport_to", 13184, 12),
    ("minecraft:enderman_holdable", 13196, 45),
    ("minecraft:entities_can_teleport_to", 13241, 1000),
    ("minecraft:fall_damage_resetting", 14241, 11),
    ("minecraft:features_cannot_replace", 14252, 7),
    ("minecraft:fence_gates", 14259, 13),
    ("minecraft:fences", 14272, 14),
    ("minecraft:fire", 14286, 2),
    ("minecraft:flower_pots", 14288, 40),
    ("minecraft:flowers", 14328, 31),
    ("minecraft:forest_rock_can_place_on", 14359, 16),
    ("minecraft:fox_immune_to", 14375, 1),
    ("minecraft:foxes_spawnable_on", 14376, 5),
    ("minecraft:frog_prefer_jump_to", 14381, 2),
    ("minecraft:frogs_spawnable_on", 14383, 4),
    ("minecraft:geode_invalid_blocks", 14387, 6),
    ("minecraft:glazed_terracotta", 14393, 16),
    ("minecraft:goats_spawnable_on", 14409, 6),
    ("minecraft:gold_ores", 14415, 3),
    ("minecraft:grass_blocks", 14418, 3),
    ("minecraft:grows_crops", 14421, 1),
    ("minecraft:guarded_by_piglins", 14422, 35),
    ("minecraft:happy_ghast_avoids", 14457, 7),
    ("minecraft:height_specific_ore_replaceables", 14464, 1),
    ("minecraft:hoglin_repellents", 14465, 4),
    ("minecraft:huge_brown_mushroom_can_place_on", 14469, 12),
    ("minecraft:huge_red_mushroom_can_place_on", 14481, 12),
    ("minecraft:ice", 14493, 4),
    ("minecraft:ice_melts_when_destroyed_above", 14497, 1000),
    ("minecraft:ice_spike_replaceable", 15497, 12),
    ("minecraft:impermeable", 15509, 19),
    ("minecraft:incorrect_for_copper_tool", 15528, 17),
    ("minecraft:incorrect_for_diamond_tool", 15545, 0),
    ("minecraft:incorrect_for_gold_tool", 15545, 108),
    ("minecraft:incorrect_for_iron_tool", 15653, 5),
    ("minecraft:incorrect_for_netherite_tool", 15658, 0),
    ("minecraft:incorrect_for_stone_tool", 15658, 17),
    ("minecraft:incorrect_for_wooden_tool", 15675, 108),
    ("minecraft:infiniburn_end", 15783, 3),
    ("minecraft:infiniburn_nether", 15786, 2),
    ("minecraft:infiniburn_overworld", 15788, 2),
    ("minecraft:inside_step_sound_blocks", 15790, 8),
    ("minecraft:invalid_spawn_inside", 15798, 2),
    ("minecraft:iron_ores", 15800, 2),
    ("minecraft:jungle_logs", 15802, 4),
    ("minecraft:lanterns", 15806, 10),
    ("minecraft:lapis_ores", 15816, 2),
    ("minecraft:lava_pool_stone_cannot_replace", 15818, 69),
    ("minecraft:leaves", 15887, 14),
    ("minecraft:lightning_rods", 15901, 8),
    ("minecraft:logs", 15909, 48),
    ("minecraft:logs_that_burn", 15957, 40),
    ("minecraft:lush_ground_replaceable", 15997, 21),
    ("minecraft:maintains_farmland", 16018, 25),
    ("minecraft:mangrove_logs", 16043, 4),
    ("minecraft:mangrove_logs_can_grow_through", 16047, 8),
    ("minecraft:mangrove_roots_can_grow_through", 16055, 7),
    ("minecraft:mineable/axe", 16062, 304),
    ("minecraft:mineable/hoe", 16366, 33),
    ("minecraft:mineable/pickaxe", 16399, 542),
    ("minecraft:mineable/shovel", 16941, 36),
    ("minecraft:mob_interactable_doors", 16977, 21),
    ("minecraft:mooshrooms_spawnable_on", 16998, 1),
    ("minecraft:moss_blocks", 16999, 2),
    ("minecraft:moss_replaceable", 17001, 18),
    ("minecraft:mud", 17019, 2),
    ("minecraft:needs_diamond_tool", 17021, 5),
    ("minecraft:needs_iron_tool", 17026, 12),
    ("minecraft:needs_stone_tool", 17038, 91),
    ("minecraft:nether_portal_frame", 17129, 1),
    ("minecraft:nylium", 17130, 2),
    ("minecraft:oak_logs", 17132, 4),
    ("minecraft:occludes_vibration_signals", 17136, 16),
    ("minecraft:ores", 17152, 18),
    ("minecraft:overrides_mushroom_light_requirement", 17170, 4),
    ("minecraft:overworld_natural_logs", 17174, 10),
    ("minecraft:pale_oak_logs", 17184, 4),
    ("minecraft:parrots_spawnable_on", 17188, 64),
    ("minecraft:piglin_repellents", 17252, 5),
    ("minecraft:planks", 17257, 13),
    ("minecraft:polar_bear_immune_to", 17270, 1),
    ("minecraft:polar_bears_spawnable_on_alternate", 17271, 1),
    ("minecraft:poplar_logs", 17272, 4),
    ("minecraft:portals", 17276, 3),
    ("minecraft:pressure_plates", 17279, 17),
    ("minecraft:prevent_mob_spawning_inside", 17296, 4),
    ("minecraft:prevents_nearby_leaf_decay", 17300, 48),
    ("minecraft:rabbits_spawnable_on", 17348, 4),
    ("minecraft:rails", 17352, 4),
    ("minecraft:redstone_ores", 17356, 2),
    ("minecraft:replaceable", 17358, 30),
    ("minecraft:replaceable_by_mushrooms", 17388, 61),
    ("minecraft:replaceable_by_trees", 17449, 57),
    ("minecraft:required_for_poplar_leaf_ambience", 17506, 10),
    ("minecraft:sand", 17516, 3),
    ("minecraft:saplings", 17519, 12),
    ("minecraft:sculk_growth_inhibitors", 17531, 2),
    ("minecraft:sculk_replaceable", 17533, 52),
    ("minecraft:sculk_replaceable_world_gen", 17585, 58),
    ("minecraft:shears_extreme_breaking_speed", 17643, 14),
    ("minecraft:shears_major_breaking_speed", 17657, 48),
    ("minecraft:shears_minor_breaking_speed", 17705, 2),
    ("minecraft:shulker_boxes", 17707, 17),
    ("minecraft:shulker_does_not_teleport_to", 17724, 1),
    ("minecraft:signs", 17725, 26),
    ("minecraft:skulls", 17751, 7),
    ("minecraft:slabs", 17758, 101),
    ("minecraft:small_flowers", 17859, 17),
    ("minecraft:smelts_to_glass", 17876, 2),
    ("minecraft:snaps_goat_horn", 17878, 16),
    ("minecraft:sniffer_diggable_block", 17894, 9),
    ("minecraft:sniffer_egg_hatch_boost", 17903, 1),
    ("minecraft:snow", 17904, 3),
    ("minecraft:snow_golem_immune_to", 17907, 1),
    ("minecraft:soul_fire_base_blocks", 17908, 2),
    ("minecraft:soul_speed_blocks", 17910, 2),
    ("minecraft:speeds_up_zombie_villager_curing", 17912, 17),
    ("minecraft:speleothems", 17929, 2),
    ("minecraft:spruce_logs", 17931, 4),
    ("minecraft:stairs", 17935, 97),
    ("minecraft:standing_signs", 18032, 13),
    ("minecraft:stone_bricks", 18045, 4),
    ("minecraft:stone_buttons", 18049, 2),
    ("minecraft:stone_ore_replaceables", 18051, 4),
    ("minecraft:stone_pressure_plates", 18055, 2),
    ("minecraft:stray_immune_to", 18057, 1),
    ("minecraft:strider_warm_blocks", 18058, 1),
    ("minecraft:substrate_overworld", 18059, 10),
    ("minecraft:sulfur_spike_replaceable_blocks", 18069, 2),
    ("minecraft:support_override_cactus_flower", 18071, 2),
    ("minecraft:support_override_snow_layer", 18073, 3),
    ("minecraft:supports_azalea", 18076, 12),
    ("minecraft:supports_bamboo", 18088, 17),
    ("minecraft:supports_big_dripleaf", 18105, 11),
    ("minecraft:supports_cactus", 18116, 3),
    ("minecraft:supports_chorus_flower", 18119, 1),
    ("minecraft:supports_chorus_plant", 18120, 1),
    ("minecraft:supports_cocoa", 18121, 4),
    ("minecraft:supports_crimson_fungus", 18125, 14),
    ("minecraft:supports_crimson_roots", 18139, 14),
    ("minecraft:supports_crops", 18153, 1),
    ("minecraft:supports_dry_vegetation", 18154, 31),
    ("minecraft:supports_frogspawn", 18185, 0),
    ("minecraft:supports_hanging_mangrove_propagule", 18185, 1),
    ("minecraft:supports_lily_pad", 18186, 2),
    ("minecraft:supports_mangrove_propagule", 18188, 12),
    ("minecraft:supports_melon_stem", 18200, 1),
    ("minecraft:supports_melon_stem_fruit", 18201, 11),
    ("minecraft:supports_nether_sprouts", 18212, 14),
    ("minecraft:supports_nether_wart", 18226, 1),
    ("minecraft:supports_pumpkin_stem", 18227, 1),
    ("minecraft:supports_pumpkin_stem_fruit", 18228, 11),
    ("minecraft:supports_small_dripleaf", 18239, 2),
    ("minecraft:supports_stem_crops", 18241, 1),
    ("minecraft:supports_stem_fruit", 18242, 11),
    ("minecraft:supports_sugar_cane", 18253, 13),
    ("minecraft:supports_sugar_cane_adjacently", 18266, 1),
    ("minecraft:supports_vegetation", 18267, 11),
    ("minecraft:supports_warped_fungus", 18278, 14),
    ("minecraft:supports_warped_roots", 18292, 14),
    ("minecraft:supports_wither_rose", 18306, 14),
    ("minecraft:suppresses_bounce", 18320, 1),
    ("minecraft:sword_efficient", 18321, 25),
    ("minecraft:sword_instantly_mines", 18346, 2),
    ("minecraft:terracotta", 18348, 17),
    ("minecraft:trail_ruins_replaceable", 18365, 1),
    ("minecraft:trapdoors", 18366, 22),
    (
        "minecraft:triggers_ambient_desert_dry_vegetation_block_sounds",
        18388,
        19,
    ),
    (
        "minecraft:triggers_ambient_desert_sand_block_sounds",
        18407,
        2,
    ),
    (
        "minecraft:triggers_ambient_dried_ghast_block_sounds",
        18409,
        2,
    ),
    ("minecraft:turns_into_dirt_path", 18411, 6),
    ("minecraft:turns_into_farmland", 18417, 3),
    ("minecraft:uncarvable", 18420, 1),
    ("minecraft:underwater_bonemeals", 18421, 16),
    ("minecraft:unstable_bottom_center", 18437, 13),
    ("minecraft:valid_spawn", 18450, 2),
    ("minecraft:vibration_resonators", 18452, 1),
    ("minecraft:villager_babies_can_jump_on_bed", 18453, 16),
    ("minecraft:villagers_can_sleep_on_bed", 18469, 16),
    ("minecraft:wall_corals", 18485, 5),
    ("minecraft:wall_hanging_signs", 18490, 13),
    ("minecraft:wall_post_override", 18503, 81),
    ("minecraft:wall_signs", 18584, 13),
    ("minecraft:walls", 18597, 32),
    ("minecraft:warped_stems", 18629, 4),
    ("minecraft:wart_blocks", 18633, 2),
    ("minecraft:washed_away_by_fluids", 18635, 254),
    ("minecraft:wither_immune", 18889, 15),
    ("minecraft:wither_immune_to", 18904, 1),
    ("minecraft:wither_skeleton_immune_to", 18905, 1),
    ("minecraft:wither_summon_base_blocks", 18906, 2),
    ("minecraft:wolves_spawnable_on", 18908, 5),
    ("minecraft:wooden_buttons", 18913, 13),
    ("minecraft:wooden_doors", 18926, 13),
    ("minecraft:wooden_fences", 18939, 13),
    ("minecraft:wooden_pressure_plates", 18952, 13),
    ("minecraft:wooden_shelves", 18965, 13),
    ("minecraft:wooden_slabs", 18978, 13),
    ("minecraft:wooden_stairs", 18991, 13),
    ("minecraft:wooden_trapdoors", 19004, 13),
    ("minecraft:wool", 19017, 16),
    ("minecraft:wool_carpets", 19033, 16),
    ("minecraft:wool_slabs", 19049, 16),
    ("minecraft:wool_stairs", 19065, 16),
    ("minecraft:axolotl_tries_to_find", 19081, 1),
    ("minecraft:bubble_column_can_occupy", 19082, 1),
    ("minecraft:dolphin_tries_to_find", 19083, 1),
    ("minecraft:entity_floatable", 19084, 2),
    ("minecraft:frog_tries_to_find_land_near", 19086, 1),
    ("minecraft:lava", 19087, 2),
    ("minecraft:supports_frogspawn", 19089, 1),
    ("minecraft:supports_lily_pad", 19090, 1),
    ("minecraft:supports_sugar_cane_adjacently", 19091, 2),
    ("minecraft:water", 19093, 2),
    ("minecraft:curse", 19095, 2),
    ("minecraft:double_trade_price", 19097, 7),
    ("minecraft:exclusive_set/armor", 19104, 4),
    ("minecraft:exclusive_set/boots", 19108, 2),
    ("minecraft:exclusive_set/bow", 19110, 2),
    ("minecraft:exclusive_set/crossbow", 19112, 2),
    ("minecraft:exclusive_set/damage", 19114, 6),
    ("minecraft:exclusive_set/mining", 19120, 2),
    ("minecraft:exclusive_set/riptide", 19122, 2),
    ("minecraft:in_enchanting_table", 19124, 36),
    ("minecraft:non_treasure", 19160, 36),
    ("minecraft:on_mob_spawn_equipment", 19196, 36),
    ("minecraft:on_random_loot", 19232, 40),
    ("minecraft:on_traded_equipment", 19272, 36),
    ("minecraft:prevents_bee_spawns_when_mining", 19308, 1),
    ("minecraft:prevents_decorated_pot_shattering", 19309, 1),
    ("minecraft:prevents_ice_melting", 19310, 1),
    ("minecraft:prevents_infested_spawns", 19311, 1),
    ("minecraft:smelts_loot", 19312, 1),
    ("minecraft:tooltip_order", 19313, 43),
    ("minecraft:tradeable", 19356, 40),
    ("minecraft:treasure", 19396, 7),
    ("minecraft:placeable", 19403, 47),
    ("minecraft:goat_horns", 19450, 8),
    ("minecraft:regular_goat_horns", 19458, 4),
    ("minecraft:screaming_goat_horns", 19462, 4),
    ("minecraft:douses_fire", 19466, 1),
    ("minecraft:extinguishes_entities", 19467, 1),
    ("minecraft:hurts_water_sensitive_entities", 19468, 1),
    ("minecraft:rehydrates_axolotls", 19469, 1),
    ("minecraft:tradeable", 19470, 41),
    ("minecraft:allay_can_listen", 19511, 1),
    ("minecraft:ignore_vibrations_sneaking", 19512, 6),
    ("minecraft:shrieker_can_listen", 19518, 1),
    ("minecraft:vibrations", 19519, 56),
    ("minecraft:warden_can_listen", 19575, 57),
    ("minecraft:pause_screen_additions", 19632, 0),
    ("minecraft:quick_actions", 19632, 0),
    ("minecraft:acquirable_job_site", 19632, 13),
    ("minecraft:bee_home", 19645, 2),
    ("minecraft:village", 19647, 15),
];

/// Resolve a holder tag against the same static registry projection sent at login.
pub fn vanilla_tag_contains(registry: &str, tag: &str, id: i32) -> bool {
    let Ok(id) = u16::try_from(id) else {
        return false;
    };
    let Some(&(_, start, end)) = VANILLA_TAG_GROUPS
        .iter()
        .find(|(name, _, _)| *name == registry)
    else {
        return false;
    };
    let Some(&(_, offset, len)) = VANILLA_TAGS[start..end]
        .iter()
        .find(|(name, _, _)| *name == tag || name.strip_prefix("minecraft:") == Some(tag))
    else {
        return false;
    };
    let start = offset as usize;
    VANILLA_TAG_MEMBERS[start..start + usize::from(len)].contains(&id)
}

const VANILLA_TAG_GROUPS: [(&str, usize, usize); 15] = [
    ("minecraft:timeline", 0, 4),
    ("minecraft:banner_pattern", 4, 15),
    ("minecraft:damage_type", 15, 51),
    ("minecraft:entity_type", 51, 100),
    ("minecraft:item", 100, 336),
    ("minecraft:worldgen/biome", 336, 422),
    ("minecraft:block", 422, 722),
    ("minecraft:fluid", 722, 732),
    ("minecraft:enchantment", 732, 754),
    ("minecraft:painting_variant", 754, 755),
    ("minecraft:instrument", 755, 758),
    ("minecraft:potion", 758, 763),
    ("minecraft:game_event", 763, 768),
    ("minecraft:dialog", 768, 770),
    ("minecraft:point_of_interest_type", 770, 773),
];

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_nbt::NbtLimits;

    fn test_limits() -> ExchangeLimits {
        ExchangeLimits {
            frame: FrameLimits {
                maximum_body_bytes: 8192,
                maximum_length_prefix_bytes: 3,
            },
            simple: ConfigurationLimits {
                maximum_payload_bytes: 4096,
                maximum_rest_bytes: 1024,
                maximum_cookie_bytes: 512,
                maximum_list_entries: 64,
            },
            nested: NestedLimits {
                maximum_payload_bytes: 4096,
                maximum_entries: 256,
                maximum_text_bytes: 4096,
                maximum_nbt_bytes: 512,
                maximum_nbt_nodes: 64,
                maximum_work_units: 100_000,
                nbt: NbtLimits {
                    maximum_bytes: 512,
                    maximum_depth: 8,
                    maximum_tags: 64,
                    maximum_collection_length: 64,
                    maximum_string_bytes: 256,
                },
            },
            maximum_plan_frames: 33,
            maximum_queued_bytes: 65_536,
            maximum_inbound_frames: 64,
            maximum_validation_work: 1_048_576,
        }
    }

    #[test]
    fn compressed_core_profile_reframes_offer_data_finish_and_decodes_inbound()
    -> Result<(), ExchangeError> {
        let uncompressed = ConfigurationExchange::new_core_profile(test_limits())?;
        let uncompressed_plan = uncompressed.output_plan();
        let mut exchange = uncompressed.with_compression_threshold(256)?;
        assert_eq!(exchange.compression_threshold(), Some(256));
        let compressed_plan = exchange.output_plan();
        assert_eq!(compressed_plan.finish_bytes, 3);
        assert!(compressed_plan.data_bytes < uncompressed_plan.data_bytes);

        let offer = exchange.peek_output().ok_or(ExchangeError::NoOutput)?;
        let offer_pkt = decode_compressed(offer, 256, test_limits().frame)
            .map_err(ExchangeError::Wire)?
            .ok_or(ExchangeError::InvalidPlan)?;
        assert_eq!(offer_pkt.id, 0x0f);
        assert_eq!(offer_pkt.consumed, offer.len());

        let offer_len = offer.len();
        exchange.consume_written(offer_len)?;
        assert_eq!(exchange.phase(), ExchangePhase::AwaitKnownPacks);

        let reply = encode_compressed(7, CORE_PACK, 256, test_limits().frame)
            .map_err(ExchangeError::Wire)?;
        assert_eq!(exchange.receive_consumed(&reply)?, Some(reply.len()));
        assert_eq!(exchange.phase(), ExchangePhase::SendingDataAndFinish);

        let data_len = exchange.peek_output().ok_or(ExchangeError::NoOutput)?.len();
        exchange.consume_written(data_len)?;
        let finish = exchange.peek_output().ok_or(ExchangeError::NoOutput)?;
        assert_eq!(finish, [2, 0, 3]);
        let finish_len = finish.len();
        exchange.consume_written(finish_len)?;
        assert_eq!(exchange.phase(), ExchangePhase::AwaitFinishAck);

        let ack =
            encode_compressed(3, &[], 256, test_limits().frame).map_err(ExchangeError::Wire)?;
        assert_eq!(exchange.receive_consumed(&ack)?, Some(ack.len()));
        assert_eq!(exchange.phase(), ExchangePhase::CandidateComplete);
        Ok(())
    }

    #[test]
    fn multiplayer_runtime_additions_append_damage_types_and_fluid_tags()
    -> Result<(), ExchangeError> {
        let mut exchange = ConfigurationExchange::new_core_profile(test_limits())?
            .with_multiplayer_runtime_additions()?
            .with_compression_threshold(256)?;
        let offer_len = exchange.peek_output().ok_or(ExchangeError::NoOutput)?.len();
        exchange.consume_written(offer_len)?;

        let reply = encode_compressed(7, CORE_PACK, 256, test_limits().frame)
            .map_err(ExchangeError::Wire)?;
        assert_eq!(exchange.receive_consumed(&reply)?, Some(reply.len()));

        let data = exchange.peek_output().ok_or(ExchangeError::NoOutput)?;
        let mut offset = 0_usize;
        let mut damage_entries: Vec<String> = Vec::new();
        let mut biome_entries: Vec<String> = Vec::new();
        let mut fluid_tags: Vec<(String, Vec<i32>)> = Vec::new();

        while offset < data.len() {
            let pkt = decode_compressed(&data[offset..], 256, test_limits().frame)
                .map_err(ExchangeError::Wire)?
                .ok_or(ExchangeError::InvalidPlan)?;
            offset += pkt.consumed;
            match pkt.id {
                0x07 => {
                    let mut r = Reader::new(&pkt.payload);
                    let reg = r
                        .string_utf8(StringLimits {
                            maximum_bytes: 128,
                            maximum_utf16_units: 128,
                        })
                        .map_err(ExchangeError::Wire)?;
                    let target = match reg {
                        "minecraft:damage_type" => Some(&mut damage_entries),
                        "minecraft:worldgen/biome" => Some(&mut biome_entries),
                        _ => None,
                    };
                    if let Some(entries) = target {
                        let count = r.varint().map_err(ExchangeError::Wire)?;
                        for _ in 0..count {
                            let name = r
                                .string_utf8(StringLimits {
                                    maximum_bytes: 128,
                                    maximum_utf16_units: 128,
                                })
                                .map_err(ExchangeError::Wire)?;
                            let has_nbt = r.take(1, 1).map_err(ExchangeError::Wire)?[0];
                            assert_eq!(has_nbt, 0);
                            entries.push(name.to_owned());
                        }
                        assert!(r.remaining().is_empty());
                    }
                }
                0x0e => {
                    let mut r = Reader::new(&pkt.payload);
                    let groups = r.varint().map_err(ExchangeError::Wire)?;
                    for _ in 0..groups {
                        let reg = r
                            .string_utf8(StringLimits {
                                maximum_bytes: 128,
                                maximum_utf16_units: 128,
                            })
                            .map_err(ExchangeError::Wire)?;
                        let tags_len = r.varint().map_err(ExchangeError::Wire)?;
                        for _ in 0..tags_len {
                            let tname = r
                                .string_utf8(StringLimits {
                                    maximum_bytes: 128,
                                    maximum_utf16_units: 128,
                                })
                                .map_err(ExchangeError::Wire)?;
                            let mlen = r.varint().map_err(ExchangeError::Wire)?;
                            let mut members = Vec::with_capacity(mlen as usize);
                            for _ in 0..mlen {
                                members.push(r.varint().map_err(ExchangeError::Wire)?);
                            }
                            if reg == "minecraft:fluid" {
                                fluid_tags.push((tname.to_owned(), members));
                            }
                        }
                    }
                    assert!(r.remaining().is_empty());
                }
                _ => {}
            }
        }

        assert_eq!(damage_entries.len(), 51);
        assert_eq!(
            damage_entries.first().map(String::as_str),
            Some("minecraft:in_fire")
        );
        assert_eq!(
            damage_entries.get(8).map(String::as_str),
            Some("minecraft:drown")
        );
        assert_eq!(
            damage_entries.get(15).map(String::as_str),
            Some("minecraft:generic")
        );
        assert_eq!(
            damage_entries.get(25).map(String::as_str),
            Some("minecraft:spear")
        );
        assert_eq!(
            damage_entries
                .get(PLAYER_ATTACK_DAMAGE_TYPE_ID as usize)
                .map(String::as_str),
            Some("minecraft:player_attack")
        );
        assert_eq!(
            damage_entries
                .get(MOB_ATTACK_DAMAGE_TYPE_ID as usize)
                .map(String::as_str),
            Some("minecraft:mob_attack")
        );
        assert_eq!(
            damage_entries.last().map(String::as_str),
            Some("minecraft:mace_smash")
        );

        assert_eq!(biome_entries.len(), 56);
        assert_eq!(
            biome_entries.first().map(String::as_str),
            Some("minecraft:plains")
        );
        assert_eq!(
            biome_entries.get(4).map(String::as_str),
            Some("minecraft:desert")
        );
        assert_eq!(
            biome_entries.get(54).map(String::as_str),
            Some("minecraft:deep_dark")
        );
        assert_eq!(
            biome_entries.get(55).map(String::as_str),
            Some("minecraft:sulfur_caves")
        );
        assert_eq!(multiplayer_biome_wire_id("minecraft:plains"), Some(0));
        assert_eq!(multiplayer_biome_wire_id("minecraft:desert"), Some(4));
        assert_eq!(
            multiplayer_biome_wire_id("minecraft:sulfur_caves"),
            Some(55)
        );

        assert_eq!(
            fluid_tags,
            vec![
                ("minecraft:water".to_owned(), vec![1, 2]),
                ("minecraft:lava".to_owned(), vec![3, 4]),
                ("minecraft:entity_floatable".to_owned(), vec![1, 2]),
            ]
        );

        let data_len = data.len();
        exchange.consume_written(data_len)?;
        let finish_len = exchange.peek_output().ok_or(ExchangeError::NoOutput)?.len();
        exchange.consume_written(finish_len)?;
        let ack =
            encode_compressed(3, &[], 256, test_limits().frame).map_err(ExchangeError::Wire)?;
        assert_eq!(exchange.receive_consumed(&ack)?, Some(ack.len()));
        assert_eq!(exchange.phase(), ExchangePhase::CandidateComplete);
        Ok(())
    }

    #[test]
    fn full_vanilla_runtime_additions_register_all_registries_and_tags() -> Result<(), ExchangeError>
    {
        let limits = ExchangeLimits::vanilla_full();
        let mut exchange = ConfigurationExchange::new_core_profile(limits)?
            .with_full_vanilla_runtime_additions()?;
        assert_eq!(exchange.phase(), ExchangePhase::SendingOffer);

        let mut registry_counts = std::collections::BTreeMap::<String, usize>::new();
        let mut tag_group_count = 0usize;

        let offer_len = exchange.peek_output().ok_or(ExchangeError::NoOutput)?.len();
        exchange.consume_written(offer_len)?;
        assert_eq!(exchange.phase(), ExchangePhase::AwaitKnownPacks);

        let reply = encode_uncompressed(7, CORE_PACK, limits.frame).map_err(ExchangeError::Wire)?;
        assert_eq!(exchange.receive_consumed(&reply)?, Some(reply.len()));
        assert_eq!(exchange.phase(), ExchangePhase::SendingDataAndFinish);

        let data = exchange
            .peek_output()
            .ok_or(ExchangeError::NoOutput)?
            .to_vec();
        let mut offset = 0usize;
        while offset < data.len() {
            let pkt = decode_uncompressed(&data[offset..], limits.frame)
                .map_err(ExchangeError::Wire)?
                .ok_or(ExchangeError::InvalidPlan)?;
            let mut reader = Reader::new(pkt.payload);
            match pkt.id {
                0x07 => {
                    let reg_id = reader
                        .string_utf8(StringLimits {
                            maximum_bytes: 256,
                            maximum_utf16_units: 256,
                        })
                        .map_err(ExchangeError::Wire)?
                        .to_owned();
                    let count = reader.varint().map_err(ExchangeError::Wire)? as usize;
                    registry_counts.insert(reg_id, count);
                }
                0x0e => {
                    let count = reader.varint().map_err(ExchangeError::Wire)? as usize;
                    tag_group_count += count;
                }
                _ => {}
            }
            offset += pkt.consumed;
        }
        exchange.consume_written(data.len())?;

        let finish_len = exchange.peek_output().ok_or(ExchangeError::NoOutput)?.len();
        exchange.consume_written(finish_len)?;
        assert_eq!(exchange.phase(), ExchangePhase::AwaitFinishAck);

        let ack = encode_uncompressed(3, &[], limits.frame).map_err(ExchangeError::Wire)?;
        assert_eq!(exchange.receive_consumed(&ack)?, Some(ack.len()));
        assert_eq!(exchange.phase(), ExchangePhase::CandidateComplete);

        assert_eq!(registry_counts.get("minecraft:dimension_type"), Some(&4));
        assert_eq!(registry_counts.get("minecraft:worldgen/biome"), Some(&67));
        assert_eq!(registry_counts.get("minecraft:damage_type"), Some(&51));
        assert_eq!(registry_counts.get("minecraft:enchantment"), Some(&43));
        assert_eq!(registry_counts.get("minecraft:banner_pattern"), Some(&43));
        assert_eq!(registry_counts.get("minecraft:trim_pattern"), Some(&18));
        assert_eq!(registry_counts.get("minecraft:trim_material"), Some(&11));
        assert_eq!(registry_counts.get("minecraft:painting_variant"), Some(&51));
        assert_eq!(registry_counts.get("minecraft:chat_type"), Some(&7));
        assert_eq!(registry_counts.get("minecraft:jukebox_song"), Some(&22));
        assert_eq!(registry_counts.get("minecraft:instrument"), Some(&8));
        assert_eq!(
            registry_counts.get("minecraft:decorated_pot_pattern"),
            Some(&23)
        );
        assert_eq!(registry_counts.get("minecraft:world_clock"), Some(&2));
        assert_eq!(registry_counts.get("minecraft:timeline"), Some(&4));
        assert_eq!(registry_counts.get("minecraft:test_environment"), Some(&1));
        assert_eq!(registry_counts.get("minecraft:test_instance"), Some(&1));
        assert_eq!(tag_group_count, 15);

        // Tight legacy test_limits (65KB) should reject full vanilla additions.
        let tight = ConfigurationExchange::new_core_profile(test_limits())?;
        assert!(tight.with_full_vanilla_runtime_additions().is_err());
        Ok(())
    }
}
