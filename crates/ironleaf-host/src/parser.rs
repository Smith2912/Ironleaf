//! Original bounded ASCII operator grammar; parsing never touches host state.

use ironleaf_integration::lifecycle::UnloadPolicy;
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::BlockCommand;

use crate::{CommandLimits, HostCommand, ParseError};

/// Validate the complete batch before allocating or emitting its command vector.
pub fn parse_commands(input: &[u8], limits: CommandLimits) -> Result<Vec<HostCommand>, ParseError> {
    if input.len() > limits.maximum_input_bytes {
        return Err(ParseError::InputLimit);
    }
    let mut count = 0usize;
    for (index, raw) in input.split(|byte| *byte == b'\n').enumerate() {
        if parse_line(raw, index + 1, limits)?.is_some() {
            if count == limits.maximum_commands {
                return Err(ParseError::CommandLimit);
            }
            count += 1;
        }
    }
    let mut commands = Vec::new();
    commands
        .try_reserve_exact(count)
        .map_err(|_| ParseError::AllocationCapacity)?;
    for (index, raw) in input.split(|byte| *byte == b'\n').enumerate() {
        if let Some(command) = parse_line(raw, index + 1, limits)? {
            commands.push(command);
        }
    }
    Ok(commands)
}

fn parse_line(
    raw: &[u8],
    line: usize,
    limits: CommandLimits,
) -> Result<Option<HostCommand>, ParseError> {
    if raw.len() > limits.maximum_line_bytes {
        return Err(ParseError::LineLimit { line });
    }
    if !raw.is_ascii() {
        return Err(ParseError::NonAscii { line });
    }
    let body = raw.strip_suffix(b"\r").unwrap_or(raw);
    if body
        .iter()
        .any(|byte| byte.is_ascii_control() && *byte != b'\t')
    {
        return Err(ParseError::InvalidCommand { line });
    }
    let text = std::str::from_utf8(body).map_err(|_| ParseError::NonAscii { line })?;
    let mut tokens = [""; 6];
    let mut count = 0;
    for token in text.split([' ', '\t']).filter(|token| !token.is_empty()) {
        if count == tokens.len() {
            return Err(ParseError::InvalidCommand { line });
        }
        tokens[count] = token;
        count += 1;
    }
    if count == 0 {
        return Ok(None);
    }
    let command = match &tokens[..count] {
        ["status"] => HostCommand::Status,
        ["create", x, z, default] => HostCommand::Create {
            position: ChunkPos {
                x: signed(x, line)?,
                z: signed(z, line)?,
            },
            default_state: BlockState(unsigned(default, line)?),
        },
        ["load", x, z] => HostCommand::Load(ChunkPos {
            x: signed(x, line)?,
            z: signed(z, line)?,
        }),
        ["edit", x, y, z, expected, replacement] => HostCommand::Edit(BlockCommand {
            position: BlockPos {
                x: signed(x, line)?,
                y: signed(y, line)?,
                z: signed(z, line)?,
            },
            expected: BlockState(unsigned(expected, line)?),
            replacement: BlockState(unsigned(replacement, line)?),
        }),
        ["checkpoint"] => HostCommand::Checkpoint,
        ["unload", "clean"] => HostCommand::Unload(UnloadPolicy::RequireClean),
        ["unload", "discard"] => HostCommand::Unload(UnloadPolicy::DiscardDirty),
        _ => return Err(ParseError::InvalidCommand { line }),
    };
    Ok(Some(command))
}

fn signed(token: &str, line: usize) -> Result<i32, ParseError> {
    let digits = token.strip_prefix('-').unwrap_or(token);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ParseError::InvalidInteger { line });
    }
    token
        .parse()
        .map_err(|_| ParseError::InvalidInteger { line })
}

fn unsigned(token: &str, line: usize) -> Result<u32, ParseError> {
    if token.is_empty() || !token.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ParseError::InvalidInteger { line });
    }
    token
        .parse()
        .map_err(|_| ParseError::InvalidInteger { line })
}
