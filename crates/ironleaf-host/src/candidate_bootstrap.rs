//! One original trusted-host bootstrap/action assembly; no network admission.
//! Ordered payload custody is not a verified client bootstrap or write receipt.
use crate::session_authority::{OwnedSliceAuthority, SessionAuthority};
use crate::{
    candidate_chunk::{
        CandidateChunkContext, CandidateChunkError, CandidateChunkLimits,
        render_candidate_chunk_with_fill_id, render_loading_neighbors,
    },
    gameplay_slice::{
        GameplayMapping, GameplayReport, GameplaySlice, GameplaySliceError, GameplaySliceLimits,
        MenuWireDeclaration, MovementDeferral, ToolProjection,
    },
    slice::{NetworkRefusal, SliceHost},
};
use ironleaf_integration::normal_region::{
    NormalRegionError, OverworldStreamer, REGION_CHUNKS, StagedRegionChunk, group_chunk_payloads,
    stage_disposable_editor_chunk_batch, stage_editor_chunks_parallel,
    stage_initial_streaming_chunk_batch,
};
use ironleaf_integration::peer_inventory::EncodedPacket as OutputPacket;
use ironleaf_integration::section_projection::ProjectionCredits;
use ironleaf_java::{
    bootstrap_state::{BootstrapState, BootstrapStateError, BootstrapStateLimits, encode_state},
    core_profile::{CandidateCoreProfile, CoreProfileError},
    join::JoinError,
    level_setup::{LevelError, LevelLimits},
    packed_position,
};
use ironleaf_model::ChunkPos;
use std::collections::{BTreeSet, VecDeque};

pub const MAXIMUM_BOOTSTRAP_BYTES: usize = 262_144;
pub const BOOTSTRAP_PACKETS: usize = 24;
pub const MAXIMUM_REGION_LOADING_BYTES: usize = 768 * 1024;
const REGION_GROUP_PAYLOAD_BYTES: usize = 200_000;
const STREAMING_PLAY_BATCH_CHUNKS: usize = 25;
const STREAMING_PLAY_BATCH_PAYLOAD_BYTES: usize = 1_800_000;
/// An owning refusal; no authority extraction or release operation is exposed.
#[must_use = "the exact controlled authority remains in this failure"]
pub struct ControlledBootstrapFailure<A: SessionAuthority> {
    error: Option<BootstrapError>,
    authority: Option<A>,
    gameplay: Option<GameplaySlice<A>>,
    removed: [Option<OutputPacket>; 4],
}
impl<A: SessionAuthority> std::fmt::Debug for ControlledBootstrapFailure<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (stage, outputs, policy) = match (&self.authority, &self.gameplay) {
            (Some(owner), None) => ("authority", 0, Some(owner.policy().label())),
            (None, Some(owner)) => (
                "gameplay",
                owner.queued_outputs()
                    + self.removed.iter().filter(|value| value.is_some()).count(),
                Some(owner.session_policy().label()),
            ),
            _ => (
                "inconsistent",
                self.removed.iter().filter(|value| value.is_some()).count(),
                None,
            ),
        };
        f.debug_struct("ControlledBootstrapFailure")
            .field("error", &self.error)
            .field("stage", &stage)
            .field("retained_outputs", &outputs)
            .field("policy", &policy)
            .finish_non_exhaustive()
    }
}
#[derive(Debug, Clone, Copy)]
pub struct BootstrapSpec {
    pub player_id: i32,
    pub seed: i64,
    pub sea_level: i32,
}
#[derive(Debug, Clone, Copy)]
pub struct BootstrapLimits {
    pub maximum_bytes: usize,
    pub chunk: CandidateChunkLimits,
    pub gameplay: GameplaySliceLimits,
}
#[derive(Debug)]
pub enum BootstrapError {
    InvalidLimits,
    Mapping,
    Context,
    OutputLimit,
    OutputPending,
    LoadingPending,
    ControlPayload,
    DuplicateControl,
    AllocationCapacity,
    Profile(CoreProfileError),
    Join(JoinError),
    Chunk(CandidateChunkError),
    Gameplay(GameplaySliceError),
    State(BootstrapStateError),
    Level(LevelError),
    Region(NormalRegionError),
}
#[derive(Debug)]
pub struct BootstrapPacket {
    id: i32,
    bytes: Vec<u8>,
}
impl BootstrapPacket {
    pub fn id(&self) -> i32 {
        self.id
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }
    fn copy(id: i32, bytes: &[u8]) -> Result<Self, BootstrapError> {
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(bytes.len())
            .map_err(|_| BootstrapError::AllocationCapacity)?;
        owned.extend_from_slice(bytes);
        Ok(Self { id, bytes: owned })
    }
}
#[derive(Debug)]
// Gameplay output has a bounded 512-byte inline payload. Boxing it would add
// an allocation after committed model effects; keep this fixed-size move inline.
#[allow(clippy::large_enum_variant)]
pub enum BootstrapOutput {
    Bootstrap(BootstrapPacket),
    Gameplay(OutputPacket),
}
impl BootstrapOutput {
    pub fn id(&self) -> i32 {
        match self {
            Self::Bootstrap(p) => p.id(),
            Self::Gameplay(p) => p.id,
        }
    }
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Bootstrap(p) => p.as_bytes(),
            Self::Gameplay(p) => p.as_bytes(),
        }
    }
}
#[derive(Debug)]
pub enum BootstrapReport {
    BatchReceived(f32),
    Loaded,
    Gameplay(GameplayReport),
}
#[derive(Debug)]
pub struct CandidateBootstrap<A: SessionAuthority = OwnedSliceAuthority> {
    player_entity_id: i32,
    gameplay: GameplaySlice<A>,
    initial_packet_count: usize,
    packets: Vec<BootstrapPacket>,
    initial_bytes: usize,
    staged_bytes: usize,
    health: Option<BootstrapPacket>,
    health_ready: bool,
    batch_received: bool,
    loaded: bool,
    region_loading: Option<RegionLoading>,
    streaming: Option<Box<OverworldStreamingState>>,
}

#[derive(Debug)]
struct RegionLoading {
    pending: VecDeque<Vec<BootstrapPacket>>,
    waiting_for_ack: bool,
}

#[derive(Debug)]
struct OverworldStreamingState {
    radius: i32,
    center: ChunkPos,
    generator: OverworldStreamer,
    profile: CandidateCoreProfile,
    sent_chunks: BTreeSet<ChunkPos>,
    pending_to_send: VecDeque<ChunkPos>,
    pending_controls: VecDeque<BootstrapPacket>,
    waiting_for_ack: bool,
}
#[derive(Clone, Copy)]
enum BootstrapMode {
    Ground,
    Motion,
    ResourceHandMotion,
    ResourceMotion(
        crate::gameplay_slice::ToolProjection,
        Option<crate::gameplay_slice::RestoredPlayerView>,
    ),
}
impl CandidateBootstrap {
    pub fn new_resource_motion(
        host: SliceHost,
        mapping: GameplayMapping,
        tool: crate::gameplay_slice::ToolProjection,
        spec: BootstrapSpec,
        limits: BootstrapLimits,
        credits: &mut ProjectionCredits,
    ) -> Result<Self, BootstrapError> {
        Self::new_resource_motion_with_view(host, mapping, tool, spec, limits, credits, None)
    }
    pub fn new_resource_motion_with_view(
        host: SliceHost,
        mapping: GameplayMapping,
        tool: crate::gameplay_slice::ToolProjection,
        spec: BootstrapSpec,
        limits: BootstrapLimits,
        credits: &mut ProjectionCredits,
        view: Option<crate::gameplay_slice::RestoredPlayerView>,
    ) -> Result<Self, BootstrapError> {
        Self::build(
            host,
            mapping,
            spec,
            limits,
            credits,
            BootstrapMode::ResourceMotion(tool, view),
        )
    }
    #[allow(clippy::result_large_err)]
    pub fn into_session_parts(
        self,
    ) -> Result<
        ironleaf_integration::fractional_survival::FractionalSessionParts,
        ironleaf_integration::fractional_survival::FractionalRetirementFailure,
    > {
        self.gameplay.into_session_parts()
    }
    #[allow(clippy::result_large_err)]
    pub fn into_world_editor(
        mut self,
    ) -> Result<ironleaf_integration::edit_owner::ChunkEditor, Self> {
        match self.gameplay.into_world_editor() {
            Ok(editor) => Ok(editor),
            Err(gameplay) => {
                self.gameplay = gameplay;
                Err(self)
            }
        }
    }
    /// Consumes incoming trusted staging. Any returned error leaves projection
    /// credits unchanged, discarding all staged owners/packets. Fixed profile
    /// globals air0/stone1/item1 qualify this narrower assembly's mapping.
    pub fn new(
        host: SliceHost,
        mapping: GameplayMapping,
        spec: BootstrapSpec,
        limits: BootstrapLimits,
        credits: &mut ProjectionCredits,
    ) -> Result<Self, BootstrapError> {
        Self::build(host, mapping, spec, limits, credits, BootstrapMode::Ground)
    }
    /// Explicit original motion mode; caller supplies the already configured
    /// host. No production profile or authenticated/native activation is implied.
    pub fn new_motion(
        host: SliceHost,
        mapping: GameplayMapping,
        spec: BootstrapSpec,
        limits: BootstrapLimits,
        credits: &mut ProjectionCredits,
    ) -> Result<Self, BootstrapError> {
        Self::build(host, mapping, spec, limits, credits, BootstrapMode::Motion)
    }
    /// Explicit private staging of the existing hand-only resource controller.
    /// Native assembly and legacy constructors retain their refusal boundaries.
    pub fn new_resource_hand_motion(
        host: SliceHost,
        mapping: GameplayMapping,
        spec: BootstrapSpec,
        limits: BootstrapLimits,
        credits: &mut ProjectionCredits,
    ) -> Result<Self, BootstrapError> {
        Self::build(
            host,
            mapping,
            spec,
            limits,
            credits,
            BootstrapMode::ResourceHandMotion,
        )
    }
    fn build(
        host: SliceHost,
        mapping: GameplayMapping,
        spec: BootstrapSpec,
        limits: BootstrapLimits,
        credits: &mut ProjectionCredits,
        mode: BootstrapMode,
    ) -> Result<Self, BootstrapError> {
        let qualified = match mode {
            BootstrapMode::ResourceMotion(tool, _) => {
                mapping.fill_id == 14
                    && mapping.item_id == 62
                    && tool.item_id == ToolProjection::STONE_PICKAXE_26_3_ITEM_ID
                    && tool.durability == 131
            }
            _ => mapping.fill_id == 1 && mapping.item_id == 1,
        };
        if mapping.default_id != 0 || !qualified {
            return Err(BootstrapError::Mapping);
        }
        Self::build_shared(
            host,
            mapping,
            spec,
            limits,
            credits,
            None,
            |host| match mode {
                BootstrapMode::Ground => GameplaySlice::new(host, mapping, limits.gameplay),
                BootstrapMode::Motion => GameplaySlice::new_motion(host, mapping, limits.gameplay),
                BootstrapMode::ResourceHandMotion => {
                    GameplaySlice::new_resource_hand_motion(host, mapping, limits.gameplay)
                }
                BootstrapMode::ResourceMotion(tool, view) => {
                    GameplaySlice::new_resource_motion_with_view(
                        host,
                        mapping,
                        tool,
                        limits.gameplay,
                        spec.player_id,
                        view,
                    )
                }
            },
        )
    }
}
impl<A: SessionAuthority> CandidateBootstrap<A> {
    /// Same original bootstrap and driver using the finite original renderer.
    /// The supplied codec declarations remain unqualified trusted-host words.
    pub fn new_controlled_motion(
        host: A,
        bindings: crate::survival_projection::FiniteSurvivalBindings,
        wire: MenuWireDeclaration,
        spec: BootstrapSpec,
        limits: BootstrapLimits,
        finite: crate::candidate_chunk::FiniteCandidateChunkLimits,
        credits: &mut ProjectionCredits,
    ) -> Result<Self, BootstrapError> {
        let mapping = GameplayMapping {
            default_state: host.editor().default_state(),
            default_id: bindings
                .block_id(host.editor().default_state())
                .map_err(|_| BootstrapError::Mapping)?,
            fill_state: host.fill_state(),
            fill_id: bindings
                .block_id(host.fill_state())
                .map_err(|_| BootstrapError::Mapping)?,
            item: host.starter_item(),
            item_id: bindings
                .stack(
                    ironleaf_sim::inventory::Stack::new(host.starter_item(), 1)
                        .map_err(|_| BootstrapError::Mapping)?,
                )
                .map_err(|_| BootstrapError::Mapping)?
                .item_id,
        };
        Self::build_shared(
            host,
            mapping,
            spec,
            limits,
            credits,
            Some((bindings, wire, finite)),
            |_| Err(GameplaySliceError::Unsupported),
        )
    }
    fn build_shared(
        host: A,
        mapping: GameplayMapping,
        spec: BootstrapSpec,
        limits: BootstrapLimits,
        credits: &mut ProjectionCredits,
        controlled: Option<(
            crate::survival_projection::FiniteSurvivalBindings,
            MenuWireDeclaration,
            crate::candidate_chunk::FiniteCandidateChunkLimits,
        )>,
        legacy: impl FnOnce(A) -> Result<GameplaySlice<A>, GameplaySliceError>,
    ) -> Result<Self, BootstrapError> {
        if limits.maximum_bytes > MAXIMUM_BOOTSTRAP_BYTES {
            return Err(BootstrapError::InvalidLimits);
        }
        let context = host.context();
        if context.dimension_id != 0
            || context.biome_id != 0
            || context.minimum_y < -64
            || context.maximum_y > 319
            || !(-64..320).contains(&spec.sea_level)
        {
            return Err(BootstrapError::Context);
        }
        let profile = CandidateCoreProfile::new().map_err(BootstrapError::Profile)?;
        let dimension = profile
            .id("minecraft:dimension_type", "minecraft:overworld")
            .map_err(BootstrapError::Profile)?;
        let biome = profile
            .id("minecraft:worldgen/biome", "minecraft:plains")
            .map_err(BootstrapError::Profile)?;
        // Original one-chunk initialization policies. These are display/setup
        // values, not a ticking clock, border enforcement or client acceptance.
        // Use the same model cell as the initial authoritative player position.
        let spawn = host.actor().map_err(|_| BootstrapError::Context)?.position;
        let packed_spawn = packed_position::pack(spawn.x, spawn.y, spawn.z)
            .map_err(|_| BootstrapError::Context)?;
        let center = host.editor().position();
        let is_streaming = host.editor().is_streaming_overworld();
        let streaming_radius = if is_streaming {
            Some(
                host.editor()
                    .streaming_radius()
                    .ok_or(BootstrapError::Context)?,
            )
        } else {
            None
        };
        let generated_region = if host.editor().is_disposable_region() {
            if controlled.is_some()
                || mapping.fill_state != ironleaf_integration::normal_region::SURFACE
                || mapping.fill_id != 14
                || mapping.default_state != ironleaf_integration::normal_region::AIR
                || !matches!(
                    host.policy(),
                    ironleaf_session_policy::SessionPolicy::Railway60
                        | ironleaf_session_policy::SessionPolicy::Alpha30
                        | ironleaf_session_policy::SessionPolicy::Multiplayer
                )
            {
                return Err(BootstrapError::Context);
            }
            Some(
                if is_streaming {
                    stage_initial_streaming_chunk_batch(
                        host.editor(),
                        &profile,
                        MAXIMUM_REGION_LOADING_BYTES,
                    )
                } else {
                    stage_disposable_editor_chunk_batch(
                        host.editor(),
                        &profile,
                        MAXIMUM_REGION_LOADING_BYTES,
                    )
                }
                .map_err(BootstrapError::Region)?,
            )
        } else {
            None
        };
        let ironleaf_integration::loading_level::CandidateLevel {
            difficulty,
            border,
            clocks,
            default_spawn,
            tick_rate,
            tick_steps,
        } = ironleaf_integration::loading_level::encode_candidate_level_with_mode(
            &profile,
            center.x,
            center.z,
            packed_spawn,
            LevelLimits {
                maximum_payload_bytes: 256,
            },
            generated_region.is_some(),
            is_streaming,
        )
        .map_err(|error| match error {
            ironleaf_integration::loading_level::CandidateLevelError::Context => {
                BootstrapError::Context
            }
            ironleaf_integration::loading_level::CandidateLevelError::Profile(error) => {
                BootstrapError::Profile(error)
            }
            ironleaf_integration::loading_level::CandidateLevelError::Level(error) => {
                BootstrapError::Level(error)
            }
        })?;
        let mut staged_credits = *credits;
        let chunk = if generated_region.is_some() {
            None
        } else {
            Some(
                if let Some((bindings, _, finite)) = controlled.as_ref() {
                    crate::candidate_chunk::render_candidate_chunk_with_catalogue(
                        host.editor(),
                        CandidateChunkContext {
                            minimum_y: -64,
                            height: 384,
                            dimension,
                            biome,
                            fill_state: mapping.fill_state,
                        },
                        bindings,
                        *finite,
                        &mut staged_credits,
                    )
                } else {
                    render_candidate_chunk_with_fill_id(
                        host.editor(),
                        CandidateChunkContext {
                            minimum_y: -64,
                            height: 384,
                            dimension,
                            biome,
                            fill_state: mapping.fill_state,
                        },
                        mapping.fill_id,
                        limits.chunk,
                        &mut staged_credits,
                    )
                }
                .map_err(BootstrapError::Chunk)?,
            )
        };
        let neighbors = if generated_region.is_some() {
            Vec::new()
        } else {
            render_loading_neighbors(center, limits.chunk).map_err(BootstrapError::Chunk)?
        };
        let join = if let Some(radius) = streaming_radius {
            ironleaf_integration::loading_join::encode_candidate_join_with_radius(
                spec.player_id,
                spec.seed,
                spec.sea_level,
                dimension,
                true,
                radius,
                radius,
            )
        } else {
            ironleaf_integration::loading_join::encode_candidate_join_with_region(
                spec.player_id,
                spec.seed,
                spec.sea_level,
                dimension,
                generated_region.is_some(),
            )
        }
        .map_err(BootstrapError::Join)?;
        let mut gameplay = if let Some((bindings, wire, _)) = controlled {
            GameplaySlice::new_controlled_motion(
                host,
                bindings,
                wire,
                limits.gameplay,
                spec.player_id,
            )
        } else {
            legacy(host)
        }
        .map_err(BootstrapError::Gameplay)?;
        let first = gameplay.pop_output().ok_or(BootstrapError::Mapping)?;
        let (open, inventory) = if first.id != 0x12 {
            (
                Some(first),
                gameplay.pop_output().ok_or(BootstrapError::Mapping)?,
            )
        } else {
            (None, first)
        };
        let selected = gameplay.pop_output().ok_or(BootstrapError::Mapping)?;
        if inventory.id != 0x12 || selected.id != 0x6b || gameplay.queued_outputs() != 0 {
            return Err(BootstrapError::Mapping);
        }
        let selected = if gameplay.selected_slot() != 0 {
            gameplay
                .queue_selected_slot()
                .map_err(BootstrapError::Gameplay)?;
            let restored = gameplay.pop_output().ok_or(BootstrapError::Mapping)?;
            if restored.id != 0x6b || gameplay.queued_outputs() != 0 {
                return Err(BootstrapError::Mapping);
            }
            restored
        } else {
            selected
        };
        gameplay
            .queue_initial_position()
            .map_err(BootstrapError::Gameplay)?;
        let position = gameplay.pop_output().ok_or(BootstrapError::Mapping)?;
        if position.id != 0x49 {
            return Err(BootstrapError::Mapping);
        }
        let ironleaf_integration::loading_state::CandidateState {
            abilities,
            cache,
            health,
        } = ironleaf_integration::loading_state::encode_candidate_state(
            center.x,
            center.z,
            BootstrapStateLimits {
                maximum_payload_bytes: 16,
            },
        )
        .map_err(BootstrapError::State)?;
        let loading = [13, 0, 0, 0, 0];
        let finish = [9];
        let bytes = payload_bytes(
            &[
                join.len(),
                difficulty.as_bytes().len(),
                abilities.as_bytes().len(),
                selected.as_bytes().len(),
                position.as_bytes().len(),
                border.as_bytes().len(),
                clocks.as_bytes().len(),
                default_spawn.as_bytes().len(),
                loading.len(),
                tick_rate.as_bytes().len(),
                tick_steps.as_bytes().len(),
                cache.as_bytes().len(),
                inventory.as_bytes().len(),
                open.as_ref().map_or(0, |packet| packet.as_bytes().len()),
                0,
                chunk
                    .as_ref()
                    .map_or(0, |chunk| chunk.payload().len() + finish.len()),
            ],
            limits.maximum_bytes,
        )?;
        let bytes = payload_bytes(
            &[bytes, neighbors.iter().map(Vec::len).sum()],
            limits.maximum_bytes,
        )?;
        let staged_bytes = payload_bytes(&[bytes, health.as_bytes().len()], limits.maximum_bytes)?;
        let health = BootstrapPacket::copy(0x6a, health.as_bytes())?;
        let mut packets = Vec::new();
        packets
            .try_reserve_exact(BOOTSTRAP_PACKETS + usize::from(open.is_some()))
            .map_err(|_| BootstrapError::AllocationCapacity)?;
        packets.push(BootstrapPacket {
            id: 0x32,
            bytes: join,
        });
        packets.push(BootstrapPacket::copy(0x0a, difficulty.as_bytes())?);
        packets.push(BootstrapPacket::copy(0x41, abilities.as_bytes())?);
        packets.push(BootstrapPacket::copy(0x6b, selected.as_bytes())?);
        packets.push(BootstrapPacket::copy(0x49, position.as_bytes())?);
        packets.push(BootstrapPacket::copy(0x2c, border.as_bytes())?);
        packets.push(BootstrapPacket::copy(0x73, clocks.as_bytes())?);
        packets.push(BootstrapPacket::copy(0x63, default_spawn.as_bytes())?);
        // Loading event and one batch containing the authoritative center plus eight display neighbors.
        packets.push(BootstrapPacket::copy(0x27, &loading)?);
        packets.push(BootstrapPacket::copy(0x82, tick_rate.as_bytes())?);
        packets.push(BootstrapPacket::copy(0x83, tick_steps.as_bytes())?);
        packets.push(BootstrapPacket::copy(0x60, cache.as_bytes())?);
        if let Some(open) = open {
            packets.push(BootstrapPacket::copy(open.id, open.as_bytes())?);
        }
        packets.push(BootstrapPacket::copy(0x12, inventory.as_bytes())?);
        if let Some(chunk) = chunk {
            packets.push(BootstrapPacket::copy(0x0c, &[])?);
            packets.push(BootstrapPacket {
                id: 0x2e,
                bytes: chunk.into_payload(),
            });
            for bytes in neighbors {
                packets.push(BootstrapPacket { id: 0x2e, bytes });
            }
            packets.push(BootstrapPacket::copy(0x0b, &finish)?);
        }
        let mut bootstrap = Self {
            player_entity_id: spec.player_id,
            gameplay,
            initial_packet_count: packets.len(),
            packets,
            initial_bytes: bytes,
            staged_bytes,
            health: Some(health),
            health_ready: false,
            batch_received: false,
            loaded: false,
            region_loading: None,
            streaming: None,
        };
        if let Some(region) = generated_region {
            if let Some(radius) = streaming_radius {
                let mut sent_chunks = BTreeSet::new();
                for chunk in &region {
                    sent_chunks.insert(chunk.position);
                }
                let halo = ironleaf_integration::loading_chunk::render_region_display_halo(
                    center,
                    limits.chunk,
                )
                .map_err(BootstrapError::Chunk)?;
                bootstrap.stage_region_loading_from_prefix(
                    region,
                    halo,
                    bootstrap.initial_packet_count,
                )?;
                if bootstrap.initial_packet_count > 256 {
                    return Err(BootstrapError::OutputLimit);
                }
                let mut outer = Vec::new();
                for x in (center.x - radius)..=(center.x + radius) {
                    for z in (center.z - radius)..=(center.z + radius) {
                        let pos = ChunkPos { x, z };
                        if !sent_chunks.contains(&pos) {
                            outer.push(pos);
                        }
                    }
                }
                sort_chunks_by_distance(&mut outer, center);
                let mut generator =
                    OverworldStreamer::new(spec.seed).map_err(BootstrapError::Region)?;
                generator.enable_background_prefetch();
                generator.prefetch_ring(center, radius + 1);
                bootstrap.streaming = Some(Box::new(OverworldStreamingState {
                    radius,
                    center,
                    generator,
                    profile,
                    sent_chunks,
                    pending_to_send: outer.into(),
                    pending_controls: VecDeque::new(),
                    waiting_for_ack: false,
                }));
            } else {
                let halo = ironleaf_integration::loading_chunk::render_region_display_halo(
                    center,
                    limits.chunk,
                )
                .map_err(BootstrapError::Chunk)?;
                bootstrap.stage_region_loading_from_prefix(
                    region,
                    halo,
                    bootstrap.initial_packet_count,
                )?;
            }
        }
        *credits = staged_credits;
        Ok(bootstrap)
    }
    /// Controlled construction that retains the exact authority or built gameplay on refusal.
    pub fn new_controlled_motion_lossless(
        host: A,
        bindings: crate::survival_projection::FiniteSurvivalBindings,
        wire: MenuWireDeclaration,
        spec: BootstrapSpec,
        limits: BootstrapLimits,
        finite: crate::candidate_chunk::FiniteCandidateChunkLimits,
        credits: &mut ProjectionCredits,
    ) -> Result<Self, Box<ControlledBootstrapFailure<A>>> {
        // The owning failure slot is allocated before any projection, credits,
        // gameplay construction or output mutation. Ordinary allocation abort
        // remains possible; no allocation is introduced on a refusal path.
        let mut retained = Box::new(ControlledBootstrapFailure {
            error: None,
            authority: Some(host),
            gameplay: None,
            removed: [None; 4],
        });
        let Some(host) = retained.authority.as_ref() else {
            retained.error = Some(BootstrapError::Context);
            return Err(retained);
        };
        let mapping = (|| -> Result<GameplayMapping, BootstrapError> {
            Ok(GameplayMapping {
                default_state: host.editor().default_state(),
                default_id: bindings
                    .block_id(host.editor().default_state())
                    .map_err(|_| BootstrapError::Mapping)?,
                fill_state: host.fill_state(),
                fill_id: bindings
                    .block_id(host.fill_state())
                    .map_err(|_| BootstrapError::Mapping)?,
                item: host.starter_item(),
                item_id: bindings
                    .stack(
                        ironleaf_sim::inventory::Stack::new(host.starter_item(), 1)
                            .map_err(|_| BootstrapError::Mapping)?,
                    )
                    .map_err(|_| BootstrapError::Mapping)?
                    .item_id,
            })
        })();
        let mapping = match mapping {
            Ok(mapping) => mapping,
            Err(error) => {
                retained.error = Some(error);
                return Err(retained);
            }
        };
        let ControlledBootstrapFailure {
            authority,
            gameplay,
            removed,
            ..
        } = &mut *retained;
        let outcome = (|| -> Result<Self, BootstrapError> {
            let host_ref = authority.as_ref().ok_or(BootstrapError::Context)?;
            if limits.maximum_bytes > MAXIMUM_BOOTSTRAP_BYTES {
                return Err(BootstrapError::InvalidLimits);
            }
            let context = host_ref.context();
            if context.dimension_id != 0
                || context.biome_id != 0
                || context.minimum_y < -64
                || context.maximum_y > 319
                || !(-64..320).contains(&spec.sea_level)
            {
                return Err(BootstrapError::Context);
            }
            let profile = CandidateCoreProfile::new().map_err(BootstrapError::Profile)?;
            let dimension = profile
                .id("minecraft:dimension_type", "minecraft:overworld")
                .map_err(BootstrapError::Profile)?;
            let biome = profile
                .id("minecraft:worldgen/biome", "minecraft:plains")
                .map_err(BootstrapError::Profile)?;
            // Original one-chunk initialization policies. These are display/setup
            // values, not a ticking clock, border enforcement or client acceptance.
            // Use the same model cell as the initial authoritative player position.
            let spawn = host_ref
                .actor()
                .map_err(|_| BootstrapError::Context)?
                .position;
            let packed_spawn = packed_position::pack(spawn.x, spawn.y, spawn.z)
                .map_err(|_| BootstrapError::Context)?;
            let center = host_ref.editor().position();
            let ironleaf_integration::loading_level::CandidateLevel {
                difficulty,
                border,
                clocks,
                default_spawn,
                tick_rate,
                tick_steps,
            } = ironleaf_integration::loading_level::encode_candidate_level(
                &profile,
                center.x,
                center.z,
                packed_spawn,
                LevelLimits {
                    maximum_payload_bytes: 256,
                },
            )
            .map_err(|error| match error {
                ironleaf_integration::loading_level::CandidateLevelError::Context => {
                    BootstrapError::Context
                }
                ironleaf_integration::loading_level::CandidateLevelError::Profile(error) => {
                    BootstrapError::Profile(error)
                }
                ironleaf_integration::loading_level::CandidateLevelError::Level(error) => {
                    BootstrapError::Level(error)
                }
            })?;
            let mut staged_credits = *credits;
            let chunk = crate::candidate_chunk::render_candidate_chunk_with_catalogue(
                host_ref.editor(),
                CandidateChunkContext {
                    minimum_y: -64,
                    height: 384,
                    dimension,
                    biome,
                    fill_state: mapping.fill_state,
                },
                &bindings,
                finite,
                &mut staged_credits,
            )
            .map_err(BootstrapError::Chunk)?;
            let neighbors =
                render_loading_neighbors(center, limits.chunk).map_err(BootstrapError::Chunk)?;
            let join = ironleaf_integration::loading_join::encode_candidate_join(
                spec.player_id,
                spec.seed,
                spec.sea_level,
                dimension,
            )
            .map_err(BootstrapError::Join)?;
            let original = authority.take().ok_or(BootstrapError::Context)?;
            match GameplaySlice::new_controlled_motion_lossless(
                original,
                bindings,
                wire,
                limits.gameplay,
                spec.player_id,
            ) {
                Ok(owner) => *gameplay = Some(owner),
                Err(failure) => {
                    let (error, original) = failure.into_parts();
                    *authority = Some(original);
                    return Err(BootstrapError::Gameplay(error));
                }
            }
            let gameplay_ref = gameplay.as_mut().ok_or(BootstrapError::Context)?;
            let first = gameplay_ref.pop_output().ok_or(BootstrapError::Mapping)?;
            removed[0] = Some(first);
            let (open, inventory) = if first.id != 0x12 {
                let inventory = gameplay_ref.pop_output().ok_or(BootstrapError::Mapping)?;
                removed[1] = Some(inventory);
                (Some(first), inventory)
            } else {
                (None, first)
            };
            let selected = gameplay_ref.pop_output().ok_or(BootstrapError::Mapping)?;
            removed[2] = Some(selected);
            if inventory.id != 0x12 || selected.id != 0x6b || gameplay_ref.queued_outputs() != 0 {
                return Err(BootstrapError::Mapping);
            }
            gameplay_ref
                .queue_initial_position()
                .map_err(BootstrapError::Gameplay)?;
            let position = gameplay_ref.pop_output().ok_or(BootstrapError::Mapping)?;
            removed[3] = Some(position);
            if position.id != 0x49 {
                return Err(BootstrapError::Mapping);
            }
            let ironleaf_integration::loading_state::CandidateState {
                abilities,
                cache,
                health,
            } = ironleaf_integration::loading_state::encode_candidate_state(
                center.x,
                center.z,
                BootstrapStateLimits {
                    maximum_payload_bytes: 16,
                },
            )
            .map_err(BootstrapError::State)?;
            let loading = [13, 0, 0, 0, 0];
            let finish = [9];
            let bytes = payload_bytes(
                &[
                    join.len(),
                    difficulty.as_bytes().len(),
                    abilities.as_bytes().len(),
                    selected.as_bytes().len(),
                    position.as_bytes().len(),
                    border.as_bytes().len(),
                    clocks.as_bytes().len(),
                    default_spawn.as_bytes().len(),
                    loading.len(),
                    tick_rate.as_bytes().len(),
                    tick_steps.as_bytes().len(),
                    cache.as_bytes().len(),
                    inventory.as_bytes().len(),
                    open.as_ref().map_or(0, |packet| packet.as_bytes().len()),
                    0,
                    chunk.payload().len(),
                    finish.len(),
                ],
                limits.maximum_bytes,
            )?;
            let bytes = payload_bytes(
                &[bytes, neighbors.iter().map(Vec::len).sum()],
                limits.maximum_bytes,
            )?;
            let staged_bytes =
                payload_bytes(&[bytes, health.as_bytes().len()], limits.maximum_bytes)?;
            let health = BootstrapPacket::copy(0x6a, health.as_bytes())?;
            let mut packets = Vec::new();
            packets
                .try_reserve_exact(BOOTSTRAP_PACKETS + usize::from(open.is_some()))
                .map_err(|_| BootstrapError::AllocationCapacity)?;
            packets.push(BootstrapPacket {
                id: 0x32,
                bytes: join,
            });
            packets.push(BootstrapPacket::copy(0x0a, difficulty.as_bytes())?);
            packets.push(BootstrapPacket::copy(0x41, abilities.as_bytes())?);
            packets.push(BootstrapPacket::copy(0x6b, selected.as_bytes())?);
            packets.push(BootstrapPacket::copy(0x49, position.as_bytes())?);
            packets.push(BootstrapPacket::copy(0x2c, border.as_bytes())?);
            packets.push(BootstrapPacket::copy(0x73, clocks.as_bytes())?);
            packets.push(BootstrapPacket::copy(0x63, default_spawn.as_bytes())?);
            // Loading event and one batch containing the authoritative center plus eight display neighbors.
            packets.push(BootstrapPacket::copy(0x27, &loading)?);
            packets.push(BootstrapPacket::copy(0x82, tick_rate.as_bytes())?);
            packets.push(BootstrapPacket::copy(0x83, tick_steps.as_bytes())?);
            packets.push(BootstrapPacket::copy(0x60, cache.as_bytes())?);
            if let Some(open) = open {
                packets.push(BootstrapPacket::copy(open.id, open.as_bytes())?);
            }
            packets.push(BootstrapPacket::copy(0x12, inventory.as_bytes())?);
            packets.push(BootstrapPacket::copy(0x0c, &[])?);
            packets.push(BootstrapPacket {
                id: 0x2e,
                bytes: chunk.into_payload(),
            });
            for bytes in neighbors {
                packets.push(BootstrapPacket { id: 0x2e, bytes });
            }
            packets.push(BootstrapPacket::copy(0x0b, &finish)?);
            let gameplay = gameplay.take().ok_or(BootstrapError::Mapping)?;
            *credits = staged_credits;
            Ok(Self {
                player_entity_id: spec.player_id,
                gameplay,
                initial_packet_count: packets.len(),
                packets,
                initial_bytes: bytes,
                staged_bytes,
                health: Some(health),
                health_ready: false,
                batch_received: false,
                loaded: false,
                region_loading: None,
                streaming: None,
            })
        })();
        match outcome {
            Ok(bootstrap) => Ok(bootstrap),
            Err(error) => {
                retained.error = Some(error);
                Err(retained)
            }
        }
    }
    pub(crate) fn end_on_closed_release(
        &mut self,
        proof: crate::diagnostic_connection::ClosedReleaseProof<'_, A>,
    ) -> Result<(), BootstrapError> {
        self.gameplay
            .end_on_closed_release(proof)
            .map_err(BootstrapError::Gameplay)
    }
    pub fn initial_packet_count(&self) -> usize {
        self.initial_packet_count
    }
    pub(crate) fn close_packet_id(&self) -> i32 {
        self.gameplay.close_packet_id()
    }
    pub fn policy(&self) -> ironleaf_session_policy::SessionPolicy {
        self.gameplay.session_policy()
    }
    /// Immutable server-issued wire identity from the same Join bootstrap.
    pub fn player_entity_id(&self) -> i32 {
        self.player_entity_id
    }
    pub fn gameplay(&self) -> &GameplaySlice<A> {
        &self.gameplay
    }
    pub fn initial_bytes(&self) -> usize {
        self.initial_bytes
    }
    /// Includes the preencoded one-time health payload held for a loaded tick.
    pub fn staged_bytes(&self) -> usize {
        self.staged_bytes
    }
    pub fn has_ordered_region_loading(&self) -> bool {
        self.region_loading.is_some()
    }

    /// Diagnostic transport fixture for separately supplied payloads.
    /// Native region construction captures its own gameplay editor.
    pub fn stage_ordered_region_loading(
        &mut self,
        chunks: Vec<StagedRegionChunk>,
    ) -> Result<(), BootstrapError> {
        if self.policy() != ironleaf_session_policy::SessionPolicy::Diagnostic {
            return Err(BootstrapError::Context);
        }
        let original_start = self
            .packets
            .iter()
            .position(|packet| packet.id == 0x0c)
            .ok_or(BootstrapError::Mapping)?;
        if self.packets.len() != original_start + REGION_CHUNKS + 2
            || self.packets.last().is_none_or(|packet| packet.id != 0x0b)
        {
            return Err(BootstrapError::Mapping);
        }
        self.stage_region_loading_from_prefix(chunks, Vec::new(), original_start)
    }

    fn stage_region_loading_from_prefix(
        &mut self,
        chunks: Vec<StagedRegionChunk>,
        halo: Vec<Vec<u8>>,
        original_start: usize,
    ) -> Result<(), BootstrapError> {
        if self.region_loading.is_some()
            || self.packets.len() != self.initial_packet_count
            || self.loaded
            || self.batch_received
            || self.initial_bytes > self.staged_bytes
        {
            return Err(BootstrapError::OutputPending);
        }
        let center = self.gameplay.world_center();
        if chunks.first().is_none_or(|chunk| chunk.position != center)
            || chunks.len() != REGION_CHUNKS
        {
            return Err(BootstrapError::Context);
        }
        for (index, chunk) in chunks.iter().enumerate() {
            if (i64::from(chunk.position.x) - i64::from(center.x)).abs() > 1
                || (i64::from(chunk.position.z) - i64::from(center.z)).abs() > 1
                || chunks[..index]
                    .iter()
                    .any(|old| old.position == chunk.position)
                || chunk.payload.get(..4) != Some(&chunk.position.x.to_be_bytes())
                || chunk.payload.get(4..8) != Some(&chunk.position.z.to_be_bytes())
                || chunk.payload.len() > ironleaf_integration::loading_chunk::MAXIMUM_CHUNK_BYTES
            {
                return Err(BootstrapError::Context);
            }
        }
        let groups = group_chunk_payloads(&chunks, REGION_GROUP_PAYLOAD_BYTES)
            .map_err(|_| BootstrapError::OutputLimit)?;
        let group_lengths = groups.iter().map(|group| group.len()).collect::<Vec<_>>();
        let halo_bytes = halo.iter().map(Vec::len).sum::<usize>();
        if !halo.is_empty() && (halo.len() != 16 || halo_bytes > REGION_GROUP_PAYLOAD_BYTES) {
            return Err(BootstrapError::OutputLimit);
        }
        let initial_bytes = self.packets[..original_start]
            .iter()
            .map(|packet| packet.bytes.len())
            .sum::<usize>()
            + chunks
                .iter()
                .map(|chunk| chunk.payload.len())
                .sum::<usize>()
            + group_lengths.len()
            + halo_bytes
            + usize::from(!halo.is_empty()); // Each batch count is a single-byte VarInt.
        let staged_bytes = initial_bytes + self.staged_bytes - self.initial_bytes;
        if staged_bytes > MAXIMUM_REGION_LOADING_BYTES {
            return Err(BootstrapError::OutputLimit);
        }

        let mut initial = Vec::new();
        initial
            .try_reserve_exact(original_start + group_lengths[0] + 2)
            .map_err(|_| BootstrapError::AllocationCapacity)?;
        let mut pending = VecDeque::new();
        pending
            .try_reserve_exact(group_lengths.len() - 1 + usize::from(!halo.is_empty()))
            .map_err(|_| BootstrapError::AllocationCapacity)?;
        let mut chunks = chunks.into_iter();
        for (index, count) in group_lengths.into_iter().enumerate() {
            let mut packets = Vec::new();
            packets
                .try_reserve_exact(count + 2)
                .map_err(|_| BootstrapError::AllocationCapacity)?;
            packets.push(BootstrapPacket::copy(0x0c, &[])?);
            for chunk in chunks.by_ref().take(count) {
                packets.push(BootstrapPacket {
                    id: 0x2e,
                    bytes: chunk.payload,
                });
            }
            packets.push(BootstrapPacket::copy(0x0b, &[count as u8])?);
            if index == 0 {
                initial.extend(packets);
            } else {
                pending.push_back(packets);
            }
        }
        if !halo.is_empty() {
            let count = halo.len();
            let mut packets = Vec::new();
            packets
                .try_reserve_exact(count + 2)
                .map_err(|_| BootstrapError::AllocationCapacity)?;
            packets.push(BootstrapPacket::copy(0x0c, &[])?);
            for bytes in halo {
                packets.push(BootstrapPacket { id: 0x2e, bytes });
            }
            packets.push(BootstrapPacket::copy(0x0b, &[count as u8])?);
            pending.push_back(packets);
        }
        // The prefix, retained groups and counters publish together.
        self.packets
            .try_reserve_exact((original_start + initial.len()).saturating_sub(self.packets.len()))
            .map_err(|_| BootstrapError::AllocationCapacity)?;
        self.packets.truncate(original_start);
        self.packets.append(&mut initial);
        self.initial_packet_count =
            self.packets.len() + pending.iter().map(Vec::len).sum::<usize>();
        self.initial_bytes = initial_bytes;
        self.staged_bytes = staged_bytes;
        self.region_loading = Some(RegionLoading {
            pending,
            waiting_for_ack: true,
        });
        Ok(())
    }

    /// The transport calls this with no previously read input or pending
    /// frame bytes. A same-read second ACK cannot open another batch.
    pub(crate) fn release_next_loading_group(&mut self) {
        if let Some(loading) = self.region_loading.as_mut()
            && !loading.waiting_for_ack
            && let Some(group) = loading.pending.pop_front()
        {
            debug_assert!(self.packets.is_empty());
            self.packets = group;
            loading.waiting_for_ack = true;
        }
    }
    pub fn queued_bootstrap(&self) -> usize {
        self.packets.len() + usize::from(self.health_ready)
    }
    /// Includes future groups that are still waiting for an acknowledgement.
    pub fn retained_bootstrap(&self) -> usize {
        self.queued_bootstrap()
            + self.region_loading.as_ref().map_or(0, |loading| {
                loading.pending.iter().map(Vec::len).sum::<usize>()
            })
    }
    pub fn batch_received(&self) -> bool {
        self.batch_received
    }
    pub fn loaded(&self) -> bool {
        self.loaded
    }
    pub fn ready_for_actions(&self) -> bool {
        self.packets.is_empty()
            && self.batch_received
            && self.loaded
            && self.gameplay.pending_teleport().is_none()
    }
    /// Transfers only owned original payloads. Draining proves no socket write,
    /// peer receipt, known-pack negotiation or authenticated connection binding.
    pub fn pop_output(&mut self) -> Option<BootstrapOutput> {
        if !self.packets.is_empty() {
            return Some(BootstrapOutput::Bootstrap(self.packets.remove(0)));
        }
        if let Some(packet) = self.gameplay.pop_output() {
            return Some(BootstrapOutput::Gameplay(packet));
        }
        if self.health_ready {
            self.health_ready = false;
            return self.health.take().map(BootstrapOutput::Bootstrap);
        }
        None
    }
    pub fn network_input(&self, bytes: &[u8]) -> Result<(), NetworkRefusal> {
        self.gameplay.network_input(bytes)
    }
    pub fn tick(&mut self) -> Result<bool, BootstrapError> {
        if !self.packets.is_empty() || self.health_ready {
            return Err(BootstrapError::OutputPending);
        }
        if !self.ready_for_actions() {
            return Err(BootstrapError::LoadingPending);
        }
        let output = self.gameplay.tick().map_err(BootstrapError::Gameplay)?;
        self.sync_streaming_window()?;
        self.health_ready = self.health.is_some();
        Ok(output || self.health_ready)
    }
    /// Service only an interval already reserved by trusted tick(). This does
    /// not grant time, schedule health, bypass loading or acknowledge correction.
    pub fn continue_tick(&mut self) -> Result<bool, BootstrapError> {
        if !self.gameplay.tick_pending() {
            return Ok(false);
        }
        if !self.packets.is_empty() || self.health_ready {
            return Err(BootstrapError::OutputPending);
        }
        if !self.ready_for_actions() {
            return Err(BootstrapError::LoadingPending);
        }
        let output = self
            .gameplay
            .continue_tick()
            .map_err(BootstrapError::Gameplay)?;
        self.sync_streaming_window()?;
        Ok(output)
    }
    pub(crate) fn sync_streaming_window(&mut self) -> Result<(), BootstrapError> {
        if !self.batch_received {
            return Ok(());
        }
        let (gameplay, Some(streaming)) = (&mut self.gameplay, self.streaming.as_deref_mut())
        else {
            return Ok(());
        };
        let new_center = gameplay.player_chunk();
        if new_center == streaming.center {
            return Ok(());
        }
        let old_center = streaming.center;
        let radius = streaming.radius;
        let in_window = |pos: ChunkPos, center: ChunkPos| {
            (pos.x - center.x).abs() <= radius && (pos.z - center.z).abs() <= radius
        };
        let mut leaving = Vec::new();
        for x in (old_center.x - radius)..=(old_center.x + radius) {
            for z in (old_center.z - radius)..=(old_center.z + radius) {
                let pos = ChunkPos { x, z };
                if !in_window(pos, new_center) {
                    leaving.push(pos);
                }
            }
        }
        let mut entering = Vec::new();
        for x in (new_center.x - radius)..=(new_center.x + radius) {
            for z in (new_center.z - radius)..=(new_center.z + radius) {
                let pos = ChunkPos { x, z };
                if !in_window(pos, old_center) {
                    entering.push(pos);
                }
            }
        }
        let entering_snapshots = streaming
            .generator
            .take_or_generate_batch(&entering)
            .map_err(BootstrapError::Region)?;
        gameplay
            .shift_streaming_window(new_center, &leaving, entering_snapshots)
            .map_err(BootstrapError::Gameplay)?;

        let state_limits = BootstrapStateLimits {
            maximum_payload_bytes: 16,
        };
        let center_payload = encode_state(
            &BootstrapState::CacheCenter {
                x: new_center.x,
                z: new_center.z,
            },
            state_limits,
        )
        .map_err(BootstrapError::State)?;
        streaming
            .pending_controls
            .push_back(BootstrapPacket::copy(0x60, center_payload.as_bytes())?);
        for chunk in leaving {
            streaming.pending_to_send.retain(|queued| *queued != chunk);
            if streaming.sent_chunks.remove(&chunk) {
                let forget_payload = encode_state(
                    &BootstrapState::ForgetChunk {
                        x: chunk.x,
                        z: chunk.z,
                    },
                    state_limits,
                )
                .map_err(BootstrapError::State)?;
                streaming
                    .pending_controls
                    .push_back(BootstrapPacket::copy(0x26, forget_payload.as_bytes())?);
            }
        }
        for chunk in entering {
            if !streaming.sent_chunks.contains(&chunk)
                && !streaming.pending_to_send.contains(&chunk)
            {
                streaming.pending_to_send.push_back(chunk);
            }
        }
        sort_chunks_by_distance(streaming.pending_to_send.make_contiguous(), new_center);
        streaming.center = new_center;
        streaming.generator.prefetch_ring(new_center, radius + 1);
        Ok(())
    }
    pub(crate) fn release_next_streaming_packets(&mut self) -> Result<(), BootstrapError> {
        if !self.packets.is_empty() || !self.batch_received {
            return Ok(());
        }
        let (gameplay, Some(streaming)) = (&self.gameplay, self.streaming.as_deref_mut()) else {
            return Ok(());
        };
        if !streaming.pending_controls.is_empty() {
            self.packets.extend(streaming.pending_controls.drain(..));
            return Ok(());
        }
        if streaming.waiting_for_ack || streaming.pending_to_send.is_empty() {
            return Ok(());
        }
        let batch_count = streaming
            .pending_to_send
            .len()
            .min(STREAMING_PLAY_BATCH_CHUNKS);
        let mut batch_positions = Vec::new();
        batch_positions
            .try_reserve_exact(batch_count)
            .map_err(|_| BootstrapError::AllocationCapacity)?;
        for _ in 0..batch_count {
            if let Some(pos) = streaming.pending_to_send.pop_front() {
                batch_positions.push(pos);
            }
        }
        let encoded = match stage_editor_chunks_parallel(
            gameplay.editor(),
            &batch_positions,
            &streaming.profile,
            MAXIMUM_REGION_LOADING_BYTES,
        ) {
            Ok(chunks) => chunks,
            Err(err) => {
                for pos in batch_positions.into_iter().rev() {
                    streaming.pending_to_send.push_front(pos);
                }
                return Err(BootstrapError::Region(err));
            }
        };
        let mut batch_bytes = 0usize;
        let mut keep_count = 0usize;
        for chunk in &encoded {
            let next_bytes = batch_bytes.saturating_add(chunk.payload.len());
            if keep_count > 0 && next_bytes > STREAMING_PLAY_BATCH_PAYLOAD_BYTES {
                break;
            }
            batch_bytes = next_bytes;
            keep_count += 1;
        }
        let mut iter = encoded.into_iter();
        let mut staged = Vec::new();
        staged
            .try_reserve_exact(keep_count)
            .map_err(|_| BootstrapError::AllocationCapacity)?;
        for _ in 0..keep_count {
            if let Some(chunk) = iter.next() {
                staged.push(chunk);
            }
        }
        for unused in iter.rev() {
            streaming.pending_to_send.push_front(unused.position);
        }
        if staged.is_empty() {
            return Ok(());
        }
        let count = staged.len();
        self.packets
            .try_reserve_exact(count + 2)
            .map_err(|_| BootstrapError::AllocationCapacity)?;
        self.packets.push(BootstrapPacket::copy(0x0c, &[])?);
        for chunk in staged {
            streaming.sent_chunks.insert(chunk.position);
            self.packets.push(BootstrapPacket {
                id: 0x2e,
                bytes: chunk.payload,
            });
        }
        self.packets
            .push(BootstrapPacket::copy(0x0b, &[count as u8])?);
        streaming.waiting_for_ack = true;
        Ok(())
    }
    pub fn trusted_payload(
        &mut self,
        id: i32,
        payload: &[u8],
    ) -> Result<BootstrapReport, BootstrapError> {
        if !self.packets.is_empty() || self.health_ready || self.gameplay.queued_outputs() != 0 {
            return Err(BootstrapError::OutputPending);
        }
        match id {
            0x0b => {
                if payload.len() != 4 {
                    return Err(BootstrapError::ControlPayload);
                }
                let rate = f32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]);
                if !rate.is_finite() || rate <= 0.0 || rate > 64.0 {
                    return Err(BootstrapError::ControlPayload);
                }
                if self.batch_received {
                    if let Some(streaming) = self.streaming.as_deref_mut()
                        && streaming.waiting_for_ack
                    {
                        streaming.waiting_for_ack = false;
                        return Ok(BootstrapReport::BatchReceived(rate));
                    }
                    return Err(BootstrapError::DuplicateControl);
                }
                if let Some(loading) = self.region_loading.as_mut() {
                    if !loading.waiting_for_ack {
                        return Err(BootstrapError::DuplicateControl);
                    }
                    loading.waiting_for_ack = false;
                    self.batch_received = loading.pending.is_empty();
                } else {
                    self.batch_received = true;
                }
                Ok(BootstrapReport::BatchReceived(rate))
            }
            0x2c => {
                if !payload.is_empty() {
                    return Err(BootstrapError::ControlPayload);
                }
                if self.loaded {
                    return Err(BootstrapError::DuplicateControl);
                }
                self.loaded = true;
                Ok(BootstrapReport::Loaded)
            }
            0 => self
                .gameplay
                .trusted_payload(id, payload)
                .map(BootstrapReport::Gameplay)
                .map_err(BootstrapError::Gameplay),
            _ => {
                if !self.ready_for_actions() {
                    if (0x1e..=0x21).contains(&id) {
                        let reason = if !self.loaded || !self.batch_received {
                            MovementDeferral::Loading
                        } else {
                            MovementDeferral::AwaitingCorrection
                        };
                        return self
                            .gameplay
                            .defer_movement(id, payload, reason)
                            .map(BootstrapReport::Gameplay)
                            .map_err(BootstrapError::Gameplay);
                    }
                    return Err(BootstrapError::LoadingPending);
                }
                let report = self
                    .gameplay
                    .trusted_payload(id, payload)
                    .map(BootstrapReport::Gameplay)
                    .map_err(BootstrapError::Gameplay)?;
                if (0x1e..=0x21).contains(&id) {
                    self.sync_streaming_window()?;
                }
                Ok(report)
            }
        }
    }
    pub(crate) fn trusted_ground_input(&mut self, flags: u8) -> Result<(), BootstrapError> {
        if !self.loaded || !self.batch_received {
            return Err(BootstrapError::LoadingPending);
        }
        self.gameplay
            .trusted_ground_input(flags)
            .map_err(BootstrapError::Gameplay)
    }
    pub(crate) fn trusted_sprint(&mut self, active: bool) -> Result<(), BootstrapError> {
        if !self.loaded || !self.batch_received {
            return Err(BootstrapError::LoadingPending);
        }
        self.gameplay
            .trusted_sprint(active)
            .map_err(BootstrapError::Gameplay)
    }
    pub(crate) fn trusted_selected_slot(&mut self, selected: u8) -> Result<(), BootstrapError> {
        if !self.loaded || !self.batch_received {
            return Err(BootstrapError::LoadingPending);
        }
        self.gameplay
            .trusted_selected_slot(selected)
            .map_err(BootstrapError::Gameplay)
    }
    /// Once Play started, closing during a position correction retains the cursor
    /// until that correction is acknowledged. It grants no initial admission.
    pub(crate) fn trusted_correction_close(
        &mut self,
        payload: &[u8],
    ) -> Result<BootstrapReport, BootstrapError> {
        if !self.packets.is_empty() || self.health_ready || self.gameplay.queued_outputs() != 0 {
            return Err(BootstrapError::OutputPending);
        }
        if !self.loaded || !self.batch_received || self.gameplay.pending_teleport().is_none() {
            return Err(BootstrapError::LoadingPending);
        }
        self.gameplay
            .trusted_payload(self.gameplay.close_packet_id(), payload)
            .map(BootstrapReport::Gameplay)
            .map_err(BootstrapError::Gameplay)
    }
    /// Driver-only route after Play has already begun. Keep initial bootstrap
    /// refusal/output accounting separate from later correction cancellation.
    pub(crate) fn trusted_correction_control(
        &mut self,
        payload: &[u8],
    ) -> Result<BootstrapReport, BootstrapError> {
        if !self.packets.is_empty() || self.health_ready || self.gameplay.queued_outputs() != 0 {
            return Err(BootstrapError::OutputPending);
        }
        if !self.loaded || !self.batch_received || self.gameplay.pending_teleport().is_none() {
            return Err(BootstrapError::LoadingPending);
        }
        // Gameplay fully parses the body and permits only zero nonpredictive
        // controls under pending custody; all predicted mutations still refuse.
        self.gameplay
            .trusted_payload(0x29, payload)
            .map(BootstrapReport::Gameplay)
            .map_err(BootstrapError::Gameplay)
    }
}

fn sort_chunks_by_distance(chunks: &mut [ChunkPos], center: ChunkPos) {
    chunks.sort_by_key(|pos| {
        let dx = i64::from(pos.x) - i64::from(center.x);
        let dz = i64::from(pos.z) - i64::from(center.z);
        (dx * dx + dz * dz, pos.x, pos.z)
    });
}
/// Callers supply a fixed list of locally encoded payload lengths. All sums are
/// checked before packet copies and before caller credits are committed.
fn payload_bytes(lengths: &[usize], maximum: usize) -> Result<usize, BootstrapError> {
    lengths.iter().try_fold(0_usize, |sum, length| {
        let total = sum
            .checked_add(*length)
            .ok_or(BootstrapError::OutputLimit)?;
        if total > maximum {
            return Err(BootstrapError::OutputLimit);
        }
        Ok(total)
    })
}

#[cfg(test)]
#[path = "controlled_bootstrap_custody_tests.rs"]
mod controlled_bootstrap_custody_tests;
