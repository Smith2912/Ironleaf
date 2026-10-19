//! Offline view of original ILCS snapshots, using the existing public decoder.
//! This selects no generator, semantic registry, phase, biome or vanilla identity.
use std::env;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

use ironleaf_world::ChunkSnapshot;
use ironleaf_world::snapshot::{SnapshotLimits, decode_snapshot, validate_snapshot};

const MAX_ENTRIES: usize = 131_072;
const MAX_INPUT_BYTES: usize = 24 + MAX_ENTRIES * 10;
const MAX_OUTPUT_BYTES: usize = 16 * 1024 * 1024;
const LIMITS: SnapshotLimits = SnapshotLimits {
    maximum_bytes: MAX_INPUT_BYTES,
    maximum_entries: MAX_ENTRIES,
};

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn linked(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    false
}

fn plain_path(path: &Path, file: bool) -> io::Result<()> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir()?.join(path)
    };
    for (index, ancestor) in absolute.ancestors().enumerate() {
        let metadata = fs::symlink_metadata(ancestor)?;
        if linked(&metadata)
            || if index == 0 && file {
                !metadata.is_file()
            } else {
                !metadata.is_dir()
            }
        {
            return Err(invalid("regular unlinked input/output parent required"));
        }
    }
    Ok(())
}

fn render(snapshot: &ChunkSnapshot) -> io::Result<String> {
    validate_snapshot(snapshot, LIMITS).map_err(|error| invalid(format!("{error:?}")))?;
    let bound = snapshot
        .entries
        .len()
        .checked_mul(64)
        .and_then(|value| value.checked_add(256))
        .filter(|value| *value <= MAX_OUTPUT_BYTES)
        .ok_or_else(|| invalid("output byte bound"))?;
    let mut output = String::new();
    output
        .try_reserve_exact(bound)
        .map_err(|_| invalid("output allocation capacity"))?;
    write!(
        output,
        "{{\"schema\":\"ironleaf-candidate-snapshot-view-v1\",\"position\":[{},{}],\"default_state\":{},\"entries\":[",
        snapshot.position.x, snapshot.position.z, snapshot.default_state.0
    )
    .map_err(|_| invalid("JSON formatting"))?;
    for (index, (position, state)) in snapshot.entries.iter().enumerate() {
        if index != 0 {
            output.push(',');
        }
        write!(
            output,
            "[{},{},{},{}]",
            position.x, position.y, position.z, state.0
        )
        .map_err(|_| invalid("JSON formatting"))?;
    }
    output.push_str("]}\n");
    if output.len() > MAX_OUTPUT_BYTES {
        return Err(invalid("output byte bound"));
    }
    Ok(output)
}

fn output_leaf(path: &Path) -> io::Result<()> {
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| invalid("plain output filename required"))?;
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.ends_with('.')
        || !name
            .bytes()
            .all(|value| value.is_ascii_alphanumeric() || b"._-".contains(&value))
    {
        return Err(invalid("plain output filename required"));
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (1..=9).any(|number| stem == format!("COM{number}") || stem == format!("LPT{number}"))
    {
        return Err(invalid("reserved output filename"));
    }
    Ok(())
}

fn export(input: &Path, output: &Path) -> io::Result<()> {
    output_leaf(output)?;
    plain_path(input, true)?;
    let mut raw = Vec::new();
    raw.try_reserve_exact(MAX_INPUT_BYTES + 1)
        .map_err(|_| invalid("input allocation capacity"))?;
    File::open(input)?
        .take((MAX_INPUT_BYTES + 1) as u64)
        .read_to_end(&mut raw)?;
    let snapshot = decode_snapshot(&raw, LIMITS)
        .map_err(|error| invalid(format!("original snapshot refused: {error:?}")))?;
    let encoded = render(&snapshot)?;
    // Validate everything before creating an exclusive output; preserve inputs.
    let parent = output
        .parent()
        .filter(|value| !value.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    plain_path(parent, false)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?;
    file.write_all(encoded.as_bytes())?;
    file.flush()
}

fn run() -> io::Result<()> {
    let arguments: Vec<_> = env::args_os().skip(1).take(3).collect();
    if arguments.len() != 2 {
        return Err(invalid(
            "usage: export_snapshot_observation INPUT.ilcs OUTPUT.json",
        ));
    }
    export(Path::new(&arguments[0]), Path::new(&arguments[1]))
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("candidate snapshot export refused: {error}");
            std::process::ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::render;
    use ironleaf_model::{BlockState, ChunkPos};
    use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

    #[test]
    fn output_leaf_rejects_streams_and_devices_without_touching_files() {
        for name in [
            "snapshot.ilcs:extra.json",
            "NUL",
            "CON.json",
            "com1.json",
            "LPT9",
            "out.",
            "out ",
        ] {
            assert!(super::output_leaf(std::path::Path::new(name)).is_err());
        }
        assert!(super::output_leaf(std::path::Path::new("out.json")).is_ok());
    }

    #[test]
    fn empty_snapshot_retains_explicit_non_air_default_and_negative_chunk() -> std::io::Result<()> {
        let snapshot = ChunkSnapshot {
            position: ChunkPos { x: -1, z: -2 },
            default_state: BlockState(17),
            entries: vec![],
        };
        assert_eq!(
            render(&snapshot)?,
            "{\"schema\":\"ironleaf-candidate-snapshot-view-v1\",\"position\":[-1,-2],\"default_state\":17,\"entries\":[]}\n"
        );
        Ok(())
    }

    #[test]
    fn exact_signed_and_unsigned_extremes_preserve_original_order() -> std::io::Result<()> {
        let snapshot = ChunkSnapshot {
            position: ChunkPos {
                x: i32::MIN,
                z: i32::MAX,
            },
            default_state: BlockState(5),
            entries: vec![
                (
                    LocalBlockPos {
                        x: 0,
                        y: i32::MIN,
                        z: 15,
                    },
                    BlockState(u32::MAX),
                ),
                (
                    LocalBlockPos {
                        x: 15,
                        y: i32::MAX,
                        z: 0,
                    },
                    BlockState(0),
                ),
            ],
        };
        assert_eq!(
            render(&snapshot)?,
            "{\"schema\":\"ironleaf-candidate-snapshot-view-v1\",\"position\":[-2147483648,2147483647],\"default_state\":5,\"entries\":[[0,-2147483648,15,4294967295],[15,2147483647,0,0]]}\n"
        );
        Ok(())
    }

    #[test]
    fn malformed_sparse_view_refuses_instead_of_sorting_or_dropping_entries() {
        let snapshot = ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(0),
            entries: vec![(LocalBlockPos { x: 0, y: 0, z: 0 }, BlockState(0))],
        };
        assert!(render(&snapshot).is_err());
    }
}
