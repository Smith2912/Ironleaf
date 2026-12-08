//! Additive region-sharded multi-player world coordinator with non-blocking
//! `AsyncRegionWriter` persistence, `ILRG v2` per-UUID state (with `ILRG v1`
//! lossless auto-upgrade), and authoritative PvP / fall / respawn / commands.

use crate::{
    assembly,
    railway_config::{MultiUuidAllowlist, RailwayConfig},
    yard_policy::YardPolicy,
};
use ironleaf_host::session_custody::PLAYER_CUSTODY_SLOTS;
use ironleaf_integration::{
    edit_owner::{ChunkEditor, EditError},
    mining_resources::{MiningResources, ResourceView},
    normal_region::{
        AIR, OverworldStreamer, STONE_AXE_ITEM, STONE_PICKAXE_ITEM, STONE_SHOVEL_ITEM,
        STREAMING_OVERWORLD_RADIUS, WOODEN_AXE_ITEM, WOODEN_PICKAXE_ITEM, WOODEN_SHOVEL_ITEM,
        is_region_breakable, is_valid_region_block_state,
    },
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_session_policy::SessionPolicy;
use ironleaf_sim::{
    BlockCommand, BlockOutcome,
    inventory::{Inventory, Stack, ToolWear},
};
use ironleaf_storage::{
    actors::{StoredStack, StoredToolWear},
    host::async_region::{AsyncRegionError, AsyncRegionStatus, AsyncRegionWriter},
    region_checkpoint::{
        DEFAULT_PLAYER_FOOD, DEFAULT_PLAYER_HEALTH, DEFAULT_PLAYER_SATURATION, MAX_REGION_DELTAS,
        MAX_REGION_GROUND_ITEMS, REGION_INVENTORY_SLOTS, RegionCheckpointV2, StoredContainerRecord,
        StoredPlayerRecord, StoredRegionGround, StoredRegionGroundItem, StoredRegionLedger,
        StoredRegionMotion,
    },
};
use ironleaf_world::chunk_position;
use std::{collections::BTreeMap, thread};

const SEED: i64 = 0;
const PVP_REACH_BLOCKS: f64 = 4.0;
const PVP_IFRAME_TICKS: u64 = 10;
const KNOCKBACK_HORIZONTAL: f64 = 0.4;
const KNOCKBACK_VERTICAL: f64 = 0.4;
const FALL_SAFE_DISTANCE: f64 = 3.0;

/// Each region shard owns a `32x32` chunk tile centered at `(rx * 32, rz * 32)`,
/// keeping streaming windows up to `radius = 12` (`25x25`) strictly disjoint.
pub const SHARD_CHUNK_SPAN: i32 = 32;
pub const DEFAULT_MAX_MULTIPLAYER_PLAYERS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RegionShardId {
    pub rx: i32,
    pub rz: i32,
}

impl RegionShardId {
    pub fn from_chunk(chunk: ChunkPos) -> Self {
        let half = SHARD_CHUNK_SPAN / 2;
        Self {
            rx: chunk.x.saturating_add(half).div_euclid(SHARD_CHUNK_SPAN),
            rz: chunk.z.saturating_add(half).div_euclid(SHARD_CHUNK_SPAN),
        }
    }

    pub fn from_block(pos: BlockPos) -> Self {
        Self::from_chunk(chunk_position(pos))
    }

    pub const fn center_chunk(self) -> ChunkPos {
        ChunkPos {
            x: self.rx.saturating_mul(SHARD_CHUNK_SPAN),
            z: self.rz.saturating_mul(SHARD_CHUNK_SPAN),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerBlockAction {
    Break {
        pos: BlockPos,
        expected: BlockState,
    },
    Place {
        pos: BlockPos,
        expected: BlockState,
        state: BlockState,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerTickIntent {
    pub player_uuid: [u8; 16],
    pub move_to: Option<[f64; 3]>,
    pub grounded: Option<bool>,
    pub rotation: Option<[f32; 2]>,
    pub selected_slot: Option<u8>,
    pub action: Option<PlayerBlockAction>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MultiplayerPlayerState {
    pub uuid: [u8; 16],
    pub entity_id: i32,
    pub username: String,
    pub shard: RegionShardId,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub actor_position: BlockPos,
    pub rotation: [f32; 2],
    pub selected_slot: u8,
    pub health: f32,
    pub food: i32,
    pub saturation: f32,
    pub invulnerable_until_tick: u64,
    pub fall_start_y: Option<f64>,
    pub grounded: bool,
    pub dead: bool,
    pub slots: [Option<StoredStack>; REGION_INVENTORY_SLOTS],
    pub cursor: Option<StoredStack>,
    pub ledger: StoredRegionLedger,
    pub ticks_stepped: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageKind {
    Melee,
    Fall,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CombatEvent {
    Damage {
        victim_uuid: [u8; 16],
        victim_entity_id: i32,
        attacker_uuid: Option<[u8; 16]>,
        damage: f32,
        remaining_health: f32,
        knockback: [f64; 3],
        source: DamageKind,
    },
    Death {
        victim_uuid: [u8; 16],
        victim_entity_id: i32,
        attacker_uuid: Option<[u8; 16]>,
        damage: f32,
        knockback: [f64; 3],
        drops: Vec<StoredStack>,
        source: DamageKind,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatRefusal {
    AttackerNotFound,
    AttackerDead,
    TargetNotFound,
    TargetDead,
    SelfAttack,
    OutOfReach,
    Invulnerable,
    NotDead,
    PlayerDead,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShardStepReport {
    pub shard_id: RegionShardId,
    pub players_stepped: usize,
    pub edits_applied: usize,
    pub player_state_updated: usize,
    pub editor_revision: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MultiplayerTickReport {
    pub world_tick: u64,
    pub world_time: i64,
    pub day_time: i64,
    pub worker_threads_used: usize,
    pub players_migrated: usize,
    pub shard_reports: Vec<ShardStepReport>,
    pub combat_events: Vec<CombatEvent>,
    pub checkpoint_enqueued_generation: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MultiplayerAdmissionError {
    UuidNotAllowed,
    AlreadyActive,
    WorldFull,
    PlayerNotFound,
}

#[derive(Debug)]
pub enum MultiplayerError {
    Configuration(&'static str),
    Assembly(String),
    Admission(MultiplayerAdmissionError),
    Combat(CombatRefusal),
    Storage(AsyncRegionError),
    Edit(EditError),
    InvalidIntent(&'static str),
    DeltaLimitExceeded,
}

impl From<CombatRefusal> for MultiplayerError {
    fn from(error: CombatRefusal) -> Self {
        Self::Combat(error)
    }
}

impl From<AsyncRegionError> for MultiplayerError {
    fn from(error: AsyncRegionError) -> Self {
        Self::Storage(error)
    }
}

impl From<EditError> for MultiplayerError {
    fn from(error: EditError) -> Self {
        Self::Edit(error)
    }
}

impl From<MultiplayerAdmissionError> for MultiplayerError {
    fn from(error: MultiplayerAdmissionError) -> Self {
        Self::Admission(error)
    }
}

struct RegionShard {
    shard_id: RegionShardId,
    editor: ChunkEditor,
    players: Vec<MultiplayerPlayerState>,
    tick: u64,
    dirty: bool,
}

#[derive(Debug, Clone, Copy)]
struct ShardDeltaBudget {
    broken_delta: u64,
    placed_delta: u64,
}

pub struct MultiplayerWorldCoordinator {
    allowlist: MultiUuidAllowlist,
    yard_policy: YardPolicy,
    shard_radius: i32,
    max_players: usize,
    auto_checkpoint_interval: Option<u64>,
    world_tick: u64,
    world_time: i64,
    day_time: i64,
    daylight_frozen: bool,
    next_entity_id: i32,
    shards: BTreeMap<RegionShardId, RegionShard>,
    player_shards: BTreeMap<[u8; 16], RegionShardId>,
    entity_uuids: BTreeMap<i32, [u8; 16]>,
    saved_players: BTreeMap<[u8; 16], StoredPlayerRecord>,
    containers: Vec<StoredContainerRecord>,
    primary_player_uuid: Option<[u8; 16]>,
    loaded_checkpoint: Option<RegionCheckpointV2>,
    base_ledger: StoredRegionLedger,
    base_slots: [Option<StoredStack>; REGION_INVENTORY_SLOTS],
    base_cursor: Option<StoredStack>,
    base_ground: StoredRegionGround,
    base_inventory_max_count: u32,
    async_writer: Option<AsyncRegionWriter>,
    dirty_since_enqueue: bool,
}

impl MultiplayerWorldCoordinator {
    /// Open or initialize the shared multi-player Overworld coordinator using
    /// `STREAMING_OVERWORLD_RADIUS` (`radius = 12`) and optional `AsyncRegionWriter`.
    pub fn open(
        config: &RailwayConfig,
        policy: SessionPolicy,
        yard_policy: YardPolicy,
    ) -> Result<Self, MultiplayerError> {
        Self::open_with_shard_radius(
            config,
            policy,
            yard_policy,
            STREAMING_OVERWORLD_RADIUS,
            DEFAULT_MAX_MULTIPLAYER_PLAYERS,
        )
    }

    /// Open with an explicit per-shard streaming window radius (`1..=STREAMING_OVERWORLD_RADIUS`)
    /// and maximum active player count.
    pub fn open_with_shard_radius(
        config: &RailwayConfig,
        _policy: SessionPolicy,
        yard_policy: YardPolicy,
        shard_radius: i32,
        max_players: usize,
    ) -> Result<Self, MultiplayerError> {
        if !(1..=STREAMING_OVERWORLD_RADIUS).contains(&shard_radius) {
            return Err(MultiplayerError::Configuration(
                "shard radius must be between 1 and STREAMING_OVERWORLD_RADIUS",
            ));
        }
        if max_players == 0 || config.multi_membership().is_empty() {
            return Err(MultiplayerError::Configuration(
                "multiplayer host requires non-empty allowlist and positive player limit",
            ));
        }

        let (async_writer, loaded_checkpoint) = match config.region_save_dir() {
            Some(save_dir) => {
                let (writer, loaded) = AsyncRegionWriter::open_v2(save_dir)?;
                if let Some(ref checkpoint) = loaded {
                    if checkpoint
                        .players
                        .iter()
                        .any(|player| !config.allows_uuid(&player.player_uuid))
                    {
                        return Err(MultiplayerError::Configuration(
                            "region checkpoint player UUID disagrees with allowlist",
                        ));
                    }
                    if checkpoint.seed != SEED {
                        return Err(MultiplayerError::Configuration(
                            "region checkpoint seed mismatch",
                        ));
                    }
                }
                (Some(writer), loaded)
            }
            None => (None, None),
        };

        let mut shards = BTreeMap::new();
        let origin_id = RegionShardId { rx: 0, rz: 0 };
        let origin_editor = build_shard_editor(origin_id, shard_radius)?;
        shards.insert(
            origin_id,
            RegionShard {
                shard_id: origin_id,
                editor: origin_editor,
                players: Vec::new(),
                tick: 0,
                dirty: false,
            },
        );

        let (base_ledger, base_slots, base_cursor, base_inventory_max_count) = {
            let Some(origin_shard) = shards.get(&origin_id) else {
                return Err(MultiplayerError::Configuration("origin shard missing"));
            };
            let resource_cfg = assembly::resource_yard_config_for(yard_policy)
                .map_err(MultiplayerError::Assembly)?
                .for_full_depth_region(&origin_shard.editor);
            let profile = resource_cfg.profile();
            let mut inventory = Inventory::new(
                PLAYER_CUSTODY_SLOTS,
                PLAYER_CUSTODY_SLOTS,
                profile.resource_stack_limit(),
            )
            .map_err(|e| MultiplayerError::Assembly(format!("{e:?}")))?;
            let tool = Stack::tool(
                profile.tool(),
                ToolWear::new(0, profile.tool_durability())
                    .map_err(|e| MultiplayerError::Assembly(format!("{e:?}")))?,
            );
            inventory
                .set_slot(0, Some(tool))
                .map_err(|e| MultiplayerError::Assembly(format!("{e:?}")))?;
            let fresh_resources = MiningResources::fresh(
                profile,
                ResourceView {
                    editor: &origin_shard.editor,
                    inventory: &inventory,
                    cursor: None,
                    ground: &[],
                },
            )
            .map_err(|e| MultiplayerError::Assembly(format!("{e:?}")))?;
            let mut slots = [None; REGION_INVENTORY_SLOTS];
            for (dst, src) in slots.iter_mut().zip(inventory.slots().iter().copied()) {
                *dst = src.map(|stack| StoredStack {
                    item: stack.item().0,
                    count: stack.count(),
                    wear: stack.wear().map(|wear| StoredToolWear {
                        damage: wear.damage(),
                        maximum: wear.maximum(),
                    }),
                });
            }
            let snap = fresh_resources.snapshot();
            let ledger = StoredRegionLedger {
                material_state: snap.profile.material().0,
                resource_item: snap.profile.resource().0,
                resource_stack_limit: snap.profile.resource_stack_limit(),
                tool_item: snap.profile.tool().0,
                tool_durability: snap.profile.tool_durability(),
                revision: snap.revision,
                material_budget: snap.material_budget,
                destroyed_material: snap.destroyed_material,
                tool_budget: snap.tool_budget,
                spent_wear: snap.spent_wear,
                broken_tools: snap.broken_tools,
                issued_wear: fresh_resources.issued_wear(),
                broken_wear: fresh_resources.broken_wear(),
            };
            (ledger, slots, None, profile.resource_stack_limit())
        };

        let mut saved_players = BTreeMap::new();
        let (
            primary_player_uuid,
            world_time,
            day_time,
            containers,
            base_ground,
            base_ledger,
            base_slots,
            base_cursor,
            base_inventory_max_count,
        ) = if let Some(ref checkpoint) = loaded_checkpoint {
            let mut partitioned: BTreeMap<RegionShardId, Vec<(BlockPos, BlockState)>> =
                BTreeMap::new();
            for &(pos, state) in &checkpoint.block_deltas {
                if !is_valid_region_block_state(state) {
                    return Err(MultiplayerError::Configuration(
                        "region checkpoint contains unsupported block state",
                    ));
                }
                partitioned
                    .entry(RegionShardId::from_block(pos))
                    .or_default()
                    .push((pos, state));
            }
            for (shard_id, deltas) in partitioned {
                let shard = ensure_shard(&mut shards, shard_id, shard_radius)?;
                shard
                    .editor
                    .apply_streaming_deltas(&deltas, checkpoint.generation)?;
            }
            for player in &checkpoint.players {
                saved_players.insert(player.player_uuid, player.clone());
            }
            let first = checkpoint.players.first();
            (
                first.map(|p| p.player_uuid),
                checkpoint.world_time,
                checkpoint.day_time,
                checkpoint.containers.clone(),
                checkpoint.ground.clone(),
                first.map_or(base_ledger, |p| p.ledger),
                first.map_or(base_slots, |p| p.slots),
                first.and_then(|p| p.cursor),
                first.map_or(base_inventory_max_count, |p| p.inventory_max_count),
            )
        } else {
            (
                None,
                0,
                0,
                Vec::new(),
                StoredRegionGround {
                    revision: 0,
                    tick: 0,
                    next_id: 1,
                    entries: Vec::new(),
                },
                base_ledger,
                base_slots,
                base_cursor,
                base_inventory_max_count,
            )
        };

        Ok(Self {
            allowlist: config.multi_membership().clone(),
            yard_policy,
            shard_radius,
            max_players,
            auto_checkpoint_interval: None,
            world_tick: 0,
            world_time,
            day_time,
            daylight_frozen: false,
            next_entity_id: 1,
            shards,
            player_shards: BTreeMap::new(),
            entity_uuids: BTreeMap::new(),
            saved_players,
            containers,
            primary_player_uuid,
            loaded_checkpoint,
            base_ledger,
            base_slots,
            base_cursor,
            base_ground,
            base_inventory_max_count,
            async_writer,
            dirty_since_enqueue: false,
        })
    }

    pub fn set_auto_checkpoint_interval(&mut self, interval_ticks: Option<u64>) {
        self.auto_checkpoint_interval = interval_ticks.filter(|&v| v > 0);
    }

    pub fn loaded_checkpoint(&self) -> Option<&RegionCheckpointV2> {
        self.loaded_checkpoint.as_ref()
    }

    pub fn world_tick(&self) -> u64 {
        self.world_tick
    }

    pub fn world_time(&self) -> i64 {
        self.world_time
    }

    pub fn day_time(&self) -> i64 {
        self.day_time
    }

    pub fn daylight_frozen(&self) -> bool {
        self.daylight_frozen
    }

    pub fn active_shard_count(&self) -> usize {
        self.shards.len()
    }

    pub fn active_player_count(&self) -> usize {
        self.player_shards.len()
    }

    pub fn yard_policy(&self) -> YardPolicy {
        self.yard_policy
    }

    pub fn resident_memory_bytes(&self) -> usize {
        self.shards
            .values()
            .map(|shard| shard.editor.resident_memory_bytes())
            .sum()
    }

    pub fn persistence_status(&self) -> Option<AsyncRegionStatus> {
        self.async_writer
            .as_ref()
            .and_then(|writer| writer.status().ok())
    }

    pub fn player(&self, uuid: &[u8; 16]) -> Option<&MultiplayerPlayerState> {
        let shard_id = self.player_shards.get(uuid)?;
        self.shards
            .get(shard_id)?
            .players
            .iter()
            .find(|player| &player.uuid == uuid)
    }

    pub fn player_by_entity_id(&self, entity_id: i32) -> Option<&MultiplayerPlayerState> {
        let uuid = self.entity_uuids.get(&entity_id)?;
        self.player(uuid)
    }

    fn player_mut(&mut self, uuid: &[u8; 16]) -> Option<&mut MultiplayerPlayerState> {
        let shard_id = self.player_shards.get(uuid).copied()?;
        self.shards
            .get_mut(&shard_id)?
            .players
            .iter_mut()
            .find(|player| &player.uuid == uuid)
    }

    pub fn block_at(&self, pos: BlockPos) -> Option<BlockState> {
        let shard_id = RegionShardId::from_block(pos);
        self.shards.get(&shard_id)?.editor.block(pos).ok()
    }

    /// Admit a player UUID checked against the configured single/multi allowlist.
    pub fn admit_player(
        &mut self,
        uuid: [u8; 16],
    ) -> Result<&MultiplayerPlayerState, MultiplayerError> {
        self.admit_player_at(uuid, None)
    }

    /// Admit a player UUID at an optional starting chunk (defaulting to the
    /// saved `ILRG` state for that UUID, or `(0, 0)` otherwise).
    pub fn admit_player_at(
        &mut self,
        uuid: [u8; 16],
        preferred_chunk: Option<ChunkPos>,
    ) -> Result<&MultiplayerPlayerState, MultiplayerError> {
        let default_name = format!(
            "player-{:02x}{:02x}{:02x}{:02x}",
            uuid[0], uuid[1], uuid[2], uuid[3]
        );
        self.admit_player_with_username(uuid, &default_name, preferred_chunk)
    }

    /// Admit a player UUID with an explicit username and optional starting chunk.
    pub fn admit_player_with_username(
        &mut self,
        uuid: [u8; 16],
        username: &str,
        preferred_chunk: Option<ChunkPos>,
    ) -> Result<&MultiplayerPlayerState, MultiplayerError> {
        if !self.allowlist.contains(&uuid) {
            return Err(MultiplayerAdmissionError::UuidNotAllowed.into());
        }
        if self.player_shards.contains_key(&uuid) {
            return Err(MultiplayerAdmissionError::AlreadyActive.into());
        }
        if self.player_shards.len() >= self.max_players {
            return Err(MultiplayerAdmissionError::WorldFull.into());
        }
        if username.is_empty() || username.len() > 16 {
            return Err(MultiplayerError::InvalidIntent(
                "username must be 1..=16 characters",
            ));
        }

        let entity_id = self.next_entity_id;
        self.next_entity_id = self
            .next_entity_id
            .checked_add(1)
            .ok_or(MultiplayerError::Configuration("entity id exhausted"))?;

        let (
            shard_id,
            position,
            actor_position,
            rotation,
            selected_slot,
            health,
            food,
            saturation,
            grounded,
            slots,
            cursor,
            ledger,
        ) = if let Some(saved) = self.saved_players.get(&uuid)
            && preferred_chunk.is_none()
        {
            let pos = saved.motion.map(|m| m.position).unwrap_or([
                f64::from(saved.actor_position.x) + 0.5,
                f64::from(saved.actor_position.y),
                f64::from(saved.actor_position.z) + 0.5,
            ]);
            let actor = saved.actor_position;
            let shard_id = RegionShardId::from_block(actor);
            (
                shard_id,
                pos,
                actor,
                saved.rotation,
                saved.selected_slot,
                saved.health,
                saved.food,
                saved.saturation,
                saved.motion.is_none_or(|m| m.grounded),
                saved.slots,
                saved.cursor,
                saved.ledger,
            )
        } else {
            let target_chunk = preferred_chunk.unwrap_or(ChunkPos { x: 0, z: 0 });
            let shard_id = RegionShardId::from_chunk(target_chunk);
            let shard = ensure_shard(&mut self.shards, shard_id, self.shard_radius)?;
            let center = shard.shard_id.center_chunk();
            let actor = BlockPos {
                x: center.x.saturating_mul(16).saturating_add(8),
                y: 64,
                z: center.z.saturating_mul(16).saturating_add(8),
            };
            let pos = [
                f64::from(actor.x) + 0.5,
                f64::from(actor.y),
                f64::from(actor.z) + 0.5,
            ];
            (
                shard_id,
                pos,
                actor,
                [0.0, 0.0],
                0,
                DEFAULT_PLAYER_HEALTH,
                DEFAULT_PLAYER_FOOD,
                DEFAULT_PLAYER_SATURATION,
                true,
                self.base_slots,
                self.base_cursor,
                self.base_ledger,
            )
        };

        let shard = ensure_shard(&mut self.shards, shard_id, self.shard_radius)?;
        shard.players.push(MultiplayerPlayerState {
            uuid,
            entity_id,
            username: username.to_owned(),
            shard: shard_id,
            position,
            velocity: [0.0; 3],
            actor_position,
            rotation,
            selected_slot,
            health,
            food,
            saturation,
            invulnerable_until_tick: 0,
            fall_start_y: None,
            grounded,
            dead: health <= 0.0,
            slots,
            cursor,
            ledger,
            ticks_stepped: 0,
        });
        self.player_shards.insert(uuid, shard_id);
        self.entity_uuids.insert(entity_id, uuid);
        if self.primary_player_uuid.is_none() {
            self.primary_player_uuid = Some(uuid);
        }
        self.player(&uuid)
            .ok_or(MultiplayerError::Configuration("admitted player missing"))
    }

    pub fn retire_player(&mut self, uuid: [u8; 16]) -> Result<(), MultiplayerError> {
        let Some(shard_id) = self.player_shards.remove(&uuid) else {
            return Err(MultiplayerAdmissionError::PlayerNotFound.into());
        };
        let removed = if let Some(shard) = self.shards.get_mut(&shard_id) {
            let found = shard
                .players
                .iter()
                .position(|player| player.uuid == uuid)
                .map(|pos| shard.players.remove(pos));
            shard.dirty = true;
            found
        } else {
            None
        };
        if let Some(removed_player) = removed {
            self.entity_uuids.remove(&removed_player.entity_id);
            let record = self.stored_record_from_player(&removed_player);
            self.saved_players.insert(uuid, record);
            self.dirty_since_enqueue = true;
        }
        Ok(())
    }

    /// Authoritative melee PvP attack validated by reach (`<= 4.0` blocks),
    /// alive status, and 10-tick invulnerability frames.
    pub fn apply_pvp_attack(
        &mut self,
        attacker_uuid: [u8; 16],
        target_entity_id: i32,
    ) -> Result<CombatEvent, MultiplayerError> {
        let attacker = self
            .player(&attacker_uuid)
            .ok_or(CombatRefusal::AttackerNotFound)?
            .clone();
        if attacker.dead {
            return Err(CombatRefusal::AttackerDead.into());
        }
        let target_uuid = *self
            .entity_uuids
            .get(&target_entity_id)
            .ok_or(CombatRefusal::TargetNotFound)?;
        if target_uuid == attacker_uuid {
            return Err(CombatRefusal::SelfAttack.into());
        }
        let target = self
            .player(&target_uuid)
            .ok_or(CombatRefusal::TargetNotFound)?
            .clone();
        if target.dead {
            return Err(CombatRefusal::TargetDead.into());
        }
        let dx = target.position[0] - attacker.position[0];
        let dy = target.position[1] - attacker.position[1];
        let dz = target.position[2] - attacker.position[2];
        if dx * dx + dy * dy + dz * dz > PVP_REACH_BLOCKS * PVP_REACH_BLOCKS {
            return Err(CombatRefusal::OutOfReach.into());
        }
        if self.world_tick < target.invulnerable_until_tick {
            return Err(CombatRefusal::Invulnerable.into());
        }

        let damage = melee_damage_for_item(
            attacker
                .slots
                .get(usize::from(attacker.selected_slot))
                .copied()
                .flatten(),
        );
        let knockback =
            compute_knockback_vector(attacker.position, attacker.rotation, target.position);
        let invuln_until = self.world_tick.saturating_add(PVP_IFRAME_TICKS);

        let (remaining_health, died, drops, drop_pos) = {
            let target_mut = self
                .player_mut(&target_uuid)
                .ok_or(CombatRefusal::TargetNotFound)?;
            target_mut.health = (target_mut.health - damage).max(0.0);
            target_mut.invulnerable_until_tick = invuln_until;
            target_mut.velocity = knockback;
            let died = target_mut.health <= 0.0;
            let drops = if died {
                target_mut.dead = true;
                drain_player_drops(target_mut)
            } else {
                Vec::new()
            };
            (target_mut.health, died, drops, target_mut.actor_position)
        };
        if let Some(&shard_id) = self.player_shards.get(&target_uuid)
            && let Some(shard) = self.shards.get_mut(&shard_id)
        {
            shard.dirty = true;
        }
        self.dirty_since_enqueue = true;

        if died {
            self.spawn_ground_drops(drop_pos, &drops);
            Ok(CombatEvent::Death {
                victim_uuid: target_uuid,
                victim_entity_id: target_entity_id,
                attacker_uuid: Some(attacker_uuid),
                damage,
                knockback,
                drops,
                source: DamageKind::Melee,
            })
        } else {
            Ok(CombatEvent::Damage {
                victim_uuid: target_uuid,
                victim_entity_id: target_entity_id,
                attacker_uuid: Some(attacker_uuid),
                damage,
                remaining_health,
                knockback,
                source: DamageKind::Melee,
            })
        }
    }

    /// Respawn a dead player back at origin spawn with full health/food/saturation.
    pub fn respawn_player(
        &mut self,
        uuid: [u8; 16],
    ) -> Result<&MultiplayerPlayerState, MultiplayerError> {
        let current_shard_id = *self
            .player_shards
            .get(&uuid)
            .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
        let spawn_shard_id = RegionShardId { rx: 0, rz: 0 };
        let _ = ensure_shard(&mut self.shards, spawn_shard_id, self.shard_radius)?;

        let spawn_actor = BlockPos { x: 8, y: 64, z: 8 };
        let spawn_pos = [
            f64::from(spawn_actor.x) + 0.5,
            f64::from(spawn_actor.y),
            f64::from(spawn_actor.z) + 0.5,
        ];

        let mut player = {
            let shard = self
                .shards
                .get_mut(&current_shard_id)
                .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
            let idx = shard
                .players
                .iter()
                .position(|p| p.uuid == uuid)
                .ok_or(MultiplayerAdmissionError::PlayerNotFound)?;
            if !shard.players[idx].dead {
                return Err(CombatRefusal::NotDead.into());
            }
            shard.dirty = true;
            shard.players.remove(idx)
        };

        player.dead = false;
        player.health = DEFAULT_PLAYER_HEALTH;
        player.food = DEFAULT_PLAYER_FOOD;
        player.saturation = DEFAULT_PLAYER_SATURATION;
        player.fall_start_y = None;
        player.grounded = true;
        player.velocity = [0.0; 3];
        player.invulnerable_until_tick = self.world_tick.saturating_add(PVP_IFRAME_TICKS);
        player.actor_position = spawn_actor;
        player.position = spawn_pos;
        player.shard = spawn_shard_id;

        if let Some(dest) = self.shards.get_mut(&spawn_shard_id) {
            dest.dirty = true;
            dest.players.push(player);
        }
        self.player_shards.insert(uuid, spawn_shard_id);
        self.dirty_since_enqueue = true;
        self.player(&uuid)
            .ok_or(MultiplayerError::Configuration("respawned player missing"))
    }

    /// Execute `/list` or `/time` commands cleanly against the coordinator state.
    pub fn handle_command(
        &mut self,
        caller_uuid: [u8; 16],
        raw_command: &str,
    ) -> Result<String, MultiplayerError> {
        if !self.player_shards.contains_key(&caller_uuid) {
            return Err(MultiplayerAdmissionError::PlayerNotFound.into());
        }
        let trimmed = raw_command.trim().trim_start_matches('/');
        let mut parts = trimmed.split_whitespace();
        let Some(cmd) = parts.next() else {
            return Err(MultiplayerError::InvalidIntent("empty command"));
        };
        match cmd {
            "list" => {
                if parts.next().is_some() {
                    return Err(MultiplayerError::InvalidIntent(
                        "unexpected arguments for /list",
                    ));
                }
                let mut names: Vec<(i32, String)> = self
                    .shards
                    .values()
                    .flat_map(|shard| shard.players.iter())
                    .map(|player| (player.entity_id, player.username.clone()))
                    .collect();
                names.sort_by_key(|(entity_id, _)| *entity_id);
                let joined = names
                    .iter()
                    .map(|(_, name)| name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                Ok(format!(
                    "There are {} of a max of {} players online: {}",
                    names.len(),
                    self.max_players,
                    joined
                ))
            }
            "time" => match parts.next() {
                None => Ok(format!(
                    "The time is {} (world_time={})",
                    self.day_time, self.world_time
                )),
                Some("query") => match parts.next() {
                    None => Ok(format!(
                        "The time is {} (world_time={})",
                        self.day_time, self.world_time
                    )),
                    Some("daytime") | Some("day") if parts.next().is_none() => {
                        Ok(format!("The time is {}", self.day_time.rem_euclid(24_000)))
                    }
                    Some("gametime") if parts.next().is_none() => {
                        Ok(format!("The time is {}", self.world_time))
                    }
                    _ => Err(MultiplayerError::InvalidIntent("invalid /time query")),
                },
                Some("set") => {
                    let Some(arg) = parts.next() else {
                        return Err(MultiplayerError::InvalidIntent("missing /time set value"));
                    };
                    if parts.next().is_some() {
                        return Err(MultiplayerError::InvalidIntent(
                            "unexpected arguments for /time set",
                        ));
                    }
                    let next_time = match arg {
                        "day" => 1_000,
                        "noon" => 6_000,
                        "sunset" => 12_000,
                        "night" => 13_000,
                        "midnight" => 18_000,
                        num => num
                            .parse::<i64>()
                            .ok()
                            .filter(|&v| v >= 0)
                            .map(|v| v % 24_000)
                            .ok_or(MultiplayerError::InvalidIntent("invalid /time set value"))?,
                    };
                    self.day_time = next_time;
                    self.dirty_since_enqueue = true;
                    Ok(format!("Set the time to {}", self.day_time))
                }
                Some("add") => {
                    let Some(arg) = parts.next() else {
                        return Err(MultiplayerError::InvalidIntent("missing /time add value"));
                    };
                    if parts.next().is_some() {
                        return Err(MultiplayerError::InvalidIntent(
                            "unexpected arguments for /time add",
                        ));
                    }
                    let delta = arg
                        .parse::<i64>()
                        .ok()
                        .filter(|&v| v >= 0)
                        .ok_or(MultiplayerError::InvalidIntent("invalid /time add value"))?;
                    self.day_time =
                        (self.day_time.rem_euclid(24_000).saturating_add(delta)) % 24_000;
                    self.dirty_since_enqueue = true;
                    Ok(format!("Set the time to {}", self.day_time))
                }
                Some("freeze") if parts.next().is_none() => {
                    self.daylight_frozen = true;
                    self.dirty_since_enqueue = true;
                    Ok(format!("Daylight cycle frozen at {}", self.day_time))
                }
                Some("resume") if parts.next().is_none() => {
                    self.daylight_frozen = false;
                    self.dirty_since_enqueue = true;
                    Ok(format!("Daylight cycle resumed at {}", self.day_time))
                }
                _ => Err(MultiplayerError::InvalidIntent("invalid /time subcommand")),
            },
            _ => Err(MultiplayerError::InvalidIntent("unsupported command")),
        }
    }

    fn spawn_ground_drops(&mut self, pos: BlockPos, drops: &[StoredStack]) {
        let tick = self.world_tick;
        for &stack in drops {
            if self.base_ground.entries.len() >= MAX_REGION_GROUND_ITEMS {
                break;
            }
            let id = self.base_ground.next_id;
            self.base_ground.next_id = self.base_ground.next_id.saturating_add(1);
            self.base_ground.revision = self.base_ground.revision.saturating_add(1);
            self.base_ground.tick = tick;
            self.base_ground.entries.push(StoredRegionGroundItem {
                id,
                position: pos,
                stack,
                available_at: tick,
            });
        }
    }

    /// Execute one simulation tick in parallel across all active spatially
    /// disjoint region shards using `std::thread::scope`.
    pub fn step_tick(
        &mut self,
        intents: &[PlayerTickIntent],
    ) -> Result<MultiplayerTickReport, MultiplayerError> {
        if let Some(ref writer) = self.async_writer {
            writer.poll_error()?;
        }

        let mut intents_by_shard: BTreeMap<RegionShardId, Vec<PlayerTickIntent>> = BTreeMap::new();
        for &intent in intents {
            let Some(&shard_id) = self.player_shards.get(&intent.player_uuid) else {
                return Err(MultiplayerAdmissionError::PlayerNotFound.into());
            };
            if let Some(pos) = intent.move_to
                && !pos.iter().all(|v| v.is_finite())
            {
                return Err(MultiplayerError::InvalidIntent(
                    "player move position must be finite",
                ));
            }
            if let Some(rot) = intent.rotation
                && (!rot.iter().all(|v| v.is_finite()) || !(-90.0..=90.0).contains(&rot[1]))
            {
                return Err(MultiplayerError::InvalidIntent(
                    "player rotation out of valid range",
                ));
            }
            if let Some(slot) = intent.selected_slot
                && slot >= 9
            {
                return Err(MultiplayerError::InvalidIntent(
                    "selected hotbar slot out of range",
                ));
            }
            intents_by_shard.entry(shard_id).or_default().push(intent);
        }

        let mut shard_refs: Vec<&mut RegionShard> = self.shards.values_mut().collect();
        let shard_count = shard_refs.len();
        let active_shards = shard_count.max(1);
        let max_threads = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        let worker_threads = max_threads.min(active_shards).max(1);
        let batch_size = shard_count.div_ceil(worker_threads).max(1);

        let current_tick = self.world_tick;
        let scoped_results: Vec<Result<ShardStepOutcome, MultiplayerError>> =
            thread::scope(|scope| {
                let mut handles = Vec::with_capacity(worker_threads);
                for chunk in shard_refs.chunks_mut(batch_size) {
                    let intents_ref = &intents_by_shard;
                    handles.push(scope.spawn(move || {
                        let mut out = Vec::with_capacity(chunk.len());
                        for shard in chunk.iter_mut() {
                            let empty: &[PlayerTickIntent] = &[];
                            let shard_intents = intents_ref
                                .get(&shard.shard_id)
                                .map(Vec::as_slice)
                                .unwrap_or(empty);
                            out.push(step_single_shard(shard, shard_intents, current_tick));
                        }
                        out
                    }));
                }
                let mut combined = Vec::with_capacity(shard_count);
                for handle in handles {
                    match handle.join() {
                        Ok(items) => combined.extend(items),
                        Err(_) => {
                            combined.push(Err(MultiplayerError::Storage(
                                AsyncRegionError::WorkerPanicked,
                            )));
                        }
                    }
                }
                combined
            });

        let mut shard_reports = Vec::with_capacity(scoped_results.len());
        let mut migrations = Vec::new();
        let mut combat_events = Vec::new();
        let mut pending_ground_drops = Vec::new();
        let mut total_broken_delta = 0_u64;
        let mut total_placed_delta = 0_u64;
        for item in scoped_results {
            let outcome = item?;
            total_broken_delta =
                total_broken_delta.saturating_add(outcome.delta_budget.broken_delta);
            total_placed_delta =
                total_placed_delta.saturating_add(outcome.delta_budget.placed_delta);
            if outcome.report.edits_applied > 0 || outcome.report.player_state_updated > 0 {
                self.dirty_since_enqueue = true;
            }
            shard_reports.push(outcome.report);
            migrations.extend(outcome.migrated);
            combat_events.extend(outcome.combat_events);
            pending_ground_drops.extend(outcome.ground_drops);
        }
        for (pos, drops) in pending_ground_drops {
            self.spawn_ground_drops(pos, &drops);
        }

        if total_broken_delta > 0 {
            self.base_ledger.destroyed_material = self
                .base_ledger
                .destroyed_material
                .saturating_add(total_broken_delta);
        }
        if total_placed_delta > 0 {
            if self.base_ledger.destroyed_material >= total_placed_delta {
                self.base_ledger.destroyed_material -= total_placed_delta;
            } else {
                let overflow = total_placed_delta - self.base_ledger.destroyed_material;
                self.base_ledger.destroyed_material = 0;
                self.base_ledger.material_budget =
                    self.base_ledger.material_budget.saturating_add(overflow);
            }
        }

        let players_migrated = migrations.len();
        for (mut player, dest_shard_id) in migrations {
            player.shard = dest_shard_id;
            let dest = ensure_shard(&mut self.shards, dest_shard_id, self.shard_radius)?;
            dest.dirty = true;
            dest.players.push(player.clone());
            self.player_shards.insert(player.uuid, dest_shard_id);
            self.dirty_since_enqueue = true;
        }

        self.world_tick = self.world_tick.saturating_add(1);
        self.world_time = self.world_time.saturating_add(1);
        if !self.daylight_frozen {
            self.day_time = (self.day_time.rem_euclid(24_000) + 1) % 24_000;
            self.dirty_since_enqueue = true;
        }
        let checkpoint_enqueued_generation = match self.auto_checkpoint_interval {
            Some(interval)
                if self.dirty_since_enqueue
                    && self.async_writer.is_some()
                    && self.world_tick % interval == 0 =>
            {
                self.enqueue_checkpoint()?
            }
            _ => None,
        };

        Ok(MultiplayerTickReport {
            world_tick: self.world_tick,
            world_time: self.world_time,
            day_time: self.day_time,
            worker_threads_used: worker_threads,
            players_migrated,
            shard_reports,
            combat_events,
            checkpoint_enqueued_generation,
        })
    }

    /// Build a coherent `RegionCheckpointV2` across all dirty/active shards and
    /// enqueue it non-blocking to `AsyncRegionWriter`.
    pub fn enqueue_checkpoint(&mut self) -> Result<Option<u64>, MultiplayerError> {
        let Some(ref writer) = self.async_writer else {
            return Ok(None);
        };
        let generation = writer.next_generation()?;
        let checkpoint = self.capture_checkpoint_v2(generation)?;
        writer.enqueue_v2(checkpoint)?;
        self.dirty_since_enqueue = false;
        for shard in self.shards.values_mut() {
            shard.dirty = false;
        }
        Ok(Some(generation))
    }

    /// Enqueue any dirty world state and wait until `AsyncRegionWriter` durably
    /// syncs the newest pending generation.
    pub fn flush_persistence(&mut self) -> Result<Option<u64>, MultiplayerError> {
        if self.async_writer.is_none() {
            return Ok(None);
        }
        if self.dirty_since_enqueue {
            let _ = self.enqueue_checkpoint()?;
        }
        let Some(ref writer) = self.async_writer else {
            return Ok(None);
        };
        let flushed = writer.flush()?;
        Ok(Some(flushed))
    }

    /// Flush persistence and stop the background `AsyncRegionWriter` thread cleanly.
    pub fn shutdown(mut self) -> Result<Option<u64>, MultiplayerError> {
        if self.dirty_since_enqueue && self.async_writer.is_some() {
            let _ = self.enqueue_checkpoint()?;
        }
        let Some(writer) = self.async_writer.take() else {
            return Ok(None);
        };
        let committed = writer.shutdown()?;
        Ok(Some(committed))
    }

    fn stored_record_from_player(&self, player: &MultiplayerPlayerState) -> StoredPlayerRecord {
        let mut ledger = player.ledger;
        if Some(player.uuid) == self.primary_player_uuid {
            ledger.material_budget = self.base_ledger.material_budget;
            ledger.destroyed_material = self.base_ledger.destroyed_material;
        }
        StoredPlayerRecord {
            player_uuid: player.uuid,
            actor_position: player.actor_position,
            selected_slot: player.selected_slot,
            rotation: player.rotation,
            motion: Some(StoredRegionMotion {
                position: player.position,
                vertical_velocity: player.velocity[1],
                grounded: player.grounded,
                jump_held: false,
                jump_delay: 0,
                crouching: false,
                sprinting: false,
                jump_requested: false,
            }),
            health: player.health,
            food: player.food,
            saturation: player.saturation,
            inventory_max_count: self.base_inventory_max_count,
            slots: player.slots,
            cursor: player.cursor,
            ledger,
        }
    }

    fn capture_checkpoint_v2(
        &self,
        generation: u64,
    ) -> Result<RegionCheckpointV2, MultiplayerError> {
        let primary_uuid = self
            .primary_player_uuid
            .or_else(|| self.player_shards.keys().next().copied())
            .or_else(|| self.allowlist.uuids().into_iter().next());
        let center = primary_uuid
            .and_then(|uuid| self.player(&uuid))
            .map(|p| chunk_position(p.actor_position))
            .or_else(|| self.loaded_checkpoint.as_ref().map(|loaded| loaded.center))
            .unwrap_or(ChunkPos { x: 0, z: 0 });

        let mut players_map: BTreeMap<[u8; 16], StoredPlayerRecord> = self.saved_players.clone();
        for shard in self.shards.values() {
            for player in &shard.players {
                let mut rec = self.stored_record_from_player(player);
                rec.ledger.revision = rec.ledger.revision.max(generation);
                players_map.insert(player.uuid, rec);
            }
        }
        let players: Vec<StoredPlayerRecord> = players_map.into_values().collect();

        let mut merged_deltas: Vec<(BlockPos, BlockState)> = Vec::new();
        let mut world_revision = 0_u64;
        for shard in self.shards.values() {
            world_revision = world_revision.saturating_add(shard.editor.revision());
            merged_deltas.extend(shard.editor.streaming_deltas());
        }
        merged_deltas.sort_by_key(|(pos, _)| (pos.x, pos.y, pos.z));
        let mut deduped: Vec<(BlockPos, BlockState)> = Vec::with_capacity(merged_deltas.len());
        for (pos, state) in merged_deltas {
            if let Some(last) = deduped.last_mut()
                && last.0 == pos
            {
                last.1 = state;
            } else {
                deduped.push((pos, state));
            }
        }
        if deduped.len() > MAX_REGION_DELTAS {
            return Err(MultiplayerError::DeltaLimitExceeded);
        }

        Ok(RegionCheckpointV2 {
            generation,
            seed: SEED,
            center,
            world_revision,
            world_time: self.world_time,
            day_time: self.day_time,
            players,
            containers: self.containers.clone(),
            ground: self.base_ground.clone(),
            block_deltas: deduped,
        })
    }
}

fn build_shard_editor(
    shard_id: RegionShardId,
    shard_radius: i32,
) -> Result<ChunkEditor, MultiplayerError> {
    let center = shard_id.center_chunk();
    let mut streamer =
        OverworldStreamer::new(SEED).map_err(|e| MultiplayerError::Assembly(format!("{e:?}")))?;
    streamer
        .enable_environment_pack(ironleaf_integration::normal_region::STREAMING_OVERWORLD_RADIUS);
    let snapshots = streamer
        .generate_window(center, shard_radius)
        .map_err(|e| MultiplayerError::Assembly(format!("{e:?}")))?;
    Ok(ChunkEditor::new_streaming_overworld(
        center,
        shard_radius,
        snapshots,
    )?)
}

fn ensure_shard(
    shards: &mut BTreeMap<RegionShardId, RegionShard>,
    shard_id: RegionShardId,
    shard_radius: i32,
) -> Result<&mut RegionShard, MultiplayerError> {
    match shards.entry(shard_id) {
        std::collections::btree_map::Entry::Occupied(entry) => Ok(entry.into_mut()),
        std::collections::btree_map::Entry::Vacant(entry) => {
            let editor = build_shard_editor(shard_id, shard_radius)?;
            Ok(entry.insert(RegionShard {
                shard_id,
                editor,
                players: Vec::new(),
                tick: 0,
                dirty: false,
            }))
        }
    }
}

fn melee_damage_for_item(held: Option<StoredStack>) -> f32 {
    let Some(stack) = held else {
        return 1.0;
    };
    let id = stack.item;
    if id == STONE_AXE_ITEM.0 {
        5.0
    } else if id == WOODEN_AXE_ITEM.0 {
        4.0
    } else if id == STONE_PICKAXE_ITEM.0 {
        3.0
    } else if id == STONE_SHOVEL_ITEM.0 {
        2.5
    } else if id == WOODEN_PICKAXE_ITEM.0 || id == WOODEN_SHOVEL_ITEM.0 {
        2.0
    } else {
        1.0
    }
}

fn compute_knockback_vector(
    attacker_pos: [f64; 3],
    attacker_rot: [f32; 2],
    target_pos: [f64; 3],
) -> [f64; 3] {
    let dx = target_pos[0] - attacker_pos[0];
    let dz = target_pos[2] - attacker_pos[2];
    let dist_sq = dx * dx + dz * dz;
    let (nx, nz) = if dist_sq > 1.0e-8 {
        let inv = 1.0 / dist_sq.sqrt();
        (dx * inv, dz * inv)
    } else {
        let yaw_rad = f64::from(attacker_rot[0]).to_radians();
        (-yaw_rad.sin(), yaw_rad.cos())
    };
    [
        nx * KNOCKBACK_HORIZONTAL,
        KNOCKBACK_VERTICAL,
        nz * KNOCKBACK_HORIZONTAL,
    ]
}

fn drain_player_drops(player: &mut MultiplayerPlayerState) -> Vec<StoredStack> {
    let mut drops = Vec::new();
    for slot in &mut player.slots {
        if let Some(stack) = slot.take() {
            drops.push(stack);
        }
    }
    if let Some(cursor) = player.cursor.take() {
        drops.push(cursor);
    }
    drops
}

struct ShardStepOutcome {
    report: ShardStepReport,
    migrated: Vec<(MultiplayerPlayerState, RegionShardId)>,
    delta_budget: ShardDeltaBudget,
    combat_events: Vec<CombatEvent>,
    ground_drops: Vec<(BlockPos, Vec<StoredStack>)>,
}

fn step_single_shard(
    shard: &mut RegionShard,
    intents: &[PlayerTickIntent],
    world_tick: u64,
) -> Result<ShardStepOutcome, MultiplayerError> {
    let mut edits_applied = 0_usize;
    let mut player_state_updated = 0_usize;
    let mut broken_delta = 0_u64;
    let mut placed_delta = 0_u64;
    let mut combat_events = Vec::new();
    let mut ground_drops = Vec::new();

    for intent in intents {
        let Some(player) = shard
            .players
            .iter_mut()
            .find(|p| p.uuid == intent.player_uuid)
        else {
            return Err(MultiplayerAdmissionError::PlayerNotFound.into());
        };
        if player.dead {
            return Err(CombatRefusal::PlayerDead.into());
        }
        let prev_y = player.position[1];
        if let Some(pos) = intent.move_to {
            player.position = pos;
            player.actor_position = BlockPos {
                x: pos[0].floor() as i32,
                y: pos[1].floor() as i32,
                z: pos[2].floor() as i32,
            };
            shard.dirty = true;
            player_state_updated = player_state_updated.saturating_add(1);
        }
        let curr_y = player.position[1];
        if let Some(is_grounded) = intent.grounded {
            if !is_grounded {
                player.fall_start_y = Some(match player.fall_start_y {
                    Some(peak) => peak.max(prev_y.max(curr_y)),
                    None => prev_y.max(curr_y),
                });
            } else if let Some(peak_y) = player.fall_start_y.take() {
                let fall_distance = peak_y - curr_y;
                if fall_distance > FALL_SAFE_DISTANCE {
                    let dmg = (fall_distance - FALL_SAFE_DISTANCE).floor() as f32;
                    if dmg > 0.0 {
                        player.health = (player.health - dmg).max(0.0);
                        player.invulnerable_until_tick =
                            world_tick.saturating_add(PVP_IFRAME_TICKS);
                        shard.dirty = true;
                        player_state_updated = player_state_updated.saturating_add(1);
                        if player.health <= 0.0 {
                            player.dead = true;
                            let drops = drain_player_drops(player);
                            if !drops.is_empty() {
                                ground_drops.push((player.actor_position, drops.clone()));
                            }
                            combat_events.push(CombatEvent::Death {
                                victim_uuid: player.uuid,
                                victim_entity_id: player.entity_id,
                                attacker_uuid: None,
                                damage: dmg,
                                knockback: [0.0; 3],
                                drops,
                                source: DamageKind::Fall,
                            });
                        } else {
                            combat_events.push(CombatEvent::Damage {
                                victim_uuid: player.uuid,
                                victim_entity_id: player.entity_id,
                                attacker_uuid: None,
                                damage: dmg,
                                remaining_health: player.health,
                                knockback: [0.0; 3],
                                source: DamageKind::Fall,
                            });
                        }
                    }
                }
            }
            player.grounded = is_grounded;
        }
        if let Some(rot) = intent.rotation {
            player.rotation = rot;
            shard.dirty = true;
            player_state_updated = player_state_updated.saturating_add(1);
        }
        if let Some(slot) = intent.selected_slot {
            player.selected_slot = slot;
            shard.dirty = true;
            player_state_updated = player_state_updated.saturating_add(1);
        }
        if let Some(action) = intent.action {
            if player.dead {
                return Err(CombatRefusal::PlayerDead.into());
            }
            let command = match action {
                PlayerBlockAction::Break { pos, expected } => BlockCommand {
                    position: pos,
                    expected,
                    replacement: AIR,
                },
                PlayerBlockAction::Place {
                    pos,
                    expected,
                    state,
                } => {
                    if !is_valid_region_block_state(state) {
                        return Err(MultiplayerError::InvalidIntent(
                            "unsupported placement block state",
                        ));
                    }
                    BlockCommand {
                        position: pos,
                        expected,
                        replacement: state,
                    }
                }
            };
            let event = shard.editor.apply(command)?;
            if let BlockOutcome::Applied { previous, current } = event.outcome
                && previous != current
            {
                edits_applied = edits_applied.saturating_add(1);
                shard.dirty = true;
                if is_region_breakable(previous) && !is_region_breakable(current) {
                    broken_delta = broken_delta.saturating_add(1);
                } else if !is_region_breakable(previous) && is_region_breakable(current) {
                    placed_delta = placed_delta.saturating_add(1);
                }
            }
        }
        player.ticks_stepped = player.ticks_stepped.saturating_add(1);
    }

    let mut migrated = Vec::new();
    let mut retained = Vec::with_capacity(shard.players.len());
    for player in shard.players.drain(..) {
        let target_shard = RegionShardId::from_block(player.actor_position);
        if target_shard != shard.shard_id {
            migrated.push((player, target_shard));
        } else {
            retained.push(player);
        }
    }
    shard.players = retained;
    shard.tick = shard.tick.saturating_add(1);

    let players_stepped = intents.len();
    let report = ShardStepReport {
        shard_id: shard.shard_id,
        players_stepped,
        edits_applied,
        player_state_updated,
        editor_revision: shard.editor.revision(),
    };
    Ok(ShardStepOutcome {
        report,
        migrated,
        delta_budget: ShardDeltaBudget {
            broken_delta,
            placed_delta,
        },
        combat_events,
        ground_drops,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::railway_config::RailwayWorldMode;
    use ironleaf_storage::host::region::{RegionStore, RegionStoreError};
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT: AtomicU64 = AtomicU64::new(1);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Result<Self, String> {
            let parent = fs::canonicalize(std::env::temp_dir()).map_err(|e| e.to_string())?;
            for _ in 0..32 {
                let candidate = parent.join(format!(
                    "ironleaf-mp-test-{label}-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&candidate) {
                    Ok(()) => return Ok(Self(candidate)),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e.to_string()),
                }
            }
            Err("exhausted unique temp directory attempts".into())
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn show<E: core::fmt::Debug>(error: E) -> String {
        format!("{error:?}")
    }

    fn find_surface_breakable(
        editor: &ChunkEditor,
        chunk: ChunkPos,
    ) -> Option<(BlockPos, BlockState)> {
        let base_x = chunk.x * 16 + 8;
        let base_z = chunk.z * 16 + 8;
        for y in (1..160).rev() {
            let pos = BlockPos {
                x: base_x,
                y,
                z: base_z,
            };
            if let Ok(state) = editor.block(pos)
                && is_region_breakable(state)
            {
                return Some((pos, state));
            }
        }
        None
    }

    #[test]
    fn multi_uuid_admission_enforces_allowlist_duplicates_and_capacity() -> Result<(), String> {
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let u2_str = "02020202-0202-0202-0202-020202020202";
        let u3_str = "03030303-0303-0303-0303-030303030303";
        let config =
            RailwayConfig::from_uuid_sources(Some(u1_str), Some(&format!("{u2_str},{u3_str}")))
                .map_err(show)?
                .with_world_mode(RailwayWorldMode::OverworldMultiplayer);

        let mut coord = MultiplayerWorldCoordinator::open_with_shard_radius(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            2,
        )
        .map_err(show)?;

        // Unlisted UUID rejected.
        assert!(matches!(
            coord.admit_player([9; 16]),
            Err(MultiplayerError::Admission(
                MultiplayerAdmissionError::UuidNotAllowed
            ))
        ));
        // Allowed UUID 1 and 2 admitted.
        assert_eq!(coord.admit_player([1; 16]).map_err(show)?.uuid, [1; 16]);
        // Duplicate active UUID rejected.
        assert!(matches!(
            coord.admit_player([1; 16]),
            Err(MultiplayerError::Admission(
                MultiplayerAdmissionError::AlreadyActive
            ))
        ));
        assert_eq!(coord.admit_player([2; 16]).map_err(show)?.uuid, [2; 16]);
        // World full at max_players=2.
        assert!(matches!(
            coord.admit_player([3; 16]),
            Err(MultiplayerError::Admission(
                MultiplayerAdmissionError::WorldFull
            ))
        ));
        // Retiring player 1 frees slot for player 3.
        coord.retire_player([1; 16]).map_err(show)?;
        assert_eq!(coord.admit_player([3; 16]).map_err(show)?.uuid, [3; 16]);
        assert_eq!(coord.active_player_count(), 2);
        coord.shutdown().map_err(show)?;
        Ok(())
    }

    #[test]
    fn parallel_sharded_ticks_step_disjoint_regions_and_migrate_players() -> Result<(), String> {
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let u2_str = "02020202-0202-0202-0202-020202020202";
        let u3_str = "03030303-0303-0303-0303-030303030303";
        let config =
            RailwayConfig::from_uuid_sources(Some(u1_str), Some(&format!("{u2_str},{u3_str}")))
                .map_err(show)?
                .with_world_mode(RailwayWorldMode::OverworldMultiplayer);

        let mut coord = MultiplayerWorldCoordinator::open_with_shard_radius(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            16,
        )
        .map_err(show)?;

        coord
            .admit_player_at([1; 16], Some(ChunkPos { x: 0, z: 0 }))
            .map_err(show)?;
        coord
            .admit_player_at([2; 16], Some(ChunkPos { x: 32, z: 0 }))
            .map_err(show)?;
        coord
            .admit_player_at([3; 16], Some(ChunkPos { x: -32, z: 32 }))
            .map_err(show)?;
        assert_eq!(coord.active_shard_count(), 3);

        let shard0 = coord
            .shards
            .get(&RegionShardId { rx: 0, rz: 0 })
            .ok_or("shard 0 missing")?;
        let shard1 = coord
            .shards
            .get(&RegionShardId { rx: 1, rz: 0 })
            .ok_or("shard 1 missing")?;
        let shard2 = coord
            .shards
            .get(&RegionShardId { rx: -1, rz: 1 })
            .ok_or("shard 2 missing")?;
        let (pos0, st0) =
            find_surface_breakable(&shard0.editor, ChunkPos { x: 0, z: 0 }).ok_or("no block 0")?;
        let (pos1, st1) =
            find_surface_breakable(&shard1.editor, ChunkPos { x: 32, z: 0 }).ok_or("no block 1")?;
        let (pos2, st2) = find_surface_breakable(&shard2.editor, ChunkPos { x: -32, z: 32 })
            .ok_or("no block 2")?;

        let report = coord
            .step_tick(&[
                PlayerTickIntent {
                    player_uuid: [1; 16],
                    move_to: Some([8.5, 65.0, 8.5]),
                    grounded: Some(true),
                    rotation: Some([45.0, 0.0]),
                    selected_slot: Some(1),
                    action: Some(PlayerBlockAction::Break {
                        pos: pos0,
                        expected: st0,
                    }),
                },
                PlayerTickIntent {
                    player_uuid: [2; 16],
                    move_to: Some([520.5, 65.0, 8.5]),
                    grounded: Some(true),
                    rotation: None,
                    selected_slot: None,
                    action: Some(PlayerBlockAction::Break {
                        pos: pos1,
                        expected: st1,
                    }),
                },
                PlayerTickIntent {
                    player_uuid: [3; 16],
                    move_to: Some([-504.5, 65.0, 520.5]),
                    grounded: Some(true),
                    rotation: None,
                    selected_slot: None,
                    action: Some(PlayerBlockAction::Break {
                        pos: pos2,
                        expected: st2,
                    }),
                },
            ])
            .map_err(show)?;

        assert_eq!(report.world_tick, 1);
        assert_eq!(report.shard_reports.len(), 3);
        assert_eq!(
            report
                .shard_reports
                .iter()
                .map(|r| r.edits_applied)
                .sum::<usize>(),
            3
        );
        assert_eq!(coord.block_at(pos0), Some(AIR));
        assert_eq!(coord.block_at(pos1), Some(AIR));
        assert_eq!(coord.block_at(pos2), Some(AIR));

        // Move player 1 into shard (0, 1) (chunk z=32 => block z=512).
        let migrate_report = coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: Some([8.5, 65.0, 520.5]),
                grounded: Some(true),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        assert_eq!(migrate_report.players_migrated, 1);
        assert_eq!(coord.active_shard_count(), 4);
        assert_eq!(
            coord.player(&[1; 16]).map(|p| p.shard),
            Some(RegionShardId { rx: 0, rz: 1 })
        );
        coord.shutdown().map_err(show)?;
        Ok(())
    }

    #[test]
    fn async_region_writer_autoloads_ilrg_v1_checkpoints_and_flushes_on_shutdown()
    -> Result<(), String> {
        let dir = TempDir::new("async-save")?;
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let u2_str = "02020202-0202-0202-0202-020202020202";

        // Seed an existing ILRG v1 checkpoint synchronously via RegionStore.
        let (_, bootstrap) = assembly::assemble_overworld_streaming_with_radius(
            1,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
        )?;
        let selected = bootstrap.gameplay().selected_slot();
        let rotation = bootstrap.gameplay().rotation();
        let wear = bootstrap
            .gameplay()
            .host()
            .resource_wear_totals()
            .ok_or("wear totals missing")?;
        let parts = bootstrap.into_session_parts().map_err(show)?;
        let initial_cp =
            assembly::capture_region_checkpoint(1, [1; 16], &parts, selected, rotation, wear)?;
        {
            let (mut store, loaded) = RegionStore::open_or_init(&dir.0).map_err(show)?;
            assert!(loaded.is_none());
            store.commit(&initial_cp).map_err(show)?;
        }

        // Open MultiplayerWorldCoordinator on that directory: auto-loads ILRG v1 gen 1.
        let config = RailwayConfig::from_uuid_sources(Some(u1_str), Some(u2_str))
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
            .with_region_save_dir(Some(dir.0.clone()));
        let mut coord = MultiplayerWorldCoordinator::open_with_shard_radius(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            8,
        )
        .map_err(show)?;
        coord.set_auto_checkpoint_interval(Some(1));
        assert_eq!(coord.loaded_checkpoint().map(|cp| cp.generation), Some(1));
        coord.admit_player([1; 16]).map_err(show)?;
        coord
            .admit_player_at([2; 16], Some(ChunkPos { x: 32, z: 0 }))
            .map_err(show)?;

        let shard0 = coord
            .shards
            .get(&RegionShardId { rx: 0, rz: 0 })
            .ok_or("shard 0 missing")?;
        let (pos0, st0) =
            find_surface_breakable(&shard0.editor, ChunkPos { x: 0, z: 0 }).ok_or("no surface")?;

        let tick1 = coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: None,
                grounded: Some(true),
                rotation: Some([30.0, 10.0]),
                selected_slot: Some(2),
                action: Some(PlayerBlockAction::Break {
                    pos: pos0,
                    expected: st0,
                }),
            }])
            .map_err(show)?;
        assert_eq!(tick1.checkpoint_enqueued_generation, Some(2));

        // Enqueue a follow-up tick and shutdown cleanly (flushing AsyncRegionWriter).
        let _ = coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [2; 16],
                move_to: Some([520.5, 65.0, 8.5]),
                grounded: Some(true),
                rotation: Some([-20.0, 5.0]),
                selected_slot: Some(1),
                action: None,
            }])
            .map_err(show)?;
        let committed_gen = coord.shutdown().map_err(show)?;
        assert_eq!(committed_gen, Some(3));

        // Verify persisted ILRG v2 checkpoint preserves both UUIDs and upgraded V1 data.
        let (store2, loaded2) = RegionStore::load_v2_or_upgrade(&dir.0).map_err(show)?;
        assert_eq!(store2.current_generation(), 3);
        let reloaded = loaded2.ok_or("expected saved ILRG v2 checkpoint")?;
        assert_eq!(reloaded.generation, 3);
        assert_eq!(reloaded.world_time, 2);
        assert_eq!(reloaded.players.len(), 2);
        let p1 = reloaded
            .players
            .iter()
            .find(|p| p.player_uuid == [1; 16])
            .ok_or("player 1 missing in v2")?;
        let p2 = reloaded
            .players
            .iter()
            .find(|p| p.player_uuid == [2; 16])
            .ok_or("player 2 missing in v2")?;
        assert_eq!(p1.selected_slot, 2);
        assert_eq!(p2.selected_slot, 1);
        assert!(
            reloaded
                .block_deltas
                .iter()
                .any(|&(p, s)| p == pos0 && s == AIR)
        );
        drop(store2);

        // Reopen MultiplayerWorldCoordinator on the saved ILRG v2 file and verify per-UUID restore.
        let mut coord2 = MultiplayerWorldCoordinator::open_with_shard_radius(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            8,
        )
        .map_err(show)?;
        assert_eq!(coord2.world_time(), 2);
        assert_eq!(coord2.admit_player([1; 16]).map_err(show)?.selected_slot, 2);
        assert_eq!(coord2.admit_player([2; 16]).map_err(show)?.selected_slot, 1);
        coord2.shutdown().map_err(show)?;
        Ok(())
    }

    #[test]
    fn multiplayer_host_failover_rejects_corrupt_locked_and_disallowed_uuid_saves()
    -> Result<(), String> {
        let u1_str = "01010101-0101-0101-0101-010101010101";

        // 1. Corrupt region.ilrg fails closed without deleting file.
        let corrupt_dir = TempDir::new("failover-corrupt")?;
        let corrupt_file = corrupt_dir.0.join("region.ilrg");
        fs::write(&corrupt_file, b"corrupt-mp-save").map_err(|e| e.to_string())?;
        let corrupt_cfg = RailwayConfig::new(u1_str)
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
            .with_region_save_dir(Some(corrupt_dir.0.clone()));
        assert!(matches!(
            MultiplayerWorldCoordinator::open_with_shard_radius(
                &corrupt_cfg,
                SessionPolicy::Alpha30,
                YardPolicy::Material64,
                1,
                4,
            ),
            Err(MultiplayerError::Storage(AsyncRegionError::Store(err)))
                if matches!(*err, RegionStoreError::Corrupt(_))
        ));
        assert_eq!(
            fs::read(&corrupt_file).map_err(|e| e.to_string())?,
            b"corrupt-mp-save"
        );

        // 2. Concurrent lock fails closed with AlreadyLocked.
        let locked_dir = TempDir::new("failover-lock")?;
        let locked_cfg = RailwayConfig::new(u1_str)
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
            .with_region_save_dir(Some(locked_dir.0.clone()));
        let first = MultiplayerWorldCoordinator::open_with_shard_radius(
            &locked_cfg,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            4,
        )
        .map_err(show)?;
        assert!(matches!(
            MultiplayerWorldCoordinator::open_with_shard_radius(
                &locked_cfg,
                SessionPolicy::Alpha30,
                YardPolicy::Material64,
                1,
                4,
            ),
            Err(MultiplayerError::Storage(AsyncRegionError::Store(err)))
                if matches!(*err, RegionStoreError::AlreadyLocked)
        ));
        first.shutdown().map_err(show)?;

        // 3. Disallowed checkpoint UUID fails closed.
        let mismatch_dir = TempDir::new("failover-uuid")?;
        let (_, bootstrap) = assembly::assemble_overworld_streaming_with_radius(
            1,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
        )?;
        let selected = bootstrap.gameplay().selected_slot();
        let rotation = bootstrap.gameplay().rotation();
        let wear = bootstrap
            .gameplay()
            .host()
            .resource_wear_totals()
            .ok_or("wear totals missing")?;
        let parts = bootstrap.into_session_parts().map_err(show)?;
        let foreign_cp =
            assembly::capture_region_checkpoint(1, [0x44; 16], &parts, selected, rotation, wear)?;
        {
            let (mut store, _) = RegionStore::open_or_init(&mismatch_dir.0).map_err(show)?;
            store.commit(&foreign_cp).map_err(show)?;
        }
        let mismatch_cfg = RailwayConfig::new(u1_str)
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer)
            .with_region_save_dir(Some(mismatch_dir.0.clone()));
        assert!(matches!(
            MultiplayerWorldCoordinator::open_with_shard_radius(
                &mismatch_cfg,
                SessionPolicy::Alpha30,
                YardPolicy::Material64,
                1,
                4,
            ),
            Err(MultiplayerError::Configuration(
                "region checkpoint player UUID disagrees with allowlist"
            ))
        ));
        Ok(())
    }

    #[test]
    fn pvp_reach_iframes_knockback_death_drops_and_respawn() -> Result<(), String> {
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let u2_str = "02020202-0202-0202-0202-020202020202";
        let config = RailwayConfig::from_uuid_sources(Some(u1_str), Some(u2_str))
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer);

        let mut coord = MultiplayerWorldCoordinator::open_with_shard_radius(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            8,
        )
        .map_err(show)?;

        let p1_eid = coord
            .admit_player_with_username([1; 16], "Alice", None)
            .map_err(show)?
            .entity_id;
        let p2_eid = coord
            .admit_player_with_username([2; 16], "Bob", None)
            .map_err(show)?
            .entity_id;
        assert!(p1_eid > 0 && p2_eid > 0 && p1_eid != p2_eid);

        // Move Bob out of reach (> 4.0 blocks) -> OutOfReach.
        coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [2; 16],
                move_to: Some([14.0, 64.0, 8.5]),
                grounded: Some(true),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        assert!(matches!(
            coord.apply_pvp_attack([1; 16], p2_eid),
            Err(MultiplayerError::Combat(CombatRefusal::OutOfReach))
        ));

        // Move Bob within 2.0 blocks of Alice (8.5 -> 10.5) and attack with stone pickaxe (3.0 dmg).
        coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [2; 16],
                move_to: Some([10.5, 64.0, 8.5]),
                grounded: Some(true),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        let hit1 = coord.apply_pvp_attack([1; 16], p2_eid).map_err(show)?;
        match hit1 {
            CombatEvent::Damage {
                damage,
                remaining_health,
                knockback,
                ..
            } => {
                assert_eq!(damage, 3.0);
                assert_eq!(remaining_health, 17.0);
                assert!(knockback[0] > 0.35 && knockback[1] > 0.35);
            }
            _ => return Err("expected CombatEvent::Damage".into()),
        }

        // Immediate follow-up hit during 10-tick i-frames is rejected.
        assert!(matches!(
            coord.apply_pvp_attack([1; 16], p2_eid),
            Err(MultiplayerError::Combat(CombatRefusal::Invulnerable))
        ));

        // Advance 10 ticks per hit until Bob dies (17 -> 14 -> 11 -> 8 -> 5 -> 2 -> 0 = 6 hits).
        let mut final_event = None;
        for _ in 0..6 {
            for _ in 0..10 {
                coord.step_tick(&[]).map_err(show)?;
            }
            final_event = Some(coord.apply_pvp_attack([1; 16], p2_eid).map_err(show)?);
        }
        match final_event {
            Some(CombatEvent::Death {
                victim_uuid,
                attacker_uuid,
                drops,
                ..
            }) => {
                assert_eq!(victim_uuid, [2; 16]);
                assert_eq!(attacker_uuid, Some([1; 16]));
                assert!(!drops.is_empty());
            }
            _ => return Err("expected CombatEvent::Death".into()),
        }
        assert!(
            coord
                .player(&[2; 16])
                .is_some_and(|p| p.dead && p.health == 0.0)
        );
        assert!(matches!(
            coord.apply_pvp_attack([1; 16], p2_eid),
            Err(MultiplayerError::Combat(CombatRefusal::TargetDead))
        ));

        // Respawn restores health, food, saturation, and clears dead flag.
        let respawned = coord.respawn_player([2; 16]).map_err(show)?;
        assert!(!respawned.dead);
        assert_eq!(respawned.health, DEFAULT_PLAYER_HEALTH);
        assert_eq!(respawned.food, DEFAULT_PLAYER_FOOD);
        assert_eq!(respawned.saturation, DEFAULT_PLAYER_SATURATION);

        // Verify /list and /time command handlers.
        let list_msg = coord.handle_command([1; 16], "/list").map_err(show)?;
        assert!(list_msg.contains("2 of a max of 8"));
        assert!(list_msg.contains("Alice, Bob"));
        let set_msg = coord
            .handle_command([1; 16], "/time set noon")
            .map_err(show)?;
        assert_eq!(set_msg, "Set the time to 6000");
        assert_eq!(coord.day_time(), 6000);
        let add_msg = coord
            .handle_command([1; 16], "/time add 500")
            .map_err(show)?;
        assert_eq!(add_msg, "Set the time to 6500");
        Ok(())
    }

    #[test]
    fn fall_damage_applies_above_three_blocks_and_can_kill() -> Result<(), String> {
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let config = RailwayConfig::new(u1_str)
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer);
        let mut coord = MultiplayerWorldCoordinator::open_with_shard_radius(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            4,
        )
        .map_err(show)?;
        coord.admit_player([1; 16]).map_err(show)?;

        // Safe 3.0-block fall causes 0 damage.
        coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: Some([8.5, 67.0, 8.5]),
                grounded: Some(false),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        let safe_land = coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: Some([8.5, 64.0, 8.5]),
                grounded: Some(true),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        assert!(safe_land.combat_events.is_empty());
        assert_eq!(coord.player(&[1; 16]).map(|p| p.health), Some(20.0));

        // 8.0-block fall causes (8 - 3) = 5.0 damage -> 15.0 HP.
        coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: Some([8.5, 72.0, 8.5]),
                grounded: Some(false),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        let hurt_land = coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: Some([8.5, 64.0, 8.5]),
                grounded: Some(true),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        assert_eq!(hurt_land.combat_events.len(), 1);
        assert_eq!(coord.player(&[1; 16]).map(|p| p.health), Some(15.0));

        // 25.0-block fall causes 22.0 damage -> death.
        coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: Some([8.5, 89.0, 8.5]),
                grounded: Some(false),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        let fatal_land = coord
            .step_tick(&[PlayerTickIntent {
                player_uuid: [1; 16],
                move_to: Some([8.5, 64.0, 8.5]),
                grounded: Some(true),
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        assert!(matches!(
            fatal_land.combat_events.as_slice(),
            [CombatEvent::Death {
                source: DamageKind::Fall,
                ..
            }]
        ));
        assert!(
            coord
                .player(&[1; 16])
                .is_some_and(|p| p.dead && p.health == 0.0)
        );
        Ok(())
    }

    #[test]
    fn day_night_cycle_wraps_at_24000_and_time_freeze_resume_work() -> Result<(), String> {
        let u1_str = "01010101-0101-0101-0101-010101010101";
        let config = RailwayConfig::new(u1_str)
            .map_err(show)?
            .with_world_mode(RailwayWorldMode::OverworldMultiplayer);
        let mut coord = MultiplayerWorldCoordinator::open_with_shard_radius(
            &config,
            SessionPolicy::Alpha30,
            YardPolicy::Material64,
            1,
            4,
        )
        .map_err(show)?;
        coord.admit_player([1; 16]).map_err(show)?;

        assert_eq!(
            coord
                .handle_command([1; 16], "/time set sunset")
                .map_err(show)?,
            "Set the time to 12000"
        );
        coord
            .handle_command([1; 16], "/time set 23999")
            .map_err(show)?;
        let report = coord.step_tick(&[]).map_err(show)?;
        assert_eq!(report.day_time, 0);
        assert_eq!(report.world_time, 1);

        coord
            .handle_command([1; 16], "/time freeze")
            .map_err(show)?;
        assert!(coord.daylight_frozen());
        let frozen_tick = coord.step_tick(&[]).map_err(show)?;
        assert_eq!(frozen_tick.day_time, 0);
        assert_eq!(frozen_tick.world_time, 2);

        coord
            .handle_command([1; 16], "/time resume")
            .map_err(show)?;
        assert!(!coord.daylight_frozen());
        let resumed_tick = coord.step_tick(&[]).map_err(show)?;
        assert_eq!(resumed_tick.day_time, 1);
        assert!(
            coord
                .handle_command([1; 16], "/time query")
                .map_err(show)?
                .contains("world_time=3")
        );
        Ok(())
    }
}
