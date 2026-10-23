//! Offline actual-output diagnostic for the existing original column generator.
//! No vanilla reference, registry, runtime, saved world or native server is used.
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path};

use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_world::admitted_snapshot_export::render_snapshot_view;
use ironleaf_world::generation::{GenerationLimits, GenerationSpec, generate_chunk};
use ironleaf_world::snapshot::{SnapshotLimits, encode_snapshot};

const MINIMUM_Y: i32 = -64;
const MAXIMUM_Y: i32 = 320;
const MAXIMUM_ENTRIES: usize = 16 * 16 * 384;
const MAXIMUM_SNAPSHOT_BYTES: usize = 24 + MAXIMUM_ENTRIES * 10;
const MAXIMUM_VIEW_BYTES: usize = 16 * 1024 * 1024;
const SNAPSHOT_LIMITS: SnapshotLimits = SnapshotLimits {
    maximum_bytes: MAXIMUM_SNAPSHOT_BYTES,
    maximum_entries: MAXIMUM_ENTRIES,
};

fn refused(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn check_output_root(root: &Path) -> io::Result<()> {
    if !root.is_absolute()
        || root
            .components()
            .any(|part| matches!(part, Component::ParentDir | Component::CurDir))
    {
        return Err(refused("one absolute owned output directory required"));
    }
    for ancestor in root.ancestors() {
        let metadata = fs::symlink_metadata(ancestor)?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(refused("ordinary output directory ancestry required"));
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return Err(refused("reparse output ancestry refused"));
            }
        }
    }
    Ok(())
}

fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut output = OpenOptions::new().write(true).create_new(true).open(path)?;
    output.write_all(bytes)?;
    output.flush()
}

fn run() -> io::Result<()> {
    let arguments: Vec<_> = env::args_os().skip(1).take(2).collect();
    if arguments.len() != 1 {
        return Err(refused(
            "usage: ironleaf-vanilla-comparison-producer-candidate OWNED_ABSOLUTE_OUTPUT_DIRECTORY",
        ));
    }
    let root = Path::new(&arguments[0]);
    check_output_root(root)?;
    let names = [
        "candidate-seed0-origin.ilcs",
        "candidate-seed0-origin.view.json",
        "candidate-seed0-origin.receipt.json",
    ];
    for name in names {
        match fs::symlink_metadata(root.join(name)) {
            Ok(_) => return Err(refused("candidate output already exists")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    // These two IDs are caller-defined experiment values, not native registry IDs.
    let generated = generate_chunk(
        GenerationSpec {
            position: ChunkPos { x: 0, z: 0 },
            seed: 0,
            minimum_y: MINIMUM_Y,
            maximum_y: MAXIMUM_Y,
            default_state: BlockState(0),
            fill_state: BlockState(1),
        },
        GenerationLimits {
            maximum_samples: 256,
            maximum_draws: 4096,
            maximum_entries: MAXIMUM_ENTRIES,
        },
    )
    .map_err(|error| refused(format!("original generation refused: {error:?}")))?;
    let snapshot = encode_snapshot(&generated.snapshot, SNAPSHOT_LIMITS)
        .map_err(|error| refused(format!("original snapshot refused: {error:?}")))?;
    let view = render_snapshot_view(&generated.snapshot, SNAPSHOT_LIMITS, MAXIMUM_VIEW_BYTES)
        .map_err(|error| refused(format!("original view refused: {error:?}")))?;
    let receipt = format!(
        concat!(
            "{{\"schema\":\"ironleaf-current-column-diagnostic-v1\",",
            "\"requested_reference\":{{\"version\":\"26.3\",\"protocol\":777,",
            "\"data_version\":5023,\"seed\":0,\"dimension\":\"minecraft:overworld\",",
            "\"level_type\":\"minecraft:normal\",\"effective_settings\":null}},",
            "\"actual_generator\":\"ironleaf:random-columns-v1\",",
            "\"position\":[0,0],\"vertical\":[-64,320],\"block_cells\":98304,",
            "\"caller_state_mapping\":[{{\"id\":0,\"name\":\"minecraft:air\",\"properties\":{{}}}},",
            "{{\"id\":1,\"name\":\"minecraft:stone\",\"properties\":{{}}}}],",
            "\"mapping_scope\":\"this-explicit-caller-only-not-native-registry\",",
            "\"samples\":{},\"draws\":{},\"entries\":{},",
            "\"snapshot_bytes\":{},\"view_bytes\":{},",
            "\"unsupported\":[\"vanilla-normal-generator-settings\",\"biomes\",",
            "\"heightmaps\",\"structures\",\"features\",\"ancillary-metadata\"],",
            "\"qualifications\":{{\"native_chunk_path\":false,",
            "\"vanilla_generator_identity\":false,\"genuine_reference_comparison\":false,",
            "\"full_worldgen_parity\":false}}}}\n"
        ),
        generated.samples,
        generated.draws,
        generated.snapshot.entries.len(),
        snapshot.len(),
        view.len(),
    );
    if receipt.len() > 4096 {
        return Err(refused("diagnostic receipt limit"));
    }
    // All generation/render validation precedes output. Receipt is written last.
    // I/O failure preserves partial new files; it is not a successful transaction.
    write_new(&root.join(names[0]), &snapshot)?;
    write_new(&root.join(names[1]), view.as_bytes())?;
    write_new(&root.join(names[2]), receipt.as_bytes())
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("original diagnostic producer refused: {error}");
            std::process::ExitCode::from(2)
        }
    }
}
