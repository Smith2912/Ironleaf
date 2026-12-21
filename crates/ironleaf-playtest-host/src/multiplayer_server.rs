//! Persistent single-threaded `LocalSet` multi-TCP server for Java 26.3
//! (`overworld-multiplayer`), unifying multi-login native crypto (`NativeLoginFactory`),
//! `MultiplayerWorldCoordinator` sharded world state + 30s/disconnect `AsyncRegionWriter`
//! checkpoints, cached `stage_single_editor_chunk_compressed_cached` chunk streaming,
//! remote player visibility, PvP combat, fall damage, and chat/commands.
#![forbid(unsafe_code)]
mod appearance;
mod chat;
mod commands;
mod frame_pool;
mod maps;
mod mining;
mod mob_sounds;
mod movement;
mod play;
mod progress;
mod scoreboard;
mod streaming;
mod visibility;
use frame_pool::PlayQueue;
use mining::ActiveMiningState;

use crate::{
    multiplayer_host::{
        CombatEvent, DamageKind, MultiplayerTickReport, MultiplayerWorldCoordinator,
        PlayerTickIntent, VitalsCause,
    },
    railway_config::RailwayConfig,
    yard_policy::YardPolicy,
};
use ironleaf_host::commands::{
    CommandParseError, EffectSubcommand, FillMode, LocateKind, ParsedCommand, SetBlockMode,
    TeleportSpec, TimeQueryKind, TimeSubcommand, WeatherMode, XpAction, XpUnit,
    build_commands_packet, parse_command, suggest_command,
};
#[cfg(test)]
use ironleaf_integration::normal_region::{
    COBBLED_DEEPSLATE_ITEM, COBBLESTONE_ITEM, DEEPSLATE, DEEPSLATE_WIRE_ID, region_placeable_block,
    region_tool_spec, region_wire_item_id,
};
use ironleaf_integration::{
    loading_chunk::MAXIMUM_VANILLA_CHUNK_BYTES,
    loading_level::{CandidateLevel, encode_candidate_level_in_dimension},
    loading_state::encode_candidate_state,
    normal_region::{
        AIR, ALLIUM, AZURE_BLUET, BLUE_ORCHID, BROWN_MUSHROOM, CAVE_VINES_LIT,
        CAVE_VINES_PLANT_LIT, CORNFLOWER, DANDELION, DEAD_BUSH, DIRT_ITEM, FERN, KELP, KELP_PLANT,
        LILY_PAD, MOSS_CARPET, OAK_PLANKS_ITEM, OXEYE_DAISY, PINK_PETALS, POPPY, RED_MUSHROOM,
        RED_TULIP, SEAGRASS, SHORT_GRASS, SNOW_LAYER, SUGAR_CANE, SUNFLOWER_LOWER, SUNFLOWER_UPPER,
        SURFACE, TALL_GRASS_LOWER, TALL_GRASS_UPPER, TNT, TORCH, WALL_TORCH_EAST, WALL_TORCH_NORTH,
        WALL_TORCH_SOUTH, WALL_TORCH_WEST, WATER, is_region_replaceable,
        is_region_underwater_flora, legacy_to_vanilla_block, legacy_to_vanilla_item,
        region_terrain_state_id, resolve_structure_chest_loot, vanilla_to_legacy_block_state,
    },
    world_runtime::{
        ContainerClickResult, GameRuleMap, MoveContact, OpenedContainerInfo, RuntimeContainerKind,
        RuntimeEntitySnapshot, RuntimeEvent, RuntimeItemStack, damage_player_shield, melee_guard,
    },
};
use ironleaf_java::{
    bootstrap_state::{BootstrapState, BootstrapStateLimits, encode_state},
    chunk_semantics::ChunkGeometry,
    configuration_exchange::{
        ConfigurationExchange, ExchangeLimits, vanilla_dimension_type_wire_id,
    },
    configuration_nested::NestedLimits,
    core_profile::CandidateCoreProfile,
    gameplay::{
        self, ClientboundGameplay, GameplayLimits, Movement, PlayerAction, ServerboundGameplay,
        UseItemOn,
    },
    gameplay_inventory::{
        self, HOTBAR_START, InventoryLimits, InventoryPayload, MENU_SLOTS, VanillaContainerContent,
        VanillaContainerSlot, VanillaItemStack, encode_vanilla_container_content,
        encode_vanilla_container_slot,
    },
    join::{CommonSpawnInfo, JoinFields, JoinInput, JoinLimits, encode_join},
    level_setup::LevelLimits,
    multiplayer_packets::{
        self, BossEventOperation, ClientCommandAction, ClientboundMultiplayer, ContainerClickMode,
        DifficultyWire, EntityDataEntry, EntityDataValue, EntityPose, EquipmentEntry,
        EquipmentSlot, ExplosionParticleEntry, GameModeWire, Hand, HashedItemClaim, HolderSetWire,
        HumanoidArm, MerchantItemCost, MerchantOfferWire, NbtTextComponent, PLAYER_ENTITY_TYPE_ID,
        PLAYER_INFO_ADD_PLAYER, PLAYER_INFO_UPDATE_GAME_MODE, PLAYER_INFO_UPDATE_HAT,
        PLAYER_INFO_UPDATE_LATENCY, PLAYER_INFO_UPDATE_LISTED, ParticleData, PlayerCommandAction,
        PlayerInfoEntry, PlayerInputFlags, PositionMoveRotationWire, ProfileProperty, RespawnInfo,
        ServerboundMultiplayer, SignTextSlotWire, SlotDisplayWire, SlotItemStack, SoundHolder,
        SoundSource, SwingAnimationKind, UntrustedSlotStackWire, encode_clientbound,
        encode_clientbound_with_geometry, encode_delta_coordinate,
    },
    packed_position,
    play::{ClientboundPlay, PlayLimits, PositionCorrection, encode_clientbound as encode_play_cb},
};
use ironleaf_model::{
    BlockPos, BlockState, ChunkPos, DimensionId as VanillaDimensionId, MAX_VANILLA_ITEM_ID,
    VanillaBlockState, VanillaItemId, blocks as vanilla_blocks, items as vanilla_items,
};
use ironleaf_nbt::{NbtLimits, text::Mutf8Limits, text_write::encode_prefixed_mutf8};
#[cfg(feature = "railway-playtest")]
use ironleaf_session_policy::SessionPolicy;
#[cfg(test)]
use ironleaf_sim::inventory::ItemId;
use ironleaf_sim::{
    combat_effects::{
        self, AttackerState, DamageKind as SimDamageKind, DefenderState, EffectId, EnchantmentId,
        PotionId, TargetKind, apply_potion_with_duration_scale, melee_attack_with_stats,
    },
    entities::{EntityKindState, EntityTypeId, ProjectileState, VillagerOffer, data_idx},
    fluids::CardinalDirection,
    loot_tables::{LootContext, SplitMixLootRng, evaluate_loot_table_by_name},
    mob_behaviors::RiderVehicleInput,
    portals::DATA_KEPT_ALL,
    vanilla_recipes::{COOKING_RECIPES, CookingKind, RECIPE_INDEX, STONECUTTING_RECIPES},
};
use ironleaf_wire::{
    frame::{FrameLimits, encode_compressed},
    primitive::{Reader, encode_varint},
};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    time::{Duration, Instant},
};

pub(crate) const COMPRESSION_THRESHOLD: usize = 256;
pub(crate) const DEFAULT_MAX_PLAYERS: usize = 64;
pub(crate) const TICK_INTERVAL: Duration = Duration::from_millis(50);
#[cfg(any(test, feature = "railway-playtest"))]
const SOCKET_SLICE: Duration = Duration::from_millis(1);
pub(crate) const CHECKPOINT_INTERVAL_TICKS: u64 = 100;
pub(crate) const TIME_SYNC_INTERVAL_TICKS: u64 = 20;
pub(crate) const KEEPALIVE_INTERVAL_TICKS: u64 = 200;
pub(crate) const KEEPALIVE_TIMEOUT_DURATION: Duration = Duration::from_secs(15);
pub(crate) const STREAMING_BATCH_CHUNKS: usize = 16;
pub(crate) const MAX_OUTBOUND_QUEUE_FRAMES: usize = 1024;
#[cfg(test)]
pub(crate) const INITIAL_PLAYER_HEALTH: f32 = 20.0;

pub(crate) fn wire_frame_limits() -> FrameLimits {
    FrameLimits {
        maximum_body_bytes: 2 * 1024 * 1024,
        maximum_length_prefix_bytes: 5,
    }
}

pub(crate) fn play_limits() -> PlayLimits {
    PlayLimits {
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
        maximum_sections_bytes: 4096,
        maximum_light_array_bytes: 2048,
    }
}

pub(crate) fn core_exchange_with_compression(
    threshold: usize,
    bug_report_url: Option<&str>,
) -> Result<ConfigurationExchange, String> {
    use ironleaf_java::configuration::{
        ClientboundConfiguration as Packet, Identifiers, ServerLinks,
    };
    use ironleaf_java::configuration_frame::CandidateConfigurationPayload::Simple;

    let limits = ExchangeLimits::vanilla_full();
    let mut preamble = vec![Simple(Packet::CustomPayload {
        identifier: "minecraft:brand",
        payload: b"\x08Ironleaf",
    })];
    let mut link = vec![1, 1, 0]; // one known label, Bug Report
    if let Some(url) = bug_report_url {
        if url.len() > limits.simple.maximum_payload_bytes {
            return Err("server link exceeds configuration budget".into());
        }
        let (prefix, n) = encode_varint(url.len() as i32);
        link.extend_from_slice(&prefix[..n]);
        link.extend_from_slice(url.as_bytes());
        preamble.push(Simple(Packet::ServerLinks(
            ServerLinks::from_encoded(&link, 1, 0).map_err(|e| format!("{e:?}"))?,
        )));
    }
    preamble.push(Simple(Packet::Features(
        Identifiers::from_encoded(b"\x01\x11minecraft:vanilla", 1).map_err(|e| format!("{e:?}"))?,
    )));
    let exchange = ConfigurationExchange::new_core_profile_with_preamble(&preamble, limits)
        .map_err(|e| format!("{e:?}"))?
        .with_full_vanilla_runtime_additions()
        .map_err(|e| format!("{e:?}"))?;
    exchange
        .with_compression_threshold(threshold)
        .map_err(|e| format!("{e:?}"))
}

fn encode_play_frame(id: i32, payload: &[u8]) -> Result<Vec<u8>, &'static str> {
    encode_compressed(id, payload, COMPRESSION_THRESHOLD, wire_frame_limits())
        .map_err(|_| "compressed play frame encoding failed")
}

fn encode_multiplayer_frame(pkt: &ClientboundMultiplayer) -> Result<Vec<u8>, &'static str> {
    let payload =
        encode_clientbound(pkt).map_err(|_| "multiplayer packet payload encoding failed")?;
    encode_play_frame(pkt.id(), &payload)
}

#[allow(dead_code)]
fn encode_multiplayer_frame_in_dim(
    dim: VanillaDimensionId,
    pkt: &ClientboundMultiplayer,
) -> Result<Vec<u8>, &'static str> {
    let geom = dim.geometry();
    let light_geom =
        ChunkGeometry::new(geom.min_y, geom.height).map_err(|_| "invalid dimension light geom")?;
    let payload = encode_clientbound_with_geometry(pkt, light_geom)
        .map_err(|_| "multiplayer packet payload encoding failed")?;
    encode_play_frame(pkt.id(), &payload)
}

fn encode_gameplay_frame(pkt: &ClientboundGameplay) -> Result<Vec<u8>, &'static str> {
    let encoded = gameplay::encode_clientbound(
        pkt,
        GameplayLimits {
            maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
        },
    )
    .map_err(|_| "gameplay packet payload encoding failed")?;
    encode_play_frame(pkt.id(), encoded.as_bytes())
}

fn encode_system_chat_frame(text: impl Into<String>) -> Result<Vec<u8>, &'static str> {
    let pkt = ClientboundMultiplayer::SystemChat {
        content: NbtTextComponent::Plain(text.into()),
        overlay: false,
    };
    encode_multiplayer_frame(&pkt)
}

/// Encodes `ClientboundSetEntityDataPacket` (`0x65`) updating `Entity.DATA_AIR_SUPPLY_ID` (index 1,
/// serializer `EntityDataSerializers.INT = 1`) for the air-bubble HUD.
fn encode_player_air_supply_frame(entity_id: i32, air_ticks: i16) -> Result<Vec<u8>, &'static str> {
    let mut payload = Vec::with_capacity(16);
    let (id_bytes, id_len) = encode_varint(entity_id);
    payload.extend_from_slice(&id_bytes[..id_len]);
    payload.push(1); // Entity.DATA_AIR_SUPPLY_ID
    let (ser_bytes, ser_len) = encode_varint(1); // EntityDataSerializers.INT (ByteBufCodecs.VAR_INT)
    payload.extend_from_slice(&ser_bytes[..ser_len]);
    let (air_bytes, air_len) = encode_varint(i32::from(air_ticks));
    payload.extend_from_slice(&air_bytes[..air_len]);
    payload.push(255); // ClientboundSetEntityDataPacket.EOF_MARKER
    encode_play_frame(0x65, &payload)
}

const fn dimension_sea_level(dim: VanillaDimensionId) -> i32 {
    match dim {
        VanillaDimensionId::Overworld => 63,
        VanillaDimensionId::Nether => 32,
        VanillaDimensionId::End => 0,
    }
}

fn encode_raw_entity_data_frame(entity_id: i32, encoded_metadata: &[u8]) -> Option<Vec<u8>> {
    if encoded_metadata.len() <= 1 {
        return None;
    }
    let mut payload = Vec::with_capacity(5 + encoded_metadata.len());
    let (id_bytes, id_len) = encode_varint(entity_id);
    payload.extend_from_slice(&id_bytes[..id_len]);
    payload.extend_from_slice(encoded_metadata);
    encode_play_frame(
        multiplayer_packets::CLIENTBOUND_SET_ENTITY_DATA_ID,
        &payload,
    )
    .ok()
}

fn encode_entity_spawn_frames(snap: &RuntimeEntitySnapshot) -> Option<Vec<Vec<u8>>> {
    let add = encode_multiplayer_frame(&ClientboundMultiplayer::AddEntity {
        entity_id: snap.entity_id,
        uuid: snap.uuid,
        entity_type: snap.type_id.0 as i32,
        position: snap.position,
        velocity: snap.velocity,
        pitch: snap.pitch,
        yaw: snap.yaw,
        head_yaw: snap.head_yaw,
        data: snap.data_value,
    })
    .ok()?;
    let mut out = vec![add];
    if snap.encoded_metadata.len() > 1 {
        out.push(encode_raw_entity_data_frame(
            snap.entity_id,
            &snap.encoded_metadata,
        )?);
    }
    Some(out)
}

fn wrap_degrees(mut degrees: f32) -> f32 {
    degrees %= 360.0;
    if degrees >= 180.0 {
        degrees -= 360.0;
    }
    if degrees < -180.0 {
        degrees += 360.0;
    }
    degrees
}

/// Walk voxel boundaries so UseItem (which carries no face) hits the
/// first solid surface or collectible source within reach.
fn bucket_hit(
    eye: [f64; 3],
    direction: [f64; 3],
    empty: bool,
    mut block: impl FnMut(BlockPos) -> Option<VanillaBlockState>,
) -> Option<(BlockPos, CardinalDirection)> {
    let position = |[x, y, z]: [i32; 3]| BlockPos { x, y, z };
    let collectible = |state| {
        matches!(vanilla_blocks::fluid_at(state), Some((_, 8, false)))
            && (vanilla_blocks::is_waterlogged(state)
                || matches!(
                    vanilla_blocks::state_to_block(state)
                        .and_then(vanilla_blocks::block_meta)
                        .map(|meta| meta.name),
                    Some("water" | "lava")
                ))
    };
    let mut cell = eye.map(|v| v.floor() as i32);
    // The eye cell has no entry face. Pickup uses the cell itself, while
    // placement still needs the actual face of the first solid hit.
    let origin = position(cell);
    if empty && block(origin).is_some_and(collectible) {
        return Some((origin, CardinalDirection::Up));
    }
    let step = direction.map(|v| if v > 0.0 { 1 } else { -1 });
    let delta = direction.map(|v| v.abs().recip());
    let mut next = [f64::INFINITY; 3];
    for axis in 0..3 {
        if direction[axis] != 0.0 {
            let edge = f64::from(cell[axis]) + if step[axis] > 0 { 1.0 } else { 0.0 };
            next[axis] = (edge - eye[axis]) / direction[axis];
        }
    }
    // Five blocks on a normalized ray cross at most 12 voxel boundaries.
    for _ in 0..12 {
        let axis = (0..3).min_by(|&a, &b| next[a].total_cmp(&next[b]))?;
        if next[axis] > 5.0 {
            break;
        }
        cell[axis] = cell[axis].checked_add(step[axis])?;
        next[axis] += delta[axis];
        let face = match (axis, step[axis]) {
            (0, 1) => CardinalDirection::West,
            (0, _) => CardinalDirection::East,
            (1, 1) => CardinalDirection::Down,
            (1, _) => CardinalDirection::Up,
            (2, 1) => CardinalDirection::North,
            _ => CardinalDirection::South,
        };
        let pos = position(cell);
        let state = block(pos)?;
        if vanilla_blocks::is_air(state) {
            continue;
        }
        if empty && collectible(state) {
            return Some((pos, face));
        }
        if vanilla_blocks::fluid_at(state).is_some() && !vanilla_blocks::is_waterlogged(state) {
            continue;
        }
        if !vanilla_blocks::is_replaceable(state) {
            return (!empty).then_some((pos, face));
        }
    }
    None
}

fn block_aabb_distance_sq(eye_pos: [f64; 3], block: BlockPos) -> f64 {
    let cx = eye_pos[0].clamp(f64::from(block.x), f64::from(block.x) + 1.0);
    let cy = eye_pos[1].clamp(f64::from(block.y), f64::from(block.y) + 1.0);
    let cz = eye_pos[2].clamp(f64::from(block.z), f64::from(block.z) + 1.0);
    let dx = eye_pos[0] - cx;
    let dy = eye_pos[1] - cy;
    let dz = eye_pos[2] - cz;
    dx * dx + dy * dy + dz * dz
}

fn is_climbable_block_state(vs: VanillaBlockState) -> bool {
    vanilla_blocks::state_to_block(vs)
        .and_then(vanilla_blocks::block_meta)
        .is_some_and(|m| {
            matches!(
                m.name,
                "ladder"
                    | "vine"
                    | "scaffolding"
                    | "weeping_vines"
                    | "weeping_vines_plant"
                    | "twisting_vines"
                    | "twisting_vines_plant"
                    | "cave_vines"
                    | "cave_vines_plant"
            )
        })
}

fn villager_offer_to_wire(offer: &VillagerOffer) -> MerchantOfferWire {
    let mut result_stack = RuntimeItemStack::new(offer.result_item, offer.result_count.max(1));
    if let Some(eid) = offer.enchantment_id
        && let Ok(eid_u8) = u8::try_from(eid)
    {
        let stored = vanilla_items::item_name(offer.result_item) == Some("enchanted_book");
        result_stack.with_enchantments(
            &[(EnchantmentId(eid_u8), offer.enchantment_level.max(1))],
            stored,
        );
    }
    if let Some(pid_name) = offer.potion_id
        && let Some(pid) = PotionId::from_name(pid_name)
    {
        result_stack.with_potion_id(Some(pid));
    }
    MerchantOfferWire {
        base_cost_a: MerchantItemCost {
            item_id: offer.base_cost_a_item.0 as i32,
            count: i32::from(offer.base_cost_a_count.max(1)),
            components: Vec::new(),
        },
        result: result_stack.to_java_stack(),
        cost_b: offer
            .cost_b_item
            .filter(|id| id.is_valid() && offer.cost_b_count > 0)
            .map(|id| MerchantItemCost {
                item_id: id.0 as i32,
                count: i32::from(offer.cost_b_count),
                components: Vec::new(),
            }),
        out_of_stock: offer.uses >= offer.max_uses,
        uses: offer.uses,
        max_uses: offer.max_uses,
        xp: offer.xp,
        special_price_diff: offer.special_price_diff,
        price_multiplier: offer.price_multiplier,
        demand: offer.demand,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActiveUseKind {
    Food,
    Drink,
    Bow,
    Trident,
    Shield,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ActiveUseItem {
    pub hand: Hand,
    pub item: VanillaItemId,
    pub slot_idx: usize,
    pub start_tick: u64,
    pub duration_ticks: u32,
    pub kind: ActiveUseKind,
}

#[derive(Debug, Clone)]
pub(crate) struct PlayerSessionState {
    chat: ironleaf_java::signed_chat::SignedMessageChain,
    chat_sequence: i32,
    chat_visibility: multiplayer_packets::ChatVisibilityWire,
    brand: Option<String>,
    pending_ping: Option<i32>,
    progress: progress::Progress,
    pub entity_id: i32,
    pub uuid: [u8; 16],
    pub name: String,
    pub properties: Vec<ProfileProperty>,
    pub dimension: VanillaDimensionId,
    pub position: [f64; 3],
    pub last_broadcast_pos: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub grounded: bool,
    pub selected_slot: u8,
    pub health: f32,
    pub last_food: i32,
    pub last_saturation: f32,
    pub last_air_ticks: i16,
    last_absorption: f32,
    pub dead: bool,
    pub last_keepalive_id: Option<i64>,
    pub last_keepalive_sent_at: Option<Instant>,
    pub latency_ms: i32,
    pub pending_teleport_id: Option<i32>,
    last_teleport_id: i32,
    last_teleport_retry: Option<u64>,
    pub center_chunk: ChunkPos,
    simulation_distance: i32,
    reported_missing_map: bool,
    pub sent_chunks: visibility::SentChunks,
    pub pending_chunks: VecDeque<ChunkPos>,
    chunk_flow: streaming::ChunkFlow,
    pub dirty_motion: bool,
    pending_swing: Option<(VanillaDimensionId, Vec<u8>)>,
    pub open_container: Option<(i32, Option<BlockPos>)>,
    pub open_machine_data: Vec<(i16, i16)>,
    pub open_machine_slots: Vec<Option<RuntimeItemStack>>,
    #[cfg(test)]
    pub next_container_id: i32,
    pub container_state_id: i32,
    pub active_effects: BTreeSet<i32>,
    pub dragon_boss_bar_visible: bool,
    pub mining: Option<ActiveMiningState>,
    pub active_use: Option<ActiveUseItem>,
    last_appearance: Option<appearance::Appearance>,
    pub block_head_in_water: bool,
    pub game_mode: GameModeWire,
    pub op_level: u8,
    pub invulnerable: bool,
    pub mayfly: bool,
    pub flying: bool,
    pub instabuild: bool,
    pub client_view_distance: Option<i32>,
    pub skin_customisation: u8,
    pub main_hand: HumanoidArm,
    pub received_position_this_tick: bool,
    pub received_movement_this_tick: bool,
    pub known_movement: [f64; 3],
    pub riding_jump_charge: u8,
    pub sleeping: bool,
    pub fall_flying: bool,
    pub cooldowns: BTreeMap<String, u64>,
    pub pending_disconnect: bool,
    pub pending_teleport_pos: Option<[f64; 3]>,
    movement: movement::Tracker,
    view: visibility::View,
    sound_limits: mob_sounds::Limits,
    pub outbound: PlayQueue,
    frames: frame_pool::FramePool,
}

impl PlayerSessionState {
    // The effect packet carries the amplifier, not the number of unspent hearts.
    // Send even a zero after refreshing the effect or rejoining with it active.
    fn sync_absorption(&mut self, amount: f32, refreshed: bool) {
        if (refreshed || amount != self.last_absorption)
            && let Ok(frame) = encode_multiplayer_frame(&ClientboundMultiplayer::SetEntityData {
                entity_id: self.entity_id,
                entries: vec![EntityDataEntry::new(
                    data_idx::PLAYER_ABSORPTION,
                    EntityDataValue::Float(amount),
                )],
            })
        {
            self.last_absorption = amount;
            self.push_frame(frame);
        }
    }

    fn next_teleport_id(&self) -> i32 {
        self.last_teleport_id.checked_add(1).unwrap_or(1)
    }

    fn set_pending_teleport(&mut self, id: i32, pos: [f64; 3]) {
        self.last_teleport_id = id;
        self.pending_teleport_id = Some(id);
        self.pending_teleport_pos = Some(pos);
        self.last_teleport_retry = None;
    }

    #[cfg(test)]
    pub(crate) fn allocate_container_id(&mut self) -> i32 {
        let id = self.next_container_id.max(1);
        self.next_container_id = if id == i32::MAX { 1 } else { id + 1 };
        id
    }

    pub(crate) fn bump_container_state_id(&mut self) -> i32 {
        self.container_state_id = self.container_state_id.wrapping_add(1) & 0x7fff;
        self.container_state_id
    }
    fn push_frame(&mut self, frame: Vec<u8>) {
        self.outbound.push_back(frame);
    }

    fn push_broadcast(&mut self, bytes: &[u8]) {
        self.outbound.push_back(self.frames.copy(bytes));
    }

    fn take_play_batch(&mut self) -> Option<frame_pool::Batch> {
        self.frames.take_wire_batch(&mut self.outbound)
    }

    fn current_chunk(&self) -> ChunkPos {
        ChunkPos {
            x: (self.position[0].floor() as i32).div_euclid(16),
            z: (self.position[2].floor() as i32).div_euclid(16),
        }
    }

    fn info_entry(&self) -> PlayerInfoEntry {
        PlayerInfoEntry {
            chat_session: self.chat.session().cloned(),
            uuid: self.uuid,
            name: self.name.clone(),
            properties: self.properties.clone(),
            game_mode: self.game_mode as u8,
            listed: true,
            latency_ms: self.latency_ms,
            display_name: None,
            list_order: 0,
            show_hat: (self.skin_customisation & 0x40) != 0,
        }
    }

    fn add_entity_packet(&self) -> ClientboundMultiplayer {
        ClientboundMultiplayer::AddEntity {
            entity_id: self.entity_id,
            uuid: self.uuid,
            entity_type: PLAYER_ENTITY_TYPE_ID,
            position: self.position,
            velocity: [0.0, 0.0, 0.0],
            pitch: self.pitch,
            yaw: self.yaw,
            head_yaw: self.yaw,
            data: 0,
        }
    }
}

#[cfg(test)]
/// Wire descriptor for broadcasting a mob `AddEntity` packet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MobSpawnSpec {
    pub entity_id: i32,
    pub uuid: [u8; 16],
    pub entity_type: i32,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
}

#[cfg(test)]
fn multiplayer_wire_item_id(item: ItemId) -> Option<i32> {
    if item == COBBLESTONE_ITEM {
        return Some(62);
    }
    region_wire_item_id(item).or_else(|| region_tool_spec(item).map(|spec| spec.wire_id))
}

#[cfg(test)]
fn multiplayer_placeable_block(item: ItemId) -> Option<(BlockState, i32)> {
    if item == COBBLESTONE_ITEM {
        return Some((SURFACE, 14));
    }
    if item == COBBLED_DEEPSLATE_ITEM {
        return Some((DEEPSLATE, DEEPSLATE_WIRE_ID));
    }
    region_placeable_block(item)
}

#[allow(dead_code)]
fn multiplayer_wire_block_id(state: BlockState) -> Option<i32> {
    if state == AIR {
        return Some(0);
    }
    if state == SURFACE {
        return Some(14);
    }
    region_terrain_state_id(state)
}

fn is_instant_break_block(state: BlockState) -> bool {
    matches!(
        state,
        SHORT_GRASS
            | FERN
            | DEAD_BUSH
            | SEAGRASS
            | TALL_GRASS_LOWER
            | TALL_GRASS_UPPER
            | SUGAR_CANE
            | LILY_PAD
            | DANDELION
            | POPPY
            | BLUE_ORCHID
            | ALLIUM
            | AZURE_BLUET
            | RED_TULIP
            | OXEYE_DAISY
            | CORNFLOWER
            | BROWN_MUSHROOM
            | RED_MUSHROOM
            | PINK_PETALS
            | SUNFLOWER_LOWER
            | SUNFLOWER_UPPER
            | KELP
            | KELP_PLANT
            | SNOW_LAYER
            | MOSS_CARPET
            | CAVE_VINES_LIT
            | CAVE_VINES_PLANT_LIT
            | TORCH
            | WALL_TORCH_NORTH
            | WALL_TORCH_SOUTH
            | WALL_TORCH_WEST
            | WALL_TORCH_EAST
            | TNT
    )
}

pub(crate) struct MultiplayerWorld {
    editors: play::Editors,
    streams: streaming::StreamState,
    mob_audio: mob_sounds::Tracker,
    map_cursors: [u8; ironleaf_storage::region_checkpoint::MAX_SURVEYS],
    board: scoreboard::Scoreboard,
    offline_progress: BTreeMap<[u8; 16], progress::Progress>,
    operators: Option<crate::railway_config::MultiUuidAllowlist>,
    chat_authority: Option<Vec<u8>>,
    pub coordinator: Box<MultiplayerWorldCoordinator>,
    pub profile: Box<CandidateCoreProfile>,
    pub world_seed: i64,
    pub streaming_radius: i32,
    pub max_players: usize,
    pub world_tick: u64,
    pub players: BTreeMap<i32, PlayerSessionState>,
    pub uuid_to_entity: BTreeMap<[u8; 16], i32>,
    pub pending_intents: Vec<PlayerTickIntent>,
    pub prev_raining_broadcast: bool,
    pub difficulty: DifficultyWire,
}

struct MachineSyncUpdate {
    eid: i32,
    data: Vec<(i16, i16)>,
    slots: Vec<Option<RuntimeItemStack>>,
    frames: Vec<Vec<u8>>,
}

struct PlayerVitalsSample {
    eid: i32,
    uuid: [u8; 16],
    dim: VanillaDimensionId,
    pos: [f64; 3],
    prev_in_water: bool,
}

impl MultiplayerWorld {
    #[cfg(feature = "native-http")]
    pub(crate) fn open(
        config: &RailwayConfig,
        yard_policy: YardPolicy,
        max_players: usize,
    ) -> Result<Self, String> {
        Self::open_with_radius(
            config,
            yard_policy,
            max_players,
            ironleaf_integration::normal_region::STREAMING_OVERWORLD_RADIUS,
        )
    }

    #[cfg(feature = "native-http")]
    pub(crate) fn open_with_radius(
        config: &RailwayConfig,
        yard_policy: YardPolicy,
        max_players: usize,
        streaming_radius: i32,
    ) -> Result<Self, String> {
        let max_players = max_players.max(1);
        let coordinator = Box::new(
            MultiplayerWorldCoordinator::open_for_streaming(
                config,
                yard_policy,
                streaming_radius,
                streaming_radius.min(2),
                max_players,
            )
            .map_err(|e| format!("{e:?}"))?,
        );
        Self::open_with_coordinator(config, max_players, streaming_radius, coordinator)
    }

    #[cfg(test)]
    pub(crate) fn open_test_with_radius(
        config: &RailwayConfig,
        yard_policy: YardPolicy,
        max_players: usize,
        streaming_radius: i32,
    ) -> Result<Self, String> {
        let max_players = max_players.max(1);
        let coordinator = Box::new(
            MultiplayerWorldCoordinator::open_for_streaming(
                config,
                yard_policy,
                streaming_radius.max(1),
                0,
                max_players,
            )
            .map_err(|e| format!("{e:?}"))?,
        );
        Self::open_with_coordinator(config, max_players, streaming_radius, coordinator)
    }

    fn open_with_coordinator(
        config: &RailwayConfig,
        max_players: usize,
        streaming_radius: i32,
        mut coordinator: Box<MultiplayerWorldCoordinator>,
    ) -> Result<Self, String> {
        coordinator.set_auto_checkpoint_interval(Some(CHECKPOINT_INTERVAL_TICKS));
        coordinator.set_mob_spawning_enabled(false);
        // A restored dimension may already have cached terrain before
        // anyone visits it. Explicitly start all viewer windows empty.
        for dim in [
            VanillaDimensionId::Overworld,
            VanillaDimensionId::Nether,
            VanillaDimensionId::End,
        ] {
            coordinator
                .runtime_mut()
                .dimensions
                .dimension_mut(dim)
                .prioritize_simulation_chunks(&[], 0, 0, None);
        }

        let world_seed = config.world_seed();
        let profile = Box::new(CandidateCoreProfile::new().map_err(|e| format!("{e:?}"))?);
        let spawn_block = coordinator.runtime().default_spawn_pos;
        let spawn_dim = coordinator.runtime().default_spawn_dim;
        let spawn_chunk = ironleaf_world::chunk_position(spawn_block);
        let _ = coordinator
            .runtime_mut()
            .ensure_chunk(spawn_dim, spawn_chunk);
        if coordinator.loaded_checkpoint().is_none() {
            let mut found_dry = None;
            'find_spawn: for (ox, oz) in [(8, 8), (0, 0), (4, 4), (12, 12), (4, 12), (12, 4)] {
                let cpos = ChunkPos { x: 0, z: 0 };
                let _ = coordinator
                    .runtime_mut()
                    .ensure_chunk(VanillaDimensionId::Overworld, cpos);
                for y in (58..=120).rev() {
                    let ground = BlockPos { x: ox, y, z: oz };
                    let feet = BlockPos {
                        x: ox,
                        y: y + 1,
                        z: oz,
                    };
                    let head = BlockPos {
                        x: ox,
                        y: y + 2,
                        z: oz,
                    };
                    let g_ok = coordinator
                        .runtime()
                        .get_block(VanillaDimensionId::Overworld, ground)
                        .is_ok_and(|vs| {
                            vanilla_blocks::blocks_motion(vs)
                                && vanilla_blocks::fluid_at(vs).is_none()
                        });
                    let f_ok = coordinator
                        .runtime()
                        .get_block(VanillaDimensionId::Overworld, feet)
                        .is_ok_and(|vs| {
                            !vanilla_blocks::blocks_motion(vs)
                                && vanilla_blocks::fluid_at(vs).is_none()
                        });
                    let h_ok = coordinator
                        .runtime()
                        .get_block(VanillaDimensionId::Overworld, head)
                        .is_ok_and(|vs| {
                            !vanilla_blocks::blocks_motion(vs)
                                && vanilla_blocks::fluid_at(vs).is_none()
                        });
                    if g_ok && f_ok && h_ok {
                        found_dry = Some(feet);
                        break 'find_spawn;
                    }
                }
            }
            if let Some(dry) = found_dry {
                coordinator
                    .runtime_mut()
                    .set_default_spawn(VanillaDimensionId::Overworld, dry);
            }
        }

        let difficulty = DifficultyWire::from_i32(i32::from(coordinator.runtime().difficulty()))
            .map_err(|_| "invalid saved difficulty".to_owned())?;
        let prev_raining_broadcast = coordinator.runtime().weather.is_raining();

        Ok(Self {
            coordinator,
            profile,
            world_seed,
            streaming_radius,
            max_players,
            world_tick: 0,
            players: BTreeMap::new(),
            uuid_to_entity: BTreeMap::new(),
            pending_intents: Vec::new(),
            prev_raining_broadcast,
            difficulty,
            operators: config.operators().cloned(),
            chat_authority: config.chat_authority.clone(),
            map_cursors: [0; ironleaf_storage::region_checkpoint::MAX_SURVEYS],
            editors: Default::default(),
            streams: Default::default(),
            mob_audio: Default::default(),
            board: Default::default(),
            offline_progress: BTreeMap::new(),
        })
    }

    #[cfg(test)]
    pub(crate) fn active_player_count(&self) -> usize {
        self.players.len()
    }

    #[cfg(test)]
    fn stage_chunk_frame(&mut self, pos: ChunkPos) -> Result<Vec<u8>, &'static str> {
        self.stage_chunk_frame_in_dim(VanillaDimensionId::Overworld, pos)
    }

    fn stage_chunk_frame_in_dim(
        &mut self,
        dim: VanillaDimensionId,
        pos: ChunkPos,
    ) -> Result<Vec<u8>, &'static str> {
        self.coordinator
            .runtime_mut()
            .stage_chunk_compressed(
                dim,
                pos,
                MAXIMUM_VANILLA_CHUNK_BYTES,
                Some(COMPRESSION_THRESHOLD),
            )
            .map_err(|_| "failed to stage vanilla chunk")
    }

    fn player_slot_to_inventory_menu_slot_full(slot_idx: usize) -> Option<usize> {
        match slot_idx {
            0..=8 => Some(HOTBAR_START + slot_idx),
            9..=35 => Some(slot_idx),
            36 => Some(8),
            37 => Some(7),
            38 => Some(6),
            39 => Some(5),
            40 => Some(45),
            _ => None,
        }
    }

    fn equipment_packet_for(&self, player: &PlayerSessionState) -> ClientboundMultiplayer {
        let rp = self.coordinator.runtime().players.get(&player.uuid);
        let slot_entry = |slot: EquipmentSlot, idx: usize| -> EquipmentEntry {
            let stack = rp
                .and_then(|r| r.slots.get(idx))
                .and_then(|s| s.as_ref().map(RuntimeItemStack::to_java_stack));
            EquipmentEntry::from_vanilla(slot, stack.as_ref())
        };
        let main_idx = usize::from(player.selected_slot.min(8));
        ClientboundMultiplayer::SetEquipment {
            entity_id: player.entity_id,
            slots: vec![
                slot_entry(EquipmentSlot::MainHand, main_idx),
                slot_entry(EquipmentSlot::OffHand, 40),
                slot_entry(EquipmentSlot::Feet, 36),
                slot_entry(EquipmentSlot::Legs, 37),
                slot_entry(EquipmentSlot::Chest, 38),
                slot_entry(EquipmentSlot::Head, 39),
            ],
        }
    }

    fn held_placeable_vanilla_for(
        &self,
        uuid: [u8; 16],
        selected_slot: u8,
        hand: u8,
    ) -> Option<VanillaBlockState> {
        let idx = if hand == 1 {
            40
        } else {
            usize::from(selected_slot.min(8))
        };
        let held_id = self
            .coordinator
            .runtime()
            .players
            .get(&uuid)
            .and_then(|rp| rp.slots.get(idx))
            .and_then(|s| s.as_ref().map(|r| r.item))
            .filter(|id| id.is_valid())?;
        let bid = vanilla_items::placed_block(held_id)?;
        vanilla_blocks::default_state(bid)
    }

    pub(crate) fn can_admit_player(&self, uuid: &[u8; 16]) -> Result<(), &'static str> {
        if self.uuid_to_entity.contains_key(uuid) {
            return Err("player UUID is already connected");
        }
        if self.players.len() >= self.max_players {
            return Err("multiplayer world is full");
        }
        if !self.coordinator.has_player_save_slot(uuid) {
            return Err("no free player save slots");
        }
        Ok(())
    }

    pub(crate) fn admit_player(
        &mut self,
        uuid: [u8; 16],
        name: String,
        properties: Vec<ProfileProperty>,
    ) -> Result<i32, &'static str> {
        self.admit_with_queue(uuid, name, properties, PlayQueue::default())
    }

    fn admit_with_queue(
        &mut self,
        uuid: [u8; 16],
        name: String,
        properties: Vec<ProfileProperty>,
        outbound: PlayQueue,
    ) -> Result<i32, &'static str> {
        let (
            entity_id,
            mut start_pos,
            ticks_stepped,
            rotation,
            admitted_slot,
            admitted_health,
            admitted_dead,
            admitted_grounded,
            admitted_food,
            admitted_saturation,
        ) = {
            let admitted = self
                .coordinator
                .admit_player_with_username(uuid, &name, None)
                .map_err(|e| match e {
                    crate::multiplayer_host::MultiplayerError::Admission(
                        crate::multiplayer_host::MultiplayerAdmissionError::UuidNotAllowed,
                    ) => "player UUID not on multiplayer allowlist",
                    crate::multiplayer_host::MultiplayerError::Admission(
                        crate::multiplayer_host::MultiplayerAdmissionError::AlreadyActive,
                    ) => "player UUID is already connected",
                    crate::multiplayer_host::MultiplayerError::Admission(
                        crate::multiplayer_host::MultiplayerAdmissionError::WorldFull,
                    ) => "multiplayer world is full",
                    _ => "multiplayer coordinator admission failed",
                })?;
            (
                admitted.entity_id,
                admitted.position,
                admitted.ticks_stepped,
                admitted.rotation,
                admitted.selected_slot,
                admitted.health,
                admitted.dead,
                admitted.grounded,
                admitted.food,
                admitted.saturation,
            )
        };

        let coordinator_spawn_pos = start_pos;
        let has_saved = self.coordinator.has_saved_player(&uuid);
        let is_new_saved_player = !has_saved
            && self
                .coordinator
                .loaded_checkpoint()
                .is_none_or(|coord_state| {
                    !coord_state.players.iter().any(|p| p.player_uuid == uuid)
                });
        if is_new_saved_player && ticks_stepped == 0 {
            start_pos = self.coordinator.runtime().default_spawn_location().1;
            if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
                if rp.slots[1].is_none() {
                    rp.slots[1] =
                        Some(RuntimeItemStack::new(legacy_to_vanilla_item(DIRT_ITEM), 64));
                }
                if rp.slots[2].is_none() {
                    rp.slots[2] = Some(RuntimeItemStack::new(
                        legacy_to_vanilla_item(OAK_PLANKS_ITEM),
                        64,
                    ));
                }
            }
        }
        let (
            rt_pos,
            rt_yaw,
            rt_pitch,
            rt_slot,
            rt_health,
            rt_food,
            rt_sat,
            rt_air,
            rt_dim,
            rt_effects,
        ) = if let Some(rp) = self.coordinator.runtime().players.get(&uuid) {
            (
                Some(rp.position),
                rp.yaw,
                rp.pitch,
                rp.selected_slot,
                rp.health,
                i32::from(rp.food),
                rp.saturation,
                rp.air_ticks,
                rp.dimension,
                rp.effects.as_slice().to_vec(),
            )
        } else {
            (
                None,
                rotation[0],
                rotation[1],
                admitted_slot,
                admitted_health,
                admitted_food,
                admitted_saturation,
                300,
                VanillaDimensionId::Overworld,
                Vec::new(),
            )
        };
        if (has_saved || ticks_stepped > 0)
            && let Some(pos) = rt_pos
            && pos.iter().all(|v| v.is_finite())
        {
            start_pos = pos;
        }
        if !start_pos.iter().all(|v| v.is_finite()) {
            start_pos = self.coordinator.runtime().default_spawn_location().1;
        }
        let yaw = if has_saved || ticks_stepped > 0 {
            rt_yaw
        } else {
            rotation[0]
        };
        let pitch = if has_saved || ticks_stepped > 0 {
            rt_pitch
        } else {
            rotation[1]
        };
        let selected_slot = (if has_saved || ticks_stepped > 0 {
            rt_slot
        } else {
            admitted_slot
        })
        .min(8);
        let admitted_health = if has_saved || ticks_stepped > 0 {
            rt_health
        } else {
            admitted_health
        };
        let admitted_food = if has_saved || ticks_stepped > 0 {
            rt_food
        } else {
            admitted_food
        };
        let admitted_saturation = if has_saved || ticks_stepped > 0 {
            rt_sat
        } else {
            admitted_saturation
        };
        let admitted_air_ticks = rt_air;
        let active_dim = rt_dim;
        let game_mode = self
            .coordinator
            .runtime()
            .players
            .get(&uuid)
            .and_then(|rp| GameModeWire::from_i32(i32::from(rp.game_mode_id())).ok())
            .unwrap_or(GameModeWire::Survival);
        let mayfly = matches!(game_mode, GameModeWire::Creative | GameModeWire::Spectator);
        self.coordinator.runtime_mut().update_player_movement(
            uuid,
            start_pos,
            yaw,
            pitch,
            admitted_grounded,
            None,
            None,
        );
        if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
            rp.selected_slot = selected_slot;
        }

        let center_chunk = ChunkPos {
            x: (start_pos[0].floor() as i32).div_euclid(16),
            z: (start_pos[2].floor() as i32).div_euclid(16),
        };
        let teleport_id = 1;

        let mut active_effects = BTreeSet::new();
        for eff in &rt_effects {
            active_effects.insert(i32::from(eff.id.0));
        }

        let mut player = PlayerSessionState {
            chat: Default::default(),
            chat_sequence: 0,
            chat_visibility: multiplayer_packets::ChatVisibilityWire::Full,
            brand: None,
            pending_ping: None,
            progress: self
                .offline_progress
                .get(&uuid)
                .cloned()
                .unwrap_or_default(),
            entity_id,
            uuid,
            name: name.clone(),
            properties,
            dimension: active_dim,
            position: start_pos,
            last_broadcast_pos: start_pos,
            yaw,
            pitch,
            grounded: admitted_grounded,
            selected_slot,
            health: admitted_health,
            last_food: admitted_food,
            last_saturation: admitted_saturation,
            last_air_ticks: admitted_air_ticks,
            last_absorption: 0.,
            dead: admitted_dead || admitted_health <= 0.0,
            last_keepalive_id: None,
            last_keepalive_sent_at: None,
            latency_ms: 0,
            pending_teleport_id: Some(teleport_id),
            last_teleport_id: teleport_id,
            last_teleport_retry: None,
            center_chunk,
            simulation_distance: self.simulation_distance(active_dim, true),
            reported_missing_map: false,
            sent_chunks: Default::default(),
            pending_chunks: VecDeque::new(),
            chunk_flow: streaming::ChunkFlow::initial(),
            dirty_motion: false,
            pending_swing: None,
            open_container: None,
            open_machine_data: Vec::new(),
            open_machine_slots: Vec::new(),
            #[cfg(test)]
            next_container_id: 1,
            container_state_id: 1,
            active_effects,
            dragon_boss_bar_visible: false,
            mining: None,
            active_use: None,
            last_appearance: None,
            block_head_in_water: false,
            game_mode,
            op_level: crate::railway_config::initial_permission_level(
                self.operators.as_ref(),
                &uuid,
            ),
            invulnerable: mayfly,
            mayfly,
            flying: game_mode == GameModeWire::Spectator,
            instabuild: game_mode == GameModeWire::Creative,
            client_view_distance: None,
            skin_customisation: 0x7f,
            main_hand: HumanoidArm::Right,
            received_position_this_tick: false,
            received_movement_this_tick: false,
            known_movement: [0.0; 3],
            riding_jump_charge: 0,
            sleeping: false,
            fall_flying: false,
            cooldowns: BTreeMap::new(),
            pending_disconnect: false,
            pending_teleport_pos: Some(start_pos),
            movement: movement::Tracker::default(),
            view: visibility::View::default(),
            sound_limits: Default::default(),
            outbound,
            frames: frame_pool::FramePool::default(),
        };

        let initial_frames = self.build_initial_join_frames(&mut player, teleport_id)?;
        for frame in initial_frames {
            player.push_frame(frame);
        }
        if let Ok(time_frame) = self.encode_set_time_frame() {
            player.push_frame(time_frame);
        }
        if let Ok(health_frame) = encode_multiplayer_frame(&ClientboundMultiplayer::SetHealth {
            health: player.health,
            food: admitted_food,
            saturation: admitted_saturation,
        }) {
            player.push_frame(health_frame);
        }
        if admitted_air_ticks != 300
            && let Ok(air_frame) = encode_player_air_supply_frame(entity_id, admitted_air_ticks)
        {
            player.push_frame(air_frame);
        }
        for eff in &rt_effects {
            let flags = u8::from(eff.ambient)
                | (u8::from(eff.show_particles) << 1)
                | (u8::from(eff.show_icon) << 2);
            if let Ok(ef) = encode_multiplayer_frame(&ClientboundMultiplayer::UpdateMobEffect {
                entity_id,
                effect_id: i32::from(eff.id.0),
                amplifier: i32::from(eff.amplifier),
                duration_ticks: eff.duration,
                flags,
            }) {
                player.push_frame(ef);
            }
        }
        if let Some(rp) = self.coordinator.runtime().players.get(&uuid) {
            player.sync_absorption(rp.absorption, rp.effects.has(EffectId::ABSORPTION));
        }
        if active_dim == VanillaDimensionId::Overworld {
            let w = &self.coordinator.runtime().weather;
            if w.is_raining() || w.rain_level > 0.0 || w.thunder_level > 0.0 {
                if w.is_raining()
                    && let Ok(f) = encode_multiplayer_frame(&ClientboundMultiplayer::GameEvent {
                        event_id: 1,
                        param: 0.0,
                    })
                {
                    player.push_frame(f);
                }
                if let Ok(f) = encode_multiplayer_frame(&ClientboundMultiplayer::GameEvent {
                    event_id: 7,
                    param: w.rain_level,
                }) {
                    player.push_frame(f);
                }
                if let Ok(f) = encode_multiplayer_frame(&ClientboundMultiplayer::GameEvent {
                    event_id: 8,
                    param: w.thunder_level,
                }) {
                    player.push_frame(f);
                }
            }
        }
        if active_dim == VanillaDimensionId::End {
            let boss = &self.coordinator.runtime().dragon_fight.boss_event;
            if boss.visible
                && let Ok(f) = encode_multiplayer_frame(&ClientboundMultiplayer::BossEvent {
                    uuid: boss.uuid,
                    operation: BossEventOperation::Add {
                        name: NbtTextComponent::Plain("Ender Dragon".to_owned()),
                        progress: boss.progress.clamp(0.0, 1.0),
                        color: 5,
                        overlay: 0,
                        darken_screen: boss.darken_screen,
                        play_music: boss.play_music,
                        create_world_fog: boss.create_world_fog,
                    },
                })
            {
                player.push_frame(f);
                player.dragon_boss_bar_visible = true;
            }
        }
        if !admitted_dead && start_pos != coordinator_spawn_pos {
            self.pending_intents.push(PlayerTickIntent {
                player_uuid: uuid,
                move_to: Some(start_pos),
                grounded: Some(admitted_grounded),
                rotation: None,
                selected_slot: None,
                action: None,
            });
        }

        // Collect all chunks in radius window outside the 3x3 inner batch, nearest first.
        let radius = self.streaming_radius;
        let mut outer = Vec::new();
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let pos = ChunkPos {
                    x: center_chunk.x + dx,
                    z: center_chunk.z + dz,
                };
                if !player.sent_chunks.contains(&pos) {
                    outer.push(pos);
                }
            }
        }
        sort_chunks_for_streaming(&mut outer, center_chunk);
        player.pending_chunks.extend(outer);

        // Inform the joining player of existing online players (same-dim for entity spawns) and vice versa.
        let mut tab_entries = Vec::with_capacity(self.players.len() + 1);
        tab_entries.push(player.info_entry());
        self.prepare_player_snapshots(active_dim, player.entity_id);
        let mut existing_spawn_frames = Vec::new();
        for existing in self.players.values() {
            tab_entries.push(existing.info_entry());
            if existing.dimension == active_dim {
                existing_spawn_frames.extend(self.player_spawn(existing)?.frames);
                if let Some(frame) = self.player_attribute_frame(existing.entity_id, existing.uuid)
                {
                    existing_spawn_frames.push(frame);
                }
                existing_spawn_frames.push(encode_multiplayer_frame(
                    &ClientboundMultiplayer::EntityPositionSync {
                        entity_id: existing.entity_id,
                        position: existing.position,
                        yaw: existing.yaw,
                        pitch: existing.pitch,
                        on_ground: existing.grounded,
                    },
                )?);
                existing_spawn_frames.push(encode_multiplayer_frame(
                    &self.equipment_packet_for(existing),
                )?);
            }
        }
        let all_info_frame = encode_multiplayer_frame(&ClientboundMultiplayer::PlayerInfoUpdate {
            actions: PLAYER_INFO_ADD_PLAYER
                | multiplayer_packets::PLAYER_INFO_INITIALIZE_CHAT
                | PLAYER_INFO_UPDATE_GAME_MODE
                | PLAYER_INFO_UPDATE_LISTED
                | PLAYER_INFO_UPDATE_LATENCY
                | PLAYER_INFO_UPDATE_HAT,
            entries: tab_entries,
        })?;
        player.push_frame(all_info_frame);
        for packet in self.board.snapshot() {
            player.push_frame(encode_multiplayer_frame(&packet)?);
        }
        player.push_frame(encode_multiplayer_frame(
            &ClientboundMultiplayer::TabList {
                header: NbtTextComponent::literal("Ironleaf"),
                footer: NbtTextComponent::literal("Multiplayer"),
            },
        )?);
        player.push_frame(encode_multiplayer_frame(
            &player.progress.recipe_settings(),
        )?);
        if let Some(update) = player.progress.initial() {
            player.push_frame(encode_multiplayer_frame(&update)?);
        }
        for frame in existing_spawn_frames {
            player.push_frame(frame);
        }

        let join_info_frame =
            encode_multiplayer_frame(&ClientboundMultiplayer::PlayerInfoUpdate {
                actions: PLAYER_INFO_ADD_PLAYER
                    | multiplayer_packets::PLAYER_INFO_INITIALIZE_CHAT
                    | PLAYER_INFO_UPDATE_GAME_MODE
                    | PLAYER_INFO_UPDATE_LISTED
                    | PLAYER_INFO_UPDATE_LATENCY
                    | PLAYER_INFO_UPDATE_HAT,
                entries: vec![player.info_entry()],
            })?;
        let spawn = self.player_spawn(&player)?;
        player.last_appearance = Some(spawn.appearance);
        let join_attributes = self.player_attribute_frame(player.entity_id, player.uuid);
        let join_sync_frame =
            encode_multiplayer_frame(&ClientboundMultiplayer::EntityPositionSync {
                entity_id: player.entity_id,
                position: player.position,
                yaw: player.yaw,
                pitch: player.pitch,
                on_ground: player.grounded,
            })?;
        let join_equip_frame = encode_multiplayer_frame(&self.equipment_packet_for(&player))?;
        let join_chat_frame = encode_system_chat_frame(format!("{name} joined the game"))?;

        for other in self.players.values_mut() {
            other.push_frame(join_info_frame.clone());
            if other.dimension == active_dim {
                for frame in &spawn.frames {
                    other.push_frame(frame.clone());
                }
                other.push_frame(join_sync_frame.clone());
                other.push_frame(join_equip_frame.clone());
                if let Some(frame) = &join_attributes {
                    other.push_frame(frame.clone());
                }
            }
            other.push_broadcast(&join_chat_frame);
        }
        player.push_frame(join_chat_frame);

        self.uuid_to_entity.insert(uuid, entity_id);
        self.offline_progress.remove(&uuid);
        self.players.insert(entity_id, player);
        self.refresh_entities_for(entity_id);
        self.refresh_chunk_priorities(active_dim);
        Ok(entity_id)
    }

    fn encode_player_inventory_content_frame(
        &self,
        uuid: [u8; 16],
        state_id: i32,
    ) -> Result<Vec<u8>, &'static str> {
        let slots = self
            .coordinator
            .runtime()
            .menu_slots(uuid, 0)
            .ok_or("missing player inventory")?
            .iter()
            .map(|slot| slot.as_ref().map(RuntimeItemStack::to_java_stack))
            .collect();
        let carried = self
            .coordinator
            .runtime()
            .players
            .get(&uuid)
            .and_then(|rp| rp.cursor.as_ref().map(RuntimeItemStack::to_java_stack));
        let inv_payload = encode_vanilla_container_content(
            &VanillaContainerContent {
                container_id: 0,
                state_id,
                slots,
                carried,
            },
            InventoryLimits::vanilla_extended(),
        )
        .map_err(|_| "failed to encode player inventory content")?;
        encode_play_frame(0x12, &inv_payload)
    }

    fn build_initial_join_frames(
        &mut self,
        player: &mut PlayerSessionState,
        teleport_id: i32,
    ) -> Result<Vec<Vec<u8>>, &'static str> {
        let dim_wire_id = vanilla_dimension_type_wire_id(player.dimension.as_str()).unwrap_or(0);
        let max_players_i32 = i32::try_from(self.max_players).unwrap_or(64);
        let join_payload = encode_join(
            JoinInput {
                dimensions: &[
                    "minecraft:overworld",
                    "minecraft:the_nether",
                    "minecraft:the_end",
                ],
                fields: JoinFields {
                    player_id: player.entity_id,
                    hardcore: false,
                    maximum_players: max_players_i32,
                    chunk_radius: self.streaming_radius.max(1),
                    simulation_distance: player.simulation_distance,
                    reduced_debug_info: false,
                    show_death_screen: true,
                    limited_crafting: false,
                    spawn: CommonSpawnInfo {
                        dimension_type: dim_wire_id,
                        dimension_key: player.dimension.as_str(),
                        seed: self.world_seed,
                        current_mode: player.game_mode as u8,
                        previous_mode: None,
                        debug: false,
                        flat: false,
                        last_death: None,
                        portal_cooldown: 0,
                        sea_level: dimension_sea_level(player.dimension),
                    },
                    online_mode: true,
                    secure_chat: false,
                },
            },
            JoinLimits {
                maximum_payload_bytes: ironleaf_java::join::MAXIMUM_PAYLOAD_BYTES,
                maximum_dimensions: ironleaf_java::join::MAXIMUM_DIMENSIONS,
                maximum_identifier_bytes: ironleaf_java::join::MAXIMUM_IDENTIFIER_BYTES,
            },
        )
        .map_err(|_| "failed to encode multiplayer Join packet")?;

        let spawn_block = self.coordinator.runtime().default_spawn_pos;
        let packed_spawn = packed_position::pack(spawn_block.x, spawn_block.y, spawn_block.z)
            .map_err(|_| "spawn coordinates outside packed bounds")?;
        let CandidateLevel {
            difficulty,
            border,
            clocks,
            default_spawn,
            tick_rate,
            tick_steps,
        } = encode_candidate_level_in_dimension(
            &self.profile,
            (player.center_chunk.x, player.center_chunk.z),
            self.coordinator.runtime().default_spawn_dim.as_str(),
            packed_spawn,
            LevelLimits {
                maximum_payload_bytes: 256,
            },
            true,
            true,
        )
        .map_err(|_| "failed to encode candidate level packets")?;

        let state_limits = BootstrapStateLimits {
            maximum_payload_bytes: 16,
        };
        let state =
            encode_candidate_state(player.center_chunk.x, player.center_chunk.z, state_limits)
                .map_err(|_| "failed to encode candidate state packets")?;

        let selected_payload = gameplay_inventory::encode_inventory_payload(
            &InventoryPayload::Selected(player.selected_slot),
            InventoryLimits::finite_default(),
        )
        .map_err(|_| "failed to encode SetHeldSlot")?;

        let pos_payload = encode_play_cb(
            &ClientboundPlay::Position(PositionCorrection {
                teleport_id,
                position_bits: [
                    player.position[0].to_bits(),
                    player.position[1].to_bits(),
                    player.position[2].to_bits(),
                ],
                delta_bits: [0; 3],
                rotation_bits: [player.yaw.to_bits(), player.pitch.to_bits()],
                flags: 0,
            }),
            play_limits(),
        )
        .map_err(|_| "failed to encode initial PlayerPosition")?;

        let inv_frame =
            self.encode_player_inventory_content_frame(player.uuid, player.container_state_id)?;

        let mut frames = Vec::with_capacity(28);
        frames.push(encode_play_frame(0x32, &join_payload)?);
        let diff_locked = self.coordinator.runtime().difficulty_locked();
        let diff_frame = encode_multiplayer_frame(&ClientboundMultiplayer::ChangeDifficulty {
            difficulty: self.difficulty,
            locked: diff_locked,
        })
        .unwrap_or_else(|_| encode_play_frame(0x0a, difficulty.as_bytes()).unwrap_or_default());
        frames.push(diff_frame);
        let abilities_frame = encode_multiplayer_frame(&ClientboundMultiplayer::PlayerAbilities {
            invulnerable: player.invulnerable,
            flying: player.flying,
            can_fly: player.mayfly,
            instabuild: player.instabuild,
            flying_speed: 0.05,
            walking_speed: 0.1,
        })
        .unwrap_or_else(|_| {
            encode_play_frame(0x41, state.abilities.as_bytes()).unwrap_or_default()
        });
        frames.push(abilities_frame);
        frames.push(encode_play_frame(0x6b, &selected_payload)?);
        frames.push(encode_play_frame(0x49, &pos_payload)?);
        frames.push(encode_play_frame(0x2c, border.as_bytes())?);
        frames.push(encode_play_frame(0x73, clocks.as_bytes())?);
        frames.push(encode_play_frame(0x63, default_spawn.as_bytes())?);
        frames.push(encode_play_frame(0x27, &[13, 0, 0, 0, 0])?);
        frames.push(encode_play_frame(0x82, tick_rate.as_bytes())?);
        frames.push(encode_play_frame(0x83, tick_steps.as_bytes())?);
        frames.push(encode_play_frame(0x60, state.cache.as_bytes())?);
        frames.push(inv_frame);
        if let Some(recipes_frame) = Self::cached_update_recipes_frame() {
            frames.push(recipes_frame);
        }
        if let Ok(commands_frame) =
            encode_multiplayer_frame(&build_commands_packet(player.op_level))
        {
            frames.push(commands_frame);
        }
        if let Ok(op_frame) = encode_multiplayer_frame(&ClientboundMultiplayer::EntityEvent {
            entity_id: player.entity_id,
            event_id: (24 + player.op_level.min(4)) as i8,
        }) {
            frames.push(op_frame);
        }
        if let Ok(gamerules_frame) =
            encode_multiplayer_frame(&ClientboundMultiplayer::GameRuleValues {
                values: self.coordinator.runtime().all_gamerule_pairs(),
            })
        {
            frames.push(gamerules_frame);
        }
        if let Some(frame) = self.player_attribute_frame(player.entity_id, player.uuid) {
            frames.push(frame);
        }
        if let Some(rp) = self.coordinator.runtime().players.get(&player.uuid)
            && let Ok(xp_frame) = encode_multiplayer_frame(&ClientboundMultiplayer::SetExperience {
                progress: rp.xp_progress,
                level: rp.xp_level as i32,
                total_experience: rp.xp_total as i32,
            })
        {
            frames.push(xp_frame);
        }

        // Inner 3x3 chunk batch (or 1x1 when streaming_radius == 0 in tests) wrapped in ChunkBatchStart/Finish.
        frames.push(encode_play_frame(0x0c, &[])?);
        let inner_r = if self.streaming_radius == 0 { 0 } else { 1 };
        let mut inner_chunks = Vec::with_capacity(9);
        for dx in -inner_r..=inner_r {
            for dz in -inner_r..=inner_r {
                inner_chunks.push(ChunkPos {
                    x: player.center_chunk.x + dx,
                    z: player.center_chunk.z + dz,
                });
            }
        }
        sort_chunks_for_streaming(&mut inner_chunks, player.center_chunk);
        for chunk_pos in &inner_chunks {
            let chunk_frame = self.stage_chunk_frame_in_dim(player.dimension, *chunk_pos)?;
            player.sent_chunks.insert(*chunk_pos);
            frames.push(chunk_frame);
        }
        let batch_size = i32::try_from(inner_chunks.len()).map_err(|_| "chunk batch too large")?;
        frames.push(encode_multiplayer_frame(
            &ClientboundMultiplayer::ChunkBatchFinished { batch_size },
        )?);
        frames.push(encode_play_frame(0x6a, state.health.as_bytes())?);
        Ok(frames)
    }

    pub(crate) fn remove_player(&mut self, entity_id: i32) {
        self.cancel_respawn(entity_id);
        let Some(player) = self.players.remove(&entity_id) else {
            return;
        };
        self.refresh_chunk_priorities(player.dimension);
        self.uuid_to_entity.remove(&player.uuid);
        if self.offline_progress.len() >= 128 {
            self.offline_progress.pop_first();
        }
        self.offline_progress.insert(player.uuid, player.progress);
        self.pending_intents
            .retain(|intent| intent.player_uuid != player.uuid);
        if self.coordinator.retire_player(player.uuid).is_err() {
            eprintln!("Ironleaf player retirement failed");
        }
        if self.players.is_empty() {
            if self.coordinator.enqueue_checkpoint().is_err() {
                eprintln!("Ironleaf last-player checkpoint enqueue failed");
            }
            return;
        }
        if let (Ok(rm_entity), Ok(rm_info), Ok(leave_chat)) = (
            encode_multiplayer_frame(&ClientboundMultiplayer::RemoveEntities(vec![entity_id])),
            encode_multiplayer_frame(&ClientboundMultiplayer::PlayerInfoRemove(vec![player.uuid])),
            encode_system_chat_frame(format!("{} left the game", player.name)),
        ) {
            for other in self.players.values_mut() {
                other.push_frame(rm_entity.clone());
                other.push_frame(rm_info.clone());
                other.push_frame(leave_chat.clone());
            }
        }
    }

    pub(crate) fn handle_client_packet(&mut self, entity_id: i32, packet_id: i32, payload: &[u8]) {
        if self
            .players
            .get(&entity_id)
            .is_none_or(|p| p.pending_disconnect || p.outbound.overflow().is_some())
        {
            return;
        }
        match packet_id {
            0x00 => {
                // AcceptTeleportation: MC 26.3 includes id + pos/rot, while legacy callers
                // may send only the leading VarInt id.
                if let Ok(ServerboundMultiplayer::AcceptTeleportation {
                    id,
                    x,
                    y,
                    z,
                    y_rot,
                    x_rot,
                }) = multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_accept_teleportation(
                        entity_id,
                        id,
                        Some(([x, y, z], y_rot, x_rot)),
                    );
                } else {
                    let mut r = Reader::new(payload);
                    if let Ok(tid) = r.varint()
                        && r.remaining().is_empty()
                    {
                        self.handle_accept_teleportation(entity_id, tid, None);
                    }
                }
            }
            multiplayer_packets::SERVERBOUND_CHANGE_DIFFICULTY_ID => {
                if let Ok(ServerboundMultiplayer::ChangeDifficulty { difficulty }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                    && self
                        .players
                        .get(&entity_id)
                        .is_some_and(|p| p.op_level >= 2)
                    && self
                        .coordinator
                        .runtime_mut()
                        .set_difficulty(difficulty as u8)
                        .is_ok()
                {
                    self.coordinator.mark_dirty();
                    self.difficulty = difficulty;
                    let locked = self.coordinator.runtime().difficulty_locked();
                    if let Ok(frame) =
                        encode_multiplayer_frame(&ClientboundMultiplayer::ChangeDifficulty {
                            difficulty,
                            locked,
                        })
                    {
                        self.push_frame_to_all(frame);
                    }
                }
            }
            multiplayer_packets::SERVERBOUND_LOCK_DIFFICULTY_ID => {
                if let Ok(ServerboundMultiplayer::LockDifficulty { locked }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                    && self
                        .players
                        .get(&entity_id)
                        .is_some_and(|p| p.op_level >= 2)
                {
                    self.coordinator.mark_dirty();
                    let new_locked = self.coordinator.runtime_mut().set_difficulty_locked(locked);
                    if let Ok(frame) =
                        encode_multiplayer_frame(&ClientboundMultiplayer::ChangeDifficulty {
                            difficulty: self.difficulty,
                            locked: new_locked,
                        })
                    {
                        self.push_frame_to_all(frame);
                    }
                }
            }
            multiplayer_packets::SERVERBOUND_CHANGE_GAME_MODE_ID => {
                if let Ok(ServerboundMultiplayer::ChangeGameMode { mode }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                    && self
                        .players
                        .get(&entity_id)
                        .is_some_and(|p| p.op_level >= 2)
                {
                    self.set_player_game_mode(entity_id, mode);
                }
            }
            multiplayer_packets::SERVERBOUND_CLIENT_TICK_END_ID if payload.is_empty() => {
                if let Some(player) = self.players.get_mut(&entity_id) {
                    if !player.received_movement_this_tick {
                        player.known_movement = [0.0; 3];
                    }
                    player.received_movement_this_tick = false;
                    player.received_position_this_tick = false;
                    let uuid = player.uuid;
                    let _ = self.coordinator.runtime_mut().on_client_tick_end(uuid);
                }
            }
            multiplayer_packets::SERVERBOUND_COMMAND_SUGGESTION_ID => {
                if let Ok(ServerboundMultiplayer::CommandSuggestion { id, command }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_command_suggestion(entity_id, id, &command);
                }
            }
            multiplayer_packets::SERVERBOUND_SET_COMMAND_MINECART_ID => {
                if let Some(p) = self.players.get(&entity_id)
                    && !p.dead
                    && p.op_level >= 2
                    && p.game_mode == GameModeWire::Creative
                    && self.coordinator.runtime().rule_bool("command_blocks_work")
                    && let Ok(ServerboundMultiplayer::SetCommandMinecart {
                        entity_id: cart,
                        command,
                        track_output,
                    }) = multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    let shard = &mut self
                        .coordinator
                        .runtime_mut()
                        .dim_runtime_mut(p.dimension)
                        .entities;
                    if shard.get(cart).is_some_and(|e| {
                        e.pos
                            .iter()
                            .zip(p.position)
                            .map(|(a, b)| (a - b).powi(2))
                            .sum::<f64>()
                            <= 36.0
                    }) {
                        shard.configure_command_cart(cart, command, track_output);
                    }
                }
            }
            multiplayer_packets::SERVERBOUND_SET_GAME_RULE_ID => {
                if let Ok(ServerboundMultiplayer::SetGameRule { entries }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                    && self
                        .players
                        .get(&entity_id)
                        .is_some_and(|p| p.op_level >= 2)
                {
                    let mut any_changed = false;
                    let mut inactive = None;
                    for (key, value) in entries {
                        if self
                            .coordinator
                            .runtime_mut()
                            .set_gamerule(&key, &value)
                            .is_ok()
                        {
                            any_changed = true;
                            if !GameRuleMap::has_runtime_effect(&key) {
                                inactive.get_or_insert(key);
                            }
                        }
                    }
                    if any_changed {
                        self.sync_gamerules_side_effects_and_broadcast();
                    }
                    // One notice per batch, even for a full settings screen.
                    if let Some(key) = inactive
                        && let Ok(frame) = encode_system_chat_frame(format!(
                            "Setting {key} is stored but has no gameplay effect yet."
                        ))
                        && let Some(p) = self.players.get_mut(&entity_id)
                    {
                        p.push_frame(frame);
                    }
                }
            }
            multiplayer_packets::SERVERBOUND_EDIT_BOOK_ID => {
                if let Ok(ServerboundMultiplayer::EditBook { slot, pages, title }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                    && let Some((uuid, dead)) =
                        self.players.get(&entity_id).map(|p| (p.uuid, p.dead))
                    && !dead
                    && let Ok(slot_idx) = usize::try_from(slot)
                {
                    let sign = title.is_some();
                    if self
                        .coordinator
                        .runtime_mut()
                        .edit_writable_book(uuid, slot_idx, pages, title, sign)
                        .unwrap_or(false)
                    {
                        if sign {
                            self.advance_player(entity_id, progress::WRITE);
                        }
                        self.coordinator.mark_dirty();
                        self.send_player_inventory_slot(entity_id, slot_idx);
                        self.broadcast_equipment_in_dim(entity_id);
                        self.flush_runtime_events_for_player(uuid);
                    }
                }
            }
            multiplayer_packets::SERVERBOUND_SET_BEACON_ID => {
                if let Ok(ServerboundMultiplayer::SetBeacon {
                    primary_effect_id,
                    secondary_effect_id,
                }) = multiplayer_packets::decode_serverbound(packet_id, payload)
                    && let Some((uuid, dead, beacon_pos_opt)) = self
                        .players
                        .get(&entity_id)
                        .map(|p| (p.uuid, p.dead, p.open_container.and_then(|(_, bp)| bp)))
                    && !dead
                    && let Some(beacon_pos) = beacon_pos_opt
                {
                    let primary = primary_effect_id
                        .and_then(|id| u8::try_from(id).ok())
                        .map(EffectId)
                        .filter(|e| e.is_valid());
                    let secondary = secondary_effect_id
                        .and_then(|id| u8::try_from(id).ok())
                        .map(EffectId)
                        .filter(|e| e.is_valid());
                    if self
                        .coordinator
                        .runtime_mut()
                        .purchase_beacon_effects(uuid, beacon_pos, primary, secondary)
                        .unwrap_or(false)
                    {
                        self.coordinator.mark_dirty();
                        self.flush_all_runtime_events();
                    }
                }
            }
            multiplayer_packets::SERVERBOUND_BUNDLE_ITEM_SELECTED_ID => {
                if let Ok(ServerboundMultiplayer::BundleItemSelected {
                    slot_id,
                    selected_item_index,
                }) = multiplayer_packets::decode_serverbound(packet_id, payload)
                    && let Some((uuid, dead, open_cid)) = self.players.get(&entity_id).map(|p| {
                        (
                            p.uuid,
                            p.dead,
                            p.open_container.map_or(0, |(cid, _)| cid as u8),
                        )
                    })
                    && !dead
                    && let Ok(slot_idx) = usize::try_from(slot_id)
                {
                    let _ = self.coordinator.runtime_mut().select_bundle_item(
                        uuid,
                        open_cid,
                        slot_idx,
                        selected_item_index,
                    );
                }
            }
            multiplayer_packets::SERVERBOUND_CONTAINER_SLOT_STATE_CHANGED_ID => {
                if let Ok(ServerboundMultiplayer::ContainerSlotStateChanged {
                    slot_id,
                    container_id,
                    new_state,
                }) = multiplayer_packets::decode_serverbound(packet_id, payload)
                    && let Some((dim, dead, open_info)) = self
                        .players
                        .get(&entity_id)
                        .map(|p| (p.dimension, p.dead, p.open_container))
                    && !dead
                    && let Some((active_cid, Some(pos))) = open_info
                    && active_cid == container_id
                    && let Ok(slot_idx) = usize::try_from(slot_id)
                {
                    let disabled = !new_state;
                    if self
                        .coordinator
                        .runtime_mut()
                        .toggle_crafter_slot(dim, pos, slot_idx, disabled)
                        .unwrap_or(false)
                    {
                        self.coordinator.mark_dirty();
                        if let Ok(df) =
                            encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetData {
                                container_id,
                                property: slot_id as i16,
                                value: i16::from(disabled),
                            })
                        {
                            for p in self.players.values_mut() {
                                if p.dimension == dim
                                    && p.open_container.is_some_and(|(_, bp)| bp == Some(pos))
                                {
                                    p.push_frame(df.clone());
                                }
                            }
                        }
                    }
                }
            }
            multiplayer_packets::SERVERBOUND_SPECTATOR_ACTION_ID => {
                if let Ok(ServerboundMultiplayer::SpectatorAction { spectate_entity_id }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_spectator_action(entity_id, spectate_entity_id);
                }
            }
            multiplayer_packets::SERVERBOUND_TELEPORT_TO_ENTITY_ID => {
                if let Ok(ServerboundMultiplayer::TeleportToEntity { uuid: target_uuid }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_teleport_to_entity(entity_id, target_uuid);
                }
            }
            multiplayer_packets::SERVERBOUND_CLIENT_INFORMATION_ID => {
                if let Ok(ServerboundMultiplayer::ClientInformation {
                    chat_visibility,
                    view_distance,
                    model_customisation,
                    main_hand,
                    ..
                }) = multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    if let Some(p) = self.players.get_mut(&entity_id) {
                        p.chat_visibility = chat_visibility;
                    }
                    self.handle_client_information(
                        entity_id,
                        view_distance,
                        model_customisation,
                        main_hand,
                    );
                }
            }
            0x0b => {
                // ChunkBatchReceived(f32 rate)
                if let Ok(bytes) = <[u8; 4]>::try_from(payload)
                    && let Some(player) = self.players.get_mut(&entity_id)
                {
                    player.chunk_flow.acknowledge(f32::from_be_bytes(bytes));
                }
            }
            multiplayer_packets::SERVERBOUND_PLAYER_LOADED_ID if payload.is_empty() => {
                if let Some(uuid) = self.players.get(&entity_id).map(|p| p.uuid) {
                    let _ = self.coordinator.runtime_mut().set_client_loaded(uuid);
                }
            }
            0x1c => {
                // KeepAlive response
                if let Ok(ServerboundMultiplayer::KeepAlive { id }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    let updated_entry = if let Some(player) = self.players.get_mut(&entity_id)
                        && player.last_keepalive_id == Some(id)
                    {
                        player.last_keepalive_id = None;
                        let rtt_ms = player.last_keepalive_sent_at.take().map_or(0, |sent| {
                            i32::try_from(sent.elapsed().as_millis()).unwrap_or(i32::MAX)
                        });
                        player.latency_ms = rtt_ms;
                        Some(player.info_entry())
                    } else {
                        None
                    };
                    if let Some(entry) = updated_entry
                        && let Ok(frame) =
                            encode_multiplayer_frame(&ClientboundMultiplayer::PlayerInfoUpdate {
                                actions: PLAYER_INFO_UPDATE_LATENCY,
                                entries: vec![entry],
                            })
                    {
                        self.push_frame_to_all(frame);
                    }
                }
            }
            0x1e..=0x21 => {
                match gameplay::decode_serverbound(
                    packet_id,
                    payload,
                    GameplayLimits {
                        maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
                    },
                ) {
                    Ok(ServerboundGameplay::Move(mv)) => {
                        self.handle_movement(entity_id, mv);
                    }
                    Ok(_) => {}
                    Err(_) => {
                        self.disconnect_player(entity_id, "Invalid move player packet received");
                    }
                }
            }
            0x36 => {
                if let Ok(ServerboundGameplay::SelectedSlot(slot)) = gameplay::decode_serverbound(
                    packet_id,
                    payload,
                    GameplayLimits {
                        maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
                    },
                ) {
                    if (0..=8).contains(&slot) {
                        self.handle_selected_slot(entity_id, slot as u8);
                    } else {
                        self.disconnect_player(entity_id, "Invalid hotbar selection");
                    }
                }
            }
            0x29 => {
                match gameplay::decode_serverbound(
                    packet_id,
                    payload,
                    GameplayLimits {
                        maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
                    },
                ) {
                    Ok(ServerboundGameplay::Action(action)) => {
                        self.handle_block_action(entity_id, action);
                    }
                    Ok(_) => {}
                    Err(err) => {
                        eprintln!(
                            "Original Ironleaf multiplayer gameplay decode refused (id=0x{packet_id:02x}): {err:?}"
                        );
                    }
                }
            }
            0x42 => {
                match gameplay::decode_serverbound(
                    packet_id,
                    payload,
                    GameplayLimits {
                        maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
                    },
                ) {
                    Ok(ServerboundGameplay::UseItemOn(use_on)) => {
                        self.handle_use_item_on(entity_id, use_on);
                    }
                    Ok(_) => {}
                    Err(err) => {
                        eprintln!(
                            "Original Ironleaf multiplayer gameplay decode refused (id=0x{packet_id:02x}): {err:?}"
                        );
                    }
                }
            }
            multiplayer_packets::SERVERBOUND_ATTACK_ID => {
                if let Ok(ServerboundMultiplayer::Attack { entity_id: target }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_pvp_attack(entity_id, target);
                }
            }
            multiplayer_packets::SERVERBOUND_INTERACT_ID => {
                if let Ok(ServerboundMultiplayer::Interact {
                    entity_id: target,
                    hand,
                    location,
                    using_secondary_action,
                }) = multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_interact_entity(
                        entity_id,
                        target,
                        hand,
                        location,
                        using_secondary_action,
                    );
                }
            }
            multiplayer_packets::SERVERBOUND_PING_REQUEST_ID => {
                if let Ok(ServerboundMultiplayer::PingRequest { time }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                    && let Ok(frame) =
                        encode_multiplayer_frame(&ClientboundMultiplayer::PongResponse { time })
                    && let Some(player) = self.players.get_mut(&entity_id)
                {
                    player.push_frame(frame);
                }
            }
            multiplayer_packets::SERVERBOUND_PLAYER_ABILITIES_ID => {
                if let Ok(ServerboundMultiplayer::PlayerAbilities { flying }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                    && let Some(player) = self.players.get_mut(&entity_id)
                {
                    player.flying = flying && player.mayfly;
                }
            }
            multiplayer_packets::SERVERBOUND_PICK_ITEM_FROM_BLOCK_ID => {
                if let Ok(ServerboundMultiplayer::PickItemFromBlock { pos, include_data }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_pick_item_from_block(entity_id, pos, include_data);
                }
            }
            multiplayer_packets::SERVERBOUND_PICK_ITEM_FROM_ENTITY_ID => {
                if let Ok(ServerboundMultiplayer::PickItemFromEntity {
                    entity_id: target,
                    include_data,
                }) = multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_pick_item_from_entity(entity_id, target, include_data);
                }
            }
            multiplayer_packets::SERVERBOUND_SET_CREATIVE_MODE_SLOT_ID => {
                if let Ok(ServerboundMultiplayer::SetCreativeModeSlot { slot, item }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_set_creative_mode_slot(entity_id, slot, item);
                }
            }
            multiplayer_packets::SERVERBOUND_SIGN_UPDATE_ID => {
                if let Ok(ServerboundMultiplayer::SignUpdate { pos, lines, slot }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_sign_update(entity_id, pos, lines, slot);
                }
            }
            multiplayer_packets::SERVERBOUND_CONTAINER_BUTTON_CLICK_ID => {
                if let Ok(ServerboundMultiplayer::ContainerButtonClick {
                    container_id,
                    button_id,
                }) = multiplayer_packets::decode_serverbound(packet_id, payload)
                    && let Some(uuid) = self.players.get(&entity_id).map(|p| p.uuid)
                    && let Ok(cid_u8) = u8::try_from(container_id)
                    && let Ok(res) = self
                        .coordinator
                        .runtime_mut()
                        .click_container_button(uuid, cid_u8, button_id)
                {
                    self.apply_container_click_result(entity_id, uuid, res);
                }
            }
            multiplayer_packets::SERVERBOUND_MOVE_VEHICLE_ID => {
                if let Ok(ServerboundMultiplayer::MoveVehicle {
                    position,
                    y_rot,
                    x_rot,
                    ..
                }) = multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    if !position.iter().all(|v| v.is_finite())
                        || !y_rot.is_finite()
                        || !x_rot.is_finite()
                    {
                        self.disconnect_player(entity_id, "Invalid move vehicle packet received");
                        return;
                    }
                    if let Some(p) = self.players.get_mut(&entity_id)
                        && let Some(rider) = self.coordinator.runtime().players.get(&p.uuid)
                    {
                        let shard = &self
                            .coordinator
                            .runtime()
                            .dim_runtime(rider.dimension)
                            .entities;
                        let Some(vehicle) = shard
                            .get(rider.entity_id)
                            .and_then(|e| e.riding_entity_id)
                            .and_then(|id| shard.get(id))
                            .filter(|e| e.passenger_ids.first() == Some(&rider.entity_id))
                        else {
                            return;
                        };
                        let discrepancy = vehicle
                            .pos
                            .iter()
                            .zip(position)
                            .map(|(a, b)| (a - b).powi(2))
                            .sum::<f64>();
                        let (position, y_rot, x_rot) = if discrepancy > 4.0 {
                            (vehicle.pos, vehicle.yaw, vehicle.pitch)
                        } else {
                            (position, y_rot, x_rot)
                        };
                        if let Ok(mv_frame) =
                            encode_multiplayer_frame(&ClientboundMultiplayer::MoveVehicle {
                                position,
                                y_rot,
                                x_rot,
                            })
                        {
                            p.push_frame(mv_frame);
                        }
                    }
                }
            }
            multiplayer_packets::SERVERBOUND_PADDLE_BOAT_ID => {
                if let Ok(ServerboundMultiplayer::PaddleBoat { left, right }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                    && let Some((uuid, dim)) =
                        self.players.get(&entity_id).map(|p| (p.uuid, p.dimension))
                {
                    if !self.coordinator.runtime_mut().step_player_mount_or_boat(
                        uuid,
                        RiderVehicleInput::default(),
                        Some(left),
                        Some(right),
                    ) {
                        return;
                    }
                    let boat_eid = self
                        .coordinator
                        .runtime()
                        .players
                        .get(&uuid)
                        .and_then(|rp| {
                            self.coordinator
                                .runtime()
                                .dim_runtime(dim)
                                .entities
                                .get(rp.entity_id)
                                .and_then(|e| e.riding_entity_id)
                        });
                    if let Some(boat_eid) = boat_eid
                        && let Ok(paddle_frame) =
                            encode_multiplayer_frame(&ClientboundMultiplayer::SetEntityData {
                                entity_id: boat_eid,
                                entries: vec![
                                    EntityDataEntry::new(
                                        data_idx::BOAT_PADDLE_LEFT,
                                        EntityDataValue::Boolean(left),
                                    ),
                                    EntityDataEntry::new(
                                        data_idx::BOAT_PADDLE_RIGHT,
                                        EntityDataValue::Boolean(right),
                                    ),
                                ],
                            })
                    {
                        self.announce_entity(dim, boat_eid);
                        for p in self.players.values_mut().filter(|p| p.dimension == dim) {
                            p.entity_metadata(boat_eid, &paddle_frame);
                        }
                    }
                }
            }
            multiplayer_packets::SERVERBOUND_PLACE_RECIPE_ID => {
                if let Ok(ServerboundMultiplayer::PlaceRecipe {
                    container_id,
                    recipe_display_id,
                    use_max_items,
                }) = multiplayer_packets::decode_serverbound(packet_id, payload)
                    && let Some(uuid) = self.players.get(&entity_id).map(|p| p.uuid)
                    && let Ok(cid_u8) = u8::try_from(container_id)
                    && let Ok(ridx) = usize::try_from(recipe_display_id)
                    && RECIPE_INDEX.get(ridx).is_some()
                    && let Ok(res) = self.coordinator.runtime_mut().place_recipe_in_open_grid(
                        uuid,
                        cid_u8,
                        ridx,
                        use_max_items,
                    )
                {
                    self.apply_container_click_result(entity_id, uuid, res);
                }
            }
            multiplayer_packets::SERVERBOUND_PLAYER_COMMAND_ID => {
                if let Ok(ServerboundMultiplayer::PlayerCommand { action, data, .. }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_player_command(entity_id, action, data);
                }
            }
            multiplayer_packets::SERVERBOUND_PLAYER_INPUT_ID => {
                if let Ok(ServerboundMultiplayer::PlayerInput(flags)) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_player_input(entity_id, flags);
                }
            }
            multiplayer_packets::SERVERBOUND_RENAME_ITEM_ID => {
                if let Ok(ServerboundMultiplayer::RenameItem { name }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                    && let Some(uuid) = self.players.get(&entity_id).map(|p| p.uuid)
                    && let Ok(res) = self
                        .coordinator
                        .runtime_mut()
                        .rename_open_anvil_item(uuid, &name)
                {
                    self.apply_container_click_result(entity_id, uuid, res);
                }
            }
            multiplayer_packets::SERVERBOUND_SELECT_TRADE_ID => {
                if let Ok(ServerboundMultiplayer::SelectTrade { slot }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                    && let Some(uuid) = self.players.get(&entity_id).map(|p| p.uuid)
                    && let Ok(res) = self
                        .coordinator
                        .runtime_mut()
                        .select_merchant_trade(uuid, slot)
                {
                    self.apply_container_click_result(entity_id, uuid, res);
                }
            }
            multiplayer_packets::SERVERBOUND_SWING_ID => {
                self.handle_pvp_swing(entity_id);
            }
            multiplayer_packets::SERVERBOUND_CHAT_ID
            | multiplayer_packets::SERVERBOUND_CHAT_COMMAND_ID
            | multiplayer_packets::SERVERBOUND_CHAT_COMMAND_SIGNED_ID
            | multiplayer_packets::SERVERBOUND_CHAT_ACK_ID
            | multiplayer_packets::SERVERBOUND_CHAT_SESSION_UPDATE_ID => {
                if !multiplayer_packets::decode_serverbound(packet_id, payload)
                    .is_ok_and(|packet| self.process_chat(entity_id, packet).is_ok())
                {
                    self.disconnect_player(entity_id, "Chat validation failed");
                }
            }
            multiplayer_packets::SERVERBOUND_CLIENT_COMMAND_ID => {
                if let Ok(ServerboundMultiplayer::ClientCommand(action)) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    match action {
                        ClientCommandAction::PerformRespawn => self.handle_respawn(entity_id),
                        ClientCommandAction::RequestGameruleValues => {
                            if let Ok(gf) =
                                encode_multiplayer_frame(&ClientboundMultiplayer::GameRuleValues {
                                    values: self.coordinator.runtime().all_gamerule_pairs(),
                                })
                                && let Some(player) = self.players.get_mut(&entity_id)
                            {
                                player.push_frame(gf);
                            }
                        }
                        ClientCommandAction::RequestStats => {
                            if let Some(p) = self.players.get_mut(&entity_id) {
                                p.progress.send_stats(&mut p.outbound);
                            }
                        }
                    }
                }
            }
            multiplayer_packets::SERVERBOUND_USE_ITEM_ID => {
                if let Ok(ServerboundMultiplayer::UseItem { hand, sequence, .. }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_use_item(entity_id, hand, sequence);
                }
            }
            multiplayer_packets::SERVERBOUND_CONTAINER_CLOSE_ID => {
                if let Ok(ServerboundMultiplayer::ContainerClose { container_id }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_container_close(entity_id, container_id);
                }
            }
            multiplayer_packets::SERVERBOUND_CONTAINER_CLICK_ID => {
                if let Ok(click @ ServerboundMultiplayer::ContainerClick { .. }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_container_click(entity_id, click);
                }
            }
            _ => {
                if let Ok(packet) = multiplayer_packets::decode_serverbound(packet_id, payload) {
                    self.handle_extra_play(entity_id, packet);
                }
            }
        }
    }

    pub(crate) fn disconnect_player(&mut self, entity_id: i32, reason: &str) {
        let Some(player) = self.players.get_mut(&entity_id) else {
            return;
        };
        player.pending_disconnect = true;
        player.mining = None;
        player.active_use = None;
        if let Ok(frame) = encode_multiplayer_frame(&ClientboundMultiplayer::Disconnect {
            reason: NbtTextComponent::Plain(reason.to_owned()),
        }) {
            player.push_frame(frame);
        }
    }

    fn handle_accept_teleportation(
        &mut self,
        entity_id: i32,
        tid: i32,
        pos_rot: Option<([f64; 3], f32, f32)>,
    ) {
        if let Some((pos, yaw, pitch)) = pos_rot
            && (!pos.iter().all(|v| v.is_finite()) || !yaw.is_finite() || !pitch.is_finite())
        {
            self.disconnect_player(entity_id, "Invalid teleport confirmation received");
            return;
        }
        let loaded_uuid = {
            let Some(player) = self.players.get_mut(&entity_id) else {
                return;
            };
            if player.pending_teleport_id == Some(tid) {
                player.pending_teleport_id = None;
                player.pending_teleport_pos = None;
                Some(player.uuid)
            } else {
                None
            }
        };
        if let Some(uuid) = loaded_uuid {
            let _ = self.coordinator.runtime_mut().set_client_loaded(uuid);
        }
    }

    fn handle_client_information(
        &mut self,
        entity_id: i32,
        view_distance: i8,
        skin_customisation: u8,
        main_hand: HumanoidArm,
    ) {
        let clamped_vd = i32::from(view_distance).clamp(2, 32);
        let (uuid, dim, info_entry, center, prev_vd) = {
            let Some(player) = self.players.get_mut(&entity_id) else {
                return;
            };
            let prev = player.client_view_distance;
            player.client_view_distance = Some(clamped_vd);
            player.skin_customisation = skin_customisation;
            player.main_hand = main_hand;
            (
                player.uuid,
                player.dimension,
                player.info_entry(),
                player.center_chunk,
                prev,
            )
        };
        if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
            rp.skin_customisation = skin_customisation;
            rp.main_hand_right = matches!(main_hand, HumanoidArm::Right);
        }
        if let Ok(info_frame) =
            encode_multiplayer_frame(&ClientboundMultiplayer::PlayerInfoUpdate {
                actions: PLAYER_INFO_UPDATE_HAT,
                entries: vec![info_entry],
            })
        {
            self.push_frame_to_all(info_frame);
        }
        if let Ok(meta_frame) = encode_multiplayer_frame(&ClientboundMultiplayer::SetEntityData {
            entity_id,
            entries: vec![
                EntityDataEntry::new(
                    data_idx::PLAYER_MAIN_HAND,
                    EntityDataValue::HumanoidArm(main_hand),
                ),
                EntityDataEntry::new(
                    data_idx::PLAYER_MODE_CUSTOMISATION,
                    EntityDataValue::Byte(skin_customisation as i8),
                ),
            ],
        }) {
            self.push_frame_to_dim(dim, meta_frame);
        }
        if prev_vd != Some(clamped_vd) {
            self.update_player_chunk_window(entity_id, center, center);
        }
    }

    pub(crate) fn send_player_commands_and_op(&mut self, entity_id: i32) {
        let Some(op_level) = self.players.get(&entity_id).map(|p| p.op_level) else {
            return;
        };
        let cmd_frame = encode_multiplayer_frame(&build_commands_packet(op_level)).ok();
        let op_frame = encode_multiplayer_frame(&ClientboundMultiplayer::EntityEvent {
            entity_id,
            event_id: (24 + op_level.min(4)) as i8,
        })
        .ok();
        if let Some(player) = self.players.get_mut(&entity_id) {
            if let Some(cf) = cmd_frame {
                player.push_frame(cf);
            }
            if let Some(ef) = op_frame {
                player.push_frame(ef);
            }
        }
    }

    pub(crate) fn set_player_op_level(&mut self, entity_id: i32, level: u8) {
        let clamped = level.min(4);
        if let Some(player) = self.players.get_mut(&entity_id) {
            player.op_level = clamped;
        }
        self.send_player_commands_and_op(entity_id);
    }

    pub(crate) fn set_player_game_mode(&mut self, entity_id: i32, mode: GameModeWire) {
        if self
            .players
            .get(&entity_id)
            .is_some_and(|p| p.game_mode != mode)
        {
            self.cancel_mining(entity_id);
        }
        let (uuid, invuln, mayfly, flying, instabuild, info_entry) = {
            let Some(player) = self.players.get_mut(&entity_id) else {
                return;
            };
            player.game_mode = mode;
            player.invulnerable = matches!(mode, GameModeWire::Creative | GameModeWire::Spectator);
            player.mayfly = matches!(mode, GameModeWire::Creative | GameModeWire::Spectator);
            if mode == GameModeWire::Spectator {
                player.flying = true;
            } else {
                player.flying = player.flying && player.mayfly;
            }
            player.instabuild = mode == GameModeWire::Creative;
            (
                player.uuid,
                player.invulnerable,
                player.mayfly,
                player.flying,
                player.instabuild,
                player.info_entry(),
            )
        };
        self.coordinator.mark_dirty();
        let _ = self.coordinator.set_player_invulnerable(uuid, invuln);
        if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
            rp.creative = mode == GameModeWire::Creative;
            rp.spectator = mode == GameModeWire::Spectator;
            rp.adventure = mode == GameModeWire::Adventure;
            rp.allow_flight = mayfly;
        }
        if let Ok(info_frame) =
            encode_multiplayer_frame(&ClientboundMultiplayer::PlayerInfoUpdate {
                actions: PLAYER_INFO_UPDATE_GAME_MODE,
                entries: vec![info_entry],
            })
        {
            self.push_frame_to_all(info_frame);
        }
        if let Some(player) = self.players.get_mut(&entity_id) {
            if let Ok(ge_frame) = encode_multiplayer_frame(&ClientboundMultiplayer::GameEvent {
                event_id: 3,
                param: f32::from(mode as u8),
            }) {
                player.push_frame(ge_frame);
            }
            if let Ok(ab_frame) =
                encode_multiplayer_frame(&ClientboundMultiplayer::PlayerAbilities {
                    invulnerable: invuln,
                    flying,
                    can_fly: mayfly,
                    instabuild,
                    flying_speed: 0.05,
                    walking_speed: 0.1,
                })
            {
                player.push_frame(ab_frame);
            }
        }
        self.send_player_commands_and_op(entity_id);
    }

    fn inventory_menu_slot_to_player_slot(menu_slot: i16) -> Option<usize> {
        match menu_slot {
            5 => Some(39),
            6 => Some(38),
            7 => Some(37),
            8 => Some(36),
            9..=35 => Some(menu_slot as usize),
            36..=44 => Some((menu_slot - 36) as usize),
            45 => Some(40),
            _ => None,
        }
    }

    fn handle_set_creative_mode_slot(
        &mut self,
        entity_id: i32,
        slot: i16,
        item: Option<UntrustedSlotStackWire>,
    ) {
        let Some((uuid, dim, ppos, instabuild, dead)) = self
            .players
            .get(&entity_id)
            .map(|p| (p.uuid, p.dimension, p.position, p.instabuild, p.dead))
        else {
            return;
        };
        if dead || !instabuild {
            return;
        }
        let runtime_stack = if let Some(wire) = item {
            // Reject malformed, duplicate and conflicting overrides atomically.
            // A rejected stack must never become a slot-clear request.
            let mut seen = [false; gameplay_inventory::VANILLA_DATA_COMPONENT_COUNT as usize];
            for id in wire
                .added_components
                .iter()
                .map(|(id, _)| id)
                .chain(&wire.removed_components)
            {
                let Some(flag) = seen.get_mut(*id as usize) else {
                    return;
                };
                if std::mem::replace(flag, true) {
                    return;
                }
            }
            let mut added_components = Vec::new();
            for (id, bytes) in wire.added_components {
                let Ok(value) = gameplay_inventory::ItemDataComponent::decode_payload(id, &bytes)
                else {
                    return;
                };
                added_components.push(value);
            }
            let Ok(count) = u8::try_from(wire.count) else {
                return;
            };
            let Some(stack) = RuntimeItemStack::from_java_stack(&VanillaItemStack {
                item_id: wire.item_id,
                count,
                added_components,
                removed_components: wire.removed_components,
            }) else {
                return;
            };
            if count > stack.max_stack_size() {
                return;
            }
            Some(stack)
        } else {
            None
        };

        if slot == -1 {
            if let Some(st) = runtime_stack
                && self.coordinator.runtime().can_drop_now(dim)
                && self
                    .coordinator
                    .runtime_mut()
                    .spawn_item_stack_entity(dim, ppos, st)
                    .is_ok()
            {
                self.coordinator.mark_dirty();
                self.flush_runtime_events_for_player(uuid);
            }
            return;
        }
        let Some(rp_slot_idx) = Self::inventory_menu_slot_to_player_slot(slot) else {
            return;
        };
        if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
            rp.slots[rp_slot_idx] = runtime_stack;
        }
        self.coordinator.mark_dirty();
        self.send_player_inventory_slot(entity_id, rp_slot_idx);
        self.broadcast_equipment_in_dim(entity_id);
        if (36..=40).contains(&rp_slot_idx) || rp_slot_idx < 9 {
            self.emit_player_attributes(entity_id);
        }
    }

    fn handle_pick_item_from_block(&mut self, entity_id: i32, pos: [i32; 3], _include_data: bool) {
        let Some((dim, ppos, dead, eye_h)) = self.players.get(&entity_id).map(|p| {
            let eh = self.player_eye_height(entity_id);
            (p.dimension, p.position, p.dead, eh)
        }) else {
            return;
        };
        if dead {
            return;
        }
        let bpos = BlockPos {
            x: pos[0],
            y: pos[1],
            z: pos[2],
        };
        if block_aabb_distance_sq([ppos[0], ppos[1] + eye_h, ppos[2]], bpos) > 36.0 {
            return;
        }
        let Some(vs) = self.current_block_at_in_dim(dim, bpos) else {
            return;
        };
        let Some(item_id) = vanilla_blocks::state_to_block(vs)
            .and_then(vanilla_blocks::block_meta)
            .and_then(|m| vanilla_items::item_from_name(m.name))
        else {
            return;
        };
        self.try_pick_item(entity_id, item_id);
    }

    fn handle_pick_item_from_entity(
        &mut self,
        entity_id: i32,
        target_id: i32,
        _include_data: bool,
    ) {
        let Some((dim, ppos, dead, eye_h)) = self.players.get(&entity_id).map(|p| {
            let eh = self.player_eye_height(entity_id);
            (p.dimension, p.position, p.dead, eh)
        }) else {
            return;
        };
        if dead {
            return;
        }
        let Some(snap) = self.coordinator.runtime().entity_snapshot(dim, target_id) else {
            return;
        };
        let dx = snap.position[0] - ppos[0];
        let dy = snap.position[1] - (ppos[1] + eye_h);
        let dz = snap.position[2] - ppos[2];
        if dx * dx + dy * dy + dz * dz > 36.0 {
            return;
        }
        let egg_name = snap.type_id.meta().map(|m| format!("{}_spawn_egg", m.name));
        let Some(item_id) = egg_name.as_deref().and_then(vanilla_items::item_from_name) else {
            return;
        };
        self.try_pick_item(entity_id, item_id);
    }

    fn try_pick_item(&mut self, entity_id: i32, item_id: VanillaItemId) {
        if !item_id.is_valid() {
            return;
        }
        let Some((uuid, cur_selected, instabuild)) = self
            .players
            .get(&entity_id)
            .map(|p| (p.uuid, p.selected_slot.min(8), p.instabuild))
        else {
            return;
        };
        let mut new_selected: Option<u8> = None;
        let mut dirty_slots: Vec<usize> = Vec::new();
        if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
            if let Some(hb_idx) =
                (0..9).find(|&i| rp.slots[i].as_ref().is_some_and(|s| s.item == item_id))
            {
                new_selected = Some(hb_idx as u8);
            } else if let Some(inv_idx) =
                (9..36).find(|&i| rp.slots[i].as_ref().is_some_and(|s| s.item == item_id))
            {
                let target_hb = (0..9)
                    .find(|&i| rp.slots[i].is_none())
                    .unwrap_or_else(|| usize::from(cur_selected));
                rp.slots.swap(target_hb, inv_idx);
                new_selected = Some(target_hb as u8);
                dirty_slots.push(target_hb);
                dirty_slots.push(inv_idx);
            } else if instabuild {
                let target_hb = if rp.slots[usize::from(cur_selected)].is_none() {
                    usize::from(cur_selected)
                } else {
                    (0..9)
                        .find(|&i| rp.slots[i].is_none())
                        .unwrap_or_else(|| usize::from(cur_selected))
                };
                rp.slots[target_hb] = Some(RuntimeItemStack::new(item_id, 1));
                new_selected = Some(target_hb as u8);
                dirty_slots.push(target_hb);
            }
        }
        for sidx in dirty_slots {
            self.send_player_inventory_slot(entity_id, sidx);
        }
        if let Some(slot) = new_selected {
            self.handle_selected_slot(entity_id, slot);
            if let Some(player) = self.players.get_mut(&entity_id)
                && let Ok(hf) = encode_multiplayer_frame(&ClientboundMultiplayer::SetHeldSlot {
                    slot: i32::from(slot),
                })
            {
                player.push_frame(hf);
            }
        }
    }

    fn encode_sign_nbt(front: &[String; 4], back: &[String; 4], waxed: bool) -> Vec<u8> {
        fn push_prefixed_str(out: &mut Vec<u8>, s: &str) {
            let units: Vec<u16> = s.encode_utf16().collect();
            let limits = Mutf8Limits {
                maximum_utf16_units: 384,
                maximum_bytes: 1536,
            };
            let mut buf = [0_u8; 1540];
            if let Ok(len) = encode_prefixed_mutf8(&units, limits, &mut buf) {
                out.extend_from_slice(&buf[..len]);
            } else {
                out.extend_from_slice(&0_u16.to_be_bytes());
            }
        }
        fn push_sign_side(out: &mut Vec<u8>, key: &str, lines: &[String; 4]) {
            out.push(0x0a);
            push_prefixed_str(out, key);
            out.push(0x09);
            push_prefixed_str(out, "messages");
            out.push(0x08);
            out.extend_from_slice(&4_i32.to_be_bytes());
            for line in lines {
                push_prefixed_str(out, line);
            }
            out.push(0x00);
        }
        let mut out = Vec::with_capacity(128);
        out.push(0x0a);
        out.push(0x01);
        push_prefixed_str(&mut out, "is_waxed");
        out.push(u8::from(waxed));
        push_sign_side(&mut out, "front_text", front);
        push_sign_side(&mut out, "back_text", back);
        out.push(0x00);
        out
    }

    fn handle_sign_update(
        &mut self,
        entity_id: i32,
        pos: [i32; 3],
        lines: [String; 4],
        slot: SignTextSlotWire,
    ) {
        let Some((dim, ppos, dead, eye_h)) = self.players.get(&entity_id).map(|p| {
            let eh = self.player_eye_height(entity_id);
            (p.dimension, p.position, p.dead, eh)
        }) else {
            return;
        };
        if dead {
            return;
        }
        let bpos = BlockPos {
            x: pos[0],
            y: pos[1],
            z: pos[2],
        };
        if block_aabb_distance_sq([ppos[0], ppos[1] + eye_h, ppos[2]], bpos) > 64.0 {
            return;
        }
        let Some(vs) = self.current_block_at_in_dim(dim, bpos) else {
            return;
        };
        let bname = vanilla_blocks::state_to_block(vs)
            .and_then(vanilla_blocks::block_meta)
            .map_or("", |m| m.name);
        let be_type_id = if bname.ends_with("hanging_sign") {
            vanilla_blocks::block_entity_type_from_name("hanging_sign")
        } else if bname.ends_with("_sign") {
            vanilla_blocks::block_entity_type_from_name("sign")
        } else {
            None
        };
        let Some(be_type) = be_type_id else {
            return;
        };
        let sanitized: [String; 4] = std::array::from_fn(|i| lines[i].chars().take(384).collect());
        let mut front = [String::new(), String::new(), String::new(), String::new()];
        let mut back = [String::new(), String::new(), String::new(), String::new()];
        let nbt_limits = NbtLimits {
            maximum_bytes: 8192,
            maximum_depth: 16,
            maximum_tags: 512,
            maximum_collection_length: 256,
            maximum_string_bytes: 1024,
        };
        if let Some(existing) = self
            .coordinator
            .runtime()
            .dim_runtime(dim)
            .block_entities
            .get(&bpos)
            && let Ok(root) = ironleaf_nbt::views::view_exact(
                &existing.nbt_payload,
                ironleaf_nbt::RootMode::UnnamedNetwork,
                nbt_limits,
            )
            && let ironleaf_nbt::views::ValueView::Compound(comp) = root.value
        {
            if let Ok(Some(ironleaf_nbt::views::ValueView::Byte(1))) = comp.find_first(b"is_waxed")
            {
                return;
            }
            let extract_side = |key: &[u8], dst: &mut [String; 4]| {
                if let Ok(Some(ironleaf_nbt::views::ValueView::Compound(side))) =
                    comp.find_first(key)
                    && let Ok(Some(ironleaf_nbt::views::ValueView::List(msgs))) =
                        side.find_first(b"messages")
                {
                    for (idx, item) in msgs.iter().take(4).enumerate() {
                        if let Ok(ironleaf_nbt::views::ValueView::String(bytes)) = item {
                            dst[idx] = String::from_utf8_lossy(bytes).into_owned();
                        }
                    }
                }
            };
            extract_side(b"front_text", &mut front);
            extract_side(b"back_text", &mut back);
        }
        match slot {
            SignTextSlotWire::Front => front = sanitized,
            SignTextSlotWire::Back => back = sanitized,
        }
        let nbt = Self::encode_sign_nbt(&front, &back, false);
        self.coordinator
            .runtime_mut()
            .dim_runtime_mut(dim)
            .block_entities
            .insert(
                bpos,
                ironleaf_model::BlockEntityRecord {
                    pos: bpos,
                    be_type,
                    nbt_payload: nbt.clone(),
                },
            );
        self.coordinator.mark_dirty();
        if let Ok(frame) = encode_multiplayer_frame(&ClientboundMultiplayer::BlockEntityData {
            pos,
            block_entity_type: i32::from(be_type.0),
            nbt,
        }) {
            self.push_frame_to_dim(dim, frame);
        }
    }

    fn handle_interact_entity(
        &mut self,
        entity_id: i32,
        target_id: i32,
        hand: Hand,
        _location: [f64; 3],
        using_secondary_action: bool,
    ) {
        let Some((uuid, dim, ppos, dead, selected_slot, eye_h)) =
            self.players.get(&entity_id).map(|p| {
                let eh = self.player_eye_height(entity_id);
                (p.uuid, p.dimension, p.position, p.dead, p.selected_slot, eh)
            })
        else {
            return;
        };
        if dead {
            return;
        }
        let target_pos = self
            .coordinator
            .runtime()
            .entity_snapshot(dim, target_id)
            .map(|s| s.position)
            .or_else(|| {
                self.players
                    .get(&target_id)
                    .filter(|t| t.dimension == dim)
                    .map(|t| t.position)
            });
        let Some(tpos) = target_pos else {
            return;
        };
        let dx = tpos[0] - ppos[0];
        let dy = tpos[1] - (ppos[1] + eye_h);
        let dz = tpos[2] - ppos[2];
        if dx * dx + dy * dy + dz * dz > 36.0 {
            return;
        }
        let slot_idx = if hand == Hand::Off {
            40
        } else {
            usize::from(selected_slot.min(8))
        };
        let prev_crouch = self
            .coordinator
            .runtime()
            .players
            .get(&uuid)
            .is_some_and(|rp| rp.crouching);
        if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
            rp.crouching = using_secondary_action;
        }
        let hand_item = {
            let rp = self.coordinator.runtime().players.get(&uuid);
            let held = rp
                .and_then(|r| r.slots.get(slot_idx))
                .and_then(|s| s.as_ref().map(|st| st.item));
            match hand {
                Hand::Off => Some(held.unwrap_or(VanillaItemId(0))),
                Hand::Main => held,
            }
        };
        let _ = self
            .coordinator
            .runtime_mut()
            .interact_with_entity(uuid, target_id, hand_item);
        if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
            rp.crouching = prev_crouch;
        }
        self.coordinator.mark_dirty();
        self.flush_runtime_events_for_player(uuid);
        self.send_player_inventory_slot(entity_id, slot_idx);
        self.broadcast_equipment_in_dim(entity_id);
        self.broadcast_player_shared_flags_if_changed(entity_id);
    }

    fn handle_player_command(&mut self, entity_id: i32, action: PlayerCommandAction, data: i32) {
        let Some((uuid, dead)) = self.players.get(&entity_id).map(|p| (p.uuid, p.dead)) else {
            return;
        };
        if dead {
            return;
        }
        match action {
            PlayerCommandAction::StartSprinting => {
                if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
                    rp.sprinting = true;
                }
            }
            PlayerCommandAction::StopSprinting => {
                if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
                    rp.sprinting = false;
                }
            }
            PlayerCommandAction::StopSleeping => {
                if let Some(p) = self.players.get_mut(&entity_id) {
                    p.sleeping = false;
                }
                let _ = self.coordinator.runtime_mut().stop_player_sleeping(uuid);
                self.flush_runtime_events_for_player(uuid);
            }
            PlayerCommandAction::StartRidingJump => {
                let charge = data.clamp(0, 100) as u8;
                if let Some(p) = self.players.get_mut(&entity_id) {
                    p.riding_jump_charge = charge;
                }
                let _ = self.coordinator.runtime_mut().step_player_mount_or_boat(
                    uuid,
                    RiderVehicleInput {
                        jump: true,
                        jump_charge: charge,
                        ..RiderVehicleInput::default()
                    },
                    None,
                    None,
                );
            }
            PlayerCommandAction::StopRidingJump => {
                if let Some(p) = self.players.get_mut(&entity_id) {
                    p.riding_jump_charge = 0;
                }
            }
            PlayerCommandAction::StartFallFlying => {
                if let Some(grounded) = self.players.get(&entity_id).map(|p| p.grounded)
                    && let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid)
                {
                    rp.on_ground = grounded;
                }
                let enabled = self
                    .coordinator
                    .runtime_mut()
                    .set_player_fall_flying(uuid, true)
                    .unwrap_or(false);
                if let Some(p) = self.players.get_mut(&entity_id) {
                    p.fall_flying = enabled;
                }
                self.flush_runtime_events_for_player(uuid);
            }
            PlayerCommandAction::OpenInventory => {}
        }
        self.broadcast_player_shared_flags_if_changed(entity_id);
    }

    fn handle_player_input(&mut self, entity_id: i32, flags: PlayerInputFlags) {
        let Some((uuid, dim, jump_charge)) = self
            .players
            .get(&entity_id)
            .map(|p| (p.uuid, p.dimension, p.riding_jump_charge))
        else {
            return;
        };
        if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
            rp.crouching = flags.shift;
            rp.sprinting = flags.sprint;
        }
        self.broadcast_player_shared_flags_if_changed(entity_id);
        if flags.shift
            && let Some(rp_eid) = self
                .coordinator
                .runtime()
                .players
                .get(&uuid)
                .map(|rp| rp.entity_id)
            && let Ok(Some(vehicle_id)) = self
                .coordinator
                .runtime_mut()
                .dim_runtime_mut(dim)
                .entities
                .dismount_entity(rp_eid)
        {
            let passengers = self
                .coordinator
                .runtime()
                .dim_runtime(dim)
                .entities
                .get(vehicle_id)
                .map(|v| v.passenger_ids.clone())
                .unwrap_or_default();
            self.send_riders(dim, vehicle_id, &passengers);
            return;
        }
        let eff_jump = if flags.jump {
            if jump_charge > 0 { jump_charge } else { 100 }
        } else {
            0
        };
        let _ = self.coordinator.runtime_mut().step_player_mount_or_boat(
            uuid,
            RiderVehicleInput {
                forward: flags.forward,
                backward: flags.backward,
                left: flags.left,
                right: flags.right,
                jump: flags.jump,
                jump_charge: eff_jump,
            },
            None,
            None,
        );
    }

    fn is_output_menu_slot_for(kind: &RuntimeContainerKind, slot_idx: usize) -> bool {
        match kind {
            RuntimeContainerKind::Inventory | RuntimeContainerKind::CraftingTable => slot_idx == 0,
            RuntimeContainerKind::Anvil | RuntimeContainerKind::Grindstone => slot_idx == 2,
            RuntimeContainerKind::Stonecutter => slot_idx == 1,
            RuntimeContainerKind::SmithingTable => slot_idx == 3,
            RuntimeContainerKind::Merchant { .. } => slot_idx == 2,
            RuntimeContainerKind::Furnace
            | RuntimeContainerKind::BlastFurnace
            | RuntimeContainerKind::Smoker => slot_idx == 2,
            _ => false,
        }
    }

    fn try_two_pass_pickup_all(
        &mut self,
        entity_id: i32,
        uuid: [u8; 16],
        container_id: i32,
        slot_num: i16,
        button_num: i8,
    ) -> bool {
        let Ok(clicked_usize) = usize::try_from(slot_num) else {
            return false;
        };
        let kind_and_pos = if container_id == 0 {
            Some((RuntimeContainerKind::Inventory, None))
        } else {
            self.coordinator
                .runtime()
                .players
                .get(&uuid)
                .and_then(|rp| rp.open_container.as_ref())
                .map(|(_, k, p)| (k.clone(), *p))
        };
        let Some((kind, pos_opt)) = kind_and_pos else {
            return false;
        };
        if container_id == 0 {
            let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) else {
                return false;
            };
            let Some(ref mut c_st) = rp.cursor else {
                return false;
            };
            // Clicked slot must be empty or output slot in vanilla AbstractContainerMenu.
            if clicked_usize >= MENU_SLOTS {
                return false;
            }
            if clicked_usize != 0 {
                let Some(rp_slot) = Self::inventory_menu_slot_to_player_slot(slot_num) else {
                    return false;
                };
                if rp.slots[rp_slot].is_some() {
                    return false;
                }
            }
            let max_s = c_st.max_stack_size();
            if c_st.count >= max_s {
                return true;
            }
            let mut changed_slots: Vec<(i16, Option<RuntimeItemStack>)> = Vec::new();
            let menu_indices: Vec<usize> = if button_num == 0 {
                (9..=45).collect()
            } else {
                (9..=45).rev().collect()
            };
            for pass in 0..=1 {
                for &m_idx in &menu_indices {
                    if c_st.count >= max_s {
                        break;
                    }
                    let Some(rp_idx) = Self::inventory_menu_slot_to_player_slot(m_idx as i16)
                    else {
                        continue;
                    };
                    if let Some(ref mut s_st) = rp.slots[rp_idx]
                        && s_st.can_stack_with(c_st)
                    {
                        let is_partial = s_st.count < s_st.max_stack_size();
                        if (pass == 0 && !is_partial) || (pass == 1 && is_partial) {
                            continue;
                        }
                        let room = max_s.saturating_sub(c_st.count);
                        let take = s_st.count.min(room);
                        c_st.count += take;
                        s_st.count -= take;
                        if s_st.count == 0 {
                            rp.slots[rp_idx] = None;
                        }
                        changed_slots.push((m_idx as i16, rp.slots[rp_idx].clone()));
                    }
                }
            }
            let cursor_after = rp.cursor.clone();
            if let Some(player) = self.players.get_mut(&entity_id) {
                for (m_slot, st_opt) in changed_slots {
                    let st_id = player.bump_container_state_id();
                    if let Ok(sf) =
                        encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetSlot {
                            container_id: 0,
                            state_id: st_id,
                            slot: m_slot,
                            item: Self::runtime_stack_to_wire(st_opt.as_ref()),
                        })
                    {
                        player.push_frame(sf);
                    }
                }
                let st_id = player.bump_container_state_id();
                if let Ok(cf) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetSlot {
                        container_id: -1,
                        state_id: st_id,
                        slot: -1,
                        item: Self::runtime_stack_to_wire(cursor_after.as_ref()),
                    })
                {
                    player.push_frame(cf);
                }
            }
            self.coordinator.mark_dirty();
            self.broadcast_equipment_in_dim(entity_id);
            return true;
        }

        // Open container two-pass PickupAll for persistent block containers (chest/barrel/shulker/hopper/etc.)
        if !matches!(
            kind,
            RuntimeContainerKind::Chest
                | RuntimeContainerKind::DoubleChest { .. }
                | RuntimeContainerKind::Barrel
                | RuntimeContainerKind::ShulkerBox
                | RuntimeContainerKind::Hopper
                | RuntimeContainerKind::Dispenser
                | RuntimeContainerKind::Dropper
                | RuntimeContainerKind::Furnace
                | RuntimeContainerKind::BlastFurnace
                | RuntimeContainerKind::Smoker
                | RuntimeContainerKind::EnderChest
        ) {
            return false;
        }
        let container_count = kind.container_slot_count();
        let total_menu = container_count + 36;
        if clicked_usize >= total_menu {
            return false;
        }
        let dim = self
            .players
            .get(&entity_id)
            .map_or(VanillaDimensionId::Overworld, |p| p.dimension);
        // Gather mutable pointers cleanly by copying working buffer, running 2-pass, writing back.
        let mut working: Vec<Option<RuntimeItemStack>> = self
            .players
            .get(&entity_id)
            .map(|p| p.open_machine_slots.clone())
            .unwrap_or_default();
        if working.len() != total_menu {
            return false;
        }
        if working[clicked_usize].is_some() && !Self::is_output_menu_slot_for(&kind, clicked_usize)
        {
            return false;
        }
        let Some(mut cursor) = self
            .coordinator
            .runtime()
            .players
            .get(&uuid)
            .and_then(|rp| rp.cursor.clone())
        else {
            return false;
        };
        let max_s = cursor.max_stack_size();
        if cursor.count >= max_s {
            return true;
        }
        let indices: Vec<usize> = if button_num == 0 {
            (0..total_menu).collect()
        } else {
            (0..total_menu).rev().collect()
        };
        let mut changed_indices = Vec::new();
        for pass in 0..=1 {
            for &idx in &indices {
                if cursor.count >= max_s {
                    break;
                }
                if Self::is_output_menu_slot_for(&kind, idx) {
                    continue;
                }
                if let Some(ref mut s_st) = working[idx]
                    && s_st.can_stack_with(&cursor)
                {
                    let is_partial = s_st.count < s_st.max_stack_size();
                    if (pass == 0 && !is_partial) || (pass == 1 && is_partial) {
                        continue;
                    }
                    let room = max_s.saturating_sub(cursor.count);
                    let take = s_st.count.min(room);
                    cursor.count += take;
                    s_st.count -= take;
                    if s_st.count == 0 {
                        working[idx] = None;
                    }
                    changed_indices.push(idx);
                }
            }
        }
        // Write back modified slots to DimensionRuntime and RuntimePlayer.
        {
            let rt = self.coordinator.runtime_mut().dim_runtime_mut(dim);
            match kind {
                RuntimeContainerKind::Chest
                | RuntimeContainerKind::Barrel
                | RuntimeContainerKind::ShulkerBox => {
                    if let Some(bp) = pos_opt
                        && let Some(slots) = rt.chest_slots.get_mut(&bp)
                    {
                        for (i, st) in working[..27].iter().enumerate() {
                            slots[i] = st.clone();
                        }
                    }
                }
                RuntimeContainerKind::DoubleChest { partner_pos } => {
                    if let Some(bp) = pos_opt
                        && let Some(slots) = rt.chest_slots.get_mut(&bp)
                    {
                        for (i, st) in working[..27].iter().enumerate() {
                            slots[i] = st.clone();
                        }
                    }
                    if let Some(slots) = rt.chest_slots.get_mut(&partner_pos) {
                        for (i, st) in working[27..54].iter().enumerate() {
                            slots[i] = st.clone();
                        }
                    }
                }
                RuntimeContainerKind::Hopper
                | RuntimeContainerKind::Dispenser
                | RuntimeContainerKind::Dropper => {
                    if let Some(bp) = pos_opt
                        && let Some(slots) = rt.small_containers.get_mut(&bp)
                    {
                        for (i, st) in working[..container_count.min(slots.len())]
                            .iter()
                            .enumerate()
                        {
                            slots[i] = st.clone();
                        }
                    }
                }
                RuntimeContainerKind::Furnace
                | RuntimeContainerKind::BlastFurnace
                | RuntimeContainerKind::Smoker => {
                    if let Some(bp) = pos_opt
                        && let Some(f) = rt.furnaces.get_mut(&bp)
                    {
                        f.input = working[0].clone();
                        f.fuel = working[1].clone();
                        f.output = working[2].clone();
                    }
                }
                RuntimeContainerKind::EnderChest => {
                    if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
                        for (i, st) in working[..27].iter().enumerate() {
                            rp.ender_chest[i] = st.clone();
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
            rp.cursor = Some(cursor.clone());
            for (i, st) in working[container_count..container_count + 27]
                .iter()
                .enumerate()
            {
                rp.slots[9 + i] = st.clone();
            }
            for (i, st) in working[container_count + 27..container_count + 36]
                .iter()
                .enumerate()
            {
                rp.slots[i] = st.clone();
            }
        }
        if let Some(player) = self.players.get_mut(&entity_id) {
            player.open_machine_slots = working.clone();
            for idx in changed_indices {
                let st_id = player.bump_container_state_id();
                if let Ok(sf) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetSlot {
                        container_id,
                        state_id: st_id,
                        slot: idx as i16,
                        item: Self::runtime_stack_to_wire(working[idx].as_ref()),
                    })
                {
                    player.push_frame(sf);
                }
            }
            let st_id = player.bump_container_state_id();
            if let Ok(cf) = encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetSlot {
                container_id: -1,
                state_id: st_id,
                slot: -1,
                item: Self::runtime_stack_to_wire(Some(&cursor)),
            }) {
                player.push_frame(cf);
            }
        }
        self.coordinator.mark_dirty();
        self.broadcast_equipment_in_dim(entity_id);
        true
    }

    fn handle_movement(&mut self, entity_id: i32, mv: Movement) {
        if let Some(pos) = mv.position
            && (!pos.iter().all(|v| v.is_finite())
                || pos[0].abs() > 3.0e7
                || pos[2].abs() > 3.0e7
                || pos[1].abs() > 2.0e7)
        {
            self.disconnect_player(entity_id, "Invalid move player packet received");
            return;
        }
        if let Some(rot) = mv.rotation
            && !rot.iter().all(|v| v.is_finite())
        {
            self.disconnect_player(entity_id, "Invalid move player packet received");
            return;
        }
        let Some((uuid, old_pos, old_yaw, old_pitch, dead, pending_tp)) =
            self.players.get(&entity_id).map(|p| {
                (
                    p.uuid,
                    p.position,
                    p.yaw,
                    p.pitch,
                    p.dead,
                    p.pending_teleport_id.zip(p.pending_teleport_pos),
                )
            })
        else {
            return;
        };
        if dead {
            return;
        }
        if let Some((tid, tp_pos)) = pending_tp {
            // Packets already in flight can arrive in a burst after a
            // correction. Gate all of them, but rate-limit repeated replies.
            if mv.position.is_some()
                && let Some(player) = self.players.get_mut(&entity_id)
                && player
                    .last_teleport_retry
                    .is_none_or(|tick| self.world_tick.saturating_sub(tick) >= 20)
                && let Ok(frame) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::PlayerPosition {
                        id: tid,
                        change: PositionMoveRotationWire {
                            position: tp_pos,
                            delta_movement: [0.0; 3],
                            y_rot: player.yaw,
                            x_rot: player.pitch,
                        },
                        relatives: 0,
                    })
            {
                player.last_teleport_retry = Some(self.world_tick);
                player.push_frame(frame);
            }
            return;
        }

        let on_ground = (mv.flags & 0x01) != 0;
        let cand_pos = mv.position.unwrap_or(old_pos);
        let cand_yaw = mv.rotation.map_or(old_yaw, |r| wrap_degrees(r[0]));
        let cand_pitch = mv
            .rotation
            .map_or(old_pitch, |r| wrap_degrees(r[1]).clamp(-90.0, 90.0));
        let before = self
            .coordinator
            .runtime()
            .players
            .get(&uuid)
            .map_or(0., |p| p.health);
        let outcome = self
            .coordinator
            .runtime_mut()
            .validate_and_apply_player_move(
                uuid, cand_pos, cand_yaw, cand_pitch, on_ground, None, None,
            );
        if outcome.kick_flying {
            self.disconnect_player(entity_id, "Flying is not enabled on this server");
            return;
        }
        if !outcome.accepted {
            if let Some((rb_pos, rb_yaw, rb_pitch)) = outcome.rubber_band
                && let Some(player) = self.players.get_mut(&entity_id)
            {
                let tid = player.next_teleport_id();
                self.streams.corrections += 1;
                if cand_pos[1] < old_pos[1] {
                    self.streams.downhill_corrections += 1;
                }
                if let MoveContact::Block(pos, state) = outcome.contact {
                    self.streams.block_corrections += 1;
                    // A client that predicted a block break or retained an
                    // old chunk can keep walking into the same unseen block.
                    // Repair that one known block before the position retry.
                    if player.sent_chunks.contains(&ChunkPos {
                        x: pos.x.div_euclid(16),
                        z: pos.z.div_euclid(16),
                    }) && let Ok(packed_position) = packed_position::pack(pos.x, pos.y, pos.z)
                        && let Ok(frame) =
                            encode_gameplay_frame(&ClientboundGameplay::BlockUpdate {
                                packed_position,
                                state_id: state.0 as i32,
                            })
                    {
                        player.push_frame(frame);
                    }
                }
                player.position = rb_pos;
                player.yaw = rb_yaw;
                player.pitch = rb_pitch;
                player.set_pending_teleport(tid, rb_pos);
                player.last_teleport_retry = Some(self.world_tick);
                if let Ok(frame) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::PlayerPosition {
                        id: tid,
                        change: PositionMoveRotationWire {
                            position: rb_pos,
                            delta_movement: [0.0; 3],
                            y_rot: rb_yaw,
                            x_rot: rb_pitch,
                        },
                        relatives: 0,
                    })
                {
                    player.push_frame(frame);
                }
            }
            return;
        }

        if outcome.contact == MoveContact::DepartingEdge {
            self.streams.edge_descents += 1;
        }
        let mut center_changed: Option<(ChunkPos, ChunkPos)> = None;
        if let Some(player) = self.players.get_mut(&entity_id) {
            player.received_movement_this_tick = true;
            if let Some(pos) = mv.position {
                player.known_movement = [
                    pos[0] - old_pos[0],
                    pos[1] - old_pos[1],
                    pos[2] - old_pos[2],
                ];
                player.position = pos;
                player.received_position_this_tick = true;
                let new_chunk = player.current_chunk();
                if new_chunk != player.center_chunk {
                    center_changed = Some((player.center_chunk, new_chunk));
                    player.center_chunk = new_chunk;
                }
            }
            if mv.rotation.is_some() {
                player.yaw = cand_yaw;
                player.pitch = cand_pitch;
            }
            player.grounded = on_ground;
            if on_ground {
                player.fall_flying = false;
            }
            player.dirty_motion = true;
            self.pending_intents.push(PlayerTickIntent {
                player_uuid: uuid,
                move_to: mv.position,
                grounded: Some(on_ground),
                rotation: mv.rotation.map(|_| [cand_yaw, cand_pitch]),
                selected_slot: None,
                action: None,
            });
        }

        if on_ground && let Some(event) = self.coordinator.finish_landing(uuid, before) {
            self.emit_combat_event(event);
        }
        if let Some((old_center, new_center)) = center_changed {
            self.update_player_chunk_window(entity_id, old_center, new_center);
        }
    }

    fn update_player_chunk_window(
        &mut self,
        entity_id: i32,
        _old_center: ChunkPos,
        new_center: ChunkPos,
    ) {
        let radius = {
            let Some(player) = self.players.get(&entity_id) else {
                return;
            };
            self.streaming_radius.min(
                player
                    .client_view_distance
                    .unwrap_or(self.streaming_radius)
                    .clamp(2, 32),
            )
        };
        let Some(player) = self.players.get_mut(&entity_id) else {
            return;
        };
        let in_window = |pos: ChunkPos| {
            (pos.x - new_center.x).abs() <= radius && (pos.z - new_center.z).abs() <= radius
        };
        if let Ok(cache_payload) = encode_state(
            &BootstrapState::CacheCenter {
                x: new_center.x,
                z: new_center.z,
            },
            BootstrapStateLimits {
                maximum_payload_bytes: 16,
            },
        ) && let Ok(frame) = encode_play_frame(0x60, cache_payload.as_bytes())
        {
            player.push_frame(frame);
        }

        let leaving: Vec<ChunkPos> = player
            .sent_chunks
            .iter()
            .copied()
            .filter(|pos| !in_window(*pos))
            .collect();
        for pos in leaving {
            player.sent_chunks.remove(&pos);
            if let Ok(forget_payload) = encode_state(
                &BootstrapState::ForgetChunk { x: pos.x, z: pos.z },
                BootstrapStateLimits {
                    maximum_payload_bytes: 16,
                },
            ) && let Ok(frame) = encode_play_frame(0x26, forget_payload.as_bytes())
            {
                player.push_frame(frame);
            }
        }
        // Rebuilding the small window is cheaper than a linear queue search
        // for every candidate, and drops stale requests after movement.
        player.pending_chunks.clear();
        let dim = player.dimension;
        let resident = self.coordinator.runtime().dimensions.dimension(dim).store();

        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let pos = ChunkPos {
                    x: new_center.x + dx,
                    z: new_center.z + dz,
                };
                // A shared cache under pressure can evict a stationary
                // viewer's terrain. Refresh newly simulated chunks
                // even when the client still has the earlier version.
                if !player.sent_chunks.contains(&pos)
                    || (dx.abs().max(dz.abs()) <= player.simulation_distance
                        && !resident.is_loaded(pos))
                {
                    player.pending_chunks.push_back(pos);
                }
            }
        }
        sort_chunks_for_streaming(player.pending_chunks.make_contiguous(), new_center);
        self.refresh_chunk_priorities(dim);
    }

    fn cancel_mining(&mut self, entity_id: i32) {
        if let Some(p) = self.players.get_mut(&entity_id)
            && let Some(previous) = p.mining.take()
        {
            let dim = p.dimension;
            self.broadcast_block_destruction_in_dim(dim, entity_id, previous.pos, 255);
        }
    }

    fn handle_selected_slot(&mut self, entity_id: i32, slot: u8) {
        let (uuid, dim, changed);
        {
            let Some(player) = self.players.get_mut(&entity_id) else {
                return;
            };
            if player.dead {
                return;
            }
            changed = player.selected_slot != slot;
            player.selected_slot = slot;
            player.active_use = None;
            uuid = player.uuid;
            dim = player.dimension;
        }
        if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
            rp.selected_slot = slot;
            rp.shield_blocking = false;
            if changed {
                rp.last_attack_tick = Some(self.world_tick);
            }
        }
        if let Some(cp) = self.coordinator.player_mut(&uuid) {
            cp.selected_slot = slot;
        }
        if changed {
            self.cancel_mining(entity_id);
            self.emit_player_attributes(entity_id);
        }
        self.broadcast_player_shared_flags_if_changed(entity_id);
        let equip_frame = self
            .players
            .get(&entity_id)
            .map(|p| encode_multiplayer_frame(&self.equipment_packet_for(p)));
        self.pending_intents.push(PlayerTickIntent {
            player_uuid: uuid,
            move_to: None,
            grounded: None,
            rotation: None,
            selected_slot: Some(slot),
            action: None,
        });
        if let Some(Ok(frame)) = equip_frame {
            for (&other_id, other) in &mut self.players {
                if other_id != entity_id && other.dimension == dim {
                    other.push_frame(frame.clone());
                }
            }
        }
    }

    #[cfg(test)]
    fn current_block_at(&self, pos: BlockPos) -> Option<BlockState> {
        let vs = self.current_block_at_in_dim(VanillaDimensionId::Overworld, pos)?;
        if let Some(legacy) = vanilla_to_legacy_block_state(vs) {
            return Some(legacy);
        }
        self.coordinator.block_at(pos)
    }

    fn current_block_at_in_dim(
        &self,
        dim: VanillaDimensionId,
        pos: BlockPos,
    ) -> Option<VanillaBlockState> {
        self.coordinator.runtime().get_block(dim, pos).ok()
    }

    #[cfg(test)]
    fn apply_editor_block(
        &mut self,
        pos: BlockPos,
        expected: BlockState,
        replacement: BlockState,
    ) -> bool {
        if self.current_block_at(pos) != Some(expected) {
            return false;
        }
        let target_vs = legacy_to_vanilla_block(replacement);
        self.coordinator
            .runtime_mut()
            .set_block(VanillaDimensionId::Overworld, pos, target_vs)
            .is_ok()
    }

    fn build_chunk_light_update_frame_in_dim(
        &mut self,
        dim: VanillaDimensionId,
        chunk: ChunkPos,
    ) -> Option<Vec<u8>> {
        let light_bytes = self
            .coordinator
            .runtime_mut()
            .encode_chunk_light_packet_payload(dim, chunk)
            .ok()?;
        let mut payload = Vec::with_capacity(16 + light_bytes.len());
        let (cx, cxl) = encode_varint(chunk.x);
        let (cz, czl) = encode_varint(chunk.z);
        payload.extend_from_slice(&cx[..cxl]);
        payload.extend_from_slice(&cz[..czl]);
        payload.extend_from_slice(&light_bytes);
        encode_play_frame(multiplayer_packets::CLIENTBOUND_LIGHT_UPDATE_ID, &payload).ok()
    }

    fn send_player_inventory_slot(&mut self, entity_id: i32, slot_idx: usize) {
        let Some(menu_slot) = Self::player_slot_to_inventory_menu_slot_full(slot_idx) else {
            return;
        };
        let Some(uuid) = self.players.get(&entity_id).map(|p| p.uuid) else {
            return;
        };
        let stack = self
            .coordinator
            .runtime()
            .players
            .get(&uuid)
            .and_then(|rp| rp.slots.get(slot_idx))
            .and_then(|s| s.as_ref().map(RuntimeItemStack::to_java_stack));
        if let Some(player) = self.players.get_mut(&entity_id) {
            let state_id = player.bump_container_state_id();
            if let Ok(payload) = encode_vanilla_container_slot(
                &VanillaContainerSlot {
                    container_id: 0,
                    state_id,
                    slot: menu_slot as i16,
                    stack,
                },
                InventoryLimits::vanilla_extended(),
            ) && let Ok(sf) = encode_play_frame(0x14, &payload)
            {
                player.push_frame(sf);
            }
        }
    }

    fn broadcast_equipment_in_dim(&mut self, entity_id: i32) {
        let Some((dim, pkt)) = self
            .players
            .get(&entity_id)
            .map(|p| (p.dimension, self.equipment_packet_for(p)))
        else {
            return;
        };
        if let Ok(frame) = encode_multiplayer_frame(&pkt) {
            for (&other_id, other) in &mut self.players {
                if other_id != entity_id && other.dimension == dim {
                    other.push_frame(frame.clone());
                }
            }
        }
    }

    #[cfg(test)]
    fn ensure_structure_container_hydrated(&mut self, pos: BlockPos, state: BlockState) {
        self.ensure_structure_container_hydrated_in_dim(
            VanillaDimensionId::Overworld,
            pos,
            legacy_to_vanilla_block(state),
        );
    }

    fn ensure_structure_container_hydrated_in_dim(
        &mut self,
        dim: VanillaDimensionId,
        pos: BlockPos,
        state: VanillaBlockState,
    ) {
        let bname = vanilla_blocks::state_to_block(state)
            .and_then(vanilla_blocks::block_meta)
            .map_or("", |m| m.name);
        if !matches!(bname, "chest" | "trapped_chest") {
            return;
        }
        if self
            .coordinator
            .runtime()
            .dim_runtime(dim)
            .chest_slots
            .contains_key(&pos)
        {
            return;
        }
        let loot_meta = self
            .coordinator
            .runtime()
            .dimensions
            .dimension(dim)
            .loot_chest_meta(pos)
            .cloned();
        if let Some(meta) = loot_meta {
            let mut rng = SplitMixLootRng::new((meta.seed as u64) ^ (self.world_seed as u64));
            let drops =
                evaluate_loot_table_by_name(meta.loot_table, &LootContext::default(), &mut rng)
                    .unwrap_or_default();
            let mut rt_arr: [Option<RuntimeItemStack>; 27] = std::array::from_fn(|_| None);
            for (idx, d) in drops.into_iter().take(27).enumerate() {
                if d.count > 0 && d.item.is_valid() {
                    rt_arr[idx] =
                        Some(ironleaf_integration::world_runtime::runtime_stack_from_loot_drop(&d));
                }
            }
            self.coordinator
                .runtime_mut()
                .dim_runtime_mut(dim)
                .chest_slots
                .entry(pos)
                .or_insert(rt_arr);
        } else if dim == VanillaDimensionId::Overworld
            && let Some(slots) = resolve_structure_chest_loot(
                self.world_seed,
                pos,
                ironleaf_world::overworld_biomes::FullOverworldBiome::Plains,
            )
        {
            let mut rt_arr: [Option<RuntimeItemStack>; 27] = std::array::from_fn(|_| None);
            for (idx, opt) in slots.into_iter().enumerate() {
                if let Some((item, count)) = opt
                    && count > 0
                {
                    let vid = legacy_to_vanilla_item(item);
                    if vid.is_valid() {
                        rt_arr[idx] = Some(RuntimeItemStack::new(vid, count));
                    }
                }
            }
            self.coordinator
                .runtime_mut()
                .dim_runtime_mut(dim)
                .chest_slots
                .entry(pos)
                .or_insert(rt_arr);
        }
    }

    fn push_frame_to_dim(&mut self, dim: VanillaDimensionId, frame: Vec<u8>) {
        for player in self.players.values_mut() {
            if player.dimension == dim {
                player.push_frame(frame.clone());
            }
        }
    }

    fn broadcast_block_destruction_in_dim(
        &mut self,
        dim: VanillaDimensionId,
        breaker_entity_id: i32,
        pos: BlockPos,
        progress: u8,
    ) {
        if let Ok(frame) = encode_multiplayer_frame(&ClientboundMultiplayer::BlockDestruction {
            breaker_id: breaker_entity_id,
            pos: [pos.x, pos.y, pos.z],
            progress,
        }) {
            for (&other_id, other) in &mut self.players {
                if other_id != breaker_entity_id && other.dimension == dim {
                    other.push_frame(frame.clone());
                }
            }
        }
    }

    fn player_eye_height(&self, entity_id: i32) -> f64 {
        let Some(p) = self.players.get(&entity_id) else {
            return 1.62;
        };
        if p.fall_flying {
            return 0.4;
        }
        if self
            .coordinator
            .runtime()
            .players
            .get(&p.uuid)
            .is_some_and(|rp| rp.crouching)
        {
            return 1.27;
        }
        1.62
    }

    #[cfg(test)]
    fn player_head_in_water(&self, dim: VanillaDimensionId, ppos: [f64; 3]) -> bool {
        self.player_head_in_water_with_eye(dim, ppos, 1.62)
    }

    fn player_head_in_water_with_eye(
        &self,
        dim: VanillaDimensionId,
        ppos: [f64; 3],
        eye_height: f64,
    ) -> bool {
        let head = BlockPos {
            x: ppos[0].floor() as i32,
            y: (ppos[1] + eye_height).floor() as i32,
            z: ppos[2].floor() as i32,
        };
        self.current_block_at_in_dim(dim, head).is_some_and(|vs| {
            vanilla_blocks::fluid_at(vs)
                .is_some_and(|(fid, _, _)| fid == ironleaf_model::FluidId::WATER)
        })
    }

    fn complete_runtime_block_break(
        &mut self,
        entity_id: i32,
        uuid: [u8; 16],
        player_dim: VanillaDimensionId,
        pos: BlockPos,
        cur_vs: VanillaBlockState,
        selected_slot: u8,
    ) -> bool {
        if !self
            .coordinator
            .runtime()
            .permits_break_at(uuid, pos, cur_vs)
            || self
                .coordinator
                .runtime_mut()
                .preflight_break(player_dim, pos)
                .is_err()
        {
            return false;
        }
        let is_underwater_flora =
            vanilla_to_legacy_block_state(cur_vs).is_some_and(is_region_underwater_flora);
        if let Some(bname) = vanilla_blocks::state_to_block(cur_vs)
            .and_then(vanilla_blocks::block_meta)
            .map(|m| m.name)
            && matches!(
                bname,
                "chest"
                    | "trapped_chest"
                    | "furnace"
                    | "blast_furnace"
                    | "smoker"
                    | "barrel"
                    | "hopper"
                    | "dispenser"
                    | "dropper"
                    | "brewing_stand"
            )
        {
            self.ensure_structure_container_hydrated_in_dim(player_dim, pos, cur_vs);
            self.close_all_viewers_at(pos);
        } else if vanilla_blocks::state_to_block(cur_vs)
            .and_then(vanilla_blocks::block_meta)
            .is_some_and(|m| m.name.ends_with("shulker_box"))
        {
            self.close_all_viewers_at(pos);
        }
        if self
            .coordinator
            .runtime_mut()
            .break_block_by_player(uuid, pos)
            .is_err()
        {
            return false;
        }
        if let Some(block) = vanilla_blocks::state_to_block(cur_vs)
            && let Some(p) = self.players.get_mut(&entity_id)
        {
            p.progress.increment(0, i32::from(block.0), 1);
        }
        self.advance_player(entity_id, progress::MINE);
        if is_underwater_flora {
            let water_vs = legacy_to_vanilla_block(WATER);
            let _ = self
                .coordinator
                .runtime_mut()
                .set_block(player_dim, pos, water_vs);
        }
        self.coordinator.mark_dirty();
        self.flush_runtime_events_for_player(uuid);
        self.send_player_inventory_slot(entity_id, usize::from(selected_slot));
        self.broadcast_equipment_in_dim(entity_id);
        true
    }

    fn handle_block_action(&mut self, entity_id: i32, action: PlayerAction) {
        let packed = packed_position::unpack(action.packed_position);
        let pos = BlockPos {
            x: packed.x,
            y: packed.y,
            z: packed.z,
        };
        let Some((uuid, player_dim, ppos, dead, grounded, selected_slot)) =
            self.players.get(&entity_id).map(|p| {
                (
                    p.uuid,
                    p.dimension,
                    p.position,
                    p.dead,
                    p.grounded,
                    p.selected_slot,
                )
            })
        else {
            return;
        };

        // MC 26.3 ServerboundPlayerActionPacket.Action ordinals:
        // 0 = START_DESTROY_BLOCK, 1 = CHANGE_DESTROY_DIRECTION,
        // 2 = ABORT_DESTROY_BLOCK, 3 = STOP_DESTROY_BLOCK,
        // 4 = DROP_ALL_ITEMS, 5 = DROP_ITEM,
        // 6 = RELEASE_USE_ITEM, 7 = SWAP_ITEM_WITH_OFFHAND.
        match action.action {
            4 | 5 => {
                if !dead {
                    let drop_all = action.action == 4;
                    let slot_idx = usize::from(selected_slot.min(8));
                    let yaw_rad = self
                        .players
                        .get(&entity_id)
                        .map_or(0.0_f64, |p| f64::from(p.yaw).to_radians());
                    let drop_pos = [
                        ppos[0] - yaw_rad.sin() * 0.6,
                        ppos[1] + 1.3,
                        ppos[2] + yaw_rad.cos() * 0.6,
                    ];
                    let dropped = self
                        .coordinator
                        .runtime_mut()
                        .throw_player_stack(uuid, Some(slot_idx), drop_all, drop_pos)
                        .unwrap_or(false);
                    if dropped {
                        self.coordinator.mark_dirty();
                        self.flush_runtime_events_for_player(uuid);
                        self.broadcast_equipment_in_dim(entity_id);
                    }
                    self.send_player_inventory_slot(entity_id, slot_idx);
                }
            }
            6 => {
                let active_use = self
                    .players
                    .get_mut(&entity_id)
                    .and_then(|p| p.active_use.take());
                if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
                    rp.shield_blocking = false;
                }
                if let Some(au) = active_use
                    && au.kind == ActiveUseKind::Trident
                    && !dead
                    && self.coordinator.runtime_mut().release_trident(
                        uuid,
                        au.slot_idx,
                        self.world_tick.saturating_sub(au.start_tick).min(72000) as u32,
                    )
                {
                    self.coordinator.mark_dirty();
                    self.flush_runtime_events_for_player(uuid);
                    self.send_player_inventory_slot(entity_id, au.slot_idx);
                    self.broadcast_equipment_in_dim(entity_id);
                }
                if let Some(au) = active_use
                    && au.kind == ActiveUseKind::Bow
                    && !dead
                {
                    let held_ticks = u32::try_from(self.world_tick.saturating_sub(au.start_tick))
                        .unwrap_or(u32::MAX);
                    let arrow_id = vanilla_items::item_from_name("arrow");
                    let (enchants, has_arrow, bow_pos, bow_yaw, bow_pitch) = {
                        let rp = self.coordinator.runtime().players.get(&uuid);
                        let stack = rp
                            .and_then(|p| p.slots.get(au.slot_idx))
                            .and_then(|s| s.as_ref());
                        let ench = stack
                            .map(RuntimeItemStack::enchantments)
                            .unwrap_or_default();
                        let arrow = arrow_id.is_some_and(|aid| {
                            rp.is_some_and(|p| p.slots.iter().flatten().any(|s| s.item == aid))
                        });
                        let (pos, yaw, pitch) =
                            rp.map_or((ppos, 0.0_f32, 0.0_f32), |p| (p.position, p.yaw, p.pitch));
                        (ench, arrow, pos, yaw, pitch)
                    };
                    let infinity = enchants
                        .iter()
                        .any(|&(id, _)| id == EnchantmentId::INFINITY);
                    if let Some(shot) = combat_effects::bow_shot(held_ticks, &enchants)
                        && (infinity || has_arrow)
                    {
                        if !infinity
                            && let Some(aid) = arrow_id
                            && let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid)
                        {
                            let _ = rp.consume_item(aid, 1);
                        }
                        let yaw_rad = f64::from(bow_yaw).to_radians();
                        let pitch_rad = f64::from(bow_pitch).to_radians();
                        let cos_p = pitch_rad.cos();
                        let spd = f64::from(shot.speed);
                        let vel = [
                            -yaw_rad.sin() * cos_p * spd,
                            -pitch_rad.sin() * spd,
                            yaw_rad.cos() * cos_p * spd,
                        ];
                        let spawn = [bow_pos[0], bow_pos[1] + 1.52, bow_pos[2]];
                        let rp_eid = self
                            .coordinator
                            .runtime()
                            .players
                            .get(&uuid)
                            .map(|p| p.entity_id);
                        if let Ok(arrow_eid) = self
                            .coordinator
                            .runtime_mut()
                            .dim_runtime_mut(player_dim)
                            .entities
                            .spawn_entity(EntityTypeId::ARROW, player_dim, spawn)
                        {
                            self.coordinator
                                .runtime_mut()
                                .player_game_event(uuid, "projectile_shoot");
                            if let Some(ent) = self
                                .coordinator
                                .runtime_mut()
                                .dim_runtime_mut(player_dim)
                                .entities
                                .get_mut(arrow_eid)
                            {
                                ent.vel = vel;
                                ent.fire_ticks = shot.fire_ticks as i16;
                                if let EntityKindState::Projectile(ProjectileState {
                                    ref mut owner_id,
                                    ref mut base_damage,
                                    ref mut crit,
                                    ..
                                }) = ent.kind
                                {
                                    *owner_id = rp_eid;
                                    *base_damage = f64::from(shot.base_damage);
                                    *crit = shot.crit;
                                }
                            }
                            self.announce_entity(player_dim, arrow_eid);
                        }
                        self.send_player_inventory_slot(entity_id, au.slot_idx);
                    }
                }
                self.broadcast_player_shared_flags_if_changed(entity_id);
            }
            7 => {
                if !dead {
                    let main_idx = usize::from(selected_slot.min(8));
                    let swapped = self
                        .coordinator
                        .runtime_mut()
                        .players
                        .get_mut(&uuid)
                        .is_some_and(|rp| {
                            rp.slots.swap(main_idx, 40);
                            true
                        });
                    if swapped {
                        self.coordinator.mark_dirty();
                        self.send_player_inventory_slot(entity_id, main_idx);
                        self.send_player_inventory_slot(entity_id, 40);
                        self.broadcast_equipment_in_dim(entity_id);
                    }
                }
            }
            // A face change leaves the current block and its progress intact.
            // The normal acknowledgement below still applies.
            1 => {}
            2 => {
                if let Some(player) = self.players.get_mut(&entity_id) {
                    player.mining = None;
                }
                self.broadcast_block_destruction_in_dim(player_dim, entity_id, pos, 255);
            }
            0 | 3 => {
                let dx = (f64::from(pos.x) + 0.5) - ppos[0];
                let dy = (f64::from(pos.y) + 0.5) - (ppos[1] + 1.62);
                let dz = (f64::from(pos.z) + 0.5) - ppos[2];
                let in_reach = dx * dx + dy * dy + dz * dz <= 36.0;
                if !dead && in_reach {
                    let target_chunk = ChunkPos {
                        x: pos.x.div_euclid(16),
                        z: pos.z.div_euclid(16),
                    };
                    let _ = self
                        .coordinator
                        .runtime_mut()
                        .ensure_chunk(player_dim, target_chunk);
                }
                let current_vs = self.current_block_at_in_dim(player_dim, pos);
                let current_legacy = current_vs.and_then(vanilla_to_legacy_block_state);
                let breakable_vs = current_vs
                    .is_some_and(|vs| self.coordinator.runtime().permits_break_at(uuid, pos, vs));
                let instant_break = current_vs.is_some_and(|vs| {
                    vanilla_blocks::hardness(vs) == 0.0
                        || current_legacy.is_some_and(is_instant_break_block)
                });
                let creative = self
                    .coordinator
                    .runtime()
                    .players
                    .get(&uuid)
                    .is_some_and(|p| p.creative);
                if action.action == 0 {
                    self.cancel_mining(entity_id);
                    if creative {
                        // Creative completes on START. A trailing STOP only
                        // acknowledges its sequence, even if someone has
                        // already placed another block in this cell.
                        let broken = !dead
                            && in_reach
                            && breakable_vs
                            && current_vs.is_some_and(|state| {
                                self.complete_runtime_block_break(
                                    entity_id,
                                    uuid,
                                    player_dim,
                                    pos,
                                    state,
                                    selected_slot,
                                )
                            });
                        if !broken
                            && let Some(state) = current_vs
                            && let Ok(frame) =
                                encode_gameplay_frame(&ClientboundGameplay::BlockUpdate {
                                    packed_position: action.packed_position,
                                    state_id: state.0 as i32,
                                })
                            && let Some(p) = self.players.get_mut(&entity_id)
                        {
                            p.push_frame(frame);
                        }
                    } else if !dead
                        && in_reach
                        && breakable_vs
                        && let Some(cur_vs) = current_vs
                        && let Some(rp) = self.coordinator.runtime().players.get(&uuid)
                    {
                        let mining = ActiveMiningState::start(
                            rp,
                            pos,
                            cur_vs,
                            self.world_tick,
                            grounded,
                            self.player_head_in_water_with_eye(
                                player_dim,
                                ppos,
                                self.player_eye_height(entity_id),
                            ),
                        );
                        if instant_break || mining.required_ticks <= 1 {
                            if let Some(player) = self.players.get_mut(&entity_id) {
                                player.mining = None;
                            }
                            let _ = self.complete_runtime_block_break(
                                entity_id,
                                uuid,
                                player_dim,
                                pos,
                                cur_vs,
                                selected_slot,
                            );
                        } else if let Some(player) = self.players.get_mut(&entity_id) {
                            player.mining = Some(mining);
                        }
                    }
                } else if !creative {
                    let prev_mining = self
                        .players
                        .get_mut(&entity_id)
                        .and_then(|p| p.mining.take());
                    self.broadcast_block_destruction_in_dim(player_dim, entity_id, pos, 255);
                    let broken = if !dead
                        && in_reach
                        && breakable_vs
                        && let Some(cur_vs) = current_vs
                        && (instant_break
                            || prev_mining.is_some_and(|m| {
                                self.coordinator
                                    .runtime()
                                    .players
                                    .get(&uuid)
                                    .is_some_and(|rp| m.same_tool(rp))
                                    && m.can_finish(pos, cur_vs, self.world_tick)
                            })) {
                        self.complete_runtime_block_break(
                            entity_id,
                            uuid,
                            player_dim,
                            pos,
                            cur_vs,
                            selected_slot,
                        )
                    } else {
                        false
                    };
                    if !broken
                        && let Some(cur_vs) = current_vs
                        && let Ok(restore_frame) =
                            encode_gameplay_frame(&ClientboundGameplay::BlockUpdate {
                                packed_position: action.packed_position,
                                state_id: cur_vs.0 as i32,
                            })
                        && let Some(player) = self.players.get_mut(&entity_id)
                    {
                        player.push_frame(restore_frame);
                    }
                }
            }
            _ => {}
        }
        if let Some(player) = self.players.get_mut(&entity_id)
            && let Ok(ack) =
                encode_gameplay_frame(&ClientboundGameplay::Acknowledgement(action.sequence))
        {
            player.push_frame(ack);
        }
    }

    fn handle_use_item_on(&mut self, entity_id: i32, use_on: UseItemOn) {
        let packed = packed_position::unpack(use_on.packed_position);
        let clicked = BlockPos {
            x: packed.x,
            y: packed.y,
            z: packed.z,
        };
        let (dx, dy, dz, cardinal_face) = match use_on.face {
            0 => (0, -1, 0, CardinalDirection::Down),
            1 => (0, 1, 0, CardinalDirection::Up),
            2 => (0, 0, -1, CardinalDirection::North),
            3 => (0, 0, 1, CardinalDirection::South),
            4 => (-1, 0, 0, CardinalDirection::West),
            5 => (1, 0, 0, CardinalDirection::East),
            _ => return,
        };
        let offhand = use_on.hand != 0;
        let Some((
            uuid,
            player_dim,
            ppos,
            dead,
            selected_slot,
            crouching,
            instabuild,
            spectator,
            eye_h,
        )) = self.players.get(&entity_id).map(|p| {
            let crouch = self
                .coordinator
                .runtime()
                .players
                .get(&p.uuid)
                .is_some_and(|rp| rp.crouching);
            (
                p.uuid,
                p.dimension,
                p.position,
                p.dead,
                p.selected_slot,
                crouch,
                p.instabuild,
                p.game_mode == GameModeWire::Spectator,
                self.player_eye_height(entity_id),
            )
        })
        else {
            return;
        };
        let active_slot_idx = if offhand {
            40
        } else {
            usize::from(selected_slot.min(8))
        };
        let clicked_vs = self.current_block_at_in_dim(player_dim, clicked);
        let eye_pos = [ppos[0], ppos[1] + eye_h, ppos[2]];
        let block_range = if instabuild { 5.0_f64 } else { 4.5_f64 };
        let max_reach_sq = (block_range + 1.0) * (block_range + 1.0);
        let in_reach = block_aabb_distance_sq(eye_pos, clicked) <= max_reach_sq;

        let (main_non_empty, off_non_empty) =
            self.coordinator
                .runtime()
                .players
                .get(&uuid)
                .map_or((false, false), |rp| {
                    (
                        rp.slots[usize::from(selected_slot.min(8))].is_some(),
                        rp.slots[40].is_some(),
                    )
                });
        let suppress_using_block = crouching && (main_non_empty || off_non_empty);

        if !dead
            && !spectator
            && in_reach
            && suppress_using_block
            && self
                .coordinator
                .runtime_mut()
                .use_bucket_in_slot(uuid, clicked, active_slot_idx, cardinal_face)
                .unwrap_or(false)
        {
            self.coordinator.mark_dirty();
            self.flush_runtime_events_for_player(uuid);
            self.send_player_inventory_slot(entity_id, active_slot_idx);
            self.broadcast_equipment_in_dim(entity_id);
            if let Some(player) = self.players.get_mut(&entity_id)
                && let Ok(ack) =
                    encode_gameplay_frame(&ClientboundGameplay::Acknowledgement(use_on.sequence))
            {
                player.push_frame(ack);
            }
            return;
        }
        if !dead && in_reach && !suppress_using_block {
            if let Some(c_vs) = clicked_vs {
                self.ensure_structure_container_hydrated_in_dim(player_dim, clicked, c_vs);
            }
            if let Ok(Some(opened)) = self
                .coordinator
                .runtime_mut()
                .open_block_container(uuid, clicked)
            {
                self.open_runtime_container_screen(entity_id, uuid, Some(clicked), opened);
                self.flush_runtime_events_for_player(uuid);
                if let Some(player) = self.players.get_mut(&entity_id)
                    && let Ok(ack) = encode_gameplay_frame(&ClientboundGameplay::Acknowledgement(
                        use_on.sequence,
                    ))
                {
                    player.push_frame(ack);
                }
                return;
            }
            if !spectator {
                let prev_day_time = self.coordinator.day_time();
                let interacted = self
                    .coordinator
                    .runtime_mut()
                    .interact_with_slot(uuid, clicked, active_slot_idx, cardinal_face)
                    .unwrap_or(false);
                if interacted {
                    self.coordinator.sync_day_time_from_runtime();
                    if self.coordinator.day_time() != prev_day_time
                        && let Ok(time_frame) = self.encode_set_time_frame()
                    {
                        self.push_frame_to_all(time_frame);
                    }
                    self.coordinator.mark_dirty();
                    self.flush_runtime_events_for_player(uuid);
                    self.send_player_inventory_slot(entity_id, active_slot_idx);
                    self.broadcast_equipment_in_dim(entity_id);
                    if let Some(player) = self.players.get_mut(&entity_id)
                        && let Ok(ack) = encode_gameplay_frame(
                            &ClientboundGameplay::Acknowledgement(use_on.sequence),
                        )
                    {
                        player.push_frame(ack);
                    }
                    return;
                }
                if let Some(c_vs) = clicked_vs
                    && vanilla_blocks::state_to_block(c_vs)
                        .and_then(vanilla_blocks::block_meta)
                        .is_some_and(|m| m.name.ends_with("_sign"))
                    && let Some(player) = self.players.get_mut(&entity_id)
                {
                    if let Ok(sf) =
                        encode_multiplayer_frame(&ClientboundMultiplayer::OpenSignEditor {
                            pos: [clicked.x, clicked.y, clicked.z],
                            slot: SignTextSlotWire::Front,
                        })
                    {
                        player.push_frame(sf);
                    }
                    if let Ok(ack) = encode_gameplay_frame(&ClientboundGameplay::Acknowledgement(
                        use_on.sequence,
                    )) {
                        player.push_frame(ack);
                    }
                    return;
                }
            }
        }

        let replacing = clicked_vs.is_some_and(|vs| {
            !vanilla_blocks::is_air(vs)
                && vanilla_blocks::fluid_at(vs).is_none()
                && (vanilla_blocks::is_replaceable(vs)
                    || vanilla_to_legacy_block_state(vs).is_some_and(is_region_replaceable))
        });
        let default_target_pos = if replacing {
            clicked
        } else {
            BlockPos {
                x: clicked.x.saturating_add(dx),
                y: clicked.y.saturating_add(dy),
                z: clicked.z.saturating_add(dz),
            }
        };
        if !dead
            && !spectator
            && in_reach
            && block_aabb_distance_sq(eye_pos, default_target_pos) <= max_reach_sq
            && let Ok(Some(_)) = self.coordinator.runtime_mut().use_spawn_egg(
                uuid,
                active_slot_idx,
                clicked,
                default_target_pos,
            )
        {
            self.coordinator.mark_dirty();
            self.flush_runtime_events_for_player(uuid);
            self.send_player_inventory_slot(entity_id, active_slot_idx);
            self.broadcast_equipment_in_dim(entity_id);
            if let Some(player) = self.players.get_mut(&entity_id)
                && let Ok(ack) =
                    encode_gameplay_frame(&ClientboundGameplay::Acknowledgement(use_on.sequence))
            {
                player.push_frame(ack);
            }
            return;
        }
        let mut placed = false;
        let placeable_vs = if spectator {
            None
        } else {
            self.held_placeable_vanilla_for(uuid, selected_slot, use_on.hand)
        };
        if !dead && let Some(base_vs) = placeable_vs {
            let prewritten_sign = self
                .coordinator
                .runtime()
                .players
                .get(&uuid)
                .and_then(|rp| rp.slots[active_slot_idx].as_ref())
                .is_some_and(|stack| {
                    let java = stack.to_java_stack();
                    [
                        gameplay_inventory::DATA_COMPONENT_SIGN_TEXT_FRONT,
                        gameplay_inventory::DATA_COMPONENT_SIGN_TEXT_BACK,
                        gameplay_inventory::DATA_COMPONENT_WAXED,
                    ]
                    .iter()
                    .any(|&id| java.component(id).is_some())
                });
            let saved_stack = if instabuild {
                self.coordinator
                    .runtime()
                    .players
                    .get(&uuid)
                    .and_then(|rp| rp.slots.get(active_slot_idx).cloned())
                    .flatten()
            } else {
                None
            };
            let base_name = vanilla_blocks::state_to_block(base_vs)
                .and_then(vanilla_blocks::block_meta)
                .map_or("", |m| m.name);
            let is_torch = matches!(base_name, "torch" | "redstone_torch" | "soul_torch");
            let torch_face_valid = !is_torch || replacing || use_on.face != 0;
            let target_in_reach =
                block_aabb_distance_sq(eye_pos, default_target_pos) <= max_reach_sq;
            if torch_face_valid
                && target_in_reach
                && let Ok(Some((placed_pos, _placed_vs))) = self
                    .coordinator
                    .runtime_mut()
                    .place_block_oriented_by_player(
                        uuid,
                        clicked,
                        use_on.face,
                        use_on.relative_hit[1],
                        offhand,
                    )
            {
                self.advance_player(entity_id, progress::BUILD);
                if let Some(item) =
                    vanilla_blocks::state_to_block(base_vs).and_then(vanilla_blocks::block_to_item)
                    && let Some(p) = self.players.get_mut(&entity_id)
                {
                    p.progress.increment(2, item.0 as i32, 1);
                }
                if let Some(orig) = saved_stack
                    && let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid)
                {
                    rp.slots[active_slot_idx] = Some(orig);
                }
                if is_torch && !replacing && matches!(use_on.face, 2..=5) {
                    let wall_name = match base_name {
                        "redstone_torch" => "wall_redstone_torch",
                        "soul_torch" => "wall_soul_torch",
                        _ => "wall_torch",
                    };
                    let facing = match use_on.face {
                        2 => "north",
                        3 => "south",
                        4 => "west",
                        _ => "east",
                    };
                    if let Some(wall_vs) = vanilla_blocks::block_from_name(wall_name)
                        .and_then(vanilla_blocks::default_state)
                        .and_then(|wt| vanilla_blocks::with_property(wt, "facing", facing))
                    {
                        let _ = self
                            .coordinator
                            .runtime_mut()
                            .set_block(player_dim, placed_pos, wall_vs);
                    }
                }
                self.coordinator.mark_dirty();
                self.flush_runtime_events_for_player(uuid);
                self.send_player_inventory_slot(entity_id, active_slot_idx);
                self.broadcast_equipment_in_dim(entity_id);
                if base_name.ends_with("_sign")
                    && !prewritten_sign
                    && let Some(player) = self.players.get_mut(&entity_id)
                    && let Ok(sf) =
                        encode_multiplayer_frame(&ClientboundMultiplayer::OpenSignEditor {
                            pos: [placed_pos.x, placed_pos.y, placed_pos.z],
                            slot: SignTextSlotWire::Front,
                        })
                {
                    player.push_frame(sf);
                }
                placed = true;
            }
        }
        if !placed {
            self.send_player_inventory_slot(entity_id, active_slot_idx);
            // Reconcile all cells that the client may have predicted,
            // including the other half of a bed/door or a slab merge.
            let name = placeable_vs
                .and_then(vanilla_blocks::state_to_block)
                .and_then(vanilla_blocks::block_meta)
                .map_or("", |m| m.name);
            let also: &[CardinalDirection] = if name.ends_with("_door") {
                &[CardinalDirection::Up]
            } else if name.ends_with("_bed") {
                // A custom item can override the predicted facing.
                &[
                    CardinalDirection::North,
                    CardinalDirection::South,
                    CardinalDirection::East,
                    CardinalDirection::West,
                ]
            } else {
                &[]
            };
            let merge =
                (name.ends_with("_slab") && clicked != default_target_pos).then_some(clicked);
            for pos in std::iter::once(default_target_pos)
                .chain(merge)
                .chain(also.iter().map(|dir| dir.offset(default_target_pos)))
            {
                if let Some(state) = self.current_block_at_in_dim(player_dim, pos)
                    && let Ok(packed_position) = packed_position::pack(pos.x, pos.y, pos.z)
                    && let Ok(frame) = encode_gameplay_frame(&ClientboundGameplay::BlockUpdate {
                        packed_position,
                        state_id: state.0 as i32,
                    })
                    && let Some(player) = self.players.get_mut(&entity_id)
                {
                    player.push_frame(frame);
                }
            }
        }
        if let Some(player) = self.players.get_mut(&entity_id)
            && let Ok(ack) =
                encode_gameplay_frame(&ClientboundGameplay::Acknowledgement(use_on.sequence))
        {
            player.push_frame(ack);
        }
    }

    fn handle_pvp_swing(&mut self, entity_id: i32) {
        let Some(source) = self.players.get(&entity_id) else {
            return;
        };
        let animation = self
            .coordinator
            .runtime()
            .players
            .get(&source.uuid)
            .and_then(|rp| rp.held_item())
            .and_then(|stack| {
                let java = stack.to_java_stack();
                let gameplay_inventory::ItemDataComponent::AttackAnimation(anim) =
                    java.component(gameplay_inventory::DATA_COMPONENT_ATTACK_ANIMATION)?
                else {
                    return None;
                };
                Some((
                    SwingAnimationKind::from_i32(anim.animation).ok()?,
                    anim.duration,
                ))
            });
        let (animation, duration) = animation.unwrap_or((SwingAnimationKind::Whack, 6));
        let Ok(frame) = encode_multiplayer_frame(&ClientboundMultiplayer::SwingAnimation {
            entity_id,
            hand: Hand::Main,
            animation,
            duration,
        }) else {
            return;
        };
        // Retain the last visual pose for this simulation tick. Attacks,
        // interaction and block actions still run on their own input paths.
        if let Some(player) = self.players.get_mut(&entity_id) {
            player.pending_swing = Some((player.dimension, frame));
        }
    }

    fn handle_pvp_attack(&mut self, attacker_id: i32, target_id: i32) {
        if attacker_id == target_id
            || self
                .players
                .get(&attacker_id)
                .zip(self.players.get(&target_id))
                .is_some_and(|(a, b)| self.board.allies(&a.name, &b.name))
        {
            return;
        }
        let Some((attacker_uuid, attacker_dim, session_att_pos, attacker_dead, att_eye_h)) =
            self.players.get(&attacker_id).map(|a| {
                (
                    a.uuid,
                    a.dimension,
                    a.position,
                    a.dead,
                    self.player_eye_height(attacker_id),
                )
            })
        else {
            return;
        };
        if attacker_dead {
            return;
        }
        let attacker_pos = self
            .coordinator
            .runtime()
            .players
            .get(&attacker_uuid)
            .map_or(session_att_pos, |rp| rp.position);

        let att_feet_block = BlockPos {
            x: attacker_pos[0].floor() as i32,
            y: attacker_pos[1].floor() as i32,
            z: attacker_pos[2].floor() as i32,
        };
        let att_head_block = BlockPos {
            x: attacker_pos[0].floor() as i32,
            y: (attacker_pos[1] + att_eye_h).floor() as i32,
            z: attacker_pos[2].floor() as i32,
        };
        let att_in_water = [att_feet_block, att_head_block].iter().any(|&bp| {
            self.current_block_at_in_dim(attacker_dim, bp)
                .is_some_and(|vs| {
                    vanilla_blocks::fluid_at(vs)
                        .is_some_and(|(fid, _, _)| fid == ironleaf_model::FluidId::WATER)
                })
        });
        let att_is_climbing = self
            .current_block_at_in_dim(attacker_dim, att_feet_block)
            .is_some_and(is_climbable_block_state);
        let att_has_vehicle = self
            .coordinator
            .runtime()
            .players
            .get(&attacker_uuid)
            .and_then(|rp| {
                self.coordinator
                    .runtime()
                    .dim_runtime(attacker_dim)
                    .entities
                    .get(rp.entity_id)
            })
            .is_some_and(|e| e.riding_entity_id.is_some());

        // Cross-dimension isolation: target player or WorldRuntime entity must be in attacker_dim.
        if let Some(defender) = self.players.get(&target_id) {
            if defender.dimension != attacker_dim || defender.dead || defender.invulnerable {
                return;
            }
            let def_uuid = defender.uuid;
            // Validate coordinator reach, mode and PvP policy before even
            // starting an attack delay or spending a shield charge.
            if self
                .coordinator
                .check_pvp_attack(attacker_uuid, target_id)
                .is_err()
            {
                return;
            }
            let def_pos_chk = defender.position;
            let dx = def_pos_chk[0] - attacker_pos[0];
            let dy = def_pos_chk[1] - (attacker_pos[1] + att_eye_h);
            let dz = def_pos_chk[2] - attacker_pos[2];
            if !self
                .coordinator
                .runtime()
                .players
                .get(&attacker_uuid)
                .is_some_and(|att| {
                    att.can_attack_at(
                        dx * dx + dy * dy + dz * dz,
                        self.coordinator.runtime().world_tick,
                    )
                })
            {
                return;
            }
            let is_raining = attacker_dim == VanillaDimensionId::Overworld
                && self.coordinator.runtime().weather.is_raining();
            let def_feet = BlockPos {
                x: def_pos_chk[0].floor() as i32,
                y: def_pos_chk[1].floor() as i32,
                z: def_pos_chk[2].floor() as i32,
            };
            let def_head = BlockPos {
                x: def_pos_chk[0].floor() as i32,
                y: (def_pos_chk[1] + 1.62).floor() as i32,
                z: def_pos_chk[2].floor() as i32,
            };
            let def_in_water = [def_feet, def_head].iter().any(|&bp| {
                self.current_block_at_in_dim(attacker_dim, bp)
                    .is_some_and(|vs| {
                        vanilla_blocks::fluid_at(vs)
                            .is_some_and(|(fid, _, _)| fid == ironleaf_model::FluidId::WATER)
                    })
            });
            let def_in_water_or_rain = def_in_water || is_raining;

            let (
                def_pos,
                def_yaw,
                def_pitch,
                def_shield_blocking,
                def_shield_disable,
                def_shield_use_ticks,
                blocking_item,
                def_effects,
                def_armor_enchants,
                def_armor,
                def_toughness,
                def_kb_res,
            ) = {
                let Some(rp) = self.coordinator.runtime().players.get(&def_uuid) else {
                    return;
                };
                let ench_vecs: Vec<Vec<(EnchantmentId, u8)>> = rp.slots[36..40]
                    .iter()
                    .filter_map(|s| s.as_ref().map(RuntimeItemStack::enchantments))
                    .collect();
                let (armor, toughness, kb_res) = rp.equipment_defense();
                (
                    rp.position,
                    rp.yaw,
                    rp.pitch,
                    rp.shield_blocking,
                    rp.shield_disable_ticks,
                    rp.shield_use_ticks,
                    rp.blocking_item().cloned(),
                    rp.effects.clone(),
                    ench_vecs,
                    armor,
                    toughness,
                    kb_res,
                )
            };
            let world_tick = self.coordinator.runtime().world_tick;
            let outcome = {
                let Some(att) = self.coordinator.runtime().players.get(&attacker_uuid) else {
                    return;
                };
                let ticks_since = att.last_attack_tick.map_or(100, |t| {
                    u32::try_from(world_tick.saturating_sub(t)).unwrap_or(u32::MAX)
                });
                let ayaw = att.yaw.to_radians();
                let apitch = att.pitch.to_radians();
                let acos = apitch.cos();
                let att_state = AttackerState {
                    on_ground: att.on_ground,
                    fall_distance: if att.fall_flying {
                        0.0
                    } else {
                        att.fall_distance
                    },
                    is_climbing: att_is_climbing,
                    in_water: att_in_water,
                    is_sprinting: att.sprinting,
                    has_vehicle: att_has_vehicle,
                    look_dir: [-ayaw.sin() * acos, -apitch.sin(), ayaw.cos() * acos],
                    pos: att.position,
                    effects: att.effects.clone(),
                };
                let dyaw = def_yaw.to_radians();
                let dpitch = def_pitch.to_radians();
                let dcos = dpitch.cos();
                let def_state = DefenderState {
                    kind: TargetKind::Normal,
                    in_water_or_rain: def_in_water_or_rain,
                    armor: def_armor,
                    armor_toughness: def_toughness,
                    knockback_resistance: def_kb_res,
                    shield_blocking: def_shield_blocking && blocking_item.is_some(),
                    shield_disable_ticks: def_shield_disable,
                    look_dir: [-dyaw.sin() * dcos, -dpitch.sin(), dyaw.cos() * dcos],
                    pos: def_pos,
                    effects: def_effects,
                };
                let held_stack = att.held_item();
                let weapon = att.melee_stats();
                let weapon_enchants = held_stack
                    .map(RuntimeItemStack::enchantments)
                    .unwrap_or_default();
                let ench_refs: Vec<&[(EnchantmentId, u8)]> =
                    def_armor_enchants.iter().map(Vec::as_slice).collect();
                melee_attack_with_stats(
                    &att_state,
                    &def_state,
                    &ench_refs,
                    weapon,
                    &weapon_enchants,
                    ticks_since,
                    melee_guard(
                        blocking_item.as_ref(),
                        def_shield_use_ticks,
                        held_stack.and_then(RuntimeItemStack::attack_damage_type),
                        weapon.disable_ticks,
                    ),
                )
            };
            if !outcome.final_damage.is_finite() || !outcome.armor_impact.is_finite() {
                return;
            }
            // A shield block is a valid attack, even when all damage is blocked.
            if let Some(att) = self
                .coordinator
                .runtime_mut()
                .players
                .get_mut(&attacker_uuid)
            {
                att.last_attack_tick = Some(world_tick);
            }
            if outcome.blocked_by_shield {
                let mut disabled_ticks = 0_u32;
                if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&def_uuid) {
                    if outcome.shield_disabled_ticks > 0 {
                        rp.shield_disable_ticks = outcome.shield_disabled_ticks;
                        rp.shield_blocking = false;
                        rp.shield_use_ticks = 0;
                        disabled_ticks = outcome.shield_disabled_ticks;
                    }
                    damage_player_shield(rp, outcome.shield_durability_damage);
                }
                if disabled_ticks > 0 {
                    let _ = self.coordinator.runtime_mut().set_item_cooldown(
                        def_uuid,
                        "minecraft:shield",
                        disabled_ticks,
                    );
                    if let Some(def_p) = self.players.get_mut(&target_id) {
                        def_p.active_use = None;
                        def_p
                            .cooldowns
                            .insert("minecraft:shield".to_owned(), u64::from(disabled_ticks));
                    }
                    self.flush_cooldown_notifications();
                }
                self.send_player_inventory_slot(target_id, 40);
                self.broadcast_equipment_in_dim(target_id);
                self.broadcast_player_shared_flags_if_changed(target_id);
                if outcome.final_damage <= 0. {
                    return;
                }
            }
            if let Ok(event) = self.coordinator.commit_pvp_attack(
                attacker_uuid,
                target_id,
                Some(outcome.final_damage),
                Some(outcome.armor_impact),
            ) {
                if outcome.final_damage > 0.
                    && let Some(att) = self
                        .coordinator
                        .runtime_mut()
                        .players
                        .get_mut(&attacker_uuid)
                    && att.damage_held_weapon()
                {
                    let slot = usize::from(att.selected_slot.min(8));
                    self.send_player_inventory_slot(attacker_id, slot);
                    self.broadcast_equipment_in_dim(attacker_id);
                }
                self.coordinator
                    .runtime_mut()
                    .finish_smash(attacker_uuid, &outcome);
                self.emit_combat_event(event);
                self.flush_runtime_events_for_player(def_uuid);
                self.flush_runtime_events_for_player(attacker_uuid);
            }
            return;
        }

        if let Some(snap) = self
            .coordinator
            .runtime()
            .entity_snapshot(attacker_dim, target_id)
        {
            let dx = attacker_pos[0] - snap.position[0];
            let dy = (attacker_pos[1] + att_eye_h) - snap.position[1];
            let dz = attacker_pos[2] - snap.position[2];
            if !self
                .coordinator
                .runtime()
                .players
                .get(&attacker_uuid)
                .is_some_and(|att| {
                    att.can_attack_at(
                        dx * dx + dy * dy + dz * dz,
                        self.coordinator.runtime().world_tick,
                    )
                })
            {
                return;
            }
            // A hit can arrive in the same tick as the spawn. Establish the
            // recipient's baseline before any hurt or removal event.
            self.announce_entity(attacker_dim, target_id);
            let attacker_yaw = (dz.atan2(dx).to_degrees() as f32) - 90.0;
            if self
                .coordinator
                .runtime_mut()
                .attack_entity(attacker_uuid, target_id, None)
                .unwrap_or(false)
            {
                self.coordinator.mark_dirty();
                self.broadcast_entity_hurt_in_dim(
                    attacker_dim,
                    target_id,
                    Some(attacker_id),
                    attacker_yaw,
                    Some(attacker_pos),
                    "minecraft:player_attack",
                );
                let att_slot = self
                    .players
                    .get(&attacker_id)
                    .map_or(0, |a| usize::from(a.selected_slot.min(8)));
                self.send_player_inventory_slot(attacker_id, att_slot);
                self.broadcast_equipment_in_dim(attacker_id);
                self.flush_runtime_events_for_player(attacker_uuid);
            }
        }
    }

    fn broadcast_entity_hurt_in_dim(
        &mut self,
        dim: VanillaDimensionId,
        entity_id: i32,
        attacker_id: Option<i32>,
        attacker_yaw: f32,
        source_position: Option<[f64; 3]>,
        damage_type_entry: &str,
    ) {
        let source_type_id = self.damage_type_wire_id(damage_type_entry, 15);
        if let (Ok(hurt_frame), Ok(dmg_frame)) = (
            encode_multiplayer_frame(&ClientboundMultiplayer::HurtAnimation {
                entity_id,
                yaw: attacker_yaw,
            }),
            encode_multiplayer_frame(&ClientboundMultiplayer::DamageEvent {
                entity_id,
                source_type_id,
                source_cause_id: attacker_id,
                source_direct_id: attacker_id,
                source_position,
            }),
        ) {
            let is_player = self.players.contains_key(&entity_id);
            for viewer in self
                .players
                .values_mut()
                .filter(|p| p.dimension == dim && (is_player || p.view.knows(entity_id)))
            {
                viewer.push_frame(hurt_frame.clone());
                viewer.push_frame(dmg_frame.clone());
            }
        }
    }

    fn push_frame_to_all(&mut self, frame: Vec<u8>) {
        for player in self.players.values_mut() {
            player.push_frame(frame.clone());
        }
    }

    #[cfg(test)]
    /// Encode an `AddEntity` Play frame for a mob entity (reusable both for live
    /// spawn broadcasts and for sending existing mobs to joining players).
    pub(crate) fn mob_spawn_frame(spec: &MobSpawnSpec) -> Option<Vec<u8>> {
        encode_multiplayer_frame(&ClientboundMultiplayer::AddEntity {
            entity_id: spec.entity_id,
            uuid: spec.uuid,
            entity_type: spec.entity_type,
            position: spec.position,
            velocity: spec.velocity,
            pitch: spec.pitch,
            yaw: spec.yaw,
            head_yaw: spec.head_yaw,
            data: 0,
        })
        .ok()
    }

    #[cfg(test)]
    /// Broadcast a mob spawn (`AddEntity`) frame to all connected players.
    pub(crate) fn broadcast_mob_spawn(&mut self, spec: &MobSpawnSpec) {
        if let Some(frame) = Self::mob_spawn_frame(spec) {
            self.push_frame_to_all(frame);
        }
    }

    #[cfg(test)]
    /// Broadcast a mob movement using each recipient's last queued pose.
    pub(crate) fn broadcast_mob_move(
        &mut self,
        entity_id: i32,
        position: [f64; 3],
        yaw: f32,
        pitch: f32,
        head_yaw: f32,
        grounded: bool,
    ) {
        let pose = movement::Pose {
            position,
            yaw,
            pitch,
            head_yaw,
            on_ground: grounded,
        };
        for player in self.players.values_mut() {
            player.movement.send(entity_id, pose, &mut player.outbound);
        }
    }

    #[cfg(test)]
    /// Broadcast a mob hurt animation and damage event (`HurtAnimation` + `DamageEvent`).
    pub(crate) fn broadcast_mob_hurt(
        &mut self,
        entity_id: i32,
        attacker_id: Option<i32>,
        attacker_yaw: f32,
        source_position: Option<[f64; 3]>,
        damage_type_entry: &str,
    ) {
        let source_type_id = self.damage_type_wire_id(damage_type_entry, 15);
        if let (Ok(hurt_frame), Ok(dmg_frame)) = (
            encode_multiplayer_frame(&ClientboundMultiplayer::HurtAnimation {
                entity_id,
                yaw: attacker_yaw,
            }),
            encode_multiplayer_frame(&ClientboundMultiplayer::DamageEvent {
                entity_id,
                source_type_id,
                source_cause_id: attacker_id,
                source_direct_id: attacker_id,
                source_position,
            }),
        ) {
            self.push_frame_to_all(hurt_frame);
            self.push_frame_to_all(dmg_frame);
        }
    }

    #[cfg(test)]
    /// Broadcast mob despawn/death removal (`RemoveEntities`) to all connected players.
    pub(crate) fn broadcast_mob_remove(&mut self, entity_ids: Vec<i32>) {
        if entity_ids.is_empty() {
            return;
        }
        for player in self.players.values_mut() {
            for id in &entity_ids {
                player.movement.remove(*id);
            }
        }
        if let Ok(frame) =
            encode_multiplayer_frame(&ClientboundMultiplayer::RemoveEntities(entity_ids))
        {
            self.push_frame_to_all(frame);
        }
    }

    fn damage_type_wire_id(&self, entry: &str, fallback: i32) -> i32 {
        self.profile
            .id("minecraft:damage_type", entry)
            .map(|id| id.wire_id())
            .ok()
            .or_else(|| {
                ironleaf_java::configuration_exchange::multiplayer_extra_damage_type_id(entry)
            })
            .unwrap_or(fallback)
    }

    fn damage_source_type_id(&self, kind: DamageKind) -> i32 {
        let (entry, fallback) = match kind {
            DamageKind::Fall => ("minecraft:fall", 11),
            DamageKind::Melee => ("minecraft:generic", 15),
        };
        self.damage_type_wire_id(entry, fallback)
    }

    fn emit_combat_event(&mut self, event: CombatEvent) {
        let (victim_uuid, target_id, attacker_uuid, remaining_health, died, knockback, source) =
            match event {
                CombatEvent::Damage {
                    victim_uuid,
                    victim_entity_id,
                    attacker_uuid,
                    remaining_health,
                    knockback,
                    source,
                    ..
                } => (
                    victim_uuid,
                    victim_entity_id,
                    attacker_uuid,
                    remaining_health,
                    false,
                    knockback,
                    source,
                ),
                CombatEvent::Death {
                    victim_uuid,
                    victim_entity_id,
                    attacker_uuid,
                    knockback,
                    source,
                    ..
                } => (
                    victim_uuid,
                    victim_entity_id,
                    attacker_uuid,
                    0.0,
                    true,
                    knockback,
                    source,
                ),
            };

        let Some(victim_dim) = self.players.get(&target_id).map(|p| p.dimension) else {
            return;
        };

        if died {
            self.pending_intents
                .retain(|intent| intent.player_uuid != victim_uuid);
            self.coordinator.mark_player_dead(victim_uuid);
            if let Some(target) = self.players.get_mut(&target_id) {
                target.mining = None;
                target.active_use = None;
                target.open_machine_data.clear();
                target.open_machine_slots.clear();
                if let Some((cid, _)) = target.open_container.take()
                    && let Ok(cf) =
                        encode_multiplayer_frame(&ClientboundMultiplayer::ContainerClose {
                            container_id: cid,
                        })
                {
                    target.push_frame(cf);
                }
            }
        }

        let attacker_info = attacker_uuid
            .and_then(|au| self.uuid_to_entity.get(&au).copied())
            .and_then(|aid| {
                self.players
                    .get(&aid)
                    .map(|a| (aid, a.position, a.name.clone()))
            });

        let (food, saturation, absorption) = self
            .coordinator
            .runtime()
            .players
            .get(&victim_uuid)
            .map_or((20, 5., 0.), |p| {
                (i32::from(p.food), p.saturation, p.absorption)
            });

        let Some((victim_name, attacker_yaw)) = (|| {
            let target = self.players.get_mut(&target_id)?;
            target.health = remaining_health;
            target.dead = died;
            if died {
                target.dirty_motion = false;
            }
            let yaw = if let Some((_, apos, _)) = &attacker_info {
                let dx = apos[0] - target.position[0];
                let dz = apos[2] - target.position[2];
                (dz.atan2(dx).to_degrees() as f32) - 90.0
            } else {
                0.0
            };
            Some((target.name.clone(), yaw))
        })() else {
            return;
        };

        if let Ok(health_frame) = encode_multiplayer_frame(&ClientboundMultiplayer::SetHealth {
            health: remaining_health,
            food,
            saturation,
        }) && let Some(target) = self.players.get_mut(&target_id)
        {
            target.last_food = food;
            target.last_saturation = saturation;
            target.push_frame(health_frame);
            target.sync_absorption(absorption, false);
            if knockback.iter().any(|v| v.abs() > 1e-4)
                && let Ok(kb_frame) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::SetEntityMotion {
                        entity_id: target_id,
                        velocity: knockback,
                    })
            {
                target.push_frame(kb_frame);
            }
        }
        let source_type_id = self.damage_source_type_id(source);
        if let (Ok(hurt_frame), Ok(dmg_frame)) = (
            encode_multiplayer_frame(&ClientboundMultiplayer::HurtAnimation {
                entity_id: target_id,
                yaw: attacker_yaw,
            }),
            encode_multiplayer_frame(&ClientboundMultiplayer::DamageEvent {
                entity_id: target_id,
                source_type_id,
                source_cause_id: attacker_info.as_ref().map(|(aid, _, _)| *aid),
                source_direct_id: attacker_info.as_ref().map(|(aid, _, _)| *aid),
                source_position: attacker_info.as_ref().map(|(_, apos, _)| *apos),
            }),
        ) {
            self.push_frame_to_dim(victim_dim, hurt_frame);
            self.push_frame_to_dim(victim_dim, dmg_frame);
        }
        if died {
            if let Some((aid, _, _)) = &attacker_info
                && *aid != target_id
            {
                self.count_score(*aid, "playerKillCount");
            }
            let death_text = match (source, attacker_info) {
                (DamageKind::Melee, Some((_, _, attacker_name))) => {
                    format!("{victim_name} was slain by {attacker_name}")
                }
                (DamageKind::Fall, _) => format!("{victim_name} fell from a high place"),
                _ => format!("{victim_name} died"),
            };
            self.emit_player_death_packets_and_maybe_respawn(target_id, victim_uuid, death_text);
        }
    }

    #[cfg(test)]
    pub(crate) fn stored_stack_to_slot_item(
        stack: Option<ironleaf_storage::actors::StoredStack>,
    ) -> Option<SlotItemStack> {
        let stack = stack?;
        let item_id = ItemId(stack.item);
        let wire_id = multiplayer_wire_item_id(item_id)?;
        let count = i32::try_from(stack.count).ok()?;
        let damage = stack.wear.and_then(|w| i32::try_from(w.damage).ok());
        Some(match damage {
            Some(d) => SlotItemStack::with_damage(wire_id, count, Some(d)),
            None => SlotItemStack::plain(wire_id, count),
        })
    }

    #[cfg(test)]
    pub(crate) fn open_container_screen(
        &mut self,
        entity_id: i32,
        pos: BlockPos,
        menu_type: i32,
        title: &str,
        items: Vec<Option<SlotItemStack>>,
    ) {
        let Some(player) = self.players.get_mut(&entity_id) else {
            return;
        };
        if player.dead {
            return;
        }
        let container_id = player.allocate_container_id();
        let state_id = player.bump_container_state_id();
        player.open_container = Some((container_id, Some(pos)));
        player.open_machine_data.clear();
        player.open_machine_slots.clear();
        if let Ok(open_frame) = encode_multiplayer_frame(&ClientboundMultiplayer::OpenScreen {
            container_id,
            menu_type,
            title: NbtTextComponent::Plain(title.to_owned()),
        }) {
            player.push_frame(open_frame);
        }
        if let Ok(content_frame) =
            encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetContent {
                container_id,
                state_id,
                items,
                carried: None,
            })
        {
            player.push_frame(content_frame);
        }
    }

    fn runtime_stack_to_wire(stack: Option<&RuntimeItemStack>) -> Option<SlotItemStack> {
        stack.map(|s| SlotItemStack::from_vanilla(&s.to_java_stack()))
    }

    fn open_runtime_container_screen(
        &mut self,
        entity_id: i32,
        uuid: [u8; 16],
        pos: Option<BlockPos>,
        info: OpenedContainerInfo,
    ) {
        let rp = self.coordinator.runtime().players.get(&uuid);
        let pos = rp
            .and_then(|p| p.open_container.as_ref().and_then(|(_, _, bp)| *bp))
            .or(pos);
        let cursor = rp
            .and_then(|rp| rp.cursor.as_ref())
            .map(|c| SlotItemStack::from_vanilla(&c.to_java_stack()));
        let Some(player) = self.players.get_mut(&entity_id) else {
            return;
        };
        if player.dead {
            return;
        }
        let container_id = i32::from(info.container_id);
        let state_id = player.bump_container_state_id();
        player.open_container = Some((container_id, pos));
        player.open_machine_data = info.container_data.clone();
        player.open_machine_slots = info.slots.clone();
        let items: Vec<Option<SlotItemStack>> = info
            .slots
            .iter()
            .map(|s| Self::runtime_stack_to_wire(s.as_ref()))
            .collect();
        if let Ok(open_frame) = encode_multiplayer_frame(&ClientboundMultiplayer::OpenScreen {
            container_id,
            menu_type: info.menu_type,
            title: NbtTextComponent::Plain(info.title),
        }) {
            player.push_frame(open_frame);
        }
        if let Ok(content_frame) =
            encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetContent {
                container_id,
                state_id,
                items,
                carried: cursor,
            })
        {
            player.push_frame(content_frame);
        }
        for (property, value) in info.container_data {
            if let Ok(df) = encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetData {
                container_id,
                property,
                value,
            }) {
                player.push_frame(df);
            }
        }
    }

    fn apply_container_click_result(
        &mut self,
        actor_entity_id: i32,
        actor_uuid: [u8; 16],
        res: ContainerClickResult,
    ) {
        let wire_cid = i32::from(res.container_id);
        let actor_container_slot_count = self
            .coordinator
            .runtime()
            .players
            .get(&actor_uuid)
            .and_then(|rp| rp.open_container.as_ref())
            .map_or(0, |(_, k, _)| k.container_slot_count());
        let xp_vals = if res.xp_changed {
            self.coordinator
                .runtime()
                .players
                .get(&actor_uuid)
                .map(|rp| (rp.xp_progress, rp.xp_level as i32, rp.xp_total as i32))
        } else {
            None
        };

        for viewer_uuid in &res.viewer_uuids {
            let Some(&viewer_eid) = self.uuid_to_entity.get(viewer_uuid) else {
                continue;
            };
            let Some(viewer) = self.players.get_mut(&viewer_eid) else {
                continue;
            };
            let is_actor = *viewer_uuid == actor_uuid;
            // Window IDs and state counters belong to each session. The
            // runtime selected these viewers using the physical pair.
            let wire_cid = if wire_cid == 0 && is_actor {
                0
            } else if let Some((active_id, _)) = viewer.open_container {
                if is_actor && active_id != wire_cid {
                    continue;
                }
                active_id
            } else {
                continue;
            };
            for (slot_idx, stack_opt) in &res.changed_menu_slots {
                if !is_actor && *slot_idx >= actor_container_slot_count {
                    continue;
                }
                if *slot_idx < viewer.open_machine_slots.len() {
                    viewer.open_machine_slots[*slot_idx] = stack_opt.clone();
                }
                let state_id = viewer.bump_container_state_id();
                if let Ok(sf) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetSlot {
                        container_id: wire_cid,
                        state_id,
                        slot: *slot_idx as i16,
                        item: Self::runtime_stack_to_wire(stack_opt.as_ref()),
                    })
                {
                    viewer.push_frame(sf);
                }
            }
            for &(property, value) in &res.container_data {
                if let Ok(df) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetData {
                        container_id: wire_cid,
                        property,
                        value,
                    })
                {
                    viewer.push_frame(df);
                }
            }
            if is_actor {
                viewer.open_machine_data = res.container_data.clone();
            }
        }

        if let Some(player) = self.players.get_mut(&actor_entity_id) {
            let state_id = player.bump_container_state_id();
            if let Ok(cf) = encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetSlot {
                container_id: -1,
                state_id,
                slot: -1,
                item: Self::runtime_stack_to_wire(res.cursor.as_ref()),
            }) {
                player.push_frame(cf);
            }
            if let Some((progress, level, total_experience)) = xp_vals
                && let Ok(xf) = encode_multiplayer_frame(&ClientboundMultiplayer::SetExperience {
                    progress,
                    level,
                    total_experience,
                })
            {
                player.push_frame(xf);
            }
        }

        self.coordinator.mark_dirty();
        self.broadcast_equipment_in_dim(actor_entity_id);
        self.emit_player_attributes(actor_entity_id);
        self.flush_runtime_events_for_player(actor_uuid);
    }

    fn close_all_viewers_at(&mut self, pos: BlockPos) {
        let mut to_close = Vec::new();
        for player in self.players.values_mut() {
            if let Some((cid, open_pos)) = player.open_container
                && open_pos == Some(pos)
            {
                player.open_container = None;
                player.open_machine_data.clear();
                player.open_machine_slots.clear();
                to_close.push((player.uuid, cid));
                if let Ok(frame) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::ContainerClose {
                        container_id: cid,
                    })
                {
                    player.push_frame(frame);
                }
            }
        }
        for (uuid, _) in to_close {
            let _ = self.coordinator.runtime_mut().close_container(uuid);
        }
    }

    pub(crate) fn close_player_container(&mut self, entity_id: i32, container_id: i32) {
        let Some(uuid) = self.players.get(&entity_id).map(|p| p.uuid) else {
            return;
        };
        if let Some(player) = self.players.get_mut(&entity_id)
            && (container_id == 0
                || player
                    .open_container
                    .is_some_and(|(active_id, _)| active_id == container_id))
        {
            if container_id != 0 {
                player.open_container = None;
                player.open_machine_data.clear();
                player.open_machine_slots.clear();
            }
            let _ = self.coordinator.runtime_mut().close_container(uuid);
            let _ = self.coordinator.close_container(uuid);
        }
    }

    fn play_component_sound(
        &mut self,
        eid: i32,
        sound: &gameplay_inventory::ComponentSound,
        volume: f32,
    ) {
        use gameplay_inventory::RegistryOrDirect;
        let Some(player) = self.players.get(&eid) else {
            return;
        };
        let [x, y, z] = player.position;
        let sound = match sound {
            RegistryOrDirect::Reference(id) => SoundHolder::Reference(*id),
            RegistryOrDirect::Direct(data) => SoundHolder::Direct {
                location: data.id.clone(),
                fixed_range: data.fixed_range.map(|f| f.get()),
            },
        };
        if let Ok(frame) = encode_multiplayer_frame(&ClientboundMultiplayer::Sound {
            sound,
            source: SoundSource::Players,
            x_scaled_8: (x * 8.) as i32,
            y_scaled_8: (y * 8.) as i32,
            z_scaled_8: (z * 8.) as i32,
            volume,
            pitch: 1.,
            seed: self.world_seed ^ self.world_tick as i64,
        }) {
            self.push_frame_to_dim(player.dimension, frame);
        }
    }

    // Search only loaded blocks and require solid support and a clear landing.
    fn random_consume_teleport(&mut self, eid: i32, diameter: f32) {
        let Some(p) = self.players.get(&eid) else {
            return;
        };
        let (dim, [x, y, z], yaw, pitch) = (p.dimension, p.position, p.yaw, p.pitch);
        let diameter = diameter.clamp(0., 128.);
        if diameter <= 0. {
            return;
        }
        let mut rng =
            combat_effects::JavaLcg::new(self.world_seed ^ self.world_tick as i64 ^ i64::from(eid));
        for _ in 0..16 {
            let mut offset = || f64::from((rng.next_float() - 0.5) * diameter);
            let mut feet = BlockPos {
                x: (x + offset()).floor() as i32,
                y: (y + offset()).floor() as i32,
                z: (z + offset()).floor() as i32,
            };
            for _ in 0..64 {
                let below = BlockPos {
                    y: feet.y.saturating_sub(1),
                    ..feet
                };
                let Some(state) = self.current_block_at_in_dim(dim, below) else {
                    break;
                };
                if vanilla_blocks::blocks_motion(state) {
                    let head = BlockPos {
                        y: feet.y.saturating_add(1),
                        ..feet
                    };
                    if [feet, head].into_iter().all(|pos| {
                        self.current_block_at_in_dim(dim, pos)
                            .is_some_and(vanilla_blocks::is_air)
                    }) {
                        self.teleport_player_to(
                            eid,
                            dim,
                            f64::from(feet.x) + 0.5,
                            f64::from(feet.y),
                            f64::from(feet.z) + 0.5,
                            yaw,
                            pitch,
                        );
                        return;
                    }
                    break;
                }
                feet = below;
            }
        }
    }

    fn handle_use_item(&mut self, entity_id: i32, hand: Hand, sequence: i32) {
        let Some((uuid, player_dim, selected_slot, dead, ppos, yaw, pitch)) =
            self.players.get(&entity_id).map(|p| {
                (
                    p.uuid,
                    p.dimension,
                    p.selected_slot,
                    p.dead,
                    p.position,
                    p.yaw,
                    p.pitch,
                )
            })
        else {
            return;
        };
        if !dead {
            let slot_idx = if hand == Hand::Off {
                40
            } else {
                usize::from(selected_slot.min(8))
            };
            let item_info = self
                .coordinator
                .runtime()
                .players
                .get(&uuid)
                .and_then(|rp| {
                    let stack = rp.slots.get(slot_idx)?.as_ref()?;
                    let name = vanilla_items::item_name(stack.item)?;
                    let java = stack.to_java_stack();
                    if java
                        .removed_components
                        .contains(&gameplay_inventory::DATA_COMPONENT_CONSUMABLE)
                        && (stack.food_properties().is_some()
                            || matches!(
                                name,
                                "potion" | "milk_bucket" | "honey_bottle" | "ominous_bottle"
                            ))
                    {
                        return None;
                    }
                    if stack
                        .use_cooldown()
                        .is_some_and(|(group, _)| rp.item_cooldowns.is_on_cooldown(&group))
                    {
                        return None;
                    }
                    let duration =
                        match java.component(gameplay_inventory::DATA_COMPONENT_CONSUMABLE) {
                            Some(gameplay_inventory::ItemDataComponent::Consumable(data)) => {
                                Some(((data.seconds.get() * 20.) as u32).max(1))
                            }
                            _ => None,
                        };
                    let food = stack.food_properties();
                    Some((
                        stack.item,
                        name,
                        food.is_some() || duration.is_some(),
                        food.is_none_or(|(_, _, always)| always),
                        duration,
                        rp.food,
                        rp.shield_disable_ticks,
                        stack.blocks_attacks(),
                        java,
                    ))
                });
            if let Some((
                item_id,
                item_name,
                is_food,
                always_eat,
                duration,
                food,
                shield_disable,
                blocks_attacks,
                java,
            )) = item_info
            {
                use gameplay_inventory::{ItemDataComponent as C, RegistryOrDirect};
                let start_tick = self.world_tick;
                if let Some(C::UseEffects(effects)) =
                    java.component(gameplay_inventory::DATA_COMPONENT_USE_EFFECTS)
                    && !effects.can_sprint
                    && let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid)
                {
                    rp.sprinting = false;
                }
                if let Some(C::InteractAnimation(anim)) =
                    java.component(gameplay_inventory::DATA_COMPONENT_INTERACT_ANIMATION)
                    && let Ok(animation) = SwingAnimationKind::from_i32(anim.animation)
                    && let Ok(frame) =
                        encode_multiplayer_frame(&ClientboundMultiplayer::SwingAnimation {
                            entity_id,
                            hand,
                            animation,
                            duration: anim.duration,
                        })
                {
                    self.push_frame_to_dim(player_dim, frame);
                }
                if item_name == "map" {
                    let _ = self.create_map(entity_id, slot_idx);
                } else if blocks_attacks {
                    if shield_disable == 0 {
                        if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
                            rp.shield_blocking = true;
                        }
                        if let Some(p) = self.players.get_mut(&entity_id) {
                            p.active_use = Some(ActiveUseItem {
                                hand,
                                item: item_id,
                                slot_idx,
                                start_tick,
                                duration_ticks: 72_000,
                                kind: ActiveUseKind::Shield,
                            });
                        }
                        self.broadcast_player_shared_flags_if_changed(entity_id);
                    }
                } else if item_name == "ender_eye" {
                    if self.coordinator.runtime_mut().launch_eye(uuid, slot_idx) {
                        self.coordinator.mark_dirty();
                        self.flush_runtime_events_for_player(uuid);
                        self.send_player_inventory_slot(entity_id, slot_idx);
                    }
                } else if matches!(item_name, "bow" | "trident") {
                    if let Some(p) = self.players.get_mut(&entity_id) {
                        p.active_use = Some(ActiveUseItem {
                            hand,
                            item: item_id,
                            slot_idx,
                            start_tick,
                            duration_ticks: 72_000,
                            kind: if item_name == "trident" {
                                ActiveUseKind::Trident
                            } else {
                                ActiveUseKind::Bow
                            },
                        });
                    }
                    self.broadcast_player_shared_flags_if_changed(entity_id);
                } else if matches!(
                    item_name,
                    "potion" | "milk_bucket" | "honey_bottle" | "ominous_bottle"
                ) {
                    let dur = duration.unwrap_or(if item_name == "honey_bottle" { 40 } else { 32 });
                    if let Some(p) = self.players.get_mut(&entity_id) {
                        p.active_use = Some(ActiveUseItem {
                            hand,
                            item: item_id,
                            slot_idx,
                            start_tick,
                            duration_ticks: dur,
                            kind: ActiveUseKind::Drink,
                        });
                    }
                    self.broadcast_player_shared_flags_if_changed(entity_id);
                } else if is_food && (always_eat || food < 20) {
                    if item_name == "chorus_fruit"
                        && self
                            .coordinator
                            .runtime()
                            .is_item_on_cooldown(uuid, "chorus_fruit")
                    {
                        if let Some(player) = self.players.get_mut(&entity_id)
                            && let Ok(ack) = encode_gameplay_frame(
                                &ClientboundGameplay::Acknowledgement(sequence),
                            )
                        {
                            player.push_frame(ack);
                        }
                        return;
                    }
                    let dur = duration.unwrap_or(if item_name == "dried_kelp" { 16 } else { 32 });
                    if let Some(p) = self.players.get_mut(&entity_id) {
                        p.active_use = Some(ActiveUseItem {
                            hand,
                            item: item_id,
                            slot_idx,
                            start_tick,
                            duration_ticks: dur,
                            kind: ActiveUseKind::Food,
                        });
                    }
                    self.broadcast_player_shared_flags_if_changed(entity_id);
                } else if item_name == "fishing_rod" {
                    let _ = self
                        .coordinator
                        .runtime_mut()
                        .cast_or_reel_fishing_rod(uuid);
                    self.coordinator.mark_dirty();
                    self.flush_runtime_events_for_player(uuid);
                    self.send_player_inventory_slot(entity_id, slot_idx);
                    self.broadcast_equipment_in_dim(entity_id);
                } else if item_name == "firework_rocket" {
                    let _ = self.coordinator.runtime_mut().use_firework_rocket(uuid);
                    self.coordinator.mark_dirty();
                    self.flush_runtime_events_for_player(uuid);
                    self.send_player_inventory_slot(entity_id, slot_idx);
                    self.broadcast_equipment_in_dim(entity_id);
                } else if item_name == "written_book" {
                    if let Some(p) = self.players.get_mut(&entity_id)
                        && let Ok(bf) =
                            encode_multiplayer_frame(&ClientboundMultiplayer::OpenBook { hand })
                    {
                        p.push_frame(bf);
                    }
                } else if let Some(C::Instrument(instrument)) =
                    java.component(gameplay_inventory::DATA_COMPONENT_INSTRUMENT)
                    && let RegistryOrDirect::Direct(data) = instrument.as_ref()
                {
                    let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) else {
                        return;
                    };
                    let Some(stack) = rp.slots[slot_idx].as_mut() else {
                        return;
                    };
                    let (group, ticks) = stack.use_cooldown().unwrap_or_else(|| {
                        (
                            format!("minecraft:{item_name}"),
                            (20. * data.use_duration.get()) as u32,
                        )
                    });
                    if !rp.item_cooldowns.is_on_cooldown(&group) {
                        if !rp.creative && stack.max_damage() > 0 {
                            stack.damage = stack.damage.saturating_add(
                                u16::try_from(data.durability_damage).unwrap_or(u16::MAX),
                            );
                            if stack.damage >= stack.max_damage() {
                                rp.slots[slot_idx] = None;
                            }
                        }
                        self.play_component_sound(
                            entity_id,
                            &data.sound,
                            (data.range.get() / 16.).max(0.),
                        );
                        let _ = self
                            .coordinator
                            .runtime_mut()
                            .set_item_cooldown(uuid, &group, ticks);
                        self.flush_cooldown_notifications();
                        self.send_player_inventory_slot(entity_id, slot_idx);
                        self.coordinator.mark_dirty();
                    }
                } else if item_name == "goat_horn"
                    && !java
                        .removed_components
                        .contains(&gameplay_inventory::DATA_COMPONENT_INSTRUMENT)
                {
                    if !self
                        .coordinator
                        .runtime()
                        .is_item_on_cooldown(uuid, "goat_horn")
                    {
                        let _ = self
                            .coordinator
                            .runtime_mut()
                            .trigger_default_item_cooldown(uuid, item_id);
                        if let Some(p) = self.players.get_mut(&entity_id) {
                            p.cooldowns.insert("minecraft:goat_horn".to_owned(), 140);
                        }
                        self.flush_cooldown_notifications();
                    }
                } else if matches!(item_name, "ender_pearl" | "wind_charge") {
                    let (group, cd_ticks, proj_type, speed) = if item_name == "ender_pearl" {
                        (
                            "minecraft:ender_pearl",
                            20_u32,
                            EntityTypeId::ENDER_PEARL,
                            1.5_f64,
                        )
                    } else {
                        (
                            "minecraft:wind_charge",
                            10_u32,
                            EntityTypeId::WIND_CHARGE,
                            1.5_f64,
                        )
                    };
                    let on_cd = self
                        .players
                        .get(&entity_id)
                        .is_some_and(|p| p.cooldowns.contains_key(group))
                        || self
                            .coordinator
                            .runtime()
                            .is_item_on_cooldown(uuid, item_name);
                    let instabuild = self.players.get(&entity_id).is_some_and(|p| p.instabuild);
                    if !on_cd {
                        let yaw_r = f64::from(yaw).to_radians();
                        let pitch_r = f64::from(pitch).to_radians();
                        let cp = pitch_r.cos();
                        let vel = [
                            -yaw_r.sin() * cp * speed,
                            -pitch_r.sin() * speed,
                            yaw_r.cos() * cp * speed,
                        ];
                        let spawn = [
                            ppos[0],
                            ppos[1] + self.player_eye_height(entity_id) - 0.1,
                            ppos[2],
                        ];
                        let rp_eid = self
                            .coordinator
                            .runtime()
                            .players
                            .get(&uuid)
                            .map(|p| p.entity_id);
                        if let Ok(proj_eid) = self
                            .coordinator
                            .runtime_mut()
                            .dim_runtime_mut(player_dim)
                            .entities
                            .spawn_entity(proj_type, player_dim, spawn)
                        {
                            self.coordinator
                                .runtime_mut()
                                .player_game_event(uuid, "projectile_shoot");
                            if let Some(ent) = self
                                .coordinator
                                .runtime_mut()
                                .dim_runtime_mut(player_dim)
                                .entities
                                .get_mut(proj_eid)
                            {
                                ent.vel = vel;
                                if let EntityKindState::Projectile(ProjectileState {
                                    ref mut owner_id,
                                    ..
                                }) = ent.kind
                                {
                                    *owner_id = rp_eid;
                                }
                            }
                            self.announce_entity(player_dim, proj_eid);
                        }
                        if !instabuild
                            && let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid)
                            && let Some(ref mut st) = rp.slots[slot_idx]
                        {
                            if st.count <= 1 {
                                rp.slots[slot_idx] = None;
                            } else {
                                st.count -= 1;
                            }
                        }
                        let _ = self
                            .coordinator
                            .runtime_mut()
                            .trigger_default_item_cooldown(uuid, item_id);
                        if let Some(p) = self.players.get_mut(&entity_id) {
                            p.cooldowns.insert(group.to_owned(), u64::from(cd_ticks));
                        }
                        self.flush_cooldown_notifications();
                        self.coordinator.mark_dirty();
                        self.send_player_inventory_slot(entity_id, slot_idx);
                        self.broadcast_equipment_in_dim(entity_id);
                    }
                } else if matches!(item_name, "bucket" | "water_bucket" | "lava_bucket") {
                    // Raycast up to 5 blocks along player look vector for liquid/placement.
                    let yaw_r = f64::from(yaw).to_radians();
                    let pitch_r = f64::from(pitch).to_radians();
                    let cp = pitch_r.cos();
                    let dir = [-yaw_r.sin() * cp, -pitch_r.sin(), yaw_r.cos() * cp];
                    let eye = [
                        ppos[0],
                        ppos[1] + self.player_eye_height(entity_id),
                        ppos[2],
                    ];
                    if let Some((hit_pos, face)) =
                        bucket_hit(eye, dir, item_name == "bucket", |pos| {
                            self.current_block_at_in_dim(player_dim, pos)
                        })
                        && self
                            .coordinator
                            .runtime_mut()
                            .use_bucket_in_slot(uuid, hit_pos, slot_idx, face)
                            .unwrap_or(false)
                    {
                        self.coordinator.mark_dirty();
                        self.flush_runtime_events_for_player(uuid);
                        self.send_player_inventory_slot(entity_id, slot_idx);
                        self.broadcast_equipment_in_dim(entity_id);
                    }
                }
            }
        }
        if let Some(player) = self.players.get_mut(&entity_id)
            && !player.dead
            && let Ok(ack) = encode_gameplay_frame(&ClientboundGameplay::Acknowledgement(sequence))
        {
            player.push_frame(ack);
        }
    }

    fn handle_container_close(&mut self, entity_id: i32, container_id: i32) {
        self.close_player_container(entity_id, container_id);
    }

    fn handle_container_click(&mut self, entity_id: i32, click: ServerboundMultiplayer) {
        let ServerboundMultiplayer::ContainerClick {
            container_id,
            state_id,
            slot_num,
            button_num,
            mode,
            changed_slots,
            carried,
        } = click
        else {
            return;
        };
        let Some((uuid, is_valid_window, is_creative, spectator, dead, server_state_id)) =
            self.players.get(&entity_id).map(|p| {
                let valid = if container_id == 0 {
                    p.open_container.is_none()
                } else {
                    p.open_container
                        .is_some_and(|(active_id, _)| active_id == container_id)
                };
                (
                    p.uuid,
                    valid,
                    p.instabuild,
                    p.game_mode == GameModeWire::Spectator,
                    p.dead,
                    p.container_state_id,
                )
            })
        else {
            return;
        };

        if !is_valid_window {
            if let Some(active) = self
                .players
                .get(&entity_id)
                .map(|p| p.open_container.map_or(0, |c| c.0))
            {
                self.resync_container_state(entity_id, uuid, active);
            }
            return;
        }
        if container_id != 0
            && !self
                .coordinator
                .runtime()
                .is_open_container_still_valid(uuid)
        {
            self.close_player_container(entity_id, container_id);
            if let Some(player) = self.players.get_mut(&entity_id)
                && let Ok(close_frame) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::ContainerClose {
                        container_id,
                    })
            {
                player.push_frame(close_frame);
            }
            return;
        }

        let Ok(cid_u8) = u8::try_from(container_id) else {
            return;
        };
        if dead || spectator {
            self.resync_container_state(entity_id, uuid, container_id);
            return;
        }

        let Some(before) = self.coordinator.runtime().menu_slots(uuid, container_id) else {
            self.resync_container_state(entity_id, uuid, container_id);
            return;
        };
        let mut mismatched_state = state_id != server_state_id;
        let mut handled_special = false;

        if mode == ContainerClickMode::Throw && slot_num >= 0 {
            let output_clicked = {
                let slot_usize = slot_num as usize;
                let has_empty_cursor = self
                    .coordinator
                    .runtime()
                    .players
                    .get(&uuid)
                    .is_some_and(|rp| rp.cursor.is_none());
                let kind_opt = if container_id == 0 {
                    Some(RuntimeContainerKind::Inventory)
                } else {
                    self.coordinator
                        .runtime()
                        .players
                        .get(&uuid)
                        .and_then(|rp| rp.open_container.as_ref().map(|(_, k, _)| k.clone()))
                };
                has_empty_cursor
                    && kind_opt
                        .as_ref()
                        .is_some_and(|k| Self::is_output_menu_slot_for(k, slot_usize))
            };
            if output_clicked {
                handled_special = true;
                let max_iters = if button_num == 1 { 64 } else { 1 };
                let mut first_item: Option<VanillaItemId> = None;
                for iter in 0..max_iters {
                    let take_res = self.coordinator.runtime_mut().click_container(
                        uuid,
                        cid_u8,
                        slot_num,
                        0,
                        ContainerClickMode::Pickup,
                        is_creative,
                    );
                    let Ok(res1) = take_res else {
                        break;
                    };
                    if !res1.accepted || res1.cursor.is_none() {
                        break;
                    }
                    let taken_item = res1.cursor.as_ref().map(|c| c.item);
                    if iter == 0 {
                        first_item = taken_item;
                    } else if taken_item != first_item {
                        break;
                    }
                    let drop_res = self.coordinator.runtime_mut().click_container(
                        uuid,
                        cid_u8,
                        -999,
                        0,
                        ContainerClickMode::Pickup,
                        is_creative,
                    );
                    self.apply_container_click_result(entity_id, uuid, res1);
                    if let Ok(res2) = drop_res {
                        self.apply_container_click_result(entity_id, uuid, res2);
                    }
                    // Stop if next craft result differs or disappeared.
                    let next_has = if container_id == 0 {
                        false
                    } else {
                        self.players
                            .get(&entity_id)
                            .and_then(|p| p.open_machine_slots.get(slot_num as usize))
                            .is_some_and(|s| s.as_ref().map(|st| st.item) == first_item)
                    };
                    if button_num == 1 && !next_has && iter + 1 < max_iters {
                        break;
                    }
                }
            }
        } else if mode == ContainerClickMode::PickupAll
            && slot_num >= 0
            && self.try_two_pass_pickup_all(entity_id, uuid, container_id, slot_num, button_num)
        {
            handled_special = true;
        }

        if !handled_special {
            if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) {
                rp.container_state_id = server_state_id;
            }
            match self.coordinator.runtime_mut().click_container_with_state(
                uuid,
                cid_u8,
                state_id,
                slot_num,
                button_num,
                mode,
                is_creative,
            ) {
                Ok(res) if res.accepted => {
                    if res.needs_resync {
                        mismatched_state = true;
                    }
                    self.apply_container_click_result(entity_id, uuid, res);
                }
                _ => {
                    self.resync_container_state(entity_id, uuid, container_id);
                    return;
                }
            }
        }

        let runtime = self.coordinator.runtime();
        let matches = |claim: &Option<HashedItemClaim>, actual: &Option<RuntimeItemStack>| match (
            claim, actual,
        ) {
            (None, None) => true,
            (Some(predicted), Some(stack)) => predicted.matches_stack(&stack.to_java_stack()),
            _ => false,
        };
        let predictions_ok = runtime
            .players
            .get(&uuid)
            .is_some_and(|p| matches(&carried, &p.cursor))
            && runtime.menu_slots(uuid, container_id).is_some_and(|after| {
                let mut seen = vec![false; after.len()];
                changed_slots.iter().all(|(index, claim)| {
                    let idx = *index as usize;
                    after.get(idx).is_some_and(|stack| {
                        !std::mem::replace(&mut seen[idx], true) && matches(claim, stack)
                    })
                }) && before.len() == after.len()
                    && before
                        .iter()
                        .zip(after.iter())
                        .enumerate()
                        .all(|(idx, (old, new))| seen[idx] || old == new)
            });
        if mismatched_state || !predictions_ok {
            self.resync_container_state(entity_id, uuid, container_id);
        }
    }

    fn resync_container_state(&mut self, entity_id: i32, uuid: [u8; 16], container_id: i32) {
        let cursor_wire = self
            .coordinator
            .runtime()
            .players
            .get(&uuid)
            .and_then(|rp| rp.cursor.as_ref())
            .map(|c| SlotItemStack::from_vanilla(&c.to_java_stack()));
        let next_state_id = self
            .players
            .get_mut(&entity_id)
            .map_or(1, PlayerSessionState::bump_container_state_id);
        if container_id == 0 {
            if let Ok(inv_frame) = self.encode_player_inventory_content_frame(uuid, next_state_id)
                && let Some(p) = self.players.get_mut(&entity_id)
            {
                p.push_frame(inv_frame);
            }
        } else if let Some(menu) = self.coordinator.runtime().menu_slots(uuid, container_id)
            && let Some(player) = self.players.get_mut(&entity_id)
        {
            player.open_machine_slots = menu;
            let items: Vec<Option<SlotItemStack>> = player
                .open_machine_slots
                .iter()
                .map(|s| Self::runtime_stack_to_wire(s.as_ref()))
                .collect();
            if let Ok(cf) = encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetContent {
                container_id,
                state_id: next_state_id,
                items,
                carried: cursor_wire.clone(),
            }) {
                player.push_frame(cf);
            }
        }
        if let Some(player) = self.players.get_mut(&entity_id)
            && let Ok(slot_frame) =
                encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetSlot {
                    container_id: -1,
                    state_id: next_state_id,
                    slot: -1,
                    item: cursor_wire,
                })
        {
            player.push_frame(slot_frame);
        }
    }

    fn finish_respawn(&mut self, entity_id: i32) {
        let Some((
            uuid,
            old_dim,
            selected_slot,
            teleport_id,
            container_state_id,
            boss_visible_before,
        )) = self.players.get(&entity_id).map(|p| {
            (
                p.uuid,
                p.dimension,
                p.selected_slot,
                p.next_teleport_id(),
                p.container_state_id,
                p.dragon_boss_bar_visible,
            )
        })
        else {
            return;
        };
        if let Some(player) = self.players.get_mut(&entity_id) {
            player.open_container = None;
            player.open_machine_data.clear();
            player.open_machine_slots.clear();
            player.mining = None;
            player.active_use = None;
            player.active_effects.clear();
        }
        let Ok(respawned) = self.coordinator.respawn_player(uuid) else {
            return;
        };
        let spawn_pos = respawned.position;
        let (health, food, saturation) = (respawned.health, respawned.food, respawned.saturation);
        let respawn_dim = self
            .coordinator
            .runtime()
            .players
            .get(&uuid)
            .map_or(VanillaDimensionId::Overworld, |rp| rp.dimension);
        let Some(dim_wire_id) = vanilla_dimension_type_wire_id(respawn_dim.as_str()) else {
            return;
        };
        self.pending_intents
            .retain(|intent| intent.player_uuid != uuid);

        let center_chunk = ChunkPos {
            x: (spawn_pos[0].floor() as i32).div_euclid(16),
            z: (spawn_pos[2].floor() as i32).div_euclid(16),
        };

        let spawn_block = self.coordinator.runtime().default_spawn_pos;
        let Ok(packed_spawn) = packed_position::pack(spawn_block.x, spawn_block.y, spawn_block.z)
        else {
            return;
        };
        let Ok(CandidateLevel {
            difficulty,
            default_spawn,
            ..
        }) = encode_candidate_level_in_dimension(
            &self.profile,
            (center_chunk.x, center_chunk.z),
            self.coordinator.runtime().default_spawn_dim.as_str(),
            packed_spawn,
            LevelLimits {
                maximum_payload_bytes: 256,
            },
            true,
            true,
        )
        else {
            return;
        };
        let Ok(state) = encode_candidate_state(
            center_chunk.x,
            center_chunk.z,
            BootstrapStateLimits {
                maximum_payload_bytes: 16,
            },
        ) else {
            return;
        };
        let Ok(selected_payload) = gameplay_inventory::encode_inventory_payload(
            &InventoryPayload::Selected(selected_slot),
            InventoryLimits::finite_default(),
        ) else {
            return;
        };
        let Ok(pos_payload) = encode_play_cb(
            &ClientboundPlay::Position(PositionCorrection {
                teleport_id,
                position_bits: [
                    spawn_pos[0].to_bits(),
                    spawn_pos[1].to_bits(),
                    spawn_pos[2].to_bits(),
                ],
                delta_bits: [0; 3],
                rotation_bits: [0_f32.to_bits(), 0_f32.to_bits()],
                flags: 0,
            }),
            play_limits(),
        ) else {
            return;
        };

        let mut inner_chunks = Vec::with_capacity(9);
        let inner_radius = self.streaming_radius.min(1);
        for dx in -inner_radius..=inner_radius {
            for dz in -inner_radius..=inner_radius {
                inner_chunks.push(ChunkPos {
                    x: center_chunk.x + dx,
                    z: center_chunk.z + dz,
                });
            }
        }
        sort_chunks_for_streaming(&mut inner_chunks, center_chunk);
        let mut inner_chunk_frames = Vec::with_capacity(inner_chunks.len());
        for &chunk_pos in &inner_chunks {
            let Ok(chunk_frame) = self.stage_chunk_frame_in_dim(respawn_dim, chunk_pos) else {
                return;
            };
            inner_chunk_frames.push(chunk_frame);
        }

        let inner_set: BTreeSet<ChunkPos> = inner_chunks.iter().copied().collect();
        let radius = self.streaming_radius;
        let mut outer = Vec::new();
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let pos = ChunkPos {
                    x: center_chunk.x + dx,
                    z: center_chunk.z + dz,
                };
                if !inner_set.contains(&pos) {
                    outer.push(pos);
                }
            }
        }
        sort_chunks_for_streaming(&mut outer, center_chunk);

        self.prepare_player_snapshots(respawn_dim, entity_id);
        let mut entity_respawn_frames = Vec::new();
        let mut remove_ids: Vec<i32> = self
            .players
            .get(&entity_id)
            .map(|p| p.view.ids().collect())
            .unwrap_or_default();
        for (&other_id, other) in &self.players {
            if other_id == entity_id {
                continue;
            }
            if other.dimension != respawn_dim {
                if other.dimension == old_dim {
                    remove_ids.push(other_id);
                }
                continue;
            }
            if let Ok(spawn) = self.player_spawn(other) {
                entity_respawn_frames.extend(spawn.frames);
                if let Some(frame) = self.player_attribute_frame(other.entity_id, other.uuid) {
                    entity_respawn_frames.push(frame);
                }
            }
            if let Ok(sync) =
                encode_multiplayer_frame(&ClientboundMultiplayer::EntityPositionSync {
                    entity_id: other.entity_id,
                    position: other.position,
                    yaw: other.yaw,
                    pitch: other.pitch,
                    on_ground: other.grounded,
                })
            {
                entity_respawn_frames.push(sync);
            }
            if let Ok(eq) = encode_multiplayer_frame(&self.equipment_packet_for(other)) {
                entity_respawn_frames.push(eq);
            }
        }
        if !remove_ids.is_empty()
            && let Ok(rem) =
                encode_multiplayer_frame(&ClientboundMultiplayer::RemoveEntities(remove_ids))
        {
            entity_respawn_frames.push(rem);
        }

        let (xp_prog, xp_lvl, xp_total) = self
            .coordinator
            .runtime()
            .players
            .get(&uuid)
            .map_or((0.0, 0, 0), |rp| {
                (rp.xp_progress, rp.xp_level as i32, rp.xp_total as i32)
            });

        let (game_mode, invuln, flying, mayfly, instabuild) = self.players.get(&entity_id).map_or(
            (GameModeWire::Survival, false, false, false, false),
            |p| {
                (
                    p.game_mode,
                    p.invulnerable,
                    p.flying,
                    p.mayfly,
                    p.instabuild,
                )
            },
        );
        let mut frames =
            Vec::with_capacity(28 + inner_chunk_frames.len() + entity_respawn_frames.len());
        let respawn = ClientboundMultiplayer::Respawn(RespawnInfo::overworld_from_spawn(
            CommonSpawnInfo {
                dimension_type: dim_wire_id,
                dimension_key: respawn_dim.as_str(),
                seed: self.world_seed,
                current_mode: game_mode as u8,
                previous_mode: None,
                debug: false,
                flat: false,
                last_death: None,
                portal_cooldown: 0,
                sea_level: dimension_sea_level(respawn_dim),
            },
            0,
        ));
        if let Ok(frame) = encode_multiplayer_frame(&respawn) {
            frames.push(frame);
        }
        if let Ok(f) = encode_multiplayer_frame(&ClientboundMultiplayer::ChangeDifficulty {
            difficulty: self.difficulty,
            locked: self.coordinator.runtime().difficulty_locked(),
        }) {
            frames.push(f);
        } else if let Ok(f) = encode_play_frame(0x0a, difficulty.as_bytes()) {
            frames.push(f);
        }
        if let Ok(f) = encode_multiplayer_frame(&ClientboundMultiplayer::PlayerAbilities {
            invulnerable: invuln,
            flying,
            can_fly: mayfly,
            instabuild,
            flying_speed: 0.05,
            walking_speed: 0.1,
        }) {
            frames.push(f);
        } else if let Ok(f) = encode_play_frame(0x41, state.abilities.as_bytes()) {
            frames.push(f);
        }
        if let Ok(f) = encode_play_frame(0x6b, &selected_payload) {
            frames.push(f);
        }
        if let Ok(f) = encode_play_frame(0x49, &pos_payload) {
            frames.push(f);
        }
        if let Ok(f) = encode_play_frame(0x63, default_spawn.as_bytes()) {
            frames.push(f);
        }
        if let Ok(f) = self.encode_set_time_frame() {
            frames.push(f);
        }
        if let Ok(f) = encode_play_frame(0x27, &[13, 0, 0, 0, 0]) {
            frames.push(f);
        }
        if let Ok(f) = encode_play_frame(0x60, state.cache.as_bytes()) {
            frames.push(f);
        }
        if let Ok(f) = self.encode_player_inventory_content_frame(uuid, container_state_id) {
            frames.push(f);
        }
        if let Ok(f) = encode_play_frame(0x0c, &[]) {
            frames.push(f);
        }
        frames.extend(inner_chunk_frames);
        if let Ok(batch_size) = i32::try_from(inner_chunks.len())
            && let Ok(f) =
                encode_multiplayer_frame(&ClientboundMultiplayer::ChunkBatchFinished { batch_size })
        {
            frames.push(f);
        }
        if let Ok(health_frame) = encode_multiplayer_frame(&ClientboundMultiplayer::SetHealth {
            health,
            food,
            saturation,
        }) {
            frames.push(health_frame);
        }
        if let Ok(xp_frame) = encode_multiplayer_frame(&ClientboundMultiplayer::SetExperience {
            progress: xp_prog,
            level: xp_lvl,
            total_experience: xp_total,
        }) {
            frames.push(xp_frame);
        }
        if let Ok(air_frame) = encode_player_air_supply_frame(entity_id, 300) {
            frames.push(air_frame);
        }
        let boss = &self.coordinator.runtime().dragon_fight.boss_event;
        let next_boss_visible = respawn_dim == VanillaDimensionId::End && boss.visible;
        if next_boss_visible {
            if let Ok(bf) = encode_multiplayer_frame(&ClientboundMultiplayer::BossEvent {
                uuid: boss.uuid,
                operation: BossEventOperation::Add {
                    name: NbtTextComponent::Plain("Ender Dragon".to_owned()),
                    progress: boss.progress.clamp(0.0, 1.0),
                    color: 5,
                    overlay: 0,
                    darken_screen: boss.darken_screen,
                    play_music: boss.play_music,
                    create_world_fog: boss.create_world_fog,
                },
            }) {
                frames.push(bf);
            }
        } else if boss_visible_before
            && let Ok(bf) = encode_multiplayer_frame(&ClientboundMultiplayer::BossEvent {
                uuid: boss.uuid,
                operation: BossEventOperation::Remove,
            })
        {
            frames.push(bf);
        }
        frames.extend(entity_respawn_frames);

        let Some(player) = self.players.get_mut(&entity_id) else {
            return;
        };
        player.dimension = respawn_dim;
        player.movement = Default::default();
        player.view = Default::default();
        player.dead = false;
        player.health = health;
        player.last_food = food;
        player.last_saturation = saturation;
        player.last_air_ticks = 300;
        player.grounded = true;
        player.position = spawn_pos;
        if old_dim != respawn_dim {
            player.last_broadcast_pos = spawn_pos;
        }
        player.yaw = 0.0;
        player.pitch = 0.0;
        player.dirty_motion = true;
        player.set_pending_teleport(teleport_id, spawn_pos);
        player.fall_flying = false;
        player.sleeping = false;
        player.center_chunk = center_chunk;
        player.dragon_boss_bar_visible = next_boss_visible;
        player.sent_chunks.clear();
        player.sent_chunks.extend(inner_chunks);
        player.pending_chunks.clear();
        player.pending_chunks.extend(outer);
        player.chunk_flow = streaming::ChunkFlow::initial();
        for frame in frames {
            player.push_frame(frame);
        }

        self.refresh_entities_for(entity_id);
        self.refresh_chunk_priorities(respawn_dim);
        if old_dim != respawn_dim {
            self.refresh_chunk_priorities(old_dim);
            if let Ok(rem) =
                encode_multiplayer_frame(&ClientboundMultiplayer::RemoveEntities(vec![entity_id]))
            {
                for (&other_id, other) in &mut self.players {
                    if other_id != entity_id && other.dimension == old_dim {
                        other.push_frame(rem.clone());
                    }
                }
            }
            self.broadcast_player_arrival(entity_id);
        } else {
            self.broadcast_player_shared_flags_if_changed(entity_id);
            self.broadcast_equipment_in_dim(entity_id);
        }
        self.emit_player_attributes(entity_id);

        self.pending_intents.push(PlayerTickIntent {
            player_uuid: uuid,
            move_to: Some(spawn_pos),
            grounded: Some(true),
            rotation: Some([0.0, 0.0]),
            selected_slot: None,
            action: None,
        });
    }

    fn encode_set_time_frame(&self) -> Result<Vec<u8>, &'static str> {
        encode_multiplayer_frame(&ClientboundMultiplayer::SetTime {
            game_time: self.coordinator.world_time(),
            overworld_ticks: self.coordinator.day_time(),
            partial_tick: 0.0,
            rate: if self.coordinator.daylight_frozen() {
                0.0
            } else {
                1.0
            },
        })
    }

    fn player_attribute_frame(&self, entity_id: i32, uuid: [u8; 16]) -> Option<Vec<u8>> {
        let attributes = self
            .coordinator
            .runtime()
            .compute_player_attributes(uuid)
            .ok()?;
        encode_multiplayer_frame(&ClientboundMultiplayer::UpdateAttributes {
            entity_id,
            attributes,
        })
        .ok()
    }

    fn emit_player_attributes(&mut self, entity_id: i32) {
        if let Some(player) = self.players.get(&entity_id)
            && let Some(frame) = self.player_attribute_frame(entity_id, player.uuid)
        {
            self.push_frame_to_dim(player.dimension, frame);
        }
    }

    fn flush_cooldown_notifications(&mut self) {
        let notes = self
            .coordinator
            .runtime_mut()
            .drain_cooldown_notifications();
        for note in notes {
            let Some(&eid) = self.uuid_to_entity.get(&note.player_uuid) else {
                continue;
            };
            if let Ok(frame) = encode_multiplayer_frame(&ClientboundMultiplayer::Cooldown {
                cooldown_group: note.cooldown_group,
                duration: note.duration_ticks,
            }) && let Some(player) = self.players.get_mut(&eid)
            {
                player.push_frame(frame);
            }
        }
    }

    fn sync_gamerules_side_effects_and_broadcast(&mut self) {
        self.coordinator.mark_dirty();
        if let Ok(time_frame) = self.encode_set_time_frame() {
            self.push_frame_to_all(time_frame);
        }
        let values = self.coordinator.runtime().all_gamerule_pairs();
        if let Ok(frame) =
            encode_multiplayer_frame(&ClientboundMultiplayer::GameRuleValues { values })
        {
            self.push_frame_to_all(frame);
        }
    }

    fn emit_player_death_packets_and_maybe_respawn(
        &mut self,
        entity_id: i32,
        uuid: [u8; 16],
        death_text: String,
    ) {
        self.count_score(entity_id, "deathCount");
        self.broadcast_player_shared_flags_if_changed(entity_id);
        let state_id = self
            .players
            .get_mut(&entity_id)
            .map_or(1, PlayerSessionState::bump_container_state_id);
        if let Ok(inv_frame) = self.encode_player_inventory_content_frame(uuid, state_id)
            && let Some(target) = self.players.get_mut(&entity_id)
        {
            target.push_frame(inv_frame);
        }
        self.broadcast_equipment_in_dim(entity_id);
        self.flush_runtime_events_for_player(uuid);
        if let Ok(kill_frame) =
            encode_multiplayer_frame(&ClientboundMultiplayer::PlayerCombatKill {
                player_id: entity_id,
                message: NbtTextComponent::Plain(death_text.clone()),
            })
            && let Some(target) = self.players.get_mut(&entity_id)
        {
            target.push_frame(kill_frame);
        }
        if let Ok(death_chat) = encode_system_chat_frame(death_text) {
            self.push_frame_to_all(death_chat);
        }
        if self.coordinator.runtime().rule_bool("immediate_respawn") {
            self.handle_respawn(entity_id);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn teleport_player_to(
        &mut self,
        target_eid: i32,
        dest_dim: VanillaDimensionId,
        x: f64,
        y: f64,
        z: f64,
        yaw: f32,
        pitch: f32,
    ) {
        let Some((t_uuid, cur_dim, grounded, tid, old_center)) =
            self.players.get(&target_eid).map(|p| {
                (
                    p.uuid,
                    p.dimension,
                    p.grounded,
                    p.next_teleport_id(),
                    p.center_chunk,
                )
            })
        else {
            return;
        };
        let new_pos = [x, y, z];
        let yaw = wrap_degrees(yaw);
        let pitch = wrap_degrees(pitch).clamp(-90.0, 90.0);
        self.pending_intents
            .retain(|intent| intent.player_uuid != t_uuid);
        if cur_dim != dest_dim {
            if let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&t_uuid) {
                rp.yaw = yaw;
                rp.pitch = pitch;
            }
            if self
                .coordinator
                .runtime_mut()
                .travel_player_dimension(t_uuid, dest_dim, new_pos)
                .is_err()
            {
                return;
            }
            let _ = self
                .coordinator
                .set_player_position(t_uuid, new_pos, [yaw, pitch]);
            self.coordinator
                .runtime_mut()
                .update_player_movement(t_uuid, new_pos, yaw, pitch, grounded, None, None);
            self.flush_all_runtime_events();
            return;
        }
        let _ = self
            .coordinator
            .set_player_position(t_uuid, new_pos, [yaw, pitch]);
        self.coordinator
            .runtime_mut()
            .update_player_movement(t_uuid, new_pos, yaw, pitch, grounded, None, None);
        let new_center = ChunkPos {
            x: (x.floor() as i32).div_euclid(16),
            z: (z.floor() as i32).div_euclid(16),
        };
        if let Some(target_p) = self.players.get_mut(&target_eid) {
            target_p.position = new_pos;
            target_p.yaw = yaw;
            target_p.pitch = pitch;
            target_p.set_pending_teleport(tid, new_pos);
            target_p.center_chunk = new_center;
            target_p.dirty_motion = true;
            if let Ok(pf) = encode_multiplayer_frame(&ClientboundMultiplayer::PlayerPosition {
                id: tid,
                change: PositionMoveRotationWire {
                    position: new_pos,
                    delta_movement: [0.0; 3],
                    y_rot: yaw,
                    x_rot: pitch,
                },
                relatives: 0,
            }) {
                target_p.push_frame(pf);
            }
        }
        if old_center != new_center {
            self.update_player_chunk_window(target_eid, old_center, new_center);
        }
    }

    fn resolve_player_targets(&self, caller_eid: i32, selector: Option<&str>) -> Vec<i32> {
        match selector {
            None | Some("@s") => vec![caller_eid],
            Some("@a") => self.players.keys().copied().collect(),
            Some("@p") => {
                let Some(caller) = self.players.get(&caller_eid) else {
                    return Vec::new();
                };
                self.players
                    .values()
                    .filter(|p| p.dimension == caller.dimension)
                    .min_by(|a, b| {
                        let da = (a.position[0] - caller.position[0]).powi(2)
                            + (a.position[1] - caller.position[1]).powi(2)
                            + (a.position[2] - caller.position[2]).powi(2);
                        let db = (b.position[0] - caller.position[0]).powi(2)
                            + (b.position[1] - caller.position[1]).powi(2)
                            + (b.position[2] - caller.position[2]).powi(2);
                        da.total_cmp(&db)
                    })
                    .map(|p| vec![p.entity_id])
                    .unwrap_or_else(|| vec![caller_eid])
            }
            Some("@r") => {
                let mut eids: Vec<i32> = self.players.keys().copied().collect();
                if eids.is_empty() {
                    return Vec::new();
                }
                let idx = (self.world_tick as usize) % eids.len();
                vec![eids.swap_remove(idx)]
            }
            Some(name) => {
                let target_name = name.trim_start_matches('@');
                self.players
                    .values()
                    .find(|p| p.name.eq_ignore_ascii_case(target_name))
                    .map(|p| vec![p.entity_id])
                    .unwrap_or_default()
            }
        }
    }

    fn handle_command_suggestion(&mut self, entity_id: i32, suggestion_id: i32, command: &str) {
        let Some(caller_op) = self.players.get(&entity_id).map(|p| p.op_level) else {
            return;
        };
        let online_owned: Vec<String> = self.players.values().map(|p| p.name.clone()).collect();
        let online_refs: Vec<&str> = online_owned.iter().map(String::as_str).collect();
        let rule_pairs = self.coordinator.runtime().all_gamerule_pairs();
        let rule_owned: Vec<String> = rule_pairs
            .iter()
            .map(|(k, _)| k.strip_prefix("minecraft:").unwrap_or(k).to_owned())
            .collect();
        let rule_refs: Vec<&str> = rule_owned.iter().map(String::as_str).collect();
        let (start, length, suggestions) =
            suggest_command(command, &online_refs, &rule_refs, caller_op);
        if let Ok(frame) = encode_multiplayer_frame(&ClientboundMultiplayer::CommandSuggestions {
            id: suggestion_id,
            start,
            length,
            suggestions,
        }) && let Some(player) = self.players.get_mut(&entity_id)
        {
            player.push_frame(frame);
        }
    }

    fn handle_spectator_action(&mut self, entity_id: i32, spectate_entity_id: Option<i32>) {
        let Some((dim, is_spectator, dead)) = self
            .players
            .get(&entity_id)
            .map(|p| (p.dimension, p.game_mode == GameModeWire::Spectator, p.dead))
        else {
            return;
        };
        if dead || !is_spectator {
            return;
        }
        let Some(target_eid) = spectate_entity_id else {
            return;
        };
        if let Some((tpos, tyaw, tpitch)) = self
            .players
            .get(&target_eid)
            .filter(|t| t.dimension == dim)
            .map(|t| (t.position, t.yaw, t.pitch))
            .or_else(|| {
                self.coordinator
                    .runtime()
                    .entity_snapshot(dim, target_eid)
                    .map(|s| (s.position, s.yaw, s.pitch))
            })
        {
            self.teleport_player_to(entity_id, dim, tpos[0], tpos[1], tpos[2], tyaw, tpitch);
        }
    }

    fn handle_teleport_to_entity(&mut self, entity_id: i32, target_uuid: [u8; 16]) {
        let Some((dim, is_spectator, dead)) = self
            .players
            .get(&entity_id)
            .map(|p| (p.dimension, p.game_mode == GameModeWire::Spectator, p.dead))
        else {
            return;
        };
        if dead || !is_spectator {
            return;
        }
        if let Some(&target_eid) = self.uuid_to_entity.get(&target_uuid)
            && let Some((tdim, tpos, tyaw, tpitch)) = self
                .players
                .get(&target_eid)
                .map(|t| (t.dimension, t.position, t.yaw, t.pitch))
        {
            self.teleport_player_to(entity_id, tdim, tpos[0], tpos[1], tpos[2], tyaw, tpitch);
            return;
        }
        if let Some((tpos, tyaw, tpitch)) = self
            .coordinator
            .runtime()
            .dim_runtime(dim)
            .entities
            .entities()
            .iter()
            .find(|e| !e.removed && e.uuid == target_uuid)
            .map(|e| (e.pos, e.yaw, e.pitch))
        {
            self.teleport_player_to(entity_id, dim, tpos[0], tpos[1], tpos[2], tyaw, tpitch);
        }
    }

    fn handle_command(&mut self, entity_id: i32, raw_command: &str) {
        let Some((uuid, caller_op, caller_dim, caller_pos, caller_name)) = self
            .players
            .get(&entity_id)
            .map(|p| (p.uuid, p.op_level, p.dimension, p.position, p.name.clone()))
        else {
            return;
        };
        let send_reply = |world: &mut Self, target_eid: i32, text: String| {
            if let Ok(frame) = encode_system_chat_frame(text)
                && let Some(player) = world.players.get_mut(&target_eid)
            {
                player.push_frame(frame);
            }
        };

        let parsed = match parse_command(raw_command) {
            Ok(cmd) => cmd,
            Err(CommandParseError::EmptyInput) => return,
            Err(err) => {
                send_reply(self, entity_id, format!("Command error: {err}"));
                return;
            }
        };

        let requires_op = !matches!(
            parsed,
            ParsedCommand::Multiplayer(_)
                | ParsedCommand::Help { .. }
                | ParsedCommand::List { .. }
                | ParsedCommand::Tell { .. }
                | ParsedCommand::Seed
                | ParsedCommand::Time(TimeSubcommand::Query(_))
                | ParsedCommand::Difficulty { level: None }
                | ParsedCommand::GameRule { value: None, .. }
        );
        if requires_op && caller_op < 2 {
            send_reply(
                self,
                entity_id,
                "You do not have permission to use this command".to_owned(),
            );
            return;
        }

        match parsed {
            ParsedCommand::Schedule {
                name,
                delay,
                replace,
            } => {
                let reply = self
                    .coordinator
                    .schedule_function(&name, delay, replace)
                    .unwrap_or_else(str::to_owned);
                send_reply(self, entity_id, reply);
            }
            ParsedCommand::Multiplayer(cmd) => {
                let reply = self
                    .multiplayer_command(entity_id, cmd)
                    .unwrap_or_else(|err| err.into());
                if !reply.is_empty() {
                    send_reply(self, entity_id, reply);
                }
            }
            ParsedCommand::Help { command } => {
                let msg = match command.as_deref() {
                    Some(name) => format!(
                        "Help for /{}: see Brigadier command syntax",
                        name.trim_start_matches('/')
                    ),
                    None => format!(
                        "Commands: /{}",
                        ironleaf_host::commands::permitted_commands(caller_op).join(", /")
                    ),
                };
                send_reply(self, entity_id, msg);
            }
            ParsedCommand::List { uuids } => {
                let mut entries: Vec<(i32, String, [u8; 16])> = self
                    .players
                    .values()
                    .map(|p| (p.entity_id, p.name.clone(), p.uuid))
                    .collect();
                entries.sort_by_key(|(eid, _, _)| *eid);
                let formatted: Vec<String> = entries
                    .iter()
                    .map(|(_, name, u)| {
                        if uuids {
                            format!("{name} ({:02x?})", &u[..4])
                        } else {
                            name.clone()
                        }
                    })
                    .collect();
                send_reply(
                    self,
                    entity_id,
                    format!(
                        "There are {} of a max of {} players online: {}",
                        entries.len(),
                        self.max_players,
                        formatted.join(", ")
                    ),
                );
            }
            ParsedCommand::Seed => {
                send_reply(self, entity_id, format!("Seed: [{}]", self.world_seed));
            }
            ParsedCommand::Time(sub) => {
                let prev_day_time = self.coordinator.day_time();
                let prev_frozen = self.coordinator.daylight_frozen();
                match sub {
                    TimeSubcommand::Query(TimeQueryKind::Day) => {
                        let day = self.coordinator.day_time().div_euclid(24_000);
                        send_reply(self, entity_id, format!("The time is {day}"));
                    }
                    other => {
                        let canonical = match other {
                            TimeSubcommand::Query(TimeQueryKind::DayTime) => {
                                "time query daytime".to_owned()
                            }
                            TimeSubcommand::Query(TimeQueryKind::GameTime) => {
                                "time query gametime".to_owned()
                            }
                            TimeSubcommand::Query(TimeQueryKind::Day) => unreachable!(),
                            TimeSubcommand::Set(v) => format!("time set {}", v.max(0)),
                            TimeSubcommand::Add(v) => format!("time add {}", v.max(0)),
                            TimeSubcommand::Freeze => "time freeze".to_owned(),
                            TimeSubcommand::Resume => "time resume".to_owned(),
                        };
                        match self.coordinator.handle_command(uuid, &canonical) {
                            Ok(reply) => {
                                send_reply(self, entity_id, reply);
                                if (self.coordinator.day_time() != prev_day_time
                                    || self.coordinator.daylight_frozen() != prev_frozen)
                                    && let Ok(tf) = self.encode_set_time_frame()
                                {
                                    self.push_frame_to_all(tf);
                                }
                            }
                            Err(_) => {
                                send_reply(
                                    self,
                                    entity_id,
                                    "Usage: /time [query|set|add|freeze|resume]".to_owned(),
                                );
                            }
                        }
                    }
                }
            }
            ParsedCommand::GameMode { mode, target } => {
                let Ok(wire_mode) = GameModeWire::from_i32(i32::from(mode)) else {
                    send_reply(self, entity_id, "Invalid game mode".to_owned());
                    return;
                };
                let targets = self.resolve_player_targets(entity_id, target.as_deref());
                if targets.is_empty() {
                    send_reply(self, entity_id, "Target player not found".to_owned());
                    return;
                }
                for t_eid in targets {
                    self.set_player_game_mode(t_eid, wire_mode);
                    let t_name = self
                        .players
                        .get(&t_eid)
                        .map_or_else(String::new, |p| p.name.clone());
                    send_reply(
                        self,
                        entity_id,
                        format!("Set {t_name}'s game mode to {wire_mode:?}"),
                    );
                }
            }
            ParsedCommand::Teleport(spec) => match spec {
                TeleportSpec::Coords {
                    target,
                    x,
                    y,
                    z,
                    yaw,
                    pitch,
                } => {
                    let targets = self.resolve_player_targets(entity_id, target.as_deref());
                    if targets.is_empty() {
                        send_reply(self, entity_id, "Target player not found".to_owned());
                        return;
                    }
                    for t_eid in targets {
                        let Some((t_dim, cur_pos, cur_yaw, cur_pitch)) = self
                            .players
                            .get(&t_eid)
                            .map(|p| (p.dimension, p.position, p.yaw, p.pitch))
                        else {
                            continue;
                        };
                        let nx = x.resolve(cur_pos[0]);
                        let ny = y.resolve(cur_pos[1]);
                        let nz = z.resolve(cur_pos[2]);
                        if !nx.is_finite()
                            || !ny.is_finite()
                            || !nz.is_finite()
                            || nx.abs() > 3.0e7
                            || nz.abs() > 3.0e7
                        {
                            send_reply(
                                self,
                                entity_id,
                                "Teleport coordinates out of bounds".to_owned(),
                            );
                            return;
                        }
                        self.teleport_player_to(
                            t_eid,
                            t_dim,
                            nx,
                            ny,
                            nz,
                            yaw.unwrap_or(cur_yaw),
                            pitch.unwrap_or(cur_pitch),
                        );
                        send_reply(
                            self,
                            entity_id,
                            format!("Teleported to {nx:.2}, {ny:.2}, {nz:.2}"),
                        );
                    }
                }
                TeleportSpec::Entity { source, dest } => {
                    let dest_targets = self.resolve_player_targets(entity_id, Some(&dest));
                    let dest_pos = dest_targets
                        .first()
                        .and_then(|deid| self.players.get(deid))
                        .map(|p| (p.dimension, p.position, p.yaw, p.pitch));
                    let Some((dest_dim, dpos, dyaw, dpitch)) = dest_pos else {
                        send_reply(self, entity_id, "Destination entity not found".to_owned());
                        return;
                    };
                    let sources = self.resolve_player_targets(entity_id, source.as_deref());
                    if sources.is_empty() {
                        send_reply(self, entity_id, "Target player not found".to_owned());
                        return;
                    }
                    for s_eid in sources {
                        self.teleport_player_to(
                            s_eid, dest_dim, dpos[0], dpos[1], dpos[2], dyaw, dpitch,
                        );
                    }
                    send_reply(
                        self,
                        entity_id,
                        format!(
                            "Teleported to {:.2}, {:.2}, {:.2}",
                            dpos[0], dpos[1], dpos[2]
                        ),
                    );
                }
            },
            ParsedCommand::Give {
                target,
                item,
                count,
            } => {
                let targets = self.resolve_player_targets(entity_id, Some(&target));
                if targets.is_empty() {
                    send_reply(self, entity_id, "Target player not found".to_owned());
                    return;
                }
                for t_eid in targets {
                    let Some(t_uuid) = self.players.get(&t_eid).map(|p| p.uuid) else {
                        continue;
                    };
                    match self.coordinator.runtime_mut().give_player_item(
                        t_uuid,
                        &item,
                        count.max(1) as u32,
                    ) {
                        Ok(given) => {
                            self.coordinator.mark_dirty();
                            self.flush_runtime_events_for_player(t_uuid);
                            send_reply(self, entity_id, format!("Gave {given} [{item}]"));
                        }
                        Err(_) => {
                            send_reply(self, entity_id, format!("Unknown item '{item}'"));
                        }
                    }
                }
            }
            ParsedCommand::Clear {
                target,
                item,
                max_count,
            } => {
                let targets = self.resolve_player_targets(entity_id, target.as_deref());
                if targets.is_empty() {
                    send_reply(self, entity_id, "Target player not found".to_owned());
                    return;
                }
                for t_eid in targets {
                    let Some(t_uuid) = self.players.get(&t_eid).map(|p| p.uuid) else {
                        continue;
                    };
                    match self.coordinator.runtime_mut().clear_player_items(
                        t_uuid,
                        item.as_deref(),
                        max_count.map(|c| c.max(0) as u32),
                    ) {
                        Ok(removed) => {
                            self.coordinator.mark_dirty();
                            self.flush_runtime_events_for_player(t_uuid);
                            send_reply(self, entity_id, format!("Removed {removed} items"));
                        }
                        Err(_) => {
                            send_reply(self, entity_id, "Unknown item".to_owned());
                        }
                    }
                }
            }
            ParsedCommand::Locate { kind, id } => {
                let origin = BlockPos {
                    x: caller_pos[0].floor() as i32,
                    y: caller_pos[1].floor() as i32,
                    z: caller_pos[2].floor() as i32,
                };
                match self
                    .coordinator
                    .runtime()
                    .locate_nearest_biome_or_structure(caller_dim, origin, &id, 6400)
                {
                    Ok(Some(pos)) => {
                        let dx = f64::from(pos.x - origin.x);
                        let dz = f64::from(pos.z - origin.z);
                        let dist = (dx * dx + dz * dz).sqrt().round() as i64;
                        let kind_label = match kind {
                            LocateKind::Biome => "biome",
                            LocateKind::Structure => "structure",
                        };
                        send_reply(
                            self,
                            entity_id,
                            format!(
                                "The nearest {kind_label} {id} is at [{}, {}, {}] ({dist} blocks away)",
                                pos.x, pos.y, pos.z
                            ),
                        );
                    }
                    Ok(None) => {
                        send_reply(
                            self,
                            entity_id,
                            format!("Could not find {id} within reasonable distance"),
                        );
                    }
                    Err(_) => {
                        send_reply(self, entity_id, format!("Unknown target '{id}'"));
                    }
                }
            }
            ParsedCommand::Weather {
                mode,
                duration_seconds,
            } => {
                let dur_ticks = duration_seconds.unwrap_or(300).clamp(1, 1_000_000) as u32 * 20;
                let (raining, thundering, msg) = match mode {
                    WeatherMode::Clear => (false, false, "Set the weather to clear"),
                    WeatherMode::Rain => (true, false, "Set the weather to rain"),
                    WeatherMode::Thunder => (true, true, "Set the weather to rain & thunder"),
                };
                self.coordinator
                    .runtime_mut()
                    .set_weather_state(raining, thundering, dur_ticks);
                self.flush_all_runtime_events();
                send_reply(self, entity_id, msg.to_owned());
            }
            ParsedCommand::GameRule { rule, value } => {
                let note = if GameRuleMap::has_runtime_effect(&rule) {
                    ""
                } else {
                    " (stored but has no gameplay effect yet)"
                };
                match value {
                    None => match self.coordinator.runtime().get_gamerule(&rule) {
                        Some(val) => {
                            send_reply(
                                self,
                                entity_id,
                                format!("Gamerule {rule} is currently set to {val}{note}"),
                            );
                        }
                        None => {
                            send_reply(self, entity_id, format!("Unknown gamerule '{rule}'"));
                        }
                    },
                    Some(val) => match self.coordinator.runtime_mut().set_gamerule(&rule, &val) {
                        Ok(formatted) => {
                            self.sync_gamerules_side_effects_and_broadcast();
                            send_reply(
                                self,
                                entity_id,
                                format!("Gamerule {rule} has been updated to {formatted}{note}"),
                            );
                        }
                        Err(err) => {
                            send_reply(self, entity_id, err);
                        }
                    },
                }
            }
            ParsedCommand::Kill { target } => {
                if target.as_deref() == Some("@e") {
                    let rt_eids: Vec<i32> = self
                        .coordinator
                        .runtime()
                        .list_dimension_entities(caller_dim)
                        .into_iter()
                        .filter(|s| s.type_id != EntityTypeId::PLAYER)
                        .map(|s| s.entity_id)
                        .collect();
                    let mut count = 0_usize;
                    for reid in rt_eids {
                        if self
                            .coordinator
                            .runtime_mut()
                            .kill_player_or_entity(caller_dim, reid)
                            .unwrap_or(false)
                        {
                            count += 1;
                        }
                    }
                    let player_eids: Vec<i32> = self
                        .players
                        .iter()
                        .filter(|(_, p)| p.dimension == caller_dim)
                        .map(|(&eid, _)| eid)
                        .collect();
                    for peid in player_eids {
                        self.kill_session_player(peid);
                        count += 1;
                    }
                    self.flush_all_runtime_events();
                    send_reply(self, entity_id, format!("Killed {count} entities"));
                    return;
                }
                let targets = self.resolve_player_targets(entity_id, target.as_deref());
                if targets.is_empty() {
                    send_reply(self, entity_id, "Target player not found".to_owned());
                    return;
                }
                for t_eid in targets {
                    let t_name = self
                        .players
                        .get(&t_eid)
                        .map_or_else(String::new, |p| p.name.clone());
                    self.kill_session_player(t_eid);
                    send_reply(self, entity_id, format!("Killed {t_name}"));
                }
            }
            ParsedCommand::Effect(sub) => match sub {
                EffectSubcommand::Clear { target, effect } => {
                    let targets = self.resolve_player_targets(entity_id, Some(&target));
                    if targets.is_empty() {
                        send_reply(self, entity_id, "Target player not found".to_owned());
                        return;
                    }
                    for t_eid in targets {
                        let Some(t_uuid) = self.players.get(&t_eid).map(|p| p.uuid) else {
                            continue;
                        };
                        match self
                            .coordinator
                            .runtime_mut()
                            .clear_status_effects(t_uuid, effect.as_deref())
                        {
                            Ok(_) => {
                                self.flush_runtime_events_for_player(t_uuid);
                                send_reply(self, entity_id, "Cleared effects".to_owned());
                            }
                            Err(_) => {
                                send_reply(self, entity_id, "Unknown status effect".to_owned());
                            }
                        }
                    }
                }
                EffectSubcommand::Give {
                    target,
                    effect,
                    seconds,
                    amplifier,
                    hide_particles,
                } => {
                    let targets = self.resolve_player_targets(entity_id, Some(&target));
                    if targets.is_empty() {
                        send_reply(self, entity_id, "Target player not found".to_owned());
                        return;
                    }
                    let dur_ticks =
                        (seconds.unwrap_or(30).clamp(1, 1_000_000) as u32).saturating_mul(20);
                    for t_eid in targets {
                        let Some(t_uuid) = self.players.get(&t_eid).map(|p| p.uuid) else {
                            continue;
                        };
                        match self.coordinator.runtime_mut().apply_status_effect_by_name(
                            t_uuid,
                            &effect,
                            dur_ticks,
                            amplifier,
                            false,
                            !hide_particles,
                        ) {
                            Ok(_) => {
                                self.flush_runtime_events_for_player(t_uuid);
                                send_reply(self, entity_id, format!("Applied effect {effect}"));
                            }
                            Err(_) => {
                                send_reply(self, entity_id, format!("Unknown effect '{effect}'"));
                            }
                        }
                    }
                }
            },
            ParsedCommand::Summon { entity, x, y, z } => {
                let spawn_pos = [
                    x.map_or(caller_pos[0], |c| c.resolve(caller_pos[0])),
                    y.map_or(caller_pos[1], |c| c.resolve(caller_pos[1])),
                    z.map_or(caller_pos[2], |c| c.resolve(caller_pos[2])),
                ];
                match self
                    .coordinator
                    .runtime_mut()
                    .summon_entity_by_name(caller_dim, &entity, spawn_pos)
                {
                    Ok(_) => {
                        self.coordinator.mark_dirty();
                        self.flush_all_runtime_events();
                        send_reply(self, entity_id, format!("Summoned new {entity}"));
                    }
                    Err(_) => {
                        send_reply(self, entity_id, format!("Unable to summon '{entity}'"));
                    }
                }
            }
            ParsedCommand::SetBlock {
                x,
                y,
                z,
                block,
                mode,
            } => {
                let bpos = BlockPos {
                    x: x.resolve(caller_pos[0]).floor() as i32,
                    y: y.resolve(caller_pos[1]).floor() as i32,
                    z: z.resolve(caller_pos[2]).floor() as i32,
                };
                if mode == SetBlockMode::Keep
                    && self
                        .current_block_at_in_dim(caller_dim, bpos)
                        .is_some_and(|vs| !vanilla_blocks::is_air(vs))
                {
                    send_reply(self, entity_id, "Could not set the block".to_owned());
                    return;
                }
                if mode == SetBlockMode::Destroy {
                    let _ = self
                        .coordinator
                        .runtime_mut()
                        .break_block_by_player(uuid, bpos);
                }
                match self
                    .coordinator
                    .runtime_mut()
                    .set_block_by_name(caller_dim, bpos, &block)
                {
                    Ok(_) => {
                        self.coordinator.mark_dirty();
                        self.flush_all_runtime_events();
                        send_reply(
                            self,
                            entity_id,
                            format!("Changed the block at {}, {}, {}", bpos.x, bpos.y, bpos.z),
                        );
                    }
                    Err(_) => {
                        send_reply(self, entity_id, format!("Unknown block '{block}'"));
                    }
                }
            }
            ParsedCommand::Fill {
                x1,
                y1,
                z1,
                x2,
                y2,
                z2,
                block,
                mode,
            } => {
                let p1 = BlockPos {
                    x: x1.resolve(caller_pos[0]).floor() as i32,
                    y: y1.resolve(caller_pos[1]).floor() as i32,
                    z: z1.resolve(caller_pos[2]).floor() as i32,
                };
                let p2 = BlockPos {
                    x: x2.resolve(caller_pos[0]).floor() as i32,
                    y: y2.resolve(caller_pos[1]).floor() as i32,
                    z: z2.resolve(caller_pos[2]).floor() as i32,
                };
                let result = if mode == FillMode::Replace {
                    self.coordinator
                        .runtime_mut()
                        .fill_blocks_by_name(caller_dim, p1, p2, &block)
                        .map_err(|e| format!("{e:?}"))
                } else {
                    self.fill_blocks_with_mode(caller_dim, uuid, p1, p2, &block, mode)
                };
                match result {
                    Ok(count) => {
                        self.coordinator.mark_dirty();
                        self.flush_all_runtime_events();
                        send_reply(
                            self,
                            entity_id,
                            format!("Successfully filled {count} block(s)"),
                        );
                    }
                    Err(err) => {
                        send_reply(self, entity_id, err);
                    }
                }
            }
            ParsedCommand::Experience {
                action,
                target,
                amount,
                unit,
            } => {
                let targets = self.resolve_player_targets(entity_id, Some(&target));
                if targets.is_empty() {
                    send_reply(self, entity_id, "Target player not found".to_owned());
                    return;
                }
                for t_eid in targets {
                    let Some(t_uuid) = self.players.get(&t_eid).map(|p| p.uuid) else {
                        continue;
                    };
                    match action {
                        XpAction::Query => {
                            let (lvl, tot) = self
                                .coordinator
                                .runtime()
                                .players
                                .get(&t_uuid)
                                .map_or((0, 0), |rp| (rp.xp_level, rp.xp_total));
                            send_reply(
                                self,
                                entity_id,
                                format!("Player has {lvl} levels ({tot} experience)"),
                            );
                        }
                        XpAction::Add | XpAction::Set => {
                            let is_levels = unit == XpUnit::Levels;
                            let is_add = action == XpAction::Add;
                            if self
                                .coordinator
                                .runtime_mut()
                                .set_or_add_xp(t_uuid, amount, is_levels, is_add)
                                .is_ok()
                            {
                                self.coordinator.mark_dirty();
                                self.flush_runtime_events_for_player(t_uuid);
                                send_reply(
                                    self,
                                    entity_id,
                                    format!("Updated experience ({amount})"),
                                );
                            }
                        }
                    }
                }
            }
            ParsedCommand::Difficulty { level } => {
                let Some(lvl) = level else {
                    send_reply(
                        self,
                        entity_id,
                        format!("The difficulty is {:?}", self.difficulty),
                    );
                    return;
                };
                let Ok(diff_wire) = DifficultyWire::from_i32(i32::from(lvl)) else {
                    send_reply(self, entity_id, "Invalid difficulty".to_owned());
                    return;
                };
                match self.coordinator.runtime_mut().set_difficulty(lvl) {
                    Ok(_) => {
                        self.coordinator.mark_dirty();
                        self.difficulty = diff_wire;
                        let locked = self.coordinator.runtime().difficulty_locked();
                        if let Ok(frame) =
                            encode_multiplayer_frame(&ClientboundMultiplayer::ChangeDifficulty {
                                difficulty: diff_wire,
                                locked,
                            })
                        {
                            self.push_frame_to_all(frame);
                        }
                        send_reply(
                            self,
                            entity_id,
                            format!("The difficulty has been set to {diff_wire:?}"),
                        );
                    }
                    Err(_) => {
                        send_reply(self, entity_id, "The difficulty is locked".to_owned());
                    }
                }
            }
            ParsedCommand::Say { message } => {
                if let Ok(frame) = encode_system_chat_frame(format!("[{caller_name}] {message}")) {
                    self.push_frame_to_all(frame);
                }
            }
            ParsedCommand::Tell { target, message } => {
                let targets = self.resolve_player_targets(entity_id, Some(&target));
                if targets.is_empty() {
                    send_reply(self, entity_id, "No player was found".to_owned());
                    return;
                }
                for t_eid in targets {
                    let t_name = self
                        .players
                        .get(&t_eid)
                        .map_or_else(String::new, |p| p.name.clone());
                    send_reply(
                        self,
                        t_eid,
                        format!("{caller_name} whispers to you: {message}"),
                    );
                    send_reply(
                        self,
                        entity_id,
                        format!("You whisper to {t_name}: {message}"),
                    );
                }
            }
            ParsedCommand::SpawnPoint { target, x, y, z } => {
                let targets = self.resolve_player_targets(entity_id, target.as_deref());
                if targets.is_empty() {
                    send_reply(self, entity_id, "Target player not found".to_owned());
                    return;
                }
                let bpos = BlockPos {
                    x: x.map_or(caller_pos[0].floor() as i32, |c| {
                        c.resolve(caller_pos[0]).floor() as i32
                    }),
                    y: y.map_or(caller_pos[1].floor() as i32, |c| {
                        c.resolve(caller_pos[1]).floor() as i32
                    }),
                    z: z.map_or(caller_pos[2].floor() as i32, |c| {
                        c.resolve(caller_pos[2]).floor() as i32
                    }),
                };
                for t_eid in targets {
                    if let Some(t_uuid) = self.players.get(&t_eid).map(|p| p.uuid) {
                        let _ = self
                            .coordinator
                            .runtime_mut()
                            .set_player_spawnpoint(t_uuid, caller_dim, bpos, true);
                    }
                }
                send_reply(
                    self,
                    entity_id,
                    format!("Set spawn point to {}, {}, {}", bpos.x, bpos.y, bpos.z),
                );
            }
            ParsedCommand::SetWorldSpawn { x, y, z } => {
                let bpos = BlockPos {
                    x: x.map_or(caller_pos[0].floor() as i32, |c| {
                        c.resolve(caller_pos[0]).floor() as i32
                    }),
                    y: y.map_or(caller_pos[1].floor() as i32, |c| {
                        c.resolve(caller_pos[1]).floor() as i32
                    }),
                    z: z.map_or(caller_pos[2].floor() as i32, |c| {
                        c.resolve(caller_pos[2]).floor() as i32
                    }),
                };
                if !caller_dim.geometry().contains_y(bpos.y)
                    || bpos.x.unsigned_abs() > 29_999_984
                    || bpos.z.unsigned_abs() > 29_999_984
                {
                    send_reply(
                        self,
                        entity_id,
                        "World spawn is outside this dimension".into(),
                    );
                    return;
                }
                self.coordinator
                    .runtime_mut()
                    .set_world_spawn(caller_dim, bpos);
                self.flush_all_runtime_events();
                send_reply(
                    self,
                    entity_id,
                    format!(
                        "Set the world spawn point to {}, {}, {}",
                        bpos.x, bpos.y, bpos.z
                    ),
                );
            }
        }
    }

    fn kill_session_player(&mut self, target_eid: i32) {
        let Some((t_uuid, t_name)) = self
            .players
            .get(&target_eid)
            .map(|p| (p.uuid, p.name.clone()))
        else {
            return;
        };
        let _ = self.coordinator.set_player_health_dead(t_uuid, 0.0);
        if let Some(tp) = self.players.get_mut(&target_eid) {
            tp.health = 0.0;
            tp.dead = true;
            tp.dirty_motion = false;
            tp.mining = None;
            tp.active_use = None;
            tp.open_machine_data.clear();
            tp.open_machine_slots.clear();
            if let Some((cid, _)) = tp.open_container.take()
                && let Ok(cf) = encode_multiplayer_frame(&ClientboundMultiplayer::ContainerClose {
                    container_id: cid,
                })
            {
                tp.push_frame(cf);
            }
            if let Ok(hf) = encode_multiplayer_frame(&ClientboundMultiplayer::SetHealth {
                health: 0.0,
                food: tp.last_food,
                saturation: tp.last_saturation,
            }) {
                tp.push_frame(hf);
            }
        }
        self.pending_intents.retain(|i| i.player_uuid != t_uuid);
        self.coordinator.mark_player_dead(t_uuid);
        self.emit_player_death_packets_and_maybe_respawn(
            target_eid,
            t_uuid,
            format!("{t_name} fell out of the world"),
        );
    }

    fn fill_blocks_with_mode(
        &mut self,
        dim: VanillaDimensionId,
        actor_uuid: [u8; 16],
        p1: BlockPos,
        p2: BlockPos,
        block: &str,
        mode: FillMode,
    ) -> Result<usize, String> {
        let min_x = p1.x.min(p2.x);
        let max_x = p1.x.max(p2.x);
        let min_y = p1.y.min(p2.y);
        let max_y = p1.y.max(p2.y);
        let min_z = p1.z.min(p2.z);
        let max_z = p1.z.max(p2.z);
        let vol = (i64::from(max_x) - i64::from(min_x) + 1)
            .saturating_mul(i64::from(max_y) - i64::from(min_y) + 1)
            .saturating_mul(i64::from(max_z) - i64::from(min_z) + 1);
        let cap = i64::from(
            self.coordinator
                .runtime()
                .rule_i32("max_block_modifications")
                .clamp(1, 32_768),
        );
        if vol > cap {
            return Err(format!("fill volume {vol} exceeds cap {cap}"));
        }
        let geom = dim.geometry();
        if min_y < geom.min_y || max_y >= geom.max_y() {
            return Err("fill outside dimension bounds".to_string());
        }
        let state = ironleaf_integration::world_runtime::parse_block_spec(block)
            .ok_or_else(|| format!("Unknown block '{block}'"))?;
        let mut changes = Vec::new();
        for y in min_y..=max_y {
            for z in min_z..=max_z {
                for x in min_x..=max_x {
                    let bpos = BlockPos { x, y, z };
                    let is_shell = x == min_x
                        || x == max_x
                        || y == min_y
                        || y == max_y
                        || z == min_z
                        || z == max_z;
                    let replacement = match mode {
                        FillMode::Keep
                            if self
                                .current_block_at_in_dim(dim, bpos)
                                .is_some_and(|vs| !vanilla_blocks::is_air(vs)) =>
                        {
                            continue;
                        }
                        FillMode::Outline if !is_shell => continue,
                        FillMode::Hollow if !is_shell => VanillaBlockState::AIR,
                        _ => state,
                    };
                    changes.push((bpos, replacement));
                }
            }
        }
        let runtime = self.coordinator.runtime_mut();
        runtime
            .preflight_batch(dim, changes.iter().copied())
            .map_err(|e| format!("fill refused before editing {e:?}"))?;
        let mut count = 0_usize;
        for (pos, replacement) in changes {
            if mode == FillMode::Destroy {
                runtime
                    .break_block_by_player(actor_uuid, pos)
                    .map_err(|e| e.to_string())?;
            }
            runtime
                .set_block(dim, pos, replacement)
                .map_err(|e| e.to_string())?;
            count += 1;
        }
        Ok(count)
    }

    fn sync_open_machines_and_active_actions(&mut self) {
        let mut machine_updates: Vec<MachineSyncUpdate> = Vec::new();
        let mut mining_updates: Vec<(i32, VanillaDimensionId, BlockPos, u8)> = Vec::new();
        let mut finished_uses: Vec<(i32, [u8; 16], ActiveUseItem)> = Vec::new();

        for (&eid, p) in &mut self.players {
            if let Some((cid, Some(pos))) = p.open_container {
                let kind_opt = self
                    .coordinator
                    .runtime()
                    .players
                    .get(&p.uuid)
                    .and_then(|rp| rp.open_container.as_ref().map(|(_, k, _)| k.clone()));
                if let Some(kind) = kind_opt {
                    let rt = self.coordinator.runtime().dim_runtime(p.dimension);
                    match kind {
                        RuntimeContainerKind::Furnace
                        | RuntimeContainerKind::BlastFurnace
                        | RuntimeContainerKind::Smoker => {
                            if let Some(f) = rt.furnaces.get(&pos) {
                                let cur_data = vec![
                                    (0_i16, f.burn_time as i16),
                                    (1, f.burn_duration as i16),
                                    (2, f.cook_progress as i16),
                                    (3, f.cook_total as i16),
                                ];
                                let cur_slots =
                                    vec![f.input.clone(), f.fuel.clone(), f.output.clone()];
                                let mut frames = Vec::new();
                                for &(prop, val) in &cur_data {
                                    if !p
                                        .open_machine_data
                                        .iter()
                                        .any(|&(op, ov)| op == prop && ov == val)
                                        && let Ok(df) = encode_multiplayer_frame(
                                            &ClientboundMultiplayer::ContainerSetData {
                                                container_id: cid,
                                                property: prop,
                                                value: val,
                                            },
                                        )
                                    {
                                        frames.push(df);
                                    }
                                }
                                let mut next_state_id = p.container_state_id;
                                for (idx, st) in cur_slots.iter().enumerate() {
                                    if p.open_machine_slots.get(idx) != Some(st) {
                                        next_state_id = if next_state_id == i32::MAX {
                                            1
                                        } else {
                                            next_state_id + 1
                                        };
                                        if let Ok(sf) = encode_multiplayer_frame(
                                            &ClientboundMultiplayer::ContainerSetSlot {
                                                container_id: cid,
                                                state_id: next_state_id,
                                                slot: idx as i16,
                                                item: Self::runtime_stack_to_wire(st.as_ref()),
                                            },
                                        ) {
                                            frames.push(sf);
                                        }
                                    }
                                }
                                if !frames.is_empty() {
                                    machine_updates.push(MachineSyncUpdate {
                                        eid,
                                        data: cur_data,
                                        slots: cur_slots,
                                        frames,
                                    });
                                }
                            }
                        }
                        RuntimeContainerKind::BrewingStand => {
                            if let Some(b) = rt.brewing_stands.get(&pos) {
                                let cur_data =
                                    vec![(0_i16, b.brew_time as i16), (1, b.fuel_points as i16)];
                                let mut cur_slots = Vec::with_capacity(5);
                                for bs in &b.bottles {
                                    cur_slots.push(bs.map(|slot| {
                                        let mut st = RuntimeItemStack::new(slot.item, 1);
                                        st.with_potion_id(Some(slot.potion));
                                        st
                                    }));
                                }
                                cur_slots.push(b.reagent.map(|r| RuntimeItemStack::new(r, 1)));
                                cur_slots.push(if b.fuel_points > 0 {
                                    vanilla_items::item_from_name("blaze_powder")
                                        .map(|bp| RuntimeItemStack::new(bp, 1))
                                } else {
                                    None
                                });
                                let mut frames = Vec::new();
                                for &(prop, val) in &cur_data {
                                    if !p
                                        .open_machine_data
                                        .iter()
                                        .any(|&(op, ov)| op == prop && ov == val)
                                        && let Ok(df) = encode_multiplayer_frame(
                                            &ClientboundMultiplayer::ContainerSetData {
                                                container_id: cid,
                                                property: prop,
                                                value: val,
                                            },
                                        )
                                    {
                                        frames.push(df);
                                    }
                                }
                                let mut next_state_id = p.container_state_id;
                                for (idx, st) in cur_slots.iter().enumerate() {
                                    if p.open_machine_slots.get(idx) != Some(st) {
                                        next_state_id = if next_state_id == i32::MAX {
                                            1
                                        } else {
                                            next_state_id + 1
                                        };
                                        if let Ok(sf) = encode_multiplayer_frame(
                                            &ClientboundMultiplayer::ContainerSetSlot {
                                                container_id: cid,
                                                state_id: next_state_id,
                                                slot: idx as i16,
                                                item: Self::runtime_stack_to_wire(st.as_ref()),
                                            },
                                        ) {
                                            frames.push(sf);
                                        }
                                    }
                                }
                                if !frames.is_empty() {
                                    machine_updates.push(MachineSyncUpdate {
                                        eid,
                                        data: cur_data,
                                        slots: cur_slots,
                                        frames,
                                    });
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            if let Some(m) = &mut p.mining
                && let Some(rp) = self.coordinator.runtime().players.get(&p.uuid)
            {
                if p.dead || !m.same_tool(rp) {
                    mining_updates.push((eid, p.dimension, m.pos, 255));
                    p.mining = None;
                } else if let Some(stage) =
                    m.tick(rp, self.world_tick, p.grounded, p.block_head_in_water)
                {
                    mining_updates.push((eid, p.dimension, m.pos, stage));
                }
            }
            if let Some(au) = p.active_use
                && !p.dead
                && matches!(au.kind, ActiveUseKind::Food | ActiveUseKind::Drink)
                && self.world_tick.saturating_sub(au.start_tick) >= u64::from(au.duration_ticks)
            {
                finished_uses.push((eid, p.uuid, au));
            }
        }

        for MachineSyncUpdate {
            eid,
            data: cur_data,
            slots: cur_slots,
            frames,
        } in machine_updates
        {
            if let Some(p) = self.players.get_mut(&eid) {
                p.open_machine_data = cur_data;
                for (i, st) in cur_slots.into_iter().enumerate() {
                    if i < p.open_machine_slots.len() {
                        p.open_machine_slots[i] = st;
                    }
                }
                for f in frames {
                    p.push_frame(f);
                }
            }
        }
        for (eid, dim, pos, stage) in mining_updates {
            self.broadcast_block_destruction_in_dim(dim, eid, pos, stage);
        }
        for (eid, uuid, au) in finished_uses {
            if let Some(p) = self.players.get_mut(&eid) {
                p.active_use = None;
            }
            let dim = self
                .players
                .get(&eid)
                .map_or(VanillaDimensionId::Overworld, |p| p.dimension);
            let mut previous_health = None;
            let mut effects_changed = false;
            let mut consumed_ok = false;
            let mut chorus_cooldown_used = false;
            let mut world_effects = Vec::new();
            let mut cooldown = None;
            if let Some(rp) = self.coordinator.runtime().players.get(&uuid)
                && let Some(stack) = rp.slots.get(au.slot_idx).and_then(|s| s.clone())
                && stack.item == au.item
            {
                consumed_ok = true;
                let before = (rp.health, rp.food, rp.saturation, rp.absorption);
                let java = stack.to_java_stack();
                cooldown = stack.use_cooldown();
                let item_name = vanilla_items::item_name(au.item).unwrap_or("");
                let replacement_item = if item_name == "milk_bucket" {
                    vanilla_items::item_from_name("bucket")
                } else if matches!(item_name, "potion" | "honey_bottle" | "ominous_bottle") {
                    vanilla_items::item_from_name("glass_bottle")
                } else if matches!(
                    item_name,
                    "mushroom_stew" | "rabbit_stew" | "beetroot_soup" | "suspicious_stew"
                ) {
                    vanilla_items::item_from_name("bowl")
                } else {
                    None
                };
                let remainder =
                    match java.component(gameplay_inventory::DATA_COMPONENT_USE_REMAINDER) {
                        Some(gameplay_inventory::ItemDataComponent::UseRemainder(stack)) => {
                            RuntimeItemStack::from_java_stack(stack)
                        }
                        _ if java
                            .removed_components
                            .contains(&gameplay_inventory::DATA_COMPONENT_USE_REMAINDER) =>
                        {
                            None
                        }
                        _ => replacement_item.map(|rep| RuntimeItemStack::new(rep, 1)),
                    };
                // A stacked drink can leave a bottle with no free slot.
                // Prepare the transfer before granting any effects.
                let planned = if !rp.creative
                    && stack.count > 1
                    && let Some(replacement) = &remainder
                {
                    let mut after = rp.clone();
                    if let Some(cur) = &mut after.slots[au.slot_idx] {
                        cur.count -= 1;
                    }
                    if let Some(spill) = after.give_stack(replacement.clone())
                        && self
                            .coordinator
                            .runtime_mut()
                            .spawn_item_stack_entity(dim, after.position, spill)
                            .is_err()
                    {
                        self.send_player_inventory_slot(eid, au.slot_idx);
                        continue;
                    }
                    Some(after.slots)
                } else {
                    None
                };
                let Some(rp) = self.coordinator.runtime_mut().players.get_mut(&uuid) else {
                    continue;
                };
                match au.kind {
                    ActiveUseKind::Food => {
                        if item_name == "chorus_fruit"
                            && java
                                .component(gameplay_inventory::DATA_COMPONENT_CONSUMABLE)
                                .is_none()
                        {
                            chorus_cooldown_used = !java
                                .removed_components
                                .contains(&gameplay_inventory::DATA_COMPONENT_USE_COOLDOWN);
                            world_effects.push(gameplay_inventory::ConsumeEffect::Teleport(
                                gameplay_inventory::TeleportEffect {
                                    diameter: gameplay_inventory::FiniteF32::from(16_u8),
                                    directional_particles: false,
                                },
                            ));
                        }
                        if let Some((nutrition, saturation, _)) = stack.food_properties() {
                            rp.food = rp.food.saturating_add(nutrition).min(20);
                            rp.saturation = (rp.saturation + saturation).min(f32::from(rp.food));
                            if java
                                .component(gameplay_inventory::DATA_COMPONENT_CONSUMABLE)
                                .is_none()
                                && item_name == "golden_apple"
                            {
                                rp.effects
                                    .apply(ironleaf_sim::combat_effects::ActiveEffect::new(
                                        EffectId::REGENERATION,
                                        100,
                                        1,
                                    ));
                                rp.apply_consumed_effect(combat_effects::ActiveEffect::new(
                                    EffectId::ABSORPTION,
                                    2400,
                                    0,
                                ));
                                effects_changed = true;
                            } else if java
                                .component(gameplay_inventory::DATA_COMPONENT_CONSUMABLE)
                                .is_none()
                                && item_name == "enchanted_golden_apple"
                            {
                                rp.effects
                                    .apply(ironleaf_sim::combat_effects::ActiveEffect::new(
                                        EffectId::REGENERATION,
                                        400,
                                        1,
                                    ));
                                rp.effects
                                    .apply(ironleaf_sim::combat_effects::ActiveEffect::new(
                                        EffectId::RESISTANCE,
                                        6000,
                                        0,
                                    ));
                                rp.effects
                                    .apply(ironleaf_sim::combat_effects::ActiveEffect::new(
                                        EffectId::FIRE_RESISTANCE,
                                        6000,
                                        0,
                                    ));
                                rp.apply_consumed_effect(combat_effects::ActiveEffect::new(
                                    EffectId::ABSORPTION,
                                    2400,
                                    3,
                                ));
                                effects_changed = true;
                            }
                        }
                    }
                    ActiveUseKind::Drink => {
                        if item_name == "milk_bucket" {
                            rp.consume_effects(&[gameplay_inventory::ConsumeEffect::Clear(())], 0);
                            effects_changed = true;
                        } else if item_name == "potion"
                            && let Some(pid) = stack.potion_id()
                        {
                            let duration_scale = match java
                                .component(gameplay_inventory::DATA_COMPONENT_POTION_DURATION_SCALE)
                            {
                                Some(
                                    gameplay_inventory::ItemDataComponent::PotionDurationScale(v),
                                ) => v.get(),
                                _ => 1.,
                            };
                            let (heal, dmg) = apply_potion_with_duration_scale(
                                &mut rp.effects,
                                pid,
                                1.,
                                duration_scale,
                                false,
                            );
                            rp.apply_consumed_vitals(heal, dmg);
                            effects_changed = true;
                        } else if item_name == "honey_bottle" {
                            rp.food = rp.food.saturating_add(6).min(20);
                            rp.saturation = (rp.saturation + 1.2).min(f32::from(rp.food));
                            rp.effects.remove(EffectId::POISON);
                            effects_changed = true;
                        }
                    }
                    _ => {}
                }
                if let Some(gameplay_inventory::ItemDataComponent::Consumable(data)) =
                    java.component(gameplay_inventory::DATA_COMPONENT_CONSUMABLE)
                {
                    world_effects.extend(
                        data.effects
                            .iter()
                            .filter(|e| {
                                matches!(
                                    e,
                                    gameplay_inventory::ConsumeEffect::PlaySound(_)
                                        | gameplay_inventory::ConsumeEffect::Teleport(_)
                                )
                            })
                            .cloned(),
                    );
                    effects_changed |=
                        rp.consume_effects(&data.effects, (self.world_tick ^ eid as u64) as i64);
                }
                if let Some(gameplay_inventory::ItemDataComponent::OminousBottleAmplifier(level)) =
                    java.component(gameplay_inventory::DATA_COMPONENT_OMINOUS_BOTTLE_AMPLIFIER)
                {
                    rp.effects.apply(combat_effects::ActiveEffect::new(
                        EffectId::BAD_OMEN,
                        120_000,
                        (*level).min(4) as u8,
                    ));
                    effects_changed = true;
                }
                if let Some(gameplay_inventory::ItemDataComponent::SuspiciousStewEffects(list)) =
                    java.component(gameplay_inventory::DATA_COMPONENT_SUSPICIOUS_STEW_EFFECTS)
                {
                    for e in list {
                        if (e.effect_id as usize) < ironleaf_sim::combat_effects::EFFECT_COUNT {
                            effects_changed |=
                                rp.apply_consumed_effect(combat_effects::ActiveEffect::new(
                                    EffectId(e.effect_id as u8),
                                    e.duration,
                                    0,
                                ));
                        }
                    }
                }
                if before != (rp.health, rp.food, rp.saturation, rp.absorption) {
                    previous_health = Some(before.0);
                }
                if let Some(slots) = planned {
                    rp.slots = slots;
                } else if !rp.creative
                    && let Some(cur) = rp.slots[au.slot_idx].as_mut()
                {
                    if cur.count > 1 {
                        cur.count -= 1;
                    } else {
                        rp.slots[au.slot_idx] = remainder;
                    }
                }
            }
            if consumed_ok {
                self.coordinator.runtime_mut().player_game_event(
                    uuid,
                    if matches!(au.kind, ActiveUseKind::Drink) {
                        "drink"
                    } else {
                        "eat"
                    },
                );
                for effect in world_effects {
                    match effect {
                        gameplay_inventory::ConsumeEffect::PlaySound(sound) => {
                            self.play_component_sound(eid, &sound, 1.)
                        }
                        gameplay_inventory::ConsumeEffect::Teleport(data) => {
                            self.random_consume_teleport(eid, data.diameter.get())
                        }
                        _ => {}
                    }
                }
                self.coordinator.mark_dirty();
                if let Some(health) = previous_health {
                    self.coordinator
                        .runtime_mut()
                        .finish_consumption_vitals(uuid, health);
                    self.coordinator
                        .sync_runtime_player_vitals_to_coordinator(uuid);
                    self.flush_runtime_events_for_player(uuid);
                }
                if let Ok(done_ev) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::EntityEvent {
                        entity_id: eid,
                        event_id: 9,
                    })
                {
                    self.push_frame_to_dim(dim, done_ev);
                }
                if effects_changed {
                    self.coordinator
                        .runtime_mut()
                        .pending_events
                        .push(RuntimeEvent::PlayerEffectsChanged { player_uuid: uuid });
                    self.flush_runtime_events_for_player(uuid);
                }
                if let Some((group, ticks)) = cooldown {
                    let _ = self
                        .coordinator
                        .runtime_mut()
                        .set_item_cooldown(uuid, &group, ticks);
                    self.flush_cooldown_notifications();
                } else if chorus_cooldown_used {
                    let _ = self
                        .coordinator
                        .runtime_mut()
                        .trigger_default_item_cooldown(uuid, au.item);
                    if let Some(p) = self.players.get_mut(&eid) {
                        p.cooldowns.insert("minecraft:chorus_fruit".to_owned(), 20);
                    }
                    self.flush_cooldown_notifications();
                }
                self.send_player_inventory_slot(eid, au.slot_idx);
                self.broadcast_equipment_in_dim(eid);
                self.broadcast_player_shared_flags_if_changed(eid);
            }
        }
    }

    fn sync_runtime_entities_and_player_damage(&mut self) -> Vec<[u8; 16]> {
        let mut resolved = Vec::new();
        let player_keys: Vec<(i32, [u8; 16], VanillaDimensionId, bool)> = self
            .players
            .iter()
            .map(|(&eid, p)| (eid, p.uuid, p.dimension, p.dead))
            .collect();
        for (eid, uuid, dim, session_dead) in player_keys {
            if session_dead {
                continue;
            }
            // Fire, sleeping, effects and spin can change without input.
            self.broadcast_player_shared_flags_if_changed(eid);
            let Some(rp) = self.coordinator.runtime().players.get(&uuid) else {
                continue;
            };
            let rt_player_eid = rp.entity_id;
            let blocked = rp.creative
                || rp.spectator
                || self.players.get(&eid).is_some_and(|p| p.invulnerable);
            let shield = self.coordinator.runtime().is_player_shield_warmed_up(uuid);
            let health = rp.health;
            let Some(ent) = self
                .coordinator
                .runtime_mut()
                .dim_runtime_mut(dim)
                .entities
                .get_mut(rt_player_eid)
            else {
                continue;
            };
            let hit = ent.pending_player_hit.take();
            let velocity = std::mem::replace(&mut ent.vel, [0.0; 3]);
            // Entity physics records raw damage. Resolve it once against the
            // player's actual equipment and effects. Regeneration can also
            // produce a health difference and must never count as a new hit.
            if ent.health != health {
                ent.health = health;
                ent.data.set_health(health);
            }
            let Some((amount, kind)) = hit.filter(|_| !blocked && health > 0.0) else {
                continue;
            };
            if shield
                && matches!(
                    kind,
                    SimDamageKind::Melee | SimDamageKind::Projectile | SimDamageKind::Explosion
                )
            {
                continue;
            }
            let Ok(lost) = self
                .coordinator
                .runtime_mut()
                .apply_player_damage(uuid, amount, kind, None)
            else {
                continue;
            };
            self.coordinator
                .sync_runtime_player_vitals_to_coordinator(uuid);
            // PlayerVitalsChanged drives SetHealth and death handling when
            // events are drained. Do not overwrite it with older shard vitals.
            resolved.push(uuid);
            // A fully absorbed hit still causes knockback and hurt feedback.
            if lost > 0.0 {
                self.streams.entity_hits += 1;
            }
            if self.coordinator.player(&uuid).is_some_and(|p| !p.dead)
                && velocity.iter().any(|v| v.abs() > 1.0e-4)
                && let Ok(kb) = encode_multiplayer_frame(&ClientboundMultiplayer::SetEntityMotion {
                    entity_id: eid,
                    velocity,
                })
                && let Some(p) = self.players.get_mut(&eid)
            {
                p.push_frame(kb);
            }
            self.broadcast_entity_hurt_in_dim(
                dim,
                eid,
                None,
                0.0,
                None,
                match kind {
                    SimDamageKind::Projectile => "minecraft:arrow",
                    SimDamageKind::Explosion => "minecraft:explosion",
                    SimDamageKind::Melee => "minecraft:mob_attack",
                    _ => "minecraft:generic",
                },
            );
        }

        let active_dims: BTreeSet<VanillaDimensionId> =
            self.players.values().map(|p| p.dimension).collect();
        for dim in active_dims {
            let wire = self.wire_player_ids(dim);
            let rt = self.coordinator.runtime();
            let mut live = visibility::live(rt, dim);
            for player in self.players.values_mut().filter(|p| p.dimension == dim) {
                player.sync_entities(rt, &wire, &mut live);
            }
        }
        resolved
    }

    pub(crate) fn step_world_tick(&mut self) -> Result<MultiplayerTickReport, String> {
        let started = Instant::now();
        self.world_tick = self.world_tick.saturating_add(1);
        if self.world_tick.is_multiple_of(5) {
            self.update_maps();
        }
        for p in self.players.values_mut() {
            p.progress.increment(8, 1, 1); // custom play time in ticks
            p.cooldowns.retain(|_, rem| {
                *rem = rem.saturating_sub(1);
                *rem > 0
            });
        }
        let raw_intents = std::mem::take(&mut self.pending_intents);
        let intents = self.filter_valid_tick_intents(raw_intents);
        let vitals_keys: Vec<PlayerVitalsSample> = self
            .players
            .iter()
            .filter(|(_, p)| !p.dead)
            .map(|(&eid, p)| PlayerVitalsSample {
                eid,
                uuid: p.uuid,
                dim: p.dimension,
                pos: p.position,
                prev_in_water: p.block_head_in_water,
            })
            .collect();
        let mut vitals_intents = Vec::with_capacity(vitals_keys.len());
        for PlayerVitalsSample {
            eid,
            uuid,
            dim,
            pos,
            prev_in_water,
        } in vitals_keys
        {
            let eye_h = self.player_eye_height(eid);
            let now_in_water = self.player_head_in_water_with_eye(dim, pos, eye_h);
            let override_water = if now_in_water {
                Some(true)
            } else if prev_in_water {
                Some(false)
            } else {
                None
            };
            if let Some(p) = self.players.get_mut(&eid) {
                p.block_head_in_water = now_in_water;
            }
            vitals_intents.push(crate::multiplayer_host::PlayerVitalsIntent {
                player_uuid: uuid,
                head_in_water: override_water,
                exhaustion_delta: 0.0,
            });
        }
        let simulation = Instant::now();
        let report = self
            .coordinator
            .step_tick_with_vitals(&intents, &vitals_intents)
            .map_err(|e| format!("{e:?}"))?;
        let syncing = Instant::now();
        #[cfg(test)]
        let mut stage = syncing;
        let runtime = self.coordinator.runtime();
        for p in self.players.values_mut() {
            if let Some(rider) = runtime.players.get(&p.uuid)
                && runtime
                    .dim_runtime(rider.dimension)
                    .entities
                    .get(rider.entity_id)
                    .is_some_and(|e| e.riding_entity_id.is_some())
            {
                p.position = rider.position;
            }
        }
        let mut handled_runtime_uuids: Vec<[u8; 16]> = Vec::new();
        for ev in &report.vitals_events {
            if ev.dead
                && let Some(p) = self.players.get_mut(&ev.entity_id)
            {
                p.dead = true;
            }
        }
        for event in &report.combat_events {
            if let CombatEvent::Death {
                victim_uuid,
                victim_entity_id,
                ..
            } = event
            {
                if let Some(p) = self.players.get_mut(victim_entity_id) {
                    p.dead = true;
                }
                handled_runtime_uuids.push(*victim_uuid);
            }
        }
        handled_runtime_uuids.extend(self.players.values().filter_map(|p| {
            (!p.dead
                && self
                    .coordinator
                    .runtime()
                    .players
                    .get(&p.uuid)
                    .is_some_and(|rp| rp.health <= 0.0))
            .then_some(p.uuid)
        }));
        self.flush_all_runtime_events();

        for event in report.combat_events.iter().cloned() {
            self.emit_combat_event(event);
        }
        self.sync_open_machines_and_active_actions();
        #[cfg(test)]
        {
            self.streams.timing.sync_parts[0] += stage.elapsed();
            stage = Instant::now();
        }
        handled_runtime_uuids.extend(self.sync_runtime_entities_and_player_damage());
        #[cfg(test)]
        {
            self.streams.timing.sync_parts[1] += stage.elapsed();
            stage = Instant::now();
        }
        self.streams.mob_sounds += self.mob_audio.tick(
            self.coordinator.runtime(),
            &mut self.players,
            self.world_tick,
        );
        #[cfg(test)]
        {
            self.streams.timing.sync_parts[2] += stage.elapsed();
            stage = Instant::now();
        }
        let invalid_container_uuids = self.coordinator.runtime_mut().validate_open_containers();
        for inv_uuid in invalid_container_uuids {
            if let Some(&eid) = self.uuid_to_entity.get(&inv_uuid)
                && let Some(p) = self.players.get_mut(&eid)
                && let Some((cid, _)) = p.open_container.take()
            {
                p.open_machine_data.clear();
                p.open_machine_slots.clear();
                if let Ok(cf) = encode_multiplayer_frame(&ClientboundMultiplayer::ContainerClose {
                    container_id: cid,
                }) {
                    p.push_frame(cf);
                }
            }
        }
        self.flush_cooldown_notifications();
        self.flush_all_runtime_events();

        for ev in &report.vitals_events {
            if !ev.dead
                && (handled_runtime_uuids.contains(&ev.player_uuid)
                    || self.players.get(&ev.entity_id).is_some_and(|p| p.dead))
            {
                continue;
            }
            let mut death_name = None;
            if let Some(player) = self.players.get_mut(&ev.entity_id) {
                let health_or_food_changed = (ev.health - player.health).abs() > 1.0e-6
                    || ev.food != player.last_food
                    || (ev.saturation - player.last_saturation).abs() > 1.0e-6
                    || ev.dead != player.dead;
                player.health = ev.health;
                player.dead = ev.dead;
                if ev.dead {
                    player.dirty_motion = false;
                    player.mining = None;
                    player.active_use = None;
                    player.open_machine_data.clear();
                    player.open_machine_slots.clear();
                    death_name = Some(player.name.clone());
                    if let Some((cid, _)) = player.open_container.take()
                        && let Ok(cf) =
                            encode_multiplayer_frame(&ClientboundMultiplayer::ContainerClose {
                                container_id: cid,
                            })
                    {
                        player.push_frame(cf);
                    }
                }
                if health_or_food_changed
                    && let Ok(hf) = encode_multiplayer_frame(&ClientboundMultiplayer::SetHealth {
                        health: ev.health,
                        food: ev.food,
                        saturation: ev.saturation,
                    })
                {
                    player.last_food = ev.food;
                    player.last_saturation = ev.saturation;
                    player.push_frame(hf);
                }
                if ev.air_ticks != player.last_air_ticks {
                    player.last_air_ticks = ev.air_ticks;
                    if let Ok(air_frame) =
                        encode_player_air_supply_frame(ev.entity_id, ev.air_ticks)
                    {
                        player.push_frame(air_frame);
                    }
                }
            }
            if ev.dead {
                self.pending_intents
                    .retain(|intent| intent.player_uuid != ev.player_uuid);
                self.coordinator.mark_player_dead(ev.player_uuid);
                let state_id = self
                    .players
                    .get_mut(&ev.entity_id)
                    .map_or(1, PlayerSessionState::bump_container_state_id);
                if let Ok(inv_f) =
                    self.encode_player_inventory_content_frame(ev.player_uuid, state_id)
                    && let Some(p) = self.players.get_mut(&ev.entity_id)
                {
                    p.push_frame(inv_f);
                }
                self.broadcast_equipment_in_dim(ev.entity_id);
                self.flush_runtime_events_for_player(ev.player_uuid);
            }
            if matches!(ev.cause, VitalsCause::Drowning | VitalsCause::Starvation) {
                let source_type_id = match ev.cause {
                    VitalsCause::Drowning => self.damage_type_wire_id("minecraft:drown", 9),
                    VitalsCause::Starvation => self.damage_type_wire_id("minecraft:starve", 10),
                    _ => self.damage_type_wire_id("minecraft:generic", 15),
                };
                if let Some(vdim) = self.players.get(&ev.entity_id).map(|p| p.dimension)
                    && let (Ok(hurt_frame), Ok(dmg_frame)) = (
                        encode_multiplayer_frame(&ClientboundMultiplayer::HurtAnimation {
                            entity_id: ev.entity_id,
                            yaw: 0.0,
                        }),
                        encode_multiplayer_frame(&ClientboundMultiplayer::DamageEvent {
                            entity_id: ev.entity_id,
                            source_type_id,
                            source_cause_id: None,
                            source_direct_id: None,
                            source_position: None,
                        }),
                    )
                {
                    self.push_frame_to_dim(vdim, hurt_frame);
                    self.push_frame_to_dim(vdim, dmg_frame);
                    if matches!(ev.cause, VitalsCause::Drowning)
                        && let Ok(drown_ev) =
                            encode_multiplayer_frame(&ClientboundMultiplayer::EntityEvent {
                                entity_id: ev.entity_id,
                                event_id: 67,
                            })
                    {
                        self.push_frame_to_dim(vdim, drown_ev);
                    }
                }
            }
            if ev.dead
                && let Some(victim_name) = death_name
            {
                let msg = match ev.cause {
                    VitalsCause::Drowning => format!("{victim_name} drowned"),
                    VitalsCause::Starvation => format!("{victim_name} starved to death"),
                    _ => format!("{victim_name} died"),
                };
                self.emit_player_death_packets_and_maybe_respawn(ev.entity_id, ev.player_uuid, msg);
            }
        }

        #[cfg(test)]
        {
            self.streams.timing.sync_parts[3] += stage.elapsed();
            stage = Instant::now();
        }
        for player in self.players.values_mut() {
            if let Some(rp) = self.coordinator.runtime().players.get(&player.uuid) {
                player.sync_absorption(rp.absorption, false);
            }
        }
        let updates = frame_pool::motion_groups(&self.players, self.streaming_radius);
        #[cfg(test)]
        {
            self.streams.timing.sync_parts[4] += stage.elapsed();
            stage = Instant::now();
        }
        updates.deliver(&mut self.players);

        #[cfg(test)]
        {
            self.streams.timing.sync_parts[5] += stage.elapsed();
        }
        // Broadcast SetTime every 20 ticks (1s), enforce 15s KeepAlive timeout, and send KeepAlive every 200 ticks (10s).
        if self.world_tick.is_multiple_of(TIME_SYNC_INTERVAL_TICKS)
            && let Ok(time_frame) = self.encode_set_time_frame()
        {
            for player in self.players.values_mut() {
                player.push_frame(time_frame.clone());
            }
        }
        let timed_out_eids: Vec<i32> = self
            .players
            .iter()
            .filter_map(|(&eid, p)| {
                (!p.pending_disconnect
                    && p.last_keepalive_id.is_some()
                    && p.last_keepalive_sent_at
                        .is_some_and(|sent| sent.elapsed() >= KEEPALIVE_TIMEOUT_DURATION))
                .then_some(eid)
            })
            .collect();
        for eid in timed_out_eids {
            self.disconnect_player(eid, "Timed out");
        }
        if self.world_tick.is_multiple_of(KEEPALIVE_INTERVAL_TICKS) {
            let ka_id = self.world_tick as i64;
            if let Ok(ka_frame) = encode_play_frame(0x2d, &ka_id.to_be_bytes()) {
                let now = Instant::now();
                for player in self.players.values_mut() {
                    if !player.pending_disconnect && player.last_keepalive_id.is_none() {
                        if let Ok(frame) = encode_multiplayer_frame(&ClientboundMultiplayer::Ping {
                            id: ka_id as i32,
                        }) {
                            player.pending_ping = Some(ka_id as i32);
                            player.push_frame(frame);
                        }
                        player.last_keepalive_id = Some(ka_id);
                        player.last_keepalive_sent_at = Some(now);
                        player.push_frame(ka_frame.clone());
                    }
                }
            }
        }

        self.streams.observe_tick(started, Instant::now());
        self.streams.timing.record(
            simulation.duration_since(started),
            syncing.duration_since(simulation),
            syncing.elapsed(),
        );
        Ok(report)
    }

    /// Filter out stale intents for disconnected, dead, or same-tick fatally falling players
    /// so `step_tick` never fails with `CombatRefusal::PlayerDead`.
    fn filter_valid_tick_intents(&self, intents: Vec<PlayerTickIntent>) -> Vec<PlayerTickIntent> {
        let mut state_by_uuid: BTreeMap<[u8; 16], (bool, f32, f64, Option<f64>)> = BTreeMap::new();
        let mut filtered = Vec::with_capacity(intents.len());
        for intent in intents {
            let entry = state_by_uuid.entry(intent.player_uuid).or_insert_with(|| {
                self.coordinator
                    .player(&intent.player_uuid)
                    .map_or((true, 0.0, 0.0, None), |p| {
                        (p.dead, p.health, p.position[1], p.fall_start_y)
                    })
            });
            if entry.0 {
                continue;
            }
            let prev_y = entry.2;
            if let Some(pos) = intent.move_to {
                entry.2 = pos[1];
            }
            let curr_y = entry.2;
            if let Some(is_grounded) = intent.grounded {
                if !is_grounded {
                    entry.3 = Some(match entry.3 {
                        Some(peak) => peak.max(prev_y.max(curr_y)),
                        None => prev_y.max(curr_y),
                    });
                } else if let Some(peak_y) = entry.3.take() {
                    let drop_dist = peak_y - curr_y;
                    if drop_dist > 3.0 {
                        let dmg = (drop_dist - 3.0).floor() as f32;
                        if dmg > 0.0 {
                            entry.1 = (entry.1 - dmg).max(0.0);
                            if entry.1 <= 0.0 {
                                entry.0 = true;
                            }
                        }
                    }
                }
            }
            if entry.0 && intent.action.is_some() {
                // Keep the fatal landing movement, drop any block action bundled on the fatal step.
                let mut move_only = intent;
                move_only.action = None;
                filtered.push(move_only);
            } else {
                filtered.push(intent);
            }
        }
        filtered
    }

    #[inline(never)]
    fn handle_runtime_dimension_changed_event(
        &mut self,
        player_uuid: [u8; 16],
        from: VanillaDimensionId,
        to: VanillaDimensionId,
        pos: [f64; 3],
        yaw: f32,
        pitch: f32,
    ) {
        let Some(&eid) = self.uuid_to_entity.get(&player_uuid) else {
            return;
        };
        if from != to {
            self.advance_player(eid, progress::TRAVEL);
        }
        self.pending_intents
            .retain(|intent| intent.player_uuid != player_uuid);
        let Some(dim_wire_id) = vanilla_dimension_type_wire_id(to.as_str()) else {
            return;
        };
        let current_mode = self.players.get(&eid).map_or(0, |p| p.game_mode as u8);
        let respawn = ClientboundMultiplayer::Respawn(RespawnInfo::overworld_from_spawn(
            CommonSpawnInfo {
                dimension_type: dim_wire_id,
                dimension_key: to.as_str(),
                seed: self.world_seed,
                current_mode,
                previous_mode: None,
                debug: false,
                flat: false,
                last_death: None,
                portal_cooldown: 300,
                sea_level: dimension_sea_level(to),
            },
            DATA_KEPT_ALL,
        ));
        let center = ChunkPos {
            x: (pos[0].floor() as i32).div_euclid(16),
            z: (pos[2].floor() as i32).div_euclid(16),
        };
        // The travel operation has loaded the target block, but a distant
        // destination can still be missing all eight lighting neighbors.
        // Only use the synchronous encoder when the whole halo is ready.
        // On a scheduling failure the normal stream retries and reports it.
        let chunk_frame = match self
            .coordinator
            .runtime_mut()
            .prepare_streamed_chunk(to, center)
        {
            Ok(true) => self.stage_chunk_frame_in_dim(to, center).ok(),
            _ => None,
        };
        let teleport_id = self
            .players
            .get(&eid)
            .map_or(1, PlayerSessionState::next_teleport_id);
        let pos_frame = encode_play_cb(
            &ClientboundPlay::Position(PositionCorrection {
                teleport_id,
                position_bits: [pos[0].to_bits(), pos[1].to_bits(), pos[2].to_bits()],
                delta_bits: [0; 3],
                rotation_bits: [yaw.to_bits(), pitch.to_bits()],
                flags: 0,
            }),
            play_limits(),
        )
        .ok()
        .and_then(|p| encode_play_frame(0x49, &p).ok());
        let cache_frame = encode_candidate_state(
            center.x,
            center.z,
            BootstrapStateLimits {
                maximum_payload_bytes: 16,
            },
        )
        .ok()
        .and_then(|st| encode_play_frame(0x60, st.cache.as_bytes()).ok());
        let batch_start = encode_play_frame(0x0c, &[]).ok();
        let batch_finish =
            encode_multiplayer_frame(&ClientboundMultiplayer::ChunkBatchFinished { batch_size: 1 })
                .ok();
        let game_event_chunks = encode_multiplayer_frame(&ClientboundMultiplayer::GameEvent {
            event_id: 13,
            param: 0.0,
        })
        .ok();
        let radius = self.streaming_radius;
        let mut outer = Vec::new();
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let cp = ChunkPos {
                    x: center.x + dx,
                    z: center.z + dz,
                };
                if cp != center {
                    outer.push(cp);
                }
            }
        }
        sort_chunks_for_streaming(&mut outer, center);

        let mut old_ids: Vec<i32> = self
            .players
            .get(&eid)
            .map(|p| p.view.ids().collect())
            .unwrap_or_default();
        self.prepare_player_snapshots(to, eid);
        let mut dest_entity_frames = Vec::new();
        for (&other_id, other) in &self.players {
            if other_id == eid {
                continue;
            }
            if other.dimension == to {
                if let Ok(spawn) = self.player_spawn(other) {
                    dest_entity_frames.extend(spawn.frames);
                    if let Some(frame) = self.player_attribute_frame(other.entity_id, other.uuid) {
                        dest_entity_frames.push(frame);
                    }
                }
                if let Ok(eq) = encode_multiplayer_frame(&self.equipment_packet_for(other)) {
                    dest_entity_frames.push(eq);
                }
            } else if other.dimension == from {
                old_ids.push(other_id);
            }
        }
        let remove_old_frame = if old_ids.is_empty() {
            None
        } else {
            encode_multiplayer_frame(&ClientboundMultiplayer::RemoveEntities(old_ids)).ok()
        };
        let boss = &self.coordinator.runtime().dragon_fight.boss_event;
        let next_boss_visible = to == VanillaDimensionId::End && boss.visible;
        let boss_was_visible = self
            .players
            .get(&eid)
            .is_some_and(|p| p.dragon_boss_bar_visible);
        let boss_frame = match (boss_was_visible, next_boss_visible) {
            (false, true) => encode_multiplayer_frame(&ClientboundMultiplayer::BossEvent {
                uuid: boss.uuid,
                operation: BossEventOperation::Add {
                    name: NbtTextComponent::Plain("Ender Dragon".to_owned()),
                    progress: boss.progress.clamp(0.0, 1.0),
                    color: 5,
                    overlay: 0,
                    darken_screen: boss.darken_screen,
                    play_music: boss.play_music,
                    create_world_fog: boss.create_world_fog,
                },
            })
            .ok(),
            (true, false) => encode_multiplayer_frame(&ClientboundMultiplayer::BossEvent {
                uuid: boss.uuid,
                operation: BossEventOperation::Remove,
            })
            .ok(),
            _ => None,
        };
        let state_id = self
            .players
            .get_mut(&eid)
            .map_or(1, PlayerSessionState::bump_container_state_id);
        let inv_frame = self
            .encode_player_inventory_content_frame(player_uuid, state_id)
            .ok();

        if let Some(player) = self.players.get_mut(&eid) {
            player.dimension = to;
            player.movement = Default::default();
            player.view = Default::default();
            player.position = pos;
            player.last_broadcast_pos = pos;
            player.yaw = yaw;
            player.pitch = pitch;
            player.center_chunk = center;
            player.set_pending_teleport(teleport_id, pos);
            player.fall_flying = false;
            player.open_container = None;
            player.open_machine_data.clear();
            player.open_machine_slots.clear();
            player.mining = None;
            player.active_use = None;
            player.dragon_boss_bar_visible = next_boss_visible;
            player.sent_chunks.clear();
            player.pending_chunks.clear();
            // A batch left over from the previous world must not block the
            // new center. A warm center starts its own batch below.
            player.chunk_flow = streaming::ChunkFlow::default();
            if chunk_frame.is_none() {
                player.pending_chunks.push_back(center);
            }
            player.pending_chunks.extend(outer);
            if let Ok(rf) = encode_multiplayer_frame(&respawn) {
                player.push_frame(rf);
            }
            if let Some(ge) = game_event_chunks {
                player.push_frame(ge);
            }
            if let Some(pf) = pos_frame {
                player.push_frame(pf);
            }
            if let Some(cf) = cache_frame {
                player.push_frame(cf);
            }
            if let Some(inf) = inv_frame {
                player.push_frame(inf);
            }
            if let Some(cf) = chunk_frame {
                if let Some(bs) = batch_start {
                    player.push_frame(bs);
                }
                player.sent_chunks.insert(center);
                player.push_frame(cf);
                if let Some(bf) = batch_finish {
                    player.push_frame(bf);
                    player.chunk_flow = streaming::ChunkFlow::initial();
                }
            }
            if let Some(rem) = remove_old_frame {
                player.push_frame(rem);
            }
            if let Some(bf) = boss_frame {
                player.push_frame(bf);
            }
            for df in dest_entity_frames {
                player.push_frame(df);
            }
        }
        self.refresh_entities_for(eid);
        self.refresh_chunk_priorities(to);
        if from != to {
            self.refresh_chunk_priorities(from);
            if let Ok(rem) =
                encode_multiplayer_frame(&ClientboundMultiplayer::RemoveEntities(vec![eid]))
            {
                self.push_frame_to_dim(from, rem);
            }
            self.broadcast_player_arrival(eid);
            self.emit_player_attributes(eid);
        }
    }

    fn flush_runtime_events_for_player(&mut self, _uuid: [u8; 16]) {
        self.flush_all_runtime_events();
    }

    // Cart commands have no player identity. Only dispatch world actions with
    // an explicit cart origin and a loaded destination. Never impersonate a rider.
    fn run_command_cart(&mut self, dim: VanillaDimensionId, id: i32) {
        let rt = self.coordinator.runtime();
        if !rt.rule_bool("command_blocks_work") {
            return;
        }
        let shard = &rt.dim_runtime(dim).entities;
        let Some((raw, _track)) = shard.cart_command(id) else {
            return;
        };
        let Some(cart) = shard.get(id).filter(|e| !e.removed) else {
            return;
        };
        let origin = cart.pos;
        let loaded = |pos: [f64; 3]| {
            pos.iter().all(|v| v.is_finite() && v.abs() <= 29_999_984.0)
                && (-64.0..320.0).contains(&pos[1])
                && rt.dimensions.dimension(dim).store().is_loaded(ChunkPos {
                    x: (pos[0].floor() as i32).div_euclid(16),
                    z: (pos[2].floor() as i32).div_euclid(16),
                })
        };
        match parse_command(raw) {
            Ok(ParsedCommand::Say { message }) => {
                if let Ok(frame) = encode_system_chat_frame(format!("[@] {message}")) {
                    self.push_frame_to_all(frame);
                }
            }
            Ok(ParsedCommand::Summon { entity, x, y, z }) => {
                let pos = [
                    x.map_or(origin[0], |c| c.resolve(origin[0])),
                    y.map_or(origin[1], |c| c.resolve(origin[1])),
                    z.map_or(origin[2], |c| c.resolve(origin[2])),
                ];
                if loaded(pos)
                    && entity.trim_start_matches("minecraft:") != "player"
                    && self
                        .coordinator
                        .runtime_mut()
                        .summon_entity_by_name(dim, &entity, pos)
                        .is_ok()
                {
                    self.coordinator.mark_dirty();
                }
            }
            Ok(ParsedCommand::SetBlock {
                x,
                y,
                z,
                block,
                mode,
            }) if mode != SetBlockMode::Destroy => {
                let pos = [
                    x.resolve(origin[0]),
                    y.resolve(origin[1]),
                    z.resolve(origin[2]),
                ];
                if !loaded(pos) {
                    return;
                }
                let [x, y, z] = pos.map(|v| v.floor() as i32);
                let at = BlockPos { x, y, z };
                if (mode != SetBlockMode::Keep
                    || rt.get_block(dim, at).is_ok_and(vanilla_blocks::is_air))
                    && self
                        .coordinator
                        .runtime_mut()
                        .set_block_by_name(dim, at, &block)
                        .is_ok()
                {
                    self.coordinator.mark_dirty();
                }
            }
            _ => {}
        }
    }

    fn flush_all_runtime_events(&mut self) {
        let events = self.coordinator.runtime_mut().drain_events();
        let mut dirty_light_chunks: BTreeSet<(VanillaDimensionId, ChunkPos)> = BTreeSet::new();
        let mut vitals = BTreeSet::new();
        for ev in events {
            match ev {
                RuntimeEvent::BlockChanged {
                    dimension,
                    pos,
                    new_state,
                    affected_light_chunks,
                } => {
                    if self.players.values().any(|p| p.dimension == dimension)
                        && let Ok(packed_position) = packed_position::pack(pos.x, pos.y, pos.z)
                        && let Ok(update_frame) =
                            encode_gameplay_frame(&ClientboundGameplay::BlockUpdate {
                                packed_position,
                                state_id: new_state.0 as i32,
                            })
                    {
                        for player in self.players.values_mut() {
                            if player.dimension == dimension {
                                player.push_frame(update_frame.clone());
                            }
                        }
                    }
                    for adj_chunk in affected_light_chunks {
                        dirty_light_chunks.insert((dimension, adj_chunk));
                    }
                }
                RuntimeEvent::BlockEntityChanged {
                    dimension,
                    pos,
                    be_type,
                    nbt_payload,
                } => {
                    if let Ok(f) =
                        encode_multiplayer_frame(&ClientboundMultiplayer::BlockEntityData {
                            pos: [pos.x, pos.y, pos.z],
                            block_entity_type: i32::from(be_type),
                            nbt: nbt_payload,
                        })
                    {
                        for player in self.players.values_mut() {
                            if player.dimension == dimension {
                                player.push_frame(f.clone());
                            }
                        }
                    }
                }
                RuntimeEvent::BlockEvent {
                    dimension,
                    pos,
                    event_id,
                    param,
                } => {
                    let block_id = self
                        .coordinator
                        .runtime()
                        .get_block(dimension, pos)
                        .ok()
                        .and_then(vanilla_blocks::state_to_block)
                        .map_or(0, |b| i32::from(b.0));
                    if let Ok(f) = encode_multiplayer_frame(&ClientboundMultiplayer::BlockEvent {
                        pos: [pos.x, pos.y, pos.z],
                        action_id: event_id,
                        action_param: param,
                        block_id,
                    }) {
                        for player in self.players.values_mut() {
                            if player.dimension == dimension {
                                player.push_frame(f.clone());
                            }
                        }
                    }
                }
                RuntimeEvent::Explosion {
                    dimension,
                    pos,
                    power,
                    broken_blocks,
                } => {
                    let radius_limit = f64::from(power) * 2.0;
                    let block_count = i32::try_from(broken_blocks.len()).unwrap_or(0);
                    let block_particles = if broken_blocks.is_empty() {
                        Vec::new()
                    } else {
                        vec![ExplosionParticleEntry {
                            particle: ParticleData::Simple(0),
                            scaling: 1.0,
                            speed: 0.2,
                            weight: 1,
                        }]
                    };
                    let player_ids: Vec<i32> = self
                        .players
                        .iter()
                        .filter(|(_, p)| p.dimension == dimension)
                        .map(|(&eid, _)| eid)
                        .collect();
                    for eid in player_ids {
                        let kb = self.players.get(&eid).and_then(|p| {
                            let dx = p.position[0] - pos[0];
                            let dy = (p.position[1] + 1.0) - pos[1];
                            let dz = p.position[2] - pos[2];
                            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                            if dist <= radius_limit && radius_limit > 1.0e-4 {
                                let norm = dist.max(1.0e-4);
                                let strength = (1.0 - dist / radius_limit).max(0.0);
                                Some([
                                    (dx / norm) * strength,
                                    (dy / norm) * strength + 0.1 * strength,
                                    (dz / norm) * strength,
                                ])
                            } else {
                                None
                            }
                        });
                        if let Ok(f) = encode_multiplayer_frame(&ClientboundMultiplayer::Explode {
                            center: pos,
                            radius: power,
                            block_count,
                            player_knockback: kb,
                            explosion_particle: ParticleData::Simple(0),
                            explosion_sound: SoundHolder::Direct {
                                location: "minecraft:entity.generic.explode".to_owned(),
                                fixed_range: Some(16.0),
                            },
                            block_particles: block_particles.clone(),
                            play_sound: true,
                        }) && let Some(player) = self.players.get_mut(&eid)
                        {
                            player.push_frame(f);
                        }
                    }
                }
                RuntimeEvent::Sound {
                    dimension,
                    pos,
                    sound_id,
                    volume,
                    pitch,
                } => {
                    if let Ok(f) = encode_multiplayer_frame(&ClientboundMultiplayer::Sound {
                        sound: SoundHolder::Reference(i32::from(sound_id)),
                        source: SoundSource::Blocks,
                        x_scaled_8: (pos[0] * 8.0).round() as i32,
                        y_scaled_8: (pos[1] * 8.0).round() as i32,
                        z_scaled_8: (pos[2] * 8.0).round() as i32,
                        volume,
                        pitch,
                        seed: self.world_seed,
                    }) {
                        for player in self.players.values_mut() {
                            if player.dimension == dimension {
                                player.push_frame(f.clone());
                            }
                        }
                    }
                }
                RuntimeEvent::LevelEvent {
                    dimension,
                    pos,
                    event_id,
                    data,
                } => {
                    if let Ok(f) = encode_multiplayer_frame(&ClientboundMultiplayer::LevelEvent {
                        event_id: event_id as i32,
                        pos: [pos.x, pos.y, pos.z],
                        data,
                        global_event: false,
                    }) {
                        for player in self.players.values_mut() {
                            if player.dimension == dimension {
                                player.push_frame(f.clone());
                            }
                        }
                    }
                }
                RuntimeEvent::EntityEvent {
                    dimension,
                    entity_id,
                    status,
                } => {
                    if status == 3 {
                        let tick = self.coordinator.runtime().world_tick;
                        let event = ClientboundMultiplayer::EntityEvent {
                            entity_id,
                            event_id: 3,
                        };
                        if let Ok(frame) = encode_multiplayer_frame(&event) {
                            for p in self
                                .players
                                .values_mut()
                                .filter(|p| p.dimension == dimension)
                            {
                                p.begin_death(entity_id, tick, &frame);
                            }
                        }
                        continue;
                    }
                    let wire_eid = self
                        .coordinator
                        .runtime()
                        .players
                        .values()
                        .find(|rp| rp.entity_id == entity_id)
                        .and_then(|rp| self.uuid_to_entity.get(&rp.uuid))
                        .copied()
                        .unwrap_or(entity_id);
                    if let Ok(f) = encode_multiplayer_frame(&ClientboundMultiplayer::EntityEvent {
                        entity_id: wire_eid,
                        event_id: status as i8,
                    }) {
                        let is_player = self.players.contains_key(&wire_eid);
                        for player in self.players.values_mut() {
                            if player.dimension != dimension {
                                continue;
                            }
                            if is_player {
                                player.push_frame(f.clone());
                            } else if player.view.knows(wire_eid) {
                                player.push_entity_frame(&f);
                            }
                        }
                    }
                }
                RuntimeEvent::PassengersChanged {
                    dimension,
                    vehicle_id,
                    passengers,
                } => self.send_riders(dimension, vehicle_id, &passengers),
                RuntimeEvent::ItemPickedUp {
                    dimension,
                    player_uuid,
                    item_entity_id,
                    collector_entity_id,
                    count,
                } => {
                    let collector_id = self
                        .uuid_to_entity
                        .get(&player_uuid)
                        .copied()
                        .unwrap_or(collector_entity_id);
                    if let Ok(f) =
                        encode_multiplayer_frame(&ClientboundMultiplayer::TakeItemEntity {
                            item_entity_id,
                            collector_id,
                            amount: i32::from(count),
                        })
                    {
                        for player in self
                            .players
                            .values_mut()
                            .filter(|p| p.dimension == dimension && p.view.knows(item_entity_id))
                        {
                            player.push_entity_frame(&f);
                        }
                    }
                    if let Some(&eid) = self.uuid_to_entity.get(&player_uuid) {
                        let state_id = self
                            .players
                            .get_mut(&eid)
                            .map_or(1, PlayerSessionState::bump_container_state_id);
                        if let Ok(inv_f) =
                            self.encode_player_inventory_content_frame(player_uuid, state_id)
                            && let Some(p) = self.players.get_mut(&eid)
                        {
                            p.push_frame(inv_f);
                        }
                        self.broadcast_equipment_in_dim(eid);
                    }
                }
                RuntimeEvent::CommandMinecartActivated {
                    dimension,
                    entity_id,
                    ..
                } => self.run_command_cart(dimension, entity_id),
                RuntimeEvent::PearlTeleport { player_uuid, pos } => {
                    if let Some((&eid, p)) =
                        self.players.iter().find(|(_, p)| p.uuid == player_uuid)
                    {
                        self.teleport_player_to(
                            eid,
                            p.dimension,
                            pos[0],
                            pos[1],
                            pos[2],
                            p.yaw,
                            p.pitch,
                        );
                    }
                }
                RuntimeEvent::PlayerExperienceChanged { player_uuid } => {
                    if let Some(&eid) = self.uuid_to_entity.get(&player_uuid)
                        && let Some(rp) = self.coordinator.runtime().players.get(&player_uuid)
                        && let Ok(f) =
                            encode_multiplayer_frame(&ClientboundMultiplayer::SetExperience {
                                progress: rp.xp_progress,
                                level: rp.xp_level as i32,
                                total_experience: rp.xp_total as i32,
                            })
                        && let Some(p) = self.players.get_mut(&eid)
                    {
                        p.push_frame(f);
                    }
                }
                RuntimeEvent::PlayerEffectsChanged { player_uuid } => {
                    if let Some(&eid) = self.uuid_to_entity.get(&player_uuid)
                        && let Some(rp) = self.coordinator.runtime().players.get(&player_uuid)
                    {
                        let next_ids: BTreeSet<i32> = rp
                            .effects
                            .as_slice()
                            .iter()
                            .map(|eff| i32::from(eff.id.0))
                            .collect();
                        let expired_ids: Vec<i32> = self
                            .players
                            .get(&eid)
                            .map(|p| p.active_effects.difference(&next_ids).copied().collect())
                            .unwrap_or_default();
                        let mut frames: Vec<Vec<u8>> = expired_ids
                            .into_iter()
                            .filter_map(|effect_id| {
                                encode_multiplayer_frame(&ClientboundMultiplayer::RemoveMobEffect {
                                    entity_id: eid,
                                    effect_id,
                                })
                                .ok()
                            })
                            .collect();
                        for eff in rp.effects.as_slice() {
                            let flags = u8::from(eff.ambient)
                                | (u8::from(eff.show_particles) << 1)
                                | (u8::from(eff.show_icon) << 2);
                            if let Ok(uf) =
                                encode_multiplayer_frame(&ClientboundMultiplayer::UpdateMobEffect {
                                    entity_id: eid,
                                    effect_id: i32::from(eff.id.0),
                                    amplifier: i32::from(eff.amplifier),
                                    duration_ticks: eff.duration,
                                    flags,
                                })
                            {
                                frames.push(uf);
                            }
                        }
                        if let Some(p) = self.players.get_mut(&eid) {
                            p.active_effects = next_ids;
                            for f in frames {
                                p.push_frame(f);
                            }
                            p.sync_absorption(rp.absorption, rp.effects.has(EffectId::ABSORPTION));
                        }
                        self.emit_player_attributes(eid);
                    }
                }
                RuntimeEvent::PlayerImpulse {
                    player_uuid,
                    velocity,
                } => {
                    if let Some(&entity_id) = self.uuid_to_entity.get(&player_uuid)
                        && let Some(p) = self.players.get_mut(&entity_id)
                        && let Ok(frame) =
                            encode_multiplayer_frame(&ClientboundMultiplayer::SetEntityMotion {
                                entity_id,
                                velocity,
                            })
                    {
                        p.push_frame(frame);
                    }
                }
                RuntimeEvent::PlayerInventoryChanged { player_uuid } => {
                    if let Some(&eid) = self.uuid_to_entity.get(&player_uuid) {
                        let state_id = self
                            .players
                            .get_mut(&eid)
                            .map_or(1, PlayerSessionState::bump_container_state_id);
                        if let Ok(inv_f) =
                            self.encode_player_inventory_content_frame(player_uuid, state_id)
                            && let Some(p) = self.players.get_mut(&eid)
                        {
                            p.push_frame(inv_f);
                        }
                        self.broadcast_equipment_in_dim(eid);
                        self.emit_player_attributes(eid);
                    }
                }
                RuntimeEvent::ContainerOpened {
                    player_uuid,
                    container_id,
                    kind,
                    pos,
                } => {
                    if let Some(&eid) = self.uuid_to_entity.get(&player_uuid)
                        && self.players.get(&eid).is_some_and(|p| {
                            p.open_container.map(|(cid, _)| cid) != Some(i32::from(container_id))
                        })
                        && let Some(menu_type) = kind.menu_type_id()
                        && let Some(player) = self.players.get_mut(&eid)
                    {
                        player.open_container = Some((i32::from(container_id), pos));
                        if let Ok(of) =
                            encode_multiplayer_frame(&ClientboundMultiplayer::OpenScreen {
                                container_id: i32::from(container_id),
                                menu_type,
                                title: NbtTextComponent::Plain(kind.default_title().to_owned()),
                            })
                        {
                            player.push_frame(of);
                        }
                        if let Some(slots) = self.coordinator.runtime().open_cart_slots(player_uuid)
                        {
                            player.open_machine_slots = slots;
                            self.resync_container_state(eid, player_uuid, i32::from(container_id));
                        }
                    }
                }
                RuntimeEvent::MerchantOpened {
                    player_uuid,
                    container_id,
                    villager_entity_id,
                    offers,
                    villager_level,
                    villager_xp,
                    show_progress,
                    can_restock,
                } => {
                    if let Some(&eid) = self.uuid_to_entity.get(&player_uuid) {
                        let wire_cid = i32::from(container_id);
                        let menu_type = RuntimeContainerKind::Merchant { villager_entity_id }
                            .menu_type_id()
                            .unwrap_or(19);
                        let wire_offers: Vec<MerchantOfferWire> =
                            offers.iter().map(villager_offer_to_wire).collect();
                        let state_id = self
                            .players
                            .get_mut(&eid)
                            .map_or(1, PlayerSessionState::bump_container_state_id);
                        let mut empty_items: Vec<Option<SlotItemStack>> = vec![None; 39];
                        let mut stored_slots: Vec<Option<RuntimeItemStack>> = vec![None; 39];
                        if let Some(rp) = self.coordinator.runtime().players.get(&player_uuid) {
                            for (menu_idx, slot_opt) in rp.slots[9..36]
                                .iter()
                                .chain(rp.slots[0..9].iter())
                                .enumerate()
                            {
                                stored_slots[3 + menu_idx] = slot_opt.clone();
                                empty_items[3 + menu_idx] =
                                    Self::runtime_stack_to_wire(slot_opt.as_ref());
                            }
                        }
                        if let Some(p) = self.players.get_mut(&eid)
                            && !p.dead
                        {
                            p.open_container = Some((wire_cid, None));
                            p.open_machine_data.clear();
                            p.open_machine_slots = stored_slots;
                            if let Ok(of) =
                                encode_multiplayer_frame(&ClientboundMultiplayer::OpenScreen {
                                    container_id: wire_cid,
                                    menu_type,
                                    title: NbtTextComponent::Plain("Villager".to_owned()),
                                })
                            {
                                p.push_frame(of);
                            }
                            if let Ok(cf) = encode_multiplayer_frame(
                                &ClientboundMultiplayer::ContainerSetContent {
                                    container_id: wire_cid,
                                    state_id,
                                    items: empty_items,
                                    carried: None,
                                },
                            ) {
                                p.push_frame(cf);
                            }
                            if let Ok(mf) =
                                encode_multiplayer_frame(&ClientboundMultiplayer::MerchantOffers {
                                    container_id: wire_cid,
                                    offers: wire_offers,
                                    villager_level: i32::from(villager_level),
                                    villager_xp,
                                    show_progress,
                                    can_restock,
                                })
                            {
                                p.push_frame(mf);
                            }
                        }
                    }
                }
                RuntimeEvent::ContainerClosed {
                    player_uuid,
                    container_id,
                } => {
                    if let Some(&eid) = self.uuid_to_entity.get(&player_uuid)
                        && let Some(p) = self.players.get_mut(&eid)
                        && p.open_container.map(|(cid, _)| cid) == Some(i32::from(container_id))
                    {
                        p.open_container = None;
                        p.open_machine_data.clear();
                        p.open_machine_slots.clear();
                        if let Ok(cf) =
                            encode_multiplayer_frame(&ClientboundMultiplayer::ContainerClose {
                                container_id: i32::from(container_id),
                            })
                        {
                            p.push_frame(cf);
                        }
                    }
                }
                RuntimeEvent::DefaultSpawnChanged { dimension, pos } => {
                    self.coordinator.mark_dirty();
                    if let Ok(f) =
                        encode_multiplayer_frame(&ClientboundMultiplayer::SetDefaultSpawnPosition {
                            dimension_key: dimension.as_str().to_owned(),
                            pos: [pos.x, pos.y, pos.z],
                            yaw: 0.0,
                            pitch: 0.0,
                        })
                    {
                        self.push_frame_to_all(f);
                    }
                }
                RuntimeEvent::DragonBossBarUpdated => {
                    let boss = &self.coordinator.runtime().dragon_fight.boss_event;
                    let boss_uuid = boss.uuid;
                    let boss_visible = boss.visible;
                    let boss_progress = boss.progress.clamp(0.0, 1.0);
                    let add_frame = encode_multiplayer_frame(&ClientboundMultiplayer::BossEvent {
                        uuid: boss_uuid,
                        operation: BossEventOperation::Add {
                            name: NbtTextComponent::Plain("Ender Dragon".to_owned()),
                            progress: boss_progress,
                            color: 5,
                            overlay: 0,
                            darken_screen: boss.darken_screen,
                            play_music: boss.play_music,
                            create_world_fog: boss.create_world_fog,
                        },
                    })
                    .ok();
                    let update_frame =
                        encode_multiplayer_frame(&ClientboundMultiplayer::BossEvent {
                            uuid: boss_uuid,
                            operation: BossEventOperation::UpdateProgress(boss_progress),
                        })
                        .ok();
                    let remove_frame =
                        encode_multiplayer_frame(&ClientboundMultiplayer::BossEvent {
                            uuid: boss_uuid,
                            operation: BossEventOperation::Remove,
                        })
                        .ok();
                    for player in self.players.values_mut() {
                        let should_see =
                            boss_visible && player.dimension == VanillaDimensionId::End;
                        match (player.dragon_boss_bar_visible, should_see) {
                            (false, true) => {
                                if let Some(ref f) = add_frame {
                                    player.push_frame(f.clone());
                                }
                                player.dragon_boss_bar_visible = true;
                            }
                            (true, true) => {
                                if let Some(ref f) = update_frame {
                                    player.push_frame(f.clone());
                                }
                            }
                            (true, false) => {
                                if let Some(ref f) = remove_frame {
                                    player.push_frame(f.clone());
                                }
                                player.dragon_boss_bar_visible = false;
                            }
                            (false, false) => {}
                        }
                    }
                }
                RuntimeEvent::PlayerDimensionChanged {
                    player_uuid,
                    from,
                    to,
                    pos,
                    yaw,
                    pitch,
                } => {
                    self.handle_runtime_dimension_changed_event(
                        player_uuid,
                        from,
                        to,
                        pos,
                        yaw,
                        pitch,
                    );
                }
                RuntimeEvent::WeatherChanged {
                    raining,
                    thundering: _,
                    rain_level,
                    thunder_level,
                } => {
                    if raining != self.prev_raining_broadcast {
                        self.prev_raining_broadcast = raining;
                        if let Ok(f) =
                            encode_multiplayer_frame(&ClientboundMultiplayer::GameEvent {
                                event_id: if raining { 1 } else { 2 },
                                param: 0.0,
                            })
                        {
                            self.push_frame_to_dim(VanillaDimensionId::Overworld, f);
                        }
                    }
                    if let Ok(rf) = encode_multiplayer_frame(&ClientboundMultiplayer::GameEvent {
                        event_id: 7,
                        param: rain_level,
                    }) {
                        self.push_frame_to_dim(VanillaDimensionId::Overworld, rf);
                    }
                    if let Ok(tf) = encode_multiplayer_frame(&ClientboundMultiplayer::GameEvent {
                        event_id: 8,
                        param: thunder_level,
                    }) {
                        self.push_frame_to_dim(VanillaDimensionId::Overworld, tf);
                    }
                }
                RuntimeEvent::EntitySpawned {
                    dimension,
                    entity_id,
                } => self.announce_entity(dimension, entity_id),
                RuntimeEvent::EntityRemoved {
                    dimension,
                    entity_id,
                } => {
                    for player in self
                        .players
                        .values_mut()
                        .filter(|p| p.dimension == dimension && p.view.knows(entity_id))
                    {
                        if !player.view.dying(entity_id) {
                            player.forget_entities(vec![entity_id]);
                        }
                    }
                }
                RuntimeEvent::EntityMetadataUpdated {
                    dimension,
                    entity_id,
                    encoded_metadata,
                } => {
                    if let Some(f) = encode_raw_entity_data_frame(entity_id, &encoded_metadata) {
                        for player in self
                            .players
                            .values_mut()
                            .filter(|p| p.dimension == dimension)
                        {
                            player.entity_metadata(entity_id, &f);
                        }
                    }
                }
                RuntimeEvent::PlayerVitalsChanged { player_uuid } => {
                    if let Some(&eid) = self.uuid_to_entity.get(&player_uuid)
                        && vitals.insert(player_uuid)
                        && let Some(rp) = self.coordinator.runtime().players.get(&player_uuid)
                    {
                        // Several events can refer to the same current snapshot.
                        // In a tick that both heals and hits, wait for the hit
                        // to resolve before sending that snapshot. Retain the
                        // heal even if a shield later absorbs all the damage.
                        if rp.health > 0.0
                            && self
                                .players
                                .get(&eid)
                                .is_some_and(|p| !p.dead && p.dimension == rp.dimension)
                            && self
                                .coordinator
                                .runtime()
                                .dim_runtime(rp.dimension)
                                .entities
                                .get(rp.entity_id)
                                .is_some_and(|e| e.pending_player_hit.is_some())
                        {
                            self.coordinator
                                .runtime_mut()
                                .pending_events
                                .push(RuntimeEvent::PlayerVitalsChanged { player_uuid });
                            continue;
                        }
                        let (health, food, sat, air) =
                            (rp.health, i32::from(rp.food), rp.saturation, rp.air_ticks);
                        let became_dead =
                            health <= 0.0 && self.players.get(&eid).is_some_and(|p| !p.dead);
                        if let Some(p) = self.players.get_mut(&eid) {
                            // Combat can already have projected these exact
                            // vitals before the runtime event is drained.
                            let repeated_vitals = p.dead == (health <= 0.)
                                && p.health == health
                                && p.last_food == food
                                && p.last_saturation == sat;
                            p.health = health;
                            p.last_food = food;
                            p.last_saturation = sat;
                            if became_dead {
                                p.dead = true;
                                p.dirty_motion = false;
                                p.mining = None;
                                p.active_use = None;
                                p.open_machine_data.clear();
                                p.open_machine_slots.clear();
                                if let Some((cid, _)) = p.open_container.take()
                                    && let Ok(cf) = encode_multiplayer_frame(
                                        &ClientboundMultiplayer::ContainerClose {
                                            container_id: cid,
                                        },
                                    )
                                {
                                    p.push_frame(cf);
                                }
                            }
                            if !repeated_vitals
                                && let Ok(hf) =
                                    encode_multiplayer_frame(&ClientboundMultiplayer::SetHealth {
                                        health,
                                        food,
                                        saturation: sat,
                                    })
                            {
                                p.push_frame(hf);
                            }
                            if air != p.last_air_ticks
                                && let Ok(af) = encode_player_air_supply_frame(eid, air)
                            {
                                p.last_air_ticks = air;
                                p.push_frame(af);
                            }
                        }
                        if became_dead {
                            self.pending_intents
                                .retain(|intent| intent.player_uuid != player_uuid);
                            let _ = self.coordinator.set_player_health_dead(player_uuid, 0.0);
                            self.coordinator.mark_player_dead(player_uuid);
                            let pname = self
                                .players
                                .get(&eid)
                                .map_or_else(|| "Player".to_owned(), |p| p.name.clone());
                            self.emit_player_death_packets_and_maybe_respawn(
                                eid,
                                player_uuid,
                                format!("{pname} died"),
                            );
                        }
                    }
                }
            }
        }
        for (dim, adj_chunk) in dirty_light_chunks {
            if self
                .players
                .values()
                .any(|p| p.dimension == dim && p.sent_chunks.contains(&adj_chunk))
                && let Some(lf) = self.build_chunk_light_update_frame_in_dim(dim, adj_chunk)
            {
                for player in self.players.values_mut() {
                    if player.dimension == dim && player.sent_chunks.contains(&adj_chunk) {
                        player.push_frame(lf.clone());
                    }
                }
            }
        }
    }

    fn cached_update_recipes_frame() -> Option<Vec<u8>> {
        static CACHE: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();
        CACHE
            .get_or_init(|| encode_multiplayer_frame(&Self::build_update_recipes_packet()).ok())
            .clone()
    }

    fn build_update_recipes_packet() -> ClientboundMultiplayer {
        let mut smelting = Vec::new();
        let mut blasting = Vec::new();
        let mut smoking = Vec::new();
        let mut campfire = Vec::new();
        for rec in COOKING_RECIPES.iter() {
            let target = match rec.kind {
                CookingKind::Smelting => &mut smelting,
                CookingKind::Blasting => &mut blasting,
                CookingKind::Smoking => &mut smoking,
                CookingKind::Campfire => &mut campfire,
            };
            if target.len() >= 1024 {
                continue;
            }
            for raw_id in 1..=MAX_VANILLA_ITEM_ID {
                let vid = VanillaItemId(raw_id);
                if rec.ingredient.matches(vid) {
                    let id_i32 = raw_id as i32;
                    if !target.contains(&id_i32) && target.len() < 1024 {
                        target.push(id_i32);
                    }
                }
            }
        }
        let mut stonecutter = Vec::with_capacity(STONECUTTING_RECIPES.len().min(200));
        for rec in STONECUTTING_RECIPES.iter().take(200) {
            let mut inputs = Vec::new();
            for raw_id in 1..=MAX_VANILLA_ITEM_ID {
                if rec.ingredient.matches(VanillaItemId(raw_id)) {
                    inputs.push(raw_id as i32);
                    if inputs.len() >= 16 {
                        break;
                    }
                }
            }
            if !inputs.is_empty() {
                stonecutter.push((
                    HolderSetWire::Direct(inputs),
                    SlotDisplayWire::Item(i32::from(rec.result_item)),
                ));
            }
        }
        ClientboundMultiplayer::UpdateRecipes {
            item_sets: vec![
                ("minecraft:furnace_input".to_owned(), smelting),
                ("minecraft:blast_furnace_input".to_owned(), blasting),
                ("minecraft:smoker_input".to_owned(), smoking),
                ("minecraft:campfire_input".to_owned(), campfire),
            ],
            stonecutter_recipes: stonecutter,
        }
    }
}

/// A staged chunk needs its full 3×3 light neighborhood. Keep the first
/// 7×7 around the player in nearest-first order, then walk each successive
/// three-chunk band clockwise. Adjacent requests can reuse their neighbors
/// instead of crossing the view between every pair of equal distances.
fn sort_chunks_for_streaming(chunks: &mut [ChunkPos], center: ChunkPos) {
    chunks.sort_unstable_by_key(|pos| {
        let x = i64::from(pos.x) - i64::from(center.x);
        let z = i64::from(pos.z) - i64::from(center.z);
        let r = x.abs().max(z.abs());
        if r <= 3 {
            return (0, x * x + z * z, x, z);
        }
        let (side, along) = if z == -r {
            (0, x)
        } else if x == r {
            (1, z)
        } else if z == r {
            (2, -x)
        } else {
            (3, -z)
        };
        ((r - 1) / 3, side, along, r)
    });
}

#[cfg(feature = "railway-playtest")]
mod runtime_server {
    use super::frame_pool::{Batch, SEGMENT};
    use super::*;
    use crate::{
        handshake_pump::{HandshakePump, Progress as HandshakeProgress},
        launch::LaunchError,
        railway_playtest::{RailwayError, RailwayOutcome},
        railway_status::InitialKind,
        session_lifecycle::SessionPersistence,
    };
    use ironleaf_attempt_budget_candidate::Cancellation;
    use ironleaf_auth_admission_candidate::{
        AdmissionError, BoundedSessionOwner, HelloStep, ListenerSessionOwner, PendingSocketLogin,
    };
    use ironleaf_cipher_cutover_candidate::SessionPlan;
    use ironleaf_java::{
        configuration_exchange::ExchangePhase,
        login::{self, ClientboundLogin, LoginLimits, ServerboundLogin},
    };
    use ironleaf_native_offline_candidate::{KeyMode, NativeLoginFactory};
    use ironleaf_wire::frame::{decode_compressed, encode_uncompressed};
    use std::{
        cell::RefCell,
        io::ErrorKind,
        net::{TcpListener, TcpStream},
        rc::Rc,
        time::Instant,
    };

    const MAX_INBOUND_ACCUM: usize = 256 * 1024;
    const AUTH_WINDOW: Duration = Duration::from_secs(10);
    const CONFIG_WINDOW: Duration = Duration::from_secs(30);
    const ACCEPT_POLL_IDLE: Duration = Duration::from_millis(5);
    const IO_POLL_BURST: Duration = Duration::from_millis(1);
    const IO_POLL_IDLE: Duration = Duration::from_millis(5);

    struct PlayerLeaseGuard {
        entity_id: i32,
        world: Rc<RefCell<MultiplayerWorld>>,
        retired: bool,
    }

    impl PlayerLeaseGuard {
        fn new(entity_id: i32, world: Rc<RefCell<MultiplayerWorld>>) -> Self {
            Self {
                entity_id,
                world,
                retired: false,
            }
        }

        fn retire(&mut self) {
            if !self.retired {
                self.retired = true;
                self.world.borrow_mut().remove_player(self.entity_id);
            }
        }
    }

    impl Drop for PlayerLeaseGuard {
        fn drop(&mut self) {
            self.retire();
        }
    }

    fn login_frame_limits() -> FrameLimits {
        FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 5,
        }
    }

    fn login_limits() -> LoginLimits {
        LoginLimits {
            maximum_payload_bytes: 4000,
            maximum_array_bytes: 4000,
            maximum_rest_bytes: 4000,
        }
    }

    #[test]
    fn movement_batches_preserve_frame_order_and_large_packets() -> Result<(), String> {
        let mut queue = PlayQueue::default();
        for entity_id in 1..=512 {
            queue.push_back(encode_multiplayer_frame(
                &ClientboundMultiplayer::MoveEntityPos {
                    entity_id,
                    delta: [100, 0, 0],
                    on_ground: true,
                },
            )?);
        }
        let expected: Vec<u8> = queue.iter().flatten().copied().collect();
        let large = vec![42; SEGMENT + 1];
        queue.push_back(large.clone());
        queue.push_back(vec![1, 2]);
        let mut received = Vec::new();
        let mut pool = frame_pool::FramePool::default();
        let mut batches = 0;
        while received.len() < expected.len() {
            let bytes = pool.take_batch(&mut queue).ok_or("missing batch")?;
            assert!(bytes.len() <= SEGMENT);
            received.extend(bytes);
            batches += 1;
        }
        assert!(batches <= 2);
        assert_eq!(received, expected);
        assert_eq!(pool.take_batch(&mut queue), Some(large));
        assert_eq!(pool.take_batch(&mut queue), Some(vec![1, 2]));
        assert_eq!(pool.take_batch(&mut queue), None);
        Ok(())
    }

    struct OutboundPump {
        active_slice: Batch,
        offset: usize,
    }

    impl OutboundPump {
        fn new() -> Self {
            Self {
                active_slice: Batch::Owned(Vec::new()),
                offset: 0,
            }
        }

        fn enqueue_raw(&mut self, bytes: &[u8]) {
            // A disconnect can follow a partially staged shared chunk.
            // Preserve its remaining plaintext before appending the reason.
            let mut pending = self.active_slice[self.offset..].to_vec();
            pending.extend_from_slice(bytes);
            self.active_slice = Batch::Owned(pending);
            self.offset = 0;
        }

        fn is_drained(&self) -> bool {
            self.offset >= self.active_slice.len()
        }

        /// Drain ciphertext and stage new <=4096B plaintext slices when ready.
        /// Returns `Ok(true)` if any socket write or stage progress happened.
        fn poll_flush(
            &mut self,
            session: &mut BoundedSessionOwner<'_>,
            mut next_queued: impl FnMut() -> Option<Batch>,
        ) -> Result<bool, AdmissionError> {
            let start = Instant::now();
            let mut staged = 0;
            let mut progressed = false;
            loop {
                if !session.cipher_output()?.is_empty() {
                    match session.write_cipher(SEGMENT)? {
                        Some(_) => {
                            progressed = true;
                            continue;
                        }
                        None => return Ok(progressed),
                    }
                }
                // Yield only between drained segments. Keep the exact
                // plaintext offset, even inside a large chunk frame.
                if staged >= 64 * 1024 || (progressed && start.elapsed() >= SOCKET_SLICE) {
                    return Ok(true);
                }
                if self.offset >= self.active_slice.len() {
                    if let Some(frame) = next_queued() {
                        self.active_slice = frame;
                        self.offset = 0;
                    } else {
                        self.active_slice = Batch::Owned(Vec::new());
                        self.offset = 0;
                        return Ok(progressed);
                    }
                }
                let end = (self.offset + SEGMENT).min(self.active_slice.len());
                session.stage_output(&self.active_slice[self.offset..end])?;
                staged += end - self.offset;
                self.offset = end;
                progressed = true;
            }
        }
    }

    #[test]
    fn disconnect_preserves_unstaged_chunk_bytes() {
        let mut pump = OutboundPump::new();
        pump.active_slice = Batch::Chunk(vec![1, 2, 3, 4].into());
        pump.offset = 2;
        pump.enqueue_raw(&[5, 6]);
        assert_eq!(pump.offset, 0);
        assert_eq!(&pump.active_slice[..], &[3, 4, 5, 6]);
    }

    fn read_more_plaintext(
        session: &mut BoundedSessionOwner<'_>,
        inbound: &mut Vec<u8>,
    ) -> Result<bool, AdmissionError> {
        let mut progressed = false;
        let mut tmp = [0u8; SEGMENT];
        while let Some(n) = session.read_plaintext(&mut tmp)? {
            if inbound.len().saturating_add(n) > MAX_INBOUND_ACCUM {
                return Err(AdmissionError::Input);
            }
            inbound.extend_from_slice(&tmp[..n]);
            progressed = true;
            if inbound.len() >= 128 * 1024 {
                break;
            }
        }
        Ok(progressed)
    }

    fn encode_login_disconnect_uncompressed(reason: &str) -> Result<Vec<u8>, AdmissionError> {
        let packet = ClientboundLogin::Disconnect { reason };
        let payload = login::encode_clientbound(&packet, login_limits())
            .map_err(|_| AdmissionError::Input)?;
        encode_uncompressed(packet.id(), &payload, login_frame_limits())
            .map_err(|_| AdmissionError::Input)
    }

    async fn flush_disconnect(
        pump: &mut OutboundPump,
        session: &mut BoundedSessionOwner<'_>,
        frame: &[u8],
    ) {
        pump.enqueue_raw(frame);
        for _ in 0..10 {
            let _ = pump.poll_flush(session, || None);
            let drained =
                pump.is_drained() && session.cipher_output().is_ok_and(|out| out.is_empty());
            if drained {
                break;
            }
            tokio::time::sleep(IO_POLL_IDLE).await;
        }
    }

    fn encode_compression_and_finished(
        session: &BoundedSessionOwner<'_>,
        uuid: [u8; 16],
    ) -> Result<Vec<u8>, AdmissionError> {
        let threshold_i32 =
            i32::try_from(COMPRESSION_THRESHOLD).map_err(|_| AdmissionError::Input)?;
        let set_comp = ClientboundLogin::Compression {
            threshold: threshold_i32,
        };
        let comp_payload = login::encode_clientbound(&set_comp, login_limits())
            .map_err(|_| AdmissionError::Input)?;
        let mut out = encode_uncompressed(set_comp.id(), &comp_payload, login_frame_limits())
            .map_err(|_| AdmissionError::Input)?;

        let name = session.name()?;
        let raw_props = session.properties()?;
        let mut borrowed = [login::Property {
            name: "",
            value: "",
            signature: None,
        }; 16];
        if raw_props.len() > borrowed.len() {
            return Err(AdmissionError::Input);
        }
        for (slot, prop) in borrowed.iter_mut().zip(raw_props) {
            *slot = login::Property {
                name: prop.name(),
                value: prop.value(),
                signature: prop.signature(),
            };
        }
        let finished = ClientboundLogin::Finished {
            profile_id: uuid,
            name,
            properties: login::Properties::from_slice(&borrowed[..raw_props.len()])
                .map_err(|_| AdmissionError::Input)?,
            session_id: session.session_nonce()?,
        };
        let finished_payload = login::encode_clientbound(&finished, login_limits())
            .map_err(|_| AdmissionError::Input)?;
        let finished_frame = encode_compressed(
            finished.id(),
            &finished_payload,
            COMPRESSION_THRESHOLD,
            login_frame_limits(),
        )
        .map_err(|_| AdmissionError::Input)?;
        out.extend_from_slice(&finished_frame);
        Ok(out)
    }

    async fn exchange_keys(
        stream: TcpStream,
        factory: &NativeLoginFactory,
        auth_deadline: Instant,
        whole_deadline: Instant,
    ) -> Result<ironleaf_auth_admission_candidate::ConnectionAdmissionOwner, &'static str> {
        let login = factory
            .mint_login(SessionPolicy::Multiplayer)
            .map_err(|_| "native login key minting failed")?;
        let plan = SessionPlan::multiplayer(auth_deadline, whole_deadline)
            .map_err(|_| "multiplayer cipher plan rejected")?;
        let listener_session = ListenerSessionOwner::new();
        let stop = Cancellation::new();
        let mut pending =
            PendingSocketLogin::new_with_plan(stream, login, plan, stop, &listener_session)
                .map_err(|_| "pending socket login refused")?;

        loop {
            if Instant::now() >= auth_deadline {
                return Err("login hello deadline expired");
            }
            match pending.poll_hello() {
                Ok(HelloStep::Parsed) => break,
                Ok(HelloStep::Pending) => tokio::time::sleep(IO_POLL_BURST).await,
                Err(_) => return Err("login hello malformed or closed"),
            }
        }

        let mut owner = pending
            .into_auth()
            .map_err(|_| "login auth transition failed")?;
        let mut handshake_pump = HandshakePump::new(auth_deadline);
        loop {
            let step = handshake_pump.poll(Instant::now(), false, || {
                let io_step = owner
                    .poll_io()
                    .map_err(|_| LaunchError::Runtime("retained handshake rejected"))?;
                Ok(if io_step.closed {
                    HandshakeProgress::Closed
                } else if io_step.cipher_ready {
                    HandshakeProgress::Ready
                } else {
                    HandshakeProgress::Pending
                })
            });
            match step {
                Ok(HandshakeProgress::Ready) => break,
                Ok(HandshakeProgress::Pending) => {
                    tokio::time::sleep(
                        IO_POLL_IDLE.min(auth_deadline.saturating_duration_since(Instant::now())),
                    )
                    .await;
                }
                Ok(HandshakeProgress::Closed) => {
                    owner.transport_fault();
                    return Err("encryption handshake closed before cipher readiness");
                }
                Err(_) => {
                    owner.transport_fault();
                    return Err("encryption handshake failed or expired");
                }
            }
        }
        Ok(owner)
    }

    async fn finish_login(
        session: &mut BoundedSessionOwner<'_>,
        uuid: [u8; 16],
        pump: &mut OutboundPump,
    ) -> Result<Vec<u8>, &'static str> {
        let transfer_frames = encode_compression_and_finished(session, uuid)
            .map_err(|_| "login transfer framing failed")?;
        pump.enqueue_raw(&transfer_frames);

        // Drain SetCompression + LoginFinished and wait for LoginAcknowledged (0x03).
        let mut inbound = Vec::new();
        let ack_deadline = Instant::now() + CONFIG_WINDOW;
        loop {
            if Instant::now() >= ack_deadline {
                return Err("login acknowledged timeout");
            }
            let wrote = pump
                .poll_flush(session, || None)
                .map_err(|_| "login transfer write failed")?;
            let read = read_more_plaintext(session, &mut inbound)
                .map_err(|_| "login acknowledged read failed")?;

            if pump.is_drained()
                && session
                    .cipher_output()
                    .map_err(|_| "cipher output check failed")?
                    .is_empty()
                && !inbound.is_empty()
                && let Some(frame) =
                    decode_compressed(&inbound, COMPRESSION_THRESHOLD, login_frame_limits())
                        .map_err(|_| "login acknowledged decode failed")?
            {
                let consumed = frame.consumed;
                let packet = login::decode_serverbound(frame.id, &frame.payload, login_limits())
                    .map_err(|_| "login acknowledged packet invalid")?;
                if !matches!(packet, ServerboundLogin::Acknowledged) {
                    return Err("unexpected login packet while awaiting Acknowledged");
                }
                inbound.drain(..consumed);
                break;
            }
            if !wrote && !read {
                tokio::time::sleep(IO_POLL_BURST).await;
            }
        }

        // Retain any coalesced configuration bytes on the original connection.
        Ok(inbound)
    }

    /// One real online-mode login, with no world, save, or Play admission.
    #[test]
    #[ignore = "requires a signed-in Java 26.3 client and live Minecraft services"]
    fn live_mojang_login() -> Result<(), &'static str> {
        let factory = NativeLoginFactory::new(KeyMode::LegacyLogin1024)
            .map_err(|_| "native factory failed")?;
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|_| "loopback bind failed")?;
        listener
            .set_nonblocking(true)
            .map_err(|_| "listener setup failed")?;
        let address = listener.local_addr().map_err(|_| "missing local address")?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| "runtime setup failed")?;
        runtime.block_on(async {
            eprintln!("Use Direct Connection to join {address} within 120 seconds.");
            let deadline = Instant::now() + Duration::from_secs(120);
            let stream = loop {
                if Instant::now() >= deadline {
                    return Err("no client connected");
                }
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {
                        tokio::time::sleep(Duration::from_millis(25)).await
                    }
                    Err(_) => return Err("accept failed"),
                }
            };
            drop(listener);
            let start = Instant::now();
            let auth = start + AUTH_WINDOW;
            if !matches!(
                crate::railway_playtest::initial_kind(&stream, auth).await,
                Ok(InitialKind::Login)
            ) {
                return Err("expected a protocol 777 direct login");
            }
            let mut owner =
                exchange_keys(stream, &factory, auth, start + Duration::from_secs(60)).await?;
            let mut session = owner
                .obtain_bounded_session()
                .await
                .map_err(|_| "online verification failed")?;
            let uuid = session.uuid().map_err(|_| "missing verified UUID")?;
            finish_login(&mut session, uuid, &mut OutboundPump::new()).await?;
            let identity = session
                .session_identity()
                .map_err(|_| "lost session identity")?;
            let receipt = session
                .close_checked()
                .map_err(|_| "session close failed")?;
            assert!(receipt.matches(&identity));
            Ok(())
        })
    }

    async fn drive_connection(
        stream: TcpStream,
        config: Rc<RailwayConfig>,
        factory: Rc<NativeLoginFactory>,
        world: Rc<RefCell<MultiplayerWorld>>,
    ) {
        if let Err(err) = handle_connection(stream, config, factory, world).await {
            eprintln!("Original Ironleaf multiplayer connection closed with error: {err}");
        }
    }

    async fn handle_connection(
        stream: TcpStream,
        config: Rc<RailwayConfig>,
        factory: Rc<NativeLoginFactory>,
        world: Rc<RefCell<MultiplayerWorld>>,
    ) -> Result<(), &'static str> {
        let _ = stream.set_nodelay(true);
        let started = Instant::now();
        let auth_deadline = started + AUTH_WINDOW;
        let whole_deadline = config.connection_deadline(started);

        match crate::railway_playtest::initial_kind(&stream, auth_deadline).await {
            Ok(InitialKind::Status) => {
                crate::railway_playtest::serve_status(
                    stream,
                    started + crate::railway_status::STATUS_LIMIT,
                )
                .await
                .map_err(|_| "status request failed")?;
                return Ok(());
            }
            Ok(InitialKind::Login) => {
                println!("Original Ironleaf multiplayer connection classified: login.");
            }
            Err(_) => return Err("initial handshake classification failed"),
        }

        let mut owner = exchange_keys(stream, &factory, auth_deadline, whole_deadline).await?;
        // drive_connection logs this fixed category once. Keep the
        // authentication provider's diagnostics out of public logs.
        let mut session = owner
            .obtain_bounded_session()
            .await
            .map_err(|_| "Mojang authentication or cipher cutover failed")?;

        let uuid = session.uuid().map_err(|_| "missing verified UUID")?;
        let name = session
            .name()
            .map_err(|_| "missing verified username")?
            .to_owned();
        let mut owned_props = Vec::new();
        if let Ok(props) = session.properties() {
            for prop in props {
                owned_props.push(ProfileProperty {
                    name: prop.name().to_owned(),
                    value: prop.value().to_owned(),
                    signature: prop.signature().map(str::to_owned),
                });
            }
        }

        let mut pump = OutboundPump::new();
        if !config.allows_uuid(&uuid) {
            if let Ok(frame) = encode_login_disconnect_uncompressed(
                "{\"text\":\"You are not on this server's allowlist.\"}",
            ) {
                flush_disconnect(&mut pump, &mut session, &frame).await;
            }
            return Err("authenticated UUID rejected by allowlist");
        }

        let can_admit = world.borrow().can_admit_player(&uuid);
        if let Err(reason) = can_admit {
            if let Ok(frame) = encode_login_disconnect_uncompressed(&format!(
                "{{\"text\":\"Cannot join multiplayer world: {reason}\"}}"
            )) {
                flush_disconnect(&mut pump, &mut session, &frame).await;
            }
            return Err(reason);
        }

        let mut inbound = finish_login(&mut session, uuid, &mut pump).await?;

        // Configuration exchange (with compression enabled at threshold=256).
        let mut configuration =
            core_exchange_with_compression(COMPRESSION_THRESHOLD, config.bug_report_url())
                .map_err(|_| "configuration initialization failed")?;
        let config_deadline = Instant::now() + CONFIG_WINDOW;
        loop {
            if Instant::now() >= config_deadline {
                return Err("configuration phase timeout");
            }
            let mut progressed = false;
            while pump.is_drained()
                && session
                    .cipher_output()
                    .map_err(|_| "cipher output check failed")?
                    .is_empty()
                && let Some(bytes) = configuration.peek_output()
            {
                let count = bytes.len();
                pump.enqueue_raw(bytes);
                configuration
                    .consume_written(count)
                    .map_err(|_| "configuration queue state error")?;
                progressed = true;
            }
            if pump
                .poll_flush(&mut session, || None)
                .map_err(|_| "configuration write failed")?
            {
                progressed = true;
            }
            if read_more_plaintext(&mut session, &mut inbound)
                .map_err(|_| "configuration read failed")?
            {
                progressed = true;
            }
            while let Some(consumed) = configuration
                .receive_consumed(&inbound)
                .map_err(|_| "configuration client packet rejected")?
            {
                inbound.drain(..consumed);
                progressed = true;
                if configuration.phase() == ExchangePhase::CandidateComplete {
                    break;
                }
            }
            if configuration.phase() == ExchangePhase::CandidateComplete
                && pump.is_drained()
                && session
                    .cipher_output()
                    .map_err(|_| "cipher output check failed")?
                    .is_empty()
            {
                break;
            }
            if !progressed {
                tokio::time::sleep(IO_POLL_BURST).await;
            }
        }

        // Only authenticated, allowlisted clients can request a join window.
        // Yield between requests so other players keep moving and receiving
        // packets while a returning player's saved terrain is generated.
        let terrain_deadline = (Instant::now() + CONFIG_WINDOW).min(whole_deadline);
        while !world.borrow_mut().prepare_join_terrain(&uuid)? {
            if Instant::now() >= terrain_deadline {
                return Err("join terrain timeout");
            }
            tokio::time::sleep(IO_POLL_BURST).await;
        }

        // Enter Stage 2 (Play) on NativeCutover before admitting and sending Join + chunks!
        session
            .enter_play()
            .map_err(|_| "failed to enter Stage 2 Play cipher bounds")?;
        let entity_id = world
            .borrow_mut()
            .admit_player(uuid, name.clone(), owned_props)?;
        let mut lease = PlayerLeaseGuard::new(entity_id, world.clone());
        println!("Ironleaf multiplayer client entered Play.");

        // Shared persistent Play loop until client disconnects or server deadline elapses.
        let mut last_activity = Instant::now();
        let mut resume_input = false;
        loop {
            if Instant::now() >= whole_deadline {
                if let Ok(df) = encode_multiplayer_frame(&ClientboundMultiplayer::Disconnect {
                    reason: NbtTextComponent::Plain("Session duration limit reached".to_owned()),
                }) {
                    flush_disconnect(&mut pump, &mut session, &df).await;
                }
                lease.retire();
                println!("Ironleaf multiplayer client disconnected.");
                return Ok(());
            }
            let mut progressed = false;
            if world
                .borrow()
                .players
                .get(&entity_id)
                .is_some_and(|p| p.outbound.overflow().is_some())
            {
                let reason = "Connection too slow to receive world updates";
                if let Ok(frame) = encode_multiplayer_frame(&ClientboundMultiplayer::Disconnect {
                    reason: NbtTextComponent::Plain(reason.to_owned()),
                }) {
                    flush_disconnect(&mut pump, &mut session, &frame).await;
                }
                return Err("play outbound frame limit reached");
            }

            // Allow one extra bounded write turn only when a partial
            // drain left the next broadcast's reserve occupied. A blocked
            // socket without progress still yields on its first attempt.
            for _ in 0..2 {
                let wrote = pump
                    .poll_flush(&mut session, || {
                        let mut w = world.borrow_mut();
                        let p = w.players.get_mut(&entity_id)?;
                        p.take_play_batch()
                    })
                    .map_err(|_| "play write failed")?;
                progressed |= wrote;
                let busy = world
                    .borrow()
                    .players
                    .get(&entity_id)
                    .is_some_and(|p| p.outbound.needs_drain());
                if !wrote || !busy {
                    break;
                }
            }

            let (pending_dc, outbound_empty) = world
                .borrow()
                .players
                .get(&entity_id)
                .map_or((true, true), |p| {
                    (p.pending_disconnect, p.outbound.is_empty())
                });
            if pending_dc && outbound_empty && pump.is_drained() {
                lease.retire();
                println!("Ironleaf multiplayer client disconnected.");
                return Ok(());
            }

            if !resume_input {
                match read_more_plaintext(&mut session, &mut inbound) {
                    Ok(true) => progressed = true,
                    Ok(false) => {}
                    Err(AdmissionError::SocketEof) => {
                        lease.retire();
                        println!("Ironleaf multiplayer client disconnected.");
                        return Ok(());
                    }
                    Err(_) => return Err("play read failed"),
                }
            }
            resume_input = false;

            // Bound uninterrupted work on the same executor as the 50 ms
            // world timer. Retain the unconsumed suffix in wire order.
            let input_start = Instant::now();
            let mut consumed_bytes = 0;
            for index in 0..64 {
                if consumed_bytes == inbound.len() {
                    break;
                }
                match decode_compressed(
                    &inbound[consumed_bytes..],
                    COMPRESSION_THRESHOLD,
                    wire_frame_limits(),
                ) {
                    Ok(Some(frame)) => {
                        let consumed = frame.consumed;
                        let packet_id = frame.id;
                        let payload = frame.payload;
                        consumed_bytes += consumed;
                        let _ = session.action();
                        world
                            .borrow_mut()
                            .handle_client_packet(entity_id, packet_id, &payload);
                        progressed = true;
                        if index == 63 || input_start.elapsed() >= SOCKET_SLICE {
                            resume_input = consumed_bytes < inbound.len();
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(_) => return Err("play compressed frame invalid"),
                }
            }
            inbound.drain(..consumed_bytes);

            if world
                .borrow()
                .players
                .get(&entity_id)
                .is_some_and(|p| p.pending_disconnect)
            {
                let flush_deadline = Instant::now() + Duration::from_millis(250);
                while Instant::now() < flush_deadline {
                    let _ = pump.poll_flush(&mut session, || {
                        let mut w = world.borrow_mut();
                        let p = w.players.get_mut(&entity_id)?;
                        p.take_play_batch()
                    });
                    let done = pump.is_drained()
                        && world
                            .borrow()
                            .players
                            .get(&entity_id)
                            .is_none_or(|p| p.outbound.is_empty());
                    if done {
                        break;
                    }
                    tokio::time::sleep(IO_POLL_BURST).await;
                }
                lease.retire();
                println!("Ironleaf multiplayer client disconnected.");
                return Ok(());
            }

            if progressed {
                last_activity = Instant::now();
                // Continuous inbound traffic must also let the world and other clients run.
                tokio::task::yield_now().await;
            } else {
                let pause = if last_activity.elapsed() < Duration::from_millis(50) {
                    IO_POLL_BURST
                } else {
                    IO_POLL_IDLE
                };
                tokio::time::sleep(pause).await;
            }
        }
    }

    const SHUTDOWN_MARKER_FILE: &str = ".ironleaf-shutdown";
    const SHUTDOWN_POLL_INTERVAL: Duration = Duration::from_millis(250);

    pub(crate) fn run(
        config: RailwayConfig,
        persistence: &SessionPersistence,
    ) -> Result<RailwayOutcome, RailwayError> {
        run_with_shutdown(
            config,
            persistence,
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        )
    }

    // Keep the listener, status pings, login terrain and shutdown responsive.
    // Only admitted Play sessions should advance simulation or autosave timers.
    pub(super) fn step_if_occupied(world: &mut MultiplayerWorld) -> Result<bool, String> {
        if world.players.is_empty() {
            return Ok(false);
        }
        world.step_world_tick()?;
        Ok(true)
    }

    use ironleaf_storage::host::async_region::AsyncRegionStatus;

    /// Check even when the last player has logged out. A quiet world with no
    /// outstanding save is healthy regardless of the age of its checkpoint.
    #[derive(Default)]
    pub(super) struct SaveMonitor {
        alerted: Option<u64>,
        reported: Option<u64>,
    }

    impl SaveMonitor {
        pub(super) fn observe(
            &mut self,
            status: AsyncRegionStatus,
            sample: bool,
        ) -> Option<&'static str> {
            let durable = status.last_committed_generation;
            let stalled = status
                .outstanding_age
                .is_some_and(|age| age >= Duration::from_secs(30));
            if status.has_error || stalled {
                let generation = status
                    .failed_generation
                    .unwrap_or(status.last_enqueued_generation);
                let changed = self.alerted.replace(generation) != Some(generation);
                return (changed || sample).then_some(if status.has_error {
                    "failed"
                } else {
                    "stalled"
                });
            }
            if self.alerted.is_some_and(|bad| durable >= bad) {
                self.alerted = None;
                self.reported = Some(durable);
                return Some("recovered");
            }
            if sample && self.reported.replace(durable) != Some(durable) {
                return Some("durable");
            }
            None
        }
    }

    fn report_save(event: &str, status: AsyncRegionStatus) {
        let near_limit = status.committed_bytes
            >= ironleaf_storage::region_checkpoint::MAX_REGION_CHECKPOINT_BYTES * 9 / 10;
        eprintln!(
            "Ironleaf persistence={event} durable_generation={} bytes={} write_ms={} durable_age_s={} outstanding_s={} failed_generation={:?} validation_error={:?} near_byte_limit={near_limit}",
            status.last_committed_generation,
            status.committed_bytes,
            status.commit_duration.as_millis(),
            status.durable_age.as_secs(),
            status.outstanding_age.unwrap_or_default().as_secs(),
            status.failed_generation,
            status.validation_error
        );
    }

    pub(super) fn finish_world(world: &mut MultiplayerWorld) -> Result<(), RailwayError> {
        // The last logout already queued a snapshot. Avoid rewriting a loaded,
        // untouched save on an idle restart. Always drain outstanding writes,
        // including dirty state if enqueue on logout failed.
        let never_saved = world.coordinator.loaded_checkpoint().is_none()
            && world
                .coordinator
                .persistence_status()
                .is_some_and(|s| s.last_enqueued_generation == 0);
        if !world.players.is_empty() || never_saved {
            world.coordinator.mark_dirty();
        }
        let status = world
            .coordinator
            .shutdown_with_status()
            .map_err(|_| RailwayError::Setup("final multiplayer checkpoint failed"))?;
        if let Some(status) = status {
            report_save("shutdown", status);
            let generation = status.last_committed_generation;
            let sample = sample_animals(&world.coordinator);
            println!(
                "Ironleaf save complete generation={generation} animals={} matched_animals={}",
                sample.current.iter().sum::<usize>(),
                sample.matched
            );
        }
        Ok(())
    }

    #[derive(Default)]
    pub(super) struct AnimalSample {
        pub saved: usize,
        pub matched: usize,
        pub current: [usize; 3],
        pub dormant: [usize; 3],
    }

    impl AnimalSample {
        pub(super) fn verify_restore(&self) -> Result<(), RailwayError> {
            if self.matched != self.saved {
                return Err(RailwayError::Setup(
                    "incomplete animal restore, save left untouched",
                ));
            }
            Ok(())
        }
    }

    // Count the same population at boot and in the periodic diagnostics.
    // Each live identity can account for at most one saved animal. Keep
    // the bounded per-dimension index local and never log identifiers.
    pub(super) fn sample_animals(coordinator: &MultiplayerWorldCoordinator) -> AnimalSample {
        use ironleaf_sim::entities::EntityCategory;
        let mut sample = AnimalSample::default();
        for (index, dim) in [
            VanillaDimensionId::Overworld,
            VanillaDimensionId::Nether,
            VanillaDimensionId::End,
        ]
        .into_iter()
        .enumerate()
        {
            let state = coordinator.runtime().dimensions.dimension(dim);
            let mut live = BTreeMap::new();
            let entities = &coordinator.runtime().dim_runtime(dim).entities;
            for e in entities.entities() {
                if !e.removed && e.meta().category == EntityCategory::Creature {
                    sample.current[index] += 1;
                    let [x, y, z] = e.pos.map(|v| v.floor() as i32);
                    if !state.is_mob_ticking(BlockPos { x, y, z }) {
                        sample.dormant[index] += 1;
                    }
                    *live.entry((e.uuid, e.type_id.0)).or_insert(0_usize) += 1;
                }
            }
            let Some(save) = coordinator.loaded_checkpoint() else {
                continue;
            };
            for saved in &save.dimensions {
                if VanillaDimensionId::from_key(&saved.dimension_key) != Some(dim) {
                    continue;
                }
                for e in &saved.entities {
                    if EntityTypeId(e.type_id)
                        .meta()
                        .is_some_and(|m| m.category == EntityCategory::Creature)
                    {
                        sample.saved += 1;
                        if let Some(n) = live.get_mut(&(e.uuid, e.type_id))
                            && *n > 0
                        {
                            *n -= 1;
                            sample.matched += 1;
                        }
                    }
                }
            }
        }
        sample
    }

    pub(crate) fn run_with_shutdown(
        config: RailwayConfig,
        persistence: &SessionPersistence,
        shutdown: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<RailwayOutcome, RailwayError> {
        if persistence.epoch().is_some() {
            return Err(RailwayError::Setup(
                "Overworld multiplayer requires in-memory mode",
            ));
        }
        persistence.require_writable_epoch().map_err(|_| {
            RailwayError::Setup("persistent epoch exhausted; writable session refused")
        })?;

        let shutdown_marker = config
            .region_save_dir()
            .map(|dir| dir.join(SHUTDOWN_MARKER_FILE));
        if let Some(ref marker) = shutdown_marker
            && let Err(err) = std::fs::remove_file(marker)
            && err.kind() != ErrorKind::NotFound
        {
            return Err(RailwayError::Setup("stale shutdown marker cleanup failed"));
        }

        let world_inner =
            MultiplayerWorld::open(&config, config.yard_policy(), DEFAULT_MAX_PLAYERS).map_err(
                |_| RailwayError::Setup("multiplayer world coordinator initialization failed"),
            )?;
        if let Some(save) = world_inner.coordinator.loaded_checkpoint() {
            let sample = sample_animals(&world_inner.coordinator);
            let [overworld, nether, end] = sample.current;
            println!(
                "Ironleaf checkpoint generation={} saved_players={} saved_animals={} restored_animals={} overworld_animals={overworld} nether_animals={nether} end_animals={end}",
                save.generation,
                save.players.len(),
                sample.saved,
                sample.matched
            );
            sample.verify_restore()?;
        }
        let world = Rc::new(RefCell::new(world_inner));
        let config = Rc::new(config);

        // Single persistent RSA-1024 + TLS + HTTP client context shared across all logins.
        let factory = Rc::new(
            NativeLoginFactory::new(KeyMode::LegacyLogin1024)
                .map_err(|_| RailwayError::Setup("native login factory initialization refused"))?,
        );

        let listener = TcpListener::bind(config.bind())
            .map_err(|_| RailwayError::Setup("TCP25565 bind failed"))?;
        listener
            .set_nonblocking(true)
            .map_err(|_| RailwayError::Setup("nonblocking listener failed"))?;

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| RailwayError::Setup("tokio LocalSet runtime initialization failed"))?;

        println!(
            "Ironleaf listener=persistent target_tps=20 connection_limit_seconds={} max_players={DEFAULT_MAX_PLAYERS}",
            config.connection_policy().whole_seconds()
        );

        let local = tokio::task::LocalSet::new();
        world.borrow_mut().begin_idle_view();
        let streaming_world = world.clone();
        local.spawn_local(async move {
            loop {
                let result = streaming_world.borrow_mut().poll_stream_burst();
                if matches!(result, Ok(true)) {
                    tokio::task::yield_now().await;
                    continue;
                }
                let pause = if let Err(reason) = result {
                    if streaming_world.borrow().warming_view() {
                        streaming_world.borrow_mut().stop_idle_view();
                    }
                    eprintln!("Ironleaf chunk stream warning: {reason}");
                    Duration::from_secs(1)
                } else if streaming_world.borrow().players.is_empty()
                    && !streaming_world.borrow().warming_view()
                {
                    TICK_INTERVAL
                } else {
                    IO_POLL_BURST
                };
                tokio::time::sleep(pause).await;
            }
        });
        let tick_world = world.clone();
        local.spawn_local(async move {
            let mut interval = tokio::time::interval(TICK_INTERVAL);
            // Replaying missed ticks back-to-back on this single thread would
            // starve socket writes and deliver movement in bursts.
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut since = Instant::now();
            let mut previous = since;
            let mut ticks = 0_u32;
            let mut active_ticks = 0_u32;
            let mut active_time = Duration::ZERO;
            let mut errors = 0_u32;
            let mut max_tick = Duration::ZERO;
            let mut max_gap = Duration::ZERO;
            let mut first_sample = true;
            let mut saves = SaveMonitor::default();
            loop {
                interval.tick().await;
                let start = Instant::now();
                let gap = start.duration_since(previous);
                max_gap = max_gap.max(gap);
                previous = start;
                {
                    let mut w = tick_world.borrow_mut();
                    if !w.players.is_empty() {
                        active_time += gap;
                    }
                    match step_if_occupied(&mut w) {
                        Ok(advanced) => active_ticks += u32::from(advanced),
                        Err(_) => {
                            errors += 1;
                            if crate::session_diagnostics::verbose_diagnostics_enabled() {
                                eprintln!("Ironleaf multiplayer tick failed sample_errors={errors}");
                            }
                        }
                    }
                    ticks += 1;
                    max_tick = max_tick.max(start.elapsed());
                    let elapsed = since.elapsed();
                    let sample_due = elapsed >= Duration::from_secs(15);
                    if let Some(status) = w.coordinator.persistence_status()
                        && let Some(event) = saves.observe(status, sample_due)
                    {
                        report_save(event, status);
                    }
                    if sample_due {
                        if let Some(([overworld, nether, end], bytes, refused)) = w.coordinator.runtime().edit_pressure() {
                            eprintln!("Ironleaf save_capacity_warning overworld_edits={overworld} nether_edits={nether} end_edits={end} estimated_bytes={bytes} refused_edits={refused}");
                        }
                        let s = &w.streams;
                        if first_sample || active_ticks > 0 || errors != 0 || s.sent != 0 {
                            first_sample = false;
                            let queued: usize = w.players.values().map(|p|p.pending_chunks.len()).sum();
                            let shard = &w.coordinator.runtime().dim_runtime(VanillaDimensionId::Overworld).entities;
                            let entities = shard.non_player_count();
                            let pending_loot = shard.pending_loot_count();
                            let sample = sample_animals(&w.coordinator);
                            let [overworld, nether, end] = sample.current;
                            let dormant = sample.dormant[0];
                            let natural_slots = ironleaf_sim::mob_behaviors::NATURAL_SPAWN_LIMIT.saturating_sub(entities);
                            let creature_slots = natural_slots.min(ironleaf_sim::mob_behaviors::NATURAL_CREATURE_LIMIT.saturating_sub(overworld));
                            let tps = f64::from(active_ticks) / active_time.max(TICK_INTERVAL).as_secs_f64();
                            println!("Ironleaf performance tps={tps:.2} scheduler_hz={:.2} paused={} max_tick_ms={} max_gap_ms={} stream_ms={} chunks_sent={} chunks_generated={} pending={} players={} overworld_entities={} corrections={} tick_errors={} active_ticks={active_ticks} saved_animals={} matched_animals={} overworld_animals={overworld} nether_animals={nether} end_animals={end} block_corrections={} downhill_corrections={} edge_descents={} entity_hits={} mob_sounds={} respawns={} cold_respawns={} max_respawn_ms={} overworld_dormant_animals={dormant} overworld_natural_slots={natural_slots} overworld_creature_slots={creature_slots} overworld_pending_loot={pending_loot} ticks_ge_50ms={} slow_tick_prepare_us={} slow_tick_simulate_us={} slow_tick_sync_us={}",
                                f64::from(ticks)/elapsed.as_secs_f64(), w.players.is_empty(),
                                max_tick.as_millis(), max_gap.as_millis(),
                                s.max_slice.as_millis(), s.sent, s.generated, queued, w.players.len(), entities, s.corrections, errors,
                                sample.saved, sample.matched, s.block_corrections, s.downhill_corrections, s.edge_descents, s.entity_hits, s.mob_sounds, s.respawns, s.cold_respawns, s.max_respawn.as_millis(),
                                s.timing.over_budget, s.timing.prepare.as_micros(), s.timing.simulate.as_micros(), s.timing.sync.as_micros());
                        }
                        w.streams.sent = 0;
                        w.streams.generated = 0;
                        w.streams.corrections = 0;
                        w.streams.block_corrections = 0;
                        w.streams.downhill_corrections = 0;
                        w.streams.edge_descents = 0;
                        w.streams.entity_hits = 0;
                        w.streams.mob_sounds = 0;
                        w.streams.respawns = 0;
                        w.streams.cold_respawns = 0;
                        w.streams.max_respawn = Duration::ZERO;
                        w.streams.max_slice = Duration::ZERO;
                        w.streams.timing = Default::default();
                        ticks = 0;
                        active_ticks = 0;
                        active_time = Duration::ZERO;
                        errors = 0;
                        max_tick = Duration::ZERO;
                        max_gap = Duration::ZERO;
                        since = Instant::now();
                    }
                }
                tokio::task::yield_now().await;
            }
        });

        let accept_world = world.clone();
        let accept_shutdown = shutdown.clone();
        let accept_marker = shutdown_marker.clone();
        let run_result: Result<(), RailwayError> = runtime.block_on(local.run_until(async move {
            let mut last_marker_check = Instant::now();
            loop {
                let mut accepted_any = false;
                loop {
                    match listener.accept() {
                        Ok((stream, _peer)) => {
                            accepted_any = true;
                            let conn_cfg = config.clone();
                            let conn_factory = factory.clone();
                            let conn_world = accept_world.clone();
                            tokio::task::spawn_local(drive_connection(
                                stream,
                                conn_cfg,
                                conn_factory,
                                conn_world,
                            ));
                        }
                        Err(e)
                            if matches!(
                                e.kind(),
                                ErrorKind::WouldBlock | ErrorKind::Interrupted
                            ) =>
                        {
                            break;
                        }
                        Err(_) => return Err(RailwayError::Setup("listener accept failed")),
                    }
                }
                if accept_shutdown.load(std::sync::atomic::Ordering::Acquire) {
                    break;
                }
                if last_marker_check.elapsed() >= SHUTDOWN_POLL_INTERVAL {
                    last_marker_check = Instant::now();
                    if let Some(ref marker) = accept_marker
                        && marker.exists()
                    {
                        let _ = std::fs::remove_file(marker);
                        break;
                    }
                }
                if !accepted_any {
                    tokio::time::sleep(ACCEPT_POLL_IDLE).await;
                }
            }
            Ok(())
        }));

        drop(local);
        drop(runtime);
        if let Some(ref marker) = shutdown_marker {
            let _ = std::fs::remove_file(marker);
        }
        finish_world(&mut world.borrow_mut())?;
        run_result?;
        Ok(RailwayOutcome::NoCheckpoint)
    }
}

#[cfg(feature = "railway-playtest")]
pub(crate) fn run(
    config: RailwayConfig,
    persistence: &crate::session_lifecycle::SessionPersistence,
) -> Result<crate::railway_playtest::RailwayOutcome, crate::railway_playtest::RailwayError> {
    runtime_server::run(config, persistence)
}

#[cfg(feature = "railway-playtest")]
#[allow(dead_code)]
pub(crate) fn run_with_shutdown(
    config: RailwayConfig,
    persistence: &crate::session_lifecycle::SessionPersistence,
    shutdown: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<crate::railway_playtest::RailwayOutcome, crate::railway_playtest::RailwayError> {
    runtime_server::run_with_shutdown(config, persistence, shutdown)
}

#[cfg(test)]
mod tests {
    mod mining;

    use super::*;
    use crate::railway_config::RailwayWorldMode;
    use ironleaf_integration::normal_region::{
        APPLE_ITEM, CHEST, GRASS, RED_SAND, STONE_PICKAXE_ITEM,
    };
    use ironleaf_sim::combat_effects::ActiveEffect;
    use ironleaf_sim::combat_effects::EffectSet;
    use ironleaf_wire::frame::decode_compressed;

    pub(super) fn test_config() -> Result<RailwayConfig, String> {
        RailwayConfig::from_uuid_sources(
            Some("01010101-0101-0101-0101-010101010101"),
            Some("02020202-0202-0202-0202-020202020202,03030303-0303-0303-0303-030303030303"),
        )
        .map(|cfg| cfg.with_world_mode(RailwayWorldMode::OverworldMultiplayer))
        .map_err(|e| format!("{e:?}"))
    }

    #[cfg(feature = "railway-playtest")]
    #[test]
    fn first_join_after_restart_sends_valid_item_and_orb_slots()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("ironleaf-rejoin-{}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let cfg = test_config()?.with_region_save_dir(Some(dir.clone()));
        let open = || MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0);
        let dim = VanillaDimensionId::Overworld;
        let pos = [8.5, 75.0, 8.5];
        let apple = vanilla_items::item_from_name("apple").ok_or("missing apple")?;
        let mut world = open()?;
        let rt = world.coordinator.runtime_mut();
        rt.spawn_item_entity(dim, pos, apple, 3)?;
        let id = rt.spawn_mob(dim, EntityTypeId::EXPERIENCE_ORB, pos)?;
        let orb = rt
            .dim_runtime_mut(dim)
            .entities
            .get_mut(id)
            .ok_or("missing orb")?;
        if let EntityKindState::XpOrb(state) = &mut orb.kind {
            state.value = 12;
        }
        runtime_server::finish_world(&mut world).map_err(|e| format!("{e:?}"))?;
        drop(world);

        let mut world = open()?;
        let player = world.admit_player([1; 16], "Alice".into(), Vec::new())?;
        let frames = decode_all_outbound(
            &mut world
                .players
                .get_mut(&player)
                .ok_or("missing player")?
                .outbound,
        )?;
        let mut seen = Vec::new();
        for (id, payload) in frames {
            if id != multiplayer_packets::CLIENTBOUND_SET_ENTITY_DATA_ID {
                continue;
            }
            let ClientboundMultiplayer::SetEntityData { entity_id, entries } =
                multiplayer_packets::decode_clientbound(id, &payload)
                    .map_err(|e| format!("{e:?}"))?
            else {
                return Err("expected entity metadata".into());
            };
            if entity_id == player {
                continue;
            }
            let ent = world
                .coordinator
                .runtime()
                .dim_runtime(dim)
                .entities
                .get(entity_id)
                .ok_or("unknown entity")?;
            // Both client layouts have exactly nine slots. Index 9 makes
            // the client abort the entire connection during initial spawn.
            assert_eq!(
                entries.iter().map(|e| e.id).collect::<Vec<_>>(),
                (0..=8).collect::<Vec<_>>()
            );
            match (ent.type_id, &entries[8].value) {
                (EntityTypeId::ITEM, EntityDataValue::ItemStack(Some(stack))) => {
                    assert_eq!((stack.item_id, stack.count), (apple.0 as i32, 3));
                }
                (EntityTypeId::EXPERIENCE_ORB, EntityDataValue::Int(12)) => {}
                _ => return Err("incorrect metadata for restored entity".into()),
            }
            seen.push(ent.type_id);
        }
        assert_eq!(seen, [EntityTypeId::ITEM, EntityTypeId::EXPERIENCE_ORB]);
        drop(world);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[cfg(feature = "railway-playtest")]
    #[test]
    fn empty_multiplayer_pauses_animals_and_autosaves_until_the_next_join()
    -> Result<(), Box<dyn std::error::Error>> {
        use runtime_server::{finish_world, step_if_occupied};
        let dir = std::env::temp_dir().join(format!("ironleaf-pause-{}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let cfg = test_config()?.with_region_save_dir(Some(dir.clone()));
        let open = || MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0);
        let save = dir.join("region.ilrg");
        let mut world = open()?;
        let dim = VanillaDimensionId::Overworld;
        let id = world.coordinator.runtime_mut().spawn_mob(
            dim,
            EntityTypeId::HORSE,
            [1.5, 140.0, 1.5],
        )?;
        let horse = |w: &MultiplayerWorld| {
            w.coordinator
                .runtime()
                .dim_runtime(dim)
                .entities
                .get(id)
                .map(|e| (e.uuid, e.pos, e.vel, e.age_ticks, e.health))
        };
        let before = horse(&world).ok_or("missing horse")?;
        let first_tick = world.coordinator.world_tick();
        for _ in 0..1200 {
            assert!(!step_if_occupied(&mut world)?);
        }
        assert_eq!(world.coordinator.world_tick(), first_tick);
        assert_eq!(horse(&world), Some(before));
        assert!(!save.exists());

        for step in 1..=2 {
            let player = world.admit_player([1; 16], "Alice".into(), Vec::new())?;
            assert!(step_if_occupied(&mut world)?);
            assert_eq!(world.coordinator.world_tick(), first_tick + step);
            world.remove_player(player);
            // The last logout must queue a save even with no more simulation.
            let after = horse(&world).ok_or("lost horse")?;
            assert!(after.1[1] < before.1[1]);
            assert!(after.3 > before.3);
            for _ in 0..1200 {
                assert!(!step_if_occupied(&mut world)?);
            }
            assert_eq!(horse(&world), Some(after));
            assert_eq!(world.coordinator.world_tick(), first_tick + step);
            let generation = world
                .coordinator
                .flush_persistence()
                .map_err(|e| format!("{e:?}"))?;
            assert_eq!(generation, Some(step));
        }
        finish_world(&mut world).map_err(|e| format!("{e:?}"))?;
        drop(world);
        let bytes = std::fs::read(&save)?;
        let mut world = open()?;
        let checkpoint = world
            .coordinator
            .loaded_checkpoint()
            .ok_or("no logout save")?;
        assert_eq!(checkpoint.generation, 2);
        assert_eq!(checkpoint.players.len(), 1);
        assert_eq!(
            runtime_server::sample_animals(&world.coordinator).matched,
            1
        );
        assert!(!step_if_occupied(&mut world)?);
        finish_world(&mut world).map_err(|e| format!("{e:?}"))?;
        assert_eq!(std::fs::read(&save)?, bytes);
        assert_eq!(std::fs::read(dir.join("region.ilrg.safety"))?, bytes);
        drop(world);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[cfg(feature = "railway-playtest")]
    #[test]
    fn animal_samples_match_the_loaded_save_across_dimensions()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("ironleaf-animals-{}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let cfg = test_config()?.with_region_save_dir(Some(dir.clone()));
        let open = || MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0);
        let mut world = open()?;
        let ow = VanillaDimensionId::Overworld;
        let pos = [8.5, 64.0, 8.5];
        let runtime = world.coordinator.runtime_mut();
        runtime.spawn_mob(ow, EntityTypeId::PIG, pos)?;
        runtime.spawn_mob(ow, EntityTypeId::HORSE, pos)?;
        runtime.spawn_mob(ow, EntityTypeId::ZOMBIE, pos)?;
        runtime.spawn_mob(VanillaDimensionId::Nether, EntityTypeId::STRIDER, pos)?;
        runtime.spawn_mob(VanillaDimensionId::End, EntityTypeId::COW, pos)?;
        let fresh = runtime_server::sample_animals(&world.coordinator);
        assert_eq!(fresh.current, [2, 1, 1]);
        assert_eq!((fresh.saved, fresh.matched), (0, 0));
        runtime_server::finish_world(&mut world).map_err(|e| format!("{e:?}"))?;
        drop(world);
        let mut world = open()?;
        let restored = runtime_server::sample_animals(&world.coordinator);
        assert_eq!(restored.current, [2, 1, 1]);
        assert_eq!(restored.dormant, restored.current);
        world
            .coordinator
            .runtime_mut()
            .dimensions
            .dimension_mut(ow)
            .prioritize_simulation_chunks(&[ChunkPos { x: 0, z: 0 }], 1, 1, None);
        let occupied = runtime_server::sample_animals(&world.coordinator);
        assert_eq!(occupied.dormant, [0, 1, 1]);
        assert_eq!(occupied.matched, 4);
        assert_eq!((restored.saved, restored.matched), (4, 4));
        assert!(restored.verify_restore().is_ok());
        // Changing one identity without changing the population must be visible.
        let runtime = world.coordinator.runtime_mut();
        runtime.dim_runtime_mut(ow).entities.entities_mut()[0].uuid = [0xff; 16];
        let changed = runtime_server::sample_animals(&world.coordinator);
        assert_eq!(changed.current, [2, 1, 1]);
        assert_eq!((changed.saved, changed.matched), (4, 3));
        assert!(changed.verify_restore().is_err());
        drop(world);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[cfg(feature = "railway-playtest")]
    #[test]
    fn multiplayer_shutdown_reports_failed_save_and_keeps_last_checkpoint()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("ironleaf-shutdown-{}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let cfg = test_config()?.with_region_save_dir(Some(dir.clone()));
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        world.coordinator.mark_dirty();
        let generation = world
            .coordinator
            .flush_persistence()
            .map_err(|e| format!("{e:?}"))?;
        assert!(generation.is_some());
        let checkpoint = dir.join("region.ilrg");
        let before = std::fs::read(&checkpoint)?;
        world.step_world_tick()?;
        std::fs::write(dir.join("region.ilrg.tmp"), b"collision")?;
        assert!(matches!(
            runtime_server::finish_world(&mut world),
            Err(crate::railway_playtest::RailwayError::Setup(
                "final multiplayer checkpoint failed"
            ))
        ));
        assert_eq!(std::fs::read(checkpoint)?, before);
        drop(world);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    pub(super) fn decode_all_outbound(
        queue: &mut PlayQueue,
    ) -> Result<Vec<(i32, Vec<u8>)>, String> {
        let expected = queue.len();
        assert_eq!(queue.overflow(), None);
        let mut out = Vec::new();
        while let Some((group, count)) = queue.pop_group() {
            let mut bytes = &group[..];
            for _ in 0..count {
                let parsed = decode_compressed(bytes, COMPRESSION_THRESHOLD, wire_frame_limits())
                    .map_err(|e| format!("{e:?}"))?
                    .ok_or("expected complete compressed outbound frame")?;
                bytes = &bytes[parsed.consumed..];
                out.push((parsed.id, parsed.payload.into_owned()));
            }
            assert!(bytes.is_empty());
        }
        assert_eq!(out.len(), expected);
        assert_eq!(queue.bytes(), 0);
        Ok(out)
    }

    #[test]
    fn multiplayer_progress_statistics_frame_limits() -> Result<(), String> {
        let mut player = progress::Progress::default();
        let mut queue = PlayQueue::default();
        player.send_stats(&mut queue);
        let limit = multiplayer_packets::MAXIMUM_ENTRIES * 8;
        for id in 0..=limit {
            player.increment(0, id as i32, 1);
        }
        player.send_stats(&mut queue);
        let frames = decode_all_outbound(&mut queue)?;
        assert_eq!(frames.len(), 3);
        for ((id, payload), expected) in frames.into_iter().zip([0, limit, 1]) {
            let ClientboundMultiplayer::AwardStats { stats } =
                multiplayer_packets::decode_clientbound(id, &payload)
                    .map_err(|e| format!("{e:?}"))?
            else {
                return Err("Expected statistics".into());
            };
            assert_eq!(stats.len(), expected);
            if expected == 1 {
                assert_eq!(stats, vec![(0, limit as i32, 1)]);
            }
        }
        Ok(())
    }

    #[test]
    fn multiplayer_progress_commands_chat_and_late_join() -> Result<(), String> {
        use multiplayer_packets::{
            ClientboundMultiplayer as C, RecipeBookTypeWire, ServerboundMultiplayer as S,
        };
        fn send(world: &mut MultiplayerWorld, eid: i32, pkt: S) -> Result<(), String> {
            let bytes =
                multiplayer_packets::encode_serverbound(&pkt).map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(eid, pkt.id(), &bytes);
            Ok(())
        }
        fn drain(world: &mut MultiplayerWorld, eid: i32) -> Result<Vec<C>, String> {
            let queue = &mut world
                .players
                .get_mut(&eid)
                .ok_or("Missing player")?
                .outbound;
            Ok(decode_all_outbound(queue)?
                .into_iter()
                .filter_map(|(id, bytes)| multiplayer_packets::decode_clientbound(id, &bytes).ok())
                .collect())
        }
        let config = test_config()?
            .with_operator_uuids_csv("01010101-0101-0101-0101-010101010101")
            .map_err(|_| "operator config")?;
        let mut w = MultiplayerWorld::open_test_with_radius(&config, YardPolicy::Material64, 4, 1)?;
        let alice = w.admit_player([1; 16], "Alice".into(), Vec::new())?;
        assert_eq!(w.players[&alice].op_level, 4);
        let initial = drain(&mut w, alice)?;
        assert!(initial.iter().any(
            |c| matches!(c,C::UpdateAdvancements{should_reset:true,added,..} if added.len()==5)
        ));
        w.set_player_op_level(alice, 0);
        w.handle_command(alice, "scoreboard objectives add denied dummy");
        assert!(w.board.snapshot().is_empty());
        w.set_player_op_level(alice, 2);
        for cmd in [
            "scoreboard objectives add points dummy",
            "scoreboard players set @s points 4",
            "scoreboard players add @s points 3",
            "scoreboard objectives setdisplay sidebar points",
            "team add green",
            "team join green Alice",
            "team modify green friendlyFire false",
            "advancement grant @s only ironleaf:author",
        ] {
            send(
                &mut w,
                alice,
                S::ChatCommand {
                    command: cmd.into(),
                },
            )?;
        }
        send(
            &mut w,
            alice,
            S::RecipeBookChangeSettings {
                book_type: RecipeBookTypeWire::Smoker,
                open: true,
                filtering: true,
            },
        )?;
        send(&mut w, alice, S::RecipeBookSeenRecipe { recipe_id: 10000 })?;
        send(
            &mut w,
            alice,
            S::SeenAdvancements {
                tab: Some(progress::ROOT.into()),
            },
        )?;
        send(
            &mut w,
            alice,
            S::EntityTagQuery {
                transaction_id: 12,
                entity_id: alice,
            },
        )?;
        send(
            &mut w,
            alice,
            S::ClientCommand(ClientCommandAction::RequestStats),
        )?;
        let updates = drain(&mut w, alice)?;
        assert!(updates.iter().any(|c|matches!(c,C::UpdateAdvancements{should_reset:false,progress,..} if progress.len()==1)));
        assert!(
            updates
                .iter()
                .any(|c| matches!(c,C::RecipeBookSettings(s) if s.smoker.open&&s.smoker.filtering))
        );
        assert!(updates.iter().any(|c| matches!(
            c,
            C::TagQuery {
                transaction_id: 12,
                tag: Some(_)
            }
        )));
        assert!(updates.iter().any(|c| matches!(c, C::AwardStats { .. })));
        assert!(w.players[&alice].progress.recipes.is_empty());
        let bob = w.admit_player([2; 16], "Bob".into(), Vec::new())?;
        let snapshot = drain(&mut w, bob)?;
        assert!(
            snapshot
                .iter()
                .any(|c| matches!(c,C::SetScore{owner,score:7,..} if owner=="Alice"))
        );
        assert!(
            snapshot
                .iter()
                .any(|c| matches!(c,C::SetPlayerTeam{name,..} if name=="green"))
        );
        assert!(
            !snapshot.iter().any(
                |c| matches!(c,C::SetObjective{objective_name,..} if objective_name=="denied")
            )
        );
        assert_eq!(w.players[&bob].op_level, 0);
        w.handle_command(alice, "op Bob");
        assert_eq!(w.players[&bob].op_level, 0);
        w.set_player_op_level(alice, 4);
        w.handle_command(alice, "op Bob");
        assert_eq!(w.players[&bob].op_level, 4);
        w.handle_command(alice, "deop Bob");
        assert_eq!(w.players[&bob].op_level, 0);
        w.set_player_op_level(alice, 2);
        w.handle_command(alice, "team join green Bob");
        assert!(w.board.allies("Alice", "Bob"));
        w.handle_command(alice, "title Bob title Hello world");
        send(
            &mut w,
            alice,
            S::Chat {
                message: "hi".into(),
                timestamp_ms: 1,
                salt: 1,
                signature: None,
                last_seen_offset: 0,
                last_seen_acknowledged: [0; 3],
                last_seen_checksum: 0,
            },
        )?;
        let packets = drain(&mut w, bob)?;
        assert!(
            packets
                .iter()
                .any(|c| matches!(c,C::PlayerChat{body,global_index:0,..} if body.content=="hi"))
        );
        assert!(packets.iter().any(|c| matches!(c, C::SetTitleText { .. })));
        let map = vanilla_items::item_from_name("map").ok_or("empty map")?;
        w.coordinator
            .runtime_mut()
            .players
            .get_mut(&[1; 16])
            .ok_or("Alice")?
            .slots[40] = Some(RuntimeItemStack::new(map, 1));
        w.handle_use_item(alice, Hand::Off, 10);
        w.handle_command(alice, "particle angry_villager");
        let results = drain(&mut w, alice)?;
        assert!(results.iter().any(|c|matches!(c,C::MapItemData{color_patch:Some(patch),..} if patch.map_colors.len()==16_384)));
        assert!(
            results
                .iter()
                .any(|c| matches!(c, C::LevelParticles { .. }))
        );
        let [x, y, z] = w.players[&alice].position.map(|c| c.floor() as i32);
        let xyz = [x, y + 3, z];
        let pos = BlockPos { x, y: y + 3, z };
        w.coordinator
            .runtime_mut()
            .set_block_by_name(VanillaDimensionId::Overworld, pos, "command_block")
            .map_err(|e| e.to_string())?;
        let edit = S::SetCommandBlock {
            pos: xyz,
            command: "say edited".into(),
            mode: multiplayer_packets::CommandBlockModeWire::Redstone,
            track_output: true,
            conditional: false,
            automatic: false,
        };
        send(&mut w, alice, edit.clone())?;
        assert!(
            !drain(&mut w, alice)?
                .iter()
                .any(|c| matches!(c, C::BlockEntityData { .. }))
        );
        w.set_player_game_mode(alice, GameModeWire::Creative);
        send(&mut w, alice, edit)?;
        send(
            &mut w,
            alice,
            S::BlockEntityTagQuery {
                transaction_id: 23,
                pos: xyz,
            },
        )?;
        let packets = drain(&mut w, alice)?;
        assert!(packets.iter().any(|c|matches!(c,C::TagQuery{transaction_id:23,tag:Some(nbt)} if nbt.windows(10).any(|w|w==b"say edited"))));
        w.set_player_op_level(bob, 0);
        send(
            &mut w,
            bob,
            S::BlockEntityTagQuery {
                transaction_id: 25,
                pos: xyz,
            },
        )?;
        assert!(drain(&mut w, bob)?.iter().any(|c| matches!(
            c,
            C::TagQuery {
                transaction_id: 25,
                tag: None
            }
        )));
        send(&mut w, bob, S::ChatAck { offset: 1 })?;
        assert!(w.players[&bob].pending_disconnect);
        Ok(())
    }

    #[test]
    fn compressed_configuration_startup_and_empty_packs() -> Result<(), String> {
        use ironleaf_java::configuration::{
            ClientboundConfiguration as Packet, ServerLinkLabel, decode_clientbound,
        };
        use std::ffi::OsStr;

        for invalid in [
            "",
            "https://",
            "https://user@host/",
            "http://host/",
            "https://host/\n",
        ] {
            assert!(
                test_config()?
                    .with_bug_report_url(Some(OsStr::new(invalid)))
                    .is_err()
            );
        }
        for url in [None, Some("https://example.org/issues")] {
            let config = test_config()?
                .with_bug_report_url(url.map(OsStr::new))
                .map_err(|e| format!("{e:?}"))?;
            let mut exchange =
                core_exchange_with_compression(COMPRESSION_THRESHOLD, config.bug_report_url())?;
            let mut offer = exchange.peek_output().ok_or("missing offer")?;
            let mut ids = vec![];
            let limits = ExchangeLimits::vanilla_full();
            while !offer.is_empty() {
                let frame = decode_compressed(offer, COMPRESSION_THRESHOLD, limits.frame)
                    .map_err(|e| format!("{e:?}"))?
                    .ok_or("truncated preamble")?;
                ids.push(frame.id);
                match decode_clientbound(frame.id, &frame.payload, limits.simple)
                    .map_err(|e| format!("{e:?}"))?
                {
                    Packet::CustomPayload {
                        identifier,
                        payload,
                    } => {
                        assert_eq!(identifier, "minecraft:brand");
                        assert_eq!(payload, b"\x08Ironleaf");
                    }
                    Packet::ServerLinks(links) => {
                        assert_eq!(links.len(), 1);
                        let entry = links.iter().next().ok_or("missing link")?;
                        assert_eq!(entry.label, ServerLinkLabel::Known(0));
                        assert_eq!(Some(entry.link), url);
                    }
                    Packet::Features(features) => {
                        assert!(features.iter().eq(["minecraft:vanilla"]))
                    }
                    Packet::KnownPacks(packs) => {
                        assert_eq!(packs.len(), 1);
                        let core = packs.iter().next().ok_or("missing core")?;
                        assert_eq!(
                            (core.namespace, core.id, core.version),
                            ("minecraft", "core", "26.3")
                        );
                    }
                    _ => return Err("unexpected startup packet".into()),
                }
                offer = &offer[frame.consumed..];
            }
            assert_eq!(
                ids,
                if url.is_some() {
                    vec![1, 0x11, 0x0d, 0x0f]
                } else {
                    vec![1, 0x0d, 0x0f]
                }
            );
            exchange
                .consume_written(exchange.output_plan().offer_bytes)
                .map_err(|e| format!("{e:?}"))?;
            let decline = encode_compressed(7, &[0], COMPRESSION_THRESHOLD, limits.frame)
                .map_err(|e| format!("{e:?}"))?;
            assert_eq!(
                exchange
                    .receive_consumed(&decline)
                    .map_err(|e| format!("{e:?}"))?,
                Some(decline.len())
            );
            let data = exchange.peek_output().ok_or("missing fallback")?;
            let first = decode_compressed(data, COMPRESSION_THRESHOLD, limits.frame)
                .map_err(|e| format!("{e:?}"))?
                .ok_or("missing biomes")?;
            assert_eq!(first.id, 7);
            assert!(first.payload.windows(11).any(|v| v == b"temperature"));
        }
        Ok(())
    }

    #[test]
    fn admit_two_players_stages_join_chunks_and_remote_visibility() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world = MultiplayerWorld::open_test_with_radius(
            &cfg,
            YardPolicy::Material64,
            DEFAULT_MAX_PLAYERS,
            2,
        )?;
        assert_eq!(TICK_INTERVAL, Duration::from_millis(50));
        assert_eq!(CHECKPOINT_INTERVAL_TICKS, 100);
        let exchange = core_exchange_with_compression(COMPRESSION_THRESHOLD, None)?;
        assert_eq!(
            exchange.compression_threshold(),
            Some(COMPRESSION_THRESHOLD)
        );
        assert!(world.can_admit_player(&[1; 16]).is_ok());
        let e1 = world
            .admit_player([1; 16], "Alice".into(), Vec::new())
            .map_err(str::to_owned)?;
        assert!(world.can_admit_player(&[1; 16]).is_err());
        assert_eq!(world.active_player_count(), 1);
        let p1_frames = {
            let p1 = world.players.get_mut(&e1).ok_or("missing Alice")?;
            decode_all_outbound(&mut p1.outbound)?
        };
        assert!(p1_frames.iter().any(|(id, _)| *id == 0x32)); // Join
        assert_eq!(p1_frames.iter().filter(|(id, _)| *id == 0x2e).count(), 9); // 3x3 initial chunks

        // Acknowledging must not perform synchronous world generation.
        let mut ack_buf = [0u8; 4];
        ack_buf.copy_from_slice(&20.0_f32.to_be_bytes());
        world.handle_client_packet(e1, 0x0b, &ack_buf);
        let alice = world.players.get(&e1).ok_or("missing Alice")?;
        assert!(alice.outbound.is_empty());
        assert_eq!(alice.pending_chunks.len(), 16);
        let mut delivered = 0;
        let deadline = Instant::now() + Duration::from_secs(120);
        while delivered < 16 {
            assert!(Instant::now() < deadline, "outer chunk streaming stalled");
            world.poll_chunk_streams()?;
            let p1 = world.players.get_mut(&e1).ok_or("missing Alice")?;
            if p1.outbound.is_empty() {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }
            let batch = decode_all_outbound(&mut p1.outbound)?;
            assert_eq!(batch.first().map(|p| p.0), Some(0x0c));
            assert_eq!(batch.last().map(|p| p.0), Some(0x0b));
            let count = batch.iter().filter(|(id, _)| *id == 0x2e).count();
            assert!((1..=16).contains(&count));
            delivered += count;
            assert_eq!(p1.sent_chunks.len(), 9 + delivered);
            assert_eq!(p1.pending_chunks.len(), 16 - delivered);
            world.poll_chunk_streams()?;
            assert!(world.players.get(&e1).ok_or("Alice")?.outbound.is_empty());
            world.handle_client_packet(e1, 0x0b, &ack_buf);
        }
        assert_eq!(delivered, 16);

        // Admit second player Bob -> Alice receives PlayerInfoUpdate + AddEntity + Join chat.
        let e2 = world
            .admit_player([2; 16], "Bob".into(), Vec::new())
            .map_err(str::to_owned)?;
        let p1_notify = {
            let p1 = world.players.get_mut(&e1).ok_or("missing Alice")?;
            decode_all_outbound(&mut p1.outbound)?
        };
        assert!(
            p1_notify
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_PLAYER_INFO_UPDATE_ID)
        );
        assert!(
            p1_notify
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_ADD_ENTITY_ID)
        );
        assert!(
            p1_notify
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_SYSTEM_CHAT_ID)
        );

        let p2_join = {
            let p2 = world.players.get_mut(&e2).ok_or("missing Bob")?;
            decode_all_outbound(&mut p2.outbound)?
        };
        assert!(
            p2_join
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_ADD_ENTITY_ID)
        );

        world.step_world_tick()?;
        world.remove_player(e2);
        let p1_leave = {
            let p1 = world.players.get_mut(&e1).ok_or("missing Alice")?;
            decode_all_outbound(&mut p1.outbound)?
        };
        assert!(
            p1_leave
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_REMOVE_ENTITIES_ID)
        );
        assert!(
            p1_leave
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_PLAYER_INFO_REMOVE_ID)
        );

        world.remove_player(e1);
        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn pvp_combat_respawn_fall_damage_and_chat_commands() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 8, 0)?;
        assert!(world.can_admit_player(&[1; 16]).is_ok());
        let e1 = world
            .admit_player([1; 16], "Alice".into(), Vec::new())
            .map_err(str::to_owned)?;
        assert!(world.can_admit_player(&[1; 16]).is_err());
        let e2 = world
            .admit_player([2; 16], "Bob".into(), Vec::new())
            .map_err(str::to_owned)?;
        // Step once so coordinator syncs both players to surface spawn_pos before PvP.
        world.step_world_tick()?;
        // Drain initial frames.
        for eid in [e1, e2] {
            if let Some(p) = world.players.get_mut(&eid) {
                p.outbound.clear();
            }
        }

        // Slash commands `/list` and `/time set noon`.
        let cmd_bytes =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ChatCommand {
                command: "list".into(),
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_CHAT_COMMAND_ID,
            &cmd_bytes,
        );
        let list_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        assert_eq!(list_frames.len(), 1);
        assert_eq!(
            list_frames[0].0,
            multiplayer_packets::CLIENTBOUND_SYSTEM_CHAT_ID
        );

        let time_cmd =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ChatCommand {
                command: "time set noon".into(),
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_CHAT_COMMAND_ID,
            &time_cmd,
        );
        assert_eq!(world.coordinator.day_time(), 6_000);
        let time_frames =
            decode_all_outbound(&mut world.players.get_mut(&e2).ok_or("missing e2")?.outbound)?;
        assert!(
            time_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_SET_TIME_ID)
        );
        if let Some(p) = world.players.get_mut(&e1) {
            p.outbound.clear();
        }

        // PvP attack from Alice (stone pickaxe = 3.0 dmg, 17-tick full cooldown + 10-tick i-frames).
        let atk_bytes = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::Attack {
            entity_id: e2,
        })
        .map_err(|e| format!("{e:?}"))?;
        for hit in 0..9 {
            if world.players.get(&e2).is_some_and(|p| p.dead) {
                break;
            }
            if hit > 0 {
                for _ in 0..17 {
                    world.step_world_tick()?;
                }
            }
            world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_ATTACK_ID, &atk_bytes);
        }
        let bob = world.players.get(&e2).ok_or("missing Bob")?;
        assert!(bob.dead);
        assert_eq!(bob.health, 0.0);
        assert!(
            world
                .coordinator
                .player(&[2; 16])
                .is_some_and(|p| p.dead && p.health == 0.0)
        );
        let bob_dmg_frames =
            decode_all_outbound(&mut world.players.get_mut(&e2).ok_or("missing e2")?.outbound)?;
        let mut saw_valid_generic_damage_id = false;
        for (id, payload) in &bob_dmg_frames {
            if *id == multiplayer_packets::CLIENTBOUND_DAMAGE_EVENT_ID {
                let mut r = Reader::new(payload);
                let _victim = r.varint().map_err(|e| format!("{e:?}"))?;
                let source_type_id = r.varint().map_err(|e| format!("{e:?}"))?;
                assert!(source_type_id < 26, "DamageEvent out-of-bounds id");
                assert_eq!(source_type_id, 15);
                saw_valid_generic_damage_id = true;
            }
        }
        assert!(saw_valid_generic_damage_id);

        // Stale same-tick post-death Move + fatal same-tick fall guard: step_world_tick succeeds cleanly.
        world.pending_intents.push(PlayerTickIntent {
            player_uuid: [2; 16],
            move_to: Some([0.0, 64.0, 0.0]),
            grounded: Some(true),
            rotation: None,
            selected_slot: None,
            action: None,
        });
        world.step_world_tick()?;

        // Bob respawns.
        let respawn_bytes = multiplayer_packets::encode_serverbound(
            &ServerboundMultiplayer::ClientCommand(ClientCommandAction::PerformRespawn),
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e2,
            multiplayer_packets::SERVERBOUND_CLIENT_COMMAND_ID,
            &respawn_bytes,
        );
        world.step_world_tick()?;
        let (bob_pos, respawn_tp_id) = {
            let bob_after = world.players.get(&e2).ok_or("missing Bob after respawn")?;
            assert!(!bob_after.dead);
            assert_eq!(bob_after.health, INITIAL_PLAYER_HEALTH);
            (bob_after.position, bob_after.pending_teleport_id)
        };
        if let Some(tid) = respawn_tp_id {
            let ack = multiplayer_packets::encode_serverbound(
                &ServerboundMultiplayer::AcceptTeleportation {
                    id: tid,
                    x: bob_pos[0],
                    y: bob_pos[1],
                    z: bob_pos[2],
                    y_rot: 0.0,
                    x_rot: 0.0,
                },
            )
            .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e2,
                multiplayer_packets::SERVERBOUND_ACCEPT_TELEPORTATION_ID,
                &ack,
            );
        }
        if let Some(p) = world.players.get_mut(&e2) {
            p.outbound.clear();
        }

        // Fall damage when airborne -> grounded with 10-block drop -> 7.0 damage.
        let base_y = bob_pos[1];
        let jump_up = gameplay::encode_serverbound(
            &ServerboundGameplay::Move(Movement {
                position: Some([bob_pos[0], base_y + 10.0, bob_pos[2]]),
                rotation: None,
                flags: 0,
            }),
            GameplayLimits {
                maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e2, 0x1e, jump_up.as_bytes());
        let land_down = gameplay::encode_serverbound(
            &ServerboundGameplay::Move(Movement {
                position: Some([bob_pos[0], base_y, bob_pos[2]]),
                rotation: None,
                flags: 1,
            }),
            GameplayLimits {
                maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e2, 0x1e, land_down.as_bytes());
        world.step_world_tick()?;
        let bob_hurt = world.players.get(&e2).ok_or("missing Bob after fall")?;
        assert!((bob_hurt.health - 13.0).abs() < f32::EPSILON);
        let bob_fall_frames =
            decode_all_outbound(&mut world.players.get_mut(&e2).ok_or("missing e2")?.outbound)?;
        let mut saw_fall_damage_id = false;
        for (id, payload) in &bob_fall_frames {
            if *id == multiplayer_packets::CLIENTBOUND_DAMAGE_EVENT_ID {
                let mut r = Reader::new(payload);
                let _victim = r.varint().map_err(|e| format!("{e:?}"))?;
                let source_type_id = r.varint().map_err(|e| format!("{e:?}"))?;
                assert_eq!(source_type_id, 11);
                saw_fall_damage_id = true;
            }
        }
        assert!(saw_fall_damage_id);

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn daylight_sync_broadcasts_every_20_ticks_and_reflects_freeze_rate() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 8, 0)?;
        assert!(world.can_admit_player(&[1; 16]).is_ok());
        let e1 = world
            .admit_player([1; 16], "Alice".into(), Vec::new())
            .map_err(str::to_owned)?;
        assert!(world.can_admit_player(&[1; 16]).is_err());
        if let Some(p) = world.players.get_mut(&e1) {
            p.outbound.clear();
        }

        // Freeze sends immediate SetTime with rate=0.0.
        let freeze_cmd =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ChatCommand {
                command: "time freeze".into(),
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_CHAT_COMMAND_ID,
            &freeze_cmd,
        );
        let freeze_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        let set_time = freeze_frames
            .iter()
            .filter(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_SET_TIME_ID)
            .map(|(_, payload)| {
                multiplayer_packets::decode_clientbound(
                    multiplayer_packets::CLIENTBOUND_SET_TIME_ID,
                    payload,
                )
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("{e:?}"))?;
        assert!(matches!(
            set_time.as_slice(),
            [ClientboundMultiplayer::SetTime { rate, .. }] if *rate == 0.0
        ));

        // Bob joining while frozen receives live SetTime with rate=0.0 on join.
        let e2 = world
            .admit_player([2; 16], "Bob".into(), Vec::new())
            .map_err(str::to_owned)?;
        let bob_join_frames =
            decode_all_outbound(&mut world.players.get_mut(&e2).ok_or("missing e2")?.outbound)?;
        let (_, last_time_payload) = bob_join_frames
            .iter()
            .rfind(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_SET_TIME_ID)
            .ok_or("missing SetTime on join")?;
        let bob_time = multiplayer_packets::decode_clientbound(
            multiplayer_packets::CLIENTBOUND_SET_TIME_ID,
            last_time_payload,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert!(matches!(
            bob_time,
            ClientboundMultiplayer::SetTime { rate, .. } if rate == 0.0
        ));

        // Resume sends immediate SetTime with rate=1.0, and 20 ticks triggers periodic SetTime.
        let resume_cmd =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ChatCommand {
                command: "time resume".into(),
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_CHAT_COMMAND_ID,
            &resume_cmd,
        );
        let resume_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        let (_, resume_payload) = resume_frames
            .iter()
            .rfind(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_SET_TIME_ID)
            .ok_or("missing SetTime on resume")?;
        let resume_time = multiplayer_packets::decode_clientbound(
            multiplayer_packets::CLIENTBOUND_SET_TIME_ID,
            resume_payload,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert!(matches!(
            resume_time,
            ClientboundMultiplayer::SetTime { rate, .. } if rate == 1.0
        ));

        for _ in 0..TIME_SYNC_INTERVAL_TICKS {
            world.step_world_tick()?;
        }
        let periodic =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        assert!(
            periodic
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_SET_TIME_ID)
        );
        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn block_edit_broadcasts_light_update_to_observers_with_chunk() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 8, 0)?;
        assert!(world.can_admit_player(&[1; 16]).is_ok());
        let e1 = world
            .admit_player([1; 16], "Alice".into(), Vec::new())
            .map_err(str::to_owned)?;
        assert!(world.can_admit_player(&[1; 16]).is_err());
        let e2 = world
            .admit_player([2; 16], "Bob".into(), Vec::new())
            .map_err(str::to_owned)?;
        let alice_pos = world.players.get(&e1).ok_or("missing Alice")?.position;
        let target = BlockPos {
            x: alice_pos[0].floor() as i32,
            y: (alice_pos[1].floor() as i32) - 1,
            z: alice_pos[2].floor() as i32,
        };
        let target_chunk = ironleaf_world::chunk_position(target);
        assert!(
            world
                .players
                .get(&e2)
                .is_some_and(|p| p.sent_chunks.contains(&target_chunk))
        );
        for eid in [e1, e2] {
            if let Some(p) = world.players.get_mut(&eid) {
                p.outbound.clear();
            }
        }

        let packed =
            packed_position::pack(target.x, target.y, target.z).map_err(|e| format!("{e:?}"))?;
        // Action=2 (ABORT_DESTROY_BLOCK) must NOT break the block!
        let abort_dig = gameplay::encode_serverbound(
            &ServerboundGameplay::Action(PlayerAction {
                action: 2,
                packed_position: packed,
                face: 1,
                sequence: 6,
            }),
            GameplayLimits {
                maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, 0x29, abort_dig.as_bytes());
        assert_ne!(world.current_block_at(target), Some(AIR));
        let bob_abort =
            decode_all_outbound(&mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound)?;
        assert!(
            !bob_abort
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_LIGHT_UPDATE_ID)
        );
        if let Some(p) = world.players.get_mut(&e1) {
            p.outbound.clear();
        }

        // Action=0 (START_DESTROY_BLOCK), wait mining duration, Action=3 (STOP_DESTROY_BLOCK) breaks block & broadcasts LightUpdate!
        let start_dig = gameplay::encode_serverbound(
            &ServerboundGameplay::Action(PlayerAction {
                action: 0,
                packed_position: packed,
                face: 1,
                sequence: 60,
            }),
            GameplayLimits {
                maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, 0x29, start_dig.as_bytes());
        let wait_ticks = world
            .players
            .get(&e1)
            .and_then(|p| p.mining)
            .map_or(0, |m| m.required_ticks);
        for _ in 0..wait_ticks {
            world.step_world_tick()?;
        }
        let dig = gameplay::encode_serverbound(
            &ServerboundGameplay::Action(PlayerAction {
                action: 3,
                packed_position: packed,
                face: 1,
                sequence: 7,
            }),
            GameplayLimits {
                maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, 0x29, dig.as_bytes());
        assert_eq!(world.current_block_at(target), Some(AIR));

        for _ in 0..12 {
            world.step_world_tick()?;
        }
        let alice_dig_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound)?;
        assert!(alice_dig_frames.iter().any(|(id, _)| {
            *id == multiplayer_packets::CLIENTBOUND_CONTAINER_SET_SLOT_ID
                || *id == multiplayer_packets::CLIENTBOUND_CONTAINER_SET_CONTENT_ID
        }));

        let bob_frames =
            decode_all_outbound(&mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound)?;
        let bob_light_updates: Vec<_> = bob_frames
            .iter()
            .filter(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_LIGHT_UPDATE_ID)
            .filter_map(|(_, payload)| {
                multiplayer_packets::decode_clientbound(
                    multiplayer_packets::CLIENTBOUND_LIGHT_UPDATE_ID,
                    payload,
                )
                .ok()
            })
            .collect();
        assert!(
            !bob_light_updates.is_empty(),
            "missing LightUpdate after block edit"
        );
        assert!(bob_light_updates.iter().any(|decoded| matches!(
            decoded,
            ClientboundMultiplayer::LightUpdate { chunk_x, chunk_z, .. }
            if *chunk_x == target_chunk.x && *chunk_z == target_chunk.z
        )));

        // COBBLESTONE_ITEM in hotbar places SURFACE (wire=14), decrements count, and rolls back on occupied target!
        let support = BlockPos {
            x: target.x + 2,
            y: target.y,
            z: target.z,
        };
        let place_pos = BlockPos {
            x: support.x,
            y: support.y + 1,
            z: support.z,
        };
        if let Some(cur) = world.current_block_at(place_pos)
            && cur != AIR
        {
            world.apply_editor_block(place_pos, cur, AIR);
        }
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.slots[7] = Some(RuntimeItemStack::new(
                legacy_to_vanilla_item(COBBLESTONE_ITEM),
                5,
            ));
        }
        let s7 = gameplay::encode_serverbound(
            &ServerboundGameplay::SelectedSlot(7),
            GameplayLimits {
                maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, 0x36, s7.as_bytes());
        if let Some(p) = world.players.get_mut(&e1) {
            p.outbound.clear();
        }
        let support_packed =
            packed_position::pack(support.x, support.y, support.z).map_err(|e| format!("{e:?}"))?;
        let place_cobble = gameplay::encode_serverbound(
            &ServerboundGameplay::UseItemOn(UseItemOn {
                hand: 0,
                packed_position: support_packed,
                face: 1,
                relative_hit: [0.5, 1.0, 0.5],
                inside: false,
                world_border_hit: false,
                sequence: 8,
            }),
            GameplayLimits {
                maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, 0x42, place_cobble.as_bytes());
        assert_eq!(world.current_block_at(place_pos), Some(SURFACE));
        assert_eq!(
            world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .and_then(|p| p.slots[7].as_ref())
                .map(|s| s.count),
            Some(4)
        );
        let alice_place_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound)?;
        assert!(
            alice_place_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_CONTAINER_SET_SLOT_ID)
        );
        // Repeating on now-occupied place_pos refuses placement, keeps count=4, and sends restorative SetSlot!
        world.handle_client_packet(e1, 0x42, place_cobble.as_bytes());
        assert_eq!(
            world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .and_then(|p| p.slots[7].as_ref())
                .map(|s| s.count),
            Some(4)
        );
        let alice_refuse_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound)?;
        assert!(
            alice_refuse_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_CONTAINER_SET_SLOT_ID)
        );
        assert!(alice_refuse_frames.iter().any(|(id, _)| *id == 0x08));

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn survival_predictions_and_observer_attributes() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let uuid = [1; 16];
        let actor = world.admit_player(uuid, "Crafter".into(), Vec::new())?;
        let peer = world.admit_player([2; 16], "Observer".into(), Vec::new())?;
        send_accept_tp(&mut world, actor)?;
        world.flush_all_runtime_events();
        let item = vanilla_items::item_from_name("stone").ok_or("stone")?;
        let player = world
            .coordinator
            .runtime_mut()
            .players
            .get_mut(&uuid)
            .ok_or("actor")?;
        player.slots[9] = Some(RuntimeItemStack::new(item, 3));
        player.cursor = None;
        world
            .players
            .get_mut(&peer)
            .ok_or("observer")?
            .outbound
            .clear();
        world.emit_player_attributes(actor);
        let frames =
            decode_all_outbound(&mut world.players.get_mut(&peer).ok_or("observer")?.outbound)?;
        assert!(
            frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_UPDATE_ATTRIBUTES_ID)
        );
        let session = world.players.get_mut(&actor).ok_or("actor")?;
        session.container_state_id = 32767;
        assert_eq!(session.bump_container_state_id(), 0);
        for (count, expect_sync) in [(3, false), (8, true)] {
            let actor_session = world.players.get_mut(&actor).ok_or("actor")?;
            actor_session.outbound.clear();
            let claim = Some(HashedItemClaim {
                item_id: item.0 as i32,
                count,
                added_components: vec![],
                removed_components: vec![],
            });
            let (slot, carried) = if expect_sync {
                (claim, None)
            } else {
                (None, claim)
            };
            let bytes =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClick {
                    container_id: 0,
                    state_id: actor_session.container_state_id,
                    slot_num: 9,
                    button_num: 0,
                    mode: ContainerClickMode::Pickup,
                    changed_slots: vec![(9, slot)],
                    carried,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                actor,
                multiplayer_packets::SERVERBOUND_CONTAINER_CLICK_ID,
                &bytes,
            );
            let frames =
                decode_all_outbound(&mut world.players.get_mut(&actor).ok_or("actor")?.outbound)?;
            assert_eq!(frames.iter().any(|(id,_)|*id==multiplayer_packets::CLIENTBOUND_CONTAINER_SET_CONTENT_ID),expect_sync);
        }
        let player = world
            .coordinator
            .runtime()
            .players
            .get(&uuid)
            .ok_or("actor")?;
        assert_eq!(player.slots[9].as_ref().map(|s| s.count), Some(3));
        assert!(player.cursor.is_none());
        Ok(())
    }

    #[test]
    fn drinking_syncs_instant_effects_and_scales_only_timed_effects() -> Result<(), String> {
        use gameplay_inventory::{self as c, ItemDataComponent as C};

        let mut world =
            MultiplayerWorld::open_test_with_radius(&test_config()?, YardPolicy::Material64, 8, 0)?;
        let uuid = [1; 16];
        let eid = world
            .admit_player(uuid, "Alice".into(), Vec::new())
            .map_err(str::to_owned)?;
        let potion = vanilla_items::item_from_name("potion").ok_or("potion")?;
        let instant = |id: EffectId, amplifier| {
            c::ConsumeEffect::Apply(c::ApplyEffects {
                probability: 1_u8.into(),
                effects: vec![c::MobEffectInstanceWire {
                    effect_id: i32::from(id.0),
                    details: c::MobEffectDetails {
                        amplifier,
                        duration: 1,
                        ambient: false,
                        show_particles: true,
                        show_icon: true,
                        hidden_effect: None,
                    },
                }],
            })
        };
        let consumable = |effect| {
            C::Consumable(c::ConsumableData {
                seconds: 1_u8.into(),
                animation: 2,
                sound: c::RegistryOrDirect::Reference(0),
                has_particles: false,
                effects: vec![effect],
            })
        };
        let mut totem = RuntimeItemStack::new(
            vanilla_items::item_from_name("totem_of_undying").ok_or("totem")?,
            1,
        )
        .to_java_stack();
        totem.added_components.push(C::DeathProtection(vec![instant(
            EffectId::INSTANT_HEALTH,
            1,
        )]));
        world
            .coordinator
            .runtime_mut()
            .players
            .get_mut(&uuid)
            .ok_or("runtime")?
            .slots[40] = Some(RuntimeItemStack::from_java_stack(&totem).ok_or("custom totem")?);

        for (pid, scale, extra, expected) in [
            (
                PotionId::SWIFTNESS,
                2.,
                Some(consumable(instant(EffectId::INSTANT_DAMAGE, 0))),
                14.,
            ),
            (PotionId::HEALING, 0.5, None, 18.),
            (
                PotionId::WATER,
                1.,
                Some(consumable(instant(EffectId::INSTANT_DAMAGE, 2))),
                9.,
            ),
        ] {
            let mut stack = RuntimeItemStack::new(potion, 1);
            stack.with_potion_id(Some(pid));
            let mut java = stack.to_java_stack();
            java.added_components.push(C::PotionDurationScale(
                c::FiniteF32::new(scale).map_err(|e| format!("{e:?}"))?,
            ));
            java.added_components.extend(extra);
            let player = world.players.get_mut(&eid).ok_or("session")?;
            player.outbound.clear();
            world
                .coordinator
                .runtime_mut()
                .players
                .get_mut(&uuid)
                .ok_or("runtime")?
                .slots[usize::from(player.selected_slot)] =
                Some(RuntimeItemStack::from_java_stack(&java).ok_or("custom potion")?);
            world.handle_use_item(eid, Hand::Main, 1);
            world.world_tick += 32;
            world.sync_open_machines_and_active_actions();
            assert!(world.sync_runtime_entities_and_player_damage().is_empty());
            let rp = world
                .coordinator
                .runtime()
                .players
                .get(&uuid)
                .ok_or("runtime")?;
            assert_eq!(rp.health, expected);
            assert_eq!(
                rp.effects.get(EffectId::SPEED).map(|e| e.duration),
                Some(7200)
            );
            assert_eq!(
                world.coordinator.player(&uuid).ok_or("coordinator")?.health,
                expected
            );
            let player = world.players.get_mut(&eid).ok_or("session")?;
            assert_eq!(player.health, expected);
            let packets = decode_all_outbound(&mut player.outbound)?;
            assert!(packets.iter().any(|(id, bytes)| matches!(
                multiplayer_packets::decode_clientbound(*id, bytes),
                Ok(ClientboundMultiplayer::SetHealth { health, .. }) if health == expected
            )));
        }
        Ok(())
    }

    #[test]
    fn container_scaffolding_and_use_item_dispatch() -> Result<(), String> {
        use ironleaf_storage::actors::{StoredStack, StoredToolWear};
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 8, 0)?;
        assert!(world.can_admit_player(&[1; 16]).is_ok());
        let e1 = world
            .admit_player([1; 16], "Alice".into(), Vec::new())
            .map_err(str::to_owned)?;
        assert!(world.can_admit_player(&[1; 16]).is_err());
        if let Some(p) = world.players.get_mut(&e1) {
            p.outbound.clear();
        }

        // Convert stored tool/item stacks cleanly into wire SlotItemStack values.
        let pick_item = MultiplayerWorld::stored_stack_to_slot_item(Some(StoredStack {
            item: STONE_PICKAXE_ITEM.0,
            count: 1,
            wear: Some(StoredToolWear {
                damage: 5,
                maximum: 131,
            }),
        }));
        assert_eq!(
            pick_item,
            Some(SlotItemStack::with_damage(1037, 1, Some(5)))
        );
        assert!(MultiplayerWorld::stored_stack_to_slot_item(None).is_none());

        // Serverbound UseItem sends sequence acknowledgement.
        let use_bytes = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::UseItem {
            hand: Hand::Main,
            sequence: 19,
            y_rot: 0.0,
            x_rot: 0.0,
        })
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_USE_ITEM_ID, &use_bytes);
        let use_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        assert_eq!(use_frames.len(), 1);
        assert_eq!(use_frames[0].0, 0x04);

        // Open container screen -> ContainerClick -> ContainerClose.
        let cpos = BlockPos { x: 8, y: 65, z: 8 };
        world.open_container_screen(
            e1,
            cpos,
            multiplayer_packets::MENU_TYPE_GENERIC_9X3,
            "Chest",
            vec![pick_item; 27],
        );
        let (cid, open_pos) = world
            .players
            .get(&e1)
            .and_then(|p| p.open_container)
            .ok_or("expected open container")?;
        assert_eq!(cid, 1);
        assert_eq!(open_pos, Some(cpos));
        let open_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        assert!(
            open_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_OPEN_SCREEN_ID)
        );
        assert!(
            open_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_CONTAINER_SET_CONTENT_ID)
        );

        let click_bytes =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClick {
                container_id: cid,
                state_id: 1,
                slot_num: 0,
                button_num: 0,
                mode: ContainerClickMode::Pickup,
                changed_slots: Vec::new(),
                carried: None,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_CONTAINER_CLICK_ID,
            &click_bytes,
        );
        let click_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        assert!(
            click_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_CONTAINER_SET_SLOT_ID)
        );

        let close_bytes =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClose {
                container_id: cid,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_CONTAINER_CLOSE_ID,
            &close_bytes,
        );
        assert!(
            world
                .players
                .get(&e1)
                .is_some_and(|p| p.open_container.is_none())
        );

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn wave3_torches_shared_chests_furnace_smelting_apple_and_drowning() -> Result<(), String> {
        use ironleaf_integration::normal_region::{
            CHEST_ITEM, COAL_ITEM, FURNACE_ITEM, IRON_INGOT_ITEM, RAW_IRON_ITEM, STONE, TORCH_ITEM,
        };
        use ironleaf_wire::primitive::Reader;
        use std::sync::atomic::{AtomicU64, Ordering};

        static SAVE_NEXT: AtomicU64 = AtomicU64::new(1);
        let save_dir = std::env::temp_dir().join(format!(
            "ironleaf-w3-int-{}-{}",
            std::process::id(),
            SAVE_NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&save_dir);
        std::fs::create_dir_all(&save_dir).map_err(|e| e.to_string())?;

        let cfg = test_config()?.with_region_save_dir(Some(save_dir.clone()));
        let chest_pos;
        let furnace_pos;
        {
            let mut world =
                MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 8, 0)?;
            let e1 = world
                .admit_player([1; 16], "Alice".into(), Vec::new())
                .map_err(str::to_owned)?;
            let e2 = world
                .admit_player([2; 16], "Bob".into(), Vec::new())
                .map_err(str::to_owned)?;
            world.step_world_tick()?;
            let base = world.players.get(&e1).ok_or("missing Alice")?.position;
            let bx = base[0].floor() as i32;
            let by = base[1].floor() as i32;
            let bz = base[2].floor() as i32;

            let support = BlockPos {
                x: bx + 1,
                y: by,
                z: bz,
            };
            let support_cur = world.current_block_at(support).unwrap_or(AIR);
            world.apply_editor_block(support, support_cur, STONE);
            let torch_pos = BlockPos {
                x: bx + 2,
                y: by,
                z: bz,
            };
            chest_pos = BlockPos {
                x: bx,
                y: by,
                z: bz + 2,
            };
            furnace_pos = BlockPos {
                x: bx - 1,
                y: by,
                z: bz + 2,
            };
            for air_pos in [torch_pos, chest_pos, furnace_pos] {
                let _ = world.coordinator.runtime_mut().set_block(
                    VanillaDimensionId::Overworld,
                    air_pos,
                    VanillaBlockState::AIR,
                );
            }
            for ground_pos in [
                BlockPos {
                    x: chest_pos.x,
                    y: chest_pos.y - 1,
                    z: chest_pos.z,
                },
                BlockPos {
                    x: furnace_pos.x,
                    y: furnace_pos.y - 1,
                    z: furnace_pos.z,
                },
            ] {
                let _ = world.coordinator.runtime_mut().set_block(
                    VanillaDimensionId::Overworld,
                    ground_pos,
                    legacy_to_vanilla_block(STONE),
                );
            }

            if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
                rp.slots[0] = Some(RuntimeItemStack::new(
                    legacy_to_vanilla_item(STONE_PICKAXE_ITEM),
                    1,
                ));
                rp.slots[1] = Some(RuntimeItemStack::new(legacy_to_vanilla_item(TORCH_ITEM), 4));
                rp.slots[2] = Some(RuntimeItemStack::new(legacy_to_vanilla_item(CHEST_ITEM), 1));
                rp.slots[3] = Some(RuntimeItemStack::new(
                    legacy_to_vanilla_item(FURNACE_ITEM),
                    1,
                ));
                rp.slots[4] = Some(RuntimeItemStack::new(
                    legacy_to_vanilla_item(RAW_IRON_ITEM),
                    1,
                ));
                rp.slots[5] = Some(RuntimeItemStack::new(legacy_to_vanilla_item(COAL_ITEM), 1));
                rp.slots[6] = Some(RuntimeItemStack::new(legacy_to_vanilla_item(APPLE_ITEM), 1));
                rp.food = 10;
            }
            for eid in [e1, e2] {
                if let Some(p) = world.players.get_mut(&eid) {
                    p.outbound.clear();
                }
            }

            let sel_slot = |s: i16| {
                gameplay::encode_serverbound(
                    &ServerboundGameplay::SelectedSlot(s),
                    GameplayLimits {
                        maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
                    },
                )
            };
            // 1. Wall-torch placement on East face (face=5) -> WALL_TORCH_EAST + LightUpdate (emission=14).
            let s1 = sel_slot(1).map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(e1, 0x36, s1.as_bytes());
            let support_packed = packed_position::pack(support.x, support.y, support.z)
                .map_err(|e| format!("{e:?}"))?;
            let place_torch = gameplay::encode_serverbound(
                &ServerboundGameplay::UseItemOn(UseItemOn {
                    hand: 0,
                    packed_position: support_packed,
                    face: 5,
                    relative_hit: [0.5, 0.5, 0.5],
                    inside: false,
                    world_border_hit: false,
                    sequence: 1,
                }),
                GameplayLimits {
                    maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
                },
            )
            .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(e1, 0x42, place_torch.as_bytes());
            assert_eq!(world.current_block_at(torch_pos), Some(WALL_TORCH_EAST));
            let bob_torch_frames = decode_all_outbound(
                &mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound,
            )?;
            assert!(bob_torch_frames.iter().any(|(id, _)| *id == 0x08));
            let torch_light_payload = bob_torch_frames
                .iter()
                .find(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_LIGHT_UPDATE_ID)
                .map(|(_, p)| p)
                .ok_or("missing LightUpdate for wall torch")?;
            let decoded_torch_light = multiplayer_packets::decode_clientbound(
                multiplayer_packets::CLIENTBOUND_LIGHT_UPDATE_ID,
                torch_light_payload,
            )
            .map_err(|e| format!("{e:?}"))?;
            assert!(matches!(
                decoded_torch_light,
                ClientboundMultiplayer::LightUpdate { block_y_mask, ref block_updates, .. }
                if block_y_mask != 0 && !block_updates.is_empty()
            ));

            // 2. Place chest & open by both Alice and Bob -> Alice deposits stone pickaxe slot 0 -> both see SetSlot.
            let s2 = sel_slot(2).map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(e1, 0x36, s2.as_bytes());
            let chest_under_packed =
                packed_position::pack(chest_pos.x, chest_pos.y - 1, chest_pos.z)
                    .map_err(|e| format!("{e:?}"))?;
            let place_chest = gameplay::encode_serverbound(
                &ServerboundGameplay::UseItemOn(UseItemOn {
                    hand: 0,
                    packed_position: chest_under_packed,
                    face: 1,
                    relative_hit: [0.5, 1.0, 0.5],
                    inside: false,
                    world_border_hit: false,
                    sequence: 2,
                }),
                GameplayLimits {
                    maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
                },
            )
            .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(e1, 0x42, place_chest.as_bytes());
            assert_eq!(world.current_block_at(chest_pos), Some(CHEST));

            let chest_packed = packed_position::pack(chest_pos.x, chest_pos.y, chest_pos.z)
                .map_err(|e| format!("{e:?}"))?;
            let open_chest = gameplay::encode_serverbound(
                &ServerboundGameplay::UseItemOn(UseItemOn {
                    hand: 0,
                    packed_position: chest_packed,
                    face: 1,
                    relative_hit: [0.5, 0.5, 0.5],
                    inside: false,
                    world_border_hit: false,
                    sequence: 3,
                }),
                GameplayLimits {
                    maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
                },
            )
            .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(e1, 0x42, open_chest.as_bytes());
            world.handle_client_packet(e2, 0x42, open_chest.as_bytes());
            let alice_cid = world
                .players
                .get(&e1)
                .and_then(|p| p.open_container)
                .ok_or("Alice missing open chest")?
                .0;
            if let Some(p) = world.players.get_mut(&e2) {
                p.outbound.clear();
            }
            let deposit =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClick {
                    container_id: alice_cid,
                    state_id: 1,
                    slot_num: 54,
                    button_num: 0,
                    mode: ContainerClickMode::QuickMove,
                    changed_slots: Vec::new(),
                    carried: None,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_CONTAINER_CLICK_ID,
                &deposit,
            );
            let bob_sync = decode_all_outbound(
                &mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound,
            )?;
            assert!(bob_sync.iter().any(|(id, payload)| {
                *id == multiplayer_packets::CLIENTBOUND_CONTAINER_SET_SLOT_ID
                    && matches!(
                        multiplayer_packets::decode_clientbound(*id, payload),
                        Ok(ClientboundMultiplayer::ContainerSetSlot {
                            slot: 0,
                            item: Some(ref item),
                            ..
                        }) if item.item_id == 1037
                    )
            }));

            // 3. Close chest, place furnace, load raw_iron (slot 4) & coal (slot 5), step -> lit=true + LightUpdate + IRON_INGOT!
            let close_chest =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClose {
                    container_id: alice_cid,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_CONTAINER_CLOSE_ID,
                &close_chest,
            );
            let s3 = sel_slot(3).map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(e1, 0x36, s3.as_bytes());
            let furn_under_packed =
                packed_position::pack(furnace_pos.x, furnace_pos.y - 1, furnace_pos.z)
                    .map_err(|e| format!("{e:?}"))?;
            let place_furn = gameplay::encode_serverbound(
                &ServerboundGameplay::UseItemOn(UseItemOn {
                    hand: 0,
                    packed_position: furn_under_packed,
                    face: 1,
                    relative_hit: [0.5, 1.0, 0.5],
                    inside: false,
                    world_border_hit: false,
                    sequence: 4,
                }),
                GameplayLimits {
                    maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
                },
            )
            .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(e1, 0x42, place_furn.as_bytes());
            let furn_packed = packed_position::pack(furnace_pos.x, furnace_pos.y, furnace_pos.z)
                .map_err(|e| format!("{e:?}"))?;
            let open_furn = gameplay::encode_serverbound(
                &ServerboundGameplay::UseItemOn(UseItemOn {
                    hand: 0,
                    packed_position: furn_packed,
                    face: 1,
                    relative_hit: [0.5, 0.5, 0.5],
                    inside: false,
                    world_border_hit: false,
                    sequence: 5,
                }),
                GameplayLimits {
                    maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
                },
            )
            .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(e1, 0x42, open_furn.as_bytes());
            let furn_cid = world
                .players
                .get(&e1)
                .and_then(|p| p.open_container)
                .ok_or("Alice missing open furnace")?
                .0;
            for slot_num in [34_i16, 35_i16] {
                let qm = multiplayer_packets::encode_serverbound(
                    &ServerboundMultiplayer::ContainerClick {
                        container_id: furn_cid,
                        state_id: 1,
                        slot_num,
                        button_num: 0,
                        mode: ContainerClickMode::QuickMove,
                        changed_slots: Vec::new(),
                        carried: None,
                    },
                )
                .map_err(|e| format!("{e:?}"))?;
                world.handle_client_packet(
                    e1,
                    multiplayer_packets::SERVERBOUND_CONTAINER_CLICK_ID,
                    &qm,
                );
            }
            if let Some(p) = world.players.get_mut(&e1) {
                p.outbound.clear();
            }
            world.step_world_tick()?;
            assert!(
                world
                    .current_block_at_in_dim(VanillaDimensionId::Overworld, furnace_pos)
                    .is_some_and(|vs| vanilla_blocks::get_property(vs, "lit") == Some("true"))
            );
            let lit_frames = decode_all_outbound(
                &mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound,
            )?;
            assert!(
                lit_frames
                    .iter()
                    .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_LIGHT_UPDATE_ID)
            );
            assert!(
                lit_frames
                    .iter()
                    .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_CONTAINER_SET_DATA_ID)
            );
            for _ in 0..200 {
                world.step_world_tick()?;
            }
            assert!(
                world
                    .coordinator
                    .runtime()
                    .dim_runtime(VanillaDimensionId::Overworld)
                    .furnaces
                    .get(&furnace_pos)
                    .and_then(|f| f.output.as_ref())
                    .is_some_and(|s| {
                        s.item == legacy_to_vanilla_item(IRON_INGOT_ITEM) && s.count == 1
                    })
            );

            // 4. Apple eating via UseItem (32 ticks) + drowning DamageEvent("minecraft:drown").
            let s6 = sel_slot(6).map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(e1, 0x36, s6.as_bytes());
            if let Some(p) = world.players.get_mut(&e1) {
                p.outbound.clear();
            }
            let eat_pkt =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::UseItem {
                    hand: Hand::Main,
                    sequence: 9,
                    y_rot: 0.0,
                    x_rot: 0.0,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_USE_ITEM_ID, &eat_pkt);
            for _ in 0..32 {
                world.step_world_tick()?;
            }
            let eat_frames = decode_all_outbound(
                &mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound,
            )?;
            assert!(eat_frames.iter().any(|(id, payload)| {
                *id == multiplayer_packets::CLIENTBOUND_SET_HEALTH_ID
                    && matches!(
                        multiplayer_packets::decode_clientbound(*id, payload),
                        Ok(ClientboundMultiplayer::SetHealth { food: 14, .. })
                    )
            }));

            world
                .coordinator
                .set_player_head_in_water([2; 16], true)
                .map_err(|e| format!("{e:?}"))?;
            if let Some(p) = world.players.get_mut(&e2) {
                p.outbound.clear();
            }
            for _ in 0..320 {
                world.step_world_tick()?;
            }
            let drown_frames = decode_all_outbound(
                &mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound,
            )?;
            let drown_id = world.damage_type_wire_id("minecraft:drown", 9);
            let mut saw_drown_event = false;
            for (id, payload) in &drown_frames {
                if *id == multiplayer_packets::CLIENTBOUND_DAMAGE_EVENT_ID {
                    let mut r = Reader::new(payload);
                    let victim = r.varint().map_err(|e| format!("{e:?}"))?;
                    let src = r.varint().map_err(|e| format!("{e:?}"))?;
                    if victim == e2 && src == drown_id {
                        saw_drown_event = true;
                    }
                }
            }
            assert!(saw_drown_event);

            world.coordinator.shutdown().map_err(|e| format!("{e:?}"))?;
        }

        // 5. Reopen from ILRG v3 save and verify shared chest item + smelted furnace persisted.
        let world2 = MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 8, 0)?;
        assert!(
            world2
                .coordinator
                .runtime()
                .dim_runtime(VanillaDimensionId::Overworld)
                .chest_slots
                .get(&chest_pos)
                .and_then(|slots| slots[0].as_ref())
                .is_some_and(|s| {
                    s.item == legacy_to_vanilla_item(STONE_PICKAXE_ITEM) && s.count == 1
                })
        );
        assert!(
            world2
                .coordinator
                .runtime()
                .dim_runtime(VanillaDimensionId::Overworld)
                .furnaces
                .get(&furnace_pos)
                .and_then(|f| f.output.as_ref())
                .is_some_and(|s| {
                    s.item == legacy_to_vanilla_item(IRON_INGOT_ITEM) && s.count == 1
                })
        );
        let _ = world2.coordinator.shutdown();
        let _ = std::fs::remove_dir_all(&save_dir);
        Ok(())
    }

    #[test]
    fn mob_entity_broadcast_helpers_roundtrip() -> Result<(), String> {
        use ironleaf_java::multiplayer_packets::{
            COW_ENTITY_TYPE_ID, PIG_ENTITY_TYPE_ID, SHEEP_ENTITY_TYPE_ID, ZOMBIE_ENTITY_TYPE_ID,
            decode_clientbound,
        };

        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 8, 1)?;
        let e1 = world.admit_player([1; 16], "Alice".into(), Vec::new())?;
        let e2 = world.admit_player([2; 16], "Bob".into(), Vec::new())?;
        for eid in [e1, e2] {
            if let Some(p) = world.players.get_mut(&eid) {
                p.outbound.clear();
            }
        }

        let spawns = [
            MobSpawnSpec {
                entity_id: 100_001,
                uuid: [0xB1; 16],
                entity_type: PIG_ENTITY_TYPE_ID,
                position: [12.5, 65.0, 8.5],
                velocity: [0.0, 0.0, 0.0],
                yaw: 0.0,
                pitch: 0.0,
                head_yaw: 0.0,
            },
            MobSpawnSpec {
                entity_id: 100_002,
                uuid: [0xB2; 16],
                entity_type: COW_ENTITY_TYPE_ID,
                position: [14.5, 65.0, 8.5],
                velocity: [0.0, 0.0, 0.0],
                yaw: 90.0,
                pitch: 0.0,
                head_yaw: 90.0,
            },
            MobSpawnSpec {
                entity_id: 100_003,
                uuid: [0xB3; 16],
                entity_type: SHEEP_ENTITY_TYPE_ID,
                position: [16.5, 65.0, 8.5],
                velocity: [0.0, 0.0, 0.0],
                yaw: 180.0,
                pitch: 0.0,
                head_yaw: 180.0,
            },
            MobSpawnSpec {
                entity_id: 100_004,
                uuid: [0xB4; 16],
                entity_type: ZOMBIE_ENTITY_TYPE_ID,
                position: [18.5, 65.0, 8.5],
                velocity: [0.0, 0.0, 0.0],
                yaw: 270.0,
                pitch: -4.0,
                head_yaw: 270.0,
            },
        ];
        for spec in &spawns {
            assert!(MultiplayerWorld::mob_spawn_frame(spec).is_some());
            world.broadcast_mob_spawn(spec);
        }
        world.broadcast_mob_move(100_004, [17.75, 65.0, 8.5], 265.0, 0.0, 268.0, true);
        world.broadcast_mob_hurt(
            100_004,
            Some(e1),
            45.0,
            Some([16.0, 65.0, 8.5]),
            "minecraft:player_attack",
        );
        world.broadcast_mob_hurt(100_004, None, 0.0, None, "minecraft:in_fire");
        world.broadcast_mob_remove(vec![100_001, 100_004]);

        for eid in [e1, e2] {
            let frames = decode_all_outbound(
                &mut world
                    .players
                    .get_mut(&eid)
                    .ok_or("missing player")?
                    .outbound,
            )?;
            let mut spawned_types = Vec::new();
            let mut saw_move = false;
            let mut saw_head = false;
            let mut hurt_count = 0usize;
            let mut dmg_count = 0usize;
            let mut saw_remove = false;
            for (pkt_id, payload) in &frames {
                let decoded = decode_clientbound(*pkt_id, payload).map_err(|e| format!("{e:?}"))?;
                match decoded {
                    ClientboundMultiplayer::AddEntity {
                        entity_id,
                        entity_type,
                        ..
                    } => {
                        assert!(entity_id >= 100_000);
                        spawned_types.push(entity_type);
                    }
                    ClientboundMultiplayer::EntityPositionSync {
                        entity_id: 100_004,
                        position,
                        on_ground,
                        ..
                    } => {
                        assert!((position[0] - 17.75).abs() < 1e-6);
                        assert!(on_ground);
                        saw_move = true;
                    }
                    ClientboundMultiplayer::RotateHead {
                        entity_id: 100_004, ..
                    } => {
                        saw_head = true;
                    }
                    ClientboundMultiplayer::HurtAnimation {
                        entity_id: 100_004, ..
                    } => {
                        hurt_count += 1;
                    }
                    ClientboundMultiplayer::DamageEvent {
                        entity_id: 100_004, ..
                    } => {
                        dmg_count += 1;
                    }
                    ClientboundMultiplayer::RemoveEntities(ids) => {
                        assert_eq!(ids, vec![100_001, 100_004]);
                        saw_remove = true;
                    }
                    _ => {}
                }
            }
            assert_eq!(
                spawned_types,
                vec![
                    PIG_ENTITY_TYPE_ID,
                    COW_ENTITY_TYPE_ID,
                    SHEEP_ENTITY_TYPE_ID,
                    ZOMBIE_ENTITY_TYPE_ID,
                ]
            );
            assert!(saw_move && saw_head);
            assert_eq!(hurt_count, 2);
            assert_eq!(dmg_count, 2);
            assert!(saw_remove);
        }

        // Exercise the production tick path too. Starting above the terrain
        // keeps every mob moving regardless of its random idle decisions.
        // The last spawn crosses into the adjacent chunk. The first
        // observer has that terrain. Model a second client that has
        // only received its center chunk and must not see the horse.
        let origin = world.players[&e1].position;
        let center = visibility::chunk(origin);
        world
            .players
            .get_mut(&e2)
            .ok_or("second viewer")?
            .sent_chunks
            .retain(|c| *c == center);
        let mut positions = BTreeMap::new();
        for (i, ty) in [
            EntityTypeId::PIG,
            EntityTypeId::COW,
            EntityTypeId::SHEEP,
            EntityTypeId::ZOMBIE,
            EntityTypeId::HORSE,
        ]
        .into_iter()
        .enumerate()
        {
            let pos = [origin[0] + i as f64 * 2.0, origin[1] + 32.0, origin[2]];
            let id = world
                .coordinator
                .runtime_mut()
                .spawn_mob(VanillaDimensionId::Overworld, ty, pos)
                .map_err(|e| e.to_string())?;
            assert!(world.players[&e1].received_terrain(pos));
            positions.insert(id, pos);
        }
        world.flush_all_runtime_events();
        for viewer in [e1, e2] {
            let mut received = BTreeMap::new();
            let p = world.players.get_mut(&viewer).ok_or("viewer")?;
            for (id, bytes) in decode_all_outbound(&mut p.outbound)? {
                if let ClientboundMultiplayer::AddEntity {
                    entity_id,
                    position,
                    ..
                } = decode_clientbound(id, &bytes).map_err(|e| format!("{e:?}"))?
                    && positions.contains_key(&entity_id)
                {
                    assert!(received.insert(entity_id, position).is_none());
                }
            }
            assert_eq!(received.len(), if viewer == e1 { 5 } else { 4 });
            for (&id, &pos) in &positions {
                assert_eq!(
                    received.get(&id).copied(),
                    p.received_terrain(pos).then_some(pos)
                );
            }
        }
        for _ in 0..16 {
            world.step_world_tick()?;
            let frames =
                decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("viewer")?.outbound)?;
            for (id, bytes) in frames {
                match decode_clientbound(id, &bytes) {
                    Ok(
                        ClientboundMultiplayer::MoveEntityPos {
                            entity_id, delta, ..
                        }
                        | ClientboundMultiplayer::MoveEntityPosRot {
                            entity_id, delta, ..
                        },
                    ) => {
                        if let Some(pos) = positions.get_mut(&entity_id) {
                            for axis in 0..3 {
                                pos[axis] += f64::from(delta[axis]) / 4096.0;
                            }
                        }
                    }
                    Ok(ClientboundMultiplayer::EntityPositionSync { entity_id, .. })
                        if positions.contains_key(&entity_id) =>
                    {
                        return Err("unexpected mob correction".into());
                    }
                    _ => {}
                }
            }
            for (&id, client) in &positions {
                let server = world
                    .coordinator
                    .runtime()
                    .overworld
                    .entities
                    .get(id)
                    .ok_or("mob")?;
                for (a, b) in client.iter().zip(server.pos) {
                    assert!((a - b).abs() <= 1.0 / 4096.0, "mob {id} drifted");
                }
            }
        }

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn wave4_sharded_mobs_packets_porkchop_drop_cooking_eating_and_zombie_burn()
    -> Result<(), String> {
        use ironleaf_integration::normal_region::{
            COOKED_PORKCHOP_ITEM, RAW_PORKCHOP_ITEM, WOODEN_SWORD_ITEM,
        };
        use ironleaf_java::multiplayer_packets::{PIG_ENTITY_TYPE_ID, decode_clientbound};

        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 8, 0)?;
        assert!(world.can_admit_player(&[1; 16]).is_ok());
        let e1 = world
            .admit_player([1; 16], "Alice".into(), Vec::new())
            .map_err(str::to_owned)?;
        assert!(world.can_admit_player(&[1; 16]).is_err());
        world.step_world_tick()?;
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.slots[0] = Some(RuntimeItemStack::new(
                legacy_to_vanilla_item(WOODEN_SWORD_ITEM),
                1,
            ));
            rp.food = 8;
            rp.saturation = 0.0;
        }
        let alice_spawn = world
            .coordinator
            .runtime()
            .players
            .get(&[1; 16])
            .ok_or("missing Alice")?
            .position;
        let pig_id = world
            .coordinator
            .runtime_mut()
            .spawn_mob(
                VanillaDimensionId::Overworld,
                EntityTypeId::PIG,
                [alice_spawn[0] + 1.0, alice_spawn[1], alice_spawn[2]],
            )
            .map_err(|e| format!("{e:?}"))?;
        world.flush_all_runtime_events();

        // Joining player sees active WorldRuntime entities immediately via AddEntity + SetEntityData.
        let e2 = world
            .admit_player([2; 16], "Bob".into(), Vec::new())
            .map_err(str::to_owned)?;
        let bob_join =
            decode_all_outbound(&mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound)?;
        assert!(bob_join.iter().any(|(id, payload)| {
            *id == multiplayer_packets::CLIENTBOUND_ADD_ENTITY_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, payload),
                    Ok(ClientboundMultiplayer::AddEntity {
                        entity_id,
                        entity_type,
                        ..
                    }) if entity_id == pig_id && entity_type == PIG_ENTITY_TYPE_ID
                )
        }));
        assert!(
            bob_join
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_SET_ENTITY_DATA_ID)
        );
        for eid in [e1, e2] {
            if let Some(p) = world.players.get_mut(&eid) {
                p.outbound.clear();
            }
        }

        // Alice saw the spawn live and Bob joined later. Back up Bob's queue
        // for one tick and verify the next delta uses his own spawn baseline.
        world
            .players
            .get_mut(&e2)
            .ok_or("Bob")?
            .outbound
            .resize(MAX_OUTBOUND_QUEUE_FRAMES / 2, Vec::new());
        for step in 1..=2 {
            world
                .coordinator
                .runtime_mut()
                .overworld
                .entities
                .get_mut(pig_id)
                .ok_or("missing pig")?
                .pos[0] += 0.125;
            world.sync_runtime_entities_and_player_damage();
            for eid in [e1, e2] {
                let queue = &mut world.players.get_mut(&eid).ok_or("viewer")?.outbound;
                if eid == e2 && step == 1 {
                    assert_eq!(queue.len(), MAX_OUTBOUND_QUEUE_FRAMES / 2);
                    queue.clear();
                    continue;
                }
                let expected = if eid == e2 { 1024 } else { 512 };
                let moves = decode_all_outbound(queue)?;
                assert!(moves.iter().any(|(id, bytes)| matches!(
                    decode_clientbound(*id, bytes),
                    Ok(ClientboundMultiplayer::MoveEntityPos { entity_id, delta, .. })
                        if entity_id == pig_id && delta == [expected, 0, 0]
                )));
            }
        }

        // Player melee attacks kill Pig -> RemoveEntities + RAW_PORKCHOP_ITEM drop.
        let atk_bytes = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::Attack {
            entity_id: pig_id,
        })
        .map_err(|e| format!("{e:?}"))?;
        for hit in 0..5 {
            if hit > 0 {
                for _ in 0..15 {
                    world.step_world_tick()?;
                }
                if let Some(p_now) = world
                    .coordinator
                    .runtime()
                    .entity_snapshot(VanillaDimensionId::Overworld, pig_id)
                {
                    world.pending_intents.push(PlayerTickIntent {
                        player_uuid: [1; 16],
                        move_to: Some([
                            p_now.position[0] - 1.5,
                            p_now.position[1],
                            p_now.position[2],
                        ]),
                        grounded: Some(true),
                        rotation: None,
                        selected_slot: None,
                        action: None,
                    });
                    world.step_world_tick()?;
                } else {
                    break;
                }
            }
            world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_ATTACK_ID, &atk_bytes);
        }
        assert!(
            world
                .coordinator
                .runtime()
                .entity_snapshot(VanillaDimensionId::Overworld, pig_id)
                .is_none()
        );
        let bob_kill_frames =
            decode_all_outbound(&mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound)?;
        let mut saw_pig_hurt = false;
        let mut saw_death = false;
        for (id, payload) in &bob_kill_frames {
            match decode_clientbound(*id, payload).map_err(|e| format!("{e:?}"))? {
                ClientboundMultiplayer::DamageEvent { entity_id, .. } if entity_id == pig_id => {
                    saw_pig_hurt = true;
                }
                ClientboundMultiplayer::EntityEvent {
                    entity_id,
                    event_id: 3,
                } if entity_id == pig_id => {
                    saw_death = true;
                }
                _ => {}
            }
        }
        assert!(saw_pig_hurt && saw_death);
        assert_eq!(
            world
                .coordinator
                .furnace_rules()
                .smelt_result(RAW_PORKCHOP_ITEM.0),
            Some(COOKED_PORKCHOP_ITEM.0)
        );

        // Eating cooked porkchop via UseItem (32 ticks) restores food (+8) and syncs SetHealth.
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.slots[0] = Some(RuntimeItemStack::new(
                legacy_to_vanilla_item(COOKED_PORKCHOP_ITEM),
                1,
            ));
        }
        if let Some(p) = world.players.get_mut(&e1) {
            p.outbound.clear();
        }
        let use_bytes = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::UseItem {
            hand: Hand::Main,
            sequence: 1,
            y_rot: 0.0,
            x_rot: 0.0,
        })
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_USE_ITEM_ID, &use_bytes);
        for _ in 0..32 {
            world.step_world_tick()?;
        }
        let alice_eat =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound)?;
        assert!(alice_eat.iter().any(|(id, payload)| {
            *id == multiplayer_packets::CLIENTBOUND_SET_HEALTH_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, payload),
                    Ok(ClientboundMultiplayer::SetHealth { food, .. }) if food == 16
                )
        }));

        // Night Zombie attacks Alice -> DamageEvent + SetHealth broadcast.
        // Keep target_alice inside Chunk (0, 0) on flat ground (WorldgenRandom parity shifts
        // surface elevation away from `alice_spawn[0] - 8.0`).
        world
            .coordinator
            .handle_command([1; 16], "/time set night")
            .map_err(|e| format!("{e:?}"))?;
        let offset_x = if alice_spawn[0] < 8.0 { 6.0 } else { -6.0 };
        let target_alice = [alice_spawn[0] + offset_x, alice_spawn[1], alice_spawn[2]];
        let z_offset = if target_alice[0] < 8.0 { 0.8 } else { -0.8 };
        let z_pos = [target_alice[0] + z_offset, target_alice[1], target_alice[2]];
        let stone_vs = vanilla_blocks::block_from_name("stone")
            .and_then(vanilla_blocks::default_state)
            .ok_or("missing stone")?;
        for bx in [target_alice[0].floor() as i32, z_pos[0].floor() as i32] {
            let by = target_alice[1].floor() as i32;
            let bz = target_alice[2].floor() as i32;
            let _ = world.coordinator.runtime_mut().set_block(
                VanillaDimensionId::Overworld,
                BlockPos {
                    x: bx,
                    y: by - 1,
                    z: bz,
                },
                stone_vs,
            );
            for dy in [0, 1] {
                let _ = world.coordinator.runtime_mut().set_block(
                    VanillaDimensionId::Overworld,
                    BlockPos {
                        x: bx,
                        y: by + dy,
                        z: bz,
                    },
                    VanillaBlockState::AIR,
                );
            }
        }
        world.pending_intents.push(PlayerTickIntent {
            player_uuid: [1; 16],
            move_to: Some(target_alice),
            grounded: Some(true),
            rotation: None,
            selected_slot: None,
            action: None,
        });
        world.step_world_tick()?;
        let _z_melee = world
            .coordinator
            .runtime_mut()
            .spawn_mob(VanillaDimensionId::Overworld, EntityTypeId::ZOMBIE, z_pos)
            .map_err(|e| format!("{e:?}"))?;
        for eid in [e1, e2] {
            if let Some(p) = world.players.get_mut(&eid) {
                p.outbound.clear();
            }
        }
        for _ in 0..5 {
            world.step_world_tick()?;
        }
        let alice_hit =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound)?;
        let bob_hit =
            decode_all_outbound(&mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound)?;
        assert!(alice_hit.iter().any(|(id, payload)| {
            *id == multiplayer_packets::CLIENTBOUND_SET_HEALTH_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, payload),
                    Ok(ClientboundMultiplayer::SetHealth { health, .. }) if health < 20.0
                )
        }));
        assert!(bob_hit.iter().any(|(id, payload)| {
            *id == multiplayer_packets::CLIENTBOUND_DAMAGE_EVENT_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, payload),
                    Ok(ClientboundMultiplayer::DamageEvent { entity_id, .. }) if entity_id == e1
                )
        }));

        // Day Zombie in open sky catches fire -> EntityMetadataUpdated (on_fire) or health loss.
        world
            .coordinator
            .handle_command([1; 16], "/time set day")
            .map_err(|e| format!("{e:?}"))?;
        let z_sun = world
            .coordinator
            .runtime_mut()
            .spawn_mob(
                VanillaDimensionId::Overworld,
                EntityTypeId::ZOMBIE,
                [0.5, 85.0, 0.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        for _ in 0..25 {
            world.step_world_tick()?;
        }
        let z_burning = world
            .coordinator
            .runtime()
            .dim_runtime(VanillaDimensionId::Overworld)
            .entities
            .get(z_sun)
            .is_none_or(|e| e.fire_ticks > 0 || e.health < e.max_health);
        assert!(
            z_burning,
            "expected daylight Zombie to burn in WorldRuntime"
        );

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn cold_respawn_waits_for_lighting_without_blocking_or_repeating() -> Result<(), String> {
        let (mut world, eid) = flat_mob_arena()?;
        let dim = VanillaDimensionId::Overworld;
        let uuid = [1; 16];
        let center = ironleaf_world::chunk_position(world.coordinator.runtime().default_spawn_pos);
        let missing = ChunkPos {
            x: center.x + 2,
            z: center.z - 2,
        };
        world.kill_session_player(eid);
        world
            .players
            .get_mut(&eid)
            .ok_or("session")?
            .outbound
            .clear();
        assert!(
            world
                .coordinator
                .runtime_mut()
                .dimensions
                .dimension_mut(dim)
                .unload_chunk(missing)
        );
        world.handle_respawn(eid);
        world.handle_respawn(eid);
        assert_eq!(world.streams.cold_respawns, 1);
        assert_eq!(world.streams.respawns, 0);
        assert!(world.coordinator.player(&uuid).ok_or("shard")?.dead);
        assert!(world.players[&eid].dead && world.players[&eid].outbound.is_empty());
        assert!(
            !world
                .coordinator
                .runtime()
                .dimensions
                .store(dim)
                .is_loaded(missing)
        );
        let tick = world.world_tick;
        world.step_world_tick()?;
        assert_eq!(world.world_tick, tick + 1);
        let until = Instant::now() + Duration::from_secs(90);
        while world.players[&eid].dead {
            assert!(Instant::now() < until, "cold spawn stalled");
            world.poll_chunk_streams()?;
            std::thread::sleep(Duration::from_millis(1));
        }
        world.poll_chunk_streams()?;
        world.handle_respawn(eid);
        assert_eq!(world.streams.respawns, 1);
        assert_eq!(world.streams.generated, 1);
        let receiver = world.players.get_mut(&eid).ok_or("session")?;
        let frames = decode_all_outbound(&mut receiver.outbound)?;
        assert_eq!(
            frames
                .iter()
                .filter(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_RESPAWN_ID)
                .count(),
            1
        );
        assert_eq!(frames.iter().filter(|(id, _)| *id == 0x2e).count(), 9);
        assert_eq!(receiver.health, 20.0);
        assert_eq!(
            receiver.position,
            world.coordinator.runtime().default_spawn_location().1
        );
        // Disconnecting during another cold preparation cancels the request.
        world.kill_session_player(eid);
        world
            .coordinator
            .runtime_mut()
            .set_player_spawnpoint(
                uuid,
                dim,
                BlockPos {
                    x: 120,
                    y: 73,
                    z: 40,
                },
                true,
            )
            .map_err(|e| format!("{e:?}"))?;
        world.handle_respawn(eid);
        assert_eq!(world.streams.cold_respawns, 2);
        world.remove_player(eid);
        world.poll_chunk_streams()?;
        assert_eq!(world.streams.respawns, 1);
        Ok(())
    }

    #[test]
    fn multiplayer_respawn_sends_game_event_chunks_and_restores_entities() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 8, 1)?;
        let e1 = world
            .admit_player([1; 16], "Alice".into(), Vec::new())
            .map_err(str::to_owned)?;
        let e2 = world
            .admit_player([2; 16], "Bob".into(), Vec::new())
            .map_err(str::to_owned)?;
        send_accept_tp(&mut world, e1)?;
        world.coordinator.runtime_mut().set_client_loaded([1; 16]);
        world.step_world_tick()?;
        let spawn = world.coordinator.runtime().default_spawn_location().1;
        let pig_id = world
            .coordinator
            .runtime_mut()
            .spawn_mob(
                VanillaDimensionId::Overworld,
                EntityTypeId::PIG,
                [spawn[0] + 1.5, spawn[1], spawn[2]],
            )
            .map_err(|e| format!("{e:?}"))?;
        if let Some(p) = world.players.get_mut(&e1) {
            p.outbound.clear();
        }

        // Hitting a Pig emits DamageEvent using registered `minecraft:player_attack`.
        let atk_bytes = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::Attack {
            entity_id: pig_id,
        })
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_ATTACK_ID, &atk_bytes);
        let pig_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        assert!(pig_frames.iter().any(|(id, payload)| {
            *id == multiplayer_packets::CLIENTBOUND_DAMAGE_EVENT_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, payload),
                    Ok(ClientboundMultiplayer::DamageEvent {
                        entity_id,
                        source_type_id,
                        ..
                    }) if entity_id == pig_id
                        && source_type_id == ironleaf_java::configuration_exchange::PLAYER_ATTACK_DAMAGE_TYPE_ID
                )
        }));

        // The socket movement handler resolves the fall before it mirrors
        // positions. Start above a known solid landing and use normal steps.
        let x = spawn[0].floor() as i32;
        let z = spawn[2].floor() as i32;
        let stone = vanilla_blocks::default_state_by_name("stone").ok_or("stone")?;
        world
            .coordinator
            .runtime_mut()
            .set_block(
                VanillaDimensionId::Overworld,
                BlockPos { x, y: 134, z },
                stone,
            )
            .map_err(|e| format!("{e:?}"))?;
        let start = [spawn[0], 160.0, spawn[2]];
        world
            .coordinator
            .set_player_position([1; 16], start, [0.0; 2])
            .map_err(|e| format!("{e:?}"))?;
        world.players.get_mut(&e1).ok_or("Alice")?.position = start;
        let mut y = start[1];
        let mut speed = 0.0;
        for _ in 0..40 {
            speed = (speed + 0.08) * 0.98;
            y = (y - speed).max(135.0);
            world.handle_movement(
                e1,
                Movement {
                    position: Some([start[0], y, start[2]]),
                    rotation: None,
                    flags: u8::from(y == 135.0),
                },
            );
            world.step_world_tick()?;
            if y == 135.0 {
                break;
            }
        }
        assert_eq!(world.streams.corrections, 0);
        assert!(world.players.get(&e1).is_some_and(|p| p.dead));
        if let Some(p) = world.players.get_mut(&e1) {
            p.outbound.clear();
        }

        let respawn_bytes = multiplayer_packets::encode_serverbound(
            &ServerboundMultiplayer::ClientCommand(ClientCommandAction::PerformRespawn),
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_CLIENT_COMMAND_ID,
            &respawn_bytes,
        );

        let frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        let ids: Vec<i32> = frames.iter().map(|(id, _)| *id).collect();
        assert!(ids.contains(&multiplayer_packets::CLIENTBOUND_RESPAWN_ID));
        assert!(ids.contains(&0x49)); // PlayerPosition
        assert!(
            frames
                .iter()
                .any(|(id, payload)| *id == 0x27 && payload == &[13, 0, 0, 0, 0])
        );
        assert!(ids.contains(&0x60)); // SetChunkCacheCenter
        assert!(ids.contains(&0x0c)); // ChunkBatchStart
        assert_eq!(ids.iter().filter(|&&id| id == 0x2e).count(), 9);
        assert!(ids.contains(&0x0b)); // ChunkBatchFinish
        assert!(frames.iter().any(|(id, payload)| {
            *id == multiplayer_packets::CLIENTBOUND_SET_HEALTH_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, payload),
                    Ok(ClientboundMultiplayer::SetHealth { health, .. }) if (health - INITIAL_PLAYER_HEALTH).abs() < f32::EPSILON
                )
        }));
        assert!(frames.iter().any(|(id, payload)| {
            *id == 0x65 && encode_player_air_supply_frame(e1, 300).is_ok() && !payload.is_empty()
        }));
        assert!(frames.iter().any(|(id, payload)| {
            *id == multiplayer_packets::CLIENTBOUND_ADD_ENTITY_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, payload),
                    Ok(ClientboundMultiplayer::AddEntity { entity_id, .. }) if entity_id == pig_id
                )
        }));
        assert!(frames.iter().any(|(id, payload)| {
            *id == multiplayer_packets::CLIENTBOUND_ADD_ENTITY_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, payload),
                    Ok(ClientboundMultiplayer::AddEntity { entity_id, .. }) if entity_id == e2
                )
        }));
        let player = world.players.get(&e1).ok_or("missing e1 after respawn")?;
        assert!(player.chunk_flow.waiting());
        assert_eq!(player.sent_chunks.len(), 9);
        assert_eq!(player.last_air_ticks, 300);

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn multiplayer_drowning_syncs_air_supply_entity_data() -> Result<(), String> {
        let frame = encode_player_air_supply_frame(1, 240).map_err(str::to_owned)?;
        let decoded = ironleaf_wire::frame::decode_compressed(
            &frame,
            COMPRESSION_THRESHOLD,
            wire_frame_limits(),
        )
        .map_err(|e| format!("{e:?}"))?
        .ok_or("incomplete frame")?;
        assert_eq!(decoded.id, 0x65);
        // VarInt(1) = [1], DATA_AIR_SUPPLY_ID = 1, EntityDataSerializers.INT = 1,
        // VarInt(240) = [0xf0, 0x01], EOF_MARKER = 255
        assert_eq!(decoded.payload.as_ref(), &[1, 1, 1, 0xf0, 0x01, 255]);

        let mut exchange = core_exchange_with_compression(COMPRESSION_THRESHOLD, None)?;
        let offer_len = exchange.peek_output().ok_or("missing offer")?.len();
        exchange
            .consume_written(offer_len)
            .map_err(|e| format!("{e:?}"))?;
        let mut pack_bytes = Vec::new();
        pack_bytes.push(1);
        for s in ["minecraft", "core", "26.3"] {
            let (lb, ln) = encode_varint(s.len() as i32);
            pack_bytes.extend_from_slice(&lb[..ln]);
            pack_bytes.extend_from_slice(s.as_bytes());
        }
        let reply = ironleaf_wire::frame::encode_compressed(
            7,
            &pack_bytes,
            COMPRESSION_THRESHOLD,
            wire_frame_limits(),
        )
        .map_err(|e| format!("{e:?}"))?;
        exchange
            .receive_consumed(&reply)
            .map_err(|e| format!("{e:?}"))?;
        let data = exchange.peek_output().ok_or("missing config data")?;
        let mut offset = 0_usize;
        let mut saw_player_attack = false;
        let mut saw_fluid_water = false;
        while offset < data.len() {
            let pkt = ironleaf_wire::frame::decode_compressed(
                &data[offset..],
                COMPRESSION_THRESHOLD,
                wire_frame_limits(),
            )
            .map_err(|e| format!("{e:?}"))?
            .ok_or("incomplete config packet")?;
            offset += pkt.consumed;
            if pkt.id == 0x07
                && pkt
                    .payload
                    .windows(b"minecraft:player_attack".len())
                    .any(|w| w == b"minecraft:player_attack")
            {
                saw_player_attack = true;
            }
            if pkt.id == 0x0e
                && pkt
                    .payload
                    .windows(b"minecraft:fluid".len())
                    .any(|w| w == b"minecraft:fluid")
                && pkt
                    .payload
                    .windows(b"minecraft:water".len())
                    .any(|w| w == b"minecraft:water")
            {
                saw_fluid_water = true;
            }
        }
        assert!(saw_player_attack);
        assert!(saw_fluid_water);
        Ok(())
    }

    #[test]
    fn multiplayer_w1_stages_multi_biome_chunk_and_places_w1_blocks() -> Result<(), String> {
        let uuid = "00000000-0000-4000-8000-000000000099";
        let config = RailwayConfig::new(uuid)
            .map_err(|_| "valid uuid")?
            .with_world_mode(crate::railway_config::RailwayWorldMode::OverworldMultiplayer)
            .with_world_seed(42);
        let mut world =
            MultiplayerWorld::open_test_with_radius(&config, YardPolicy::default(), 4, 0)?;
        assert_eq!(world.world_seed, 42);
        let frame = world.stage_chunk_frame(ChunkPos { x: 0, z: 0 })?;
        assert!(!frame.is_empty());
        let decoded = ironleaf_wire::frame::decode_compressed(
            &frame,
            COMPRESSION_THRESHOLD,
            wire_frame_limits(),
        )
        .map_err(|e| format!("{e:?}"))?
        .ok_or("incomplete chunk frame")?;
        assert_eq!(decoded.id, 0x2e);

        let (red_sand, red_sand_wire) =
            multiplayer_placeable_block(ironleaf_integration::normal_region::RED_SAND_ITEM)
                .ok_or("missing red sand placeable")?;
        assert_eq!(red_sand, RED_SAND);
        assert_eq!(multiplayer_wire_block_id(red_sand), Some(red_sand_wire));
        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn multiplayer_w2_smelts_gold_eats_glow_berries_and_places_cave_blocks() -> Result<(), String> {
        use ironleaf_integration::normal_region::{
            DRIPSTONE_BLOCK, DRIPSTONE_BLOCK_ITEM, GLOW_BERRIES_ITEM, GOLD_INGOT_ITEM,
            RAW_GOLD_ITEM,
        };
        assert_eq!(world_furnace_gold_result(), Some(GOLD_INGOT_ITEM.0));
        assert_eq!(
            vanilla_items::item_meta(legacy_to_vanilla_item(GLOW_BERRIES_ITEM))
                .map(|m| (m.nutrition, m.saturation)),
            Some((2, 0.4))
        );
        assert!(is_instant_break_block(CAVE_VINES_LIT));
        assert!(is_instant_break_block(CAVE_VINES_PLANT_LIT));
        assert!(is_instant_break_block(MOSS_CARPET));
        let (drip, drip_wire) = multiplayer_placeable_block(DRIPSTONE_BLOCK_ITEM)
            .ok_or("missing dripstone placeable")?;
        assert_eq!(drip, DRIPSTONE_BLOCK);
        assert_eq!(multiplayer_wire_block_id(drip), Some(drip_wire));
        assert_eq!(multiplayer_wire_item_id(RAW_GOLD_ITEM), Some(1021));
        assert_eq!(multiplayer_wire_item_id(GOLD_INGOT_ITEM), Some(1022));
        Ok(())
    }

    fn world_furnace_gold_result() -> Option<u32> {
        crate::multiplayer_host::FurnaceRules::default()
            .smelt_result(ironleaf_integration::normal_region::RAW_GOLD_ITEM.0)
    }

    #[test]
    fn multiplayer_w3_flora_instant_break_underwater_fluid_and_fuels() {
        use ironleaf_integration::normal_region::{
            ACACIA_LOG_ITEM, BAMBOO, BAMBOO_ITEM, CACTUS, CHARCOAL_ITEM, CHERRY_LOG_ITEM,
            DARK_OAK_LOG_ITEM, JUNGLE_LOG, JUNGLE_LOG_ITEM, MANGROVE_LOG_ITEM, MANGROVE_ROOTS_ITEM,
            PALE_OAK_LOG_ITEM, VINE_NORTH,
        };

        assert!(is_instant_break_block(FERN));
        assert!(is_instant_break_block(KELP));
        assert!(is_instant_break_block(SUGAR_CANE));
        assert!(is_instant_break_block(SUNFLOWER_LOWER));
        assert!(is_instant_break_block(LILY_PAD));
        assert!(!is_instant_break_block(CACTUS));
        assert!(!is_instant_break_block(BAMBOO));
        assert!(!is_instant_break_block(VINE_NORTH));
        assert!(!is_instant_break_block(JUNGLE_LOG));

        assert!(is_region_underwater_flora(KELP));
        assert!(is_region_underwater_flora(KELP_PLANT));
        assert!(is_region_underwater_flora(SEAGRASS));
        assert!(!is_region_underwater_flora(LILY_PAD));

        let rules = crate::multiplayer_host::FurnaceRules::default();
        for log in [
            JUNGLE_LOG_ITEM,
            ACACIA_LOG_ITEM,
            CHERRY_LOG_ITEM,
            DARK_OAK_LOG_ITEM,
            PALE_OAK_LOG_ITEM,
            MANGROVE_LOG_ITEM,
        ] {
            assert_eq!(rules.smelt_result(log.0), Some(CHARCOAL_ITEM.0));
            assert_eq!(rules.fuel_burn_time(log.0), 300);
        }
        assert_eq!(rules.fuel_burn_time(MANGROVE_ROOTS_ITEM.0), 300);
        assert_eq!(rules.fuel_burn_time(BAMBOO_ITEM.0), 50);

        // Passable flora above grass preserves dry-land spawn detection.
        let grass_vs = legacy_to_vanilla_block(GRASS);
        let petals_vs = legacy_to_vanilla_block(PINK_PETALS);
        assert!(vanilla_blocks::blocks_motion(grass_vs));
        assert!(!vanilla_blocks::blocks_motion(petals_vs));
    }

    #[test]
    fn multiplayer_w4_structure_chest_hydrates_loot_emits_block_entity_and_spills_on_break()
    -> Result<(), String> {
        use ironleaf_integration::normal_region::{
            BOOKSHELF_ITEM, BREAD_ITEM, CHEST_WIRE_ID, GOLDEN_APPLE_ITEM, OAK_FENCE_ITEM,
            SPRUCE_PLANKS_ITEM, TNT,
        };
        use ironleaf_wire::primitive::decode_varint;

        assert!(is_instant_break_block(TNT));
        assert_eq!(
            vanilla_items::item_meta(legacy_to_vanilla_item(BREAD_ITEM))
                .map(|m| (m.nutrition, m.saturation)),
            Some((5, 6.0))
        );
        assert_eq!(
            vanilla_items::item_meta(legacy_to_vanilla_item(GOLDEN_APPLE_ITEM))
                .map(|m| (m.nutrition, m.saturation)),
            Some((4, 9.6))
        );
        let rules = crate::multiplayer_host::FurnaceRules::default();
        for fuel in [SPRUCE_PLANKS_ITEM, OAK_FENCE_ITEM, BOOKSHELF_ITEM] {
            assert_eq!(rules.fuel_burn_time(fuel.0), 300);
        }

        let uuid = "00000000-0000-4000-8000-000000000044";
        let config = RailwayConfig::new(uuid)
            .map_err(|_| "valid uuid")?
            .with_world_mode(crate::railway_config::RailwayWorldMode::OverworldMultiplayer)
            .with_world_seed(42);
        let mut world =
            MultiplayerWorld::open_test_with_radius(&config, YardPolicy::default(), 4, 0)?;

        // Pre-filter candidate structure placement chunks via StructurePlanner (microseconds)
        // instead of brute-force generating 2,601 chunks in -25..=25.
        let planner = ironleaf_world::vanilla_structures::StructurePlanner::new(
            VanillaDimensionId::Overworld,
            42,
            None,
        );
        let chest_set_ids: Vec<usize> = [
            "minecraft:shipwrecks",
            "minecraft:buried_treasures",
            "minecraft:desert_pyramids",
            "minecraft:jungle_temples",
            "minecraft:igloos",
            "minecraft:ruined_portals",
            "minecraft:villages",
            "minecraft:pillager_outposts",
        ]
        .iter()
        .filter_map(|name| {
            ironleaf_world::vanilla_structures::structure_set_from_name(name)
                .map(|id| usize::from(id.0))
        })
        .collect();
        let mut found_chest: Option<(ChunkPos, BlockPos)> = None;
        'find_chest: for dist in 1..=25_i32 {
            for cx in -dist..=dist {
                for cz in -dist..=dist {
                    if cx.abs().max(cz.abs()) != dist {
                        continue;
                    }
                    let cpos = ChunkPos { x: cx, z: cz };
                    if !chest_set_ids
                        .iter()
                        .any(|&set_idx| planner.is_placement_chunk_for_set(set_idx, cpos))
                    {
                        continue;
                    }
                    for ox in -1..=1_i32 {
                        for oz in -1..=1_i32 {
                            let check_pos = ChunkPos {
                                x: cx + ox,
                                z: cz + oz,
                            };
                            world
                                .coordinator
                                .runtime_mut()
                                .ensure_chunk(VanillaDimensionId::Overworld, check_pos)
                                .map_err(|e| format!("{e:?}"))?;
                            let bes = world
                                .coordinator
                                .runtime()
                                .dimensions
                                .dimension(VanillaDimensionId::Overworld)
                                .chunk_block_entities(check_pos);
                            if let Some(be) = bes.into_iter().find(|be| be.be_type.0 == 1) {
                                found_chest = Some((check_pos, be.pos));
                                break 'find_chest;
                            }
                        }
                    }
                }
            }
        }
        let (chest_chunk, chest_pos) = found_chest.ok_or("expected a generated structure chest")?;
        let frame = world.stage_chunk_frame(chest_chunk)?;
        let decoded = ironleaf_wire::frame::decode_compressed(
            &frame,
            COMPRESSION_THRESHOLD,
            wire_frame_limits(),
        )
        .map_err(|e| format!("{e:?}"))?
        .ok_or("incomplete frame")?;
        let raw = decoded.payload.as_ref();
        let (hm_count, hm_var_len) = decode_varint(&raw[8..]).map_err(|e| format!("{e:?}"))?;
        let mut cur = 8 + hm_var_len;
        for _ in 0..hm_count {
            let (_, kl) = decode_varint(&raw[cur..]).map_err(|e| format!("{e:?}"))?;
            cur += kl;
            let (longs, ll) = decode_varint(&raw[cur..]).map_err(|e| format!("{e:?}"))?;
            cur += ll + (longs as usize) * 8;
        }
        let (sec_len, sl_len) = decode_varint(&raw[cur..]).map_err(|e| format!("{e:?}"))?;
        cur += sl_len + sec_len as usize;
        let (be_count, be_len) = decode_varint(&raw[cur..]).map_err(|e| format!("{e:?}"))?;
        cur += be_len;
        assert!(be_count >= 1, "expected chunk block entities for chest");
        let mut saw_chest_be = false;
        let expected_xz = (((chest_pos.x.rem_euclid(16)) << 4) | chest_pos.z.rem_euclid(16)) as u8;
        for _ in 0..be_count {
            let pxz = raw[cur];
            let by = i16::from_be_bytes([raw[cur + 1], raw[cur + 2]]);
            cur += 3;
            let (bt, btl) = decode_varint(&raw[cur..]).map_err(|e| format!("{e:?}"))?;
            cur += btl;
            if raw[cur] == 0 {
                cur += 1;
            } else {
                let parsed = ironleaf_nbt::parse_prefix(
                    &raw[cur..],
                    ironleaf_nbt::RootMode::UnnamedNetwork,
                    NbtLimits {
                        maximum_bytes: raw[cur..].len().max(8192),
                        maximum_depth: 16,
                        maximum_tags: 512,
                        maximum_collection_length: 256,
                        maximum_string_bytes: 1024,
                    },
                )
                .map_err(|e| format!("{e:?}"))?;
                cur += parsed.consumed;
            }
            if pxz == expected_xz
                && i32::from(by) == chest_pos.y
                && bt
                    == vanilla_blocks::block_entity_type_from_name("chest")
                        .map_or(1, |id| i32::from(id.0))
            {
                saw_chest_be = true;
            }
        }
        assert!(
            saw_chest_be,
            "expected CHEST block_entity type=1 at {chest_pos:?} (wire={CHEST_WIRE_ID})"
        );

        // Before first interaction, WorldRuntime does not hydrate chest slots on unopened chests.
        assert!(
            !world
                .coordinator
                .runtime()
                .dim_runtime(VanillaDimensionId::Overworld)
                .chest_slots
                .contains_key(&chest_pos)
        );
        world.ensure_structure_container_hydrated(chest_pos, CHEST);
        let non_empty_slots = world
            .coordinator
            .runtime()
            .dim_runtime(VanillaDimensionId::Overworld)
            .chest_slots
            .get(&chest_pos)
            .map_or(0, |slots| slots.iter().flatten().count());
        assert!(non_empty_slots >= 4);

        let _ = world
            .coordinator
            .runtime_mut()
            .admit_or_get_player([0x44; 16], "Tester".into());
        world
            .coordinator
            .runtime_mut()
            .break_block_by_player([0x44; 16], chest_pos)
            .map_err(|e| format!("{e:?}"))?;
        assert!(
            !world
                .coordinator
                .runtime()
                .dim_runtime(VanillaDimensionId::Overworld)
                .chest_slots
                .contains_key(&chest_pos)
        );
        let item_entities = world
            .coordinator
            .runtime()
            .list_dimension_entities(VanillaDimensionId::Overworld)
            .into_iter()
            .filter(|s| s.type_id == EntityTypeId::ITEM)
            .count();
        assert_eq!(item_entities, non_empty_slots + 1);

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn wave1b_inventory_41_slots_click_modes_and_container_id_0() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let e1 = world
            .admit_player([1; 16], "Alice".into(), Vec::new())
            .map_err(str::to_owned)?;
        let e2 = world
            .admit_player([2; 16], "Bob".into(), Vec::new())
            .map_err(str::to_owned)?;

        let iron_sword = vanilla_items::item_from_name("iron_sword").ok_or("missing iron_sword")?;
        let planks = vanilla_items::item_from_name("oak_planks").ok_or("missing oak_planks")?;
        let helmet = vanilla_items::item_from_name("iron_helmet").ok_or("missing iron_helmet")?;
        let shield = vanilla_items::item_from_name("shield").ok_or("missing shield")?;
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.slots[0] = Some(RuntimeItemStack::new(iron_sword, 1));
            rp.slots[9] = Some(RuntimeItemStack::new(planks, 16));
            rp.slots[39] = Some(RuntimeItemStack::new(helmet, 1));
            rp.slots[40] = Some(RuntimeItemStack::new(shield, 1));
        }
        if let Some(p) = world.players.get_mut(&e2) {
            p.outbound.clear();
        }

        // Action=7 (SWAP_ITEM_WITH_OFFHAND) swaps slot 0 and slot 40 and broadcasts all 6 equipment slots.
        let swap_off = gameplay::encode_serverbound(
            &ServerboundGameplay::Action(PlayerAction {
                action: 7,
                packed_position: 0,
                face: 1,
                sequence: 10,
            }),
            GameplayLimits {
                maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, 0x29, swap_off.as_bytes());
        let rp = world
            .coordinator
            .runtime()
            .players
            .get(&[1; 16])
            .ok_or("missing rp")?;
        assert_eq!(rp.slots[0].as_ref().map(|s| s.item), Some(shield));
        assert_eq!(rp.slots[40].as_ref().map(|s| s.item), Some(iron_sword));
        let bob_eq =
            decode_all_outbound(&mut world.players.get_mut(&e2).ok_or("missing e2")?.outbound)?;
        assert!(bob_eq.iter().any(|(id, payload)| {
            *id == multiplayer_packets::CLIENTBOUND_SET_EQUIPMENT_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, payload),
                    Ok(ClientboundMultiplayer::SetEquipment { entity_id, ref slots })
                    if entity_id == e1 && slots.len() == 6
                )
        }));

        // ContainerClick on container_id == 0: Swap planks from inv slot 9 into hotbar slot 1, then craft 4 sticks in 2x2 grid.
        let swap_pkt =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClick {
                container_id: 0,
                state_id: 1,
                slot_num: 9,
                button_num: 1,
                mode: ContainerClickMode::Swap,
                changed_slots: Vec::new(),
                carried: None,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_CONTAINER_CLICK_ID,
            &swap_pkt,
        );
        assert_eq!(
            world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .and_then(|p| p.slots[1].as_ref())
                .map(|s| (s.item, s.count)),
            Some((planks, 16))
        );

        // Pick up planks from hotbar slot 37 (menu slot 37 = rp.slots[1]), place 1 in craft slot 1 and 1 in craft slot 3 -> craft 4 sticks.
        for (slot_num, button_num) in [(37_i16, 0_i8), (1, 1), (3, 1), (37, 0)] {
            let pkt =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClick {
                    container_id: 0,
                    state_id: 1,
                    slot_num,
                    button_num,
                    mode: ContainerClickMode::Pickup,
                    changed_slots: Vec::new(),
                    carried: None,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_CONTAINER_CLICK_ID,
                &pkt,
            );
        }
        let take_sticks =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClick {
                container_id: 0,
                state_id: 1,
                slot_num: 0,
                button_num: 0,
                mode: ContainerClickMode::QuickMove,
                changed_slots: Vec::new(),
                carried: None,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_CONTAINER_CLICK_ID,
            &take_sticks,
        );
        let stick = vanilla_items::item_from_name("stick").ok_or("missing stick")?;
        assert!(
            world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .is_some_and(|p| p
                    .slots
                    .iter()
                    .flatten()
                    .any(|s| s.item == stick && s.count == 4))
        );

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn wave1b_utility_screens_villager_trade_and_trapped_chest() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let e1 = world
            .admit_player([1; 16], "Alice".into(), Vec::new())
            .map_err(str::to_owned)?;
        let base = world.players.get(&e1).ok_or("missing Alice")?.position;
        let bx = base[0].floor() as i32;
        let by = base[1].floor() as i32;
        let bz = base[2].floor() as i32;

        // Place trapped_chest & stonecutter, verify opening both emits OpenScreen.
        let tc_pos = BlockPos {
            x: bx + 1,
            y: by,
            z: bz,
        };
        let sc_pos = BlockPos {
            x: bx + 2,
            y: by,
            z: bz,
        };
        let tc_vs = vanilla_blocks::block_from_name("trapped_chest")
            .and_then(vanilla_blocks::default_state)
            .ok_or("missing trapped_chest")?;
        let sc_vs = vanilla_blocks::block_from_name("stonecutter")
            .and_then(vanilla_blocks::default_state)
            .ok_or("missing stonecutter")?;
        world
            .coordinator
            .runtime_mut()
            .set_block(VanillaDimensionId::Overworld, tc_pos, tc_vs)
            .map_err(|e| format!("{e:?}"))?;
        world
            .coordinator
            .runtime_mut()
            .set_block(VanillaDimensionId::Overworld, sc_pos, sc_vs)
            .map_err(|e| format!("{e:?}"))?;

        let open_tc = gameplay::encode_serverbound(
            &ServerboundGameplay::UseItemOn(UseItemOn {
                hand: 0,
                packed_position: packed_position::pack(tc_pos.x, tc_pos.y, tc_pos.z)
                    .map_err(|e| format!("{e:?}"))?,
                face: 1,
                relative_hit: [0.5, 0.5, 0.5],
                inside: false,
                world_border_hit: false,
                sequence: 1,
            }),
            GameplayLimits {
                maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, 0x42, open_tc.as_bytes());
        assert!(
            world
                .players
                .get(&e1)
                .is_some_and(|p| p.open_container.is_some())
        );

        // Close & test Villager right-click -> OpenScreen(19) + MerchantOffers.
        let vid = world
            .coordinator
            .runtime_mut()
            .spawn_mob(
                VanillaDimensionId::Overworld,
                EntityTypeId::WANDERING_TRADER,
                [base[0] + 1.0, base[1], base[2] + 1.0],
            )
            .map_err(|e| format!("{e:?}"))?;
        if let Some(p) = world.players.get_mut(&e1) {
            p.outbound.clear();
        }
        let interact = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::Interact {
            entity_id: vid,
            hand: Hand::Main,
            location: [0.0, 0.0, 0.0],
            using_secondary_action: false,
        })
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_INTERACT_ID, &interact);
        let frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        assert!(
            frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_OPEN_SCREEN_ID)
        );
        assert!(
            frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_MERCHANT_OFFERS_ID)
        );
        // Select trade 0 via SelectTrade packet.
        let sel_trade =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::SelectTrade {
                slot: 0,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_SELECT_TRADE_ID,
            &sel_trade,
        );

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn wave1b_cross_dim_isolation_boss_bar_sleep_and_runtime_events() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let e1 = world
            .admit_player([1; 16], "Alice".into(), Vec::new())
            .map_err(str::to_owned)?;
        let e2 = world
            .admit_player([2; 16], "Bob".into(), Vec::new())
            .map_err(str::to_owned)?;
        for eid in [e1, e2] {
            if let Some(p) = world.players.get_mut(&eid) {
                p.outbound.clear();
            }
        }

        // Move Bob to the Nether -> Respawn(sea_level=32), GameEvent(13,0), RemoveEntities; Alice stays in Overworld.
        world
            .coordinator
            .runtime_mut()
            .travel_player_dimension([2; 16], VanillaDimensionId::Nether, [0.0, 64.0, 0.0])
            .map_err(|e| format!("{e:?}"))?;
        world.flush_all_runtime_events();

        let bob_frames =
            decode_all_outbound(&mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound)?;
        assert!(bob_frames.iter().any(|(id, payload)| {
            *id == multiplayer_packets::CLIENTBOUND_RESPAWN_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, payload),
                    Ok(ClientboundMultiplayer::Respawn(ref r)) if r.sea_level == 32
                )
        }));
        assert!(
            bob_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_GAME_EVENT_ID)
        );

        // DragonBossBarUpdated lifecycle: only players in End receive Add -> UpdateProgress -> Remove.
        if let Some(p) = world.players.get_mut(&e2) {
            p.dimension = VanillaDimensionId::End;
        }
        if let Some(p) = world.players.get_mut(&e1) {
            p.outbound.clear();
        }
        world
            .coordinator
            .runtime_mut()
            .dragon_fight
            .boss_event
            .visible = true;
        world
            .coordinator
            .runtime_mut()
            .pending_events
            .push(RuntimeEvent::DragonBossBarUpdated);
        world.flush_all_runtime_events();
        let bob_boss =
            decode_all_outbound(&mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound)?;
        assert!(
            bob_boss
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_BOSS_EVENT_ID)
        );
        let alice_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound)?;
        assert!(
            !alice_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_BOSS_EVENT_ID)
        );

        // Cross-dimension attack Alice (Overworld) -> Bob (End) must be ignored!
        let bob_health_before = world.players.get(&e2).ok_or("missing Bob")?.health;
        let atk = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::Attack {
            entity_id: e2,
        })
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_ATTACK_ID, &atk);
        assert_eq!(
            world.players.get(&e2).map(|p| p.health),
            Some(bob_health_before)
        );

        // Sleep night skip: set night (14000), right-click unoccupied bed -> day_time advances to morning (0/24000)!
        world
            .coordinator
            .handle_command([1; 16], "/time set 14000")
            .map_err(|e| format!("{e:?}"))?;
        world.coordinator.runtime_mut().day_time = 14_000;
        let base = world.players.get(&e1).ok_or("missing Alice")?.position;
        let bed_pos = BlockPos {
            x: base[0].floor() as i32 + 1,
            y: base[1].floor() as i32,
            z: base[2].floor() as i32,
        };
        let bed_vs = vanilla_blocks::block_from_name("red_bed")
            .and_then(vanilla_blocks::default_state)
            .and_then(|s| vanilla_blocks::with_property(s, "facing", "north"))
            .and_then(|s| vanilla_blocks::with_property(s, "occupied", "false"))
            .and_then(|s| vanilla_blocks::with_property(s, "part", "foot"))
            .ok_or("missing red_bed")?;
        for bp in [
            bed_pos,
            BlockPos {
                x: bed_pos.x,
                y: bed_pos.y,
                z: bed_pos.z - 1,
            },
        ] {
            world
                .coordinator
                .runtime_mut()
                .set_block(VanillaDimensionId::Overworld, bp, VanillaBlockState::AIR)
                .map_err(|e| format!("{e:?}"))?;
        }
        world
            .coordinator
            .runtime_mut()
            .set_block(VanillaDimensionId::Overworld, bed_pos, bed_vs)
            .map_err(|e| format!("{e:?}"))?;
        let use_bed = gameplay::encode_serverbound(
            &ServerboundGameplay::UseItemOn(UseItemOn {
                hand: 0,
                packed_position: packed_position::pack(bed_pos.x, bed_pos.y, bed_pos.z)
                    .map_err(|e| format!("{e:?}"))?,
                face: 1,
                relative_hit: [0.5, 0.5, 0.5],
                inside: false,
                world_border_hit: false,
                sequence: 99,
            }),
            GameplayLimits {
                maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, 0x42, use_bed.as_bytes());
        assert_ne!(world.coordinator.day_time(), 14_000);

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn wave4_e2e_packets_recipes_vehicles_commands_and_all_7_click_modes() -> Result<(), String> {
        use ironleaf_java::multiplayer_packets::{PlayerInputFlags, decode_clientbound};
        use ironleaf_sim::entities::villager_trades::{VillagerBiomeType, VillagerProfession};
        use ironleaf_sim::entities::{EntityKindState, VillagerOffer, VillagerState};
        use std::sync::atomic::{AtomicU64, Ordering};

        static NEXT_DIR: AtomicU64 = AtomicU64::new(1);
        let save_dir = std::env::temp_dir().join(format!(
            "ironleaf-w4-e2e-inv-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&save_dir);
        std::fs::create_dir_all(&save_dir).map_err(|e| e.to_string())?;

        let cfg = test_config()?.with_region_save_dir(Some(save_dir.clone()));
        let stick_recipe_idx = RECIPE_INDEX
            .iter()
            .position(|r| r.name == "stick")
            .ok_or("missing stick recipe in RECIPE_INDEX")? as i32;
        let oak_planks = vanilla_items::item_from_name("oak_planks").ok_or("missing oak_planks")?;
        let stick = vanilla_items::item_from_name("stick").ok_or("missing stick")?;
        let emerald = vanilla_items::item_from_name("emerald").ok_or("missing emerald")?;
        let bread = vanilla_items::item_from_name("bread").ok_or("missing bread")?;
        let diamond_sword =
            vanilla_items::item_from_name("diamond_sword").ok_or("missing diamond_sword")?;
        let iron_helmet =
            vanilla_items::item_from_name("iron_helmet").ok_or("missing iron_helmet")?;
        let iron_chestplate =
            vanilla_items::item_from_name("iron_chestplate").ok_or("missing iron_chestplate")?;
        let iron_leggings =
            vanilla_items::item_from_name("iron_leggings").ok_or("missing iron_leggings")?;
        let iron_boots = vanilla_items::item_from_name("iron_boots").ok_or("missing iron_boots")?;
        let shield = vanilla_items::item_from_name("shield").ok_or("missing shield")?;

        {
            let mut world =
                MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
            let e1 = world
                .admit_player([1; 16], "Alice".into(), Vec::new())
                .map_err(str::to_owned)?;
            let e2 = world
                .admit_player([2; 16], "Bob".into(), Vec::new())
                .map_err(str::to_owned)?;
            for eid in [e1, e2] {
                if let Some(p) = world.players.get_mut(&eid) {
                    p.outbound.clear();
                }
            }

            // 1. PlayerCommand (StartSprinting / StopSprinting) & PlayerInput (crouch + sprint) -> SetEntityData 0x65.
            let start_sprint =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::PlayerCommand {
                    entity_id: e1,
                    action: PlayerCommandAction::StartSprinting,
                    data: 0,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_PLAYER_COMMAND_ID,
                &start_sprint,
            );
            assert!(
                world
                    .coordinator
                    .runtime()
                    .players
                    .get(&[1; 16])
                    .is_some_and(|p| p.sprinting)
            );
            let bob_sprint = decode_all_outbound(
                &mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound,
            )?;
            assert!(bob_sprint.iter().any(|(id, _)| *id == 0x65));

            let stop_sprint =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::PlayerCommand {
                    entity_id: e1,
                    action: PlayerCommandAction::StopSprinting,
                    data: 0,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_PLAYER_COMMAND_ID,
                &stop_sprint,
            );
            assert!(
                world
                    .coordinator
                    .runtime()
                    .players
                    .get(&[1; 16])
                    .is_some_and(|p| !p.sprinting)
            );

            let input_flags = multiplayer_packets::encode_serverbound(
                &ServerboundMultiplayer::PlayerInput(PlayerInputFlags {
                    forward: true,
                    backward: false,
                    left: false,
                    right: false,
                    jump: true,
                    shift: true,
                    sprint: true,
                }),
            )
            .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_PLAYER_INPUT_ID,
                &input_flags,
            );
            assert!(
                world
                    .coordinator
                    .runtime()
                    .players
                    .get(&[1; 16])
                    .is_some_and(|p| p.crouching && p.sprinting)
            );
            let bob_crouch = decode_all_outbound(
                &mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound,
            )?;
            assert!(bob_crouch.iter().any(|(id, _)| *id == 0x65));

            // Clear shift before mounting/interacting.
            let clear_input = multiplayer_packets::encode_serverbound(
                &ServerboundMultiplayer::PlayerInput(PlayerInputFlags::default()),
            )
            .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_PLAYER_INPUT_ID,
                &clear_input,
            );

            // 2. Boat mount via Interact + PaddleBoat + MoveVehicle + PlayerInput while riding.
            let base = world.players.get(&e1).ok_or("missing Alice")?.position;
            let boat_id = world
                .coordinator
                .runtime_mut()
                .spawn_mob(
                    VanillaDimensionId::Overworld,
                    ironleaf_sim::entities::EntityTypeId::OAK_BOAT,
                    [base[0] + 1.0, base[1], base[2]],
                )
                .map_err(|e| format!("{e:?}"))?;
            world.flush_all_runtime_events();
            let interact_boat =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::Interact {
                    entity_id: boat_id,
                    hand: Hand::Main,
                    location: [0.0; 3],
                    using_secondary_action: false,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_INTERACT_ID,
                &interact_boat,
            );
            let alice_boat_frames = decode_all_outbound(
                &mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound,
            )?;
            assert!(
                alice_boat_frames
                    .iter()
                    .any(|(id, _)| { *id == multiplayer_packets::CLIENTBOUND_SET_PASSENGERS_ID })
            );

            let paddle =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::PaddleBoat {
                    left: true,
                    right: false,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_PADDLE_BOAT_ID,
                &paddle,
            );
            let ride_input = multiplayer_packets::encode_serverbound(
                &ServerboundMultiplayer::PlayerInput(PlayerInputFlags {
                    forward: true,
                    backward: false,
                    left: false,
                    right: false,
                    jump: false,
                    shift: false,
                    sprint: false,
                }),
            )
            .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_PLAYER_INPUT_ID,
                &ride_input,
            );
            let mv_vehicle =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::MoveVehicle {
                    position: [base[0] + 2.0, base[1], base[2]],
                    y_rot: 45.0,
                    x_rot: 0.0,
                    on_ground: true,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_MOVE_VEHICLE_ID,
                &mv_vehicle,
            );
            let alice_mv_frames = decode_all_outbound(
                &mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound,
            )?;
            assert!(alice_mv_frames.iter().any(|(id, payload)| {
                *id == multiplayer_packets::CLIENTBOUND_MOVE_VEHICLE_ID
                    && matches!(
                        decode_clientbound(*id, payload),
                        Ok(ClientboundMultiplayer::MoveVehicle { position, .. })
                        if (position[0] - (base[0] + 2.0)).abs() < 1e-6
                    )
            }));

            // 3. container_id == 0: Armor slots 5..=8, offhand 45, 2x2 PlaceRecipe, and all 7 ContainerClickModes!
            if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
                rp.slots[9] = Some(RuntimeItemStack::with_damage(iron_helmet, 1, 15));
                rp.slots[10] = Some(RuntimeItemStack::new(iron_chestplate, 1));
                rp.slots[11] = Some(RuntimeItemStack::new(iron_leggings, 1));
                rp.slots[12] = Some(RuntimeItemStack::new(iron_boots, 1));
                rp.slots[13] = Some(RuntimeItemStack::new(shield, 1));
                rp.slots[14] = Some(RuntimeItemStack::new(oak_planks, 16));
                rp.slots[15] = Some(RuntimeItemStack::new(oak_planks, 4));
                rp.slots[16] = Some(RuntimeItemStack::new(oak_planks, 4));
                rp.slots[17] = Some(RuntimeItemStack::new(emerald, 8));
            }
            if let Some(p) = world.players.get_mut(&e2) {
                p.outbound.clear();
            }
            let send_click = |w: &mut MultiplayerWorld,
                              cid: i32,
                              slot_num: i16,
                              button_num: i8,
                              mode: ContainerClickMode|
             -> Result<(), String> {
                let bytes = multiplayer_packets::encode_serverbound(
                    &ServerboundMultiplayer::ContainerClick {
                        container_id: cid,
                        state_id: 1,
                        slot_num,
                        button_num,
                        mode,
                        changed_slots: Vec::new(),
                        carried: None,
                    },
                )
                .map_err(|e| format!("{e:?}"))?;
                w.handle_client_packet(
                    e1,
                    multiplayer_packets::SERVERBOUND_CONTAINER_CLICK_ID,
                    &bytes,
                );
                Ok(())
            };

            // QuickMove armor & shield into slots 5..=8 and 45 on container_id == 0.
            for inv_slot in [9_i16, 10, 11, 12, 13] {
                send_click(&mut world, 0, inv_slot, 0, ContainerClickMode::QuickMove)?;
            }
            {
                let rp = world
                    .coordinator
                    .runtime()
                    .players
                    .get(&[1; 16])
                    .ok_or("missing Alice rp")?;
                assert_eq!(
                    rp.slots[39].as_ref().map(|s| (s.item, s.damage)),
                    Some((iron_helmet, 15))
                );
                assert_eq!(rp.slots[38].as_ref().map(|s| s.item), Some(iron_chestplate));
                assert_eq!(rp.slots[37].as_ref().map(|s| s.item), Some(iron_leggings));
                assert_eq!(rp.slots[36].as_ref().map(|s| s.item), Some(iron_boots));
                assert_eq!(rp.slots[40].as_ref().map(|s| s.item), Some(shield));
            }
            let bob_armor = decode_all_outbound(
                &mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound,
            )?;
            assert!(
                bob_armor
                    .iter()
                    .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_SET_EQUIPMENT_ID)
            );

            // PlaceRecipe (2x2 stick) on container_id == 0 -> output slot 0 has sticks, QuickMove takes them.
            let place_2x2 =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::PlaceRecipe {
                    container_id: 0,
                    recipe_display_id: stick_recipe_idx,
                    use_max_items: false,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_PLACE_RECIPE_ID,
                &place_2x2,
            );
            send_click(&mut world, 0, 0, 0, ContainerClickMode::QuickMove)?;
            assert!(
                world
                    .coordinator
                    .runtime()
                    .players
                    .get(&[1; 16])
                    .is_some_and(|p| p.slots.iter().flatten().any(|s| s.item == stick))
            );

            // Remaining click modes on container_id == 0:
            // Pickup + QuickCraft (drag-split across slots 20 & 21) + PickupAll + Swap + Throw + Clone!
            if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
                rp.slots[18] = Some(RuntimeItemStack::new(oak_planks, 10));
                rp.slots[19] = Some(RuntimeItemStack::new(oak_planks, 6));
                rp.slots[20] = None;
                rp.slots[21] = None;
            }
            // Pickup slot 18 (10 planks) onto cursor.
            send_click(&mut world, 0, 18, 0, ContainerClickMode::Pickup)?;
            // QuickCraft phase 0 (start), phase 1 (slot 20), phase 1 (slot 21), phase 2 (end) -> 5 each.
            send_click(&mut world, 0, 20, 0, ContainerClickMode::QuickCraft)?;
            send_click(&mut world, 0, 20, 1, ContainerClickMode::QuickCraft)?;
            send_click(&mut world, 0, 21, 1, ContainerClickMode::QuickCraft)?;
            send_click(&mut world, 0, 21, 2, ContainerClickMode::QuickCraft)?;
            {
                let rp = world
                    .coordinator
                    .runtime()
                    .players
                    .get(&[1; 16])
                    .ok_or("missing rp")?;
                assert_eq!(rp.slots[20].as_ref().map(|s| s.count), Some(5));
                assert_eq!(rp.slots[21].as_ref().map(|s| s.count), Some(5));
            }
            // Pickup slot 20 (5 planks), then PickupAll on slot 20 gathers matching planks (slot 19 & 21) -> cursor count 16!
            send_click(&mut world, 0, 20, 0, ContainerClickMode::Pickup)?;
            send_click(&mut world, 0, 20, 0, ContainerClickMode::PickupAll)?;
            assert!(
                world
                    .coordinator
                    .runtime()
                    .players
                    .get(&[1; 16])
                    .and_then(|p| p.cursor.as_ref())
                    .is_some_and(|c| c.item == oak_planks && c.count >= 16)
            );
            // Put cursor into slot 22, Swap with hotbar 4 (menu 40), Throw 1 from hotbar 4 (menu 40), and exercise Clone.
            send_click(&mut world, 0, 22, 0, ContainerClickMode::Pickup)?;
            send_click(&mut world, 0, 22, 4, ContainerClickMode::Swap)?;
            let count_before_throw = world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .and_then(|p| p.slots[4].as_ref())
                .map_or(0, |s| s.count);
            send_click(&mut world, 0, 40, 0, ContainerClickMode::Throw)?;
            assert_eq!(
                world
                    .coordinator
                    .runtime()
                    .players
                    .get(&[1; 16])
                    .and_then(|p| p.slots[4].as_ref())
                    .map(|s| s.count),
                Some(count_before_throw - 1)
            );
            send_click(&mut world, 0, 40, 2, ContainerClickMode::Clone)?;

            // 4. 3x3 Crafting Table + PlaceRecipe.
            let bx = base[0].floor() as i32;
            let by = base[1].floor() as i32;
            let bz = base[2].floor() as i32;
            let ct_pos = BlockPos {
                x: bx + 1,
                y: by,
                z: bz + 1,
            };
            let ct_vs = vanilla_blocks::block_from_name("crafting_table")
                .and_then(vanilla_blocks::default_state)
                .ok_or("missing crafting_table")?;
            world
                .coordinator
                .runtime_mut()
                .set_block(VanillaDimensionId::Overworld, ct_pos, ct_vs)
                .map_err(|e| format!("{e:?}"))?;
            let open_ct = gameplay::encode_serverbound(
                &ServerboundGameplay::UseItemOn(UseItemOn {
                    hand: 0,
                    packed_position: packed_position::pack(ct_pos.x, ct_pos.y, ct_pos.z)
                        .map_err(|e| format!("{e:?}"))?,
                    face: 1,
                    relative_hit: [0.5, 0.5, 0.5],
                    inside: false,
                    world_border_hit: false,
                    sequence: 20,
                }),
                GameplayLimits {
                    maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
                },
            )
            .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(e1, 0x42, open_ct.as_bytes());
            let ct_cid = world
                .players
                .get(&e1)
                .and_then(|p| p.open_container)
                .ok_or("expected open crafting table")?
                .0;
            let place_3x3 =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::PlaceRecipe {
                    container_id: ct_cid,
                    recipe_display_id: stick_recipe_idx,
                    use_max_items: false,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_PLACE_RECIPE_ID,
                &place_3x3,
            );
            send_click(&mut world, ct_cid, 0, 0, ContainerClickMode::QuickMove)?;
            let close_ct =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClose {
                    container_id: ct_cid,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_CONTAINER_CLOSE_ID,
                &close_ct,
            );

            // 5. Villager trading (Interact -> OpenScreen + MerchantOffers -> SelectTrade -> execute trade).
            let vid = world
                .coordinator
                .runtime_mut()
                .spawn_mob(
                    VanillaDimensionId::Overworld,
                    ironleaf_sim::entities::EntityTypeId::VILLAGER,
                    [base[0] - 1.0, base[1], base[2]],
                )
                .map_err(|e| format!("{e:?}"))?;
            if let Some(ent) = world
                .coordinator
                .runtime_mut()
                .dim_runtime_mut(VanillaDimensionId::Overworld)
                .entities
                .get_mut(vid)
                && let EntityKindState::Mob(ref mut brain) = ent.kind
            {
                let mut vs =
                    VillagerState::new(VillagerBiomeType::Plains, VillagerProfession::Farmer);
                vs.offers.push(VillagerOffer {
                    trade_index: 0,
                    base_cost_a_item: emerald,
                    base_cost_a_count: 1,
                    cost_b_item: None,
                    cost_b_count: 0,
                    result_item: bread,
                    result_count: 4,
                    uses: 0,
                    max_uses: 16,
                    xp: 2,
                    special_price_diff: 0,
                    price_multiplier: 0.05,
                    demand: 0,
                    enchantment_id: None,
                    enchantment_level: 0,
                    potion_id: None,
                    exploration_decoration: None,
                });
                brain.villager = Some(Box::new(vs));
            }
            if let Some(p) = world.players.get_mut(&e1) {
                p.outbound.clear();
            }
            let interact_vil =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::Interact {
                    entity_id: vid,
                    hand: Hand::Main,
                    location: [0.0; 3],
                    using_secondary_action: false,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_INTERACT_ID,
                &interact_vil,
            );
            let mer_frames = decode_all_outbound(
                &mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound,
            )?;
            assert!(mer_frames.iter().any(|(id, payload)| {
                *id == multiplayer_packets::CLIENTBOUND_MERCHANT_OFFERS_ID
                    && matches!(
                        decode_clientbound(*id, payload),
                        Ok(ClientboundMultiplayer::MerchantOffers { ref offers, .. })
                        if offers.len() == 1 && offers[0].result.item_id == bread.0 as i32
                    )
            }));
            let mer_cid = world
                .players
                .get(&e1)
                .and_then(|p| p.open_container)
                .ok_or("missing merchant open")?
                .0;
            let sel_trade =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::SelectTrade {
                    slot: 0,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_SELECT_TRADE_ID,
                &sel_trade,
            );
            send_click(&mut world, mer_cid, 2, 0, ContainerClickMode::Pickup)?;
            send_click(
                &mut world,
                mer_cid,
                3 + 27 + 8,
                0,
                ContainerClickMode::Pickup,
            )?;
            assert!(
                world
                    .coordinator
                    .runtime()
                    .players
                    .get(&[1; 16])
                    .is_some_and(|p| p
                        .slots
                        .iter()
                        .flatten()
                        .any(|s| s.item == bread && s.count == 4))
            );
            let close_mer =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClose {
                    container_id: mer_cid,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_CONTAINER_CLOSE_ID,
                &close_mer,
            );

            // 6. Place worn/damaged sword in slot 0 and save ILRG v3.
            if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
                rp.slots[0] = Some(RuntimeItemStack::with_damage(diamond_sword, 1, 42));
            }
            world
                .coordinator
                .flush_persistence()
                .map_err(|e| format!("{e:?}"))?;
            world.coordinator.shutdown().map_err(|e| format!("{e:?}"))?;
        }

        // 7. Reload from ILRG v3 and verify worn/damaged items survive!
        let mut world2 =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let e1_re = world2
            .admit_player([1; 16], "Alice".into(), Vec::new())
            .map_err(str::to_owned)?;
        {
            let rp = world2
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .ok_or("missing reloaded Alice")?;
            assert_eq!(
                rp.slots[0].as_ref().map(|s| (s.item, s.damage)),
                Some((diamond_sword, 42))
            );
            assert_eq!(
                rp.slots[39].as_ref().map(|s| (s.item, s.damage)),
                Some((iron_helmet, 15))
            );
        }
        let join_frames = decode_all_outbound(
            &mut world2
                .players
                .get_mut(&e1_re)
                .ok_or("missing Alice")?
                .outbound,
        )?;
        assert!(join_frames.iter().any(|(id, _)| *id == 0x12)); // ContainerSetContent with damaged items
        let _ = world2.coordinator.shutdown();
        let _ = std::fs::remove_dir_all(&save_dir);
        Ok(())
    }

    #[test]
    fn wave4_e2e_all_utility_screens_button_clicks_and_rename_item() -> Result<(), String> {
        use ironleaf_java::multiplayer_packets::decode_clientbound;
        use ironleaf_sim::combat_effects::{EnchantmentId, PotionId};

        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 2, 0)?;
        let e1 = world
            .admit_player([1; 16], "Alice".into(), Vec::new())
            .map_err(str::to_owned)?;
        let base = world.players.get(&e1).ok_or("missing Alice")?.position;
        let bx = base[0].floor() as i32;
        let by = base[1].floor() as i32;
        let bz = base[2].floor() as i32;

        let open_block = |w: &mut MultiplayerWorld, pos: BlockPos| -> Result<(i32, i32), String> {
            if let Some(p) = w.players.get_mut(&e1) {
                p.outbound.clear();
            }
            let pkt = gameplay::encode_serverbound(
                &ServerboundGameplay::UseItemOn(UseItemOn {
                    hand: 0,
                    packed_position: packed_position::pack(pos.x, pos.y, pos.z)
                        .map_err(|e| format!("{e:?}"))?,
                    face: 1,
                    relative_hit: [0.5, 0.5, 0.5],
                    inside: false,
                    world_border_hit: false,
                    sequence: 1,
                }),
                GameplayLimits {
                    maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
                },
            )
            .map_err(|e| format!("{e:?}"))?;
            w.handle_client_packet(e1, 0x42, pkt.as_bytes());
            let frames =
                decode_all_outbound(&mut w.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
            let menu_type = frames
                .iter()
                .find_map(|(id, payload)| {
                    if *id == multiplayer_packets::CLIENTBOUND_OPEN_SCREEN_ID
                        && let Ok(ClientboundMultiplayer::OpenScreen { menu_type, .. }) =
                            decode_clientbound(*id, payload)
                    {
                        Some(menu_type)
                    } else {
                        None
                    }
                })
                .ok_or("missing OpenScreen")?;
            let cid = w
                .players
                .get(&e1)
                .and_then(|p| p.open_container)
                .ok_or("missing open_container")?
                .0;
            Ok((cid, menu_type))
        };
        let close_cid = |w: &mut MultiplayerWorld, cid: i32| -> Result<(), String> {
            let bytes =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClose {
                    container_id: cid,
                })
                .map_err(|e| format!("{e:?}"))?;
            w.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_CONTAINER_CLOSE_ID,
                &bytes,
            );
            Ok(())
        };
        let click = |w: &mut MultiplayerWorld,
                     cid: i32,
                     slot_num: i16,
                     mode: ContainerClickMode|
         -> Result<(), String> {
            let bytes =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClick {
                    container_id: cid,
                    state_id: 1,
                    slot_num,
                    button_num: 0,
                    mode,
                    changed_slots: Vec::new(),
                    carried: None,
                })
                .map_err(|e| format!("{e:?}"))?;
            w.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_CONTAINER_CLICK_ID,
                &bytes,
            );
            Ok(())
        };

        let stone_vs = vanilla_blocks::block_from_name("stone")
            .and_then(vanilla_blocks::default_state)
            .ok_or("missing stone")?;
        let place = |w: &mut MultiplayerWorld, idx: i32, name: &str| -> Result<BlockPos, String> {
            let p = BlockPos {
                x: bx + (idx % 4) + 1,
                y: by,
                z: bz + (idx / 4),
            };
            let below = BlockPos {
                x: p.x,
                y: p.y - 1,
                z: p.z,
            };
            let vs = vanilla_blocks::block_from_name(name)
                .and_then(vanilla_blocks::default_state)
                .ok_or_else(|| format!("missing block {name}"))?;
            w.coordinator
                .runtime_mut()
                .set_block(VanillaDimensionId::Overworld, below, stone_vs)
                .map_err(|e| format!("{e:?}"))?;
            w.coordinator
                .runtime_mut()
                .set_block(VanillaDimensionId::Overworld, p, vs)
                .map_err(|e| format!("{e:?}"))?;
            Ok(p)
        };

        let raw_iron = vanilla_items::item_from_name("raw_iron").ok_or("missing raw_iron")?;
        let iron_ingot = vanilla_items::item_from_name("iron_ingot").ok_or("missing iron_ingot")?;
        let raw_porkchop = vanilla_items::item_from_name("porkchop").ok_or("missing porkchop")?;
        let cooked_porkchop =
            vanilla_items::item_from_name("cooked_porkchop").ok_or("missing cooked_porkchop")?;
        let coal = vanilla_items::item_from_name("coal").ok_or("missing coal")?;
        let iron_sword = vanilla_items::item_from_name("iron_sword").ok_or("missing iron_sword")?;
        let lapis = vanilla_items::item_from_name("lapis_lazuli").ok_or("missing lapis_lazuli")?;
        let stone_item = vanilla_items::item_from_name("stone").ok_or("missing stone item")?;
        let potion_item = vanilla_items::item_from_name("potion").ok_or("missing potion")?;
        let nether_wart =
            vanilla_items::item_from_name("nether_wart").ok_or("missing nether_wart")?;
        let blaze_powder =
            vanilla_items::item_from_name("blaze_powder").ok_or("missing blaze_powder")?;
        let smith_tmpl = vanilla_items::item_from_name("netherite_upgrade_smithing_template")
            .ok_or("missing smithing template")?;
        let diamond_sword =
            vanilla_items::item_from_name("diamond_sword").ok_or("missing diamond_sword")?;
        let netherite_ingot =
            vanilla_items::item_from_name("netherite_ingot").ok_or("missing netherite_ingot")?;
        let netherite_sword =
            vanilla_items::item_from_name("netherite_sword").ok_or("missing netherite_sword")?;
        let diamond = vanilla_items::item_from_name("diamond").ok_or("missing diamond")?;

        // 1. BlastFurnace (menu 10) -> smelts raw_iron in 100 ticks.
        let bf_pos = place(&mut world, 0, "blast_furnace")?;
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.slots[0] = Some(RuntimeItemStack::new(raw_iron, 1));
            rp.slots[1] = Some(RuntimeItemStack::new(coal, 1));
        }
        let (bf_cid, bf_menu) = open_block(&mut world, bf_pos)?;
        assert_eq!(bf_menu, 10);
        click(&mut world, bf_cid, 3 + 27, ContainerClickMode::QuickMove)?;
        click(
            &mut world,
            bf_cid,
            3 + 27 + 1,
            ContainerClickMode::QuickMove,
        )?;
        close_cid(&mut world, bf_cid)?;
        for _ in 0..100 {
            world.step_world_tick()?;
        }
        assert_eq!(
            world
                .coordinator
                .runtime()
                .dim_runtime(VanillaDimensionId::Overworld)
                .furnaces
                .get(&bf_pos)
                .and_then(|f| f.output.as_ref())
                .map(|s| s.item),
            Some(iron_ingot)
        );

        // 2. Smoker (menu 22) -> cooks porkchop in 100 ticks.
        let sm_pos = place(&mut world, 1, "smoker")?;
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.slots[0] = Some(RuntimeItemStack::new(raw_porkchop, 1));
            rp.slots[1] = Some(RuntimeItemStack::new(coal, 1));
        }
        let (sm_cid, sm_menu) = open_block(&mut world, sm_pos)?;
        assert_eq!(sm_menu, 22);
        click(&mut world, sm_cid, 3 + 27, ContainerClickMode::QuickMove)?;
        click(
            &mut world,
            sm_cid,
            3 + 27 + 1,
            ContainerClickMode::QuickMove,
        )?;
        close_cid(&mut world, sm_cid)?;
        for _ in 0..100 {
            world.step_world_tick()?;
        }
        assert_eq!(
            world
                .coordinator
                .runtime()
                .dim_runtime(VanillaDimensionId::Overworld)
                .furnaces
                .get(&sm_pos)
                .and_then(|f| f.output.as_ref())
                .map(|s| s.item),
            Some(cooked_porkchop)
        );

        // 3. EnchantingTable (menu 13) + ContainerButtonClick -> enchants iron_sword!
        let enc_pos = place(&mut world, 2, "enchanting_table")?;
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.xp_level = 30;
            rp.slots[0] = Some(RuntimeItemStack::new(iron_sword, 1));
            rp.slots[1] = Some(RuntimeItemStack::new(lapis, 3));
        }
        let (enc_cid, enc_menu) = open_block(&mut world, enc_pos)?;
        assert_eq!(enc_menu, 13);
        click(&mut world, enc_cid, 2 + 27, ContainerClickMode::QuickMove)?;
        click(
            &mut world,
            enc_cid,
            2 + 27 + 1,
            ContainerClickMode::QuickMove,
        )?;
        let enc_btn = multiplayer_packets::encode_serverbound(
            &ServerboundMultiplayer::ContainerButtonClick {
                container_id: enc_cid,
                button_id: 2,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_CONTAINER_BUTTON_CLICK_ID,
            &enc_btn,
        );
        click(&mut world, enc_cid, 0, ContainerClickMode::QuickMove)?;
        close_cid(&mut world, enc_cid)?;
        let enchanted_sword = world
            .coordinator
            .runtime()
            .players
            .get(&[1; 16])
            .and_then(|p| p.slots.iter().flatten().find(|s| s.item == iron_sword))
            .cloned()
            .ok_or("missing enchanted iron_sword")?;
        assert!(!enchanted_sword.enchantments().is_empty());

        // 4. Anvil (menu 8) + RenameItem -> renames sword to "Excalibur"!
        let anv_pos = place(&mut world, 3, "anvil")?;
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.xp_level = 20;
            rp.slots[2] = Some(RuntimeItemStack::new(iron_sword, 1));
        }
        let (anv_cid, anv_menu) = open_block(&mut world, anv_pos)?;
        assert_eq!(anv_menu, 8);
        click(
            &mut world,
            anv_cid,
            3 + 27 + 2,
            ContainerClickMode::QuickMove,
        )?;
        let rename_pkt =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::RenameItem {
                name: "Excalibur".to_owned(),
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_RENAME_ITEM_ID,
            &rename_pkt,
        );
        click(&mut world, anv_cid, 2, ContainerClickMode::QuickMove)?;
        close_cid(&mut world, anv_cid)?;
        assert!(
            world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .is_some_and(|p| p
                    .slots
                    .iter()
                    .flatten()
                    .any(|s| s.custom_name_text().as_deref() == Some("Excalibur")))
        );

        // 5. Stonecutter (menu 24) + ContainerButtonClick.
        let sc_pos = place(&mut world, 4, "stonecutter")?;
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.slots[3] = Some(RuntimeItemStack::new(stone_item, 1));
        }
        let (sc_cid, sc_menu) = open_block(&mut world, sc_pos)?;
        assert_eq!(sc_menu, 24);
        click(
            &mut world,
            sc_cid,
            2 + 27 + 3,
            ContainerClickMode::QuickMove,
        )?;
        let sc_btn = multiplayer_packets::encode_serverbound(
            &ServerboundMultiplayer::ContainerButtonClick {
                container_id: sc_cid,
                button_id: 0,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_CONTAINER_BUTTON_CLICK_ID,
            &sc_btn,
        );
        click(&mut world, sc_cid, 1, ContainerClickMode::QuickMove)?;
        close_cid(&mut world, sc_cid)?;

        // 6. BrewingStand (menu 11).
        let br_pos = place(&mut world, 5, "brewing_stand")?;
        let mut water_bottle = RuntimeItemStack::new(potion_item, 1);
        water_bottle.with_potion_id(Some(PotionId::WATER));
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.slots[4] = Some(water_bottle);
            rp.slots[5] = Some(RuntimeItemStack::new(nether_wart, 1));
            rp.slots[6] = Some(RuntimeItemStack::new(blaze_powder, 1));
        }
        let (br_cid, br_menu) = open_block(&mut world, br_pos)?;
        assert_eq!(br_menu, 11);
        click(
            &mut world,
            br_cid,
            5 + 27 + 4,
            ContainerClickMode::QuickMove,
        )?;
        click(
            &mut world,
            br_cid,
            5 + 27 + 5,
            ContainerClickMode::QuickMove,
        )?;
        click(
            &mut world,
            br_cid,
            5 + 27 + 6,
            ContainerClickMode::QuickMove,
        )?;
        close_cid(&mut world, br_cid)?;
        for _ in 0..400 {
            world.step_world_tick()?;
        }
        assert_eq!(
            world
                .coordinator
                .runtime()
                .dim_runtime(VanillaDimensionId::Overworld)
                .brewing_stands
                .get(&br_pos)
                .and_then(|b| b.bottles[0])
                .map(|b| b.potion),
            Some(PotionId::AWKWARD)
        );

        // 7. SmithingTable (menu 21) -> upgrades diamond_sword to netherite_sword!
        let smt_pos = place(&mut world, 6, "smithing_table")?;
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.slots[4] = Some(RuntimeItemStack::new(smith_tmpl, 1));
            rp.slots[5] = Some(RuntimeItemStack::new(diamond_sword, 1));
            rp.slots[6] = Some(RuntimeItemStack::new(netherite_ingot, 1));
        }
        let (smt_cid, smt_menu) = open_block(&mut world, smt_pos)?;
        assert_eq!(smt_menu, 21);
        click(
            &mut world,
            smt_cid,
            4 + 27 + 4,
            ContainerClickMode::QuickMove,
        )?;
        click(
            &mut world,
            smt_cid,
            4 + 27 + 5,
            ContainerClickMode::QuickMove,
        )?;
        click(
            &mut world,
            smt_cid,
            4 + 27 + 6,
            ContainerClickMode::QuickMove,
        )?;
        click(&mut world, smt_cid, 3, ContainerClickMode::QuickMove)?;
        close_cid(&mut world, smt_cid)?;
        assert!(
            world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .is_some_and(|p| p.slots.iter().flatten().any(|s| s.item == netherite_sword))
        );

        // 8. Grindstone (menu 15) -> disenchants sword!
        let gr_pos = place(&mut world, 7, "grindstone")?;
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.slots.fill(None);
            let mut ench_sw = RuntimeItemStack::new(iron_sword, 1);
            ench_sw.with_enchantments(&[(EnchantmentId(12), 2)], false);
            rp.slots[7] = Some(ench_sw);
        }
        let (gr_cid, gr_menu) = open_block(&mut world, gr_pos)?;
        assert_eq!(gr_menu, 15);
        click(
            &mut world,
            gr_cid,
            3 + 27 + 7,
            ContainerClickMode::QuickMove,
        )?;
        click(&mut world, gr_cid, 2, ContainerClickMode::QuickMove)?;
        close_cid(&mut world, gr_cid)?;
        assert!(
            world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .is_some_and(|p| p
                    .slots
                    .iter()
                    .flatten()
                    .any(|s| s.item == iron_sword && s.enchantments().is_empty()))
        );

        // 9-14: Barrel (2), ShulkerBox (20), EnderChest (2), Hopper (16), Dispenser (6), Dropper (6).
        for (idx, block_name, expected_menu, clen) in [
            (8, "barrel", 2_i32, 27_i16),
            (9, "shulker_box", 20, 27),
            (10, "ender_chest", 2, 27),
            (11, "hopper", 16, 5),
            (12, "dispenser", 6, 9),
            (13, "dropper", 6, 9),
        ] {
            let pos = place(&mut world, idx, block_name)?;
            if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
                rp.slots[8] = Some(RuntimeItemStack::new(diamond, 1));
            }
            let (cid, menu) = open_block(&mut world, pos)?;
            assert_eq!(menu, expected_menu, "menu mismatch for {block_name}");
            click(
                &mut world,
                cid,
                clen + 27 + 8,
                ContainerClickMode::QuickMove,
            )?;
            close_cid(&mut world, cid)?;
        }
        assert_eq!(
            world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .and_then(|p| p.ender_chest[0].as_ref())
                .map(|s| s.item),
            Some(diamond)
        );

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn wave4_e2e_entities_combat_weather_sleep_portals_and_dragon_persistence() -> Result<(), String>
    {
        use ironleaf_java::multiplayer_packets::decode_clientbound;
        use std::sync::atomic::{AtomicU64, Ordering};

        static NEXT_DIR: AtomicU64 = AtomicU64::new(1);
        let save_dir = std::env::temp_dir().join(format!(
            "ironleaf-w4-e2e-world-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&save_dir);
        std::fs::create_dir_all(&save_dir).map_err(|e| e.to_string())?;

        let cfg = test_config()?.with_region_save_dir(Some(save_dir.clone()));
        {
            let mut world =
                MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
            let e1 = world
                .admit_player([1; 16], "Alice".into(), Vec::new())
                .map_err(str::to_owned)?;
            let e2 = world
                .admit_player([2; 16], "Bob".into(), Vec::new())
                .map_err(str::to_owned)?;
            for eid in [e1, e2] {
                if let Some(p) = world.players.get_mut(&eid) {
                    p.outbound.clear();
                }
            }

            // 1. Live EntitySpawned + SetEntityData 0x65 + entity combat.
            let base = world.players.get(&e1).ok_or("missing Alice")?.position;
            let z_id = world
                .coordinator
                .runtime_mut()
                .spawn_mob(
                    VanillaDimensionId::Overworld,
                    EntityTypeId::ZOMBIE,
                    [base[0] + 1.5, base[1], base[2]],
                )
                .map_err(|e| format!("{e:?}"))?;
            world.flush_all_runtime_events();
            let spawn_frames = decode_all_outbound(
                &mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound,
            )?;
            assert!(
                spawn_frames
                    .iter()
                    .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_ADD_ENTITY_ID)
            );
            assert!(spawn_frames.iter().any(|(id, _)| *id == 0x65));

            let atk = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::Attack {
                entity_id: z_id,
            })
            .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_ATTACK_ID, &atk);
            let bob_hurt = decode_all_outbound(
                &mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound,
            )?;
            assert!(bob_hurt.iter().any(|(id, payload)| {
                *id == multiplayer_packets::CLIENTBOUND_DAMAGE_EVENT_ID
                    && matches!(
                        decode_clientbound(*id, payload),
                        Ok(ClientboundMultiplayer::DamageEvent { entity_id, .. }) if entity_id == z_id
                    )
            }));

            // Finish killing the Zombie so MonstersNearby does not block bed sleep later.
            if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
                rp.slots[0] = Some(RuntimeItemStack::new(
                    vanilla_items::item_from_name("netherite_sword")
                        .ok_or("missing netherite_sword")?,
                    1,
                ));
            }
            for _ in 0..3 {
                if world
                    .coordinator
                    .runtime()
                    .entity_snapshot(VanillaDimensionId::Overworld, z_id)
                    .is_none()
                {
                    break;
                }
                for _ in 0..11 {
                    world.step_world_tick()?;
                }
                world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_ATTACK_ID, &atk);
            }
            assert!(
                world
                    .coordinator
                    .runtime()
                    .entity_snapshot(VanillaDimensionId::Overworld, z_id)
                    .is_none(),
                "expected Zombie to die before bed sleep"
            );

            // 2. WeatherChanged -> GameEvent(1) & GameEvent(7).
            if let Some(p) = world.players.get_mut(&e1) {
                p.outbound.clear();
            }
            {
                let w = &mut world.coordinator.runtime_mut().weather;
                w.set_rain(600);
                w.rain_level = 0.35;
            }
            world.step_world_tick()?;
            let weather_frames = decode_all_outbound(
                &mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound,
            )?;
            assert!(weather_frames.iter().any(|(id, payload)| {
                *id == multiplayer_packets::CLIENTBOUND_GAME_EVENT_ID
                    && matches!(
                        decode_clientbound(*id, payload),
                        Ok(ClientboundMultiplayer::GameEvent { event_id: 1, .. })
                    )
            }));
            assert!(weather_frames.iter().any(|(id, payload)| {
                *id == multiplayer_packets::CLIENTBOUND_GAME_EVENT_ID
                    && matches!(
                        decode_clientbound(*id, payload),
                        Ok(ClientboundMultiplayer::GameEvent { event_id: 7, param }) if param > 0.0
                    )
            }));

            // 3. Bed sleep night-skip persists across subsequent ticks (not overwritten by coordinator day_time).
            world
                .coordinator
                .runtime_mut()
                .set_gamerule("players_sleeping_percentage", "50")
                .map_err(|e| format!("{e:?}"))?;
            world.coordinator.runtime_mut().weather.set_clear(600);
            world
                .coordinator
                .handle_command([1; 16], "/time set 14000")
                .map_err(|e| format!("{e:?}"))?;
            world.coordinator.runtime_mut().day_time = 14_000;
            let bed_pos = BlockPos {
                x: base[0].floor() as i32 + 1,
                y: base[1].floor() as i32,
                z: base[2].floor() as i32,
            };
            let bed_vs = vanilla_blocks::block_from_name("red_bed")
                .and_then(vanilla_blocks::default_state)
                .and_then(|s| vanilla_blocks::with_property(s, "facing", "north"))
                .and_then(|s| vanilla_blocks::with_property(s, "occupied", "false"))
                .and_then(|s| vanilla_blocks::with_property(s, "part", "foot"))
                .ok_or("missing red_bed")?;
            for bp in [
                bed_pos,
                BlockPos {
                    x: bed_pos.x,
                    y: bed_pos.y,
                    z: bed_pos.z - 1,
                },
            ] {
                world
                    .coordinator
                    .runtime_mut()
                    .set_block(VanillaDimensionId::Overworld, bp, VanillaBlockState::AIR)
                    .map_err(|e| format!("{e:?}"))?;
            }
            world
                .coordinator
                .runtime_mut()
                .set_block(VanillaDimensionId::Overworld, bed_pos, bed_vs)
                .map_err(|e| format!("{e:?}"))?;
            let use_bed = gameplay::encode_serverbound(
                &ServerboundGameplay::UseItemOn(UseItemOn {
                    hand: 0,
                    packed_position: packed_position::pack(bed_pos.x, bed_pos.y, bed_pos.z)
                        .map_err(|e| format!("{e:?}"))?,
                    face: 1,
                    relative_hit: [0.5, 0.5, 0.5],
                    inside: false,
                    world_border_hit: false,
                    sequence: 99,
                }),
                GameplayLimits {
                    maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
                },
            )
            .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(e1, 0x42, use_bed.as_bytes());
            let morning_time = world.coordinator.day_time();
            assert!(morning_time < 1_000);
            for _ in 0..5 {
                world.step_world_tick()?;
            }
            assert_eq!(world.coordinator.day_time(), morning_time + 5);
            assert_eq!(
                world.coordinator.runtime().day_time % 24_000,
                (morning_time + 5) as u64
            );

            // 4. Nether & End portal travel + EndDragonFight persistence via ILRG v3.
            world
                .coordinator
                .runtime_mut()
                .travel_player_dimension([1; 16], VanillaDimensionId::Nether, [2.0, 64.0, 2.0])
                .map_err(|e| format!("{e:?}"))?;
            world.flush_all_runtime_events();
            let nether_frames = decode_all_outbound(
                &mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound,
            )?;
            assert!(nether_frames.iter().any(|(id, payload)| {
                *id == multiplayer_packets::CLIENTBOUND_RESPAWN_ID
                    && matches!(
                        decode_clientbound(*id, payload),
                        Ok(ClientboundMultiplayer::Respawn(ref r))
                        if r.dimension_key == "minecraft:the_nether" && r.sea_level == 32
                    )
            }));

            world
                .coordinator
                .runtime_mut()
                .travel_player_dimension([1; 16], VanillaDimensionId::End, [0.0, 65.0, 0.0])
                .map_err(|e| format!("{e:?}"))?;
            world.flush_all_runtime_events();
            let end_frames = decode_all_outbound(
                &mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound,
            )?;
            assert!(end_frames.iter().any(|(id, payload)| {
                *id == multiplayer_packets::CLIENTBOUND_RESPAWN_ID
                    && matches!(
                        decode_clientbound(*id, payload),
                        Ok(ClientboundMultiplayer::Respawn(ref r))
                        if r.dimension_key == "minecraft:the_end" && r.sea_level == 0
                    )
            }));

            {
                let df = &mut world.coordinator.runtime_mut().dragon_fight;
                df.dragon_killed = true;
                df.previously_killed = true;
                df.gateways = vec![0, 5];
                df.crystals_alive = 3;
                df.boss_event.progress = 0.5;
            }
            world.coordinator.sync_day_time_from_runtime();
            world
                .coordinator
                .flush_persistence()
                .map_err(|e| format!("{e:?}"))?;
            world.coordinator.shutdown().map_err(|e| format!("{e:?}"))?;
        }

        let mut world2 =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let df2 = &world2.coordinator.runtime().dragon_fight;
        assert!(df2.dragon_killed);
        assert!(df2.previously_killed);
        assert_eq!(df2.gateways, vec![0, 5]);
        assert_eq!(df2.crystals_alive, 3);
        // The portal destination must survive a restart, but the player
        // only becomes an active entity when they reconnect.
        assert!(world2.coordinator.runtime().players.is_empty());
        let saved = world2
            .coordinator
            .loaded_checkpoint()
            .and_then(|cp| cp.players.iter().find(|p| p.player_uuid == [1; 16]))
            .ok_or("missing saved location")?;
        assert_eq!(saved.dimension_key, VanillaDimensionId::End.as_str());
        let saved_position = saved.position;
        let rejoined = world2.admit_player([1; 16], "Alice".into(), Vec::new())?;
        assert_eq!(world2.players[&rejoined].dimension, VanillaDimensionId::End);
        assert_eq!(world2.players[&rejoined].position, saved_position);
        assert_eq!(world2.coordinator.runtime().players.len(), 1);
        assert_eq!(
            world2
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .map(|p| p.dimension),
            Some(VanillaDimensionId::End)
        );
        let _ = world2.coordinator.shutdown();
        let _ = std::fs::remove_dir_all(&save_dir);
        Ok(())
    }

    #[test]
    fn wave4_tcp_socket_roundtrip_varint_framing_and_shutdown_flush() -> Result<(), String> {
        use ironleaf_java::multiplayer_packets::decode_clientbound;
        use std::{
            io::{Read, Write},
            net::{TcpListener, TcpStream},
            sync::atomic::{AtomicU64, Ordering},
        };

        static NEXT_DIR: AtomicU64 = AtomicU64::new(1);
        let save_dir = std::env::temp_dir().join(format!(
            "ironleaf-w4-tcp-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&save_dir);
        std::fs::create_dir_all(&save_dir).map_err(|e| e.to_string())?;

        let cfg = test_config()?.with_region_save_dir(Some(save_dir.clone()));
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;

        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let e1 = world
            .admit_player([1; 16], "Alice".into(), Vec::new())
            .map_err(str::to_owned)?;

        let peer = world
            .admit_player([2; 16], "Observer".into(), Vec::new())
            .map_err(str::to_owned)?;
        let client_handle = std::thread::spawn(move || -> Result<(), String> {
            let mut stream = TcpStream::connect(addr).map_err(|e| e.to_string())?;
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .map_err(|e| e.to_string())?;
            let limits = wire_frame_limits();
            let mut buf = Vec::new();
            let mut tmp = [0u8; 4096];
            let mut saw_join = false;
            let mut chunk_count = 0_usize;
            let mut saw_peer_attributes = false;
            while !saw_join || chunk_count < 1 || !saw_peer_attributes {
                let n = stream.read(&mut tmp).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
                while let Some(pkt) = decode_compressed(&buf, COMPRESSION_THRESHOLD, limits)
                    .map_err(|e| format!("{e:?}"))?
                {
                    let consumed = pkt.consumed;
                    if pkt.id == 0x32 {
                        saw_join = true;
                    } else if pkt.id == 0x2e {
                        chunk_count += 1;
                    } else if pkt.id == multiplayer_packets::CLIENTBOUND_UPDATE_ATTRIBUTES_ID
                        && let Ok(ClientboundMultiplayer::UpdateAttributes {
                            entity_id,
                            attributes,
                        }) = decode_clientbound(pkt.id, &pkt.payload)
                        && entity_id == peer
                        && !attributes.is_empty()
                    {
                        saw_peer_attributes = true;
                    }
                    buf.drain(..consumed);
                }
            }
            assert!(saw_join && chunk_count >= 1 && saw_peer_attributes);

            // Send real compressed VarInt frame for `/time set noon` over TCP socket.
            let cmd =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ChatCommand {
                    command: "time set noon".to_owned(),
                })
                .map_err(|e| format!("{e:?}"))?;
            let frame = encode_compressed(
                multiplayer_packets::SERVERBOUND_CHAT_COMMAND_ID,
                &cmd,
                COMPRESSION_THRESHOLD,
                limits,
            )
            .map_err(|e| format!("{e:?}"))?;
            stream.write_all(&frame).map_err(|e| e.to_string())?;
            stream.flush().map_err(|e| e.to_string())?;

            let mut saw_noon = false;
            while !saw_noon {
                let n = stream.read(&mut tmp).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
                while let Some(pkt) = decode_compressed(&buf, COMPRESSION_THRESHOLD, limits)
                    .map_err(|e| format!("{e:?}"))?
                {
                    let consumed = pkt.consumed;
                    if pkt.id == multiplayer_packets::CLIENTBOUND_SET_TIME_ID
                        && let Ok(ClientboundMultiplayer::SetTime {
                            overworld_ticks, ..
                        }) = decode_clientbound(pkt.id, &pkt.payload)
                        && overworld_ticks == 6_000
                    {
                        saw_noon = true;
                    }
                    buf.drain(..consumed);
                }
            }
            assert!(saw_noon, "expected SetTime(6000) over real TCP socket");
            let _ = stream.shutdown(std::net::Shutdown::Write);
            Ok(())
        });

        let (mut server_stream, _) = listener.accept().map_err(|e| e.to_string())?;
        server_stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .map_err(|e| e.to_string())?;

        while let Some(frame) = world
            .players
            .get_mut(&e1)
            .and_then(PlayerSessionState::take_play_batch)
        {
            server_stream.write_all(&frame).map_err(|e| e.to_string())?;
        }
        server_stream.flush().map_err(|e| e.to_string())?;

        // Read client command frame from TCP stream and dispatch through MultiplayerWorld.
        let mut rx_buf = Vec::new();
        let mut rx_tmp = [0u8; 1024];
        loop {
            let n = server_stream.read(&mut rx_tmp).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            rx_buf.extend_from_slice(&rx_tmp[..n]);
            if let Some(pkt) =
                decode_compressed(&rx_buf, COMPRESSION_THRESHOLD, wire_frame_limits())
                    .map_err(|e| format!("{e:?}"))?
            {
                let consumed = pkt.consumed;
                let id = pkt.id;
                let payload = pkt.payload.into_owned();
                rx_buf.drain(..consumed);
                world.handle_client_packet(e1, id, &payload);
                break;
            }
        }
        while let Some(frame) = world
            .players
            .get_mut(&e1)
            .and_then(PlayerSessionState::take_play_batch)
        {
            server_stream.write_all(&frame).map_err(|e| e.to_string())?;
        }
        server_stream.flush().map_err(|e| e.to_string())?;
        // Wait for client to close cleanly after receiving SetTime so Windows does not abort with 10053.
        while server_stream.read(&mut rx_tmp).unwrap_or(0) > 0 {}
        drop(server_stream);

        client_handle
            .join()
            .map_err(|_| "tcp client thread panicked".to_owned())??;

        world.remove_player(peer);
        world.remove_player(e1);
        world
            .coordinator
            .flush_persistence()
            .map_err(|e| format!("{e:?}"))?;
        let committed_gen = world.coordinator.shutdown().map_err(|e| format!("{e:?}"))?;
        assert!(committed_gen.is_some());

        let reloaded = MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        assert_eq!(reloaded.coordinator.day_time(), 6_000);
        let _ = reloaded.coordinator.shutdown();
        let _ = std::fs::remove_dir_all(&save_dir);
        Ok(())
    }

    #[test]
    fn quick_craft_minus_999_and_70pct_jitter_break_newly_added_blocks() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let e1 = world
            .admit_player([1; 16], "Miner".into(), Vec::new())
            .map_err(str::to_owned)?;
        let planks = vanilla_items::item_from_name("oak_planks").ok_or("missing oak_planks")?;
        let stick = vanilla_items::item_from_name("stick").ok_or("missing stick")?;
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.cursor = Some(RuntimeItemStack::new(planks, 4));
            if let Some(pick) = vanilla_items::item_from_name("iron_pickaxe") {
                rp.slots[0] = Some(RuntimeItemStack::new(pick, 1));
            }
        }

        // Real MC QuickCraft drag: phase 0 (slot -999) -> phase 1 (slots 1, 3) -> phase 2 (slot -999)
        for (slot_num, button_num) in [(-999, 0), (1, 1), (3, 1), (-999, 2)] {
            let pkt =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClick {
                    container_id: 0,
                    state_id: 1,
                    slot_num,
                    button_num,
                    mode: ContainerClickMode::QuickCraft,
                    changed_slots: Vec::new(),
                    carried: None,
                })
                .map_err(|e| format!("{e:?}"))?;
            world.handle_client_packet(
                e1,
                multiplayer_packets::SERVERBOUND_CONTAINER_CLICK_ID,
                &pkt,
            );
        }
        let take_pkt =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClick {
                container_id: 0,
                state_id: 1,
                slot_num: 0,
                button_num: 0,
                mode: ContainerClickMode::Pickup,
                changed_slots: Vec::new(),
                carried: None,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_CONTAINER_CLICK_ID,
            &take_pkt,
        );
        let cursor = world
            .coordinator
            .runtime()
            .players
            .get(&[1; 16])
            .and_then(|rp| rp.cursor.as_ref())
            .ok_or("missing sticks cursor after QuickCraft")?;
        assert_eq!(cursor.item, stick);
        assert_eq!(cursor.count, 4);

        // Place deepslate (newly added vanilla block outside legacy 0..=300) and verify 70% dig tolerance.
        let ds_vs = vanilla_blocks::block_from_name("deepslate")
            .and_then(vanilla_blocks::default_state)
            .ok_or("missing deepslate")?;
        let ppos = world
            .players
            .get(&e1)
            .map(|p| p.position)
            .ok_or("missing player")?;
        let break_pos = BlockPos {
            x: ppos[0].floor() as i32 + 1,
            y: ppos[1].floor() as i32,
            z: ppos[2].floor() as i32,
        };
        world
            .coordinator
            .runtime_mut()
            .set_block(VanillaDimensionId::Overworld, break_pos, ds_vs)
            .map_err(|e| format!("{e:?}"))?;
        let packed = packed_position::pack(break_pos.x, break_pos.y, break_pos.z)
            .map_err(|e| format!("{e:?}"))?;
        let start_dig = gameplay::encode_serverbound(
            &ServerboundGameplay::Action(PlayerAction {
                action: 0,
                packed_position: packed,
                face: 1,
                sequence: 1,
            }),
            GameplayLimits {
                maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, 0x29, start_dig.as_bytes());
        let req = world
            .players
            .get(&e1)
            .and_then(|p| p.mining.as_ref())
            .map(|m| m.required_ticks)
            .ok_or("missing active mining state")?;
        let seventy_pct = ((u64::from(req) * 7).div_ceil(10)).saturating_sub(1);
        for _ in 0..seventy_pct {
            world.step_world_tick().map_err(|e| format!("{e:?}"))?;
        }
        let stop_dig = gameplay::encode_serverbound(
            &ServerboundGameplay::Action(PlayerAction {
                action: 3,
                packed_position: packed,
                face: 1,
                sequence: 2,
            }),
            GameplayLimits {
                maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, 0x29, stop_dig.as_bytes());
        let after = world
            .current_block_at_in_dim(VanillaDimensionId::Overworld, break_pos)
            .ok_or("missing after state")?;
        assert!(
            vanilla_blocks::is_air(after),
            "expected deepslate to break at >=70% elapsed ticks (req={req}), got {after:?}"
        );
        Ok(())
    }

    #[cfg(feature = "railway-playtest")]
    #[test]
    fn wave4_railway_run_with_shutdown_marker_flushes_checkpoint() -> Result<(), String> {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, AtomicU64, Ordering},
        };

        static NEXT_DIR: AtomicU64 = AtomicU64::new(1);
        let save_dir = std::env::temp_dir().join(format!(
            "ironleaf-w4-shutdown-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&save_dir);
        std::fs::create_dir_all(&save_dir).map_err(|e| e.to_string())?;

        let cfg = test_config()?.with_region_save_dir(Some(save_dir.clone()));
        let shutdown = Arc::new(AtomicBool::new(false));
        let marker_path = save_dir.join(".ironleaf-shutdown");
        let fallback_shutdown = shutdown.clone();
        let bind_addr = cfg.bind();

        let trigger = std::thread::spawn(move || -> Result<(), String> {
            let connect_addr = std::net::SocketAddr::from(([127, 0, 0, 1], bind_addr.port()));
            let started = std::time::Instant::now();
            while started.elapsed() < Duration::from_secs(60) {
                if std::net::TcpStream::connect_timeout(&connect_addr, Duration::from_millis(50))
                    .is_ok()
                {
                    std::fs::write(&marker_path, b"shutdown").map_err(|e| e.to_string())?;
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            fallback_shutdown.store(true, Ordering::Release);
            Err("timed out waiting for runtime_server listener on 25565".to_owned())
        });

        let outcome = run_with_shutdown(
            cfg,
            &crate::session_lifecycle::SessionPersistence::Disabled,
            shutdown,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert!(matches!(
            outcome,
            crate::railway_playtest::RailwayOutcome::NoCheckpoint
        ));
        trigger
            .join()
            .map_err(|_| "shutdown trigger thread panicked".to_owned())??;
        assert!(!save_dir.join(".ironleaf-shutdown").exists());
        assert!(save_dir.join("region.ilrg").exists());
        let (_store, loaded) = ironleaf_storage::host::region::RegionStore::load_v3_or_upgrade(
            &save_dir,
            |b| legacy_to_vanilla_block(b).0,
            |i| legacy_to_vanilla_item(ironleaf_sim::inventory::ItemId(i)).0,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert!(loaded.is_some());
        let _ = std::fs::remove_dir_all(&save_dir);
        Ok(())
    }

    fn send_accept_tp(world: &mut MultiplayerWorld, entity_id: i32) -> Result<(), String> {
        let (tid, pos, yaw, pitch) = {
            let p = world.players.get(&entity_id).ok_or("missing player")?;
            let Some(tid) = p.pending_teleport_id else {
                return Ok(());
            };
            (tid, p.position, p.yaw, p.pitch)
        };
        let bytes =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::AcceptTeleportation {
                id: tid,
                x: pos[0],
                y: pos[1],
                z: pos[2],
                y_rot: yaw,
                x_rot: pitch,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            entity_id,
            multiplayer_packets::SERVERBOUND_ACCEPT_TELEPORTATION_ID,
            &bytes,
        );
        Ok(())
    }

    #[test]
    fn phase2_commands_tree_and_command_handlers() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let eid = world.admit_player([1; 16], "CmdTester".to_owned(), Vec::new())?;
        let join_frames =
            decode_all_outbound(&mut world.players.get_mut(&eid).ok_or("missing p")?.outbound)?;
        let mut saw_commands = false;
        let mut saw_op_event = false;
        for (id, payload) in &join_frames {
            if *id == multiplayer_packets::CLIENTBOUND_COMMANDS_ID {
                let pkt = multiplayer_packets::decode_clientbound(*id, payload)
                    .map_err(|e| format!("{e:?}"))?;
                if let ClientboundMultiplayer::Commands {
                    entries,
                    root_index,
                } = pkt
                {
                    assert_eq!(root_index, 0);
                    assert!(entries.len() >= 13);
                    saw_commands = true;
                }
            } else if *id == multiplayer_packets::CLIENTBOUND_ENTITY_EVENT_ID {
                let pkt = multiplayer_packets::decode_clientbound(*id, payload)
                    .map_err(|e| format!("{e:?}"))?;
                if let ClientboundMultiplayer::EntityEvent {
                    entity_id,
                    event_id,
                } = pkt
                    && entity_id == eid
                    && event_id == 26
                {
                    saw_op_event = true;
                }
            }
        }
        assert!(saw_commands, "expected Commands (0x10) on join");
        assert!(saw_op_event, "expected EntityEvent(26) op level 2 on join");

        let run_cmd =
            |w: &mut MultiplayerWorld, cmd: &str| -> Result<Vec<(i32, Vec<u8>)>, String> {
                let bytes =
                    multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ChatCommand {
                        command: cmd.to_owned(),
                    })
                    .map_err(|e| format!("{e:?}"))?;
                w.handle_client_packet(
                    eid,
                    multiplayer_packets::SERVERBOUND_CHAT_COMMAND_ID,
                    &bytes,
                );
                decode_all_outbound(&mut w.players.get_mut(&eid).ok_or("missing p")?.outbound)
            };

        let seed_frames = run_cmd(&mut world, "seed")?;
        assert!(
            seed_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_SYSTEM_CHAT_ID)
        );

        let gm_frames = run_cmd(&mut world, "gamemode creative")?;
        assert!(gm_frames.iter().any(|(id, p)| {
            *id == multiplayer_packets::CLIENTBOUND_GAME_EVENT_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, p),
                    Ok(ClientboundMultiplayer::GameEvent { event_id: 3, param }) if (param - 1.0).abs() < 0.01
                )
        }));
        assert_eq!(
            world.players.get(&eid).map(|p| p.game_mode),
            Some(GameModeWire::Creative)
        );

        let tp_frames = run_cmd(&mut world, "tp 12 80 14")?;
        assert!(tp_frames.iter().any(|(id, _)| *id == 0x49));
        let p = world.players.get(&eid).ok_or("missing p")?;
        assert!((p.position[1] - 80.0).abs() < 1.0e-6);
        assert!(p.pending_teleport_id.is_some());
        send_accept_tp(&mut world, eid)?;

        run_cmd(&mut world, "give CmdTester diamond 5")?;
        let diamond = vanilla_items::item_from_name("diamond").ok_or("missing diamond")?;
        assert!(
            world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .is_some_and(|rp| rp
                    .slots
                    .iter()
                    .flatten()
                    .any(|s| s.item == diamond && s.count == 5))
        );

        let weather_frames = run_cmd(&mut world, "weather rain 120")?;
        assert!(weather_frames.iter().any(|(id, p)| {
            *id == multiplayer_packets::CLIENTBOUND_GAME_EVENT_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, p),
                    Ok(ClientboundMultiplayer::GameEvent { event_id: 1, .. })
                )
        }));

        let diff_frames = run_cmd(&mut world, "difficulty hard")?;
        assert!(diff_frames.iter().any(|(id, p)| {
            *id == multiplayer_packets::CLIENTBOUND_CHANGE_DIFFICULTY_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, p),
                    Ok(ClientboundMultiplayer::ChangeDifficulty {
                        difficulty: DifficultyWire::Hard,
                        ..
                    })
                )
        }));

        run_cmd(&mut world, "effect give CmdTester speed 10 1")?;
        assert!(
            world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .is_some_and(|rp| rp.effects.has(EffectId::SPEED))
        );
        run_cmd(&mut world, "effect clear CmdTester speed")?;
        assert!(
            !world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .is_some_and(|rp| rp.effects.has(EffectId::SPEED))
        );

        run_cmd(&mut world, "xp add CmdTester 100")?;
        assert!(
            world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .is_some_and(|rp| rp.xp_total >= 100)
        );
        run_cmd(&mut world, "clear CmdTester diamond")?;
        assert!(
            !world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .is_some_and(|rp| rp.slots.iter().flatten().any(|s| s.item == diamond))
        );

        run_cmd(&mut world, "kill CmdTester")?;
        assert!(world.players.get(&eid).is_some_and(|p| p.dead));

        // Op level < 2 refuses mutating commands cleanly.
        world.set_player_op_level(eid, 0);
        let _ = run_cmd(&mut world, "difficulty peaceful")?;
        assert_eq!(world.difficulty, DifficultyWire::Hard);

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn phase2_ping_client_info_abilities_and_disconnect() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 2)?;
        let eid = world.admit_player([1; 16], "InfoTester".to_owned(), Vec::new())?;
        send_accept_tp(&mut world, eid)?;
        if let Some(p) = world.players.get_mut(&eid) {
            p.outbound.clear();
        }

        // PingRequest -> PongResponse
        let ping_bytes =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::PingRequest {
                time: 987_654_321,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            eid,
            multiplayer_packets::SERVERBOUND_PING_REQUEST_ID,
            &ping_bytes,
        );
        let frames =
            decode_all_outbound(&mut world.players.get_mut(&eid).ok_or("missing p")?.outbound)?;
        assert!(frames.iter().any(|(id, p)| {
            *id == multiplayer_packets::CLIENTBOUND_PONG_RESPONSE_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, p),
                    Ok(ClientboundMultiplayer::PongResponse { time: 987_654_321 })
                )
        }));

        // ClientInformation -> updates view distance + hat bit + main hand metadata 15/16
        let ci_bytes =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ClientInformation {
                language: "en_us".to_owned(),
                view_distance: 4,
                chat_visibility: ironleaf_java::multiplayer_packets::ChatVisibilityWire::Full,
                chat_colors: true,
                model_customisation: 0x3f, // hat bit 0x40 OFF
                main_hand: HumanoidArm::Left,
                text_filtering: false,
                allows_listing: true,
                particle_status: ironleaf_java::multiplayer_packets::ParticleStatusWire::All,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            eid,
            multiplayer_packets::SERVERBOUND_CLIENT_INFORMATION_ID,
            &ci_bytes,
        );
        let ci_frames =
            decode_all_outbound(&mut world.players.get_mut(&eid).ok_or("missing p")?.outbound)?;
        let p = world.players.get(&eid).ok_or("missing p")?;
        assert_eq!(p.client_view_distance, Some(4));
        assert_eq!(p.main_hand, HumanoidArm::Left);
        assert_eq!(p.skin_customisation, 0x3f);
        assert!(ci_frames.iter().any(|(id, payload)| {
            *id == multiplayer_packets::CLIENTBOUND_SET_ENTITY_DATA_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, payload),
                    Ok(ClientboundMultiplayer::SetEntityData { entity_id, entries })
                    if entity_id == eid
                        && entries.iter().any(|e| e.id == data_idx::PLAYER_MAIN_HAND)
                        && entries.iter().any(|e| e.id == data_idx::PLAYER_MODE_CUSTOMISATION)
                )
        }));

        // PlayerAbilities: survival ignores flying=true, creative accepts flying=true
        let fly_bytes =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::PlayerAbilities {
                flying: true,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            eid,
            multiplayer_packets::SERVERBOUND_PLAYER_ABILITIES_ID,
            &fly_bytes,
        );
        assert!(!world.players.get(&eid).ok_or("missing p")?.flying);
        world.set_player_game_mode(eid, GameModeWire::Creative);
        world.handle_client_packet(
            eid,
            multiplayer_packets::SERVERBOUND_PLAYER_ABILITIES_ID,
            &fly_bytes,
        );
        assert!(world.players.get(&eid).ok_or("missing p")?.flying);

        // SetCarriedItem resets attack_strength_ticker (last_attack_tick) on slot change
        world.world_tick = 42;
        let sel1 = gameplay::encode_serverbound(
            &ServerboundGameplay::SelectedSlot(1),
            GameplayLimits {
                maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(eid, 0x36, sel1.as_bytes());
        assert_eq!(
            world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .and_then(|rp| rp.last_attack_tick),
            Some(42)
        );

        // Non-finite Move emits Clientbound Disconnect (0x20) + pending_disconnect
        let mut bad_mv = Vec::with_capacity(25);
        bad_mv.extend_from_slice(&f64::NAN.to_be_bytes());
        bad_mv.extend_from_slice(&64.0_f64.to_be_bytes());
        bad_mv.extend_from_slice(&0.0_f64.to_be_bytes());
        bad_mv.push(0x01);
        world.handle_client_packet(eid, 0x1e, &bad_mv);
        assert!(
            world
                .players
                .get(&eid)
                .ok_or("missing p")?
                .pending_disconnect
        );
        let dc_frames =
            decode_all_outbound(&mut world.players.get_mut(&eid).ok_or("missing p")?.outbound)?;
        assert!(
            dc_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_DISCONNECT_ID)
        );

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    fn flat_mob_arena() -> Result<(MultiplayerWorld, i32), String> {
        let mut world =
            MultiplayerWorld::open_test_with_radius(&test_config()?, YardPolicy::Material64, 2, 1)?;
        let uuid = [1; 16];
        let eid = world.admit_player(uuid, "Walker".to_string(), Vec::new())?;
        send_accept_tp(&mut world, eid)?;
        let rt = world.coordinator.runtime_mut();
        rt.set_gamerule("spawn_mobs", "false")?;
        rt.set_gamerule("natural_health_regeneration", "false")?;
        rt.set_client_loaded(uuid);
        rt.day_time = 18_000;
        // Consume the initial teleport acknowledgement before moving into
        // the arena, as a client must after joining.
        world.step_world_tick()?;
        let rt = world.coordinator.runtime_mut();
        let grass = vanilla_blocks::default_state_by_name("grass_block").ok_or("grass")?;
        let state = rt.dimensions.dimension_mut(VanillaDimensionId::Overworld);
        for x in 0..16 {
            for z in 0..16 {
                state
                    .set_block_raw(BlockPos { x, y: 134, z }, grass)
                    .map_err(|e| format!("{e:?}"))?;
            }
        }
        let pos = [4.5, 135.0, 8.5];
        world
            .coordinator
            .set_player_position(uuid, pos, [0.0; 2])
            .map_err(|e| format!("{e:?}"))?;
        let p = world.players.get_mut(&eid).ok_or("session")?;
        p.position = pos;
        p.outbound.clear();
        Ok((world, eid))
    }

    type HeardSound = (String, SoundSource, [i32; 3]);

    fn received_sounds(p: &mut PlayerSessionState) -> Result<Vec<HeardSound>, String> {
        let mut heard = Vec::new();
        for (id, payload) in decode_all_outbound(&mut p.outbound)? {
            if id == multiplayer_packets::CLIENTBOUND_SOUND_ID {
                let ClientboundMultiplayer::Sound {
                    sound:
                        SoundHolder::Direct {
                            location,
                            fixed_range: None,
                        },
                    source,
                    x_scaled_8,
                    y_scaled_8,
                    z_scaled_8,
                    volume,
                    pitch,
                    ..
                } = multiplayer_packets::decode_clientbound(id, &payload)
                    .map_err(|e| format!("{e:?}"))?
                else {
                    return Err("sound packet".into());
                };
                assert!(volume > 0.0 && pitch > 0.0);
                heard.push((location, source, [x_scaled_8, y_scaled_8, z_scaled_8]));
            }
        }
        Ok(heard)
    }

    #[test]
    fn mob_sun_death_keeps_only_the_visible_body_for_twenty_ticks() -> Result<(), String> {
        let (mut world, eid) = flat_mob_arena()?;
        let dim = VanillaDimensionId::Overworld;
        let rt = world.coordinator.runtime_mut();
        rt.day_time = 6000;
        let id = rt
            .spawn_mob(dim, EntityTypeId::ZOMBIE, [12.5, 135., 8.5])
            .map_err(|e| format!("{e:?}"))?;
        let zombie = rt.overworld.entities.get_mut(id).ok_or("zombie")?;
        zombie.silent = true;
        zombie.health = 1.0;
        let pig = rt
            .spawn_mob(dim, EntityTypeId::PIG, [11.5, 135., 4.5])
            .map_err(|e| format!("{e:?}"))?;
        world.step_world_tick()?;
        assert!(world.players[&eid].view.knows(id));
        assert!(world.players[&eid].view.knows(pig));
        let rt = world.coordinator.runtime_mut();
        rt.overworld.entities.get_mut(pig).ok_or("pig")?.removed = true;
        let mut deaths = Vec::new();
        let mut removals = Vec::new();
        for tick in 1..=40 {
            world.step_world_tick()?;
            let listener = world.players.get_mut(&eid).ok_or("listener")?;
            assert!(!listener.view.knows(pig));
            for (packet, payload) in decode_all_outbound(&mut listener.outbound)? {
                match multiplayer_packets::decode_clientbound(packet, &payload) {
                    Ok(ClientboundMultiplayer::EntityEvent {
                        entity_id,
                        event_id: 3,
                    }) => {
                        assert_ne!(entity_id, pig);
                        if entity_id == id {
                            deaths.push(tick);
                        }
                    }
                    Ok(ClientboundMultiplayer::RemoveEntities(ids)) if ids.contains(&id) => {
                        removals.push(tick);
                    }
                    _ => {}
                }
            }
            if tick >= 20 {
                assert!(
                    world
                        .coordinator
                        .runtime()
                        .entity_snapshot(dim, id)
                        .is_none()
                );
            }
        }
        assert_eq!(deaths, [20]);
        assert_eq!(removals, [40]);
        Ok(())
    }

    #[test]
    fn mob_audio_is_positional_and_tracks_real_motion_damage_and_death() -> Result<(), String> {
        let (mut world, eid) = flat_mob_arena()?;
        let dim = VanillaDimensionId::Overworld;
        let rt = world.coordinator.runtime_mut();
        let pos = [6.5, 135.0, 8.5];
        let cow = rt
            .spawn_mob(dim, EntityTypeId::COW, pos)
            .map_err(|e| format!("{e:?}"))?;
        let pig = rt
            .spawn_mob(dim, EntityTypeId::PIG, pos)
            .map_err(|e| format!("{e:?}"))?;
        rt.overworld.entities.get_mut(pig).ok_or("pig")?.silent = true;
        // Extra receivers exercise filtering without adding AI targets.
        let listener = world.players.get_mut(&eid).ok_or("listener")?;
        listener.sync_entities(rt, &BTreeMap::new(), &mut visibility::live(rt, dim));
        listener.outbound.clear();
        let listener = listener.clone();
        let mut receivers = BTreeMap::from([
            (1, listener.clone()),
            (2, listener.clone()),
            (3, listener.clone()),
            (4, listener),
        ]);
        receivers.get_mut(&2).ok_or("far")?.position[0] = 23.0;
        receivers.get_mut(&3).ok_or("nether")?.dimension = VanillaDimensionId::Nether;
        receivers
            .get_mut(&4)
            .ok_or("busy")?
            .outbound
            .resize(MAX_OUTBOUND_QUEUE_FRAMES / 2, Vec::new());
        let mut audio = mob_sounds::Tracker::default();
        for tick in 1..=151 {
            audio.tick(rt, &mut receivers, tick);
        }
        let heard = received_sounds(receivers.get_mut(&1).ok_or("near")?)?;
        assert_eq!(
            heard,
            [(
                "minecraft:entity.cow.ambient".to_owned(),
                SoundSource::Neutral,
                [52, 1080, 68]
            )]
        );
        assert!(receivers[&2].outbound.is_empty() && receivers[&3].outbound.is_empty());
        assert_eq!(receivers[&4].outbound.len(), MAX_OUTBOUND_QUEUE_FRAMES / 2);

        for tick in 152..=156 {
            let animal = rt.overworld.entities.get_mut(cow).ok_or("cow")?;
            animal.on_ground = true;
            animal.pos[0] += 0.25;
            audio.tick(rt, &mut receivers, tick);
        }
        rt.overworld.entities.get_mut(cow).ok_or("cow")?.health -= 1.0;
        audio.tick(rt, &mut receivers, 157);
        let heard = received_sounds(receivers.get_mut(&1).ok_or("near")?)?;
        assert_eq!(
            heard.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(),
            ["minecraft:entity.cow.step", "minecraft:entity.cow.hurt"]
        );

        let animal = rt.overworld.entities.get_mut(cow).ok_or("cow")?;
        animal.health = 0.0;
        animal.removed = true;
        rt.overworld.entities.get_mut(pig).ok_or("pig")?.removed = true;
        world.step_world_tick()?;
        let death = received_sounds(world.players.get_mut(&eid).ok_or("listener")?)?;
        assert_eq!(death.len(), 1);
        assert_eq!(death[0].0, "minecraft:entity.cow.death");
        world.step_world_tick()?;
        assert!(received_sounds(world.players.get_mut(&eid).ok_or("listener")?)?.is_empty());
        assert_eq!(world.streams.mob_sounds, 1);
        Ok(())
    }

    #[test]
    fn mob_sound_budget_limits_a_full_herd_and_preserves_hostile_warnings() -> Result<(), String> {
        let (mut world, eid) = flat_mob_arena()?;
        let dim = VanillaDimensionId::Overworld;
        let rt = world.coordinator.runtime_mut();
        let mut audio = mob_sounds::Tracker::default();
        let creeper = rt
            .spawn_mob(dim, EntityTypeId::CREEPER, [3.5, 135.0, 8.5])
            .map_err(|e| format!("{e:?}"))?;
        while rt.overworld.entities.non_player_count()
            < ironleaf_sim::entities::MAX_NON_PLAYER_ENTITIES_PER_SHARD
        {
            rt.spawn_mob(dim, EntityTypeId::HORSE, [5.5, 135.0, 8.5])
                .map_err(|e| format!("{e:?}"))?;
        }
        let listener = world.players.get_mut(&eid).ok_or("listener")?;
        for _ in 0..3 {
            listener.sync_entities(rt, &BTreeMap::new(), &mut visibility::live(rt, dim));
            listener.outbound.clear();
        }
        assert_eq!(
            listener.view.ids().count(),
            rt.overworld.entities.non_player_count()
        );
        let ticks = 200;
        for tick in 1..=ticks {
            for animal in rt.overworld.entities.entities_mut() {
                if animal.id == creeper
                    && let EntityKindState::Mob(brain) = &mut animal.kind
                {
                    brain.creeper_swell = i8::from(tick >= 60);
                } else if animal.type_id == EntityTypeId::HORSE {
                    animal.pos[2] += if tick % 2 == 0 { 0.125 } else { -0.125 };
                    animal.on_ground = true;
                }
            }
            audio.tick(rt, &mut world.players, tick);
        }
        let heard = received_sounds(world.players.get_mut(&eid).ok_or("listener")?)?;
        let count = |s: &str| heard.iter().filter(|e| e.0 == s).count();
        assert!((1..=15).contains(&count("minecraft:entity.horse.ambient")));
        assert!((1..=50).contains(&count("minecraft:entity.horse.step")));
        assert_eq!(count("minecraft:entity.creeper.primed"), 1);
        assert!(heard.iter().any(|e| e.1 == SoundSource::Hostile));
        assert!(heard.len() <= 66);
        Ok(())
    }

    #[test]
    fn mob_creeper_warns_then_damages_the_survival_player_once() -> Result<(), String> {
        let (mut world, eid) = flat_mob_arena()?;
        let dim = VanillaDimensionId::Overworld;
        let pos = [7.4, 135.0, 8.5];
        let id = world
            .coordinator
            .runtime_mut()
            .spawn_mob(dim, EntityTypeId::CREEPER, pos)
            .map_err(|e| format!("{e:?}"))?;
        for _ in 0..30 {
            let mob = world
                .coordinator
                .runtime_mut()
                .overworld
                .entities
                .get_mut(id)
                .ok_or("missing creeper")?;
            mob.pos = pos;
            mob.vel = [0.0; 3];
            world.step_world_tick()?;
        }
        let player = world.players.get_mut(&eid).ok_or("survivor")?;
        assert!(player.health > 0.0 && player.health < 20.0);
        assert_eq!(world.streams.entity_hits, 1);
        let frames = decode_all_outbound(&mut player.outbound)?;
        let warning = frames.iter().position(|(id, bytes)| {
            *id == multiplayer_packets::CLIENTBOUND_SOUND_ID && matches!(
                multiplayer_packets::decode_clientbound(*id, bytes),
                Ok(ClientboundMultiplayer::Sound { sound: SoundHolder::Direct { location, .. }, source: SoundSource::Hostile, .. })
                if location == "minecraft:entity.creeper.primed"
            )
        }).ok_or("no audible warning")?;
        let health = frames.iter().position(|(id, bytes)| {
            *id == multiplayer_packets::CLIENTBOUND_SET_HEALTH_ID && matches!(
                multiplayer_packets::decode_clientbound(*id, bytes),
                Ok(ClientboundMultiplayer::SetHealth { health, .. }) if health == player.health
            )
        }).ok_or("no damage update")?;
        assert!(warning < health);
        Ok(())
    }

    #[test]
    fn mob_hit_and_food_healing_send_only_the_final_health() -> Result<(), String> {
        let (mut world, eid) = flat_mob_arena()?;
        let uuid = [1; 16];
        let rt = world.coordinator.runtime_mut();
        rt.set_gamerule("natural_health_regeneration", "true")?;
        let rp = rt.players.get_mut(&uuid).ok_or("missing player")?;
        rp.health = 17.0;
        rp.regen_timer = 9;
        let entity = rt
            .overworld
            .entities
            .get_mut(rp.entity_id)
            .ok_or("player entity")?;
        entity.health = 17.0;
        rt.spawn_mob(
            VanillaDimensionId::Overworld,
            EntityTypeId::ZOMBIE,
            [5.65, 135.0, 8.5],
        )
        .map_err(|e| format!("{e:?}"))?;
        world
            .coordinator
            .sync_runtime_player_vitals_to_coordinator(uuid);
        world.players.get_mut(&eid).ok_or("session")?.health = 17.0;
        world.step_world_tick()?;
        let p = world.players.get_mut(&eid).ok_or("session")?;
        assert!((p.health - (14.0 + 5.0 / 6.0)).abs() < 0.00001);
        let mut received = Vec::new();
        for (id, payload) in decode_all_outbound(&mut p.outbound)? {
            if id == multiplayer_packets::CLIENTBOUND_SET_HEALTH_ID
                && let Ok(ClientboundMultiplayer::SetHealth { health, .. }) =
                    multiplayer_packets::decode_clientbound(id, &payload)
            {
                received.push(health);
            }
        }
        assert_eq!(received, [p.health]);
        assert_eq!(
            world.coordinator.player(&uuid).ok_or("shard")?.health,
            p.health
        );
        world.coordinator.shutdown().map_err(|e| format!("{e:?}"))?;
        Ok(())
    }

    #[test]
    fn mob_hits_repeat_after_immunity_and_reach_the_survival_client() -> Result<(), String> {
        for (ty, x, first, period) in [
            (EntityTypeId::ZOMBIE, 5.65, 1, 20),
            (EntityTypeId::SKELETON, 10.5, 4, 40),
        ] {
            let (mut world, eid) = flat_mob_arena()?;
            let uuid = [1; 16];
            let dim = VanillaDimensionId::Overworld;
            let pos = [x, 135.0, 8.5];
            let mob = world
                .coordinator
                .runtime_mut()
                .spawn_mob(dim, ty, pos)
                .map_err(|e| format!("{e:?}"))?;
            let mut hits = Vec::new();
            for t in 1..=first + period * 2 {
                let attacker = world
                    .coordinator
                    .runtime_mut()
                    .overworld
                    .entities
                    .get_mut(mob)
                    .ok_or("missing attacker")?;
                attacker.pos = pos;
                attacker.vel = [0.0; 3];
                world.step_world_tick()?;
                let rt = world.coordinator.runtime();
                let player = rt
                    .overworld
                    .entities
                    .get(rt.players[&uuid].entity_id)
                    .ok_or("player entity")?;
                assert_eq!(player.pos, [4.5, 135.0, 8.5]);
                if t == first {
                    assert!(
                        player.invulnerable_ticks > 0,
                        "attacker {ty:?}, at {:?}, hp {}",
                        rt.overworld.entities.get(mob).map(|e| e.pos),
                        player.health
                    );
                }
                let p = world.players.get_mut(&eid).ok_or("session")?;
                let health = p.health;
                assert_eq!(
                    health,
                    world.coordinator.player(&uuid).ok_or("shard")?.health
                );
                assert_eq!(health, world.coordinator.runtime().players[&uuid].health);
                let packets = decode_all_outbound(&mut p.outbound)?;
                let health_updates = packets
                    .iter()
                    .filter(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_SET_HEALTH_ID)
                    .count();
                assert_eq!(
                    health_updates,
                    usize::from(t >= first && (t - first) % period == 0)
                );
                if packets
                    .iter()
                    .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_DAMAGE_EVENT_ID)
                {
                    assert!(packets.iter().any(|(id, bytes)| matches!(
                        multiplayer_packets::decode_clientbound(*id, bytes),
                        Ok(ClientboundMultiplayer::SetHealth { health: h, .. }) if h == health
                    )));
                    hits.push((t, health));
                }
            }
            assert_eq!(
                hits,
                [
                    (first, 17.0),
                    (first + period, 14.0),
                    (first + 2 * period, 11.0)
                ],
                "{ty:?}"
            );
            assert_eq!(world.streams.entity_hits, 3);
            world.coordinator.shutdown().map_err(|e| format!("{e:?}"))?;
        }
        Ok(())
    }

    #[test]
    fn fully_absorbed_mob_hit_still_sends_knockback_and_hurt_feedback() -> Result<(), String> {
        let (mut world, eid) = flat_mob_arena()?;
        let uuid = [1; 16];
        let rt = world.coordinator.runtime_mut();
        rt.apply_status_effect_by_name(uuid, "absorption", 200, 0, false, true)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(rt.players[&uuid].absorption, 4.0);
        rt.spawn_mob(
            VanillaDimensionId::Overworld,
            EntityTypeId::ZOMBIE,
            [5.65, 135.0, 8.5],
        )
        .map_err(|e| format!("{e:?}"))?;

        world.step_world_tick()?;
        assert_eq!(world.coordinator.runtime().players[&uuid].absorption, 1.0);
        assert_eq!(world.streams.entity_hits, 0);
        let player = world.players.get_mut(&eid).ok_or("session")?;
        assert_eq!(player.health, 20.0);
        let (mut impulses, mut hurts, mut damage_events) = (0, 0, 0);
        for (id, bytes) in decode_all_outbound(&mut player.outbound)? {
            match multiplayer_packets::decode_clientbound(id, &bytes) {
                Ok(ClientboundMultiplayer::SetEntityMotion {
                    entity_id,
                    velocity,
                }) if entity_id == eid => {
                    assert!(velocity[0] < 0.0 && velocity[1] > 0.0);
                    impulses += 1;
                }
                Ok(ClientboundMultiplayer::HurtAnimation { entity_id, .. }) if entity_id == eid => {
                    hurts += 1
                }
                Ok(ClientboundMultiplayer::DamageEvent { entity_id, .. }) if entity_id == eid => {
                    damage_events += 1
                }
                _ => {}
            }
        }
        assert_eq!((impulses, hurts, damage_events), (1, 1, 1));
        world.coordinator.shutdown().map_err(|e| format!("{e:?}"))?;
        Ok(())
    }

    #[test]
    fn mob_damage_respects_defenses_and_never_treats_healing_as_a_hit() -> Result<(), String> {
        let (mut world, eid) = flat_mob_arena()?;
        let uuid = [1; 16];
        let rt_id = world.coordinator.runtime().players[&uuid].entity_id;
        let item = |name| {
            vanilla_items::item_from_name(name)
                .map(|i| RuntimeItemStack::new(i, 1))
                .ok_or("missing item")
        };
        let attacker = world
            .coordinator
            .runtime_mut()
            .spawn_mob(
                VanillaDimensionId::Overworld,
                EntityTypeId::ZOMBIE,
                [5.65, 135.0, 8.5],
            )
            .map_err(|e| format!("{e:?}"))?;
        // Start a new independent exchange without waiting for attack cooldown.
        let exchange = |world: &mut MultiplayerWorld| -> Result<f32, String> {
            let rt = world.coordinator.runtime_mut();
            let me = rt
                .overworld
                .entities
                .get_mut(rt_id)
                .ok_or("player entity")?;
            me.invulnerable_ticks = 0;
            let zombie = rt.overworld.entities.get_mut(attacker).ok_or("zombie")?;
            zombie.pos = [5.65, 135.0, 8.5];
            if let EntityKindState::Mob(brain) = &mut zombie.kind {
                brain.attack_cooldown = 0;
            }
            world.step_world_tick()?;
            Ok(world.players.get(&eid).ok_or("session")?.health)
        };
        let rp = world
            .coordinator
            .runtime_mut()
            .players
            .get_mut(&uuid)
            .ok_or("player")?;
        rp.creative = true;
        assert_eq!(exchange(&mut world)?, 20.0);
        let rp = world
            .coordinator
            .runtime_mut()
            .players
            .get_mut(&uuid)
            .ok_or("player")?;
        rp.creative = false;
        rp.slots[40] = Some(item("shield")?);
        rp.shield_blocking = true;
        rp.shield_use_ticks = combat_effects::SHIELD_BLOCK_DELAY_TICKS;
        assert_eq!(exchange(&mut world)?, 20.0);
        // Neither creative immunity nor a shield block should register a hit.
        let player = world.players.get_mut(&eid).ok_or("session")?;
        for (id, bytes) in decode_all_outbound(&mut player.outbound)? {
            assert!(!matches!(
                multiplayer_packets::decode_clientbound(id, &bytes),
                Ok(ClientboundMultiplayer::SetEntityMotion { entity_id, .. }
                    | ClientboundMultiplayer::HurtAnimation { entity_id, .. }
                    | ClientboundMultiplayer::DamageEvent { entity_id, .. }) if entity_id == eid
            ));
        }
        let rp = world
            .coordinator
            .runtime_mut()
            .players
            .get_mut(&uuid)
            .ok_or("player")?;
        rp.shield_blocking = false;
        rp.slots[40] = None;
        rp.slots[38] = Some(item("diamond_chestplate")?);
        let armored = exchange(&mut world)?;
        assert!(armored > 17.0 && armored < 20.0, "armored {armored}");
        assert_eq!(world.streams.entity_hits, 1);

        let rp = world
            .coordinator
            .runtime_mut()
            .players
            .get_mut(&uuid)
            .ok_or("player")?;
        rp.health += 0.5;
        assert!(world.sync_runtime_entities_and_player_damage().is_empty());
        assert_eq!(world.streams.entity_hits, 1);
        let rp = world
            .coordinator
            .runtime_mut()
            .players
            .get_mut(&uuid)
            .ok_or("player")?;
        rp.slots[38] = None;
        rp.slots[40] = Some(item("totem_of_undying")?);
        rp.health = 2.0;
        world
            .coordinator
            .sync_runtime_player_vitals_to_coordinator(uuid);
        assert_eq!(exchange(&mut world)?, 1.0);
        assert!(!world.players[&eid].dead);
        assert!(world.coordinator.runtime().players[&uuid].slots[40].is_none());
        let rp = world
            .coordinator
            .runtime_mut()
            .players
            .get_mut(&uuid)
            .ok_or("player")?;
        rp.absorption = 0.0;
        rp.effects = EffectSet::new();
        world
            .players
            .get_mut(&eid)
            .ok_or("session")?
            .outbound
            .clear();
        assert_eq!(exchange(&mut world)?, 0.0);
        assert!(world.players[&eid].dead);
        assert!(world.coordinator.player(&uuid).ok_or("shard")?.dead);
        let death =
            decode_all_outbound(&mut world.players.get_mut(&eid).ok_or("session")?.outbound)?;
        for expected in [
            multiplayer_packets::CLIENTBOUND_SET_HEALTH_ID,
            multiplayer_packets::CLIENTBOUND_PLAYER_COMBAT_KILL_ID,
        ] {
            assert_eq!(death.iter().filter(|(id, _)| *id == expected).count(), 1);
        }
        assert!(
            world
                .coordinator
                .runtime()
                .overworld
                .entities
                .get(rt_id)
                .is_some()
        );
        Ok(())
    }

    #[test]
    fn descending_grass_edges_respect_walls_and_resync_an_unseen_block() -> Result<(), String> {
        let mut world =
            MultiplayerWorld::open_test_with_radius(&test_config()?, YardPolicy::Material64, 2, 1)?;
        let uuid = [1; 16];
        let eid = world.admit_player(uuid, "Walker".to_string(), Vec::new())?;
        send_accept_tp(&mut world, eid)?;
        let dim = VanillaDimensionId::Overworld;
        let grass = vanilla_blocks::default_state_by_name("grass_block").ok_or("grass")?;
        let state = world
            .coordinator
            .runtime_mut()
            .dimensions
            .dimension_mut(dim);
        for x in 14..=23 {
            state
                .set_block_raw(
                    BlockPos {
                        x,
                        y: 128 - (x - 14) / 2,
                        z: 8,
                    },
                    grass,
                )
                .map_err(|e| format!("{e:?}"))?;
        }
        let move_to = |world: &mut MultiplayerWorld, pos, grounded: bool| {
            world.handle_movement(
                eid,
                Movement {
                    position: Some(pos),
                    rotation: None,
                    flags: u8::from(grounded),
                },
            );
        };
        let start = [15.99, 129.0, 8.5];
        for speed in [0.13, 0.21585, 0.28061] {
            world
                .coordinator
                .set_player_position(uuid, start, [0.0; 2])
                .map_err(|e| format!("{e:?}"))?;
            world.players.get_mut(&eid).ok_or("session")?.position = start;
            for i in 0..4 {
                let edge = 16.0 + f64::from(i) * 2.0;
                let y = 129.0 - f64::from(i);
                let mut x = edge + 0.25;
                let mut pos = [x - speed, y, 8.5];
                move_to(&mut world, pos, true);
                world.step_world_tick()?;
                for drop in [0.0784, 0.233632, 0.46416, 0.76848, 1.0] {
                    pos = [x, y - drop, 8.5];
                    move_to(&mut world, pos, drop == 1.0);
                    world.handle_movement(
                        eid,
                        Movement {
                            position: None,
                            rotation: Some([90.0, 20.0]),
                            flags: u8::from(drop == 1.0),
                        },
                    );
                    world.step_world_tick()?;
                    assert_eq!(world.players[&eid].position, pos);
                    assert_eq!(world.coordinator.runtime().players[&uuid].position, pos);
                    assert_eq!(
                        world.coordinator.player(&uuid).ok_or("shard")?.position,
                        pos
                    );
                    x += speed;
                }
            }
        }
        assert_eq!(world.streams.corrections, 0);
        assert_eq!(world.streams.edge_descents, 12);

        // With only one block between drops, the next edge can pass under
        // the player before their previous descent has ended.
        let above = [16.07665, 129.2315238272, 8.5];
        world
            .coordinator
            .set_player_position(uuid, above, [0.0; 2])
            .map_err(|e| format!("{e:?}"))?;
        world.players.get_mut(&eid).ok_or("session")?.position = above;
        let below = [16.2925, 128.8549, 8.5];
        move_to(&mut world, below, false);
        assert_eq!(world.players[&eid].position, below);
        assert_eq!(world.streams.edge_descents, 13);
        assert_eq!(world.streams.corrections, 0);

        // A player reversing into the face after the outward step may not
        // use a tolerated edge to walk through the block or through a floor.
        world
            .coordinator
            .set_player_position(uuid, start, [0.0; 2])
            .map_err(|e| format!("{e:?}"))?;
        world.players.get_mut(&eid).ok_or("session")?.position = start;
        let lip = [16.25, 128.9216, 8.5];
        move_to(&mut world, lip, false);
        let player = world.players.get_mut(&eid).ok_or("session")?;
        player.sent_chunks.insert(ChunkPos { x: 0, z: 0 });
        player.outbound.clear();
        move_to(&mut world, [16.14, 128.77, 8.5], false);
        let player = world.players.get(&eid).ok_or("session")?;
        assert_eq!(player.position, lip);
        assert_eq!(world.streams.corrections, 1);
        assert_eq!(world.streams.downhill_corrections, 1);
        assert_eq!(world.streams.block_corrections, 1);
        let expected = encode_gameplay_frame(&ClientboundGameplay::BlockUpdate {
            packed_position: packed_position::pack(15, 128, 8).map_err(|e| format!("{e:?}"))?,
            state_id: grass.0 as i32,
        })?;
        assert_eq!(player.outbound.front(), Some(expected.as_slice()));
        assert!(player.pending_teleport_id.is_some());
        Ok(())
    }

    #[test]
    fn mixed_move_and_look_packets_keep_the_latest_valid_position() -> Result<(), String> {
        let mut world =
            MultiplayerWorld::open_test_with_radius(&test_config()?, YardPolicy::Material64, 4, 0)?;
        let uuid = [1; 16];
        let eid = world.admit_player(uuid, "Walker".to_owned(), Vec::new())?;
        send_accept_tp(&mut world, eid)?;
        world.step_world_tick()?;
        let mut pos = world.players.get(&eid).ok_or("missing player")?.position;
        pos[0] += 0.1;
        world.handle_movement(
            eid,
            Movement {
                position: Some(pos),
                rotation: None,
                flags: 1,
            },
        );
        world.handle_movement(
            eid,
            Movement {
                position: None,
                rotation: Some([65.0, -10.0]),
                flags: 1,
            },
        );
        world.handle_movement(
            eid,
            Movement {
                position: None,
                rotation: None,
                flags: 1,
            },
        );
        world.step_world_tick()?;
        let runtime = world
            .coordinator
            .runtime()
            .players
            .get(&uuid)
            .ok_or("runtime player")?;
        let shard = world.coordinator.player(&uuid).ok_or("shard player")?;
        assert_eq!(runtime.position, pos);
        assert_eq!(shard.position, pos);
        assert_eq!(runtime.first_good_pos, pos);
        assert_eq!([runtime.yaw, runtime.pitch], shard.rotation);
        assert_eq!(shard.rotation, [65.0, -10.0]);
        assert_eq!(world.streams.corrections, 0);

        let invalid = Movement {
            position: Some([pos[0] + 30.0, pos[1], pos[2]]),
            rotation: None,
            flags: 1,
        };
        world
            .players
            .get_mut(&eid)
            .ok_or("missing player")?
            .outbound
            .clear();
        for _ in 0..20 {
            world.handle_movement(eid, invalid);
        }
        let player = world.players.get(&eid).ok_or("missing player")?;
        let first = player.pending_teleport_id.ok_or("expected correction")?;
        assert_eq!(player.outbound.len(), 1);
        assert_eq!(player.position, pos);
        send_accept_tp(&mut world, eid)?;
        world.handle_movement(eid, invalid);
        world.handle_accept_teleportation(eid, first, None);
        let second = world
            .players
            .get(&eid)
            .ok_or("missing player")?
            .pending_teleport_id;
        assert!(second.is_some_and(|tid| tid != first));
        assert_eq!(world.streams.corrections, 2);
        Ok(())
    }

    #[test]
    fn phase2_accept_teleportation_gating_and_chunk_batch_varint() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let eid = world.admit_player([1; 16], "TpGate".to_owned(), Vec::new())?;
        let orig_pos = world.players.get(&eid).ok_or("missing p")?.position;
        if let Some(p) = world.players.get_mut(&eid) {
            p.outbound.clear();
        }

        // Move before AcceptTeleportation must be gated & re-emit Position (0x49)
        let early_mv = gameplay::encode_serverbound(
            &ServerboundGameplay::Move(Movement {
                position: Some([orig_pos[0] + 5.0, orig_pos[1], orig_pos[2]]),
                rotation: None,
                flags: 1,
            }),
            GameplayLimits {
                maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(eid, 0x1e, early_mv.as_bytes());
        assert_eq!(
            world.players.get(&eid).ok_or("missing p")?.position,
            orig_pos
        );
        let gate_frames =
            decode_all_outbound(&mut world.players.get_mut(&eid).ok_or("missing p")?.outbound)?;
        assert!(gate_frames.iter().any(|(id, _)| *id == 0x49));

        // Acknowledge teleport -> movement succeeds
        send_accept_tp(&mut world, eid)?;
        world.handle_client_packet(eid, 0x1e, early_mv.as_bytes());
        assert!(
            (world.players.get(&eid).ok_or("missing p")?.position[0] - (orig_pos[0] + 5.0)).abs()
                < 1.0e-6
        );

        // ChunkBatchFinished VarInt >= 128 encodes as multi-byte VarInt (not truncated u8)
        let cbf_frame = encode_multiplayer_frame(&ClientboundMultiplayer::ChunkBatchFinished {
            batch_size: 200,
        })?;
        let mut q = PlayQueue::default();
        q.push_back(cbf_frame);
        let decoded_frames = decode_all_outbound(&mut q)?;
        let (pkt_id, payload) = decoded_frames
            .first()
            .ok_or("expected ChunkBatchFinished frame")?;
        assert_eq!(*pkt_id, 0x0b);
        assert!(
            payload.len() >= 2,
            "batch_size=200 must encode as 2-byte VarInt"
        );
        let decoded = multiplayer_packets::decode_clientbound(*pkt_id, payload)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(
            decoded,
            ClientboundMultiplayer::ChunkBatchFinished { batch_size: 200 }
        );

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn phase2_use_item_on_offhand_reach_pick_creative_and_sign() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let eid = world.admit_player([1; 16], "Builder".to_owned(), Vec::new())?;
        send_accept_tp(&mut world, eid)?;
        let ppos = world.players.get(&eid).ok_or("missing p")?.position;
        let chest_pos = BlockPos {
            x: ppos[0].floor() as i32 + 1,
            y: ppos[1].floor() as i32,
            z: ppos[2].floor() as i32,
        };
        let chest_vs = vanilla_blocks::block_from_name("chest")
            .and_then(vanilla_blocks::default_state)
            .ok_or("missing chest")?;
        let _ = world.coordinator.runtime_mut().set_block(
            VanillaDimensionId::Overworld,
            chest_pos,
            chest_vs,
        );
        if let Some(p) = world.players.get_mut(&eid) {
            p.outbound.clear();
        }

        // Offhand (hand=1) UseItemOn opens chest cleanly when not suppressed by item-on-crouch.
        let use_offhand = gameplay::encode_serverbound(
            &ServerboundGameplay::UseItemOn(UseItemOn {
                hand: 1,
                packed_position: packed_position::pack(chest_pos.x, chest_pos.y, chest_pos.z)
                    .map_err(|e| format!("{e:?}"))?,
                face: 1,
                relative_hit: [0.5, 1.0, 0.5],
                inside: false,
                world_border_hit: false,
                sequence: 7,
            }),
            GameplayLimits {
                maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(eid, 0x42, use_offhand.as_bytes());
        let open_frames =
            decode_all_outbound(&mut world.players.get_mut(&eid).ok_or("missing p")?.outbound)?;
        assert!(
            open_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_OPEN_SCREEN_ID)
        );
        world.handle_container_close(eid, 1);

        // Creative mode SetCreativeModeSlot + PickItemFromBlock + SignUpdate
        world.set_player_game_mode(eid, GameModeWire::Creative);
        let sign_pos = BlockPos {
            x: chest_pos.x,
            y: chest_pos.y,
            z: chest_pos.z + 1,
        };
        let sign_vs = vanilla_blocks::block_from_name("oak_sign")
            .and_then(vanilla_blocks::default_state)
            .ok_or("missing oak_sign")?;
        let _ = world.coordinator.runtime_mut().set_block(
            VanillaDimensionId::Overworld,
            sign_pos,
            sign_vs,
        );

        let gold_block = vanilla_items::item_from_name("gold_block").ok_or("missing gold_block")?;
        let scs_bytes =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::SetCreativeModeSlot {
                slot: 36,
                item: Some(UntrustedSlotStackWire {
                    item_id: gold_block.0 as i32,
                    count: 16,
                    added_components: vec![(
                        gameplay_inventory::DATA_COMPONENT_MAX_STACK_SIZE,
                        vec![32],
                    )],
                    removed_components: Vec::new(),
                }),
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            eid,
            multiplayer_packets::SERVERBOUND_SET_CREATIVE_MODE_SLOT_ID,
            &scs_bytes,
        );
        assert_eq!(
            world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .and_then(|rp| rp.slots[0].as_ref())
                .map(|s| (s.item, s.count)),
            Some((gold_block, 16))
        );

        let held = world
            .coordinator
            .runtime()
            .players
            .get(&[1; 16])
            .and_then(|p| p.held_item())
            .cloned()
            .ok_or("missing creative stack")?;
        assert_eq!(held.max_stack_size(), 32);
        for patch in [
            vec![(1, vec![100])],
            vec![(1, vec![1, 1])],
            vec![(1, vec![32]), (1, vec![64])],
        ] {
            world.handle_set_creative_mode_slot(
                eid,
                36,
                Some(UntrustedSlotStackWire {
                    item_id: gold_block.0 as i32,
                    count: 1,
                    added_components: patch,
                    removed_components: Vec::new(),
                }),
            );
            assert_eq!(
                world
                    .coordinator
                    .runtime()
                    .players
                    .get(&[1; 16])
                    .and_then(|p| p.held_item()),
                Some(&held)
            );
        }
        let pick_bytes =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::PickItemFromBlock {
                pos: [chest_pos.x, chest_pos.y, chest_pos.z],
                include_data: false,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            eid,
            multiplayer_packets::SERVERBOUND_PICK_ITEM_FROM_BLOCK_ID,
            &pick_bytes,
        );
        let chest_item = vanilla_items::item_from_name("chest").ok_or("missing chest item")?;
        assert!(
            world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .is_some_and(|rp| rp.held_item_id() == Some(chest_item))
        );

        if let Some(p) = world.players.get_mut(&eid) {
            p.outbound.clear();
        }
        let sign_bytes =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::SignUpdate {
                pos: [sign_pos.x, sign_pos.y, sign_pos.z],
                lines: [
                    "Hello".to_owned(),
                    "Ironleaf".to_owned(),
                    "26.3".to_owned(),
                    "World".to_owned(),
                ],
                slot: SignTextSlotWire::Front,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            eid,
            multiplayer_packets::SERVERBOUND_SIGN_UPDATE_ID,
            &sign_bytes,
        );
        let sign_frames =
            decode_all_outbound(&mut world.players.get_mut(&eid).ok_or("missing p")?.outbound)?;
        assert!(
            sign_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_BLOCK_ENTITY_DATA_ID)
        );
        assert!(
            world
                .coordinator
                .runtime()
                .dim_runtime(VanillaDimensionId::Overworld)
                .block_entities
                .contains_key(&sign_pos)
        );

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn command_cart_checks_operator_mode_and_dispatches_from_cart() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 1, 0)?;
        let player = world.admit_player([1; 16], "Operator".to_owned(), Vec::new())?;
        send_accept_tp(&mut world, player)?;
        let p = world.players.get(&player).ok_or("player")?;
        let (dim, pos) = (p.dimension, p.position);
        let cart = world
            .coordinator
            .runtime_mut()
            .spawn_mob(dim, EntityTypeId::COMMAND_BLOCK_MINECART, pos)
            .map_err(|e| format!("{e:?}"))?;
        let packet =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::SetCommandMinecart {
                entity_id: cart,
                command: "say test".to_owned(),
                track_output: true,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.set_player_game_mode(player, GameModeWire::Creative);
        world.set_player_op_level(player, 0);
        world.handle_client_packet(
            player,
            multiplayer_packets::SERVERBOUND_SET_COMMAND_MINECART_ID,
            &packet,
        );
        assert!(
            world
                .coordinator
                .runtime()
                .dim_runtime(dim)
                .entities
                .cart_command(cart)
                .is_none()
        );
        world.set_player_op_level(player, 2);
        world.handle_client_packet(
            player,
            multiplayer_packets::SERVERBOUND_SET_COMMAND_MINECART_ID,
            &packet,
        );
        assert_eq!(
            world
                .coordinator
                .runtime()
                .dim_runtime(dim)
                .entities
                .cart_command(cart),
            Some(("say test", true))
        );
        world
            .players
            .get_mut(&player)
            .ok_or("player")?
            .outbound
            .clear();
        let query = ServerboundMultiplayer::EntityTagQuery {
            transaction_id: 19,
            entity_id: cart,
        };
        world.handle_client_packet(
            player,
            query.id(),
            &multiplayer_packets::encode_serverbound(&query).map_err(|e| format!("{e:?}"))?,
        );
        let replies = decode_all_outbound(
            &mut world
                .players
                .get_mut(&player)
                .ok_or("missing player")?
                .outbound,
        )?;
        assert!(replies.iter().any(|(id, bytes)| matches!(
            multiplayer_packets::decode_clientbound(*id, bytes),
            Ok(ClientboundMultiplayer::TagQuery { transaction_id: 19, tag: Some(data) })
            if data.windows(8).any(|word|word == b"say test")
        )));
        world.run_command_cart(dim, cart);
        assert!(
            !world
                .players
                .get(&player)
                .ok_or("player")?
                .outbound
                .is_empty()
        );
        Ok(())
    }

    #[test]
    fn phase2_interact_non_attack_and_player_commands_boat() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let e1 = world.admit_player([1; 16], "Interactor".to_owned(), Vec::new())?;
        let e2 = world.admit_player([2; 16], "Bystander".to_owned(), Vec::new())?;
        send_accept_tp(&mut world, e1)?;
        send_accept_tp(&mut world, e2)?;

        // Interact (0x1a) with another player does NOT trigger attack/damage (Attack is 0x01)
        let interact = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::Interact {
            entity_id: e2,
            hand: Hand::Off,
            location: [0.0, 1.0, 0.0],
            using_secondary_action: true,
        })
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_INTERACT_ID, &interact);
        world.step_world_tick()?;
        assert_eq!(
            world.players.get(&e2).ok_or("missing e2")?.health,
            INITIAL_PLAYER_HEALTH
        );

        // StartFallFlying requires elytra & !grounded
        let elytra = vanilla_items::item_from_name("elytra").ok_or("missing elytra")?;
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.slots[38] = Some(RuntimeItemStack::new(elytra, 1));
        }
        if let Some(p) = world.players.get_mut(&e1) {
            p.grounded = false;
        }
        let sff = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::PlayerCommand {
            entity_id: e1,
            action: PlayerCommandAction::StartFallFlying,
            data: 0,
        })
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_PLAYER_COMMAND_ID, &sff);
        assert!(world.players.get(&e1).ok_or("missing e1")?.fall_flying);

        // PaddleBoat + PlayerInput shift dismounts cleanly
        let pos = world.players.get(&e1).ok_or("missing e1")?.position;
        let boat_eid = world
            .coordinator
            .runtime_mut()
            .dim_runtime_mut(VanillaDimensionId::Overworld)
            .entities
            .spawn_entity(EntityTypeId::OAK_BOAT, VanillaDimensionId::Overworld, pos)
            .map_err(|e| format!("{e:?}"))?;
        let rp_eid = world
            .coordinator
            .runtime()
            .players
            .get(&[1; 16])
            .ok_or("missing rp")?
            .entity_id;
        world
            .coordinator
            .runtime_mut()
            .dim_runtime_mut(VanillaDimensionId::Overworld)
            .entities
            .mount_entity(rp_eid, boat_eid)
            .map_err(|e| format!("{e:?}"))?;
        if let Some(p) = world.players.get_mut(&e1) {
            p.outbound.clear();
        }
        let paddle = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::PaddleBoat {
            left: true,
            right: false,
        })
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_PADDLE_BOAT_ID, &paddle);
        let p_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        assert!(p_frames.iter().any(|(id, payload)| {
            *id == multiplayer_packets::CLIENTBOUND_SET_ENTITY_DATA_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, payload),
                    Ok(ClientboundMultiplayer::SetEntityData { entity_id, entries })
                    if entity_id == boat_eid
                        && entries.iter().any(|e| e.id == data_idx::BOAT_PADDLE_LEFT && e.value == EntityDataValue::Boolean(true))
                )
        }));

        let shift_in = multiplayer_packets::encode_serverbound(
            &ServerboundMultiplayer::PlayerInput(PlayerInputFlags {
                shift: true,
                ..PlayerInputFlags::default()
            }),
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_PLAYER_INPUT_ID,
            &shift_in,
        );
        let dismount_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        assert!(dismount_frames.iter().any(|(id, payload)| {
            *id == multiplayer_packets::CLIENTBOUND_SET_PASSENGERS_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, payload),
                    Ok(ClientboundMultiplayer::SetPassengers { vehicle_id, passengers })
                    if vehicle_id == boat_eid && passengers.is_empty()
                )
        }));

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn phase2_combat_water_totem_cooldown_and_drowning() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let e1 = world.admit_player([1; 16], "WaterAtt".to_owned(), Vec::new())?;
        let e2 = world.admit_player([2; 16], "WaterDef".to_owned(), Vec::new())?;
        send_accept_tp(&mut world, e1)?;
        send_accept_tp(&mut world, e2)?;

        // Water suppresses falling crit + Totem rescues lethal PvP hit with EntityEvent(35)
        let water_vs = legacy_to_vanilla_block(WATER);
        let att_pos = world.players.get(&e1).ok_or("missing e1")?.position;
        let att_head = BlockPos {
            x: att_pos[0].floor() as i32,
            y: (att_pos[1] + 1.62).floor() as i32,
            z: att_pos[2].floor() as i32,
        };
        world
            .coordinator
            .runtime_mut()
            .set_block(VanillaDimensionId::Overworld, att_head, water_vs)
            .map_err(|e| format!("{e:?}"))?;
        assert!(world.player_head_in_water(VanillaDimensionId::Overworld, att_pos));
        let totem = vanilla_items::item_from_name("totem_of_undying").ok_or("missing totem")?;
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[2; 16]) {
            rp.health = 1.0;
            rp.slots[40] = Some(RuntimeItemStack::new(totem, 1));
        }
        if let Some(p) = world.players.get_mut(&e2) {
            p.health = 1.0;
            p.outbound.clear();
        }
        world.handle_pvp_attack(e1, e2);
        let totem_frames =
            decode_all_outbound(&mut world.players.get_mut(&e2).ok_or("missing e2")?.outbound)?;
        assert!(totem_frames.iter().any(|(id, payload)| {
            *id == multiplayer_packets::CLIENTBOUND_ENTITY_EVENT_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, payload),
                    Ok(ClientboundMultiplayer::EntityEvent { entity_id, event_id: 35 })
                    if entity_id == e2
                )
        }));
        assert!(!world.players.get(&e2).ok_or("missing e2")?.dead);

        // WaterBreathing stops air loss underwater; removing it causes drowning EntityEvent(67)
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.effects
                .apply(ActiveEffect::new(EffectId::WATER_BREATHING, 200, 0));
        }
        for _ in 0..5 {
            world.step_world_tick()?;
        }
        assert_eq!(
            world
                .coordinator
                .runtime()
                .players
                .get(&[1; 16])
                .map(|rp| rp.air_ticks),
            Some(300)
        );
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.effects.remove(EffectId::WATER_BREATHING);
            rp.air_ticks = 0;
        }
        if let Some(cp) = world.coordinator.player_mut(&[1; 16]) {
            cp.air_ticks = 0;
        }
        if let Some(p) = world.players.get_mut(&e1) {
            p.outbound.clear();
        }
        for _ in 0..25 {
            world.step_world_tick()?;
            assert!(
                world
                    .players
                    .get(&e1)
                    .ok_or("missing e1")?
                    .block_head_in_water
            );
        }
        let drown_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        assert!(drown_frames.iter().any(|(id, payload)| {
            *id == multiplayer_packets::CLIENTBOUND_ENTITY_EVENT_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, payload),
                    Ok(ClientboundMultiplayer::EntityEvent { entity_id, event_id: 67 })
                    if entity_id == e1
                )
        }));

        // Throw last. An impact can teleport the player out of the water
        // during the breathing and drowning checks above.
        // Ender Pearl emits Cooldown (0x16) and spawns pearl
        let pearl = vanilla_items::item_from_name("ender_pearl").ok_or("missing ender_pearl")?;
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.slots[0] = Some(RuntimeItemStack::new(pearl, 2));
        }
        if let Some(p) = world.players.get_mut(&e1) {
            p.outbound.clear();
        }
        let use_pearl = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::UseItem {
            hand: Hand::Main,
            sequence: 1,
            y_rot: 0.0,
            x_rot: 0.0,
        })
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_USE_ITEM_ID, &use_pearl);
        let cd_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        assert!(cd_frames.iter().any(|(id, payload)| {
            *id == multiplayer_packets::CLIENTBOUND_COOLDOWN_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, payload),
                    Ok(ClientboundMultiplayer::Cooldown { cooldown_group, duration: 20 })
                    if cooldown_group == "minecraft:ender_pearl"
                )
        }));

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn phase2_container_state_resync_throw_output_and_pickup_all() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let eid = world.admit_player([1; 16], "CrateTester".to_owned(), Vec::new())?;
        send_accept_tp(&mut world, eid)?;
        let stone = vanilla_items::item_from_name("stone").ok_or("missing stone")?;
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.slots[0] = None;
            rp.slots[1] = None;
            rp.slots[2] = None;
            rp.slots[9] = Some(RuntimeItemStack::new(stone, 64)); // menu slot 9
            rp.slots[10] = Some(RuntimeItemStack::new(stone, 10)); // menu slot 10 (partial)
            rp.cursor = Some(RuntimeItemStack::new(stone, 1));
        }
        if let Some(p) = world.players.get_mut(&eid) {
            p.outbound.clear();
        }
        let wrong_state = world
            .players
            .get(&eid)
            .ok_or("missing p")?
            .container_state_id
            + 99;
        // Double-click PickupAll on empty hotbar slot 36 (button=0 forward): must take partial slot 10 FIRST, then 53 from slot 9.
        let click =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClick {
                container_id: 0,
                state_id: wrong_state,
                slot_num: 36,
                button_num: 0,
                mode: ContainerClickMode::PickupAll,
                changed_slots: Vec::new(),
                carried: None,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            eid,
            multiplayer_packets::SERVERBOUND_CONTAINER_CLICK_ID,
            &click,
        );
        let rp = world
            .coordinator
            .runtime()
            .players
            .get(&[1; 16])
            .ok_or("missing rp")?;
        assert_eq!(rp.cursor.as_ref().map(|c| c.count), Some(64));
        assert!(
            rp.slots[10].is_none(),
            "partial stack must be drained first"
        );
        assert_eq!(rp.slots[9].as_ref().map(|s| s.count), Some(11));
        let frames =
            decode_all_outbound(&mut world.players.get_mut(&eid).ok_or("missing p")?.outbound)?;
        assert!(
            frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_CONTAINER_SET_CONTENT_ID),
            "mismatched state_id must emit ContainerSetContent full resync"
        );

        // Throw (mode=4) on crafting output slot consumes inputs & drops item entity
        let planks = vanilla_items::item_from_name("oak_planks").ok_or("missing planks")?;
        let ppos = world.players.get(&eid).ok_or("missing p")?.position;
        let table_pos = BlockPos {
            x: ppos[0].floor() as i32 + 1,
            y: ppos[1].floor() as i32,
            z: ppos[2].floor() as i32,
        };
        let table_vs = vanilla_blocks::block_from_name("crafting_table")
            .and_then(vanilla_blocks::default_state)
            .ok_or("missing crafting_table")?;
        let _ = world.coordinator.runtime_mut().set_block(
            VanillaDimensionId::Overworld,
            table_pos,
            table_vs,
        );
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.cursor = None;
            rp.slots[0] = Some(RuntimeItemStack::new(planks, 2));
        }
        let opened = world
            .coordinator
            .runtime_mut()
            .open_block_container([1; 16], table_pos)
            .map_err(|e| format!("{e:?}"))?
            .ok_or("expected crafting table")?;
        let cid = opened.container_id;
        world.open_runtime_container_screen(eid, [1; 16], Some(table_pos), opened);
        let st_id = world
            .players
            .get(&eid)
            .ok_or("missing p")?
            .container_state_id;
        // Put 1 plank in grid slot 1 and 1 in grid slot 4 -> sticks output in slot 0
        let _ = world.coordinator.runtime_mut().click_container(
            [1; 16],
            cid,
            10 + 27, // hotbar 0 (planks x2) -> PickUp
            0,
            ContainerClickMode::Pickup,
            false,
        );
        let _ = world.coordinator.runtime_mut().click_container(
            [1; 16],
            cid,
            1,
            1,
            ContainerClickMode::Pickup,
            false,
        );
        let _ = world.coordinator.runtime_mut().click_container(
            [1; 16],
            cid,
            4,
            1,
            ContainerClickMode::Pickup,
            false,
        );
        let throw_out =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ContainerClick {
                container_id: i32::from(cid),
                state_id: st_id,
                slot_num: 0,
                button_num: 0,
                mode: ContainerClickMode::Throw,
                changed_slots: Vec::new(),
                carried: None,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            eid,
            multiplayer_packets::SERVERBOUND_CONTAINER_CLICK_ID,
            &throw_out,
        );
        let sticks_dropped = world
            .coordinator
            .runtime()
            .list_dimension_entities(VanillaDimensionId::Overworld)
            .iter()
            .any(|s| s.type_id == EntityTypeId::ITEM);
        assert!(
            sticks_dropped,
            "throwing crafting output must drop crafted item"
        );

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn track_a_join_commands_suggestions_gamerules_and_attributes() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let eid = world.admit_player([1; 16], "Alice".to_owned(), Vec::new())?;
        let join_frames =
            decode_all_outbound(&mut world.players.get_mut(&eid).ok_or("missing p")?.outbound)?;

        let mut saw_commands = false;
        let mut saw_attributes = false;
        let mut saw_gamerules = false;
        for (id, payload) in &join_frames {
            match *id {
                multiplayer_packets::CLIENTBOUND_COMMANDS_ID => {
                    if let Ok(ClientboundMultiplayer::Commands {
                        entries,
                        root_index,
                    }) = multiplayer_packets::decode_clientbound(*id, payload)
                    {
                        assert_eq!(root_index, 0);
                        assert!(entries.len() >= 20);
                        saw_commands = true;
                    }
                }
                multiplayer_packets::CLIENTBOUND_UPDATE_ATTRIBUTES_ID => {
                    if let Ok(ClientboundMultiplayer::UpdateAttributes {
                        entity_id,
                        attributes,
                    }) = multiplayer_packets::decode_clientbound(*id, payload)
                    {
                        assert_eq!(entity_id, eid);
                        assert!(!attributes.is_empty());
                        saw_attributes = true;
                    }
                }
                multiplayer_packets::CLIENTBOUND_GAME_RULE_VALUES_ID => {
                    if let Ok(ClientboundMultiplayer::GameRuleValues { values }) =
                        multiplayer_packets::decode_clientbound(*id, payload)
                    {
                        assert_eq!(values.len(), 59);
                        saw_gamerules = true;
                    }
                }
                _ => {}
            }
        }
        assert!(saw_commands && saw_attributes && saw_gamerules);
        send_accept_tp(&mut world, eid)?;

        // CommandSuggestion -> CommandSuggestions
        let sug_req =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::CommandSuggestion {
                id: 11,
                command: "/gamerule keep_".to_owned(),
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            eid,
            multiplayer_packets::SERVERBOUND_COMMAND_SUGGESTION_ID,
            &sug_req,
        );
        let sug_frames =
            decode_all_outbound(&mut world.players.get_mut(&eid).ok_or("missing p")?.outbound)?;
        assert!(sug_frames.iter().any(|(id, p)| {
            *id == multiplayer_packets::CLIENTBOUND_COMMAND_SUGGESTIONS_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, p),
                    Ok(ClientboundMultiplayer::CommandSuggestions { id: 11, suggestions, .. })
                    if suggestions.iter().any(|s| s.text == "keep_inventory")
                )
        }));

        // ClientCommand(RequestGameruleValues) & SetGameRule
        let req_gr = multiplayer_packets::encode_serverbound(
            &ServerboundMultiplayer::ClientCommand(ClientCommandAction::RequestGameruleValues),
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            eid,
            multiplayer_packets::SERVERBOUND_CLIENT_COMMAND_ID,
            &req_gr,
        );
        let gr_frames =
            decode_all_outbound(&mut world.players.get_mut(&eid).ok_or("missing p")?.outbound)?;
        assert!(
            gr_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_GAME_RULE_VALUES_ID)
        );

        let set_gr =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::SetGameRule {
                entries: vec![("minecraft:keep_inventory".to_owned(), "true".to_owned())],
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            eid,
            multiplayer_packets::SERVERBOUND_SET_GAME_RULE_ID,
            &set_gr,
        );
        assert!(world.coordinator.runtime().rule_bool("keep_inventory"));
        let set_gr_frames =
            decode_all_outbound(&mut world.players.get_mut(&eid).ok_or("missing p")?.outbound)?;
        assert!(
            set_gr_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_GAME_RULE_VALUES_ID)
        );

        // ChatCommandSigned + all new Wave 2 commands (/setblock, /fill, /gamerule, /say, /tell, /summon, /locate, /spawnpoint, /setworldspawn, /help, /list)
        let signed_cmd =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ChatCommandSigned {
                command: "setblock 2 70 2 stone replace".to_owned(),
                timestamp_ms: 1,
                salt: 2,
                argument_signatures: Vec::new(),
                last_seen_offset: 0,
                last_seen_acknowledged: [0; 3],
                last_seen_checksum: 0,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            eid,
            multiplayer_packets::SERVERBOUND_CHAT_COMMAND_SIGNED_ID,
            &signed_cmd,
        );
        assert_eq!(
            world
                .coordinator
                .runtime()
                .get_block(
                    VanillaDimensionId::Overworld,
                    BlockPos { x: 2, y: 70, z: 2 }
                )
                .ok(),
            vanilla_blocks::block_from_name("stone").and_then(vanilla_blocks::default_state)
        );

        let run_cmd = |w: &mut MultiplayerWorld, cmd: &str| -> Result<(), String> {
            let bytes =
                multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ChatCommand {
                    command: cmd.to_owned(),
                })
                .map_err(|e| format!("{e:?}"))?;
            w.handle_client_packet(
                eid,
                multiplayer_packets::SERVERBOUND_CHAT_COMMAND_ID,
                &bytes,
            );
            Ok(())
        };
        run_cmd(&mut world, "fill 0 71 0 1 71 1 oak_planks replace")?;
        assert_eq!(
            world
                .coordinator
                .runtime()
                .get_block(
                    VanillaDimensionId::Overworld,
                    BlockPos { x: 1, y: 71, z: 1 }
                )
                .ok(),
            vanilla_blocks::block_from_name("oak_planks").and_then(vanilla_blocks::default_state)
        );
        run_cmd(&mut world, "summon zombie ~1 ~0 ~1")?;
        assert!(
            world
                .coordinator
                .runtime()
                .list_dimension_entities(VanillaDimensionId::Overworld)
                .iter()
                .any(|s| s.type_id == EntityTypeId::ZOMBIE)
        );
        run_cmd(&mut world, "say hello parity")?;
        run_cmd(&mut world, "tell Alice secret")?;
        run_cmd(&mut world, "locate biome plains")?;
        run_cmd(&mut world, "spawnpoint Alice 0 65 0")?;
        run_cmd(&mut world, "setworldspawn 0 65 0")?;
        run_cmd(&mut world, "help")?;
        run_cmd(&mut world, "list uuids")?;

        // LockDifficulty blocks ChangeDifficulty
        let lock_diff =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::LockDifficulty {
                locked: true,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            eid,
            multiplayer_packets::SERVERBOUND_LOCK_DIFFICULTY_ID,
            &lock_diff,
        );
        assert!(world.coordinator.runtime().difficulty_locked());
        run_cmd(&mut world, "difficulty peaceful")?;
        assert_ne!(world.difficulty, DifficultyWire::Peaceful);

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn track_a_handlers_movement_keepalive_combat_kill_and_use_item() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let e1 = world.admit_player([1; 16], "Hero".to_owned(), Vec::new())?;
        let e2 = world.admit_player([2; 16], "Target".to_owned(), Vec::new())?;
        send_accept_tp(&mut world, e1)?;
        send_accept_tp(&mut world, e2)?;
        if let Some(p) = world.players.get_mut(&e1) {
            p.outbound.clear();
        }

        // PlayerLoaded + ClientTickEnd + movement rubber-band on excessive distance
        let pl_bytes =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::PlayerLoaded)
                .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_PLAYER_LOADED_ID,
            &pl_bytes,
        );
        let cte_bytes =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::ClientTickEnd)
                .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_CLIENT_TICK_END_ID,
            &cte_bytes,
        );
        let orig = world.players.get(&e1).ok_or("missing e1")?.position;
        let bad_mv = gameplay::encode_serverbound(
            &ServerboundGameplay::Move(Movement {
                position: Some([orig[0] + 60.0, orig[1], orig[2]]),
                rotation: None,
                flags: 1,
            }),
            GameplayLimits {
                maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, 0x1e, bad_mv.as_bytes());
        assert_eq!(world.players.get(&e1).ok_or("missing e1")?.position, orig);
        let rb_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        assert!(rb_frames.iter().any(|(id, _)| *id == 0x49));
        send_accept_tp(&mut world, e1)?;

        // EditBook + OpenBook
        let writable = vanilla_items::item_from_name("writable_book").ok_or("missing writable")?;
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            rp.slots[0] = Some(RuntimeItemStack::new(writable, 1));
        }
        let edit_book =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::EditBook {
                slot: 0,
                pages: vec!["Chapter 1".to_owned()],
                title: Some("Logbook".to_owned()),
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_EDIT_BOOK_ID,
            &edit_book,
        );
        let use_book = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::UseItem {
            hand: Hand::Main,
            sequence: 3,
            y_rot: 0.0,
            x_rot: 0.0,
        })
        .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_USE_ITEM_ID, &use_book);
        let book_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        assert!(
            book_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_OPEN_BOOK_ID)
        );

        // BundleItemSelected + Goat Horn cooldown + Fishing Rod + Firework Rocket
        let bundle = vanilla_items::item_from_name("bundle").ok_or("missing bundle")?;
        let stick = vanilla_items::item_from_name("stick").ok_or("missing stick")?;
        let horn = vanilla_items::item_from_name("goat_horn").ok_or("missing goat_horn")?;
        let rod = vanilla_items::item_from_name("fishing_rod").ok_or("missing fishing_rod")?;
        let fw =
            vanilla_items::item_from_name("firework_rocket").ok_or("missing firework_rocket")?;
        if let Some(rp) = world.coordinator.runtime_mut().players.get_mut(&[1; 16]) {
            let mut bstack = RuntimeItemStack::new(bundle, 1);
            bstack.with_bundle_items(&[RuntimeItemStack::new(stick, 1)]);
            rp.slots[1] = Some(bstack);
            rp.slots[2] = Some(RuntimeItemStack::new(horn, 1));
            rp.slots[3] = Some(RuntimeItemStack::new(rod, 1));
            rp.slots[4] = Some(RuntimeItemStack::new(fw, 2));
        }
        let bun_pkt =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::BundleItemSelected {
                slot_id: 37,
                selected_item_index: 0,
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_BUNDLE_ITEM_SELECTED_ID,
            &bun_pkt,
        );
        assert_eq!(
            world
                .coordinator
                .runtime()
                .selected_bundle_item([1; 16], 37),
            0
        );

        world.handle_selected_slot(e1, 2);
        world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_USE_ITEM_ID, &use_book);
        let horn_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        assert!(horn_frames.iter().any(|(id, p)| {
            *id == multiplayer_packets::CLIENTBOUND_COOLDOWN_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, p),
                    Ok(ClientboundMultiplayer::Cooldown { cooldown_group, duration: 140 })
                    if cooldown_group == "minecraft:goat_horn"
                )
        }));

        world.handle_selected_slot(e1, 3);
        world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_USE_ITEM_ID, &use_book);
        assert!(
            world
                .coordinator
                .runtime()
                .list_dimension_entities(VanillaDimensionId::Overworld)
                .iter()
                .any(|s| s.type_id == EntityTypeId::FISHING_BOBBER)
        );
        world.handle_selected_slot(e1, 4);
        world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_USE_ITEM_ID, &use_book);
        assert!(
            world
                .coordinator
                .runtime()
                .list_dimension_entities(VanillaDimensionId::Overworld)
                .iter()
                .any(|s| s.type_id == EntityTypeId::FIREWORK_ROCKET)
        );

        // SpectatorAction & TeleportToEntity
        world.set_player_game_mode(e1, GameModeWire::Spectator);
        let tpos = [25.0, 70.0, 25.0];
        let _ = world
            .coordinator
            .set_player_position([2; 16], tpos, [0.0, 0.0]);
        if let Some(p2) = world.players.get_mut(&e2) {
            p2.position = tpos;
        }
        let spec_pkt =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::TeleportToEntity {
                uuid: [2; 16],
            })
            .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(
            e1,
            multiplayer_packets::SERVERBOUND_TELEPORT_TO_ENTITY_ID,
            &spec_pkt,
        );
        assert_eq!(world.players.get(&e1).ok_or("missing e1")?.position, tpos);

        // PlayerCombatKill on death + immediate_respawn
        let _ = world
            .coordinator
            .runtime_mut()
            .set_gamerule("immediate_respawn", "true");
        if let Some(p2) = world.players.get_mut(&e2) {
            p2.outbound.clear();
        }
        world.kill_session_player(e2);
        let death_frames =
            decode_all_outbound(&mut world.players.get_mut(&e2).ok_or("missing e2")?.outbound)?;
        assert!(
            death_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_PLAYER_COMBAT_KILL_ID)
        );
        assert!(
            death_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_RESPAWN_ID)
        );
        assert!(!world.players.get(&e2).ok_or("missing e2")?.dead);

        // KeepAlive RTT PlayerInfoUpdate + 15s timeout disconnect
        if let Some(p1) = world.players.get_mut(&e1) {
            p1.last_keepalive_id = Some(99);
            p1.last_keepalive_sent_at = Some(Instant::now() - Duration::from_millis(25));
            p1.outbound.clear();
        }
        let ka_resp =
            multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::KeepAlive { id: 99 })
                .map_err(|e| format!("{e:?}"))?;
        world.handle_client_packet(e1, 0x1c, &ka_resp);
        let ka_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing e1")?.outbound)?;
        assert!(ka_frames.iter().any(|(id, p)| {
            *id == multiplayer_packets::CLIENTBOUND_PLAYER_INFO_UPDATE_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, p),
                    Ok(ClientboundMultiplayer::PlayerInfoUpdate { actions, .. })
                    if (actions & PLAYER_INFO_UPDATE_LATENCY) != 0
                )
        }));
        if let Some(p1) = world.players.get_mut(&e1) {
            p1.last_keepalive_id = Some(100);
            p1.last_keepalive_sent_at = Some(Instant::now() - Duration::from_secs(16));
        }
        world.step_world_tick()?;
        assert!(
            world
                .players
                .get(&e1)
                .ok_or("missing e1")?
                .pending_disconnect
        );

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn cross_dimension_tp_migrates_runtime_entity_without_clobbering_destination()
    -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let e1 = world.admit_player([1; 16], "Alice".to_owned(), Vec::new())?;
        let e2 = world.admit_player([2; 16], "Bob".to_owned(), Vec::new())?;
        send_accept_tp(&mut world, e1)?;
        send_accept_tp(&mut world, e2)?;
        if let Some(p1) = world.players.get_mut(&e1) {
            p1.op_level = 4;
        }

        let old_rt_eid = world
            .coordinator
            .runtime()
            .players
            .get(&[1; 16])
            .ok_or("missing Alice runtime player")?
            .entity_id;

        // Occupy the exact same dimension-local entity ID in Nether with an unrelated mob.
        let nether_mob_pos = [30.0, 70.0, 30.0];
        let mut mob_eid = world
            .coordinator
            .runtime_mut()
            .spawn_mob(
                VanillaDimensionId::Nether,
                EntityTypeId::ZOMBIE,
                nether_mob_pos,
            )
            .map_err(|e| format!("{e:?}"))?;
        while mob_eid < old_rt_eid {
            mob_eid = world
                .coordinator
                .runtime_mut()
                .spawn_mob(
                    VanillaDimensionId::Nether,
                    EntityTypeId::ZOMBIE,
                    nether_mob_pos,
                )
                .map_err(|e| format!("{e:?}"))?;
        }
        assert_eq!(mob_eid, old_rt_eid);

        let bob_nether_pos = [12.5, 70.0, -8.5];
        world
            .coordinator
            .runtime_mut()
            .travel_player_dimension([2; 16], VanillaDimensionId::Nether, bob_nether_pos)
            .map_err(|e| format!("{e:?}"))?;
        world.flush_all_runtime_events();
        send_accept_tp(&mut world, e2)?;

        if let Some(p1) = world.players.get_mut(&e1) {
            p1.outbound.clear();
        }
        world.handle_command(e1, "/tp Alice Bob");

        let frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound)?;
        let respawn_count = frames
            .iter()
            .filter(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_RESPAWN_ID)
            .count();
        assert_eq!(respawn_count, 1);

        // Flushing runtime events again must not emit a duplicate Respawn packet.
        world.flush_all_runtime_events();
        let extra_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound)?;
        assert_eq!(
            extra_frames
                .iter()
                .filter(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_RESPAWN_ID)
                .count(),
            0
        );

        let rt = world.coordinator.runtime();
        assert!(
            rt.dim_runtime(VanillaDimensionId::Overworld)
                .entities
                .get(old_rt_eid)
                .is_none_or(|e| e.removed),
            "Alice's old Overworld entity must be removed after cross-dimension /tp"
        );
        let alice_rp = rt
            .players
            .get(&[1; 16])
            .ok_or("missing Alice runtime player after tp")?;
        assert_eq!(alice_rp.dimension, VanillaDimensionId::Nether);
        assert_ne!(alice_rp.entity_id, old_rt_eid);
        assert_eq!(alice_rp.position, bob_nether_pos);

        let migrated_ent = rt
            .dim_runtime(VanillaDimensionId::Nether)
            .entities
            .get(alice_rp.entity_id)
            .ok_or("missing migrated Alice entity in Nether")?;
        assert!(!migrated_ent.removed);
        assert_eq!(migrated_ent.pos, bob_nether_pos);

        let mob_after = rt
            .dim_runtime(VanillaDimensionId::Nether)
            .entities
            .get(mob_eid)
            .ok_or("missing colliding Nether mob")?;
        assert_eq!(
            mob_after.pos, nether_mob_pos,
            "unrelated Nether entity sharing Alice's old entity_id must not be modified"
        );

        let alice_session = world.players.get(&e1).ok_or("missing Alice session")?;
        assert_eq!(alice_session.dimension, VanillaDimensionId::Nether);
        assert_eq!(alice_session.position, bob_nether_pos);

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn immediate_respawn_on_fatal_runtime_lava_damage_syncs_death_drops_and_respawn()
    -> Result<(), String> {
        let cfg = test_config()?;
        let mut world =
            MultiplayerWorld::open_test_with_radius(&cfg, YardPolicy::Material64, 4, 0)?;
        let e1 = world.admit_player([1; 16], "Burner".to_owned(), Vec::new())?;
        send_accept_tp(&mut world, e1)?;
        world.step_world_tick()?;

        let dim = VanillaDimensionId::Overworld;
        let spawn_pos = world.players.get(&e1).ok_or("missing Burner")?.position;
        let lava_block = BlockPos {
            x: (spawn_pos[0].floor() as i32) + 5,
            y: spawn_pos[1].floor() as i32,
            z: (spawn_pos[2].floor() as i32) + 5,
        };
        let lava_pos = [
            f64::from(lava_block.x) + 0.5,
            f64::from(lava_block.y),
            f64::from(lava_block.z) + 0.5,
        ];

        let diamond = vanilla_items::item_from_name("diamond").ok_or("missing diamond")?;
        {
            let rt = world.coordinator.runtime_mut();
            rt.set_gamerule("immediate_respawn", "true")?;
            rt.set_keep_inventory(false);
            rt.set_client_loaded([1; 16]);
            rt.set_block_by_name(
                dim,
                BlockPos {
                    x: lava_block.x,
                    y: lava_block.y - 1,
                    z: lava_block.z,
                },
                "stone",
            )
            .map_err(|e| format!("{e:?}"))?;
            rt.set_block_by_name(dim, lava_block, "lava")
                .map_err(|e| format!("{e:?}"))?;
            rt.set_block(
                dim,
                BlockPos {
                    x: lava_block.x,
                    y: lava_block.y + 1,
                    z: lava_block.z,
                },
                VanillaBlockState::AIR,
            )
            .map_err(|e| format!("{e:?}"))?;
            if let Some(rp) = rt.players.get_mut(&[1; 16]) {
                rp.health = 2.0;
                rp.invulnerable_ticks = 0;
                rp.slots[0] = Some(RuntimeItemStack::new(diamond, 1));
            }
        }
        world
            .coordinator
            .set_player_position([1; 16], lava_pos, [0.0, 0.0])
            .map_err(|e| format!("{e:?}"))?;
        if let Some(sp) = world.coordinator.player_mut(&[1; 16]) {
            sp.health = 2.0;
            sp.food = 20;
            sp.saturation = 5.0;
            sp.food_tick_timer = 9;
        }
        if let Some(p1) = world.players.get_mut(&e1) {
            p1.position = lava_pos;
            p1.health = 2.0;
            p1.outbound.clear();
        }

        world.step_world_tick()?;

        let frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing Burner")?.outbound)?;
        let saw_zero_health = frames.iter().any(|(id, p)| {
            *id == multiplayer_packets::CLIENTBOUND_SET_HEALTH_ID
                && matches!(
                    multiplayer_packets::decode_clientbound(*id, p),
                    Ok(ClientboundMultiplayer::SetHealth { health, .. }) if health <= 0.0
                )
        });
        assert!(
            saw_zero_health,
            "expected SetHealth(0.0) frame before immediate respawn"
        );
        let kill_idx = frames
            .iter()
            .position(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_PLAYER_COMBAT_KILL_ID)
            .ok_or("missing PlayerCombatKill frame on fatal runtime lava damage")?;
        let respawn_idx = frames
            .iter()
            .position(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_RESPAWN_ID)
            .ok_or("missing Respawn frame on immediate_respawn=true")?;
        assert!(
            kill_idx < respawn_idx,
            "PlayerCombatKill must be emitted before Respawn"
        );

        let rt = world.coordinator.runtime();
        let rp = rt.players.get(&[1; 16]).ok_or("missing runtime player")?;
        assert!(
            rp.slots[0].is_none(),
            "keep_inventory=false must drop inventory on fatal runtime damage before respawn"
        );
        assert!(
            rt.list_dimension_entities(dim)
                .iter()
                .any(|s| s.type_id == EntityTypeId::ITEM),
            "dropped item entity must spawn at death location"
        );
        assert_eq!(rp.health, 20.0);
        assert!(!rp.waiting_for_respawn);
        assert_ne!(rp.position, lava_pos);

        let p1 = world.players.get(&e1).ok_or("missing Burner session")?;
        assert!(!p1.dead);
        assert_eq!(p1.health, 20.0);
        assert_eq!(p1.position, rp.position);

        let _ = world.coordinator.shutdown();
        Ok(())
    }
}
