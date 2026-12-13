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

use ironleaf_model::tags::{VANILLA_TAG_GROUPS, VANILLA_TAG_MEMBERS, VANILLA_TAGS};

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
