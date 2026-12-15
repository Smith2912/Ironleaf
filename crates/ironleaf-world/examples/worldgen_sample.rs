//! One full Ironleaf chunk for the offline section 4 comparison.
//! stdout contains an ASCII identity and palette, a blank line, then
//! big-endian (state u16, sky u8, block light u8) records in Y/Z/X order.
#![forbid(unsafe_code)]

use ironleaf_model::{BlockState, MAX_VANILLA_BLOCK_STATE};
use ironleaf_model::{ChunkPos, DimensionId, VanillaBlockState, blocks};
use ironleaf_world::chunk_light::{ChunkLightData, vanilla_light_shape_props};
use ironleaf_world::vanilla_generator::{ChunkStatus, VanillaChunkGenerator};
use ironleaf_world::{ChunkSnapshot, ChunkStore, LocalBlockPos};
use std::collections::BTreeSet;
use std::error::Error;
use std::io::{self, BufWriter, Read, Write};

fn state_key(state: VanillaBlockState) -> Result<String, Box<dyn Error>> {
    let meta = blocks::state_to_block(state)
        .and_then(blocks::block_meta)
        .ok_or("unknown generated block")?;
    // 26.3 encodes the default state as a bare identifier in the disk palette.
    if meta.default_state == state {
        return Ok(format!("minecraft:{}[]", meta.name));
    }
    let mut properties = blocks::unpack_properties(state).ok_or("invalid generated state")?;
    properties.sort_unstable();
    let pairs = properties
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!("minecraft:{}[{pairs}]", meta.name))
}

fn coordinate(arg: &str) -> Result<i32, Box<dyn Error>> {
    let value = arg.parse()?;
    if !(-1_874_990..=1_874_990).contains(&value) {
        return Err("chunk and generation neighborhood must fit within world bounds".into());
    }
    Ok(value)
}

// Load exactly nine full-height chunks of state IDs. Supplying only blocks
// keeps the saved light values independent of the candidate calculation.
fn relight(dimension: DimensionId, center: ChunkPos) -> Result<ChunkLightData, Box<dyn Error>> {
    let geometry = dimension.geometry();
    let volume = usize::from(geometry.height) * 256;
    let mut store = ChunkStore::new_with_geometry(geometry, BlockState(0), 9, volume);
    let mut input = io::stdin().lock();
    let mut bytes = vec![0; volume * 2];
    for dz in -1..=1 {
        for dx in -1..=1 {
            input.read_exact(&mut bytes)?;
            let mut entries = Vec::new();
            for (i, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
                let id = u16::from_be_bytes([pair[0], pair[1]]);
                let state = VanillaBlockState::from_raw(u32::from(id)).ok_or("unknown state ID")?;
                if state != VanillaBlockState::AIR {
                    let pos = LocalBlockPos {
                        x: (i % 16) as u8,
                        z: ((i / 16) % 16) as u8,
                        y: geometry.min_y + (i / 256) as i32,
                    };
                    entries.push((pos, state.as_block_state()));
                }
            }
            let snapshot = ChunkSnapshot {
                position: ChunkPos {
                    x: center.x + dx,
                    z: center.z + dz,
                },
                default_state: BlockState(0),
                entries,
            };
            store
                .restore_chunk(&snapshot)
                .map_err(|_| "invalid reference snapshot")?;
        }
    }
    if input.read(&mut [0])? != 0 {
        return Err("excess reference data".into());
    }
    ChunkLightData::compute_with_neighbors_with_shapes(&store, center, vanilla_light_shape_props)
        .ok_or_else(|| "missing center".into())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).take(10).collect();
    let mut out = BufWriter::new(io::stdout().lock());
    if args == ["--registry"] {
        for id in 0..=MAX_VANILLA_BLOCK_STATE {
            writeln!(out, "{}", state_key(VanillaBlockState(id))?)?;
        }
        return Ok(out.flush()?);
    }
    let [mode, dimension, x, z, extra @ ..] = args.as_slice() else {
        return Err("usage: worldgen_sample SEED DIMENSION CHUNK_X CHUNK_Z".into());
    };

    let dimension = DimensionId::from_key(dimension).ok_or("unknown dimension")?;
    let position = ChunkPos {
        x: coordinate(x)?,
        z: coordinate(z)?,
    };
    if mode == "--relight" && extra.is_empty() {
        let light = relight(dimension, position)?;
        let geometry = dimension.geometry();
        for y in geometry.min_y..geometry.max_y() {
            for z in 0..16 {
                for x in 0..16 {
                    out.write_all(&[light.sky_light(x, y, z), light.block_light(x, y, z)])?;
                }
            }
        }
        return Ok(out.flush()?);
    }
    let seed = mode.parse::<i64>()?;
    let mut generator = VanillaChunkGenerator::new(dimension, seed)?;
    if !extra.is_empty() {
        let [flag, x0, z0, x1, z1] = extra else {
            return Err(
                "expected --batch or --serpentine-batch followed by MIN_X MIN_Z MAX_X MAX_Z".into(),
            );
        };
        let (x0, z0) = (coordinate(x0)?, coordinate(z0)?);
        let (x1, z1) = (coordinate(x1)?, coordinate(z1)?);
        if !matches!(flag.as_str(), "--batch" | "--serpentine-batch")
            || x1 - x0 >= 4
            || z1 - z0 >= 4
            || !(x0..=x1).contains(&position.x)
            || !(z0..=z1).contains(&position.z)
        {
            return Err("batch must contain the target and be at most 4x4 chunks".into());
        }
        // Use the same generator for the entire request. No reference data is
        // supplied here. Feature writes into neighbors persist across calls.
        for x in x0..=x1 {
            let reverse = flag == "--serpentine-batch" && (x - x0) % 2 != 0;
            for offset in 0..=(z1 - z0) {
                let z = if reverse { z1 - offset } else { z0 + offset };
                generator.generate_chunk_to_status(ChunkPos { x, z }, ChunkStatus::Features)?;
            }
        }
    }
    let chunk = generator.generate_chunk(position)?;
    let light = chunk.light.ok_or("no chunk lighting")?;
    let height = usize::from(chunk.geometry.height);
    if chunk.blocks_y_fast.len() != height * 256 {
        return Err("incomplete block data".into());
    }
    writeln!(
        out,
        "ILWG1 {seed} {} {} {} {} {height}",
        dimension.as_str(),
        position.x,
        position.z,
        chunk.geometry.min_y
    )?;
    for state in chunk.blocks_y_fast.iter().copied().collect::<BTreeSet<_>>() {
        writeln!(out, "{} {}", state.0, state_key(state)?)?;
    }
    writeln!(out)?;
    for dy in 0..height {
        let y = chunk.geometry.min_y + dy as i32;
        for z in 0..16_u8 {
            for x in 0..16_u8 {
                let column = usize::from(z) * 16 + usize::from(x);
                let state = chunk.blocks_y_fast[column * height + dy];
                out.write_all(&u16::try_from(state.0)?.to_be_bytes())?;
                out.write_all(&[light.sky_light(x, y, z), light.block_light(x, y, z)])?;
            }
        }
    }
    out.flush()?;
    Ok(())
}
