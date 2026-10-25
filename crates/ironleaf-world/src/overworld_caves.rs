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

impl NormalOverworldSlidCaves {
    /// Cached native roughness input services; not complete entrance generation.
    pub fn bind_native_spaghetti_roughness(
        &mut self,
        position: ironleaf_model::ChunkPos,
        context: crate::normal_planar_terrain::PlanarTerrainContext,
        credits: &mut WorkCredits,
        limits: crate::normal_native_spaghetti_roughness::NativeRoughnessLimits,
    ) -> Result<
        crate::normal_native_spaghetti_roughness::BoundNormalNativeSpaghettiRoughnessContext<'_>,
        crate::normal_native_spaghetti_roughness::NativeRoughnessError,
    > {
        use crate::normal_native_spaghetti_roughness::{
            BoundNormalNativeSpaghettiRoughnessContext, NativeRoughnessError, preflight,
        };
        let memory = preflight(position, context, limits)?;
        let inner = self
            .bind_native_caves_context(
                position,
                context,
                credits,
                crate::normal_native_caves_context::NativeCavesLimits::maximum()
                    .map_err(NativeRoughnessError::Inner)?,
            )
            .map_err(NativeRoughnessError::Inner)?;
        BoundNormalNativeSpaghettiRoughnessContext::from_parts(inner, limits, memory)
    }
}

impl NormalOverworldSlidCaves {
    /// Selected generic native3D input envelope; not full Entrances or chunks.
    pub fn bind_native_spaghetti3d(
        &mut self,
        position: ironleaf_model::ChunkPos,
        context: crate::normal_planar_terrain::PlanarTerrainContext,
        credits: &mut WorkCredits,
        limits: crate::normal_native_spaghetti3d::NativeSpaghetti3dLimits,
    ) -> Result<
        crate::normal_native_spaghetti3d::BoundNormalNativeSpaghetti3dContext<'_>,
        crate::normal_native_spaghetti3d::NativeSpaghetti3dError,
    > {
        use crate::normal_native_spaghetti3d::{
            BoundNormalNativeSpaghetti3dContext, NativeSpaghetti3dError, preflight,
        };
        let memory = preflight(position, context, limits)?;
        let inner = self
            .bind_native_spaghetti_roughness(
                position,
                context,
                credits,
                crate::normal_native_spaghetti_roughness::NativeRoughnessLimits::maximum()
                    .map_err(NativeSpaghetti3dError::Inner)?,
            )
            .map_err(NativeSpaghetti3dError::Inner)?;
        BoundNormalNativeSpaghetti3dContext::from_parts(inner, limits, memory)
    }
}
