//! Original internal mutation envelope, never a Minecraft packet schema.
pub mod action_sequence;
pub mod action_tracking;
pub mod actor_checkpoint;
pub mod actor_intents;
pub mod actors;
pub mod bindings;
pub mod block_selection;
pub mod body_admission;
pub mod body_motion;
pub mod body_sweep;
pub mod bound_actor_frame;
pub mod bound_actor_intents;
pub mod bound_block_intents;
pub mod checkpoint;
pub mod chunk_output_projection;
pub mod controlled_menu_binding;
pub mod controlled_survival;
pub mod coordinated_checkpoint;
pub mod edit_owner;
pub mod editor_section_projection;
pub mod flat_initialization;
pub mod fractional_survival;
pub mod generation;
pub mod generation_jobs;
pub mod ground_pickup;
pub mod item_placement;
pub mod item_placement_queue;
pub mod lifecycle;
pub mod loading_chunk;
pub mod loading_join;
pub mod loading_level;
pub mod loading_state;
pub mod mining_harvest;
pub mod mining_progress;
pub mod mining_rates;
pub mod mining_resources;
pub mod movement;
pub mod normal_region;
pub mod occupancy;
pub mod occupied_placement;
pub mod occupied_placement_queue;
pub mod peer_inventory;
mod peer_publication;
pub mod placement;
pub mod playable_owner;
pub mod player_identity;
pub mod recovery_plan;
pub mod recovery_receipts;
pub mod resident_actor_admission;
pub mod resident_interactions;
pub mod resource_custody;
pub mod retained_sizes;
pub mod section_light;
pub mod section_palette;
pub mod section_projection;
pub mod session;
pub mod session_queue;
pub mod shared_fresh_initializer;
pub mod shared_fresh_initializer_v2;
pub mod shared_fresh_yard;
#[cfg(feature = "shared-snapshot-renderer")]
pub mod shared_initial_plan;
pub mod shared_loading_transfer;
pub mod survival_projection;
pub mod survival_slice;
pub mod teleport_pending;
pub mod world_checkpoint;
pub mod world_runtime;

use ironleaf_model::{BlockPos, BlockState, BlockWorld};
use ironleaf_nbt::views::{RootView, view_exact};
use ironleaf_nbt::{NbtError, NbtLimits, ParsedRoot, RootMode, parse_exact};
use ironleaf_sim::{
    AdvanceError, BlockCommand, BlockCommandQueue, BlockEvent, QueueError, Simulation,
};
use ironleaf_storage::{RecordError, RecordLimits, read_chunk_record};
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, decode_uncompressed},
    primitive::Reader,
};
use ironleaf_world::{
    ChunkStore, SnapshotError,
    snapshot::{CodecError, SnapshotLimits, decode_snapshot},
};

#[derive(Debug, PartialEq, Eq)]
pub enum IntegrationError {
    Wire(WireError),
    UnknownInternalCommand,
    TrailingPayload,
    NegativeInternalState,
    Simulation(AdvanceError),
    Queue(QueueError),
    SnapshotCodec(CodecError),
    SnapshotRestore(SnapshotError),
    Nbt(NbtError),
    Record(RecordError),
}

#[derive(Debug)]
pub enum SessionFrameError {
    Decode(IntegrationError),
    Session(session::SessionError),
}

#[derive(Debug, PartialEq, Eq)]
pub enum ActorIntentFrameError {
    Wire(WireError),
    UnknownInternalCommand,
    Intent(actor_intents::IntentParseError),
    Queue(QueueError),
}

/// Original internal envelope ID2. Caller supplies actor binding after its own
/// authority policy; these bytes never establish identity or grant permissions.
/// Admission failure acknowledges no consumption and preserves queued intent.
pub fn enqueue_internal_actor_intent_frame(
    input: &[u8],
    limits: FrameLimits,
    handle: actors::ActorHandle,
    expected_revision: u64,
    queue: &mut actor_intents::ActorIntentQueue,
) -> Result<Option<usize>, ActorIntentFrameError> {
    let Some(packet) = decode_uncompressed(input, limits).map_err(ActorIntentFrameError::Wire)?
    else {
        return Ok(None);
    };
    if packet.id != 2 {
        return Err(ActorIntentFrameError::UnknownInternalCommand);
    }
    let intent =
        actor_intents::parse_actor_intent(packet.payload).map_err(ActorIntentFrameError::Intent)?;
    queue
        .push(handle, expected_revision, intent)
        .map_err(ActorIntentFrameError::Queue)?;
    Ok(Some(packet.consumed))
}

/// Route exactly one original internal command through bounded session ownership.
/// Incomplete or malformed input changes neither residents nor the global step.
pub fn apply_internal_session_frame(
    input: &[u8],
    limits: FrameLimits,
    session: &mut session::WorldSession,
) -> Result<Option<(usize, Vec<session::SessionCommandResult>)>, SessionFrameError> {
    let Some((consumed, command)) =
        decode_internal_frame(input, limits).map_err(SessionFrameError::Decode)?
    else {
        return Ok(None);
    };
    let results = session
        .apply_step(&[command])
        .map_err(SessionFrameError::Session)?;
    Ok(Some((consumed, results)))
}

/// A borrowed structural NBT root inside original internal envelope ID 1.
/// This envelope is never advertised as a Minecraft packet mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InternalNbtFrame<'a> {
    pub consumed: usize,
    pub root: ParsedRoot<'a>,
}

/// Typed borrowed view of the same original internal envelope ID 1.
#[derive(Debug)]
pub struct InternalNbtViewFrame<'a> {
    pub consumed: usize,
    pub root: RootView<'a>,
}

/// Full structural validation precedes typed access; text decoding stays explicit.
pub fn decode_internal_nbt_view_frame(
    input: &[u8],
    frame_limits: FrameLimits,
    mode: RootMode,
    nbt_limits: NbtLimits,
) -> Result<Option<InternalNbtViewFrame<'_>>, IntegrationError> {
    let Some(packet) = decode_uncompressed(input, frame_limits).map_err(IntegrationError::Wire)?
    else {
        return Ok(None);
    };
    if packet.id != 1 {
        return Err(IntegrationError::UnknownInternalCommand);
    }
    let root = view_exact(packet.payload, mode, nbt_limits).map_err(IntegrationError::Nbt)?;
    Ok(Some(InternalNbtViewFrame {
        consumed: packet.consumed,
        root,
    }))
}

/// Parse one bounded internal frame and exactly one NBT root in its payload.
/// Only incomplete framing returns None; malformed complete NBT returns an error.
pub fn decode_internal_nbt_frame(
    input: &[u8],
    frame_limits: FrameLimits,
    mode: RootMode,
    nbt_limits: NbtLimits,
) -> Result<Option<InternalNbtFrame<'_>>, IntegrationError> {
    let Some(packet) = decode_uncompressed(input, frame_limits).map_err(IntegrationError::Wire)?
    else {
        return Ok(None);
    };
    if packet.id != 1 {
        return Err(IntegrationError::UnknownInternalCommand);
    }
    let root = parse_exact(packet.payload, mode, nbt_limits).map_err(IntegrationError::Nbt)?;
    Ok(Some(InternalNbtFrame {
        consumed: packet.consumed,
        root,
    }))
}

/// Decodes exactly one bounded internal snapshot, then atomically restores it.
/// No filesystem I/O, simulation tick advance or queue mutation occurs here.
pub fn restore_internal_snapshot(
    input: &[u8],
    limits: SnapshotLimits,
    world: &mut ChunkStore,
) -> Result<(), IntegrationError> {
    let snapshot = decode_snapshot(input, limits).map_err(IntegrationError::SnapshotCodec)?;
    world
        .restore_chunk(&snapshot)
        .map_err(IntegrationError::SnapshotRestore)
}

/// Decode one strict original NBT chunk record before atomic world restoration.
/// Does not advance simulation, alter command queues or perform filesystem I/O.
pub fn restore_internal_chunk_record(
    input: &[u8],
    mode: RootMode,
    limits: RecordLimits,
    world: &mut ChunkStore,
) -> Result<(), IntegrationError> {
    let snapshot = read_chunk_record(input, mode, limits).map_err(IntegrationError::Record)?;
    world
        .restore_chunk(&snapshot)
        .map_err(IntegrationError::SnapshotRestore)
}

/// Parses exactly one original command and submits it as one logical step.
/// Incomplete transport input produces no state or tick changes.
pub fn apply_internal_frame<W: BlockWorld>(
    input: &[u8],
    limits: FrameLimits,
    simulation: &mut Simulation,
    world: &mut W,
) -> Result<Option<(usize, Vec<BlockEvent>)>, IntegrationError> {
    let Some((consumed, command)) = decode_internal_frame(input, limits)? else {
        return Ok(None);
    };
    let events = simulation
        .advance(world, &[command])
        .map_err(IntegrationError::Simulation)?;
    Ok(Some((consumed, events)))
}

/// Queues one fully validated original command without advancing simulation.
/// Caller retains transport input when the queue rejects the command.
pub fn enqueue_internal_frame(
    input: &[u8],
    limits: FrameLimits,
    queue: &mut BlockCommandQueue,
) -> Result<Option<usize>, IntegrationError> {
    let Some((consumed, command)) = decode_internal_frame(input, limits)? else {
        return Ok(None);
    };
    queue.push(command).map_err(IntegrationError::Queue)?;
    Ok(Some(consumed))
}

/// Validate one original internal frame before resident command-queue admission.
/// Rejected admission returns no consumption acknowledgement; caller retains input.
pub fn enqueue_internal_session_frame(
    input: &[u8],
    limits: FrameLimits,
    queue: &mut session_queue::SessionCommandQueue,
) -> Result<Option<usize>, IntegrationError> {
    let Some((consumed, command)) = decode_internal_frame(input, limits)? else {
        return Ok(None);
    };
    queue.push(command).map_err(IntegrationError::Queue)?;
    Ok(Some(consumed))
}

fn decode_internal_frame(
    input: &[u8],
    limits: FrameLimits,
) -> Result<Option<(usize, BlockCommand)>, IntegrationError> {
    let Some(packet) = decode_uncompressed(input, limits).map_err(IntegrationError::Wire)? else {
        return Ok(None);
    };
    if packet.id != 0 {
        return Err(IntegrationError::UnknownInternalCommand);
    }
    let mut reader = Reader::new(packet.payload);
    let x = reader.i32_be().map_err(IntegrationError::Wire)?;
    let y = reader.i32_be().map_err(IntegrationError::Wire)?;
    let z = reader.i32_be().map_err(IntegrationError::Wire)?;
    let expected = reader.i32_be().map_err(IntegrationError::Wire)?;
    let replacement = reader.i32_be().map_err(IntegrationError::Wire)?;
    let expected = u32::try_from(expected).map_err(|_| IntegrationError::NegativeInternalState)?;
    let replacement =
        u32::try_from(replacement).map_err(|_| IntegrationError::NegativeInternalState)?;
    if !reader.remaining().is_empty() {
        return Err(IntegrationError::TrailingPayload);
    }
    let command = BlockCommand {
        position: BlockPos { x, y, z },
        expected: BlockState(expected),
        replacement: BlockState(replacement),
    };
    Ok(Some((packet.consumed, command)))
}

pub mod actor_sweep;
pub mod body_collision_motion;

pub mod collision_motion_queue;

pub mod body_actor_frame;
pub mod body_actor_intents;
pub mod motion_checkpoint;
pub mod shared_alpha_owner;
mod shared_peer_profile;
mod shared_recovery_projection;
pub mod survival_resources;
