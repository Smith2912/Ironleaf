//! Independent operator grammar fixture source; compile only.
use ironleaf_host::{CommandLimits, HostCommand, ParseError, parse_commands};
use ironleaf_integration::lifecycle::UnloadPolicy;
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::BlockCommand;
fn limits() -> CommandLimits {
    CommandLimits {
        maximum_input_bytes: 4096,
        maximum_line_bytes: 256,
        maximum_commands: 32,
    }
}

#[test]
fn exact_commands_extrema_crlf_and_spacing() -> Result<(), ParseError> {
    let input = b"\tstatus \r\ncreate -2147483648 2147483647 4294967295\nload -1 0\nedit -1 -64 0 0 4294967295\ncheckpoint\nunload clean\nunload discard\n";
    assert_eq!(
        parse_commands(input, limits())?,
        vec![
            HostCommand::Status,
            HostCommand::Create {
                position: ChunkPos {
                    x: i32::MIN,
                    z: i32::MAX
                },
                default_state: BlockState(u32::MAX)
            },
            HostCommand::Load(ChunkPos { x: -1, z: 0 }),
            HostCommand::Edit(BlockCommand {
                position: BlockPos {
                    x: -1,
                    y: -64,
                    z: 0
                },
                expected: BlockState(0),
                replacement: BlockState(u32::MAX)
            }),
            HostCommand::Checkpoint,
            HostCommand::Unload(UnloadPolicy::RequireClean),
            HostCommand::Unload(UnloadPolicy::DiscardDirty),
        ]
    );
    Ok(())
}

#[test]
fn exact_independent_input_line_command_bounds() -> Result<(), ParseError> {
    let exact = CommandLimits {
        maximum_input_bytes: 6,
        maximum_line_bytes: 6,
        maximum_commands: 1,
    };
    assert_eq!(parse_commands(b"status", exact)?, vec![HostCommand::Status]);
    assert_eq!(
        parse_commands(b"status\n", exact),
        Err(ParseError::InputLimit)
    );
    assert_eq!(
        parse_commands(
            b"status",
            CommandLimits {
                maximum_line_bytes: 5,
                ..exact
            }
        ),
        Err(ParseError::LineLimit { line: 1 })
    );
    assert_eq!(
        parse_commands(
            b"status",
            CommandLimits {
                maximum_commands: 0,
                ..exact
            }
        ),
        Err(ParseError::CommandLimit)
    );
    assert_eq!(
        parse_commands(
            b"\nstatus\r\n",
            CommandLimits {
                maximum_line_bytes: 6,
                ..limits()
            }
        ),
        Err(ParseError::LineLimit { line: 2 })
    );
    assert_eq!(
        parse_commands(
            b"status\nstatus",
            CommandLimits {
                maximum_commands: 1,
                ..limits()
            }
        ),
        Err(ParseError::CommandLimit)
    );
    Ok(())
}

#[test]
fn blank_lines_bounded_and_huge_config_reserves_actual_count() -> Result<(), ParseError> {
    let zero = CommandLimits {
        maximum_input_bytes: 0,
        maximum_line_bytes: 0,
        maximum_commands: 0,
    };
    assert!(parse_commands(b"", zero)?.is_empty());
    assert!(
        parse_commands(
            b" \t\r\n\n",
            CommandLimits {
                maximum_commands: 0,
                ..limits()
            }
        )?
        .is_empty()
    );
    assert_eq!(
        parse_commands(
            b" \t",
            CommandLimits {
                maximum_line_bytes: 1,
                ..limits()
            }
        ),
        Err(ParseError::LineLimit { line: 1 })
    );
    assert_eq!(
        parse_commands(
            b"status",
            CommandLimits {
                maximum_commands: usize::MAX,
                ..limits()
            }
        )?,
        vec![HostCommand::Status]
    );
    Ok(())
}

#[test]
fn exact_arity_case_controls_nonascii_and_finish_are_rejected() {
    for input in [
        &b"STATUS"[..],
        b"status extra",
        b"create 0 0",
        b"edit 0 0 0 1 2 extra",
        b"unload",
        b"unload force",
        b"finish",
        b"# comment",
        b"status\0",
        b"sta\rtus",
        b"status\x0b",
        b"status\x7f",
    ] {
        assert_eq!(
            parse_commands(input, limits()),
            Err(ParseError::InvalidCommand { line: 1 })
        );
    }
    assert_eq!(
        parse_commands(b"status\n\xff", limits()),
        Err(ParseError::NonAscii { line: 2 })
    );
    assert_eq!(
        parse_commands("status\n\u{e9}".as_bytes(), limits()),
        Err(ParseError::NonAscii { line: 2 })
    );
}

#[test]
fn invalid_integer_signs_overflow_and_whole_batch_failure() {
    for input in [
        &b"load +1 0"[..],
        b"load - 0",
        b"load 2147483648 0",
        b"load -2147483649 0",
        b"create 0 0 -1",
        b"create 0 0 +1",
        b"create 0 0 4294967296",
        b"edit 0 0 0 1 1x",
    ] {
        assert_eq!(
            parse_commands(input, limits()),
            Err(ParseError::InvalidInteger { line: 1 })
        );
    }
    assert_eq!(
        parse_commands(b"create 0 0 0\nedit 0 0 0 0 1\nunknown", limits()),
        Err(ParseError::InvalidCommand { line: 3 })
    );
    assert_eq!(
        parse_commands(b"create 0 0 0\nload 999999999999 0", limits()),
        Err(ParseError::InvalidInteger { line: 2 })
    );
}
