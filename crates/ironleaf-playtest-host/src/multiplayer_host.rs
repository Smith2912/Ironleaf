//! Additive region-sharded multi-player world coordinator with non-blocking
//! `AsyncRegionWriter` persistence and `ILRG v1` auto-load compatibility.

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
        AIR, OverworldStreamer, STREAMING_OVERWORLD_RADIUS, is_region_breakable,
        is_valid_region_block_state,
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
        MAX_REGION_DELTAS, REGION_INVENTORY_SLOTS, RegionCheckpointV1, StoredRegionGround,
        StoredRegionLedger, StoredRegionMotion,
    },
};
use ironleaf_world::chunk_position;
use std::{collections::BTreeMap, thread};

const SEED: i64 = 0;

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
    pub rotation: Option<[f32; 2]>,
    pub selected_slot: Option<u8>,
    pub action: Option<PlayerBlockAction>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MultiplayerPlayerState {
    pub uuid: [u8; 16],
    pub shard: RegionShardId,
    pub position: [f64; 3],
    pub actor_position: BlockPos,
    pub rotation: [f32; 2],
    pub selected_slot: u8,
    pub ticks_stepped: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShardStepReport {
    pub shard_id: RegionShardId,
    pub players_stepped: usize,
    pub edits_applied: usize,
    pub player_state_updated: usize,
    pub editor_revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiplayerTickReport {
    pub world_tick: u64,
    pub worker_threads_used: usize,
    pub players_migrated: usize,
    pub shard_reports: Vec<ShardStepReport>,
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
    Storage(AsyncRegionError),
    Edit(EditError),
    InvalidIntent(&'static str),
    DeltaLimitExceeded,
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
    shards: BTreeMap<RegionShardId, RegionShard>,
    player_shards: BTreeMap<[u8; 16], RegionShardId>,
    primary_player_uuid: Option<[u8; 16]>,
    loaded_checkpoint: Option<RegionCheckpointV1>,
    base_ledger: StoredRegionLedger,
    base_slots: [Option<StoredStack>; REGION_INVENTORY_SLOTS],
    base_cursor: Option<StoredStack>,
    base_ground: StoredRegionGround,
    base_inventory_max_count: u32,
    base_motion: Option<StoredRegionMotion>,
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
                let (writer, loaded) = AsyncRegionWriter::open_or_init(save_dir)?;
                if let Some(ref checkpoint) = loaded {
                    if !config.allows_uuid(&checkpoint.player_uuid) {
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

        let (
            primary_player_uuid,
            base_ledger,
            base_slots,
            base_cursor,
            base_ground,
            base_inventory_max_count,
            base_motion,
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
            (
                Some(checkpoint.player_uuid),
                checkpoint.ledger,
                checkpoint.slots,
                checkpoint.cursor,
                checkpoint.ground.clone(),
                checkpoint.inventory_max_count,
                checkpoint.motion,
            )
        } else {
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
            (
                None,
                ledger,
                slots,
                None,
                StoredRegionGround {
                    revision: 0,
                    tick: 0,
                    next_id: 1,
                    entries: Vec::new(),
                },
                profile.resource_stack_limit(),
                None,
            )
        };

        Ok(Self {
            allowlist: config.multi_membership().clone(),
            yard_policy,
            shard_radius,
            max_players,
            auto_checkpoint_interval: None,
            world_tick: 0,
            shards,
            player_shards: BTreeMap::new(),
            primary_player_uuid,
            loaded_checkpoint,
            base_ledger,
            base_slots,
            base_cursor,
            base_ground,
            base_inventory_max_count,
            base_motion,
            async_writer,
            dirty_since_enqueue: false,
        })
    }

    pub fn set_auto_checkpoint_interval(&mut self, interval_ticks: Option<u64>) {
        self.auto_checkpoint_interval = interval_ticks.filter(|&v| v > 0);
    }

    pub fn loaded_checkpoint(&self) -> Option<&RegionCheckpointV1> {
        self.loaded_checkpoint.as_ref()
    }

    pub fn world_tick(&self) -> u64 {
        self.world_tick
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
    /// loaded checkpoint center for the primary UUID, or `(0, 0)` otherwise).
    pub fn admit_player_at(
        &mut self,
        uuid: [u8; 16],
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

        let (shard_id, position, actor_position, rotation, selected_slot) =
            if let Some(ref checkpoint) = self.loaded_checkpoint
                && checkpoint.player_uuid == uuid
                && preferred_chunk.is_none()
            {
                let pos = checkpoint.motion.map(|m| m.position).unwrap_or([
                    f64::from(checkpoint.actor_position.x) + 0.5,
                    f64::from(checkpoint.actor_position.y),
                    f64::from(checkpoint.actor_position.z) + 0.5,
                ]);
                let actor = checkpoint.actor_position;
                let shard_id = RegionShardId::from_block(actor);
                (
                    shard_id,
                    pos,
                    actor,
                    checkpoint.rotation,
                    checkpoint.selected_slot,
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
                (shard_id, pos, actor, [0.0, 0.0], 0)
            };

        let shard = ensure_shard(&mut self.shards, shard_id, self.shard_radius)?;
        shard.players.push(MultiplayerPlayerState {
            uuid,
            shard: shard_id,
            position,
            actor_position,
            rotation,
            selected_slot,
            ticks_stepped: 0,
        });
        self.player_shards.insert(uuid, shard_id);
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
        if let Some(shard) = self.shards.get_mut(&shard_id) {
            shard.players.retain(|player| player.uuid != uuid);
            shard.dirty = true;
            self.dirty_since_enqueue = true;
        }
        Ok(())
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
                            out.push(step_single_shard(shard, shard_intents));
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
            worker_threads_used: worker_threads,
            players_migrated,
            shard_reports,
            checkpoint_enqueued_generation,
        })
    }

    /// Build a coherent `RegionCheckpointV1` across all dirty/active shards and
    /// enqueue it non-blocking to `AsyncRegionWriter`.
    pub fn enqueue_checkpoint(&mut self) -> Result<Option<u64>, MultiplayerError> {
        let Some(ref writer) = self.async_writer else {
            return Ok(None);
        };
        let generation = writer.next_generation()?;
        let checkpoint = self.capture_checkpoint(generation)?;
        writer.enqueue(checkpoint)?;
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

    fn capture_checkpoint(&self, generation: u64) -> Result<RegionCheckpointV1, MultiplayerError> {
        let primary_uuid = self
            .primary_player_uuid
            .or_else(|| self.player_shards.keys().next().copied())
            .or_else(|| self.allowlist.uuids().into_iter().next())
            .ok_or(MultiplayerError::Configuration(
                "no player UUID available for region checkpoint",
            ))?;
        let primary_player = self.player(&primary_uuid);
        let (center, actor_position, selected_slot, rotation, motion) =
            if let Some(player) = primary_player {
                let c = chunk_position(player.actor_position);
                let motion = Some(StoredRegionMotion {
                    position: player.position,
                    vertical_velocity: 0.0,
                    grounded: true,
                    jump_held: false,
                    jump_delay: 0,
                    crouching: false,
                    sprinting: false,
                    jump_requested: false,
                });
                (
                    c,
                    player.actor_position,
                    player.selected_slot,
                    player.rotation,
                    motion,
                )
            } else if let Some(ref loaded) = self.loaded_checkpoint {
                (
                    loaded.center,
                    loaded.actor_position,
                    loaded.selected_slot,
                    loaded.rotation,
                    loaded.motion,
                )
            } else {
                let actor = BlockPos { x: 8, y: 64, z: 8 };
                (
                    ChunkPos { x: 0, z: 0 },
                    actor,
                    0,
                    [0.0, 0.0],
                    self.base_motion,
                )
            };

        let mut merged_deltas: Vec<(BlockPos, BlockState)> = Vec::new();
        let mut world_revision = 0_u64;
        for shard in self.shards.values() {
            world_revision = world_revision.saturating_add(shard.editor.revision());
            merged_deltas.extend(shard.editor.streaming_deltas());
        }
        merged_deltas.sort_by_key(|(pos, _)| (pos.x, pos.y, pos.z));
        // Deduplicate preserving the last entry for identical positions.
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

        let mut ledger = self.base_ledger;
        ledger.revision = ledger.revision.max(generation);

        Ok(RegionCheckpointV1 {
            generation,
            seed: SEED,
            center,
            world_revision,
            player_uuid: primary_uuid,
            actor_position,
            selected_slot,
            rotation,
            motion,
            inventory_max_count: self.base_inventory_max_count,
            slots: self.base_slots,
            cursor: self.base_cursor,
            ground: self.base_ground.clone(),
            ledger,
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

struct ShardStepOutcome {
    report: ShardStepReport,
    migrated: Vec<(MultiplayerPlayerState, RegionShardId)>,
    delta_budget: ShardDeltaBudget,
}

fn step_single_shard(
    shard: &mut RegionShard,
    intents: &[PlayerTickIntent],
) -> Result<ShardStepOutcome, MultiplayerError> {
    let mut edits_applied = 0_usize;
    let mut player_state_updated = 0_usize;
    let mut broken_delta = 0_u64;
    let mut placed_delta = 0_u64;

    for intent in intents {
        let Some(player) = shard
            .players
            .iter_mut()
            .find(|p| p.uuid == intent.player_uuid)
        else {
            return Err(MultiplayerAdmissionError::PlayerNotFound.into());
        };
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
                rotation: None,
                selected_slot: None,
                action: None,
            }])
            .map_err(show)?;
        let committed_gen = coord.shutdown().map_err(show)?;
        assert_eq!(committed_gen, Some(3));

        // Verify persisted ILRG v1 checkpoint via synchronous RegionStore AND assembly restore.
        let (store2, loaded2) = RegionStore::open_or_init(&dir.0).map_err(show)?;
        assert_eq!(store2.current_generation(), 3);
        let reloaded = loaded2.ok_or("expected saved ILRG v1 checkpoint")?;
        assert_eq!(reloaded.generation, 3);
        assert_eq!(reloaded.selected_slot, 2);
        assert!(
            reloaded
                .block_deltas
                .iter()
                .any(|&(p, s)| p == pos0 && s == AIR)
        );
        drop(store2);

        let (_exchange, restored) =
            assembly::assemble_overworld_streaming_from_checkpoint_with_radius(
                &reloaded,
                1,
                SessionPolicy::Alpha30,
                YardPolicy::Material64,
            )?;
        assert_eq!(restored.gameplay().selected_slot(), 2);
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
}
