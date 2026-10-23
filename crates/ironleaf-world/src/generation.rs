//! Original bounded random-column terrain; no vanilla world-generation claim.
use crate::{
    ChunkSnapshot, LocalBlockPos,
    java_numeric::{JavaRandom48, RandomError},
};
use ironleaf_model::{BlockState, ChunkPos};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenerationSpec {
    pub position: ChunkPos,
    pub seed: i64,
    pub minimum_y: i32,
    /// Exclusive upper bound. An empty range is valid.
    pub maximum_y: i32,
    pub default_state: BlockState,
    pub fill_state: BlockState,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenerationLimits {
    pub maximum_samples: usize,
    pub maximum_draws: usize,
    pub maximum_entries: usize,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerationOutput {
    pub snapshot: ChunkSnapshot,
    pub samples: usize,
    pub draws: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenerationError {
    InvalidRange,
    CoordinateOverflow,
    SampleLimit,
    DrawLimit,
    EntryLimit,
    AllocationCapacity,
}

/// Original noncryptographic mix. Each global column is independent of chunks
/// and generation order; this is not a Java or game seed-derivation algorithm.
fn column_seed(seed: i64, x: i32, z: i32) -> i64 {
    let mixed = (seed as u64)
        .wrapping_add((i64::from(x) as u64).wrapping_mul(31))
        .rotate_left(17)
        ^ (i64::from(z) as u64).wrapping_mul(131).rotate_left(29);
    mixed.wrapping_mul(2_654_435_761).rotate_left(11) as i64
}

/// Samples all 256 heights into fixed storage, counts non-default entries, then
/// reserves only the exact staged output count. No caller/store state is mutated.
pub fn generate_chunk(
    spec: GenerationSpec,
    limits: GenerationLimits,
) -> Result<GenerationOutput, GenerationError> {
    let span = i64::from(spec.maximum_y) - i64::from(spec.minimum_y);
    if !(0..i64::from(i32::MAX)).contains(&span) {
        return Err(GenerationError::InvalidRange);
    }
    let bound = (span + 1) as i32;
    let base_x = i64::from(spec.position.x) * 16;
    let base_z = i64::from(spec.position.z) * 16;
    for coordinate in [base_x, base_x + 15, base_z, base_z + 15] {
        i32::try_from(coordinate).map_err(|_| GenerationError::CoordinateOverflow)?;
    }
    if limits.maximum_samples < 256 {
        return Err(GenerationError::SampleLimit);
    }
    if limits.maximum_draws < 256 {
        return Err(GenerationError::DrawLimit);
    }
    let mut heights = [0u32; 256];
    let mut draws = 0usize;
    let mut count = 0usize;
    for x in 0..16usize {
        for z in 0..16usize {
            let global_x = (base_x + x as i64) as i32;
            let global_z = (base_z + z as i64) as i32;
            let mut random = JavaRandom48::new(column_seed(spec.seed, global_x, global_z));
            let sample = random
                .next_int(bound, limits.maximum_draws - draws)
                .map_err(|error| {
                    if error == RandomError::DrawLimit {
                        GenerationError::DrawLimit
                    } else {
                        GenerationError::InvalidRange
                    }
                })?;
            draws += sample.draws;
            heights[x * 16 + z] = sample.value as u32;
            if spec.fill_state != spec.default_state {
                count = count
                    .checked_add(sample.value as usize)
                    .ok_or(GenerationError::EntryLimit)?;
                if count > limits.maximum_entries {
                    return Err(GenerationError::EntryLimit);
                }
            }
        }
    }
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(count)
        .map_err(|_| GenerationError::AllocationCapacity)?;
    if spec.fill_state != spec.default_state {
        for x in 0..16usize {
            for z in 0..16usize {
                for offset in 0..heights[x * 16 + z] {
                    let y = (i64::from(spec.minimum_y) + i64::from(offset)) as i32;
                    entries.push((
                        LocalBlockPos {
                            x: x as u8,
                            y,
                            z: z as u8,
                        },
                        spec.fill_state,
                    ));
                }
            }
        }
        entries.sort_unstable_by_key(|(position, _)| *position);
    }
    Ok(GenerationOutput {
        snapshot: ChunkSnapshot {
            position: spec.position,
            default_state: spec.default_state,
            entries,
        },
        samples: 256,
        draws,
    })
}

/// Limits for the explicitly partial, caller-defined density materialization.
/// Storage counts the density buffer plus staged snapshot entries, excluding
/// Vec/allocator overhead and the caller's already-bound program/noise state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DensityGenerationLimits {
    pub maximum_samples: usize,
    pub maximum_node_visits: usize,
    pub maximum_entries: usize,
    pub maximum_storage_bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DensityGenerationError {
    Geometry(GenerationError),
    Program(crate::density_program::DensityError),
    SeedMismatch,
    StorageLimit,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DensityGenerationOutput {
    pub snapshot: ChunkSnapshot,
    pub samples: usize,
    pub node_visits: usize,
}

/// Materialize selected scalar samples in z/x/y order, then stage a sparse
/// snapshot in its existing canonical local-position order. Density >0 selects
/// the explicit fill state; all other finite values select the explicit default.
/// This solid/air base stage supplies no aquifer, biome, surface, feature,
/// structure, normal-generator identity or native full-chunk status.
/// All failure paths drop staging; no store or construction credit is mutated.
pub fn generate_density_chunk(
    spec: GenerationSpec,
    program: &mut crate::density_program::BoundDensityProgram<'_>,
    limits: DensityGenerationLimits,
) -> Result<DensityGenerationOutput, DensityGenerationError> {
    use core::mem::size_of;
    let geometry = DensityGenerationError::Geometry;
    if spec.minimum_y < crate::chunk_output::MINIMUM_Y
        || spec.maximum_y > crate::chunk_output::MAXIMUM_Y
        || spec.minimum_y > spec.maximum_y
    {
        return Err(geometry(GenerationError::InvalidRange));
    }
    if spec.seed != program.seed() {
        return Err(DensityGenerationError::SeedMismatch);
    }
    let base_x = i64::from(spec.position.x) * 16;
    let base_z = i64::from(spec.position.z) * 16;
    for value in [base_x, base_x + 15, base_z, base_z + 15] {
        i32::try_from(value).map_err(|_| geometry(GenerationError::CoordinateOverflow))?;
    }
    let height = (spec.maximum_y - spec.minimum_y) as usize;
    let cells = height * 256;
    if cells > limits.maximum_samples {
        return Err(geometry(GenerationError::SampleLimit));
    }
    let density_bytes = cells * size_of::<f32>();
    if density_bytes > limits.maximum_storage_bytes {
        return Err(DensityGenerationError::StorageLimit);
    }
    let mut density = Vec::new();
    density
        .try_reserve_exact(cells)
        .map_err(|_| geometry(GenerationError::AllocationCapacity))?;
    let mut visits = 0;
    let mut count = 0;
    for z in 0..16 {
        for x in 0..16 {
            for y in spec.minimum_y..spec.maximum_y {
                let sample = program
                    .sample(
                        [(base_x + x) as i32, y, (base_z + z) as i32],
                        limits.maximum_node_visits - visits,
                    )
                    .map_err(DensityGenerationError::Program)?;
                visits += sample.node_visits;
                if sample.value > 0.0 && spec.fill_state != spec.default_state {
                    count += 1;
                    if count > limits.maximum_entries {
                        return Err(geometry(GenerationError::EntryLimit));
                    }
                }
                density.push(sample.value);
            }
        }
    }
    let entry_bytes = count
        .checked_mul(size_of::<(LocalBlockPos, BlockState)>())
        .and_then(|bytes| density_bytes.checked_add(bytes))
        .ok_or(DensityGenerationError::StorageLimit)?;
    if entry_bytes > limits.maximum_storage_bytes {
        return Err(DensityGenerationError::StorageLimit);
    }
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(count)
        .map_err(|_| geometry(GenerationError::AllocationCapacity))?;
    if spec.fill_state != spec.default_state {
        for z in 0..16usize {
            for x in 0..16usize {
                for offset in 0..height {
                    if density[offset + (x + z * 16) * height] > 0.0 {
                        entries.push((
                            LocalBlockPos {
                                x: x as u8,
                                y: spec.minimum_y + offset as i32,
                                z: z as u8,
                            },
                            spec.fill_state,
                        ));
                    }
                }
            }
        }
        entries.sort_unstable_by_key(|(position, _)| *position);
    }
    Ok(DensityGenerationOutput {
        snapshot: ChunkSnapshot {
            position: spec.position,
            default_state: spec.default_state,
            entries,
        },
        samples: cells,
        node_visits: visits,
    })
}
