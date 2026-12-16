//! Disposable Normal surface preview from original native pre-cave density.
//! It retains a thin solid/air surface shell. It has no cave, fluid, biome,
//! surface-material, feature or finished Overworld semantics.

use crate::{
    ChunkSnapshot, LocalBlockPos,
    blended_noise::Base3dCredits,
    density_program::DensityError,
    normal_block_interpolation::{
        InterpolationError, InterpolationLimits, NORMAL_BLOCK_COUNT, NORMAL_CORNER_COUNT,
        NormalInterpolatedBlockVolume, SuppliedNormal4x8Corners, interpolate_normal_chunk_into,
    },
    normal_native_sloped_cheese::{NativeSlopedError, NativeSlopedLimits},
    normal_planar_terrain::PlanarTerrainContext,
    overworld_caves::{MAX_SLID_CAVES_NODE_VISITS, NormalOverworldSlidCaves},
    overworld_climate::ClimateBuildError,
    overworld_router::{NormalOverworldInput, NormalOverworldRouterInputs},
    overworld_underground::UndergroundBuildError,
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::WorkCredits,
};
use ironleaf_model::{BlockState, ChunkPos};

const MINIMUM_Y: i32 = -64;
const MAXIMUM_Y: i32 = 320;
const COLUMN_HEIGHT: usize = (MAXIMUM_Y - MINIMUM_Y) as usize;
const COLUMN_COUNT: usize = 16 * 16;
const SHELL_DEPTH: usize = 3;
const CORNER_BYTES: usize = NORMAL_CORNER_COUNT * size_of::<f32>();

#[derive(Debug)]
pub enum NormalSurfacePreviewError {
    EqualStates,
    Setup(UndergroundBuildError),
    Climate(ClimateBuildError),
    NativeDensity(NativeSlopedError),
    ScalarDensity(DensityError),
    Interpolation(InterpolationError),
    NoPositiveDensity,
    AllocationCapacity,
}

fn normal_surface_density(
    seed: i64,
    position: ChunkPos,
) -> Result<NormalInterpolatedBlockVolume, NormalSurfacePreviewError> {
    let mut base = Base3dCredits {
        root_draws: 2,
        resource_hashes: 1,
        terrain_draws: 100_000,
    };
    let mut work = WorkCredits {
        resource_hashes: 23,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131_072,
            named_hashes: 1024,
        },
    };
    let mut terrain =
        NormalOverworldSlidCaves::new(seed, &mut base).map_err(NormalSurfacePreviewError::Setup)?;
    let native_limits =
        NativeSlopedLimits::maximum().map_err(NormalSurfacePreviewError::NativeDensity)?;
    let native = terrain
        .bind_native_sloped_cheese(
            position,
            PlanarTerrainContext::UnblendedCacheEnabled,
            &mut work,
            native_limits,
        )
        .and_then(|mut bound| bound.fill_main())
        .map_err(NormalSurfacePreviewError::NativeDensity)?;
    // Use the full vertical lattice so clipped-cell initialization cannot
    // change any floating-point sign near the eventual surface.
    let corners = SuppliedNormal4x8Corners::new(position, native.values(), CORNER_BYTES)
        .map_err(NormalSurfacePreviewError::Interpolation)?;
    drop(native);
    interpolate_preview(&corners)
}

fn interpolate_preview(
    corners: &SuppliedNormal4x8Corners,
) -> Result<NormalInterpolatedBlockVolume, NormalSurfacePreviewError> {
    corners
        .interpolate(
            MINIMUM_Y,
            MAXIMUM_Y,
            InterpolationLimits {
                maximum_output_samples: NORMAL_BLOCK_COUNT,
                maximum_horizontal_lerps: 36_864,
                maximum_y_segments: 12_288,
                maximum_y_additions: NORMAL_BLOCK_COUNT,
                maximum_live_payload_bytes: CORNER_BYTES + NORMAL_BLOCK_COUNT * size_of::<f32>(),
            },
        )
        .map_err(NormalSurfacePreviewError::Interpolation)
}

/// Generate one bounded preview chunk from the native Normal pre-cave field.
/// Each column retains its highest positive-density voxel and up to two
/// contiguous positive voxels below it. Cell coordinates and density samples
/// stay unchanged. The caller still owns spawn selection and support checks.
pub fn materialize_normal_surface_preview(
    seed: i64,
    position: ChunkPos,
    air: BlockState,
    solid: BlockState,
) -> Result<ChunkSnapshot, NormalSurfacePreviewError> {
    if air == solid {
        return Err(NormalSurfacePreviewError::EqualStates);
    }
    let density = normal_surface_density(seed, position)?;
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(COLUMN_COUNT * SHELL_DEPTH)
        .map_err(|_| NormalSurfacePreviewError::AllocationCapacity)?;
    for (column, values) in density
        .values()
        .as_chunks::<COLUMN_HEIGHT>()
        .0
        .iter()
        .enumerate()
    {
        if let Some(top) = values.iter().rposition(|&value| value > 0.0) {
            let bottom = top.saturating_sub(SHELL_DEPTH - 1);
            for (depth, _) in values[bottom..=top]
                .iter()
                .rev()
                .take_while(|&&value| value > 0.0)
                .enumerate()
            {
                entries.push((
                    LocalBlockPos {
                        x: (column % 16) as u8,
                        y: MINIMUM_Y + (top - depth) as i32,
                        z: (column / 16) as u8,
                    },
                    solid,
                ));
            }
        }
    }
    if entries.is_empty() {
        return Err(NormalSurfacePreviewError::NoPositiveDensity);
    }
    entries.sort_unstable_by_key(|(position, _)| *position);
    Ok(ChunkSnapshot {
        position,
        default_state: air,
        entries,
    })
}

#[derive(Clone, Copy)]
pub struct NormalDepthMaterials {
    pub air: BlockState,
    pub stone: BlockState,
    pub grass: BlockState,
    pub dirt: BlockState,
    pub bedrock: BlockState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverworldBiome {
    Plains,
    Forest,
    Meadow,
    RockyPeaks,
}

#[derive(Debug)]
struct DepthChunkScratch {
    corners: Box<[f32; NORMAL_CORNER_COUNT]>,
    density: Box<[f32; NORMAL_BLOCK_COUNT]>,
}

impl DepthChunkScratch {
    fn new() -> Result<Self, NormalSurfacePreviewError> {
        Ok(Self {
            corners: alloc_zeroed_box()?,
            density: alloc_zeroed_box()?,
        })
    }
}

fn alloc_zeroed_box<const N: usize>() -> Result<Box<[f32; N]>, NormalSurfacePreviewError> {
    let mut vec = Vec::new();
    vec.try_reserve_exact(N)
        .map_err(|_| NormalSurfacePreviewError::AllocationCapacity)?;
    vec.resize(N, 0.0_f32);
    vec.into_boxed_slice()
        .try_into()
        .map_err(|_| NormalSurfacePreviewError::AllocationCapacity)
}

#[derive(Debug)]
pub struct OverworldDepthGenerator {
    seed: i64,
    caves: NormalOverworldSlidCaves,
    router: NormalOverworldRouterInputs,
    scratch: DepthChunkScratch,
}

impl OverworldDepthGenerator {
    pub fn new(seed: i64) -> Result<Self, NormalSurfacePreviewError> {
        let mut base = Base3dCredits {
            root_draws: 2,
            resource_hashes: 1,
            terrain_draws: 100_000,
        };
        let caves = NormalOverworldSlidCaves::new(seed, &mut base)
            .map_err(NormalSurfacePreviewError::Setup)?;
        let router =
            NormalOverworldRouterInputs::new(seed).map_err(NormalSurfacePreviewError::Climate)?;
        let scratch = DepthChunkScratch::new()?;
        Ok(Self {
            seed,
            caves,
            router,
            scratch,
        })
    }

    pub fn seed(&self) -> i64 {
        self.seed
    }

    pub fn classify_biome(
        &mut self,
        position: ChunkPos,
    ) -> Result<OverworldBiome, NormalSurfacePreviewError> {
        if (-1..=1).contains(&position.x) && (-1..=1).contains(&position.z) {
            return Ok(OverworldBiome::Plains);
        }
        let sample_x = position
            .x
            .checked_mul(16)
            .and_then(|v| v.checked_add(8))
            .ok_or(NormalSurfacePreviewError::Interpolation(
                InterpolationError::CoordinateOverflow,
            ))?;
        let sample_z = position
            .z
            .checked_mul(16)
            .and_then(|v| v.checked_add(8))
            .ok_or(NormalSurfacePreviewError::Interpolation(
                InterpolationError::CoordinateOverflow,
            ))?;
        let point = [sample_x, 64, sample_z];
        let temperature =
            sample_router_field(&mut self.router, NormalOverworldInput::Temperature, point)?;
        let vegetation =
            sample_router_field(&mut self.router, NormalOverworldInput::Vegetation, point)?;
        let erosion = sample_router_field(&mut self.router, NormalOverworldInput::Erosion, point)?;
        if erosion < -0.35 {
            Ok(OverworldBiome::RockyPeaks)
        } else if vegetation > 0.15 {
            Ok(OverworldBiome::Forest)
        } else if temperature > 0.25 && vegetation < -0.15 {
            Ok(OverworldBiome::Meadow)
        } else {
            Ok(OverworldBiome::Plains)
        }
    }

    pub fn materialize_depth_chunk(
        &mut self,
        position: ChunkPos,
        materials: NormalDepthMaterials,
        biome: OverworldBiome,
    ) -> Result<ChunkSnapshot, NormalSurfacePreviewError> {
        materialize_depth_with_caves(
            &mut self.caves,
            &mut self.scratch,
            position,
            materials,
            biome,
        )
    }
}

fn sample_router_field(
    router: &mut NormalOverworldRouterInputs,
    field: NormalOverworldInput,
    point: [i32; 3],
) -> Result<f32, NormalSurfacePreviewError> {
    let mut work = WorkCredits {
        resource_hashes: 6,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131_072,
            named_hashes: 1024,
        },
    };
    let sample = router
        .bind(field, &mut work)
        .and_then(|mut bound| bound.sample(point, 3))
        .map_err(NormalSurfacePreviewError::ScalarDensity)?;
    Ok(sample.value)
}

/// Materialize every positive block in the existing scalar cave-choice and
/// slide field after 4×8 interpolation. The disposable Plains surface uses
/// grass with up to three contiguous dirt layers and a bedrock floor.
/// Cave voids are preserved; full surface rules and aquifers are separate.
pub fn materialize_normal_depth_preview(
    seed: i64,
    position: ChunkPos,
    materials: NormalDepthMaterials,
) -> Result<ChunkSnapshot, NormalSurfacePreviewError> {
    let mut owner = NormalOverworldSlidCaves::new(
        seed,
        &mut Base3dCredits {
            root_draws: 2,
            resource_hashes: 1,
            terrain_draws: 100_000,
        },
    )
    .map_err(NormalSurfacePreviewError::Setup)?;
    let mut scratch = DepthChunkScratch::new()?;
    materialize_depth_with_caves(
        &mut owner,
        &mut scratch,
        position,
        materials,
        OverworldBiome::Plains,
    )
}

fn find_column_top(values: &[f32]) -> Option<usize> {
    for (chunk_idx, chunk) in values.as_chunks::<8>().0.iter().enumerate().rev() {
        let mut any_positive = false;
        for &v in chunk {
            any_positive |= v > 0.0;
        }
        if any_positive {
            let rel = chunk.iter().rposition(|&v| v > 0.0)?;
            return Some(chunk_idx * 8 + rel);
        }
    }
    None
}

fn count_column_positives(prefix: &[f32]) -> usize {
    let mut total = 0_usize;
    let (chunks, tail) = prefix.as_chunks::<8>();
    for chunk in chunks {
        let mut c = 0_usize;
        for &v in chunk {
            c += usize::from(v > 0.0);
        }
        total += c;
    }
    for &v in tail {
        total += usize::from(v > 0.0);
    }
    total
}

fn materialize_depth_with_caves(
    owner: &mut NormalOverworldSlidCaves,
    scratch: &mut DepthChunkScratch,
    position: ChunkPos,
    materials: NormalDepthMaterials,
    biome: OverworldBiome,
) -> Result<ChunkSnapshot, NormalSurfacePreviewError> {
    let NormalDepthMaterials {
        air,
        stone,
        grass,
        dirt,
        bedrock,
    } = materials;
    if [stone, grass, dirt, bedrock].contains(&air) {
        return Err(NormalSurfacePreviewError::EqualStates);
    }
    let origin = [position.x, position.z].map(|axis| i64::from(axis) * 16);
    if origin
        .iter()
        .any(|&axis| i32::try_from(axis).is_err() || i32::try_from(axis + 19).is_err())
    {
        return Err(NormalSurfacePreviewError::Interpolation(
            InterpolationError::CoordinateOverflow,
        ));
    }
    let mut work = WorkCredits {
        resource_hashes: 32,
        construction: ConstructionCredits {
            parent_draws: 512,
            child_draws: 131_072,
            named_hashes: 1024,
        },
    };
    owner
        .sample_4x8_corners_into(
            [origin[0] as i32, origin[1] as i32],
            &mut work,
            MAX_SLID_CAVES_NODE_VISITS,
            &mut scratch.corners,
        )
        .map_err(NormalSurfacePreviewError::ScalarDensity)?;
    interpolate_normal_chunk_into(&scratch.corners, &mut scratch.density)
        .map_err(NormalSurfacePreviewError::Interpolation)?;
    let density_values: &[f32] = &scratch.density[..];
    let mut top = [None; COLUMN_COUNT];
    let mut dirt_layers = [0_usize; COLUMN_COUNT];
    let mut count = 0_usize;
    for (column, values) in density_values
        .as_chunks::<COLUMN_HEIGHT>()
        .0
        .iter()
        .enumerate()
    {
        let Some(column_top) = find_column_top(values) else {
            continue;
        };
        top[column] = Some(column_top);
        count += count_column_positives(&values[..=column_top]);
        if biome != OverworldBiome::RockyPeaks || MINIMUM_Y + (column_top as i32) < 76 {
            dirt_layers[column] = values[..column_top]
                .iter()
                .rev()
                .take(3)
                .take_while(|&&v| v > 0.0)
                .count();
        }
    }
    if count == 0 {
        return Err(NormalSurfacePreviewError::NoPositiveDensity);
    }
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(count)
        .map_err(|_| NormalSurfacePreviewError::AllocationCapacity)?;
    for x in 0..16_usize {
        let mut x_max_top: Option<usize> = None;
        let mut z_meta = [(0_usize, false, 0_usize, 0_usize); 16];
        let mut z_present = [false; 16];
        for z in 0..16_usize {
            let column = x + z * 16;
            let Some(column_top) = top[column] else {
                continue;
            };
            z_present[z] = true;
            x_max_top = Some(match x_max_top {
                Some(prev) => prev.max(column_top),
                None => column_top,
            });
            let rocky_peak =
                biome == OverworldBiome::RockyPeaks && MINIMUM_Y + column_top as i32 >= 76;
            let dirt_floor = column_top - dirt_layers[column];
            z_meta[z] = (column_top, rocky_peak, dirt_floor, column * COLUMN_HEIGHT);
        }
        let Some(max_y) = x_max_top else {
            continue;
        };
        for y in 0..=max_y {
            let block_y = MINIMUM_Y + y as i32;
            for z in 0..16_usize {
                if !z_present[z] {
                    continue;
                }
                let (column_top, rocky_peak, dirt_floor, col_offset) = z_meta[z];
                if y <= column_top && density_values[col_offset + y] > 0.0 {
                    let state = if y == 0 {
                        bedrock
                    } else if rocky_peak {
                        stone
                    } else if y == column_top {
                        grass
                    } else if y >= dirt_floor {
                        dirt
                    } else {
                        stone
                    };
                    entries.push((
                        LocalBlockPos {
                            x: x as u8,
                            y: block_y,
                            z: z as u8,
                        },
                        state,
                    ));
                }
            }
        }
    }
    debug_assert!(entries.windows(2).all(|w| w[0].0 < w[1].0));
    Ok(ChunkSnapshot {
        position,
        default_state: air,
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_preview_preserves_the_highest_contiguous_positive_density()
    -> Result<(), NormalSurfacePreviewError> {
        let position = ChunkPos { x: 0, z: 0 };
        let snapshot =
            materialize_normal_surface_preview(0, position, BlockState(2), BlockState(9))?;
        assert_eq!(
            snapshot,
            materialize_normal_surface_preview(0, position, BlockState(2), BlockState(9))?
        );
        let density = normal_surface_density(0, position)?;
        let mut highest = [i32::MIN; COLUMN_COUNT];
        let mut total = 0;
        for x in 0..16 {
            for z in 0..16 {
                let mut remaining = SHELL_DEPTH;
                for y in (MINIMUM_Y..MAXIMUM_Y).rev() {
                    let positive = density.value(x, y, z).is_some_and(|value| value > 0.0);
                    let column = usize::from(x) + usize::from(z) * 16;
                    if !positive {
                        if highest[column] != i32::MIN {
                            remaining = 0;
                        }
                        continue;
                    }
                    highest[column] = highest[column].max(y);
                    if remaining != 0 {
                        let cell = LocalBlockPos { x, y, z };
                        let state = snapshot
                            .entries
                            .binary_search_by_key(&cell, |(pos, _)| *pos)
                            .ok()
                            .map(|index| snapshot.entries[index].1);
                        assert_eq!(state, Some(BlockState(9)));
                        total += 1;
                        remaining -= 1;
                    }
                }
            }
        }
        assert_eq!(snapshot.entries.len(), total);
        assert_eq!(total, 768);
        assert_eq!(highest.iter().min(), Some(&54));
        assert_eq!(highest.iter().max(), Some(&65));
        assert_eq!(&highest[11 * 16 + 4..11 * 16 + 12], &[62; 8]);
        Ok(())
    }

    #[test]
    fn identical_states_are_refused_before_generation() {
        assert!(matches!(
            materialize_normal_surface_preview(
                0,
                ChunkPos { x: 0, z: 0 },
                BlockState(2),
                BlockState(2)
            ),
            Err(NormalSurfacePreviewError::EqualStates)
        ));
    }

    fn test_materials() -> NormalDepthMaterials {
        NormalDepthMaterials {
            air: BlockState(2),
            stone: BlockState(9),
            grass: BlockState(10),
            dirt: BlockState(11),
            bedrock: BlockState(12),
        }
    }

    #[test]
    fn overworld_depth_generator_matches_single_chunk_preview_bit_for_bit()
    -> Result<(), NormalSurfacePreviewError> {
        let materials = test_materials();
        let mut generator = OverworldDepthGenerator::new(0)?;
        assert_eq!(generator.seed(), 0);
        for position in [
            ChunkPos { x: 0, z: 0 },
            ChunkPos { x: 1, z: 0 },
            ChunkPos { x: -1, z: -1 },
        ] {
            let expected = materialize_normal_depth_preview(0, position, materials)?;
            let actual =
                generator.materialize_depth_chunk(position, materials, OverworldBiome::Plains)?;
            assert_eq!(actual, expected);
        }
        Ok(())
    }

    #[test]
    fn overworld_depth_generator_classifies_multiple_biomes_and_keeps_origin_plains()
    -> Result<(), NormalSurfacePreviewError> {
        let mut generator = OverworldDepthGenerator::new(0)?;
        for x in -1..=1 {
            for z in -1..=1 {
                assert_eq!(
                    generator.classify_biome(ChunkPos { x, z })?,
                    OverworldBiome::Plains
                );
            }
        }
        let mut seen = Vec::new();
        let mut first_pass = Vec::new();
        for x in (-64..=64).step_by(8) {
            for z in (-64..=64).step_by(8) {
                let pos = ChunkPos { x, z };
                let biome = generator.classify_biome(pos)?;
                if !seen.contains(&biome) {
                    seen.push(biome);
                }
                first_pass.push((pos, biome));
            }
        }
        assert!(
            seen.len() >= 2,
            "expected multiple distinct biomes across grid, saw {seen:?}"
        );
        let mut generator2 = OverworldDepthGenerator::new(0)?;
        for (pos, expected) in first_pass {
            assert_eq!(generator2.classify_biome(pos)?, expected);
        }
        Ok(())
    }

    #[test]
    fn hoisted_2d_column_generation_matches_scalar_reference_across_diverse_chunks()
    -> Result<(), NormalSurfacePreviewError> {
        let materials = test_materials();
        let coords = [
            (0, 0),
            (1, 0),
            (-1, -1),
            (1, 1),
            (-1, 1),
            (2, 0),
            (-3, 2),
            (5, -4),
            (-8, -7),
            (12, 9),
            (-15, 4),
            (20, -18),
            (-25, -25),
            (32, 16),
        ];
        let mut checked = 0usize;
        let mut materialize_elapsed = std::time::Duration::ZERO;
        let mut scalar_corners_elapsed = std::time::Duration::ZERO;
        let mut hoisted_corners_elapsed = std::time::Duration::ZERO;
        for seed in [0_i64, 42_i64] {
            let mut generator = OverworldDepthGenerator::new(seed)?;
            let mut scalar_owner = NormalOverworldSlidCaves::new(
                seed,
                &mut Base3dCredits {
                    root_draws: 2,
                    resource_hashes: 1,
                    terrain_draws: 100_000,
                },
            )
            .map_err(NormalSurfacePreviewError::Setup)?;
            for &(cx, cz) in &coords {
                let pos = ChunkPos { x: cx, z: cz };
                let biome = generator.classify_biome(pos)?;
                let mat_start = std::time::Instant::now();
                let hoisted_snapshot = generator.materialize_depth_chunk(pos, materials, biome)?;
                materialize_elapsed += mat_start.elapsed();

                // Reference scalar corner sampling without 2D column hoisting.
                let origin = [cx * 16, cz * 16];
                let mut work = WorkCredits {
                    resource_hashes: 32,
                    construction: ConstructionCredits {
                        parent_draws: 512,
                        child_draws: 131_072,
                        named_hashes: 1024,
                    },
                };
                let mut field = scalar_owner
                    .bind(&mut work)
                    .map_err(NormalSurfacePreviewError::ScalarDensity)?;
                let mut scalar_values = Vec::with_capacity(NORMAL_CORNER_COUNT);
                let scalar_start = std::time::Instant::now();
                for z in 0..5 {
                    for x in 0..5 {
                        for y in 0..49 {
                            let sample = field
                                .sample(
                                    [origin[0] + x * 4, MINIMUM_Y + y * 8, origin[1] + z * 4],
                                    MAX_SLID_CAVES_NODE_VISITS,
                                )
                                .map_err(NormalSurfacePreviewError::ScalarDensity)?;
                            scalar_values.push(sample.value);
                        }
                    }
                }
                scalar_corners_elapsed += scalar_start.elapsed();
                let mut hoisted_owner_work = WorkCredits {
                    resource_hashes: 32,
                    construction: ConstructionCredits {
                        parent_draws: 512,
                        child_draws: 131_072,
                        named_hashes: 1024,
                    },
                };
                let hoisted_start = std::time::Instant::now();
                let hoisted_values = scalar_owner
                    .sample_4x8_corners(origin, &mut hoisted_owner_work, MAX_SLID_CAVES_NODE_VISITS)
                    .map_err(NormalSurfacePreviewError::ScalarDensity)?;
                hoisted_corners_elapsed += hoisted_start.elapsed();
                assert_eq!(hoisted_values.len(), scalar_values.len());
                for (idx, (h, s)) in hoisted_values.iter().zip(&scalar_values).enumerate() {
                    assert_eq!(
                        h.to_bits(),
                        s.to_bits(),
                        "bit mismatch at seed={seed} pos={pos:?} idx={idx}"
                    );
                }

                // Compare full snapshot produced from scalar corners vs `materialize_depth_chunk`.
                let corners = SuppliedNormal4x8Corners::new(pos, &scalar_values, CORNER_BYTES)
                    .map_err(NormalSurfacePreviewError::Interpolation)?;
                let density = interpolate_preview(&corners)?;
                let mut scalar_entries = Vec::new();
                for (column, col_vals) in density
                    .values()
                    .as_chunks::<COLUMN_HEIGHT>()
                    .0
                    .iter()
                    .enumerate()
                {
                    let Some(top) = col_vals.iter().rposition(|&v| v > 0.0) else {
                        continue;
                    };
                    let rocky =
                        biome == OverworldBiome::RockyPeaks && MINIMUM_Y + (top as i32) >= 76;
                    let dirt_layers = if rocky {
                        0
                    } else {
                        col_vals[..top]
                            .iter()
                            .rev()
                            .take(3)
                            .take_while(|&&v| v > 0.0)
                            .count()
                    };
                    for (y, &val) in col_vals.iter().enumerate() {
                        if val > 0.0 {
                            let state = if y == 0 {
                                materials.bedrock
                            } else if rocky {
                                materials.stone
                            } else if y == top {
                                materials.grass
                            } else if y >= top - dirt_layers {
                                materials.dirt
                            } else {
                                materials.stone
                            };
                            scalar_entries.push((
                                LocalBlockPos {
                                    x: (column % 16) as u8,
                                    y: MINIMUM_Y + y as i32,
                                    z: (column / 16) as u8,
                                },
                                state,
                            ));
                        }
                    }
                }
                scalar_entries.sort_unstable_by_key(|(p, _)| *p);
                let expected_snapshot = ChunkSnapshot {
                    position: pos,
                    default_state: materials.air,
                    entries: scalar_entries,
                };
                assert_eq!(hoisted_snapshot, expected_snapshot);
                checked += 1;
            }
        }
        assert!(checked >= 25);
        println!(
            "hoisted_timing chunks={checked} scalar_corners_ms={:.3} hoisted_corners_ms={:.3} materialize_chunk_ms={:.3}",
            scalar_corners_elapsed.as_secs_f64() * 1000.0,
            hoisted_corners_elapsed.as_secs_f64() * 1000.0,
            materialize_elapsed.as_secs_f64() * 1000.0,
        );
        Ok(())
    }
}
