//! Persistent single-threaded `LocalSet` multi-TCP server for Java 26.3
//! (`overworld-multiplayer`), unifying multi-login native crypto (`NativeLoginFactory`),
//! `MultiplayerWorldCoordinator` sharded world state + 30s/disconnect `AsyncRegionWriter`
//! checkpoints, cached `stage_single_editor_chunk_compressed_cached` chunk streaming,
//! remote player visibility, PvP combat, fall damage, and chat/commands.
#![forbid(unsafe_code)]

use crate::{
    multiplayer_host::{
        CombatEvent, DamageKind, FURNACE_COOK_TOTAL_TICKS, MOB_ENTITY_ID_BASE, MobTickEvent,
        MultiplayerTickReport, MultiplayerWorldCoordinator, PlayerBlockAction, PlayerTickIntent,
        VitalsCause, WorldContainer,
    },
    railway_config::RailwayConfig,
    yard_policy::YardPolicy,
};
use ironleaf_integration::{
    edit_owner::ChunkEditor,
    loading_chunk::MAXIMUM_CHUNK_BYTES,
    loading_level::{CandidateLevel, encode_candidate_level_with_mode},
    loading_state::encode_candidate_state,
    normal_region::{
        AIR, ALLIUM, AZURE_BLUET, BLUE_ORCHID, BROWN_MUSHROOM, CAVE_VINES_LIT,
        CAVE_VINES_PLANT_LIT, CHEST, COARSE_DIRT, COBBLED_DEEPSLATE_ITEM, COBBLESTONE_ITEM,
        CORNFLOWER, CRAFTING_TABLE, DANDELION, DEAD_BUSH, DEEPSLATE, DEEPSLATE_WIRE_ID, DIRT_ITEM,
        FERN, FURNACE, FURNACE_LIT, FURNACE_LIT_WIRE_ID, FURNACE_WIRE_ID, GRASS, GRAVEL, KELP,
        KELP_PLANT, LAVA, LILY_PAD, MOSS_CARPET, MUD, OAK_PLANKS_ITEM, OXEYE_DAISY,
        OverworldStreamer, PINK_PETALS, PODZOL, POPPY, RED_MUSHROOM, RED_SAND, RED_TULIP, SAND,
        SEAGRASS, SHORT_GRASS, SNOW_BLOCK, SNOW_LAYER, STONE, SUGAR_CANE, SUNFLOWER_LOWER,
        SUNFLOWER_UPPER, SURFACE, TALL_GRASS_LOWER, TALL_GRASS_UPPER, TNT, TORCH, TORCH_WIRE_ID,
        WALL_TORCH_EAST, WALL_TORCH_EAST_WIRE_ID, WALL_TORCH_NORTH, WALL_TORCH_NORTH_WIRE_ID,
        WALL_TORCH_SOUTH, WALL_TORCH_SOUTH_WIRE_ID, WALL_TORCH_WEST, WALL_TORCH_WEST_WIRE_ID,
        WATER, WATER_WIRE_ID, is_region_breakable, is_region_passable, is_region_replaceable,
        is_region_underwater_flora, region_block_light_props, region_food_nutrition,
        region_harvest_drop, region_melee_attack_damage, region_placeable_block,
        region_terrain_state_id, region_tool_spec, region_wire_item_id,
        resolve_structure_chest_loot,
        stage_single_editor_chunk_compressed_with_biomes_and_real_light,
    },
};
use ironleaf_java::{
    bootstrap_state::{BootstrapState, BootstrapStateLimits, encode_state},
    configuration_exchange::{ConfigurationExchange, ExchangeLimits},
    configuration_nested::NestedLimits,
    core_profile::CandidateCoreProfile,
    gameplay::{
        self, ClientboundGameplay, GameplayLimits, Movement, PlayerAction, ServerboundGameplay,
        UseItemOn,
    },
    gameplay_inventory::{
        self, ContainerContent, HOTBAR_START, InventoryLimits, InventoryPayload, InventoryStack,
        MENU_SLOTS,
    },
    join::{CommonSpawnInfo, JoinFields, JoinInput, JoinLimits, encode_join},
    level_setup::LevelLimits,
    multiplayer_packets::{
        self, COW_ENTITY_TYPE_ID, ClientCommandAction, ClientboundMultiplayer, ContainerClickMode,
        EquipmentEntry, EquipmentSlot, Hand, MENU_TYPE_CRAFTING, MENU_TYPE_FURNACE,
        MENU_TYPE_GENERIC_9X3, NbtTextComponent, PIG_ENTITY_TYPE_ID, PLAYER_ENTITY_TYPE_ID,
        PLAYER_INFO_ADD_PLAYER, PLAYER_INFO_UPDATE_GAME_MODE, PLAYER_INFO_UPDATE_HAT,
        PLAYER_INFO_UPDATE_LATENCY, PLAYER_INFO_UPDATE_LISTED, PlayerInfoEntry, ProfileProperty,
        RespawnInfo, SHEEP_ENTITY_TYPE_ID, ServerboundMultiplayer, SlotItemStack,
        SwingAnimationKind, ZOMBIE_ENTITY_TYPE_ID, encode_clientbound, encode_delta_coordinate,
    },
    packed_position,
    play::{ClientboundPlay, PlayLimits, PositionCorrection, encode_clientbound as encode_play_cb},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_nbt::NbtLimits;
use ironleaf_session_policy::SessionPolicy;
use ironleaf_sim::{BlockCommand, BlockOutcome, inventory::ItemId, mob_ai::MobKind};
use ironleaf_storage::{actors::StoredStack, region_checkpoint::StoredContainerKind};
use ironleaf_wire::{
    frame::{FrameLimits, encode_compressed},
    primitive::{Reader, decode_varint, encode_varint},
};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    time::Duration,
};

pub(crate) const COMPRESSION_THRESHOLD: usize = 256;
pub(crate) const DEFAULT_MAX_PLAYERS: usize = 64;
pub(crate) const TICK_INTERVAL: Duration = Duration::from_millis(50);
pub(crate) const CHECKPOINT_INTERVAL_TICKS: u64 = 600;
pub(crate) const TIME_SYNC_INTERVAL_TICKS: u64 = 20;
pub(crate) const KEEPALIVE_INTERVAL_TICKS: u64 = 200;
pub(crate) const STREAMING_BATCH_CHUNKS: usize = 16;
pub(crate) const MAX_OUTBOUND_QUEUE_FRAMES: usize = 1024;
pub(crate) const MAX_EXTRA_CHUNK_EDITORS: usize = 256;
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
) -> Result<ConfigurationExchange, String> {
    let limits = ExchangeLimits {
        frame: FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 3,
        },
        simple: ironleaf_java::configuration::ConfigurationLimits {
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
    };
    let exchange = ConfigurationExchange::new_core_profile(limits)
        .map_err(|e| format!("{e:?}"))?
        .with_multiplayer_runtime_additions()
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

#[derive(Debug, Clone)]
pub(crate) struct PlayerSessionState {
    pub entity_id: i32,
    pub uuid: [u8; 16],
    pub name: String,
    pub properties: Vec<ProfileProperty>,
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
    pub dead: bool,
    pub last_keepalive_id: Option<i64>,
    pub pending_teleport_id: Option<i32>,
    pub center_chunk: ChunkPos,
    pub sent_chunks: BTreeSet<ChunkPos>,
    pub pending_chunks: VecDeque<ChunkPos>,
    pub waiting_chunk_batch_ack: bool,
    pub dirty_motion: bool,
    pub open_container: Option<(i32, BlockPos)>,
    pub next_container_id: i32,
    pub container_state_id: i32,
    pub outbound: VecDeque<Vec<u8>>,
}

impl PlayerSessionState {
    pub(crate) fn allocate_container_id(&mut self) -> i32 {
        let id = self.next_container_id.max(1);
        self.next_container_id = if id == i32::MAX { 1 } else { id + 1 };
        id
    }

    pub(crate) fn bump_container_state_id(&mut self) -> i32 {
        self.container_state_id = if self.container_state_id == i32::MAX {
            1
        } else {
            self.container_state_id + 1
        };
        self.container_state_id
    }
    fn push_frame(&mut self, frame: Vec<u8>) {
        if self.outbound.len() < MAX_OUTBOUND_QUEUE_FRAMES {
            self.outbound.push_back(frame);
        }
    }

    fn current_chunk(&self) -> ChunkPos {
        ChunkPos {
            x: (self.position[0].floor() as i32).div_euclid(16),
            z: (self.position[2].floor() as i32).div_euclid(16),
        }
    }

    fn info_entry(&self) -> PlayerInfoEntry {
        PlayerInfoEntry {
            uuid: self.uuid,
            name: self.name.clone(),
            properties: self.properties.clone(),
            game_mode: 0,
            listed: true,
            latency_ms: 0,
            display_name: None,
            list_order: 0,
            show_hat: true,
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

fn mob_entity_type_id(kind: MobKind) -> i32 {
    match kind {
        MobKind::Pig => PIG_ENTITY_TYPE_ID,
        MobKind::Cow => COW_ENTITY_TYPE_ID,
        MobKind::Sheep => SHEEP_ENTITY_TYPE_ID,
        MobKind::Zombie => ZOMBIE_ENTITY_TYPE_ID,
    }
}

fn mob_kind_label(kind: MobKind) -> &'static str {
    match kind {
        MobKind::Pig => "Pig",
        MobKind::Cow => "Cow",
        MobKind::Sheep => "Sheep",
        MobKind::Zombie => "Zombie",
    }
}

fn multiplayer_wire_item_id(item: ItemId) -> Option<i32> {
    if item == COBBLESTONE_ITEM {
        return Some(62);
    }
    region_wire_item_id(item).or_else(|| region_tool_spec(item).map(|spec| spec.wire_id))
}

fn multiplayer_placeable_block(item: ItemId) -> Option<(BlockState, i32)> {
    if item == COBBLESTONE_ITEM {
        return Some((SURFACE, 14));
    }
    if item == COBBLED_DEEPSLATE_ITEM {
        return Some((DEEPSLATE, DEEPSLATE_WIRE_ID));
    }
    region_placeable_block(item)
}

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

fn player_slot_to_inventory_menu_slot(slot_idx: usize) -> Option<usize> {
    if slot_idx < 9 {
        Some(HOTBAR_START + slot_idx)
    } else if slot_idx < 36 {
        Some(slot_idx)
    } else {
        None
    }
}

fn block_overlaps_player(pos: BlockPos, ppos: [f64; 3]) -> bool {
    let bx_min = f64::from(pos.x);
    let bx_max = bx_min + 1.0;
    let by_min = f64::from(pos.y);
    let by_max = by_min + 1.0;
    let bz_min = f64::from(pos.z);
    let bz_max = bz_min + 1.0;

    let px_min = ppos[0] - 0.3;
    let px_max = ppos[0] + 0.3;
    let py_min = ppos[1];
    let py_max = ppos[1] + 1.8;
    let pz_min = ppos[2] - 0.3;
    let pz_max = ppos[2] + 0.3;

    bx_min < px_max
        && bx_max > px_min
        && by_min < py_max
        && by_max > py_min
        && bz_min < pz_max
        && bz_max > pz_min
}

pub(crate) struct MultiplayerWorld {
    pub coordinator: MultiplayerWorldCoordinator,
    pub profile: CandidateCoreProfile,
    pub streamer: OverworldStreamer,
    pub world_seed: i64,
    pub origin_editor: ChunkEditor,
    pub extra_editors: BTreeMap<ChunkPos, ChunkEditor>,
    pub streaming_radius: i32,
    pub spawn_pos: [f64; 3],
    pub max_players: usize,
    pub world_tick: u64,
    pub players: BTreeMap<i32, PlayerSessionState>,
    pub uuid_to_entity: BTreeMap<[u8; 16], i32>,
    pub pending_intents: Vec<PlayerTickIntent>,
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

    pub(crate) fn open_with_radius(
        config: &RailwayConfig,
        yard_policy: YardPolicy,
        max_players: usize,
        streaming_radius: i32,
    ) -> Result<Self, String> {
        let max_players = max_players.max(1);
        let mut coordinator = MultiplayerWorldCoordinator::open_with_shard_radius(
            config,
            SessionPolicy::Multiplayer,
            yard_policy,
            streaming_radius,
            max_players,
        )
        .map_err(|e| format!("{e:?}"))?;
        coordinator.set_auto_checkpoint_interval(Some(CHECKPOINT_INTERVAL_TICKS));

        let world_seed = config.world_seed();
        let profile = CandidateCoreProfile::new().map_err(|e| format!("{e:?}"))?;
        let mut streamer = OverworldStreamer::new(world_seed).map_err(|e| format!("{e:?}"))?;
        streamer.enable_full_overworld_worldgen();
        streamer.enable_background_prefetch();
        let center = ChunkPos { x: 0, z: 0 };
        let snapshots = streamer
            .generate_window(center, streaming_radius)
            .map_err(|e| format!("{e:?}"))?;
        let mut origin_editor =
            ChunkEditor::new_streaming_overworld(center, streaming_radius, snapshots)
                .map_err(|e| format!("{e:?}"))?;

        let spawn_block = find_surface_spawn_or_search(&origin_editor, &mut streamer)
            .unwrap_or(BlockPos { x: 8, y: 65, z: 8 });
        let spawn_chunk = ironleaf_world::chunk_position(spawn_block);
        if !origin_editor.contains_chunk(spawn_chunk) {
            let relocated = streamer
                .generate_window(spawn_chunk, streaming_radius)
                .map_err(|e| format!("{e:?}"))?;
            origin_editor =
                ChunkEditor::new_streaming_overworld(spawn_chunk, streaming_radius, relocated)
                    .map_err(|e| format!("{e:?}"))?;
        }

        if let Some(checkpoint) = coordinator.loaded_checkpoint() {
            let mut in_origin = Vec::new();
            for &(pos, state) in &checkpoint.block_deltas {
                if origin_editor.contains_chunk(ironleaf_world::chunk_position(pos)) {
                    in_origin.push((pos, state));
                }
            }
            if !in_origin.is_empty() {
                origin_editor
                    .apply_streaming_deltas(&in_origin, checkpoint.generation)
                    .map_err(|e| format!("{e:?}"))?;
            }
        }
        streamer.prefetch_ring(spawn_chunk, streaming_radius + 1);

        let spawn_pos = [
            f64::from(spawn_block.x) + 0.5,
            f64::from(spawn_block.y),
            f64::from(spawn_block.z) + 0.5,
        ];

        Ok(Self {
            coordinator,
            profile,
            streamer,
            world_seed,
            origin_editor,
            extra_editors: BTreeMap::new(),
            streaming_radius,
            spawn_pos,
            max_players,
            world_tick: 0,
            players: BTreeMap::new(),
            uuid_to_entity: BTreeMap::new(),
            pending_intents: Vec::new(),
        })
    }

    #[cfg(test)]
    pub(crate) fn active_player_count(&self) -> usize {
        self.players.len()
    }

    fn stage_chunk_frame(&mut self, pos: ChunkPos) -> Result<Vec<u8>, &'static str> {
        let biome_sections = self
            .streamer
            .sample_chunk_wire_biomes(pos)
            .map_err(|_| "failed to sample chunk wire biomes")?;
        if self.origin_editor.contains_chunk(pos) {
            let arc = stage_single_editor_chunk_compressed_with_biomes_and_real_light(
                &self.origin_editor,
                pos,
                &biome_sections,
                MAXIMUM_CHUNK_BYTES,
                COMPRESSION_THRESHOLD,
                wire_frame_limits(),
            )
            .map_err(|_| "failed to stage resident overworld chunk")?;
            return Ok(arc.as_ref().to_vec());
        }
        if let Some(editor) = self.extra_editors.get(&pos) {
            let arc = stage_single_editor_chunk_compressed_with_biomes_and_real_light(
                editor,
                pos,
                &biome_sections,
                MAXIMUM_CHUNK_BYTES,
                COMPRESSION_THRESHOLD,
                wire_frame_limits(),
            )
            .map_err(|_| "failed to stage cached extra overworld chunk")?;
            return Ok(arc.as_ref().to_vec());
        }
        let snapshots = self
            .streamer
            .take_or_generate_batch(&[pos])
            .map_err(|_| "failed to generate outer chunk snapshot")?;
        let mut editor = ChunkEditor::new_streaming_overworld(pos, 0, snapshots)
            .map_err(|_| "failed to wrap outer chunk snapshot")?;
        if let Some(checkpoint) = self.coordinator.loaded_checkpoint() {
            let mut chunk_deltas = Vec::new();
            for &(bpos, bstate) in &checkpoint.block_deltas {
                if ironleaf_world::chunk_position(bpos) == pos {
                    chunk_deltas.push((bpos, bstate));
                }
            }
            if !chunk_deltas.is_empty() {
                let _ = editor.apply_streaming_deltas(&chunk_deltas, checkpoint.generation);
            }
        }
        let arc = stage_single_editor_chunk_compressed_with_biomes_and_real_light(
            &editor,
            pos,
            &biome_sections,
            MAXIMUM_CHUNK_BYTES,
            COMPRESSION_THRESHOLD,
            wire_frame_limits(),
        )
        .map_err(|_| "failed to stage outer overworld chunk")?;
        if self.extra_editors.len() >= MAX_EXTRA_CHUNK_EDITORS
            && let Some(&evict_key) = self
                .extra_editors
                .keys()
                .find(|&&k| !self.players.values().any(|p| p.sent_chunks.contains(&k)))
        {
            self.extra_editors.remove(&evict_key);
        }
        self.extra_editors.insert(pos, editor);
        Ok(arc.as_ref().to_vec())
    }

    fn equipment_packet_for(&self, player: &PlayerSessionState) -> ClientboundMultiplayer {
        let item_id = self
            .coordinator
            .player(&player.uuid)
            .and_then(|cp| cp.slots.get(usize::from(player.selected_slot)).copied())
            .flatten()
            .and_then(|s| Self::stored_stack_to_slot_item(Some(s)))
            .map(|s| s.item_id);
        ClientboundMultiplayer::SetEquipment {
            entity_id: player.entity_id,
            slots: vec![EquipmentEntry {
                slot: EquipmentSlot::MainHand,
                item_id,
                count: i32::from(item_id.is_some()),
            }],
        }
    }

    fn held_placeable_for(&self, player: &PlayerSessionState) -> Option<(BlockState, i32)> {
        self.coordinator
            .player(&player.uuid)
            .and_then(|cp| cp.slots.get(usize::from(player.selected_slot)).copied())
            .flatten()
            .filter(|stack| stack.count > 0)
            .and_then(|stack| multiplayer_placeable_block(ItemId(stack.item)))
    }

    pub(crate) fn can_admit_player(&self, uuid: &[u8; 16]) -> Result<(), &'static str> {
        if self.uuid_to_entity.contains_key(uuid) {
            return Err("player UUID is already connected");
        }
        if self.players.len() >= self.max_players {
            return Err("multiplayer world is full");
        }
        Ok(())
    }

    pub(crate) fn admit_player(
        &mut self,
        uuid: [u8; 16],
        name: String,
        properties: Vec<ProfileProperty>,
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
        let is_new_saved_player = self
            .coordinator
            .loaded_checkpoint()
            .is_none_or(|coord_state| !coord_state.players.iter().any(|p| p.player_uuid == uuid));
        if self.coordinator.loaded_checkpoint().is_some()
            && is_new_saved_player
            && ticks_stepped == 0
        {
            start_pos = self.spawn_pos;
        }
        if is_new_saved_player
            && ticks_stepped == 0
            && let Some(cp) = self.coordinator.player_mut(&uuid)
            && cp.slots[1].is_none()
            && cp.slots[2].is_none()
        {
            cp.slots[1] = Some(StoredStack {
                item: DIRT_ITEM.0,
                count: 64,
                wear: None,
            });
            cp.slots[2] = Some(StoredStack {
                item: OAK_PLANKS_ITEM.0,
                count: 64,
                wear: None,
            });
        }
        if !start_pos.iter().all(|v| v.is_finite()) {
            start_pos = self.spawn_pos;
        }
        if self.coordinator.loaded_checkpoint().is_none() {
            start_pos = self.spawn_pos;
        }
        let yaw = rotation[0];
        let pitch = rotation[1];
        let selected_slot = admitted_slot.min(8);
        let admitted_air_ticks = self.coordinator.player(&uuid).map_or(300, |p| p.air_ticks);

        let center_chunk = ChunkPos {
            x: (start_pos[0].floor() as i32).div_euclid(16),
            z: (start_pos[2].floor() as i32).div_euclid(16),
        };
        let teleport_id = 1;

        let mut player = PlayerSessionState {
            entity_id,
            uuid,
            name: name.clone(),
            properties,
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
            dead: admitted_dead,
            last_keepalive_id: None,
            pending_teleport_id: Some(teleport_id),
            center_chunk,
            sent_chunks: BTreeSet::new(),
            pending_chunks: VecDeque::new(),
            waiting_chunk_batch_ack: true,
            dirty_motion: false,
            open_container: None,
            next_container_id: 1,
            container_state_id: 1,
            outbound: VecDeque::new(),
        };

        let initial_frames = self.build_initial_join_frames(&mut player, teleport_id)?;
        for frame in initial_frames {
            player.push_frame(frame);
        }
        if let Ok(time_frame) = self.encode_set_time_frame() {
            player.push_frame(time_frame);
        }
        if let Ok(health_frame) = encode_multiplayer_frame(&ClientboundMultiplayer::SetHealth {
            health: admitted_health,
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
        sort_chunks_by_distance(&mut outer, center_chunk);
        player.pending_chunks.extend(outer);

        // Inform the joining player of existing online players and vice versa.
        let mut tab_entries = Vec::with_capacity(self.players.len() + 1);
        tab_entries.push(player.info_entry());
        let mut existing_spawn_frames = Vec::new();
        for existing in self.players.values() {
            tab_entries.push(existing.info_entry());
            existing_spawn_frames.push(encode_multiplayer_frame(&existing.add_entity_packet())?);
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
        let all_info_frame = encode_multiplayer_frame(&ClientboundMultiplayer::PlayerInfoUpdate {
            actions: PLAYER_INFO_ADD_PLAYER
                | PLAYER_INFO_UPDATE_GAME_MODE
                | PLAYER_INFO_UPDATE_LISTED
                | PLAYER_INFO_UPDATE_LATENCY
                | PLAYER_INFO_UPDATE_HAT,
            entries: tab_entries,
        })?;
        player.push_frame(all_info_frame);
        for frame in existing_spawn_frames {
            player.push_frame(frame);
        }
        for mob in self.coordinator.mobs_snapshot() {
            let spec = MobSpawnSpec {
                entity_id: mob.entity_id,
                uuid: mob.uuid,
                entity_type: mob_entity_type_id(mob.kind),
                position: mob.position,
                velocity: mob.velocity,
                yaw: mob.yaw,
                pitch: mob.pitch,
                head_yaw: mob.head_yaw,
            };
            if let Some(frame) = Self::mob_spawn_frame(&spec) {
                player.push_frame(frame);
            }
        }

        let join_info_frame =
            encode_multiplayer_frame(&ClientboundMultiplayer::PlayerInfoUpdate {
                actions: PLAYER_INFO_ADD_PLAYER
                    | PLAYER_INFO_UPDATE_GAME_MODE
                    | PLAYER_INFO_UPDATE_LISTED
                    | PLAYER_INFO_UPDATE_LATENCY
                    | PLAYER_INFO_UPDATE_HAT,
                entries: vec![player.info_entry()],
            })?;
        let join_entity_frame = encode_multiplayer_frame(&player.add_entity_packet())?;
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
            other.push_frame(join_entity_frame.clone());
            other.push_frame(join_sync_frame.clone());
            other.push_frame(join_equip_frame.clone());
            other.push_frame(join_chat_frame.clone());
        }
        player.push_frame(join_chat_frame);

        self.uuid_to_entity.insert(uuid, entity_id);
        self.players.insert(entity_id, player);
        Ok(entity_id)
    }

    fn encode_player_inventory_content_frame(
        &self,
        uuid: [u8; 16],
        state_id: i32,
    ) -> Result<Vec<u8>, &'static str> {
        let mut slots: [Option<InventoryStack>; MENU_SLOTS] = [None; MENU_SLOTS];
        if let Some(cp) = self.coordinator.player(&uuid) {
            for (slot_idx, stored_opt) in cp.slots.iter().copied().enumerate() {
                let Some(stored) = stored_opt else {
                    continue;
                };
                let Some(menu_slot) = player_slot_to_inventory_menu_slot(slot_idx) else {
                    continue;
                };
                if let Some(slot_item) = Self::stored_stack_to_slot_item(Some(stored)) {
                    let count = u8::try_from(slot_item.count.clamp(1, 64)).unwrap_or(64);
                    let damage = slot_item.damage.and_then(|d| u32::try_from(d).ok());
                    slots[menu_slot] = Some(InventoryStack {
                        count,
                        item_id: slot_item.item_id,
                        damage,
                    });
                }
            }
        }
        let inv_payload = gameplay_inventory::encode_inventory_payload(
            &InventoryPayload::Content(ContainerContent {
                state_id,
                slots,
                carried: None,
            }),
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
        )
        .map_err(|_| "failed to encode player inventory content")?;
        encode_play_frame(0x12, &inv_payload)
    }

    fn build_initial_join_frames(
        &mut self,
        player: &mut PlayerSessionState,
        teleport_id: i32,
    ) -> Result<Vec<Vec<u8>>, &'static str> {
        let dimension = self
            .profile
            .id("minecraft:dimension_type", "minecraft:overworld")
            .map_err(|_| "overworld dimension type missing")?;
        let max_players_i32 = i32::try_from(self.max_players).unwrap_or(64);
        let join_payload = encode_join(
            JoinInput {
                dimensions: &["minecraft:overworld"],
                fields: JoinFields {
                    player_id: player.entity_id,
                    hardcore: false,
                    maximum_players: max_players_i32,
                    chunk_radius: self.streaming_radius,
                    simulation_distance: 10,
                    reduced_debug_info: false,
                    show_death_screen: true,
                    limited_crafting: false,
                    spawn: CommonSpawnInfo {
                        dimension_type: dimension.wire_id(),
                        dimension_key: "minecraft:overworld",
                        seed: self.world_seed,
                        current_mode: 0,
                        previous_mode: None,
                        debug: false,
                        flat: false,
                        last_death: None,
                        portal_cooldown: 0,
                        sea_level: 63,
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

        let spawn_block = BlockPos {
            x: player.position[0].floor() as i32,
            y: player.position[1].floor() as i32,
            z: player.position[2].floor() as i32,
        };
        let packed_spawn = packed_position::pack(spawn_block.x, spawn_block.y, spawn_block.z)
            .map_err(|_| "spawn coordinates outside packed bounds")?;
        let CandidateLevel {
            difficulty,
            border,
            clocks,
            default_spawn,
            tick_rate,
            tick_steps,
        } = encode_candidate_level_with_mode(
            &self.profile,
            player.center_chunk.x,
            player.center_chunk.z,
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
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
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
        frames.push(encode_play_frame(0x0a, difficulty.as_bytes())?);
        frames.push(encode_play_frame(0x41, state.abilities.as_bytes())?);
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

        // Inner 3x3 chunk batch wrapped in ChunkBatchStart (0x0c) / ChunkBatchFinish (0x0b).
        frames.push(encode_play_frame(0x0c, &[])?);
        let mut inner_chunks = Vec::with_capacity(9);
        for dx in -1..=1 {
            for dz in -1..=1 {
                inner_chunks.push(ChunkPos {
                    x: player.center_chunk.x + dx,
                    z: player.center_chunk.z + dz,
                });
            }
        }
        sort_chunks_by_distance(&mut inner_chunks, player.center_chunk);
        for chunk_pos in &inner_chunks {
            let chunk_frame = self.stage_chunk_frame(*chunk_pos)?;
            player.sent_chunks.insert(*chunk_pos);
            frames.push(chunk_frame);
        }
        frames.push(encode_play_frame(0x0b, &[inner_chunks.len() as u8])?);
        frames.push(encode_play_frame(0x6a, state.health.as_bytes())?);
        Ok(frames)
    }

    pub(crate) fn remove_player(&mut self, entity_id: i32) {
        let Some(player) = self.players.remove(&entity_id) else {
            return;
        };
        self.uuid_to_entity.remove(&player.uuid);
        self.pending_intents
            .retain(|intent| intent.player_uuid != player.uuid);
        let _ = self.coordinator.retire_player(player.uuid);
        if self.players.is_empty() {
            let _ = self.coordinator.enqueue_checkpoint();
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
        match packet_id {
            0x00 => {
                // AcceptTeleportation: read canonical leading VarInt (accepts both MC 26.3
                // teleport-id-only and fixed legacy TeleportAccept payloads).
                let mut r = Reader::new(payload);
                if let Ok(tid) = r.varint()
                    && let Some(player) = self.players.get_mut(&entity_id)
                    && player.pending_teleport_id == Some(tid)
                {
                    player.pending_teleport_id = None;
                }
            }
            0x0b => {
                // ChunkBatchReceived(f32 rate)
                if payload.len() == 4 {
                    let rate = f32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]);
                    if rate.is_finite() && rate > 0.0 {
                        if let Some(player) = self.players.get_mut(&entity_id) {
                            player.waiting_chunk_batch_ack = false;
                        }
                        self.pump_chunk_batches(entity_id);
                    }
                }
            }
            0x2c => {
                // PlayerLoaded acknowledgement accepted; no extra state required.
            }
            0x1c => {
                // KeepAlive response
                if payload.len() == 8
                    && let Some(player) = self.players.get_mut(&entity_id)
                {
                    let ka = i64::from_be_bytes([
                        payload[0], payload[1], payload[2], payload[3], payload[4], payload[5],
                        payload[6], payload[7],
                    ]);
                    if player.last_keepalive_id == Some(ka) {
                        player.last_keepalive_id = None;
                    }
                }
            }
            0x1e..=0x21 => {
                if let Ok(ServerboundGameplay::Move(mv)) = gameplay::decode_serverbound(
                    packet_id,
                    payload,
                    GameplayLimits {
                        maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
                    },
                ) {
                    self.handle_movement(entity_id, mv);
                }
            }
            0x36 => {
                if let Ok(ServerboundGameplay::SelectedSlot(slot)) = gameplay::decode_serverbound(
                    packet_id,
                    payload,
                    GameplayLimits {
                        maximum_payload_bytes: gameplay::MAXIMUM_PAYLOAD_BYTES,
                    },
                ) && (0..=8).contains(&slot)
                {
                    self.handle_selected_slot(entity_id, slot as u8);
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
                    entity_id: target, ..
                }) = multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_pvp_swing(entity_id);
                    self.handle_pvp_attack(entity_id, target);
                }
            }
            multiplayer_packets::SERVERBOUND_SWING_ID => {
                self.handle_pvp_swing(entity_id);
            }
            multiplayer_packets::SERVERBOUND_CHAT_ID => {
                if let Ok(ServerboundMultiplayer::Chat { message, .. }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_chat(entity_id, &message);
                }
            }
            multiplayer_packets::SERVERBOUND_CHAT_COMMAND_ID => {
                if let Ok(ServerboundMultiplayer::ChatCommand { command }) =
                    multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_command(entity_id, &command);
                }
            }
            multiplayer_packets::SERVERBOUND_CLIENT_COMMAND_ID => {
                if let Ok(ServerboundMultiplayer::ClientCommand(
                    ClientCommandAction::PerformRespawn,
                )) = multiplayer_packets::decode_serverbound(packet_id, payload)
                {
                    self.handle_respawn(entity_id);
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
                if let Ok(ServerboundMultiplayer::ContainerClick {
                    container_id,
                    state_id,
                    slot_num,
                    button_num,
                    mode,
                    ..
                }) = multiplayer_packets::decode_serverbound(packet_id, payload)
                    && container_id > 0
                {
                    self.handle_container_click(
                        entity_id,
                        container_id,
                        state_id,
                        slot_num,
                        button_num,
                        mode,
                    );
                }
            }
            // Harmless advisory Play packets (sprint, crouch, ping, tick end, etc.)
            _ => {
                let _ = (decode_varint, payload);
            }
        }
    }

    fn handle_movement(&mut self, entity_id: i32, mv: Movement) {
        let mut center_changed: Option<(ChunkPos, ChunkPos)> = None;
        {
            let Some(player) = self.players.get_mut(&entity_id) else {
                return;
            };
            if player.dead {
                return;
            }
            let uuid = player.uuid;
            let on_ground = (mv.flags & 0x01) != 0;
            if let Some(pos) = mv.position {
                if !pos.iter().all(|v| v.is_finite()) {
                    return;
                }
                player.position = pos;
                let new_chunk = player.current_chunk();
                if new_chunk != player.center_chunk {
                    center_changed = Some((player.center_chunk, new_chunk));
                    player.center_chunk = new_chunk;
                }
            }
            if let Some(rot) = mv.rotation
                && rot.iter().all(|v| v.is_finite())
                && (-90.0..=90.0).contains(&rot[1])
            {
                player.yaw = rot[0];
                player.pitch = rot[1];
            }
            player.grounded = on_ground;
            player.dirty_motion = true;
            self.pending_intents.push(PlayerTickIntent {
                player_uuid: uuid,
                move_to: mv.position,
                grounded: Some(on_ground),
                rotation: mv.rotation.map(|r| [r[0], r[1].clamp(-90.0, 90.0)]),
                selected_slot: None,
                action: None,
            });
        }

        if let Some((old_center, new_center)) = center_changed {
            self.update_player_chunk_window(entity_id, old_center, new_center);
            self.pump_chunk_batches(entity_id);
        }
    }

    fn update_player_chunk_window(
        &mut self,
        entity_id: i32,
        _old_center: ChunkPos,
        new_center: ChunkPos,
    ) {
        let radius = self.streaming_radius;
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
        player.pending_chunks.retain(|pos| in_window(*pos));

        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let pos = ChunkPos {
                    x: new_center.x + dx,
                    z: new_center.z + dz,
                };
                if !player.sent_chunks.contains(&pos) && !player.pending_chunks.contains(&pos) {
                    player.pending_chunks.push_back(pos);
                }
            }
        }
        sort_chunks_by_distance(player.pending_chunks.make_contiguous(), new_center);
        self.streamer.prefetch_ring(new_center, radius + 1);
    }

    pub(crate) fn pump_chunk_batches(&mut self, entity_id: i32) {
        let to_send: Vec<ChunkPos> = {
            let Some(player) = self.players.get_mut(&entity_id) else {
                return;
            };
            if player.waiting_chunk_batch_ack || player.pending_chunks.is_empty() {
                return;
            }
            let count = player.pending_chunks.len().min(STREAMING_BATCH_CHUNKS);
            let mut batch = Vec::with_capacity(count);
            for _ in 0..count {
                if let Some(pos) = player.pending_chunks.pop_front()
                    && !player.sent_chunks.contains(&pos)
                {
                    batch.push(pos);
                }
            }
            batch
        };
        if to_send.is_empty() {
            return;
        }
        let mut chunk_frames = Vec::with_capacity(to_send.len());
        let mut sent_positions = Vec::with_capacity(to_send.len());
        for pos in to_send {
            match self.stage_chunk_frame(pos) {
                Ok(frame) => {
                    chunk_frames.push(frame);
                    sent_positions.push(pos);
                }
                Err(_) => {
                    if let Some(player) = self.players.get_mut(&entity_id) {
                        player.pending_chunks.push_front(pos);
                    }
                    break;
                }
            }
        }
        if chunk_frames.is_empty() {
            return;
        }
        let count = chunk_frames.len() as u8;
        let (Ok(start_frame), Ok(finish_frame)) = (
            encode_play_frame(0x0c, &[]),
            encode_play_frame(0x0b, &[count]),
        ) else {
            return;
        };
        let Some(player) = self.players.get_mut(&entity_id) else {
            return;
        };
        player.waiting_chunk_batch_ack = true;
        for pos in sent_positions {
            player.sent_chunks.insert(pos);
        }
        player.push_frame(start_frame);
        for cf in chunk_frames {
            player.push_frame(cf);
        }
        player.push_frame(finish_frame);
    }

    fn handle_selected_slot(&mut self, entity_id: i32, slot: u8) {
        let uuid;
        {
            let Some(player) = self.players.get_mut(&entity_id) else {
                return;
            };
            if player.dead {
                return;
            }
            player.selected_slot = slot;
            uuid = player.uuid;
        }
        if let Some(cp) = self.coordinator.player_mut(&uuid) {
            cp.selected_slot = slot;
        }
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
                if other_id != entity_id {
                    other.push_frame(frame.clone());
                }
            }
        }
    }

    fn current_block_at(&self, pos: BlockPos) -> Option<BlockState> {
        let chunk = ironleaf_world::chunk_position(pos);
        if self.origin_editor.contains_chunk(chunk) {
            return self.origin_editor.block(pos).ok();
        }
        if let Some(editor) = self.extra_editors.get(&chunk) {
            return editor.block(pos).ok();
        }
        self.coordinator.block_at(pos)
    }

    fn apply_editor_block(
        &mut self,
        pos: BlockPos,
        expected: BlockState,
        replacement: BlockState,
    ) -> bool {
        let chunk = ironleaf_world::chunk_position(pos);
        let cmd = BlockCommand {
            position: pos,
            expected,
            replacement,
        };
        if self.origin_editor.contains_chunk(chunk) {
            return matches!(
                self.origin_editor.apply(cmd),
                Ok(ev) if matches!(ev.outcome, BlockOutcome::Applied { .. })
            );
        }
        if let Some(editor) = self.extra_editors.get_mut(&chunk) {
            return matches!(
                editor.apply(cmd),
                Ok(ev) if matches!(ev.outcome, BlockOutcome::Applied { .. })
            );
        }
        true
    }

    fn build_chunk_light_update_frame(&self, chunk: ChunkPos) -> Option<Vec<u8>> {
        let editor = if self.origin_editor.contains_chunk(chunk) {
            &self.origin_editor
        } else {
            self.extra_editors.get(&chunk)?
        };
        let light = editor.chunk_light_or_compute(chunk, region_block_light_props)?;
        let pkt = ClientboundMultiplayer::LightUpdate {
            chunk_x: chunk.x,
            chunk_z: chunk.z,
            sky_y_mask: light.sky_y_mask(),
            block_y_mask: light.block_y_mask(),
            empty_sky_y_mask: light.empty_sky_y_mask(),
            empty_block_y_mask: light.empty_block_y_mask(),
            sky_updates: light.sky_arrays().iter().map(|a| a.to_vec()).collect(),
            block_updates: light.block_arrays().iter().map(|a| a.to_vec()).collect(),
        };
        encode_multiplayer_frame(&pkt).ok()
    }

    fn broadcast_block_and_light_update(
        &mut self,
        packed_position: i64,
        state_id: i32,
        chunk: ChunkPos,
    ) {
        if let Ok(update_frame) = encode_gameplay_frame(&ClientboundGameplay::BlockUpdate {
            packed_position,
            state_id,
        }) {
            for other in self.players.values_mut() {
                other.push_frame(update_frame.clone());
            }
        }
        if let Some(light_frame) = self.build_chunk_light_update_frame(chunk) {
            for other in self.players.values_mut() {
                if other.sent_chunks.contains(&chunk) {
                    other.push_frame(light_frame.clone());
                }
            }
        }
    }

    fn send_player_inventory_slot(&mut self, entity_id: i32, slot_idx: usize) {
        let Some(menu_slot) = player_slot_to_inventory_menu_slot(slot_idx) else {
            return;
        };
        let Some(uuid) = self.players.get(&entity_id).map(|p| p.uuid) else {
            return;
        };
        let item = self
            .coordinator
            .player(&uuid)
            .and_then(|cp| cp.slots.get(slot_idx).copied())
            .flatten();
        let slot_item = Self::stored_stack_to_slot_item(item);
        if let Some(player) = self.players.get_mut(&entity_id) {
            let state_id = player.bump_container_state_id();
            if let Ok(sf) = encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetSlot {
                container_id: 0,
                state_id,
                slot: menu_slot as i16,
                item: slot_item,
            }) {
                player.push_frame(sf);
            }
        }
    }

    fn give_player_item(&mut self, entity_id: i32, uuid: [u8; 16], item: ItemId) -> Option<usize> {
        let target_slot = {
            let cp = self.coordinator.player_mut(&uuid)?;
            let mut chosen = None;
            for (idx, slot) in cp.slots.iter_mut().take(36).enumerate() {
                if let Some(stack) = slot
                    && stack.wear.is_none()
                    && stack.item == item.0
                    && stack.count < 64
                {
                    stack.count += 1;
                    chosen = Some(idx);
                    break;
                }
            }
            if chosen.is_none() {
                for (idx, slot) in cp.slots.iter_mut().take(36).enumerate() {
                    if slot.is_none() {
                        *slot = Some(StoredStack {
                            item: item.0,
                            count: 1,
                            wear: None,
                        });
                        chosen = Some(idx);
                        break;
                    }
                }
            }
            chosen
        };
        if let Some(slot_idx) = target_slot {
            self.send_player_inventory_slot(entity_id, slot_idx);
        }
        target_slot
    }

    fn consume_held_item(&mut self, entity_id: i32, uuid: [u8; 16], selected_slot: u8) -> bool {
        let slot_idx = usize::from(selected_slot);
        let Some((changed, emptied)) = (|| {
            let cp = self.coordinator.player_mut(&uuid)?;
            let slot = cp.slots.get_mut(slot_idx)?;
            let Some(stack) = slot.as_mut() else {
                return Some((false, false));
            };
            if stack.count > 1 {
                stack.count -= 1;
                Some((true, false))
            } else {
                *slot = None;
                Some((true, true))
            }
        })() else {
            return false;
        };
        if changed {
            self.send_player_inventory_slot(entity_id, slot_idx);
        }
        emptied
    }

    fn ensure_structure_container_hydrated(&mut self, pos: BlockPos, state: BlockState) {
        if self.coordinator.container(pos).is_some() {
            return;
        }
        if state == CHEST {
            let chunk = ironleaf_world::chunk_position(pos);
            let slots = self
                .streamer
                .sample_chunk_surface_biome(chunk)
                .ok()
                .and_then(|biome| resolve_structure_chest_loot(self.world_seed, pos, biome))
                .map(|loot| {
                    loot.map(|slot| {
                        slot.map(|(item, count)| StoredStack {
                            item: item.0,
                            count: u32::from(count),
                            wear: None,
                        })
                    })
                });
            if let Some(seeded_slots) = slots {
                let _ = self.coordinator.place_seeded_chest(pos, seeded_slots);
            } else {
                let _ = self
                    .coordinator
                    .place_container(pos, StoredContainerKind::Chest);
            }
        } else if matches!(state, FURNACE | FURNACE_LIT) {
            let _ = self
                .coordinator
                .place_container(pos, StoredContainerKind::Furnace);
        }
    }

    fn handle_block_action(&mut self, entity_id: i32, action: PlayerAction) {
        let packed = packed_position::unpack(action.packed_position);
        let pos = BlockPos {
            x: packed.x,
            y: packed.y,
            z: packed.z,
        };
        // MC 26.3 ServerboundPlayerActionPacket.Action ordinals:
        // 0 = START_DESTROY_BLOCK, 1 = CHANGE_DESTROY_DIRECTION,
        // 2 = ABORT_DESTROY_BLOCK, 3 = STOP_DESTROY_BLOCK.
        if action.action != 0 && action.action != 3 {
            if let Some(player) = self.players.get_mut(&entity_id)
                && let Ok(ack) =
                    encode_gameplay_frame(&ClientboundGameplay::Acknowledgement(action.sequence))
            {
                player.push_frame(ack);
            }
            return;
        }
        let Some((uuid, ppos, dead, selected_slot)) = self
            .players
            .get(&entity_id)
            .map(|p| (p.uuid, p.position, p.dead, p.selected_slot))
        else {
            return;
        };
        let dx = (f64::from(pos.x) + 0.5) - ppos[0];
        let dy = (f64::from(pos.y) + 0.5) - (ppos[1] + 1.62);
        let dz = (f64::from(pos.z) + 0.5) - ppos[2];
        let current_state = self.current_block_at(pos);
        let replacement_state = if current_state.is_some_and(is_region_underwater_flora) {
            WATER
        } else {
            AIR
        };
        let replacement_wire = if current_state.is_some_and(is_region_underwater_flora) {
            WATER_WIRE_ID
        } else {
            0
        };
        if !dead
            && dx * dx + dy * dy + dz * dz <= 36.0
            && let Some(current) = current_state
            && is_region_breakable(current)
            && (action.action == 3 || is_instant_break_block(current))
            && self.apply_editor_block(pos, current, replacement_state)
        {
            if matches!(current, CHEST | FURNACE | FURNACE_LIT) {
                self.ensure_structure_container_hydrated(pos, current);
                self.close_all_viewers_at(pos);
                let _ = self.coordinator.break_container(pos);
            }
            self.pending_intents.push(PlayerTickIntent {
                player_uuid: uuid,
                move_to: None,
                grounded: None,
                rotation: None,
                selected_slot: None,
                action: Some(PlayerBlockAction::Break {
                    pos,
                    expected: current,
                }),
            });
            self.broadcast_block_and_light_update(
                action.packed_position,
                replacement_wire,
                ironleaf_world::chunk_position(pos),
            );
            let held_item = self
                .coordinator
                .player(&uuid)
                .and_then(|cp| cp.slots.get(usize::from(selected_slot)).copied())
                .flatten()
                .map(|stack| ItemId(stack.item));
            if let Some(drop_item) = region_harvest_drop(current, held_item, pos, self.world_tick) {
                let _ = self.give_player_item(entity_id, uuid, drop_item);
            }
        } else if action.action == 3
            && let Some(current) = current_state
            && let Some(wire_id) = multiplayer_wire_block_id(current)
            && let Ok(restore_frame) = encode_gameplay_frame(&ClientboundGameplay::BlockUpdate {
                packed_position: action.packed_position,
                state_id: wire_id,
            })
            && let Some(player) = self.players.get_mut(&entity_id)
        {
            player.push_frame(restore_frame);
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
        let (dx, dy, dz) = match use_on.face {
            0 => (0, -1, 0),
            1 => (0, 1, 0),
            2 => (0, 0, -1),
            3 => (0, 0, 1),
            4 => (-1, 0, 0),
            5 => (1, 0, 0),
            _ => return,
        };
        let Some((uuid, ppos, dead, selected_slot, placeable)) =
            self.players.get(&entity_id).map(|p| {
                (
                    p.uuid,
                    p.position,
                    p.dead,
                    p.selected_slot,
                    self.held_placeable_for(p),
                )
            })
        else {
            return;
        };
        let clicked_state = self.current_block_at(clicked);
        if !dead && use_on.hand == 0 {
            let cdx = (f64::from(clicked.x) + 0.5) - ppos[0];
            let cdy = (f64::from(clicked.y) + 0.5) - (ppos[1] + 1.62);
            let cdz = (f64::from(clicked.z) + 0.5) - ppos[2];
            let in_reach = cdx * cdx + cdy * cdy + cdz * cdz <= 36.0;
            if in_reach && clicked_state == Some(CRAFTING_TABLE) {
                self.open_container_screen(
                    entity_id,
                    clicked,
                    MENU_TYPE_CRAFTING,
                    "Crafting",
                    vec![None; 46],
                );
                if let Some(player) = self.players.get_mut(&entity_id)
                    && let Ok(ack) = encode_gameplay_frame(&ClientboundGameplay::Acknowledgement(
                        use_on.sequence,
                    ))
                {
                    player.push_frame(ack);
                }
                return;
            }
            if in_reach
                && let Some(clicked_block) = clicked_state
                && matches!(clicked_block, CHEST | FURNACE | FURNACE_LIT)
            {
                self.ensure_structure_container_hydrated(clicked, clicked_block);
                let p_slots = self.coordinator.player(&uuid).map(|p| p.slots);
                let opened = p_slots.and_then(|p_slots| {
                    let container = self.coordinator.open_container(uuid, clicked).ok()?;
                    Some(match container {
                        WorldContainer::Chest { slots } => (
                            MENU_TYPE_GENERIC_9X3,
                            "Chest",
                            Self::build_menu_items(slots, &p_slots),
                            None,
                        ),
                        WorldContainer::Furnace {
                            burn_time,
                            burn_duration,
                            cook_time,
                            slots,
                        } => (
                            MENU_TYPE_FURNACE,
                            "Furnace",
                            Self::build_menu_items(slots, &p_slots),
                            Some((*burn_time, *burn_duration, *cook_time)),
                        ),
                    })
                });
                if let Some((menu_type, title, items, furnace_data)) = opened {
                    self.open_container_screen(entity_id, clicked, menu_type, title, items);
                    if let Some((burn_time, burn_duration, cook_time)) = furnace_data
                        && let Some(player) = self.players.get_mut(&entity_id)
                        && let Some((cid, _)) = player.open_container
                    {
                        for (prop, val) in [
                            (0_i16, burn_time as i16),
                            (1, burn_duration as i16),
                            (2, cook_time as i16),
                            (3, FURNACE_COOK_TOTAL_TICKS as i16),
                        ] {
                            if let Ok(df) = encode_multiplayer_frame(
                                &ClientboundMultiplayer::ContainerSetData {
                                    container_id: cid,
                                    property: prop,
                                    value: val,
                                },
                            ) {
                                player.push_frame(df);
                            }
                        }
                    }
                    if let Some(player) = self.players.get_mut(&entity_id)
                        && let Ok(ack) = encode_gameplay_frame(
                            &ClientboundGameplay::Acknowledgement(use_on.sequence),
                        )
                    {
                        player.push_frame(ack);
                    }
                    return;
                }
            }
        }
        let replacing = clicked_state.is_some_and(is_region_replaceable);
        let default_target_pos = if replacing {
            clicked
        } else {
            BlockPos {
                x: clicked.x.saturating_add(dx),
                y: clicked.y.saturating_add(dy),
                z: clicked.z.saturating_add(dz),
            }
        };
        let mut placed = false;
        if !dead
            && use_on.hand == 0
            && let Some((base_state, base_wire_id)) = placeable
        {
            let is_torch = base_state == TORCH;
            let torch_oriented = if is_torch {
                if replacing {
                    Some((TORCH, TORCH_WIRE_ID))
                } else {
                    match use_on.face {
                        1 => Some((TORCH, TORCH_WIRE_ID)),
                        2 => Some((WALL_TORCH_NORTH, WALL_TORCH_NORTH_WIRE_ID)),
                        3 => Some((WALL_TORCH_SOUTH, WALL_TORCH_SOUTH_WIRE_ID)),
                        4 => Some((WALL_TORCH_WEST, WALL_TORCH_WEST_WIRE_ID)),
                        5 => Some((WALL_TORCH_EAST, WALL_TORCH_EAST_WIRE_ID)),
                        _ => None,
                    }
                }
            } else {
                Some((base_state, base_wire_id))
            };
            if let Some((place_state, wire_state_id)) = torch_oriented {
                let target_pos = default_target_pos;
                let dist_x = (f64::from(target_pos.x) + 0.5) - ppos[0];
                let dist_y = (f64::from(target_pos.y) + 0.5) - (ppos[1] + 1.62);
                let dist_z = (f64::from(target_pos.z) + 0.5) - ppos[2];
                let collides = !is_torch && block_overlaps_player(target_pos, ppos);
                if !collides
                    && dist_x * dist_x + dist_y * dist_y + dist_z * dist_z <= 36.0
                    && let Some(expected) = self.current_block_at(target_pos)
                    && (expected == AIR || is_region_replaceable(expected))
                    && let Ok(packed_target) =
                        packed_position::pack(target_pos.x, target_pos.y, target_pos.z)
                    && self.apply_editor_block(target_pos, expected, place_state)
                {
                    if place_state == CHEST {
                        let _ = self
                            .coordinator
                            .place_container(target_pos, StoredContainerKind::Chest);
                    } else if place_state == FURNACE {
                        let _ = self
                            .coordinator
                            .place_container(target_pos, StoredContainerKind::Furnace);
                    }
                    self.pending_intents.push(PlayerTickIntent {
                        player_uuid: uuid,
                        move_to: None,
                        grounded: None,
                        rotation: None,
                        selected_slot: None,
                        action: Some(PlayerBlockAction::Place {
                            pos: target_pos,
                            expected,
                            state: place_state,
                        }),
                    });
                    self.broadcast_block_and_light_update(
                        packed_target,
                        wire_state_id,
                        ironleaf_world::chunk_position(target_pos),
                    );
                    let emptied = self.consume_held_item(entity_id, uuid, selected_slot);
                    if emptied
                        && let Some(p) = self.players.get(&entity_id)
                        && let Ok(equip_frame) =
                            encode_multiplayer_frame(&self.equipment_packet_for(p))
                    {
                        for (&other_id, other) in &mut self.players {
                            if other_id != entity_id {
                                other.push_frame(equip_frame.clone());
                            }
                        }
                    }
                    placed = true;
                }
            }
        }
        if !placed && use_on.hand == 0 {
            self.send_player_inventory_slot(entity_id, usize::from(selected_slot));
            if let Some(current_target) = self.current_block_at(default_target_pos)
                && let Some(wire_id) = multiplayer_wire_block_id(current_target)
                && let Ok(packed_target) = packed_position::pack(
                    default_target_pos.x,
                    default_target_pos.y,
                    default_target_pos.z,
                )
                && let Ok(restore_frame) =
                    encode_gameplay_frame(&ClientboundGameplay::BlockUpdate {
                        packed_position: packed_target,
                        state_id: wire_id,
                    })
                && let Some(player) = self.players.get_mut(&entity_id)
            {
                player.push_frame(restore_frame);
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
        let Ok(frame) = encode_multiplayer_frame(&ClientboundMultiplayer::SwingAnimation {
            entity_id,
            hand: Hand::Main,
            animation: SwingAnimationKind::Whack,
            duration: 6,
        }) else {
            return;
        };
        for (&other_id, other) in &mut self.players {
            if other_id != entity_id {
                other.push_frame(frame.clone());
            }
        }
    }

    fn handle_pvp_attack(&mut self, attacker_id: i32, target_id: i32) {
        let Some((attacker_uuid, attacker_slot, attacker_pos)) = self
            .players
            .get(&attacker_id)
            .map(|a| (a.uuid, a.selected_slot, a.position))
        else {
            return;
        };
        let held_item = self
            .coordinator
            .player(&attacker_uuid)
            .and_then(|cp| cp.slots.get(usize::from(attacker_slot)).copied())
            .flatten()
            .map(|s| ItemId(s.item));
        let damage = region_melee_attack_damage(held_item);
        if target_id >= MOB_ENTITY_ID_BASE || self.coordinator.mob(target_id).is_some() {
            let attacker_yaw = self.coordinator.mob(target_id).map_or(0.0, |mob| {
                let dx = attacker_pos[0] - mob.position[0];
                let dz = attacker_pos[2] - mob.position[2];
                (dz.atan2(dx).to_degrees() as f32) - 90.0
            });
            if let Ok(outcome) =
                self.coordinator
                    .apply_player_attack_mob(attacker_uuid, target_id, Some(damage))
            {
                self.broadcast_mob_hurt(
                    outcome.entity_id,
                    Some(attacker_id),
                    attacker_yaw,
                    Some(attacker_pos),
                    "minecraft:player_attack",
                );
                if outcome.died {
                    self.broadcast_mob_remove(vec![outcome.entity_id]);
                }
            }
            return;
        }
        if let Ok(event) =
            self.coordinator
                .apply_pvp_attack_with_damage(attacker_uuid, target_id, Some(damage))
        {
            self.emit_combat_event(event);
        }
    }

    fn push_frame_to_all(&mut self, frame: Vec<u8>) {
        for player in self.players.values_mut() {
            player.push_frame(frame.clone());
        }
    }

    /// Leave headroom in `outbound` for vitals, combat, chunk, and lifecycle packets
    /// so high-frequency mob movement frames never starve critical updates.
    fn push_best_effort_frame_to_all(&mut self, frame: Vec<u8>) {
        let cap = MAX_OUTBOUND_QUEUE_FRAMES / 2;
        for player in self.players.values_mut() {
            if player.outbound.len() < cap {
                player.push_frame(frame.clone());
            }
        }
    }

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

    /// Broadcast a mob spawn (`AddEntity`) frame to all connected players.
    pub(crate) fn broadcast_mob_spawn(&mut self, spec: &MobSpawnSpec) {
        if let Some(frame) = Self::mob_spawn_frame(spec) {
            self.push_frame_to_all(frame);
        }
    }

    /// Broadcast a mob position + head rotation update (`EntityPositionSync` + `RotateHead`).
    pub(crate) fn broadcast_mob_move(
        &mut self,
        entity_id: i32,
        position: [f64; 3],
        yaw: f32,
        pitch: f32,
        head_yaw: f32,
        grounded: bool,
    ) {
        if let Ok(pos_frame) =
            encode_multiplayer_frame(&ClientboundMultiplayer::EntityPositionSync {
                entity_id,
                position,
                yaw,
                pitch,
                on_ground: grounded,
            })
        {
            self.push_best_effort_frame_to_all(pos_frame);
        }
        if let Ok(head_frame) = encode_multiplayer_frame(&ClientboundMultiplayer::RotateHead {
            entity_id,
            head_yaw,
        }) {
            self.push_best_effort_frame_to_all(head_frame);
        }
    }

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

    /// Broadcast mob despawn/death removal (`RemoveEntities`) to all connected players.
    pub(crate) fn broadcast_mob_remove(&mut self, entity_ids: Vec<i32>) {
        if entity_ids.is_empty() {
            return;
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

        if died {
            self.pending_intents
                .retain(|intent| intent.player_uuid != victim_uuid);
            if let Some(target) = self.players.get_mut(&target_id)
                && let Some((cid, _)) = target.open_container.take()
                && let Ok(cf) = encode_multiplayer_frame(&ClientboundMultiplayer::ContainerClose {
                    container_id: cid,
                })
            {
                target.push_frame(cf);
            }
        }

        let attacker_info = attacker_uuid
            .and_then(|au| self.uuid_to_entity.get(&au).copied())
            .and_then(|aid| {
                self.players
                    .get(&aid)
                    .map(|a| (aid, a.position, a.name.clone()))
            });

        let (food, saturation) = if died {
            (0, 0.0)
        } else {
            self.coordinator
                .player(&victim_uuid)
                .map_or((20, 5.0), |p| (p.food, p.saturation))
        };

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
            for player in self.players.values_mut() {
                player.push_frame(hurt_frame.clone());
                player.push_frame(dmg_frame.clone());
            }
        }
        if died {
            let death_text = match (source, attacker_info) {
                (DamageKind::Melee, Some((_, _, attacker_name))) => {
                    format!("{victim_name} was slain by {attacker_name}")
                }
                (DamageKind::Fall, _) => format!("{victim_name} fell from a high place"),
                _ => format!("{victim_name} died"),
            };
            if let Ok(death_chat) = encode_system_chat_frame(death_text) {
                for player in self.players.values_mut() {
                    player.push_frame(death_chat.clone());
                }
            }
        }
    }

    pub(crate) fn stored_stack_to_slot_item(stack: Option<StoredStack>) -> Option<SlotItemStack> {
        let stack = stack?;
        let item_id = ItemId(stack.item);
        let wire_id = multiplayer_wire_item_id(item_id)?;
        let count = i32::try_from(stack.count).ok()?;
        let damage = stack.wear.and_then(|w| i32::try_from(w.damage).ok());
        Some(SlotItemStack {
            item_id: wire_id,
            count,
            damage,
        })
    }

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
        player.open_container = Some((container_id, pos));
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
                carried: Self::stored_stack_to_slot_item(None),
            })
        {
            player.push_frame(content_frame);
        }
    }

    fn build_menu_items(
        container_slots: &[Option<StoredStack>],
        player_slots: &[Option<StoredStack>],
    ) -> Vec<Option<SlotItemStack>> {
        let mut items = Vec::with_capacity(container_slots.len() + 36);
        for &slot in container_slots {
            items.push(Self::stored_stack_to_slot_item(slot));
        }
        for &slot in &player_slots[9..36] {
            items.push(Self::stored_stack_to_slot_item(slot));
        }
        for &slot in &player_slots[0..9] {
            items.push(Self::stored_stack_to_slot_item(slot));
        }
        items
    }

    fn close_all_viewers_at(&mut self, pos: BlockPos) {
        for player in self.players.values_mut() {
            if let Some((cid, open_pos)) = player.open_container
                && open_pos == pos
            {
                player.open_container = None;
                if let Ok(frame) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::ContainerClose {
                        container_id: cid,
                    })
                {
                    player.push_frame(frame);
                }
            }
        }
    }

    pub(crate) fn close_player_container(&mut self, entity_id: i32, container_id: i32) {
        let Some(uuid) = self.players.get(&entity_id).map(|p| p.uuid) else {
            return;
        };
        if let Some(player) = self.players.get_mut(&entity_id)
            && player
                .open_container
                .is_some_and(|(active_id, _)| active_id == container_id)
        {
            player.open_container = None;
            let _ = self.coordinator.close_container(uuid);
        }
    }

    fn handle_use_item(&mut self, entity_id: i32, hand: Hand, sequence: i32) {
        let Some((uuid, selected_slot, dead)) = self
            .players
            .get(&entity_id)
            .map(|p| (p.uuid, p.selected_slot, p.dead))
        else {
            return;
        };
        if !dead
            && hand == Hand::Main
            && let Some(held) = self
                .coordinator
                .player(&uuid)
                .and_then(|cp| cp.slots.get(usize::from(selected_slot)).copied())
                .flatten()
            && region_food_nutrition(ItemId(held.item)).is_some()
            && let Ok(event) = self.coordinator.eat_held_food(uuid)
        {
            let updated_stack = self
                .coordinator
                .player(&uuid)
                .and_then(|cp| cp.slots.get(usize::from(selected_slot)).copied())
                .flatten();
            if let Some(player) = self.players.get_mut(&entity_id) {
                player.health = event.health;
                player.last_food = event.food;
                player.last_saturation = event.saturation;
                let state_id = player.bump_container_state_id();
                if let Ok(hf) = encode_multiplayer_frame(&ClientboundMultiplayer::SetHealth {
                    health: event.health,
                    food: event.food,
                    saturation: event.saturation,
                }) {
                    player.push_frame(hf);
                }
                if let Ok(sf) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetSlot {
                        container_id: 0,
                        state_id,
                        slot: (HOTBAR_START + usize::from(selected_slot)) as i16,
                        item: Self::stored_stack_to_slot_item(updated_stack),
                    })
                {
                    player.push_frame(sf);
                }
            }
            if updated_stack.is_none()
                && let Some(p) = self.players.get(&entity_id)
                && let Ok(equip_frame) = encode_multiplayer_frame(&self.equipment_packet_for(p))
            {
                for (&other_id, other) in &mut self.players {
                    if other_id != entity_id {
                        other.push_frame(equip_frame.clone());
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

    fn handle_container_click(
        &mut self,
        entity_id: i32,
        container_id: i32,
        _state_id: i32,
        slot_num: i16,
        button_num: i8,
        mode: ContainerClickMode,
    ) {
        let Some((uuid, open_pos)) = self.players.get(&entity_id).and_then(|p| {
            p.open_container
                .filter(|(active_id, _)| *active_id == container_id)
                .map(|(_, pos)| (p.uuid, pos))
        }) else {
            if let Some(player) = self.players.get_mut(&entity_id)
                && let Ok(close_frame) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::ContainerClose {
                        container_id,
                    })
            {
                player.push_frame(close_frame);
            }
            return;
        };

        let Some(mode_u8) = (match mode {
            ContainerClickMode::Pickup => Some(0_u8),
            ContainerClickMode::QuickMove => Some(1_u8),
            _ => None,
        }) else {
            if let Some(player) = self.players.get_mut(&entity_id) {
                let next_state_id = player.bump_container_state_id();
                if let Ok(slot_frame) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetSlot {
                        container_id: -1,
                        state_id: next_state_id,
                        slot: -1,
                        item: Self::stored_stack_to_slot_item(None),
                    })
                {
                    player.push_frame(slot_frame);
                }
            }
            return;
        };

        if self.coordinator.container(open_pos).is_none() {
            if let Some(player) = self.players.get_mut(&entity_id) {
                let next_state_id = player.bump_container_state_id();
                if let Ok(slot_frame) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetSlot {
                        container_id: -1,
                        state_id: next_state_id,
                        slot: -1,
                        item: Self::stored_stack_to_slot_item(None),
                    })
                {
                    player.push_frame(slot_frame);
                }
            }
            return;
        }

        let (Ok(slot_idx), Ok(button_u8)) = (usize::try_from(slot_num), u8::try_from(button_num))
        else {
            return;
        };

        let Ok(outcome) = self
            .coordinator
            .click_container_slot(uuid, open_pos, slot_idx, mode_u8, button_u8, 64)
        else {
            if let Some(player) = self.players.get_mut(&entity_id) {
                let next_state_id = player.bump_container_state_id();
                let cursor = self.coordinator.player(&uuid).and_then(|p| p.cursor);
                if let Ok(slot_frame) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetSlot {
                        container_id: -1,
                        state_id: next_state_id,
                        slot: -1,
                        item: Self::stored_stack_to_slot_item(cursor),
                    })
                {
                    player.push_frame(slot_frame);
                }
            }
            return;
        };

        for viewer_uuid in &outcome.viewers {
            let Some(&viewer_eid) = self.uuid_to_entity.get(viewer_uuid) else {
                continue;
            };
            let Some(viewer) = self.players.get_mut(&viewer_eid) else {
                continue;
            };
            let Some((vcid, vpos)) = viewer.open_container else {
                continue;
            };
            if vpos != outcome.position {
                continue;
            }
            for change in &outcome.container_changes {
                let vstate = viewer.bump_container_state_id();
                if let Ok(sf) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetSlot {
                        container_id: vcid,
                        state_id: vstate,
                        slot: change.menu_slot as i16,
                        item: Self::stored_stack_to_slot_item(change.stack),
                    })
                {
                    viewer.push_frame(sf);
                }
            }
        }

        let mut hotbar_changed = false;
        if let Some(player) = self.players.get_mut(&entity_id) {
            for pchange in &outcome.player_slot_changes {
                if pchange.player_slot == usize::from(player.selected_slot) {
                    hotbar_changed = true;
                }
                let state_id = player.bump_container_state_id();
                if let Ok(sf) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetSlot {
                        container_id,
                        state_id,
                        slot: pchange.menu_slot as i16,
                        item: Self::stored_stack_to_slot_item(pchange.stack),
                    })
                {
                    player.push_frame(sf);
                }
            }
            let state_id = player.bump_container_state_id();
            if let Ok(cf) = encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetSlot {
                container_id: -1,
                state_id,
                slot: -1,
                item: Self::stored_stack_to_slot_item(outcome.cursor),
            }) {
                player.push_frame(cf);
            }
        }
        if hotbar_changed
            && let Some(p) = self.players.get(&entity_id)
            && let Ok(equip_frame) = encode_multiplayer_frame(&self.equipment_packet_for(p))
        {
            for (&other_id, other) in &mut self.players {
                if other_id != entity_id {
                    other.push_frame(equip_frame.clone());
                }
            }
        }
    }

    fn handle_respawn(&mut self, entity_id: i32) {
        let Ok(dimension) = self
            .profile
            .id("minecraft:dimension_type", "minecraft:overworld")
        else {
            return;
        };
        let Some((uuid, selected_slot, prev_teleport_id, container_state_id)) =
            self.players.get(&entity_id).map(|p| {
                (
                    p.uuid,
                    p.selected_slot,
                    p.pending_teleport_id,
                    p.container_state_id,
                )
            })
        else {
            return;
        };
        if let Some(player) = self.players.get_mut(&entity_id) {
            player.open_container = None;
        }
        let Ok(respawned) = self.coordinator.respawn_player(uuid) else {
            return;
        };
        let (health, food, saturation) = (respawned.health, respawned.food, respawned.saturation);
        self.pending_intents
            .retain(|intent| intent.player_uuid != uuid);

        let spawn_pos = self.spawn_pos;
        let center_chunk = ChunkPos {
            x: (spawn_pos[0].floor() as i32).div_euclid(16),
            z: (spawn_pos[2].floor() as i32).div_euclid(16),
        };
        let teleport_id = prev_teleport_id.map_or(2, |t| t.saturating_add(1));

        let spawn_block = BlockPos {
            x: spawn_pos[0].floor() as i32,
            y: spawn_pos[1].floor() as i32,
            z: spawn_pos[2].floor() as i32,
        };
        let Ok(packed_spawn) = packed_position::pack(spawn_block.x, spawn_block.y, spawn_block.z)
        else {
            return;
        };
        let Ok(CandidateLevel {
            difficulty,
            default_spawn,
            ..
        }) = encode_candidate_level_with_mode(
            &self.profile,
            center_chunk.x,
            center_chunk.z,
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
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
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
        for dx in -1..=1 {
            for dz in -1..=1 {
                inner_chunks.push(ChunkPos {
                    x: center_chunk.x + dx,
                    z: center_chunk.z + dz,
                });
            }
        }
        sort_chunks_by_distance(&mut inner_chunks, center_chunk);
        let mut inner_chunk_frames = Vec::with_capacity(inner_chunks.len());
        for &chunk_pos in &inner_chunks {
            let Ok(chunk_frame) = self.stage_chunk_frame(chunk_pos) else {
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
        sort_chunks_by_distance(&mut outer, center_chunk);

        let mut entity_respawn_frames = Vec::new();
        for (&other_id, other) in &self.players {
            if other_id == entity_id {
                continue;
            }
            if let Ok(add) = encode_multiplayer_frame(&other.add_entity_packet()) {
                entity_respawn_frames.push(add);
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
        for mob in self.coordinator.mobs_snapshot() {
            let spec = MobSpawnSpec {
                entity_id: mob.entity_id,
                uuid: mob.uuid,
                entity_type: mob_entity_type_id(mob.kind),
                position: mob.position,
                velocity: mob.velocity,
                yaw: mob.yaw,
                pitch: mob.pitch,
                head_yaw: mob.head_yaw,
            };
            if let Some(frame) = Self::mob_spawn_frame(&spec) {
                entity_respawn_frames.push(frame);
            }
        }

        let mut frames =
            Vec::with_capacity(24 + inner_chunk_frames.len() + entity_respawn_frames.len());
        let respawn = ClientboundMultiplayer::Respawn(RespawnInfo::overworld_from_spawn(
            CommonSpawnInfo {
                dimension_type: dimension.wire_id(),
                dimension_key: "minecraft:overworld",
                seed: self.world_seed,
                current_mode: 0,
                previous_mode: None,
                debug: false,
                flat: false,
                last_death: None,
                portal_cooldown: 0,
                sea_level: 63,
            },
            0,
        ));
        if let Ok(frame) = encode_multiplayer_frame(&respawn) {
            frames.push(frame);
        }
        if let Ok(f) = encode_play_frame(0x0a, difficulty.as_bytes()) {
            frames.push(f);
        }
        if let Ok(f) = encode_play_frame(0x41, state.abilities.as_bytes()) {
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
        if let Ok(f) = encode_play_frame(0x0b, &[inner_chunks.len() as u8]) {
            frames.push(f);
        }
        if let Ok(health_frame) = encode_multiplayer_frame(&ClientboundMultiplayer::SetHealth {
            health,
            food,
            saturation,
        }) {
            frames.push(health_frame);
        }
        if let Ok(air_frame) = encode_player_air_supply_frame(entity_id, 300) {
            frames.push(air_frame);
        }
        frames.extend(entity_respawn_frames);

        let Some(player) = self.players.get_mut(&entity_id) else {
            return;
        };
        player.dead = false;
        player.health = health;
        player.last_food = food;
        player.last_saturation = saturation;
        player.last_air_ticks = 300;
        player.grounded = true;
        player.position = spawn_pos;
        player.last_broadcast_pos = spawn_pos;
        player.yaw = 0.0;
        player.pitch = 0.0;
        player.dirty_motion = true;
        player.pending_teleport_id = Some(teleport_id);
        player.center_chunk = center_chunk;
        player.sent_chunks.clear();
        player.sent_chunks.extend(inner_chunks);
        player.pending_chunks.clear();
        player.pending_chunks.extend(outer);
        player.waiting_chunk_batch_ack = true;
        for frame in frames {
            player.push_frame(frame);
        }

        self.pending_intents.push(PlayerTickIntent {
            player_uuid: uuid,
            move_to: Some(spawn_pos),
            grounded: Some(true),
            rotation: Some([0.0, 0.0]),
            selected_slot: None,
            action: None,
        });
    }

    fn handle_chat(&mut self, entity_id: i32, message: &str) {
        let Some(sender_name) = self.players.get(&entity_id).map(|p| p.name.clone()) else {
            return;
        };
        let sanitized: String = message
            .chars()
            .filter(|c| !c.is_control())
            .take(256)
            .collect();
        if sanitized.is_empty() {
            return;
        }
        if let Ok(frame) = encode_system_chat_frame(format!("<{sender_name}> {sanitized}")) {
            for player in self.players.values_mut() {
                player.push_frame(frame.clone());
            }
        }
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

    fn handle_command(&mut self, entity_id: i32, raw_command: &str) {
        let Some(uuid) = self.players.get(&entity_id).map(|p| p.uuid) else {
            return;
        };
        let prev_day_time = self.coordinator.day_time();
        let prev_frozen = self.coordinator.daylight_frozen();
        match self.coordinator.handle_command(uuid, raw_command) {
            Ok(reply) => {
                if let Ok(frame) = encode_system_chat_frame(reply)
                    && let Some(player) = self.players.get_mut(&entity_id)
                {
                    player.push_frame(frame);
                }
                let next_day_time = self.coordinator.day_time();
                let next_frozen = self.coordinator.daylight_frozen();
                if (next_day_time != prev_day_time || next_frozen != prev_frozen)
                    && let Ok(time_frame) = self.encode_set_time_frame()
                {
                    for player in self.players.values_mut() {
                        player.push_frame(time_frame.clone());
                    }
                }
            }
            Err(_) => {
                if let Ok(frame) = encode_system_chat_frame(
                    "Supported commands: /list, /time [query|set|add|freeze|resume]",
                ) && let Some(player) = self.players.get_mut(&entity_id)
                {
                    player.push_frame(frame);
                }
            }
        }
    }

    fn handle_mob_tick_events(&mut self, events: &[MobTickEvent]) {
        let mut removed_ids = Vec::new();
        for ev in events {
            match ev {
                MobTickEvent::Spawned {
                    entity_id,
                    uuid,
                    kind,
                    position,
                    yaw,
                    pitch,
                    head_yaw,
                    ..
                } => {
                    self.broadcast_mob_spawn(&MobSpawnSpec {
                        entity_id: *entity_id,
                        uuid: *uuid,
                        entity_type: mob_entity_type_id(*kind),
                        position: *position,
                        velocity: [0.0; 3],
                        yaw: *yaw,
                        pitch: *pitch,
                        head_yaw: *head_yaw,
                    });
                }
                MobTickEvent::Moved {
                    entity_id,
                    position,
                    yaw,
                    pitch,
                    head_yaw,
                    grounded,
                } => {
                    self.broadcast_mob_move(
                        *entity_id, *position, *yaw, *pitch, *head_yaw, *grounded,
                    );
                }
                MobTickEvent::Damaged {
                    entity_id,
                    attacker_uuid,
                    on_fire,
                    ..
                } => {
                    let attacker_id =
                        attacker_uuid.and_then(|u| self.uuid_to_entity.get(&u).copied());
                    let source_pos =
                        attacker_id.and_then(|aid| self.players.get(&aid).map(|p| p.position));
                    let damage_type = if *on_fire {
                        "minecraft:on_fire"
                    } else {
                        "minecraft:generic"
                    };
                    self.broadcast_mob_hurt(*entity_id, attacker_id, 0.0, source_pos, damage_type);
                }
                MobTickEvent::Died { entity_id, .. } | MobTickEvent::Despawned { entity_id } => {
                    removed_ids.push(*entity_id);
                }
                MobTickEvent::PlayerAttacked { .. } => {
                    self.emit_mob_player_attack(ev);
                }
            }
        }
        self.broadcast_mob_remove(removed_ids);
    }

    fn emit_mob_player_attack(&mut self, event: &MobTickEvent) {
        let MobTickEvent::PlayerAttacked {
            mob_entity_id,
            mob_kind,
            victim_uuid,
            victim_entity_id,
            remaining_health,
            knockback,
            died,
            ..
        } = *event
        else {
            return;
        };
        if died {
            self.pending_intents
                .retain(|intent| intent.player_uuid != victim_uuid);
            if let Some(target) = self.players.get_mut(&victim_entity_id)
                && let Some((cid, _)) = target.open_container.take()
                && let Ok(cf) = encode_multiplayer_frame(&ClientboundMultiplayer::ContainerClose {
                    container_id: cid,
                })
            {
                target.push_frame(cf);
            }
        }
        let mob_pos = self.coordinator.mob(mob_entity_id).map(|m| m.position);
        let (food, saturation) = if died {
            (0, 0.0)
        } else {
            self.coordinator
                .player(&victim_uuid)
                .map_or((20, 5.0), |p| (p.food, p.saturation))
        };
        let Some((victim_name, attacker_yaw)) = (|| {
            let target = self.players.get_mut(&victim_entity_id)?;
            target.health = remaining_health;
            target.dead = died;
            if died {
                target.dirty_motion = false;
            }
            let yaw = if let Some(mpos) = mob_pos {
                let dx = mpos[0] - target.position[0];
                let dz = mpos[2] - target.position[2];
                (dz.atan2(dx).to_degrees() as f32) - 90.0
            } else {
                0.0
            };
            if let Ok(hf) = encode_multiplayer_frame(&ClientboundMultiplayer::SetHealth {
                health: remaining_health,
                food,
                saturation,
            }) {
                target.last_food = food;
                target.last_saturation = saturation;
                target.push_frame(hf);
            }
            if !died
                && knockback.iter().any(|v| v.abs() > 1e-4)
                && let Ok(kb) = encode_multiplayer_frame(&ClientboundMultiplayer::SetEntityMotion {
                    entity_id: victim_entity_id,
                    velocity: knockback,
                })
            {
                target.push_frame(kb);
            }
            Some((target.name.clone(), yaw))
        })() else {
            return;
        };
        let source_type_id = self.damage_type_wire_id("minecraft:generic", 15);
        if let (Ok(hurt_frame), Ok(dmg_frame)) = (
            encode_multiplayer_frame(&ClientboundMultiplayer::HurtAnimation {
                entity_id: victim_entity_id,
                yaw: attacker_yaw,
            }),
            encode_multiplayer_frame(&ClientboundMultiplayer::DamageEvent {
                entity_id: victim_entity_id,
                source_type_id,
                source_cause_id: Some(mob_entity_id),
                source_direct_id: Some(mob_entity_id),
                source_position: mob_pos,
            }),
        ) {
            self.push_frame_to_all(hurt_frame);
            self.push_frame_to_all(dmg_frame);
        }
        if died
            && let Ok(death_chat) = encode_system_chat_frame(format!(
                "{victim_name} was slain by {}",
                mob_kind_label(mob_kind)
            ))
        {
            self.push_frame_to_all(death_chat);
        }
    }

    pub(crate) fn step_world_tick(&mut self) -> Result<MultiplayerTickReport, String> {
        self.world_tick = self.world_tick.saturating_add(1);
        let raw_intents = std::mem::take(&mut self.pending_intents);
        let intents = self.filter_valid_tick_intents(raw_intents);
        let report = self
            .coordinator
            .step_tick_with_vitals(&intents, &[])
            .map_err(|e| format!("{e:?}"))?;

        for event in report.combat_events.iter().cloned() {
            self.emit_combat_event(event);
        }
        self.handle_mob_tick_events(&report.mob_events);
        for ev in &report.container_events {
            if let Some(lit) = ev.lit_changed {
                let (expected, replacement, wire_id) = if lit {
                    (FURNACE, FURNACE_LIT, FURNACE_LIT_WIRE_ID)
                } else {
                    (FURNACE_LIT, FURNACE, FURNACE_WIRE_ID)
                };
                if self.apply_editor_block(ev.position, expected, replacement)
                    && let Ok(packed_pos) =
                        packed_position::pack(ev.position.x, ev.position.y, ev.position.z)
                {
                    self.broadcast_block_and_light_update(
                        packed_pos,
                        wire_id,
                        ironleaf_world::chunk_position(ev.position),
                    );
                }
            }
            for player in self.players.values_mut() {
                let Some((cid, open_pos)) = player.open_container else {
                    continue;
                };
                if open_pos != ev.position {
                    continue;
                }
                for (prop, val) in [
                    (0_i16, ev.burn_time as i16),
                    (1, ev.burn_duration as i16),
                    (2, ev.cook_time as i16),
                    (3, ev.cook_total as i16),
                ] {
                    if let Ok(df) =
                        encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetData {
                            container_id: cid,
                            property: prop,
                            value: val,
                        })
                    {
                        player.push_frame(df);
                    }
                }
                for &(slot_idx, stack) in &ev.slots_changed {
                    let state_id = player.bump_container_state_id();
                    if let Ok(sf) =
                        encode_multiplayer_frame(&ClientboundMultiplayer::ContainerSetSlot {
                            container_id: cid,
                            state_id,
                            slot: slot_idx as i16,
                            item: Self::stored_stack_to_slot_item(stack),
                        })
                    {
                        player.push_frame(sf);
                    }
                }
            }
        }
        for ev in &report.vitals_events {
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
            }
            if matches!(ev.cause, VitalsCause::Drowning | VitalsCause::Starvation) {
                let source_type_id = match ev.cause {
                    VitalsCause::Drowning => self.damage_type_wire_id("minecraft:drown", 9),
                    VitalsCause::Starvation => self.damage_type_wire_id("minecraft:starve", 10),
                    _ => self.damage_type_wire_id("minecraft:generic", 15),
                };
                if let (Ok(hurt_frame), Ok(dmg_frame)) = (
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
                ) {
                    for player in self.players.values_mut() {
                        player.push_frame(hurt_frame.clone());
                        player.push_frame(dmg_frame.clone());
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
                if let Ok(death_chat) = encode_system_chat_frame(msg) {
                    for player in self.players.values_mut() {
                        player.push_frame(death_chat.clone());
                    }
                }
            }
        }

        // Broadcast dirty player movements/rotations to other connected players.
        let mut updates: Vec<(i32, Vec<Vec<u8>>)> = Vec::new();
        for player in self.players.values_mut() {
            if !player.dirty_motion || player.dead {
                player.dirty_motion = false;
                continue;
            }
            player.dirty_motion = false;
            let dx = player.position[0] - player.last_broadcast_pos[0];
            let dy = player.position[1] - player.last_broadcast_pos[1];
            let dz = player.position[2] - player.last_broadcast_pos[2];
            let mut frames = Vec::with_capacity(2);
            let pushed = if let (Some(qx), Some(qy), Some(qz)) = (
                encode_delta_coordinate(dx),
                encode_delta_coordinate(dy),
                encode_delta_coordinate(dz),
            ) {
                if let Ok(f) = encode_multiplayer_frame(&ClientboundMultiplayer::MoveEntityPosRot {
                    entity_id: player.entity_id,
                    delta: [qx, qy, qz],
                    yaw: player.yaw,
                    pitch: player.pitch,
                    on_ground: player.grounded,
                }) {
                    frames.push(f);
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if !pushed
                && let Ok(f) =
                    encode_multiplayer_frame(&ClientboundMultiplayer::EntityPositionSync {
                        entity_id: player.entity_id,
                        position: player.position,
                        yaw: player.yaw,
                        pitch: player.pitch,
                        on_ground: player.grounded,
                    })
            {
                frames.push(f);
            }
            if let Ok(head) = encode_multiplayer_frame(&ClientboundMultiplayer::RotateHead {
                entity_id: player.entity_id,
                head_yaw: player.yaw,
            }) {
                frames.push(head);
            }
            player.last_broadcast_pos = player.position;
            updates.push((player.entity_id, frames));
        }
        for (source_id, frames) in updates {
            for (&other_id, other) in &mut self.players {
                if other_id != source_id {
                    for frame in &frames {
                        other.push_frame(frame.clone());
                    }
                }
            }
        }

        // Broadcast SetTime every 20 ticks (1s) and KeepAlive every 200 ticks (10s).
        if self.world_tick % TIME_SYNC_INTERVAL_TICKS == 0
            && let Ok(time_frame) = self.encode_set_time_frame()
        {
            for player in self.players.values_mut() {
                player.push_frame(time_frame.clone());
            }
        }
        if self.world_tick % KEEPALIVE_INTERVAL_TICKS == 0 {
            let ka_id = self.world_tick as i64;
            if let Ok(ka_frame) = encode_play_frame(0x2d, &ka_id.to_be_bytes()) {
                for player in self.players.values_mut() {
                    player.last_keepalive_id = Some(ka_id);
                    player.push_frame(ka_frame.clone());
                }
            }
        }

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
}

fn is_dry_land_spawn_floor(state: BlockState) -> bool {
    state == GRASS
        || state == SAND
        || state == RED_SAND
        || state == PODZOL
        || state == COARSE_DIRT
        || state == SNOW_BLOCK
        || state == MUD
        || state == STONE
        || state == GRAVEL
}

fn find_surface_spawn(editor: &ChunkEditor) -> Option<BlockPos> {
    for z in 1..15 {
        for y in (-63..318).rev() {
            if [15, 16].into_iter().all(|x| {
                editor.block(BlockPos { x, y: y - 1, z }) == Ok(GRASS)
                    && editor.block(BlockPos { x, y, z }) == Ok(AIR)
                    && editor.block(BlockPos { x, y: y + 1, z }) == Ok(AIR)
            }) {
                return Some(BlockPos { x: 15, y, z });
            }
        }
    }
    None
}

fn find_dry_land_spawn_in_snapshot(snap: &ironleaf_world::ChunkSnapshot) -> Option<BlockPos> {
    let mut column_top: [Option<(i32, BlockState)>; 256] = [None; 256];
    for &(cell, state) in &snap.entries {
        if state == AIR || state == SNOW_LAYER || is_region_passable(state) {
            continue;
        }
        let idx = usize::from(cell.z) * 16 + usize::from(cell.x);
        if column_top[idx].is_none_or(|(prev_y, _)| cell.y > prev_y) {
            column_top[idx] = Some((cell.y, state));
        }
    }
    let base_x = snap.position.x.saturating_mul(16);
    let base_z = snap.position.z.saturating_mul(16);
    for z in 2..14_usize {
        for x in 2..14_usize {
            let Some((y, floor)) = column_top[z * 16 + x] else {
                continue;
            };
            if y < 62 || !is_dry_land_spawn_floor(floor) {
                continue;
            }
            let neighbor_fluid = [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)]
                .into_iter()
                .any(|(nx, nz)| {
                    column_top[nz * 16 + nx].is_some_and(|(ny, ns)| {
                        ny >= y - 1 && (ns == WATER || ns == LAVA || is_region_underwater_flora(ns))
                    })
                });
            if !neighbor_fluid {
                return Some(BlockPos {
                    x: base_x + x as i32,
                    y: y + 1,
                    z: base_z + z as i32,
                });
            }
        }
    }
    None
}

fn find_surface_spawn_or_search(
    editor: &ChunkEditor,
    streamer: &mut OverworldStreamer,
) -> Option<BlockPos> {
    if let Some(pos) = find_surface_spawn(editor) {
        return Some(pos);
    }
    for radius in 0..=6_i32 {
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if dx.abs().max(dz.abs()) != radius {
                    continue;
                }
                let Ok(snap) = streamer.generate_base_chunk(ChunkPos { x: dx, z: dz }) else {
                    continue;
                };
                if let Some(pos) = find_dry_land_spawn_in_snapshot(&snap) {
                    return Some(pos);
                }
            }
        }
    }
    None
}

fn sort_chunks_by_distance(chunks: &mut [ChunkPos], center: ChunkPos) {
    chunks.sort_by_key(|pos| {
        let dx = i64::from(pos.x) - i64::from(center.x);
        let dz = i64::from(pos.z) - i64::from(center.z);
        (dx * dx + dz * dz, pos.x, pos.z)
    });
}

#[cfg(feature = "railway-playtest")]
mod runtime_server {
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

    const SEGMENT: usize = 4096;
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

    struct OutboundPump {
        active_slice: Vec<u8>,
        offset: usize,
    }

    impl OutboundPump {
        fn new() -> Self {
            Self {
                active_slice: Vec::new(),
                offset: 0,
            }
        }

        fn enqueue_raw(&mut self, bytes: &[u8]) {
            if self.offset >= self.active_slice.len() {
                self.active_slice.clear();
                self.offset = 0;
            }
            self.active_slice.extend_from_slice(bytes);
        }

        fn is_drained(&self) -> bool {
            self.offset >= self.active_slice.len()
        }

        /// Drain ciphertext and stage new <=4096B plaintext slices when ready.
        /// Returns `Ok(true)` if any socket write or stage progress happened.
        fn poll_flush(
            &mut self,
            session: &mut BoundedSessionOwner<'_>,
            mut next_queued: impl FnMut() -> Option<Vec<u8>>,
        ) -> Result<bool, AdmissionError> {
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
                if self.offset >= self.active_slice.len() {
                    if let Some(frame) = next_queued() {
                        self.active_slice = frame;
                        self.offset = 0;
                    } else {
                        self.active_slice.clear();
                        self.offset = 0;
                        return Ok(progressed);
                    }
                }
                let end = (self.offset + SEGMENT).min(self.active_slice.len());
                session.stage_output(&self.active_slice[self.offset..end])?;
                self.offset = end;
                progressed = true;
            }
        }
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
        let whole_deadline =
            started + Duration::from_secs(SessionPolicy::Multiplayer.whole_seconds());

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
        let mut session = owner.obtain_bounded_session().await.map_err(|err| {
            eprintln!("Original Ironleaf multiplayer Mojang auth failed: {err:?}");
            "Mojang authentication or cipher cutover failed"
        })?;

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

        let transfer_frames = encode_compression_and_finished(&session, uuid)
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
                .poll_flush(&mut session, || None)
                .map_err(|_| "login transfer write failed")?;
            let read = read_more_plaintext(&mut session, &mut inbound)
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

        // Configuration exchange (with compression enabled at threshold=256).
        let mut configuration = core_exchange_with_compression(COMPRESSION_THRESHOLD)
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

        // Enter Stage 2 (Play) on NativeCutover before admitting and sending Join + chunks!
        session
            .enter_play()
            .map_err(|_| "failed to enter Stage 2 Play cipher bounds")?;
        let entity_id = world
            .borrow_mut()
            .admit_player(uuid, name.clone(), owned_props)?;
        let mut lease = PlayerLeaseGuard::new(entity_id, world.clone());
        println!("Original Ironleaf multiplayer client entered Play (entity={entity_id}).");

        // Shared persistent Play loop until client disconnects or server deadline elapses.
        let mut last_activity = Instant::now();
        loop {
            if Instant::now() >= whole_deadline {
                lease.retire();
                println!("Original Ironleaf multiplayer client disconnected (entity={entity_id}).");
                return Ok(());
            }
            let mut progressed = false;

            if pump
                .poll_flush(&mut session, || {
                    let mut w = world.borrow_mut();
                    let p = w.players.get_mut(&entity_id)?;
                    p.outbound.pop_front()
                })
                .map_err(|_| "play write failed")?
            {
                progressed = true;
            }

            match read_more_plaintext(&mut session, &mut inbound) {
                Ok(true) => progressed = true,
                Ok(false) => {}
                Err(AdmissionError::SocketEof) => {
                    lease.retire();
                    println!(
                        "Original Ironleaf multiplayer client disconnected (entity={entity_id})."
                    );
                    return Ok(());
                }
                Err(_) => return Err("play read failed"),
            }

            while !inbound.is_empty() {
                match decode_compressed(&inbound, COMPRESSION_THRESHOLD, wire_frame_limits()) {
                    Ok(Some(frame)) => {
                        let consumed = frame.consumed;
                        let packet_id = frame.id;
                        let payload = frame.payload.into_owned();
                        inbound.drain(..consumed);
                        let _ = session.action();
                        world
                            .borrow_mut()
                            .handle_client_packet(entity_id, packet_id, &payload);
                        progressed = true;
                    }
                    Ok(None) => break,
                    Err(_) => return Err("play compressed frame invalid"),
                }
            }

            if progressed {
                last_activity = Instant::now();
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

    pub(crate) fn run(
        config: RailwayConfig,
        persistence: &SessionPersistence,
    ) -> Result<RailwayOutcome, RailwayError> {
        if persistence.epoch().is_some() {
            return Err(RailwayError::Setup(
                "Overworld multiplayer requires in-memory mode",
            ));
        }
        persistence.require_writable_epoch().map_err(|_| {
            RailwayError::Setup("persistent epoch exhausted; writable session refused")
        })?;

        let world_inner =
            MultiplayerWorld::open(&config, config.yard_policy(), DEFAULT_MAX_PLAYERS).map_err(
                |_| RailwayError::Setup("multiplayer world coordinator initialization failed"),
            )?;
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
            "Original Ironleaf multiplayer server listening on {:?}; persistent 20 TPS LocalSet mode.",
            config.bind()
        );

        let local = tokio::task::LocalSet::new();
        let tick_world = world.clone();
        local.spawn_local(async move {
            let mut interval = tokio::time::interval(TICK_INTERVAL);
            loop {
                interval.tick().await;
                if let Err(err) = tick_world.borrow_mut().step_world_tick()
                    && std::env::var_os("IRONLEAF_VERBOSE_DIAGNOSTICS").is_some()
                {
                    eprintln!("multiplayer world tick warning: {err}");
                }
            }
        });

        let accept_world = world.clone();
        let run_result: Result<(), RailwayError> = runtime.block_on(local.run_until(async move {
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
                if !accepted_any {
                    tokio::time::sleep(ACCEPT_POLL_IDLE).await;
                }
            }
        }));

        drop(local);
        drop(runtime);
        if let Ok(world_owned) = Rc::try_unwrap(world) {
            let mut inner = world_owned.into_inner();
            let _ = inner.coordinator.flush_persistence();
            let _ = inner.coordinator.shutdown();
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::railway_config::RailwayWorldMode;
    use ironleaf_integration::normal_region::{APPLE_ITEM, STONE_PICKAXE_ITEM};
    use ironleaf_wire::frame::decode_compressed;

    fn test_config() -> Result<RailwayConfig, String> {
        RailwayConfig::from_uuid_sources(
            Some("01010101-0101-0101-0101-010101010101"),
            Some("02020202-0202-0202-0202-020202020202,03030303-0303-0303-0303-030303030303"),
        )
        .map(|cfg| cfg.with_world_mode(RailwayWorldMode::OverworldMultiplayer))
        .map_err(|e| format!("{e:?}"))
    }

    fn decode_all_outbound(queue: &mut VecDeque<Vec<u8>>) -> Result<Vec<(i32, Vec<u8>)>, String> {
        let mut out = Vec::new();
        while let Some(frame_bytes) = queue.pop_front() {
            let parsed =
                decode_compressed(&frame_bytes, COMPRESSION_THRESHOLD, wire_frame_limits())
                    .map_err(|e| format!("{e:?}"))?
                    .ok_or("expected complete compressed outbound frame")?;
            assert_eq!(parsed.consumed, frame_bytes.len());
            out.push((parsed.id, parsed.payload.into_owned()));
        }
        Ok(out)
    }

    #[test]
    fn admit_two_players_stages_join_chunks_and_remote_visibility() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world = MultiplayerWorld::open_with_radius(
            &cfg,
            YardPolicy::Material64,
            DEFAULT_MAX_PLAYERS,
            2,
        )?;
        assert_eq!(TICK_INTERVAL, Duration::from_millis(50));
        assert_eq!(CHECKPOINT_INTERVAL_TICKS, 600);
        let exchange = core_exchange_with_compression(COMPRESSION_THRESHOLD)?;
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

        // Acknowledge initial chunk batch -> streams 16 cached compressed chunks.
        let mut ack_buf = [0u8; 4];
        ack_buf.copy_from_slice(&20.0_f32.to_be_bytes());
        world.handle_client_packet(e1, 0x0b, &ack_buf);
        let p1_more = {
            let p1 = world.players.get_mut(&e1).ok_or("missing Alice")?;
            decode_all_outbound(&mut p1.outbound)?
        };
        assert_eq!(p1_more.iter().filter(|(id, _)| *id == 0x2e).count(), 16);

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
        let mut world = MultiplayerWorld::open_with_radius(&cfg, YardPolicy::Material64, 8, 2)?;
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

        // PvP attack from Alice (stone pickaxe = 3.0 dmg, 10-tick i-frames + natural saturation regen).
        let atk_bytes = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::Attack {
            entity_id: e2,
        })
        .map_err(|e| format!("{e:?}"))?;
        for hit in 0..9 {
            if world.players.get(&e2).is_some_and(|p| p.dead) {
                break;
            }
            if hit > 0 {
                for _ in 0..10 {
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
        let bob_pos = {
            let bob_after = world.players.get(&e2).ok_or("missing Bob after respawn")?;
            assert!(!bob_after.dead);
            assert_eq!(bob_after.health, INITIAL_PLAYER_HEALTH);
            bob_after.position
        };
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
        let mut world = MultiplayerWorld::open_with_radius(&cfg, YardPolicy::Material64, 8, 2)?;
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
        let mut world = MultiplayerWorld::open_with_radius(&cfg, YardPolicy::Material64, 8, 2)?;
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

        // Action=3 (STOP_DESTROY_BLOCK) breaks the block, broadcasts LightUpdate, and grants harvest drop!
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

        let alice_dig_frames =
            decode_all_outbound(&mut world.players.get_mut(&e1).ok_or("missing Alice")?.outbound)?;
        assert!(
            alice_dig_frames
                .iter()
                .any(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_CONTAINER_SET_SLOT_ID)
        );

        let bob_frames =
            decode_all_outbound(&mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound)?;
        let light_payload = bob_frames
            .iter()
            .find(|(id, _)| *id == multiplayer_packets::CLIENTBOUND_LIGHT_UPDATE_ID)
            .map(|(_, payload)| payload)
            .ok_or("missing LightUpdate after block edit")?;
        let decoded = multiplayer_packets::decode_clientbound(
            multiplayer_packets::CLIENTBOUND_LIGHT_UPDATE_ID,
            light_payload,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert!(matches!(
            decoded,
            ClientboundMultiplayer::LightUpdate { chunk_x, chunk_z, .. }
            if chunk_x == target_chunk.x && chunk_z == target_chunk.z
        ));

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
        if let Some(p1) = world.coordinator.player_mut(&[1; 16]) {
            p1.slots[7] = Some(StoredStack {
                item: COBBLESTONE_ITEM.0,
                count: 5,
                wear: None,
            });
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
                .player(&[1; 16])
                .and_then(|p| p.slots[7])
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
                .player(&[1; 16])
                .and_then(|p| p.slots[7])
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
    fn container_scaffolding_and_use_item_dispatch() -> Result<(), String> {
        use ironleaf_storage::actors::{StoredStack, StoredToolWear};
        let cfg = test_config()?;
        let mut world = MultiplayerWorld::open_with_radius(&cfg, YardPolicy::Material64, 8, 2)?;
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
            Some(SlotItemStack {
                item_id: 1037,
                count: 1,
                damage: Some(5),
            })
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
        assert_eq!(open_pos, cpos);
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
            let mut world = MultiplayerWorld::open_with_radius(&cfg, YardPolicy::Material64, 8, 2)?;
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
            if let Some(tc_cur) = world.current_block_at(torch_pos)
                && tc_cur != AIR
            {
                world.apply_editor_block(torch_pos, tc_cur, AIR);
            }
            chest_pos = BlockPos {
                x: bx,
                y: by,
                z: bz + 2,
            };
            if let Some(cur) = world.current_block_at(chest_pos)
                && cur != AIR
            {
                world.apply_editor_block(chest_pos, cur, AIR);
            }
            furnace_pos = BlockPos {
                x: bx - 1,
                y: by,
                z: bz + 2,
            };
            if let Some(cur) = world.current_block_at(furnace_pos)
                && cur != AIR
            {
                world.apply_editor_block(furnace_pos, cur, AIR);
            }

            if let Some(p1) = world.coordinator.player_mut(&[1; 16]) {
                p1.slots[1] = Some(StoredStack {
                    item: TORCH_ITEM.0,
                    count: 4,
                    wear: None,
                });
                p1.slots[2] = Some(StoredStack {
                    item: CHEST_ITEM.0,
                    count: 1,
                    wear: None,
                });
                p1.slots[3] = Some(StoredStack {
                    item: FURNACE_ITEM.0,
                    count: 1,
                    wear: None,
                });
                p1.slots[4] = Some(StoredStack {
                    item: RAW_IRON_ITEM.0,
                    count: 1,
                    wear: None,
                });
                p1.slots[5] = Some(StoredStack {
                    item: COAL_ITEM.0,
                    count: 1,
                    wear: None,
                });
                p1.slots[6] = Some(StoredStack {
                    item: APPLE_ITEM.0,
                    count: 1,
                    wear: None,
                });
                p1.food = 10;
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
                            item: Some(SlotItemStack { item_id: 1037, .. }),
                            ..
                        })
                    )
            }));

            // 3. Place furnace, load raw_iron (slot 4) & coal (slot 5), step -> FURNACE_LIT + LightUpdate + IRON_INGOT!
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
            assert_eq!(world.current_block_at(furnace_pos), Some(FURNACE_LIT));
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
            assert!(matches!(
                world.coordinator.container(furnace_pos),
                Some(WorldContainer::Furnace { slots, .. })
                if slots[2].is_some_and(|s| s.item == IRON_INGOT_ITEM.0 && s.count == 1)
            ));

            // 4. Apple eating via UseItem + drowning DamageEvent("minecraft:drown").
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

        // 5. Reopen from ILRG v2 save and verify shared chest item + smelted furnace persisted.
        let world2 = MultiplayerWorld::open_with_radius(&cfg, YardPolicy::Material64, 8, 2)?;
        assert!(matches!(
            world2.coordinator.container(chest_pos),
            Some(WorldContainer::Chest { slots })
            if slots[0].is_some_and(|s| s.item == STONE_PICKAXE_ITEM.0 && s.count == 1)
        ));
        assert!(matches!(
            world2.coordinator.container(furnace_pos),
            Some(WorldContainer::Furnace { slots, .. })
            if slots[2].is_some_and(|s| s.item == IRON_INGOT_ITEM.0 && s.count == 1)
        ));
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
        let mut world = MultiplayerWorld::open_with_radius(&cfg, YardPolicy::Material64, 8, 2)?;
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

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn wave4_sharded_mobs_packets_porkchop_drop_cooking_eating_and_zombie_burn()
    -> Result<(), String> {
        use ironleaf_integration::normal_region::{
            COOKED_PORKCHOP_ITEM, RAW_PORKCHOP_ITEM, WOODEN_SWORD_ITEM,
        };
        use ironleaf_java::multiplayer_packets::decode_clientbound;

        let cfg = test_config()?;
        let mut world = MultiplayerWorld::open_with_radius(&cfg, YardPolicy::Material64, 8, 2)?;
        assert!(world.can_admit_player(&[1; 16]).is_ok());
        let e1 = world
            .admit_player([1; 16], "Alice".into(), Vec::new())
            .map_err(str::to_owned)?;
        assert!(world.can_admit_player(&[1; 16]).is_err());
        world.step_world_tick()?;
        if let Some(p1) = world.coordinator.player_mut(&[1; 16]) {
            p1.slots[0] = Some(StoredStack {
                item: WOODEN_SWORD_ITEM.0,
                count: 1,
                wear: None,
            });
            p1.food = 8;
            p1.saturation = 0.0;
        }
        let alice_spawn = world
            .coordinator
            .player(&[1; 16])
            .ok_or("missing Alice")?
            .position;
        let pig = world
            .coordinator
            .spawn_mob(
                MobKind::Pig,
                [alice_spawn[0] + 1.0, alice_spawn[1], alice_spawn[2]],
            )
            .map_err(|e| format!("{e:?}"))?;

        // Joining player sees active sharded mobs immediately via AddEntity.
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
                    }) if entity_id == pig.entity_id && entity_type == PIG_ENTITY_TYPE_ID
                )
        }));
        for eid in [e1, e2] {
            if let Some(p) = world.players.get_mut(&eid) {
                p.outbound.clear();
            }
        }

        // Player melee attacks kill Pig -> RemoveEntities + RAW_PORKCHOP_ITEM drop.
        let atk_bytes = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::Attack {
            entity_id: pig.entity_id,
        })
        .map_err(|e| format!("{e:?}"))?;
        for hit in 0..3 {
            if hit > 0 {
                for _ in 0..10 {
                    world.step_world_tick()?;
                }
                if let Some(p_now) = world.coordinator.mob(pig.entity_id).cloned() {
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
                }
            }
            world.handle_client_packet(e1, multiplayer_packets::SERVERBOUND_ATTACK_ID, &atk_bytes);
        }
        assert!(world.coordinator.mob(pig.entity_id).is_none());
        let bob_kill_frames =
            decode_all_outbound(&mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound)?;
        let mut saw_pig_hurt = false;
        let mut saw_pig_remove = false;
        for (id, payload) in &bob_kill_frames {
            match decode_clientbound(*id, payload).map_err(|e| format!("{e:?}"))? {
                ClientboundMultiplayer::DamageEvent { entity_id, .. }
                    if entity_id == pig.entity_id =>
                {
                    saw_pig_hurt = true;
                }
                ClientboundMultiplayer::RemoveEntities(ids) if ids.contains(&pig.entity_id) => {
                    saw_pig_remove = true;
                }
                _ => {}
            }
        }
        assert!(saw_pig_hurt && saw_pig_remove);
        assert!(
            world
                .coordinator
                .ground_items()
                .iter()
                .any(|g| g.stack.item == RAW_PORKCHOP_ITEM.0)
        );
        assert_eq!(
            world
                .coordinator
                .furnace_rules()
                .smelt_result(RAW_PORKCHOP_ITEM.0),
            Some(COOKED_PORKCHOP_ITEM.0)
        );

        // Eating cooked porkchop via UseItem restores food (+8) and syncs SetHealth + slot.
        if let Some(p1) = world.coordinator.player_mut(&[1; 16]) {
            p1.slots[0] = Some(StoredStack {
                item: COOKED_PORKCHOP_ITEM.0,
                count: 1,
                wear: None,
            });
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
        world
            .coordinator
            .handle_command([1; 16], "/time set night")
            .map_err(|e| format!("{e:?}"))?;
        let target_alice = [alice_spawn[0] - 8.0, alice_spawn[1], alice_spawn[2]];
        world.pending_intents.push(PlayerTickIntent {
            player_uuid: [1; 16],
            move_to: Some(target_alice),
            grounded: Some(true),
            rotation: None,
            selected_slot: None,
            action: None,
        });
        world.step_world_tick()?;
        let z_melee = world
            .coordinator
            .spawn_mob(
                MobKind::Zombie,
                [target_alice[0] - 0.8, target_alice[1], target_alice[2]],
            )
            .map_err(|e| format!("{e:?}"))?;
        for eid in [e1, e2] {
            if let Some(p) = world.players.get_mut(&eid) {
                p.outbound.clear();
            }
        }
        world.step_world_tick()?;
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
                    Ok(ClientboundMultiplayer::DamageEvent {
                        entity_id,
                        source_cause_id: Some(cause),
                        ..
                    }) if entity_id == e1 && cause == z_melee.entity_id
                )
        }));

        // Day Zombie in open sky catches fire -> DamageEvent (`minecraft:on_fire`).
        world
            .coordinator
            .handle_command([1; 16], "/time set day")
            .map_err(|e| format!("{e:?}"))?;
        let z_sun = world
            .coordinator
            .spawn_mob(MobKind::Zombie, [0.5, 85.0, 0.5])
            .map_err(|e| format!("{e:?}"))?;
        if let Some(p) = world.players.get_mut(&e2) {
            p.outbound.clear();
        }
        let mut saw_sun_fire = false;
        let on_fire_id = world.damage_type_wire_id("minecraft:on_fire", 3);
        for _ in 0..25 {
            world.step_world_tick()?;
            let frames = decode_all_outbound(
                &mut world.players.get_mut(&e2).ok_or("missing Bob")?.outbound,
            )?;
            for (id, payload) in &frames {
                if let Ok(ClientboundMultiplayer::DamageEvent {
                    entity_id,
                    source_type_id,
                    ..
                }) = decode_clientbound(*id, payload)
                    && entity_id == z_sun.entity_id
                    && source_type_id == on_fire_id
                {
                    saw_sun_fire = true;
                }
            }
        }
        assert!(saw_sun_fire, "expected daylight Zombie DamageEvent");

        let _ = world.coordinator.shutdown();
        Ok(())
    }

    #[test]
    fn multiplayer_respawn_sends_game_event_chunks_and_restores_entities() -> Result<(), String> {
        let cfg = test_config()?;
        let mut world = MultiplayerWorld::open_with_radius(&cfg, YardPolicy::Material64, 8, 2)?;
        let e1 = world
            .admit_player([1; 16], "Alice".into(), Vec::new())
            .map_err(str::to_owned)?;
        let e2 = world
            .admit_player([2; 16], "Bob".into(), Vec::new())
            .map_err(str::to_owned)?;
        world.step_world_tick()?;
        let spawn = world.spawn_pos;
        let pig = world
            .coordinator
            .spawn_mob(MobKind::Pig, [spawn[0] + 1.5, spawn[1], spawn[2]])
            .map_err(|e| format!("{e:?}"))?;
        if let Some(p) = world.players.get_mut(&e1) {
            p.outbound.clear();
        }

        // Hitting a Pig emits DamageEvent using registered `minecraft:player_attack` (26).
        let atk_bytes = multiplayer_packets::encode_serverbound(&ServerboundMultiplayer::Attack {
            entity_id: pig.entity_id,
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
                    }) if entity_id == pig.entity_id
                        && source_type_id == ironleaf_java::configuration_exchange::PLAYER_ATTACK_DAMAGE_TYPE_ID
                )
        }));

        // Kill Alice with fatal fall and send PerformRespawn.
        world.pending_intents.push(PlayerTickIntent {
            player_uuid: [1; 16],
            move_to: Some([spawn[0], spawn[1] + 25.0, spawn[2]]),
            grounded: Some(false),
            rotation: None,
            selected_slot: None,
            action: None,
        });
        world.step_world_tick()?;
        world.pending_intents.push(PlayerTickIntent {
            player_uuid: [1; 16],
            move_to: Some(spawn),
            grounded: Some(true),
            rotation: None,
            selected_slot: None,
            action: None,
        });
        world.step_world_tick()?;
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
                    Ok(ClientboundMultiplayer::AddEntity { entity_id, .. }) if entity_id == pig.entity_id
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
        assert!(player.waiting_chunk_batch_ack);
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

        let mut exchange = core_exchange_with_compression(COMPRESSION_THRESHOLD)?;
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
        let mut world = MultiplayerWorld::open_with_radius(&config, YardPolicy::default(), 4, 2)?;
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
        assert_eq!(region_food_nutrition(GLOW_BERRIES_ITEM), Some((2, 0.4)));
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
        use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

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
        let mut entries = Vec::new();
        for x in 0..16_u8 {
            for z in 0..16_u8 {
                entries.push((LocalBlockPos { x, y: 65, z }, GRASS));
                entries.push((LocalBlockPos { x, y: 66, z }, PINK_PETALS));
            }
        }
        let snap = ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: AIR,
            entries,
        };
        assert_eq!(
            find_dry_land_spawn_in_snapshot(&snap),
            Some(BlockPos { x: 2, y: 66, z: 2 })
        );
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
        assert_eq!(region_food_nutrition(BREAD_ITEM), Some((5, 6.0)));
        assert_eq!(region_food_nutrition(GOLDEN_APPLE_ITEM), Some((4, 9.6)));
        let rules = crate::multiplayer_host::FurnaceRules::default();
        for fuel in [SPRUCE_PLANKS_ITEM, OAK_FENCE_ITEM, BOOKSHELF_ITEM] {
            assert_eq!(rules.fuel_burn_time(fuel.0), 300);
        }

        let uuid = "00000000-0000-4000-8000-000000000044";
        let config = RailwayConfig::new(uuid)
            .map_err(|_| "valid uuid")?
            .with_world_mode(crate::railway_config::RailwayWorldMode::OverworldMultiplayer)
            .with_world_seed(42);
        let mut world = MultiplayerWorld::open_with_radius(&config, YardPolicy::default(), 4, 1)?;

        // Find a chunk near spawn in seed 42 that generates a structure chest with valid loot.
        let mut found_chest: Option<(ChunkPos, BlockPos)> = None;
        'find_chest: for cx in -25..=25 {
            for cz in -25..=25 {
                if cx == 0 && cz == 0 {
                    continue;
                }
                let cpos = ChunkPos { x: cx, z: cz };
                let snap = world
                    .streamer
                    .generate_base_chunk(cpos)
                    .map_err(|e| format!("{e:?}"))?;
                for &(lp, st) in &snap.entries {
                    if st == CHEST {
                        let wpos = BlockPos {
                            x: cpos.x * 16 + i32::from(lp.x),
                            y: lp.y,
                            z: cpos.z * 16 + i32::from(lp.z),
                        };
                        found_chest = Some((cpos, wpos));
                        break 'find_chest;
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
            assert_eq!(raw[cur], 0);
            cur += 1;
            if pxz == expected_xz && i32::from(by) == chest_pos.y && bt == 1 {
                saw_chest_be = true;
            }
        }
        assert!(
            saw_chest_be,
            "expected CHEST block_entity type=1 at {chest_pos:?} (wire={CHEST_WIRE_ID})"
        );

        // Before first interaction, coordinator does not waste container slots on unopened chests.
        assert_eq!(world.coordinator.container(chest_pos), None);
        world.ensure_structure_container_hydrated(chest_pos, CHEST);
        let non_empty_slots = match world.coordinator.container(chest_pos) {
            Some(WorldContainer::Chest { slots }) => slots.iter().flatten().count(),
            other => return Err(format!("unexpected hydrated container: {other:?}")),
        };
        assert!(non_empty_slots >= 4);

        let spilled = world
            .coordinator
            .break_container(chest_pos)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(spilled.len(), non_empty_slots);
        assert_eq!(world.coordinator.container(chest_pos), None);

        let _ = world.coordinator.shutdown();
        Ok(())
    }
}
