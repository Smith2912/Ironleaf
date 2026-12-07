//! Normal cave choice and slides, before blendDensity/*0.64/interpolation.
use crate::{
    blended_noise::{Base3dCredits, NormalOverworldBase3d},
    density_program::{BoundDensityProgram, DensityError, DensityNode as N, DensityProgram},
    overworld_underground::{
        FixedCavesComponents, PreparedSlidCaves, UndergroundBuildError, prepare_slid_caves_owner,
    },
    world_random_state::{WorkCredits, WorldRandomState},
};
/// Evaluator nodes only; separate from binds, cache lookups and noise internals.
pub const MAX_SLID_CAVES_NODE_VISITS: usize = 103;
pub(crate) fn slid_caves_nodes() -> [N; 5] {
    [
        N::YGradient {
            from_y: -64,
            to_y: -40,
            from_value: 0.0,
            to_value: 1.0,
        },
        N::YGradient {
            from_y: 240,
            to_y: 256,
            from_value: 1.0,
            to_value: 0.0,
        },
        N::NormalOverworldCaves,
        N::ConstFirstLerp {
            alpha: 1,
            first: -0.078125,
            second: 2,
        },
        N::ConstFirstLerp {
            alpha: 0,
            first: 0.1171875,
            second: 3,
        },
    ]
}
#[derive(Debug)]
pub struct NormalOverworldSlidCaves {
    entry: DensityProgram,
    components: FixedCavesComponents,
    state: WorldRandomState,
    base: NormalOverworldBase3d,
}
impl NormalOverworldSlidCaves {
    pub const fn name() -> &'static str {
        "ironleaf:overworld/caves/slid_pre_interpolation"
    }
    pub fn new(seed: i64, credits: &mut Base3dCredits) -> Result<Self, UndergroundBuildError> {
        let PreparedSlidCaves {
            entry,
            components,
            state,
        } = prepare_slid_caves_owner(seed)?;
        let base =
            NormalOverworldBase3d::new(seed, credits).map_err(UndergroundBuildError::Base3d)?;
        Ok(Self {
            entry,
            components,
            state,
            base,
        })
    }
    pub fn cached_noise_count(&self) -> usize {
        self.state.cached_noise_count()
    }
    pub fn bind(
        &mut self,
        credits: &mut WorkCredits,
    ) -> Result<BoundDensityProgram<'_>, DensityError> {
        self.entry
            .bind_fixed_caves(&mut self.state, &self.base, &self.components, credits)
    }

    /// Evaluate the 5x5x49 corner grid using 2D `(x, z)` column hoisting so
    /// planar terrain and splines run 25 times per chunk instead of 1,225 times.
    #[cfg(test)]
    pub(crate) fn sample_4x8_corners(
        &mut self,
        origin: [i32; 2],
        credits: &mut WorkCredits,
        maximum_node_visits: usize,
    ) -> Result<Vec<f32>, DensityError> {
        let mut values = Vec::new();
        values
            .try_reserve_exact(crate::normal_block_interpolation::NORMAL_CORNER_COUNT)
            .map_err(|_| DensityError::AllocationCapacity)?;
        values.resize(
            crate::normal_block_interpolation::NORMAL_CORNER_COUNT,
            0.0_f32,
        );
        let out: &mut [f32; crate::normal_block_interpolation::NORMAL_CORNER_COUNT] = values
            .as_mut_slice()
            .try_into()
            .map_err(|_| DensityError::AllocationCapacity)?;
        self.sample_4x8_corners_into(origin, credits, maximum_node_visits, out)?;
        Ok(values)
    }

    /// Allocation-free variant of `sample_4x8_corners` writing directly into
    /// caller-owned 5x5x49 corner scratch (`y + (x + z * 5) * 49`).
    pub(crate) fn sample_4x8_corners_into(
        &mut self,
        origin: [i32; 2],
        credits: &mut WorkCredits,
        maximum_node_visits: usize,
        out: &mut [f32; crate::normal_block_interpolation::NORMAL_CORNER_COUNT],
    ) -> Result<(), DensityError> {
        {
            let _bound = self.bind(credits)?;
        }
        let y_gradient = |cy: i32, from_y: i32, to_y: i32, from_val: f32, to_val: f32| {
            let factor = (to_val - from_val) / to_y.wrapping_sub(from_y) as f32;
            let relative = cy
                .clamp(from_y.min(to_y), from_y.max(to_y))
                .wrapping_sub(from_y);
            from_val + relative as f32 * factor
        };
        let const_first_lerp = |alpha: f32, first: f32, second: f32| {
            if alpha == 0.0 {
                first
            } else if alpha == 1.0 {
                second
            } else {
                first + alpha * (second - first)
            }
        };
        for (z, z_slice) in out.chunks_exact_mut(5 * 49).enumerate() {
            let cz = origin[1] + z as i32 * 4;
            for (x, col_slice) in z_slice.chunks_exact_mut(49).enumerate() {
                let cx = origin[0] + x as i32 * 4;
                let mut col_inputs: Option<
                    [Option<f32>; crate::density_program::MAX_DENSITY_NODES],
                > = None;
                let mut two_col: Option<[Option<f32>; crate::density_program::MAX_DENSITY_NODES]> =
                    None;
                for (y, slot) in col_slice.iter_mut().enumerate() {
                    let cy = -64 + y as i32 * 8;
                    let mut remaining = maximum_node_visits;
                    if remaining < 2 {
                        return Err(DensityError::NodeVisitLimit);
                    }
                    remaining -= 2; // node 4 (ConstFirstLerp) + node 0 (YGradient)
                    let alpha0 = y_gradient(cy, -64, -40, 0.0, 1.0);
                    let value = if alpha0 == 0.0 {
                        0.1171875_f32
                    } else {
                        if remaining < 2 {
                            return Err(DensityError::NodeVisitLimit);
                        }
                        remaining -= 2; // node 3 (ConstFirstLerp) + node 1 (YGradient)
                        let alpha1 = y_gradient(cy, 240, 256, 1.0, 0.0);
                        let v3 = if alpha1 == 0.0 {
                            -0.078125_f32
                        } else {
                            if remaining == 0 {
                                return Err(DensityError::NodeVisitLimit);
                            }
                            remaining -= 1; // node 2 (NormalOverworldCaves)
                            let inputs_ref = match &col_inputs {
                                Some(existing) => existing,
                                None => {
                                    let built = FixedCavesComponents::prepare_column_2d(
                                        cx,
                                        cz,
                                        &mut self.state,
                                        &self.base,
                                    )?;
                                    col_inputs.insert(built)
                                }
                            };
                            let cave = self.components.sample_with_2d(
                                [cx, cy, cz],
                                &mut self.state,
                                &self.base,
                                inputs_ref,
                                &mut two_col,
                                &mut remaining,
                            )?;
                            const_first_lerp(alpha1, -0.078125_f32, cave)
                        };
                        const_first_lerp(alpha0, 0.1171875_f32, v3)
                    };
                    if !value.is_finite() {
                        return Err(DensityError::NonFinite { node: 4 });
                    }
                    *slot = value;
                }
            }
        }
        Ok(())
    }
}

impl NormalOverworldSlidCaves {
    /// Native spline-coordinate input only; no scalar sampling or terrain phase.
    pub fn bind_corner_coordinates(
        &mut self,
        position: ironleaf_model::ChunkPos,
        credits: &mut WorkCredits,
        limits: crate::normal_corner_coordinates::CornerCoordinateLimits,
    ) -> Result<
        crate::normal_corner_coordinates::BoundCornerCoordinates<'_>,
        crate::normal_corner_coordinates::CornerCoordinateError,
    > {
        use crate::normal_corner_coordinates::{
            BoundCornerCoordinates, CornerBindingWork, CornerCoordinateError, validate_context,
        };
        let frame = validate_context(position, limits)?;
        let before = *credits;
        let cache_before = self.state.cached_noise_count();
        {
            let _bound = self.bind(credits).map_err(CornerCoordinateError::Binding)?;
        }
        let binding = CornerBindingWork::completed(
            before,
            *credits,
            cache_before,
            self.state.cached_noise_count(),
        )?;
        BoundCornerCoordinates::from_bound_state(&mut self.state, position, frame, limits, binding)
    }
}

impl NormalOverworldSlidCaves {
    /// Borrow existing tables/state for raw native splines, before outside density operations.
    pub fn bind_native_spline_volumes(
        &mut self,
        position: ironleaf_model::ChunkPos,
        credits: &mut WorkCredits,
        limits: crate::normal_spline_volume::NativeSplineVolumeLimits,
    ) -> Result<
        crate::normal_spline_volume::BoundNativeSplineVolumes<'_>,
        crate::normal_spline_volume::NativeSplineVolumeError,
    > {
        use crate::normal_corner_coordinates::{
            BoundCornerCoordinates, CornerBindingWork, CornerCoordinateLimits,
        };
        use crate::normal_spline_volume::{
            BoundNativeSplineVolumes, NativeSplineVolumeError, preflight,
        };
        let (frame, memory) = preflight(position, limits)?;
        if self.components.native_spline_tables().is_none() {
            return Err(NativeSplineVolumeError::Scope);
        }
        let before = *credits;
        let first = self.state.cached_noise_count();
        {
            let _bound = self
                .bind(credits)
                .map_err(NativeSplineVolumeError::Binding)?;
        }
        let binding =
            CornerBindingWork::completed(before, *credits, first, self.state.cached_noise_count())
                .map_err(NativeSplineVolumeError::Coordinate)?;
        let tables = self
            .components
            .native_spline_tables()
            .ok_or(NativeSplineVolumeError::Scope)?;
        let coordinates = BoundCornerCoordinates::from_bound_state(
            &mut self.state,
            position,
            frame,
            CornerCoordinateLimits::maximum(),
            binding,
        )
        .map_err(NativeSplineVolumeError::Coordinate)?;
        BoundNativeSplineVolumes::from_parts(coordinates, tables, frame, limits, memory)
    }
}

impl NormalOverworldSlidCaves {
    /// Bind the selected cached unblended planar graph and Y0 expansion.
    pub fn bind_planar_terrain(
        &mut self,
        position: ironleaf_model::ChunkPos,
        context: crate::normal_planar_terrain::PlanarTerrainContext,
        credits: &mut WorkCredits,
        limits: crate::normal_planar_terrain::PlanarTerrainLimits,
    ) -> Result<
        crate::normal_planar_terrain::BoundNormalPlanarTerrainInputs<'_>,
        crate::normal_planar_terrain::PlanarTerrainError,
    > {
        use crate::normal_corner_coordinates::CornerBindingWork;
        use crate::normal_planar_terrain::{
            BoundNormalPlanarTerrainInputs, PlanarTerrainError, preflight,
        };
        let (_, _, memory) = preflight(position, context, limits)?;
        if self.components.native_spline_tables().is_none() {
            return Err(PlanarTerrainError::Scope);
        }
        let before = *credits;
        let first = self.state.cached_noise_count();
        {
            let _bound = self.bind(credits).map_err(PlanarTerrainError::Binding)?;
        }
        let binding =
            CornerBindingWork::completed(before, *credits, first, self.state.cached_noise_count())
                .map_err(PlanarTerrainError::BindingAccounting)?;
        let tables = self
            .components
            .native_spline_tables()
            .ok_or(PlanarTerrainError::Scope)?;
        BoundNormalPlanarTerrainInputs::from_parts(
            &mut self.state,
            tables,
            position,
            limits,
            memory,
            binding,
        )
    }
}

impl NormalOverworldSlidCaves {
    /// Retain native planar inputs and the real Base3D owner before caves.
    pub fn bind_native_sloped_cheese(
        &mut self,
        position: ironleaf_model::ChunkPos,
        context: crate::normal_planar_terrain::PlanarTerrainContext,
        credits: &mut WorkCredits,
        limits: crate::normal_native_sloped_cheese::NativeSlopedLimits,
    ) -> Result<
        crate::normal_native_sloped_cheese::BoundNormalNativeSlopedCheese<'_>,
        crate::normal_native_sloped_cheese::NativeSlopedError,
    > {
        use crate::normal_corner_coordinates::CornerBindingWork;
        use crate::normal_native_sloped_cheese::{
            BoundNormalNativeSlopedCheese, NativeSlopedError, preflight,
        };
        use crate::normal_planar_terrain::{BoundNormalPlanarTerrainInputs, PlanarTerrainLimits};
        let memory = preflight(position, context, limits)?;
        let planar_limits = PlanarTerrainLimits::maximum().map_err(NativeSlopedError::Planar)?;
        let (_, _, planar_memory) =
            crate::normal_planar_terrain::preflight(position, context, planar_limits)
                .map_err(NativeSlopedError::Planar)?;
        if self.components.native_spline_tables().is_none() {
            return Err(NativeSlopedError::Scope);
        }
        let before = *credits;
        let first = self.state.cached_noise_count();
        {
            let _bound = self.bind(credits).map_err(NativeSlopedError::Binding)?;
        }
        let binding =
            CornerBindingWork::completed(before, *credits, first, self.state.cached_noise_count())
                .map_err(NativeSlopedError::BindingAccounting)?;
        let tables = self
            .components
            .native_spline_tables()
            .ok_or(NativeSlopedError::Scope)?;
        let planar = BoundNormalPlanarTerrainInputs::from_parts(
            &mut self.state,
            tables,
            position,
            planar_limits,
            planar_memory,
            binding,
        )
        .map_err(NativeSlopedError::Planar)?;
        BoundNormalNativeSlopedCheese::from_parts(planar, &self.base, limits, memory)
    }
}

impl NormalOverworldSlidCaves {
    /// Native cavern subtree only, before entrances/spaghetti/pillars and slides.
    pub fn bind_native_cavern_density(
        &mut self,
        position: ironleaf_model::ChunkPos,
        context: crate::normal_planar_terrain::PlanarTerrainContext,
        credits: &mut WorkCredits,
        limits: crate::normal_native_cavern_density::NativeCavernLimits,
    ) -> Result<
        crate::normal_native_cavern_density::BoundNormalNativeCavernDensity<'_>,
        crate::normal_native_cavern_density::NativeCavernError,
    > {
        use crate::normal_native_cavern_density::{
            BoundNormalNativeCavernDensity, NativeCavernError, preflight,
        };
        let memory = preflight(position, context, limits)?;
        let inner = self
            .bind_native_sloped_cheese(
                position,
                context,
                credits,
                crate::normal_native_sloped_cheese::NativeSlopedLimits::maximum()
                    .map_err(NativeCavernError::Sloped)?,
            )
            .map_err(NativeCavernError::Sloped)?;
        BoundNormalNativeCavernDensity::from_parts(inner, limits, memory)
    }
}

impl NormalOverworldSlidCaves {
    /// Closed native input services only; never a final-density or chunk result.
    pub fn bind_native_caves_context(
        &mut self,
        position: ironleaf_model::ChunkPos,
        context: crate::normal_planar_terrain::PlanarTerrainContext,
        credits: &mut WorkCredits,
        limits: crate::normal_native_caves_context::NativeCavesLimits,
    ) -> Result<
        crate::normal_native_caves_context::BoundNormalNativeCavesContext<'_>,
        crate::normal_native_caves_context::NativeCavesError,
    > {
        use crate::normal_native_caves_context::{
            BoundNormalNativeCavesContext, NativeCavesError, preflight,
        };
        let memory = preflight(position, context, limits)?;
        let inner = self
            .bind_native_sloped_cheese(
                position,
                context,
                credits,
                crate::normal_native_sloped_cheese::NativeSlopedLimits::maximum()
                    .map_err(NativeCavesError::Sloped)?,
            )
            .map_err(NativeCavesError::Sloped)?;
        BoundNormalNativeCavesContext::from_parts(inner, limits, memory)
    }
}
