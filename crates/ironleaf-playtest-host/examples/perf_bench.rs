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
#![forbid(unsafe_code)]

use std::{
    cell::RefCell,
    collections::VecDeque,
    hint::black_box,
    mem::size_of,
    rc::Rc,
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
        AIR, GRASS, OverworldStreamer, STREAMING_OVERWORLD_RADIUS, stage_editor_chunks_parallel,
        stage_single_editor_chunk, stage_single_editor_chunk_cached,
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
    gameplay::{self, GameplayLimits, ServerboundGameplay},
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
    inventory::{Inventory, ItemId, Stack},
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
    let mut compress_total = Duration::ZERO;
    let mut shift17_compressed_bytes = 0_usize;
    for iter in 0..ENCODE_ITERS {
        let start = Instant::now();
        let mut iter_bytes = 0_usize;
        for payload in &first_batch_payloads {
            let framed = encode_compressed(0x2e, payload, 256, compress_limits).map_err(show)?;
            iter_bytes += framed.len();
            black_box(framed.len());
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
    })
}

fn print_report(m: &BenchMetrics) {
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
        "IRONLEAF_BENCH_JSON={{\"gen_chunk_single_ms\":{:.4},\"gen_chunk_parallel_ms\":{:.4},\"gen_window_289_ms\":{:.4},\"chunk_ram_kb\":{:.4},\"total_289_ram_mb\":{:.4},\"mean_entries_per_chunk\":{:.2},\"total_entries_289\":{},\"block_read_ns\":{:.4},\"chunk_wire_bytes\":{:.2},\"shift17_wire_bytes\":{},\"chunk_wire_compressed_bytes\":{:.2},\"shift17_compressed_bytes\":{},\"chunk_compress_us\":{:.2},\"compression_ratio\":{:.2},\"loading_halo_wire_bytes\":{},\"chunk_encode_cold_us\":{:.2},\"chunk_encode_us\":{:.2},\"chunk_encode_cached_us\":{:.2},\"chunk_encode_batch_us\":{:.2},\"shift17_drain_ms\":{:.4},\"tick_mspt_us\":{:.4},\"idle_step_us\":{:.4}}}",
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
        m.idle_step_us
    );
}

fn main() {
    match run_bench() {
        Ok(metrics) => print_report(&metrics),
        Err(err) => {
            eprintln!("perf_bench failed: {err}");
            std::process::exit(1);
        }
    }
}
