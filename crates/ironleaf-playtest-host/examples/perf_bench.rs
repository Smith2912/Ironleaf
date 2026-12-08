//! Deterministic baseline and regression benchmark harness for Ironleaf Overworld streaming.
//!
//! Measures all 7 hard KPIs in `--release` without modifying any workspace state, network
//! sockets, or disk saves:
//! 1. `gen_chunk_ms`      - single-threaded `generate_base_chunk` & parallel `generate_window((0,0), 8)`
//! 2. `chunk_ram_kb`      - resident chunk footprint across the 289-chunk 17x17 window
//! 3. `block_read_ns`     - random resident `editor.block(pos)` latency over 100k queries
//! 4. `chunk_wire_bytes`  - mean raw wire bytes/chunk & simulated 17-chunk shift wire bytes
//! 5. `chunk_encode_us`   - microseconds/chunk to project & encode (`stage_single_editor_chunk` & parallel batch)
//! 6. `shift17_drain_ms`  - end-to-end 17-chunk border-shift generate + stream + drain latency
//! 7. `tick_mspt_us`      - microseconds per active gameplay tick (`connection.step()`)
//! 8. Multi-player soak   - 10/50/100 concurrent active players sharing 25x25 Overworld
//!
//! Pass `--check-perf` to enforce Ironleaf Performance Standard regression gates.
#![forbid(unsafe_code)]

use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    hint::black_box,
    mem::size_of,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use ironleaf_host::{
    candidate_bootstrap::{
        BootstrapLimits, BootstrapSpec, CandidateBootstrap, MAXIMUM_BOOTSTRAP_BYTES,
    },
    candidate_chunk::CandidateChunkLimits,
    diagnostic_connection::{BoundedConnection, DiagnosticProgress},
    gameplay_slice::{GameplayMapping, GameplaySliceLimits, ToolProjection},
    session_custody::PLAYER_CUSTODY_SLOTS,
    slice::SliceHost,
};
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    loading_chunk::{
        CHUNK_CELLS, CHUNK_COMPARISONS, MAXIMUM_CHUNK_BYTES, render_loading_neighbors,
    },
    mining_resources::{MiningResources, ResourceView},
    normal_region::{
        AIR, GRASS, OverworldStreamer, STREAMING_OVERWORLD_RADIUS, region_block_light_props,
        stage_editor_chunks_parallel, stage_single_editor_chunk, stage_single_editor_chunk_cached,
        stage_single_editor_chunk_compressed_with_real_light,
    },
    resource_custody::ResourceSessionSnapshot,
    section_projection::ProjectionCredits,
};
use ironleaf_java::{
    bootstrap_state::{BootstrapState, BootstrapStateLimits, decode_state},
    configuration::ConfigurationLimits,
    configuration_exchange::{ConfigurationExchange, ExchangeLimits},
    configuration_nested::NestedLimits,
    core_profile::CandidateCoreProfile,
    driver::{BoundedTransport, CandidateTransport, ReadResult, TransportFault, WriteResult},
    gameplay::{self, ClientboundGameplay, GameplayLimits, ServerboundGameplay},
    gameplay_inventory::InventoryLimits,
    teleport::{self, TeleportAccept, TeleportLimits},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_nbt::NbtLimits;
use ironleaf_playtest_host::{
    assembly::{resource_yard_config_for, resource_yard_motion_profile},
    yard_policy::YardPolicy,
};
use ironleaf_session_policy::SessionPolicy;
use ironleaf_sim::{
    ground_items::GroundItems,
    ground_locomotion::MAXIMUM_FULL_BLOCK_QUERIES,
    inventory::{Inventory, ItemId, Stack},
    player_motion::{MotionProfile, PlayerMotionState},
    survival_mechanics::SurvivalVitals,
};
use ironleaf_wire::frame::{
    FrameLimits, decode_uncompressed, encode_compressed, encode_uncompressed,
};
use ironleaf_world::LocalBlockPos;

const SEED: i64 = 0;
const SINGLE_GEN_SAMPLES: usize = 25;
const PARALLEL_WINDOW_ITERS: usize = 2;
const BLOCK_READ_QUERIES: usize = 100_000;
const BLOCK_READ_ROUNDS: usize = 3;
const ENCODE_ITERS: usize = 3;
const ACTIVE_MOVE_TICKS: usize = 100;
const IDLE_STEP_TICKS: usize = 500;
const SOAK_WARMUP_TICKS: usize = 6;
const SOAK_TICKS: usize = 50;
const MULTIPLAYER_TIERS: [usize; 3] = [10, 50, 100];
const SOAK_MOBS_COUNT: usize = 64;

const GATE_MAX_CHUNK_RAM_KB: f64 = 16.0;
const GATE_MAX_COMPRESSED_WIRE_BYTES: f64 = 2500.0;
const GATE_MAX_GEN_PARALLEL_MS: f64 = 0.65;
const GATE_MAX_BLOCK_READ_NS: f64 = 80.0;
const GATE_MAX_100P_TICK_MS: f64 = 5.0;
const GATE_MAX_100P_MOBS_TICK_MS: f64 = 2.0;
const GATE_MAX_100P_MOBS_RAM_MB: f64 = 256.0;

fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[derive(Default)]
struct Trace {
    input: VecDeque<Vec<u8>>,
    output: Vec<u8>,
    fail: bool,
    cap: usize,
}

struct Script(Rc<RefCell<Trace>>);

impl CandidateTransport for Script {
    fn read(&mut self, dst: &mut [u8]) -> Result<ReadResult, TransportFault> {
        let mut trace = self.0.borrow_mut();
        let Some(mut bytes) = trace.input.pop_front() else {
            return Ok(ReadResult::Pending);
        };
        let n = dst.len().min(bytes.len());
        dst[..n].copy_from_slice(&bytes[..n]);
        bytes.drain(..n);
        if !bytes.is_empty() {
            trace.input.push_front(bytes);
        }
        Ok(ReadResult::Bytes(n))
    }

    fn write(&mut self, src: &[u8]) -> Result<WriteResult, TransportFault> {
        let mut trace = self.0.borrow_mut();
        if trace.fail {
            return Err(TransportFault);
        }
        let n = src.len().min(trace.cap);
        if n == 0 {
            return Ok(WriteResult::Pending);
        }
        trace.output.extend_from_slice(&src[..n]);
        Ok(WriteResult::Bytes(n))
    }
}

impl BoundedTransport for Script {
    fn stage_shutdown(&mut self, _: &[u8]) -> Result<(), TransportFault> {
        Ok(())
    }

    fn write_shutdown(&mut self, bytes: &[u8]) -> Result<WriteResult, TransportFault> {
        self.write(bytes)
    }

    fn begin_play(&mut self) -> Result<(), TransportFault> {
        Ok(())
    }

    fn before_action(&mut self) -> Result<(), TransportFault> {
        Ok(())
    }
}

fn frame(id: i32, bytes: &[u8]) -> Result<Vec<u8>, String> {
    encode_uncompressed(
        id,
        bytes,
        FrameLimits {
            maximum_body_bytes: 4096,
            maximum_length_prefix_bytes: 3,
        },
    )
    .map_err(show)
}

fn pump(connection: &mut BoundedConnection<Script>) -> Result<(), String> {
    for _ in 0..8192 {
        if matches!(
            connection.poll().map_err(show)?,
            DiagnosticProgress::Pending
        ) && connection.diagnostics().buffered_input_bytes == 0
            && connection.observation().pending_output_bytes == 0
            && connection.bootstrap().gameplay().queued_outputs() == 0
        {
            return Ok(());
        }
    }
    Err("bounded scripted pump exhausted".into())
}

fn reply_pending_keepalive(
    connection: &mut BoundedConnection<Script>,
    trace: &Rc<RefCell<Trace>>,
) -> Result<(), String> {
    for _ in 0..4 {
        let obs = connection.observation();
        if obs.keepalives_issued <= obs.keepalives_accepted || trace.borrow().fail {
            break;
        }
        let id = i64::from(obs.keepalives_issued);
        let bytes = frame(0x1c, &id.to_be_bytes())?;
        trace.borrow_mut().input.push_back(bytes);
        pump(connection)?;
    }
    Ok(())
}

fn inject(
    connection: &mut BoundedConnection<Script>,
    trace: &Rc<RefCell<Trace>>,
    id: i32,
    bytes: &[u8],
    fragment: bool,
) -> Result<(), String> {
    let bytes = frame(id, bytes)?;
    if fragment {
        trace
            .borrow_mut()
            .input
            .extend(bytes.into_iter().map(|b| vec![b]));
    } else {
        trace.borrow_mut().input.push_back(bytes);
    }
    pump(connection)?;
    reply_pending_keepalive(connection, trace)
}

fn step(connection: &mut BoundedConnection<Script>) -> Result<(), String> {
    connection.tick().map_err(show)?;
    pump(connection)
}

fn send_fast(
    connection: &mut BoundedConnection<Script>,
    trace: &Rc<RefCell<Trace>>,
    packet: ServerboundGameplay,
) -> Result<(), String> {
    let bytes = gameplay::encode_serverbound(
        &packet,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    inject(connection, trace, packet.id(), bytes.as_bytes(), false)
}

fn drain_framed_output(trace: &Rc<RefCell<Trace>>) -> Result<Vec<(i32, Vec<u8>)>, String> {
    let limits = FrameLimits {
        maximum_body_bytes: 131_072,
        maximum_length_prefix_bytes: 5,
    };
    let mut out = Vec::new();
    let mut borrowed = trace.borrow_mut();
    while let Some(frame) = decode_uncompressed(&borrowed.output, limits).map_err(show)? {
        let id = frame.id;
        let payload = frame.payload.to_vec();
        let consumed = frame.consumed;
        borrowed.output.drain(..consumed);
        out.push((id, payload));
    }
    Ok(out)
}

fn stream_play_batches_until_idle(
    conn: &mut BoundedConnection<Script>,
    trace: &Rc<RefCell<Trace>>,
) -> Result<Vec<(i32, Vec<u8>)>, String> {
    let mut collected = Vec::new();
    for round in 0..64 {
        pump(conn).map_err(|e| format!("stream_play round {round} pump: {e}"))?;
        reply_pending_keepalive(conn, trace)?;
        let packets = drain_framed_output(trace)?;
        let ack_needed = packets.iter().any(|(id, _)| *id == 0x0b);
        collected.extend(packets);
        if !ack_needed {
            break;
        }
        inject(conn, trace, 0x0b, &1_f32.to_be_bytes(), false)
            .map_err(|e| format!("stream_play round {round} 0x0b: {e}"))?;
    }
    Ok(collected)
}

fn base_context() -> FlatContext {
    FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: -64,
        maximum_y: 319,
    }
}

fn yard_mapping() -> GameplayMapping {
    GameplayMapping {
        default_state: BlockState(2),
        fill_state: BlockState(9),
        default_id: 0,
        fill_id: 14,
        item: ItemId(23),
        item_id: 62,
    }
}

fn stone_pickaxe_tool() -> ToolProjection {
    ToolProjection {
        item: ItemId(24),
        item_id: ToolProjection::STONE_PICKAXE_26_3_ITEM_ID,
        durability: 131,
    }
}

fn bootstrap_limits() -> BootstrapLimits {
    BootstrapLimits {
        maximum_bytes: MAXIMUM_BOOTSTRAP_BYTES,
        chunk: CandidateChunkLimits {
            maximum_output_bytes: 131_072,
            maximum_cells: CHUNK_CELLS,
            maximum_comparisons: CHUNK_COMPARISONS,
        },
        gameplay: GameplaySliceLimits {
            gameplay: GameplayLimits {
                maximum_payload_bytes: 64,
            },
            inventory: InventoryLimits {
                maximum_payload_bytes: 512,
            },
        },
    }
}

fn projection_budget() -> ProjectionCredits {
    ProjectionCredits {
        cells: CHUNK_CELLS,
        comparisons: CHUNK_COMPARISONS,
    }
}

fn core_exchange() -> Result<ConfigurationExchange, String> {
    ConfigurationExchange::new_core_profile(ExchangeLimits {
        frame: FrameLimits {
            maximum_body_bytes: 4096,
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
    })
    .map_err(show)
}

fn region_spawn(editor: &ChunkEditor) -> Option<BlockPos> {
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

fn assemble_streaming_overworld(
    editor: ChunkEditor,
    policy: SessionPolicy,
    yard_policy: YardPolicy,
) -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    let spawn = region_spawn(&editor).ok_or("Streaming overworld has no supported seam spawn")?;
    let mapping = yard_mapping();
    let mut starter_inventory = Inventory::new(1, 1, 8).map_err(show)?;
    starter_inventory
        .set_slot(0, Some(Stack::new(mapping.item, 8).map_err(show)?))
        .map_err(show)?;
    let context = base_context();
    let host = SliceHost::new_player_custody(
        (
            editor,
            ActorState {
                position: spawn,
                inventory: starter_inventory,
            },
        ),
        context,
        mapping.fill_state,
        mapping.item,
    )
    .map_err(show)?;

    let config = resource_yard_config_for(yard_policy)?.for_full_depth_region(host.editor());
    let mut parts = host.into_motion_session_parts().map_err(show)?;
    parts.actor.inventory = Inventory::new(
        PLAYER_CUSTODY_SLOTS,
        PLAYER_CUSTODY_SLOTS,
        config.profile().resource_stack_limit(),
    )
    .map_err(show)?;
    let ground = GroundItems::new(config.maximum_ground_items(), config.maximum_ground_units())
        .map_err(show)?;
    let ledger = MiningResources::fresh(
        config.profile(),
        ResourceView {
            editor: &parts.editor,
            inventory: &parts.actor.inventory,
            cursor: parts.cursor.cursor(),
            ground: ground.items(),
        },
    )
    .map_err(show)?;
    parts.resources = Some(ResourceSessionSnapshot::capture(&ground, &ledger).map_err(show)?);
    let motion_profile = resource_yard_motion_profile()?;
    let host = SliceHost::restore_region_resource_mode(
        parts,
        context,
        config,
        Some((motion_profile, 0)),
        0,
        0,
    )
    .map_err(show)?
    .with_policy(policy)
    .map_err(show)?;
    let bootstrap = CandidateBootstrap::new_resource_motion(
        host,
        mapping,
        stone_pickaxe_tool(),
        BootstrapSpec {
            player_id: 1,
            seed: SEED,
            sea_level: 63,
        },
        bootstrap_limits(),
        &mut projection_budget(),
    )
    .map_err(show)?;
    Ok((core_exchange()?, bootstrap))
}

fn drive_overworld_to_play(
    exchange: ConfigurationExchange,
    bootstrap: CandidateBootstrap,
) -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let trace = Rc::new(RefCell::new(Trace {
        cap: 4096,
        ..Trace::default()
    }));
    let mut conn = BoundedConnection::new_bounded(
        Script(trace.clone()),
        exchange,
        bootstrap,
        Instant::now()
            + Duration::from_secs(SessionPolicy::Alpha30.whole_seconds().saturating_sub(1)),
    )
    .map_err(show)?;
    pump(&mut conn)?;
    inject(
        &mut conn,
        &trace,
        7,
        b"\x01\x09minecraft\x04core\x0426.3",
        false,
    )?;
    inject(&mut conn, &trace, 3, &[], false)?;
    let pending = conn
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("missing initial overworld teleport")?;
    let rot = conn.bootstrap().gameplay().rotation();
    let ack = teleport::encode_accept(
        TeleportAccept {
            id: pending.id(),
            position: pending.position(),
            yaw: rot[0],
            pitch: rot[1],
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    inject(&mut conn, &trace, 0, ack.as_bytes(), false)?;
    inject(&mut conn, &trace, 0x2c, &[], false)?;
    for _ in 0..9 {
        if conn.bootstrap().batch_received() {
            break;
        }
        inject(&mut conn, &trace, 0x0b, &1_f32.to_be_bytes(), false)?;
    }
    if !conn.bootstrap().batch_received() || !conn.bootstrap().ready_for_actions() {
        return Err("overworld bootstrap did not become ready for actions".into());
    }
    let _ = drain_framed_output(&trace)?;
    step(&mut conn)?;
    reply_pending_keepalive(&mut conn, &trace)?;
    if !conn.observation().play_started {
        return Err("overworld play did not start".into());
    }
    Ok((conn, trace))
}

struct MultiPlayerTierStats {
    players: usize,
    total_ram_mb: f64,
    session_ram_mb: f64,
    tick_ms: f64,
    fanout_kb_per_tick: f64,
    cached_chunk_hits: usize,
}

struct MockPlayerSession {
    motion: PlayerMotionState,
    _inventory: Inventory,
    chunk: ChunkPos,
    outbound_ring: Vec<u8>,
    pending_chunks: VecDeque<ChunkPos>,
    seq: i32,
}

impl MockPlayerSession {
    fn estimated_heap_bytes(&self) -> usize {
        self.outbound_ring.capacity()
            + self.pending_chunks.capacity() * size_of::<ChunkPos>()
            + std::mem::size_of_val(self._inventory.slots())
    }
}

fn find_valid_player_spawns(editor: &ChunkEditor, target: usize) -> Vec<BlockPos> {
    let mut spawns = Vec::with_capacity(target);
    let mut z = -64_i32;
    while z <= 64 && spawns.len() < target {
        let mut x = -64_i32;
        while x <= 64 && spawns.len() < target {
            for y in (-63..318).rev() {
                let clear = [x, x + 1].into_iter().all(|cx| {
                    editor
                        .block(BlockPos { x: cx, y: y - 1, z })
                        .is_ok_and(|s| s != AIR)
                        && editor.block(BlockPos { x: cx, y, z }) == Ok(AIR)
                        && editor.block(BlockPos { x: cx, y: y + 1, z }) == Ok(AIR)
                });
                if clear {
                    spawns.push(BlockPos { x, y, z });
                    break;
                }
            }
            x += 4;
        }
        z += 4;
    }
    spawns
}

fn run_multiplayer_soak(
    editor: &ChunkEditor,
    profile: &CandidateCoreProfile,
    motion_profile: MotionProfile,
    compressed_cache: &BTreeMap<ChunkPos, Arc<[u8]>>,
    compressed_cache_bytes: usize,
    spawns: &[BlockPos],
    player_count: usize,
) -> Result<MultiPlayerTierStats, String> {
    if spawns.is_empty() || compressed_cache.is_empty() {
        return Err("missing spawns or compressed chunk cache for multiplayer soak".into());
    }
    let chunk_keys: Vec<ChunkPos> = compressed_cache.keys().copied().collect();
    let mut sessions = Vec::with_capacity(player_count);
    for idx in 0..player_count {
        let spawn = spawns[idx % spawns.len()];
        let pos = [
            f64::from(spawn.x) + 0.5,
            f64::from(spawn.y),
            f64::from(spawn.z) + 0.5,
        ];
        let motion = PlayerMotionState::new(motion_profile, pos, 0, |cell| {
            editor.block(cell).ok().map(|s| s != AIR)
        })
        .map_err(show)?;
        let inventory =
            Inventory::new(PLAYER_CUSTODY_SLOTS, PLAYER_CUSTODY_SLOTS, 64).map_err(show)?;
        let chunk = ChunkPos {
            x: spawn.x.div_euclid(16),
            z: spawn.z.div_euclid(16),
        };
        let mut pending_chunks = VecDeque::with_capacity(25);
        pending_chunks.push_back(chunk);
        sessions.push(MockPlayerSession {
            motion,
            _inventory: inventory,
            chunk,
            outbound_ring: Vec::with_capacity(4096),
            pending_chunks,
            seq: 1,
        });
    }

    let session_bytes: usize = sessions
        .iter()
        .map(|s| size_of::<MockPlayerSession>() + s.estimated_heap_bytes())
        .sum();
    let total_ram_bytes = editor
        .resident_memory_bytes()
        .saturating_add(compressed_cache_bytes)
        .saturating_add(session_bytes);
    let session_ram_mb = (session_bytes as f64) / (1024.0 * 1024.0);
    let total_ram_mb = (total_ram_bytes as f64) / (1024.0 * 1024.0);

    let gp_limits = GameplayLimits {
        maximum_payload_bytes: 64,
    };

    let mut run_ticks = |ticks: usize, start_tick: usize| -> Result<(usize, usize), String> {
        let mut total_wire_bytes = 0_usize;
        let mut cached_hits = 0_usize;
        for step_idx in 0..ticks {
            let t = start_tick + step_idx;
            let dx = if t % 2 == 0 { 0.15 } else { -0.15 };
            for (p_idx, session) in sessions.iter_mut().enumerate() {
                let next_tick = session.motion.tick() + 1;
                session
                    .motion
                    .prepare_step(next_tick, [dx, 0.0], MAXIMUM_FULL_BLOCK_QUERIES, |cell| {
                        editor.block(cell).ok().map(|s| s != AIR)
                    })
                    .map_err(show)?
                    .commit();

                let [px, _, pz] = session.motion.snapshot().position;
                session.chunk = ChunkPos {
                    x: (px.floor() as i32).div_euclid(16),
                    z: (pz.floor() as i32).div_euclid(16),
                };

                session.outbound_ring.clear();
                let ack = gameplay::encode_clientbound(
                    &ClientboundGameplay::Acknowledgement(session.seq),
                    gp_limits,
                )
                .map_err(show)?;
                session.seq = session.seq.wrapping_add(1);
                session.outbound_ring.extend_from_slice(ack.as_bytes());
                total_wire_bytes += ack.as_bytes().len() + 2;

                if (t + p_idx) % 4 == 0 {
                    let target_chunk = chunk_keys
                        [(t + p_idx + session.chunk.x.unsigned_abs() as usize) % chunk_keys.len()];
                    let raw_arc = stage_single_editor_chunk_cached(
                        editor,
                        target_chunk,
                        profile,
                        MAXIMUM_CHUNK_BYTES,
                    )
                    .map_err(show)?;
                    black_box(raw_arc.len());
                    if let Some(comp_arc) = compressed_cache.get(&target_chunk) {
                        let cloned = Arc::clone(comp_arc);
                        total_wire_bytes += cloned.len();
                        cached_hits += 1;
                        black_box(cloned.len());
                    }
                }
            }
        }
        Ok((total_wire_bytes, cached_hits))
    };

    let _ = run_ticks(SOAK_WARMUP_TICKS, 0)?;
    let start = Instant::now();
    let (total_wire_bytes, cached_chunk_hits) = run_ticks(SOAK_TICKS, SOAK_WARMUP_TICKS)?;
    let elapsed_ms = start.elapsed().as_secs_f64() * 1_000.0;
    let tick_ms = elapsed_ms / (SOAK_TICKS as f64);
    let fanout_kb_per_tick = (total_wire_bytes as f64) / (SOAK_TICKS as f64) / 1024.0;

    Ok(MultiPlayerTierStats {
        players: player_count,
        total_ram_mb,
        session_ram_mb,
        tick_ms,
        fanout_kb_per_tick,
        cached_chunk_hits,
    })
}

struct MobLightSoakStats {
    players: usize,
    mobs: usize,
    lit_chunks: usize,
    light_compute_ms: f64,
    total_ram_mb: f64,
    tick_ms: f64,
}

#[derive(Clone, Copy)]
struct SimMobEntity {
    pos: [f64; 3],
    vel: [f64; 3],
    yaw: f32,
    grounded: bool,
    hostile: bool,
    rng: u64,
    wander_ticks: u16,
    dir_x: f64,
    dir_z: f64,
}

impl SimMobEntity {
    fn new(idx: usize, spawn: BlockPos) -> Self {
        let mut rng = splitmix64(0x9e37_79b9_u64 ^ (idx as u64 + 1));
        rng = splitmix64(rng);
        let hostile = idx % 4 == 3;
        Self {
            pos: [
                f64::from(spawn.x) + 0.5,
                f64::from(spawn.y),
                f64::from(spawn.z) + 0.5,
            ],
            vel: [0.0; 3],
            yaw: 0.0,
            grounded: true,
            hostile,
            rng,
            wander_ticks: ((rng % 40) + 10) as u16,
            dir_x: if (rng & 1) == 0 { 0.08 } else { -0.08 },
            dir_z: if (rng & 2) == 0 { 0.05 } else { -0.05 },
        }
    }

    fn step(&mut self, editor: &ChunkEditor, target_pos: Option<[f64; 3]>) {
        if self.hostile
            && let Some(target) = target_pos
        {
            let dx = target[0] - self.pos[0];
            let dz = target[2] - self.pos[2];
            let dist_sq = dx * dx + dz * dz;
            if (0.25..=256.0).contains(&dist_sq) {
                let dist = dist_sq.sqrt();
                let speed = 0.115;
                self.dir_x = (dx / dist) * speed;
                self.dir_z = (dz / dist) * speed;
                self.yaw = (dx.atan2(dz).to_degrees()) as f32;
            }
        } else {
            if self.wander_ticks == 0 {
                self.rng = splitmix64(self.rng);
                let angle = ((self.rng % 360) as f64).to_radians();
                self.dir_x = angle.cos() * 0.07;
                self.dir_z = angle.sin() * 0.07;
                self.yaw = angle.to_degrees() as f32;
                self.wander_ticks = 40 + (self.rng % 60) as u16;
            } else {
                self.wander_ticks -= 1;
            }
        }

        let next_x = self.pos[0] + self.dir_x;
        let next_z = self.pos[2] + self.dir_z;
        let foot_y = self.pos[1].floor() as i32;
        let dest_foot = BlockPos {
            x: next_x.floor() as i32,
            y: foot_y,
            z: next_z.floor() as i32,
        };
        if editor.block(dest_foot).ok().is_some_and(|s| s == AIR) {
            self.pos[0] = next_x;
            self.pos[2] = next_z;
        } else {
            let step_head = BlockPos {
                x: dest_foot.x,
                y: foot_y + 1,
                z: dest_foot.z,
            };
            if self.grounded && editor.block(step_head).ok().is_some_and(|s| s == AIR) {
                self.pos[0] = next_x;
                self.pos[1] = f64::from(foot_y + 1);
                self.pos[2] = next_z;
            } else {
                self.dir_x = -self.dir_x;
                self.dir_z = -self.dir_z;
            }
        }

        if !self.grounded {
            self.vel[1] = (self.vel[1] - 0.08) * 0.98;
        }
        let below = BlockPos {
            x: self.pos[0].floor() as i32,
            y: (self.pos[1] + self.vel[1] - 0.01).floor() as i32,
            z: self.pos[2].floor() as i32,
        };
        if editor.block(below).ok().is_some_and(|s| s != AIR) {
            self.vel[1] = 0.0;
            self.grounded = true;
        } else {
            self.pos[1] += self.vel[1];
            self.grounded = false;
        }
    }
}

fn run_100p_mobs_light_soak(
    editor: &ChunkEditor,
    profile: &CandidateCoreProfile,
    motion_profile: MotionProfile,
    compressed_cache: &BTreeMap<ChunkPos, Arc<[u8]>>,
    compressed_cache_bytes: usize,
    spawns: &[BlockPos],
    compress_limits: FrameLimits,
) -> Result<MobLightSoakStats, String> {
    if spawns.is_empty() || compressed_cache.is_empty() {
        return Err("missing spawns or compressed cache for 100p+mobs soak".into());
    }
    let player_count = 100_usize;
    let light_start = Instant::now();
    let mut lit_chunks = 0_usize;
    for dz in -STREAMING_OVERWORLD_RADIUS..=STREAMING_OVERWORLD_RADIUS {
        for dx in -STREAMING_OVERWORLD_RADIUS..=STREAMING_OVERWORLD_RADIUS {
            let chunk = ChunkPos { x: dx, z: dz };
            let light = editor
                .chunk_light_or_compute(chunk, region_block_light_props)
                .ok_or_else(|| format!("missing light for resident chunk {chunk:?}"))?;
            black_box(light.sky_y_mask());
            if dx == STREAMING_OVERWORLD_RADIUS {
                let framed = stage_single_editor_chunk_compressed_with_real_light(
                    editor,
                    chunk,
                    profile,
                    MAXIMUM_CHUNK_BYTES,
                    256,
                    compress_limits,
                )
                .map_err(show)?;
                black_box(framed.len());
            }
            lit_chunks += 1;
        }
    }
    let light_compute_ms = light_start.elapsed().as_secs_f64() * 1_000.0;

    let mut sessions = Vec::with_capacity(player_count);
    let mut vitals = Vec::with_capacity(player_count);
    for idx in 0..player_count {
        let spawn = spawns[idx % spawns.len()];
        let pos = [
            f64::from(spawn.x) + 0.5,
            f64::from(spawn.y),
            f64::from(spawn.z) + 0.5,
        ];
        let motion = PlayerMotionState::new(motion_profile, pos, 0, |cell| {
            editor.block(cell).ok().map(|s| s != AIR)
        })
        .map_err(show)?;
        let inventory =
            Inventory::new(PLAYER_CUSTODY_SLOTS, PLAYER_CUSTODY_SLOTS, 64).map_err(show)?;
        let chunk = ChunkPos {
            x: spawn.x.div_euclid(16),
            z: spawn.z.div_euclid(16),
        };
        let mut pending_chunks = VecDeque::with_capacity(25);
        pending_chunks.push_back(chunk);
        sessions.push(MockPlayerSession {
            motion,
            _inventory: inventory,
            chunk,
            outbound_ring: Vec::with_capacity(4096),
            pending_chunks,
            seq: 1,
        });
        vitals.push(SurvivalVitals::new());
    }

    let mut mobs: Vec<SimMobEntity> = (0..SOAK_MOBS_COUNT)
        .map(|idx| SimMobEntity::new(idx, spawns[(idx * 3) % spawns.len()]))
        .collect();

    let chunk_keys: Vec<ChunkPos> = compressed_cache.keys().copied().collect();
    let gp_limits = GameplayLimits {
        maximum_payload_bytes: 64,
    };
    let mut run_ticks = |ticks: usize, start_tick: usize| -> Result<usize, String> {
        let mut fanout = 0_usize;
        for step_idx in 0..ticks {
            let t = start_tick + step_idx;
            let dx = if t % 2 == 0 { 0.15 } else { -0.15 };
            for (p_idx, (session, vital)) in sessions.iter_mut().zip(vitals.iter_mut()).enumerate()
            {
                let next_tick = session.motion.tick() + 1;
                session
                    .motion
                    .prepare_step(next_tick, [dx, 0.0], MAXIMUM_FULL_BLOCK_QUERIES, |cell| {
                        editor.block(cell).ok().map(|s| s != AIR)
                    })
                    .map_err(show)?
                    .commit();
                let outcome = vital.tick(false);
                black_box(outcome.vitals_changed);

                let [px, _, pz] = session.motion.snapshot().position;
                session.chunk = ChunkPos {
                    x: (px.floor() as i32).div_euclid(16),
                    z: (pz.floor() as i32).div_euclid(16),
                };

                session.outbound_ring.clear();
                let ack = gameplay::encode_clientbound(
                    &ClientboundGameplay::Acknowledgement(session.seq),
                    gp_limits,
                )
                .map_err(show)?;
                session.seq = session.seq.wrapping_add(1);
                session.outbound_ring.extend_from_slice(ack.as_bytes());
                fanout += ack.as_bytes().len() + 2;

                if (t + p_idx) % 4 == 0 {
                    let target_chunk = chunk_keys
                        [(t + p_idx + session.chunk.x.unsigned_abs() as usize) % chunk_keys.len()];
                    let lit_arc = stage_single_editor_chunk_compressed_with_real_light(
                        editor,
                        target_chunk,
                        profile,
                        MAXIMUM_CHUNK_BYTES,
                        256,
                        compress_limits,
                    )
                    .map_err(show)?;
                    fanout += lit_arc.len();
                    black_box(lit_arc.len());
                }
            }

            let lead_player = sessions.first().map(|s| s.motion.snapshot().position);
            for mob in &mut mobs {
                mob.step(editor, lead_player);
                black_box((mob.pos, mob.yaw));
            }
        }
        Ok(fanout)
    };

    let _ = run_ticks(SOAK_WARMUP_TICKS, 0)?;
    let tick_start = Instant::now();
    let fanout = run_ticks(SOAK_TICKS, SOAK_WARMUP_TICKS)?;
    black_box(fanout);
    let tick_ms = (tick_start.elapsed().as_secs_f64() * 1_000.0) / (SOAK_TICKS as f64);

    let session_bytes: usize = sessions
        .iter()
        .map(|s| size_of::<MockPlayerSession>() + s.estimated_heap_bytes())
        .sum::<usize>()
        + vitals.capacity() * size_of::<SurvivalVitals>();
    let mob_bytes = mobs.capacity() * size_of::<SimMobEntity>();
    let total_ram_bytes = editor
        .resident_memory_bytes()
        .saturating_add(compressed_cache_bytes)
        .saturating_add(session_bytes)
        .saturating_add(mob_bytes);
    let total_ram_mb = (total_ram_bytes as f64) / (1024.0 * 1024.0);

    Ok(MobLightSoakStats {
        players: player_count,
        mobs: SOAK_MOBS_COUNT,
        lit_chunks,
        light_compute_ms,
        total_ram_mb,
        tick_ms,
    })
}

struct BenchMetrics {
    gen_chunk_single_ms: f64,
    gen_window_289_ms: f64,
    gen_chunk_parallel_ms: f64,
    total_entries_289: usize,
    mean_entries_per_chunk: f64,
    kv_raw_kb_per_chunk: f64,
    chunk_ram_kb: f64,
    total_289_ram_mb: f64,
    block_read_ns: f64,
    block_read_checksum: u32,
    loading_halo_wire_bytes: usize,
    chunk_wire_bytes: f64,
    shift17_wire_bytes: usize,
    chunk_wire_compressed_bytes: f64,
    shift17_compressed_bytes: usize,
    chunk_compress_us: f64,
    compression_ratio: f64,
    chunk_encode_cold_us: f64,
    chunk_encode_us: f64,
    chunk_encode_cached_us: f64,
    chunk_encode_batch_us: f64,
    shift17_drain_ms: f64,
    shift17_emitted_chunks: usize,
    shift17_emitted_forgets: usize,
    tick_mspt_us: f64,
    idle_step_us: f64,
    multiplayer_tiers: Vec<MultiPlayerTierStats>,
    mob_light_soak: MobLightSoakStats,
}

fn run_bench() -> Result<BenchMetrics, String> {
    let center = ChunkPos { x: 0, z: 0 };

    // 1a. Single-threaded generation (`OverworldStreamer::generate_base_chunk`)
    let mut streamer = OverworldStreamer::new(SEED).map_err(show)?;
    let _ = black_box(
        streamer
            .generate_base_chunk(ChunkPos { x: 2, z: 2 })
            .map_err(show)?,
    );
    let mut single_positions = Vec::with_capacity(SINGLE_GEN_SAMPLES);
    for idx in 0..SINGLE_GEN_SAMPLES {
        let i = idx as i32;
        single_positions.push(ChunkPos {
            x: 2 + (i % 5),
            z: -4 + (i / 5) * 2,
        });
    }
    let single_start = Instant::now();
    for &pos in &single_positions {
        let snap = streamer.generate_base_chunk(pos).map_err(show)?;
        black_box(snap.entries.len());
    }
    let gen_chunk_single_ms =
        (single_start.elapsed().as_secs_f64() * 1_000.0) / (SINGLE_GEN_SAMPLES as f64);

    let side = (STREAMING_OVERWORLD_RADIUS * 2 + 1) as usize;
    let expected_window_chunks = side * side;
    let expected_outer_chunks = expected_window_chunks - 9;

    // 1b. Parallel window generation (`OverworldStreamer::generate_window((0,0), radius)`)
    let mut parallel_total = Duration::ZERO;
    let mut latest_snapshots = Vec::new();
    for _ in 0..PARALLEL_WINDOW_ITERS {
        let start = Instant::now();
        let snaps = streamer
            .generate_window(center, STREAMING_OVERWORLD_RADIUS)
            .map_err(show)?;
        parallel_total += start.elapsed();
        latest_snapshots = snaps;
    }
    let chunk_count_289 = latest_snapshots.len();
    if chunk_count_289 != expected_window_chunks {
        return Err(format!(
            "expected {expected_window_chunks} chunks, got {chunk_count_289}"
        ));
    }
    let gen_window_289_ms =
        (parallel_total.as_secs_f64() * 1_000.0) / (PARALLEL_WINDOW_ITERS as f64);
    let gen_chunk_parallel_ms = gen_window_289_ms / (chunk_count_289 as f64);

    // 2. Resident RAM footprint across 289 chunks
    let total_entries_289: usize = latest_snapshots.iter().map(|s| s.entries.len()).sum();
    let mean_entries_per_chunk = (total_entries_289 as f64) / (chunk_count_289 as f64);
    let kv_pair_bytes = size_of::<LocalBlockPos>() + size_of::<BlockState>();
    let kv_raw_bytes_per_chunk = mean_entries_per_chunk * (kv_pair_bytes as f64);
    let kv_raw_kb_per_chunk = kv_raw_bytes_per_chunk / 1024.0;

    let editor =
        ChunkEditor::new_streaming_overworld(center, STREAMING_OVERWORLD_RADIUS, latest_snapshots)
            .map_err(show)?;
    let total_289_ram_bytes = editor.resident_memory_bytes();
    let chunk_ram_kb = (total_289_ram_bytes as f64) / (chunk_count_289 as f64) / 1024.0;
    let total_289_ram_mb = (total_289_ram_bytes as f64) / (1024.0 * 1024.0);

    // 3. Random resident `editor.block(pos)` over 100k queries
    let mut queries = Vec::with_capacity(BLOCK_READ_QUERIES);
    let mut rng_state = 0x1234_5678_9abc_def0_u64;
    for _ in 0..BLOCK_READ_QUERIES {
        rng_state = splitmix64(rng_state);
        let cx = ((rng_state % (side as u64)) as i32) - STREAMING_OVERWORLD_RADIUS;
        let cz = (((rng_state >> 8) % (side as u64)) as i32) - STREAMING_OVERWORLD_RADIUS;
        let lx = ((rng_state >> 16) & 15) as i32;
        let lz = ((rng_state >> 20) & 15) as i32;
        let y = (((rng_state >> 24) % 384) as i32) - 64;
        queries.push(BlockPos {
            x: cx * 16 + lx,
            y,
            z: cz * 16 + lz,
        });
    }
    let mut block_read_checksum = 0_u32;
    for &pos in queries.iter().take(1_000) {
        block_read_checksum ^= editor.block(pos).map_err(show)?.0;
    }
    let read_start = Instant::now();
    for _ in 0..BLOCK_READ_ROUNDS {
        for &pos in &queries {
            block_read_checksum ^= editor.block(pos).map_err(show)?.0;
        }
    }
    let read_elapsed_ns = read_start.elapsed().as_secs_f64() * 1_000_000_000.0;
    let block_read_ns = read_elapsed_ns / ((BLOCK_READ_QUERIES * BLOCK_READ_ROUNDS) as f64);
    black_box(block_read_checksum);

    // 4 & 5. Wire bytes + chunk encode latency
    let halo_packets = render_loading_neighbors(
        center,
        CandidateChunkLimits {
            maximum_output_bytes: MAXIMUM_CHUNK_BYTES,
            maximum_cells: CHUNK_CELLS,
            maximum_comparisons: CHUNK_COMPARISONS,
        },
    )
    .map_err(show)?;
    let loading_halo_wire_bytes = halo_packets.first().map_or(0, Vec::len);

    let profile = CandidateCoreProfile::new().map_err(show)?;
    let mut shift17_positions = Vec::with_capacity(side);
    for dz in -STREAMING_OVERWORLD_RADIUS..=STREAMING_OVERWORLD_RADIUS {
        shift17_positions.push(ChunkPos {
            x: STREAMING_OVERWORLD_RADIUS,
            z: dz,
        });
    }
    // Cold paletted projection (uncached) before warmup
    let cold_start = Instant::now();
    for &pos in &shift17_positions {
        let staged =
            stage_single_editor_chunk(&editor, pos, &profile, MAXIMUM_CHUNK_BYTES).map_err(show)?;
        black_box(staged.payload.len());
    }
    let chunk_encode_cold_us =
        (cold_start.elapsed().as_secs_f64() * 1_000_000.0) / (shift17_positions.len() as f64);

    // Warmup single & batch encoders
    let _ = black_box(
        stage_single_editor_chunk(&editor, center, &profile, MAXIMUM_CHUNK_BYTES).map_err(show)?,
    );
    let _ = black_box(
        stage_editor_chunks_parallel(&editor, &shift17_positions, &profile, MAXIMUM_CHUNK_BYTES)
            .map_err(show)?,
    );

    let mut single_encode_total = Duration::ZERO;
    let mut sample_wire_bytes_sum = 0_usize;
    let mut sample_wire_count = 0_usize;
    for iter in 0..ENCODE_ITERS {
        let start = Instant::now();
        for &pos in &shift17_positions {
            let staged = stage_single_editor_chunk(&editor, pos, &profile, MAXIMUM_CHUNK_BYTES)
                .map_err(show)?;
            if iter == 0 {
                sample_wire_bytes_sum += staged.payload.len();
                sample_wire_count += 1;
            }
            black_box(staged.payload.len());
        }
        single_encode_total += start.elapsed();
    }
    let chunk_encode_us = (single_encode_total.as_secs_f64() * 1_000_000.0)
        / ((ENCODE_ITERS * shift17_positions.len()) as f64);

    let mut cached_encode_total = Duration::ZERO;
    for _ in 0..ENCODE_ITERS {
        let start = Instant::now();
        for &pos in &shift17_positions {
            let arc = stage_single_editor_chunk_cached(&editor, pos, &profile, MAXIMUM_CHUNK_BYTES)
                .map_err(show)?;
            black_box(arc.len());
        }
        cached_encode_total += start.elapsed();
    }
    let chunk_encode_cached_us = (cached_encode_total.as_secs_f64() * 1_000_000.0)
        / ((ENCODE_ITERS * shift17_positions.len()) as f64);

    let mut batch_encode_total = Duration::ZERO;
    let mut shift17_wire_bytes = 0_usize;
    let mut first_batch_payloads: Vec<Vec<u8>> = Vec::new();
    for iter in 0..ENCODE_ITERS {
        let start = Instant::now();
        let staged_batch = stage_editor_chunks_parallel(
            &editor,
            &shift17_positions,
            &profile,
            MAXIMUM_CHUNK_BYTES,
        )
        .map_err(show)?;
        batch_encode_total += start.elapsed();
        if iter == 0 {
            shift17_wire_bytes = staged_batch.iter().map(|chunk| chunk.payload.len()).sum();
            first_batch_payloads = staged_batch
                .iter()
                .map(|chunk| chunk.payload.clone())
                .collect();
        }
        black_box(staged_batch.len());
    }
    let chunk_encode_batch_us = (batch_encode_total.as_secs_f64() * 1_000_000.0)
        / ((ENCODE_ITERS * shift17_positions.len()) as f64);
    let chunk_wire_bytes = (sample_wire_bytes_sum as f64) / (sample_wire_count.max(1) as f64);

    let compress_limits = FrameLimits {
        maximum_body_bytes: MAXIMUM_CHUNK_BYTES * 2,
        maximum_length_prefix_bytes: 5,
    };
    let mut compressed_cache: BTreeMap<ChunkPos, Arc<[u8]>> = BTreeMap::new();
    let mut compressed_cache_bytes = 0_usize;
    let mut compress_total = Duration::ZERO;
    let mut shift17_compressed_bytes = 0_usize;
    for iter in 0..ENCODE_ITERS {
        let start = Instant::now();
        let mut iter_bytes = 0_usize;
        for (&pos, payload) in shift17_positions.iter().zip(first_batch_payloads.iter()) {
            let framed = encode_compressed(0x2e, payload, 256, compress_limits).map_err(show)?;
            iter_bytes += framed.len();
            if iter == 0 {
                let arc: Arc<[u8]> = Arc::from(framed);
                compressed_cache_bytes += arc.len() + 48;
                compressed_cache.insert(pos, arc);
            } else {
                black_box(framed.len());
            }
        }
        compress_total += start.elapsed();
        if iter == 0 {
            shift17_compressed_bytes = iter_bytes;
        }
    }
    let chunk_compress_us = (compress_total.as_secs_f64() * 1_000_000.0)
        / ((ENCODE_ITERS * first_batch_payloads.len().max(1)) as f64);
    let chunk_wire_compressed_bytes =
        (shift17_compressed_bytes as f64) / (first_batch_payloads.len().max(1) as f64);
    let compression_ratio = if shift17_compressed_bytes > 0 {
        (shift17_wire_bytes as f64) / (shift17_compressed_bytes as f64)
    } else {
        1.0
    };

    // 5b. Multi-player scaling & soak (10, 50, 100 concurrent active players on shared 25x25 Overworld)
    let motion_profile = resource_yard_motion_profile()?;
    let spawns = find_valid_player_spawns(&editor, 100);
    let mut multiplayer_tiers = Vec::with_capacity(MULTIPLAYER_TIERS.len());
    for &player_count in &MULTIPLAYER_TIERS {
        multiplayer_tiers.push(run_multiplayer_soak(
            &editor,
            &profile,
            motion_profile,
            &compressed_cache,
            compressed_cache_bytes,
            &spawns,
            player_count,
        )?);
    }
    let mob_light_soak = run_100p_mobs_light_soak(
        &editor,
        &profile,
        motion_profile,
        &compressed_cache,
        compressed_cache_bytes,
        &spawns,
        compress_limits,
    )?;

    // 6 & 7. End-to-end 17-chunk border-shift drain latency + active gameplay tick MSPT
    let (exchange, bootstrap) =
        assemble_streaming_overworld(editor, SessionPolicy::Alpha30, YardPolicy::Material64)?;
    let (mut conn, trace) = drive_overworld_to_play(exchange, bootstrap)?;
    let initial_outer = stream_play_batches_until_idle(&mut conn, &trace)?;
    let initial_chunk_count = initial_outer.iter().filter(|(id, _)| *id == 0x2e).count();
    if initial_chunk_count != expected_outer_chunks {
        return Err(format!(
            "expected {expected_outer_chunks} outer chunks during play drain, got {initial_chunk_count}"
        ));
    }

    // Walk inside chunk (0, 0) up to x=15.90 so the next +0.20 step crosses into chunk (1, 0).
    let [_, py, pz] = conn.bootstrap().gameplay().host().position();
    for target_x in [15.70_f64, 15.90_f64] {
        send_fast(
            &mut conn,
            &trace,
            ServerboundGameplay::Move(gameplay::Movement {
                position: Some([target_x, py, pz]),
                rotation: None,
                flags: 1,
            }),
        )?;
        step(&mut conn)?;
        reply_pending_keepalive(&mut conn, &trace)?;
    }
    let _ = drain_framed_output(&trace)?;

    // Measure exact 17-chunk border-shift generate + shift + encode + stream + drain latency.
    let shift_start = Instant::now();
    send_fast(
        &mut conn,
        &trace,
        ServerboundGameplay::Move(gameplay::Movement {
            position: Some([16.10, py, pz]),
            rotation: None,
            flags: 1,
        }),
    )?;
    step(&mut conn)?;
    reply_pending_keepalive(&mut conn, &trace)?;
    let mut shift_packets = drain_framed_output(&trace)?;
    shift_packets.extend(stream_play_batches_until_idle(&mut conn, &trace)?);
    let shift17_drain_ms = shift_start.elapsed().as_secs_f64() * 1_000.0;

    let state_limits = BootstrapStateLimits {
        maximum_payload_bytes: 16,
    };
    let shift17_emitted_chunks = shift_packets.iter().filter(|(id, _)| *id == 0x2e).count();
    let shift17_emitted_forgets = shift_packets
        .iter()
        .filter(|(id, payload)| {
            *id == 0x26
                && matches!(
                    decode_state(*id, payload, state_limits),
                    Ok(BootstrapState::ForgetChunk { .. })
                )
        })
        .count();
    if shift17_emitted_chunks != side || shift17_emitted_forgets != side {
        return Err(format!(
            "expected {side} entering chunks & {side} forgets on border shift, got chunks={shift17_emitted_chunks} forgets={shift17_emitted_forgets}"
        ));
    }

    // Measure active gameplay tick latency (`Move` + `connection.step()`) inside chunk (1, 0),
    // staying well within FrameRate burst budget (200 tokens), plus steady-state `connection.step()`.
    let move_tick_start = Instant::now();
    for tick_idx in 0..ACTIVE_MOVE_TICKS {
        let x = if tick_idx % 2 == 0 { 16.30 } else { 16.10 };
        send_fast(
            &mut conn,
            &trace,
            ServerboundGameplay::Move(gameplay::Movement {
                position: Some([x, py, pz]),
                rotation: None,
                flags: 1,
            }),
        )?;
        step(&mut conn)?;
        reply_pending_keepalive(&mut conn, &trace)?;
        let _ = drain_framed_output(&trace)?;
    }
    let tick_mspt_us =
        (move_tick_start.elapsed().as_secs_f64() * 1_000_000.0) / (ACTIVE_MOVE_TICKS as f64);

    let idle_step_start = Instant::now();
    for _ in 0..IDLE_STEP_TICKS {
        step(&mut conn)?;
        reply_pending_keepalive(&mut conn, &trace)?;
        let _ = drain_framed_output(&trace)?;
    }
    let idle_step_us =
        (idle_step_start.elapsed().as_secs_f64() * 1_000_000.0) / (IDLE_STEP_TICKS as f64);

    Ok(BenchMetrics {
        gen_chunk_single_ms,
        gen_window_289_ms,
        gen_chunk_parallel_ms,
        total_entries_289,
        mean_entries_per_chunk,
        kv_raw_kb_per_chunk,
        chunk_ram_kb,
        total_289_ram_mb,
        block_read_ns,
        block_read_checksum,
        loading_halo_wire_bytes,
        chunk_wire_bytes,
        shift17_wire_bytes,
        chunk_wire_compressed_bytes,
        shift17_compressed_bytes,
        chunk_compress_us,
        compression_ratio,
        chunk_encode_cold_us,
        chunk_encode_us,
        chunk_encode_cached_us,
        chunk_encode_batch_us,
        shift17_drain_ms,
        shift17_emitted_chunks,
        shift17_emitted_forgets,
        tick_mspt_us,
        idle_step_us,
        multiplayer_tiers,
        mob_light_soak,
    })
}

struct GateCheck {
    name: &'static str,
    actual: f64,
    threshold: f64,
    unit: &'static str,
    passed: bool,
}

fn evaluate_perf_gates(m: &BenchMetrics) -> Result<(bool, Vec<GateCheck>), String> {
    let tick_100p_ms = m
        .multiplayer_tiers
        .iter()
        .find(|t| t.players == 100)
        .map(|t| t.tick_ms)
        .ok_or_else(|| String::from("missing 100-player soak tier"))?;
    let gates = vec![
        GateCheck {
            name: "chunk_ram_kb",
            actual: m.chunk_ram_kb,
            threshold: GATE_MAX_CHUNK_RAM_KB,
            unit: "KiB",
            passed: m.chunk_ram_kb <= GATE_MAX_CHUNK_RAM_KB,
        },
        GateCheck {
            name: "chunk_wire_compressed_bytes",
            actual: m.chunk_wire_compressed_bytes,
            threshold: GATE_MAX_COMPRESSED_WIRE_BYTES,
            unit: "B",
            passed: m.chunk_wire_compressed_bytes <= GATE_MAX_COMPRESSED_WIRE_BYTES,
        },
        GateCheck {
            name: "gen_chunk_parallel_ms",
            actual: m.gen_chunk_parallel_ms,
            threshold: GATE_MAX_GEN_PARALLEL_MS,
            unit: "ms",
            passed: m.gen_chunk_parallel_ms <= GATE_MAX_GEN_PARALLEL_MS,
        },
        GateCheck {
            name: "block_read_ns",
            actual: m.block_read_ns,
            threshold: GATE_MAX_BLOCK_READ_NS,
            unit: "ns",
            passed: m.block_read_ns <= GATE_MAX_BLOCK_READ_NS,
        },
        GateCheck {
            name: "100p_tick_ms",
            actual: tick_100p_ms,
            threshold: GATE_MAX_100P_TICK_MS,
            unit: "ms",
            passed: tick_100p_ms <= GATE_MAX_100P_TICK_MS,
        },
        GateCheck {
            name: "soak_100p_mobs_tick_ms",
            actual: m.mob_light_soak.tick_ms,
            threshold: GATE_MAX_100P_MOBS_TICK_MS,
            unit: "ms",
            passed: m.mob_light_soak.tick_ms <= GATE_MAX_100P_MOBS_TICK_MS,
        },
        GateCheck {
            name: "soak_100p_mobs_ram_mb",
            actual: m.mob_light_soak.total_ram_mb,
            threshold: GATE_MAX_100P_MOBS_RAM_MB,
            unit: "MiB",
            passed: m.mob_light_soak.total_ram_mb <= GATE_MAX_100P_MOBS_RAM_MB,
        },
    ];
    let all_passed = gates.iter().all(|g| g.passed);
    Ok((all_passed, gates))
}

fn print_report(m: &BenchMetrics, check_perf: bool, gates: &[GateCheck], gates_passed: bool) {
    let side = STREAMING_OVERWORLD_RADIUS * 2 + 1;
    let total_chunks = side * side;
    println!(
        "# Ironleaf Overworld Streaming Benchmark ({side}x{side}, radius={STREAMING_OVERWORLD_RADIUS}, seed=0)"
    );
    println!();
    println!(
        "Size inventory: `LocalBlockPos`={}B, `BlockState`={}B, `ChunkEditor`={}B",
        size_of::<LocalBlockPos>(),
        size_of::<BlockState>(),
        size_of::<ChunkEditor>()
    );
    println!(
        "{total_chunks}-chunk resident stats: total_entries={}, mean_entries/chunk={:.1}, raw_kv={:.2} KiB/chunk, paletted_resident={:.2} KiB/chunk ({:.2} MiB total)",
        m.total_entries_289,
        m.mean_entries_per_chunk,
        m.kv_raw_kb_per_chunk,
        m.chunk_ram_kb,
        m.total_289_ram_mb
    );
    println!(
        "Verification: checksum={}, loading_halo_wire={}B, border_shift_chunks={}, border_shift_forgets={}",
        m.block_read_checksum,
        m.loading_halo_wire_bytes,
        m.shift17_emitted_chunks,
        m.shift17_emitted_forgets
    );
    println!();
    println!("| KPI | Value | Detail |");
    println!("| --- | ---: | --- |");
    println!(
        "| `gen_chunk_ms` (single) | {:.3} ms | `generate_base_chunk` mean over {} non-origin chunks |",
        m.gen_chunk_single_ms, SINGLE_GEN_SAMPLES
    );
    println!(
        "| `gen_chunk_ms` (parallel) | {:.3} ms | `generate_window((0,0), {STREAMING_OVERWORLD_RADIUS})` {:.2} ms total / {total_chunks} chunks |",
        m.gen_chunk_parallel_ms, m.gen_window_289_ms
    );
    println!(
        "| `chunk_ram_kb` | {:.2} KiB | Real paletted `resident_memory_bytes()` ({:.2} MiB / {total_chunks} chunks) |",
        m.chunk_ram_kb, m.total_289_ram_mb
    );
    println!(
        "| `block_read_ns` | {:.2} ns | Random resident `editor.block(pos)` over {}x{} queries |",
        m.block_read_ns, BLOCK_READ_ROUNDS, BLOCK_READ_QUERIES
    );
    println!(
        "| `chunk_wire_bytes` (raw) | {:.0} B | Mean raw terrain chunk payload ({} B for {side}-chunk shift; halo={} B) |",
        m.chunk_wire_bytes, m.shift17_wire_bytes, m.loading_halo_wire_bytes
    );
    println!(
        "| `chunk_wire_bytes` (zlib) | {:.0} B | Mean framed zlib-256 chunk ({} B for {side}-chunk shift; {:.1}x smaller, +{:.1} us/chunk) |",
        m.chunk_wire_compressed_bytes,
        m.shift17_compressed_bytes,
        m.compression_ratio,
        m.chunk_compress_us
    );
    println!(
        "| `chunk_encode_us` | {:.1} us | `stage_single_editor_chunk` (cold={:.1} us, cached_arc={:.2} us, batch={:.1} us/chunk) |",
        m.chunk_encode_us,
        m.chunk_encode_cold_us,
        m.chunk_encode_cached_us,
        m.chunk_encode_batch_us
    );
    println!(
        "| `shift_border_drain_ms` | {:.2} ms | End-to-end {side}-chunk border-shift generate+stream+drain |",
        m.shift17_drain_ms
    );
    println!(
        "| `tick_mspt_us` | {:.2} us | Active `Move` + `connection.step()` ({:.2} us idle `step()`) |",
        m.tick_mspt_us, m.idle_step_us
    );
    println!();
    println!(
        "### Multi-Player Scaling & Soak ({side}x{side} Shared Overworld, {SOAK_TICKS} ticks)"
    );
    println!();
    println!(
        "| Players | Shared+Session RAM | Session RAM | Tick Latency | Fanout Bandwidth | Cached Chunk Hits |"
    );
    println!("| ---: | ---: | ---: | ---: | ---: | ---: |");
    for tier in &m.multiplayer_tiers {
        println!(
            "| {} | {:.2} MiB | {:.2} MiB | {:.3} ms/tick | {:.2} KB/tick | {} |",
            tier.players,
            tier.total_ram_mb,
            tier.session_ram_mb,
            tier.tick_ms,
            tier.fanout_kb_per_tick,
            tier.cached_chunk_hits
        );
    }
    println!();
    println!("### Wave 4 Gate 6 (`soak_100p_mobs` + Real BFS Light across {side}x{side})");
    println!();
    println!(
        "{} players + {} mobs + {} lit chunks (BFS compute {:.2} ms): `soak_100p_mobs_tick_ms` = {:.4} ms/tick, `soak_100p_mobs_ram_mb` = {:.2} MiB",
        m.mob_light_soak.players,
        m.mob_light_soak.mobs,
        m.mob_light_soak.lit_chunks,
        m.mob_light_soak.light_compute_ms,
        m.mob_light_soak.tick_ms,
        m.mob_light_soak.total_ram_mb
    );
    if check_perf {
        println!();
        println!("### `--check-perf` Regression Gates");
        println!();
        println!("| Gate | Actual | Limit | Status |");
        println!("| --- | ---: | ---: | --- |");
        for g in gates {
            println!(
                "| `{}` | {:.4} {} | <= {:.2} {} | {} |",
                g.name,
                g.actual,
                g.unit,
                g.threshold,
                g.unit,
                if g.passed { "PASS" } else { "FAIL" }
            );
        }
    }
    let tier_by = |players: usize| -> (f64, f64, f64) {
        m.multiplayer_tiers
            .iter()
            .find(|t| t.players == players)
            .map_or((0.0, 0.0, 0.0), |t| {
                (t.total_ram_mb, t.tick_ms, t.fanout_kb_per_tick)
            })
    };
    let (p10_ram, p10_tick, p10_bw) = tier_by(10);
    let (p50_ram, p50_tick, p50_bw) = tier_by(50);
    let (p100_ram, p100_tick, p100_bw) = tier_by(100);
    println!();
    println!(
        "IRONLEAF_BENCH_JSON={{\"gen_chunk_single_ms\":{:.4},\"gen_chunk_parallel_ms\":{:.4},\"gen_window_289_ms\":{:.4},\"chunk_ram_kb\":{:.4},\"total_289_ram_mb\":{:.4},\"mean_entries_per_chunk\":{:.2},\"total_entries_289\":{},\"block_read_ns\":{:.4},\"chunk_wire_bytes\":{:.2},\"shift17_wire_bytes\":{},\"chunk_wire_compressed_bytes\":{:.2},\"shift17_compressed_bytes\":{},\"chunk_compress_us\":{:.2},\"compression_ratio\":{:.2},\"loading_halo_wire_bytes\":{},\"chunk_encode_cold_us\":{:.2},\"chunk_encode_us\":{:.2},\"chunk_encode_cached_us\":{:.2},\"chunk_encode_batch_us\":{:.2},\"shift17_drain_ms\":{:.4},\"tick_mspt_us\":{:.4},\"idle_step_us\":{:.4},\"soak_10p_ram_mb\":{:.4},\"soak_10p_tick_ms\":{:.4},\"soak_10p_kb_per_tick\":{:.2},\"soak_50p_ram_mb\":{:.4},\"soak_50p_tick_ms\":{:.4},\"soak_50p_kb_per_tick\":{:.2},\"soak_100p_ram_mb\":{:.4},\"100p_tick_ms\":{:.4},\"soak_100p_kb_per_tick\":{:.2},\"soak_100p_mobs_tick_ms\":{:.4},\"soak_100p_mobs_ram_mb\":{:.4},\"check_perf_passed\":{}}}",
        m.gen_chunk_single_ms,
        m.gen_chunk_parallel_ms,
        m.gen_window_289_ms,
        m.chunk_ram_kb,
        m.total_289_ram_mb,
        m.mean_entries_per_chunk,
        m.total_entries_289,
        m.block_read_ns,
        m.chunk_wire_bytes,
        m.shift17_wire_bytes,
        m.chunk_wire_compressed_bytes,
        m.shift17_compressed_bytes,
        m.chunk_compress_us,
        m.compression_ratio,
        m.loading_halo_wire_bytes,
        m.chunk_encode_cold_us,
        m.chunk_encode_us,
        m.chunk_encode_cached_us,
        m.chunk_encode_batch_us,
        m.shift17_drain_ms,
        m.tick_mspt_us,
        m.idle_step_us,
        p10_ram,
        p10_tick,
        p10_bw,
        p50_ram,
        p50_tick,
        p50_bw,
        p100_ram,
        p100_tick,
        p100_bw,
        m.mob_light_soak.tick_ms,
        m.mob_light_soak.total_ram_mb,
        gates_passed
    );
}

fn parse_args() -> Result<bool, String> {
    let mut check_perf = false;
    for arg in std::env::args().skip(1) {
        if arg == "--check-perf" {
            check_perf = true;
        } else {
            return Err(format!("unknown argument: {arg} (supported: --check-perf)"));
        }
    }
    Ok(check_perf)
}

fn main() {
    let check_perf = match parse_args() {
        Ok(flag) => flag,
        Err(err) => {
            eprintln!("perf_bench argument error: {err}");
            std::process::exit(1);
        }
    };
    match run_bench().and_then(|metrics| {
        let (gates_passed, gates) = evaluate_perf_gates(&metrics)?;
        Ok((metrics, gates_passed, gates))
    }) {
        Ok((metrics, gates_passed, gates)) => {
            print_report(&metrics, check_perf, &gates, gates_passed);
            if check_perf && !gates_passed {
                eprintln!("perf_bench --check-perf FAILED one or more regression gates");
                std::process::exit(1);
            }
        }
        Err(err) => {
            eprintln!("perf_bench failed: {err}");
            std::process::exit(1);
        }
    }
}
