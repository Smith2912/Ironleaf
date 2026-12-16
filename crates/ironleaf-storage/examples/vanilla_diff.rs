//! Compare one stopped 26.3 terrain snapshot with a freshly generated center
//! and its eight neighbors. See docs/QUALIFICATION.md for evidence boundaries.
#![forbid(unsafe_code)]

use ironleaf_model::{BlockState, ChunkPos, DimensionId, VanillaBlockState, blocks};
use ironleaf_storage::anvil::{Tag, chunk::SerializableChunkData, read_terrain_snapshot};
use ironleaf_world::{
    ChunkStore,
    chunk_light::{ChunkLightData, vanilla_light_shape_props},
    vanilla_generator::VanillaChunkGenerator,
};
use std::{env, error::Error, path::Path, process::ExitCode};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn generate(
    dim: DimensionId,
    seed: i64,
    pos: ChunkPos,
) -> Result<(Vec<VanillaBlockState>, ChunkLightData)> {
    // Keep the complete decoration and lighting window within the world border.
    if [pos.x, pos.z].iter().any(|c| c.unsigned_abs() > 1_874_990) {
        return Err("chunk outside the supported generation window".into());
    }
    let geometry = dim.geometry();
    let mut store = ChunkStore::new_with_geometry(
        geometry,
        BlockState(0),
        9,
        256 * usize::from(geometry.height),
    );
    let mut generator = VanillaChunkGenerator::new(dim, seed)?;
    let mut blocks = None;
    for x in pos.x - 1..=pos.x + 1 {
        for z in pos.z - 1..=pos.z + 1 {
            let chunk = generator.generate_chunk(ChunkPos { x, z })?;
            store
                .restore_chunk(&chunk.snapshot)
                .map_err(|e| format!("restore {x},{z}: {e:?}"))?;
            if chunk.position == pos {
                blocks = Some(chunk.blocks_y_fast);
            }
        }
    }
    let light = ChunkLightData::compute_with_neighbors_for_sky_with_shapes(
        &store,
        pos,
        dim.has_skylight(),
        vanilla_light_shape_props,
    )
    .ok_or("missing generated light")?;
    Ok((blocks.ok_or("missing generated center")?, light))
}

#[derive(Default, Debug, PartialEq)]
struct Diff {
    cells: usize,
    blocks: usize,
    sky: usize,
    emitted: usize,
}

fn nibble(layer: &[u8], i: usize) -> u8 {
    (layer[i / 2] >> (4 * (i % 2))) & 15
}

fn compare(
    reference: &SerializableChunkData,
    dim: DimensionId,
    blocks: &[VanillaBlockState],
    light: &ChunkLightData,
) -> Result<Diff> {
    let g = dim.geometry();
    let height = usize::from(g.height);
    let bottom = g.min_y / 16;
    let top = bottom + g.section_count as i32;
    if reference.min_section != bottom
        || blocks.len() != 256 * height
        || light.min_y() != g.min_y
        || light.section_count() != g.section_count
        || !matches!(reference.metadata.get("Status"), Some(Tag::String(s)) if s == "minecraft:full")
        || reference.metadata.get("isLightOn") != Some(&Tag::Byte(1))
    {
        return Err("requires a full, lit chunk with matching dimension geometry".into());
    }

    let mut diff = Diff::default();
    // Empty sections without allocated layers inherit the bottom row above.
    // An occupied section has a layer, but all-zero arrays can be omitted on disk.
    // Include upper padding when present. Missing block light is dark.
    let mut sky_above = [if dim.has_skylight() { 15 } else { 0 }; 256];
    let mut shown = 0;
    for sy in (bottom..=top).rev() {
        let section = reference.sections.iter().find(|s| i32::from(s.y) == sy);
        let sky = section.and_then(|s| s.sky_light.as_deref());
        if let Some(layer) = sky {
            for (col, value) in sky_above.iter_mut().enumerate() {
                *value = nibble(layer, col);
            }
        }
        if sy == top {
            continue;
        }
        let section = section.ok_or_else(|| format!("missing terrain section {sy}"))?;
        let states = section
            .blocks
            .as_ref()
            .ok_or_else(|| format!("missing blocks in section {sy}"))?;
        if sky.is_none() && states.iter().any(|&s| !blocks::is_air(s)) {
            sky_above.fill(0);
        }
        for (i, state) in states.iter().enumerate() {
            let col = i % 256;
            let x = (col % 16) as u8;
            let z = (col / 16) as u8;
            let y = sy * 16 + (i / 256) as i32;
            let expected = (
                state.0,
                sky.map_or(sky_above[col], |l| nibble(l, i)),
                section.block_light.as_deref().map_or(0, |l| nibble(l, i)),
            );
            let actual = (
                blocks[col * height + (y - g.min_y) as usize].0,
                light.sky_light(x, y, z),
                light.block_light(x, y, z),
            );
            diff.cells += 1;
            diff.blocks += usize::from(expected.0 != actual.0);
            diff.sky += usize::from(expected.1 != actual.1);
            diff.emitted += usize::from(expected.2 != actual.2);
            if expected != actual && shown < 8 {
                println!(
                    "xyz=({},{y},{}) reference={expected:?} generated={actual:?}",
                    reference.pos.x * 16 + i32::from(x),
                    reference.pos.z * 16 + i32::from(z)
                );
                shown += 1;
            }
        }
    }
    if diff.cells != height * 256 {
        return Err("incomplete block coverage".into());
    }
    Ok(diff)
}

fn run() -> Result<ExitCode> {
    let args: Vec<_> = env::args_os().skip(1).take(6).collect();
    let [dir, seed, dimension, x, z] = args.as_slice() else {
        return Err("usage: vanilla_diff REGION_DIR SEED DIMENSION CHUNK_X CHUNK_Z".into());
    };
    let dim = dimension
        .to_str()
        .and_then(DimensionId::from_key)
        .ok_or("unknown dimension")?;
    let seed = seed.to_str().ok_or("invalid seed")?.parse()?;
    let pos = ChunkPos {
        x: x.to_str().ok_or("invalid x")?.parse()?,
        z: z.to_str().ok_or("invalid z")?.parse()?,
    };
    let reference = read_terrain_snapshot(Path::new(dir), pos)?.ok_or("reference chunk missing")?;
    let (blocks, light) = generate(dim, seed, pos)?;
    let diff = compare(&reference, dim, &blocks, &light)?;
    println!(
        "seed={seed} dimension={} chunk=({},{}) cells={} block_diffs={} sky_diffs={} block_light_diffs={}",
        dim.as_str(),
        pos.x,
        pos.z,
        diff.cells,
        diff.blocks,
        diff.sky,
        diff.emitted
    );
    Ok(if diff.blocks + diff.sky + diff.emitted == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("comparison refused: {e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_storage::anvil::chunk::Section;

    fn fixture(dim: DimensionId) -> SerializableChunkData {
        let g = dim.geometry();
        let mut chunk = SerializableChunkData::new(ChunkPos { x: -1, z: 2 }, g.min_y / 16);
        chunk.metadata.insert("isLightOn".into(), Tag::Byte(1));
        for i in 0..g.section_count {
            let mut s = Section::empty((chunk.min_section + i as i32) as i8);
            s.blocks = Some(vec![VanillaBlockState(0); 4096]);
            chunk.sections.push(s);
        }
        chunk
    }

    #[test]
    fn compares_full_height_and_both_nibbles() -> Result<()> {
        let dim = DimensionId::Overworld;
        let mut reference = fixture(dim);
        let mut blocks = vec![VanillaBlockState(0); 98304];
        let light = ChunkLightData::from_raw_layers(
            -64,
            24,
            0x1ff_fffe,
            0,
            0,
            0,
            vec![[255; 2048]; 24],
            vec![],
        );
        reference.sections[23].sky_light = Some(vec![255; 2048]);
        let col = 3 + 16 * 7;
        blocks[col * 384 + 383] = VanillaBlockState(1);
        reference.sections[23].blocks.as_mut().ok_or("no palette")?[col + 256 * 15] =
            VanillaBlockState(1);
        let equal = compare(&reference, dim, &blocks, &light)?;
        assert_eq!(
            equal,
            Diff {
                cells: 98304,
                ..Diff::default()
            }
        );
        reference.sections[0].block_light = Some(vec![0; 2048]);
        reference.sections[0]
            .block_light
            .as_mut()
            .ok_or("no layer")?[0] = 0x70;
        reference.sections[0].sky_light = Some(vec![255; 2048]);
        reference.sections[0].sky_light.as_mut().ok_or("no layer")?[0] = 0xfa;
        blocks[0] = VanillaBlockState(1);
        assert_eq!(
            compare(&reference, dim, &blocks, &light)?,
            Diff {
                cells: 98304,
                blocks: 1,
                sky: 1,
                emitted: 1
            }
        );
        assert_eq!(nibble(&[0x7a], 0), 10);
        assert_eq!(nibble(&[0x7a], 1), 7);
        Ok(())
    }

    #[test]
    fn omitted_dark_layer_does_not_propagate_open_sky_through_rock() -> Result<()> {
        let dim = DimensionId::Overworld;
        let mut reference = fixture(dim);
        reference.sections[7].blocks = Some(vec![VanillaBlockState(1); 4096]);
        let mut blocks = vec![VanillaBlockState(0); 98304];
        for column in blocks.as_chunks_mut::<384>().0 {
            column[112..128].fill(VanillaBlockState(1));
        }
        let light = ChunkLightData::from_raw_layers(
            -64,
            24,
            0x1ff_fe00,
            0,
            0,
            0,
            vec![[255; 2048]; 16],
            vec![],
        );
        assert_eq!(
            compare(&reference, dim, &blocks, &light)?,
            Diff {
                cells: 98304,
                ..Diff::default()
            }
        );
        Ok(())
    }

    #[test]
    fn refuses_partial_unlit_wrong_geometry_and_out_of_range() {
        let dim = DimensionId::Nether;
        let mut reference = fixture(dim);
        let blocks = vec![VanillaBlockState(0); 65536];
        let light = ChunkLightData::from_raw_layers(0, 16, 0, 0, 0, 0, vec![], vec![]);
        assert!(compare(&reference, DimensionId::Overworld, &blocks, &light).is_err());
        reference.metadata.remove("isLightOn");
        assert!(compare(&reference, dim, &blocks, &light).is_err());
        reference.metadata.insert("isLightOn".into(), Tag::Byte(1));
        reference.sections.pop();
        assert!(compare(&reference, dim, &blocks, &light).is_err());
        assert!(generate(dim, 0, ChunkPos { x: i32::MIN, z: 0 }).is_err());
    }

    #[test]
    fn full_end_generation_samples_a_negative_region() -> Result<()> {
        let dim = DimensionId::End;
        let reference = fixture(dim);
        let (blocks, light) = generate(dim, 42, reference.pos)?;
        let diff = compare(&reference, dim, &blocks, &light)?;
        assert_eq!(diff.cells, 65536);
        assert!(diff.blocks > 0);
        // The empty reference has open sky throughout. The generated End
        // island shades part of the chunk, so only those cells should differ.
        let mut shaded = 0;
        for z in 0..16 {
            for x in 0..16 {
                assert_eq!(light.sky_light(x, 255, z), 15);
                shaded += (0..256).filter(|&y| light.sky_light(x, y, z) < 15).count();
            }
        }
        assert!(shaded > 0);
        assert_eq!(diff.sky, shaded);
        Ok(())
    }
}
