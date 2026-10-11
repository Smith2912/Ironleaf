//! Original internal mutation envelope, never a Minecraft packet schema.
use ironleaf_model::{BlockPos, BlockState, BlockWorld};
use ironleaf_sim::{
    AdvanceError, BlockCommand, BlockCommandQueue, BlockEvent, QueueError, Simulation,
};
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, decode_uncompressed},
    primitive::Reader,
};

#[derive(Debug, PartialEq, Eq)]
pub enum IntegrationError {
    Wire(WireError),
    UnknownInternalCommand,
    TrailingPayload,
    NegativeInternalState,
    Simulation(AdvanceError),
    Queue(QueueError),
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
