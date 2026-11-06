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
use ironleaf_integration::peer_inventory::EncodedPacket as OutputPacket;
use ironleaf_integration::section_projection::ProjectionCredits;
use ironleaf_java::{
    bootstrap_state::{BootstrapState, BootstrapStateError, BootstrapStateLimits, encode_state},
    core_profile::{CandidateCoreProfile, CoreProfileError},
    join::{CommonSpawnInfo, JoinError, JoinFields, JoinInput, JoinLimits, encode_join},
    level_setup::{
        Border, ClockList, LevelError, LevelLimits, LevelSetup, WorldClock, encode_level,
    },
    packed_position,
};

pub const MAXIMUM_BOOTSTRAP_BYTES: usize = 262_144;
pub const BOOTSTRAP_PACKETS: usize = 24;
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
}
#[derive(Clone, Copy)]
enum BootstrapMode {
    Ground,
    Motion,
    ResourceHandMotion,
    ResourceMotion(crate::gameplay_slice::ToolProjection),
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
        Self::build(
            host,
            mapping,
            spec,
            limits,
            credits,
            BootstrapMode::ResourceMotion(tool),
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
            BootstrapMode::ResourceMotion(tool) => {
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
                BootstrapMode::ResourceMotion(tool) => GameplaySlice::new_resource_motion(
                    host,
                    mapping,
                    tool,
                    limits.gameplay,
                    spec.player_id,
                ),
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
        let clock_registry = profile
            .registries()
            .iter()
            .find(|registry| registry.registry == "minecraft:world_clock")
            .ok_or(BootstrapError::Context)?;
        if clock_registry.entries.len() > 4 {
            return Err(BootstrapError::Context);
        }
        let mut clocks = [WorldClock {
            id: 0,
            total_ticks: 0,
            partial_ticks: 0.0,
            rate: 0.0,
        }; 4];
        for (clock, entry) in clocks.iter_mut().zip(clock_registry.entries) {
            clock.id = profile
                .id("minecraft:world_clock", entry)
                .map_err(BootstrapError::Profile)?
                .wire_id();
        }
        let level_limits = LevelLimits {
            maximum_payload_bytes: 256,
        };
        let difficulty = encode_level(
            &LevelSetup::Difficulty {
                difficulty: 2,
                locked: false,
            },
            level_limits,
        )
        .map_err(BootstrapError::Level)?;
        let border = encode_level(
            &LevelSetup::Border(Border {
                center_x: f64::from(center.x) * 16.0 + 8.0,
                center_z: f64::from(center.z) * 16.0 + 8.0,
                current_size: 16.0,
                target_size: 16.0,
                remaining_ticks: 0,
                absolute_maximum: 33_554_432,
                warning_blocks: 0,
                warning_ticks: 0,
            }),
            level_limits,
        )
        .map_err(BootstrapError::Level)?;
        let clocks = encode_level(
            &LevelSetup::Clocks {
                game_time: 0,
                clocks: ClockList::new(&clocks[..clock_registry.entries.len()])
                    .map_err(BootstrapError::Level)?,
            },
            level_limits,
        )
        .map_err(BootstrapError::Level)?;
        let default_spawn = encode_level(
            &LevelSetup::DefaultSpawn {
                dimension: "minecraft:overworld",
                packed_position: packed_spawn,
                yaw: 0.0,
                pitch: 0.0,
            },
            level_limits,
        )
        .map_err(BootstrapError::Level)?;
        let tick_rate = encode_level(
            &LevelSetup::TickRate {
                rate: 20.0,
                frozen: false,
            },
            level_limits,
        )
        .map_err(BootstrapError::Level)?;
        let tick_steps =
            encode_level(&LevelSetup::TickSteps(0), level_limits).map_err(BootstrapError::Level)?;
        let mut staged_credits = *credits;
        let chunk = if let Some((bindings, _, finite)) = controlled.as_ref() {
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
        .map_err(BootstrapError::Chunk)?;
        let neighbors =
            render_loading_neighbors(center, limits.chunk).map_err(BootstrapError::Chunk)?;
        let join = encode_join(
            JoinInput {
                dimensions: &["minecraft:overworld"],
                fields: JoinFields {
                    player_id: spec.player_id,
                    hardcore: false,
                    maximum_players: 1,
                    chunk_radius: 1,
                    simulation_distance: 1,
                    reduced_debug_info: false,
                    show_death_screen: true,
                    limited_crafting: false,
                    spawn: CommonSpawnInfo {
                        dimension_type: dimension.wire_id(),
                        dimension_key: "minecraft:overworld",
                        seed: spec.seed,
                        current_mode: 0,
                        previous_mode: None,
                        debug: false,
                        flat: true,
                        last_death: None,
                        portal_cooldown: 0,
                        sea_level: spec.sea_level,
                    },
                    online_mode: true,
                    secure_chat: false,
                },
            },
            JoinLimits {
                maximum_payload_bytes: 1024,
                maximum_dimensions: 4,
                maximum_identifier_bytes: 128,
            },
        )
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
        gameplay
            .queue_initial_position()
            .map_err(BootstrapError::Gameplay)?;
        let position = gameplay.pop_output().ok_or(BootstrapError::Mapping)?;
        if position.id != 0x49 {
            return Err(BootstrapError::Mapping);
        }
        let state_limits = BootstrapStateLimits {
            maximum_payload_bytes: 16,
        };
        // Explicit original survival initialization. Speeds match the relayed
        // scalar defaults; they do not change the ground-only movement model.
        let abilities = encode_state(
            &BootstrapState::Abilities {
                flags: 0,
                fly_speed: 0.05,
                walk_speed: 0.1,
            },
            state_limits,
        )
        .map_err(BootstrapError::State)?;
        let cache = encode_state(
            &BootstrapState::CacheCenter {
                x: center.x,
                z: center.z,
            },
            state_limits,
        )
        .map_err(BootstrapError::State)?;
        // The slice has no damage/hunger mechanics. This one-time original
        // initialized display baseline is not ongoing survival simulation.
        let health = encode_state(
            &BootstrapState::Health {
                health: 20.0,
                food: 20,
                saturation: 5.0,
            },
            state_limits,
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
        packets.push(BootstrapPacket::copy(0x0c, &[])?);
        packets.push(BootstrapPacket {
            id: 0x2e,
            bytes: chunk.into_payload(),
        });
        for bytes in neighbors {
            packets.push(BootstrapPacket { id: 0x2e, bytes });
        }
        packets.push(BootstrapPacket::copy(0x0b, &finish)?);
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
        })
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
            let clock_registry = profile
                .registries()
                .iter()
                .find(|registry| registry.registry == "minecraft:world_clock")
                .ok_or(BootstrapError::Context)?;
            if clock_registry.entries.len() > 4 {
                return Err(BootstrapError::Context);
            }
            let mut clocks = [WorldClock {
                id: 0,
                total_ticks: 0,
                partial_ticks: 0.0,
                rate: 0.0,
            }; 4];
            for (clock, entry) in clocks.iter_mut().zip(clock_registry.entries) {
                clock.id = profile
                    .id("minecraft:world_clock", entry)
                    .map_err(BootstrapError::Profile)?
                    .wire_id();
            }
            let level_limits = LevelLimits {
                maximum_payload_bytes: 256,
            };
            let difficulty = encode_level(
                &LevelSetup::Difficulty {
                    difficulty: 2,
                    locked: false,
                },
                level_limits,
            )
            .map_err(BootstrapError::Level)?;
            let border = encode_level(
                &LevelSetup::Border(Border {
                    center_x: f64::from(center.x) * 16.0 + 8.0,
                    center_z: f64::from(center.z) * 16.0 + 8.0,
                    current_size: 16.0,
                    target_size: 16.0,
                    remaining_ticks: 0,
                    absolute_maximum: 33_554_432,
                    warning_blocks: 0,
                    warning_ticks: 0,
                }),
                level_limits,
            )
            .map_err(BootstrapError::Level)?;
            let clocks = encode_level(
                &LevelSetup::Clocks {
                    game_time: 0,
                    clocks: ClockList::new(&clocks[..clock_registry.entries.len()])
                        .map_err(BootstrapError::Level)?,
                },
                level_limits,
            )
            .map_err(BootstrapError::Level)?;
            let default_spawn = encode_level(
                &LevelSetup::DefaultSpawn {
                    dimension: "minecraft:overworld",
                    packed_position: packed_spawn,
                    yaw: 0.0,
                    pitch: 0.0,
                },
                level_limits,
            )
            .map_err(BootstrapError::Level)?;
            let tick_rate = encode_level(
                &LevelSetup::TickRate {
                    rate: 20.0,
                    frozen: false,
                },
                level_limits,
            )
            .map_err(BootstrapError::Level)?;
            let tick_steps = encode_level(&LevelSetup::TickSteps(0), level_limits)
                .map_err(BootstrapError::Level)?;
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
            let join = encode_join(
                JoinInput {
                    dimensions: &["minecraft:overworld"],
                    fields: JoinFields {
                        player_id: spec.player_id,
                        hardcore: false,
                        maximum_players: 1,
                        chunk_radius: 1,
                        simulation_distance: 1,
                        reduced_debug_info: false,
                        show_death_screen: true,
                        limited_crafting: false,
                        spawn: CommonSpawnInfo {
                            dimension_type: dimension.wire_id(),
                            dimension_key: "minecraft:overworld",
                            seed: spec.seed,
                            current_mode: 0,
                            previous_mode: None,
                            debug: false,
                            flat: true,
                            last_death: None,
                            portal_cooldown: 0,
                            sea_level: spec.sea_level,
                        },
                        online_mode: true,
                        secure_chat: false,
                    },
                },
                JoinLimits {
                    maximum_payload_bytes: 1024,
                    maximum_dimensions: 4,
                    maximum_identifier_bytes: 128,
                },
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
            let state_limits = BootstrapStateLimits {
                maximum_payload_bytes: 16,
            };
            // Explicit original survival initialization. Speeds match the relayed
            // scalar defaults; they do not change the ground-only movement model.
            let abilities = encode_state(
                &BootstrapState::Abilities {
                    flags: 0,
                    fly_speed: 0.05,
                    walk_speed: 0.1,
                },
                state_limits,
            )
            .map_err(BootstrapError::State)?;
            let cache = encode_state(
                &BootstrapState::CacheCenter {
                    x: center.x,
                    z: center.z,
                },
                state_limits,
            )
            .map_err(BootstrapError::State)?;
            // The slice has no damage/hunger mechanics. This one-time original
            // initialized display baseline is not ongoing survival simulation.
            let health = encode_state(
                &BootstrapState::Health {
                    health: 20.0,
                    food: 20,
                    saturation: 5.0,
                },
                state_limits,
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
    pub fn queued_bootstrap(&self) -> usize {
        self.packets.len() + usize::from(self.health_ready)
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
        self.gameplay
            .continue_tick()
            .map_err(BootstrapError::Gameplay)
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
                    return Err(BootstrapError::DuplicateControl);
                }
                self.batch_received = true;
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
                self.gameplay
                    .trusted_payload(id, payload)
                    .map(BootstrapReport::Gameplay)
                    .map_err(BootstrapError::Gameplay)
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
