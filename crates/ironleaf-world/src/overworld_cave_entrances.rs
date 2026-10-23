//! Original selected normal cave-entrance and surface-with-entrances fields.
//! These precede the underground choice and final slide/interpolation/noodles.
//! No complete cave, final density or default generator is supplied here.
use crate::{
    blended_noise::{Base3dCredits, Base3dError, NormalOverworldBase3d},
    density_program::{BoundDensityProgram, DensityError, DensityNode as N, DensityProgram},
    overworld_climate::{ClimateBuildError, ClimateNoisePlan, selected_parity_noise},
    overworld_router::{NormalRouterNoise, normal_router_noise},
    overworld_shape::normal_jagged_noise,
    overworld_sloped_cheese::normal_sloped_cheese_nodes,
    terrain_offset::{NormalTerrainOffsetSpline, TerrainCoordinate, unblended_offset},
    terrain_shape::{NormalTerrainShapeKind, NormalTerrainShapeSpline},
    world_random_state::{
        DimensionScope, NoiseDefinition, ResourceKey, WorkCredits, WorldRandomState,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaveEntranceNoise {
    Roughness,
    RoughnessModulator,
    Rarity3d,
    Thickness3d,
    Cave3d1,
    Cave3d2,
    Entrance,
}
const KINDS: [CaveEntranceNoise; 7] = [
    CaveEntranceNoise::Roughness,
    CaveEntranceNoise::RoughnessModulator,
    CaveEntranceNoise::Rarity3d,
    CaveEntranceNoise::Thickness3d,
    CaveEntranceNoise::Cave3d1,
    CaveEntranceNoise::Cave3d2,
    CaveEntranceNoise::Entrance,
];

pub fn normal_cave_entrance_noise(
    kind: CaveEntranceNoise,
) -> Result<ClimateNoisePlan, ClimateBuildError> {
    let (name, octave) = match kind {
        CaveEntranceNoise::Roughness => ("minecraft:spaghetti_roughness", -5),
        CaveEntranceNoise::RoughnessModulator => ("minecraft:spaghetti_roughness_modulator", -8),
        CaveEntranceNoise::Rarity3d => ("minecraft:spaghetti_3d_rarity", -11),
        CaveEntranceNoise::Thickness3d => ("minecraft:spaghetti_3d_thickness", -8),
        CaveEntranceNoise::Cave3d1 => ("minecraft:spaghetti_3d_1", -7),
        CaveEntranceNoise::Cave3d2 => ("minecraft:spaghetti_3d_2", -7),
        CaveEntranceNoise::Entrance => {
            return selected_parity_noise(
                "minecraft:cave_entrance",
                -7,
                &[0.4, 0.5, 1.0],
                4.0 / 7.0,
                2,
            );
        }
    };
    selected_parity_noise(name, octave, &[1.0], 1.0, 0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalCaveEntranceField {
    Entrances,
    SurfaceWithEntrances,
}
impl NormalCaveEntranceField {
    fn index(self) -> usize {
        match self {
            Self::Entrances => 0,
            Self::SurfaceWithEntrances => 1,
        }
    }
    pub const fn name(self) -> &'static str {
        match self {
            Self::Entrances => "ironleaf:overworld/cave_entrances",
            Self::SurfaceWithEntrances => "ironleaf:overworld/surface_with_entrances",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaveEntranceBuildError {
    Inputs(ClimateBuildError),
    Base3d(Base3dError),
}

// Finite Java Math ties. These operate only on admitted finite construction
// values, never import a general interval registry or inspect sample outputs.
pub(crate) fn lo(a: f32, b: f32) -> f32 {
    if a == 0.0 && b == 0.0 {
        f32::from_bits(a.to_bits() | b.to_bits())
    } else if a < b {
        a
    } else {
        b
    }
}
pub(crate) fn hi(a: f32, b: f32) -> f32 {
    if a == 0.0 && b == 0.0 {
        f32::from_bits(a.to_bits() & b.to_bits())
    } else if a > b {
        a
    } else {
        b
    }
}
fn bound_product(a: f32, b: f32) -> f32 {
    if a != 0.0 && b != 0.0 { a * b } else { 0.0 }
}
pub(crate) fn product_bounds(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    let ll = bound_product(a[0], b[0]);
    let lh = bound_product(a[0], b[1]);
    let hl = bound_product(a[1], b[0]);
    let hh = bound_product(a[1], b[1]);
    [lo(lo(ll, lh), lo(hl, hh)), hi(hi(ll, lh), hi(hl, hh))]
}
pub(crate) fn mapping(
    from_minimum: f32,
    from_maximum: f32,
    minimum: f32,
    maximum: f32,
) -> [f32; 2] {
    let factor = (maximum - minimum) / (from_maximum - from_minimum);
    [factor, minimum - from_minimum * factor]
}
pub(crate) fn radius(plan: &ClimateNoisePlan) -> Result<f32, ClimateBuildError> {
    let value = ((plan.plan().target_sum().value() * 0.3333333333333333_f64) * 6.0_f64) as f32;
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(ClimateBuildError::InvalidDerivedParameter)
    }
}

#[derive(Debug, Clone, Copy)]
struct Contracts {
    max_3d_right: f32,
    min_entrance_right: f32,
    min_surface_right: f32,
    rough_mapping: [f32; 2],
    thickness_mapping: [f32; 2],
    composition: CaveCompositionBounds,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct CaveCompositionBounds {
    pub(crate) entrance: [f32; 2],
    pub(crate) roughness: [f32; 2],
    pub(crate) sloped_witness: [f32; 2],
}
pub(crate) struct CavePreparation {
    pub(crate) nodes: [N; 50],
    pub(crate) definitions: Vec<NoiseDefinition>,
    pub(crate) bounds: CaveCompositionBounds,
}

// Only this selected finite construction recipe uses these bounds. No generic
// density-range inference, configurable ranges or sampled-data estimates.
fn contracts(r: [f32; 7], coordinate_radii: [f32; 3]) -> Result<Contracts, ClimateBuildError> {
    let invalid = ClimateBuildError::InvalidDerivedParameter;
    if r.iter()
        .chain(coordinate_radii.iter())
        .any(|v| !v.is_finite() || *v <= 0.0)
        || coordinate_radii[0] < 0.3
    {
        return Err(invalid);
    }
    let rough_mapping = mapping(-1.0, 1.0, 0.0, -0.1);
    let thickness_mapping = mapping(-1.0, 1.0, -0.065, -0.088);
    let mod_product = product_bounds([-r[1], r[1]], [rough_mapping[0]; 2]);
    let mod_range = [
        mod_product[0] + rough_mapping[1],
        mod_product[1] + rough_mapping[1],
    ];
    let rough_range = product_bounds(mod_range, [0.0_f32 + (-0.4_f32), r[0] + (-0.4_f32)]);
    let thick_product = product_bounds([-r[3], r[3]], [thickness_mapping[0]; 2]);
    let thick_range = [
        thick_product[0] + thickness_mapping[1],
        thick_product[1] + thickness_mapping[1],
    ];
    // Every rarity branch has symmetric +/-radius*rarity before abs. The union
    // therefore has [0,2*radius]. Both nonnegative ranges intersect at zero.
    let first_3d = [0.0, 2.0_f32 * r[4]];
    let second_3d = [0.0, 2.0_f32 * r[5]];
    let spag_unclamped = [
        hi(first_3d[0], second_3d[0]) + thick_range[0],
        hi(first_3d[1], second_3d[1]) + thick_range[1],
    ];
    let spag_range = [
        lo(hi(spag_unclamped[0], -1.0), 1.0),
        lo(hi(spag_unclamped[1], -1.0), 1.0),
    ];
    let combined = [
        rough_range[0] + spag_range[0],
        rough_range[1] + spag_range[1],
    ];
    let big = [(-r[6] + 0.37_f32) + 0.0_f32, (r[6] + 0.37_f32) + 0.3_f32];
    let entrance = [lo(big[0], combined[0]), lo(big[1], combined[1])];
    let surface = product_bounds(entrance, [5.0; 2]);
    let all = [
        mod_range,
        rough_range,
        thick_range,
        first_3d,
        second_3d,
        spag_unclamped,
        spag_range,
        combined,
        big,
        entrance,
        surface,
    ];
    if all
        .iter()
        .any(|p| !p[0].is_finite() || !p[1].is_finite() || p[0] > p[1])
        || first_3d[1] < second_3d[0]
        || second_3d[1] < first_3d[0]
        || !(big[0] < 0.0
            && big[1] > 0.0
            && combined[0] < 0.0
            && combined[1] > 0.0
            && surface[0] < 0.0
            && surface[1] > 0.0)
    {
        return Err(invalid);
    }

    // The canonical coordinate intervals admit C=-.3, E=0, rawR=0, and its
    // folded value. Verify the witness against the accepted original splines.
    // At that ocean coordinate Jaggedness is zero; the accepted depth Y range
    // gives both signs. Base3D's selected source range is a sum of positive
    // multiples of symmetric smear ranges, hence contains zero. Consequently
    // the SlopedCheese and surface-right ranges intersect at zero, just as the
    // two entrance-Min ranges above do: no whole-expression pruning is missed.
    let raw = 0.0_f32;
    let folded = ((raw.abs() + (-0.6666667_f32)).abs() + (-0.33333334_f32)) * (-3.0_f32);
    let offset = NormalTerrainOffsetSpline::new()
        .map_err(|e| ClimateBuildError::Program(DensityError::TerrainSplineBuild(e)))?
        .sample(
            |axis| {
                Ok::<f32, std::convert::Infallible>(match axis {
                    TerrainCoordinate::Continents => -0.3,
                    TerrainCoordinate::Erosion => 0.0,
                    TerrainCoordinate::RidgesFolded => folded,
                })
            },
            32,
        )
        .map_err(|_| invalid)?;
    let point = [-0.3, 0.0, raw, folded];
    let factor = NormalTerrainShapeSpline::new(NormalTerrainShapeKind::Factor)
        .map_err(|e| ClimateBuildError::Program(DensityError::TerrainSplineBuild(e)))?
        .sample(point, 32)
        .map_err(|_| invalid)?
        .value;
    let jagged = NormalTerrainShapeSpline::new(NormalTerrainShapeKind::UnscaledJaggedness)
        .map_err(|e| ClimateBuildError::Program(DensityError::TerrainSplineBuild(e)))?
        .sample(point, 32)
        .map_err(|_| invalid)?
        .value;
    let offset = unblended_offset(offset.value);
    let low = (-1.5_f32 + offset) * factor;
    let high = (1.5_f32 + offset) * factor;
    let low_initial = (low * 0.25_f32) * 4.0_f32;
    let high_initial = high * 4.0_f32;
    if jagged != 0.0
        || factor <= 0.0
        || !low_initial.is_finite()
        || !high_initial.is_finite()
        || low_initial >= 0.0
        || high_initial <= 0.0
    {
        return Err(invalid);
    }
    Ok(Contracts {
        max_3d_right: second_3d[1],
        min_entrance_right: combined[0],
        min_surface_right: surface[0],
        rough_mapping,
        thickness_mapping,
        composition: CaveCompositionBounds {
            entrance,
            roughness: rough_range,
            sloped_witness: [low_initial, high_initial],
        },
    })
}

pub(crate) fn prepare_underground_caves() -> Result<CavePreparation, ClimateBuildError> {
    let plans = [
        normal_cave_entrance_noise(KINDS[0])?,
        normal_cave_entrance_noise(KINDS[1])?,
        normal_cave_entrance_noise(KINDS[2])?,
        normal_cave_entrance_noise(KINDS[3])?,
        normal_cave_entrance_noise(KINDS[4])?,
        normal_cave_entrance_noise(KINDS[5])?,
        normal_cave_entrance_noise(KINDS[6])?,
    ];
    let radii = [
        radius(&plans[0])?,
        radius(&plans[1])?,
        radius(&plans[2])?,
        radius(&plans[3])?,
        radius(&plans[4])?,
        radius(&plans[5])?,
        radius(&plans[6])?,
    ];
    let keys: [ResourceKey; 7] = std::array::from_fn(|i| plans[i].metadata().key);
    let mut definitions = Vec::new();
    definitions
        .try_reserve_exact(14)
        .map_err(|_| ClimateBuildError::AllocationCapacity)?;
    let mut coordinate_radii = [0.0; 3];
    for kind in [
        NormalRouterNoise::Offset,
        NormalRouterNoise::Temperature,
        NormalRouterNoise::Vegetation,
        NormalRouterNoise::Continentalness,
        NormalRouterNoise::Erosion,
        NormalRouterNoise::Ridge,
    ] {
        let plan = normal_router_noise(kind)?;
        match kind {
            NormalRouterNoise::Continentalness => coordinate_radii[0] = radius(&plan)?,
            NormalRouterNoise::Erosion => coordinate_radii[1] = radius(&plan)?,
            NormalRouterNoise::Ridge => coordinate_radii[2] = radius(&plan)?,
            _ => {}
        }
        definitions.push(plan.into_definition());
    }
    definitions.push(normal_jagged_noise()?.into_definition());
    let bounds = contracts(radii, coordinate_radii)?;
    definitions.extend(plans.into_iter().map(ClimateNoisePlan::into_definition));
    let mut nodes = [N::Constant(0.0); 50];
    nodes[..22].copy_from_slice(&normal_sloped_cheese_nodes()?);
    nodes[22..].copy_from_slice(&[
        N::Noise {
            key: keys[0],
            xz_scale: 1.0,
            y_scale: 1.0,
        },
        N::Abs { input: 22 },
        N::Constant(-0.4),
        N::Add {
            left: 23,
            right: 24,
        },
        N::Noise {
            key: keys[1],
            xz_scale: 1.0,
            y_scale: 1.0,
        },
        N::ConstantMultiply {
            input: 26,
            factor: bounds.rough_mapping[0],
        },
        N::Constant(bounds.rough_mapping[1]),
        N::Add {
            left: 27,
            right: 28,
        },
        N::Multiply {
            left: 29,
            right: 25,
        },
        N::Noise {
            key: keys[2],
            xz_scale: 2.0,
            y_scale: 1.0,
        },
        N::Noise {
            key: keys[3],
            xz_scale: 1.0,
            y_scale: 1.0,
        },
        N::ConstantMultiply {
            input: 32,
            factor: bounds.thickness_mapping[0],
        },
        N::Constant(bounds.thickness_mapping[1]),
        N::Add {
            left: 33,
            right: 34,
        },
        N::Spaghetti3dRarityNoise {
            key: keys[4],
            input: 31,
        },
        N::Spaghetti3dRarityNoise {
            key: keys[5],
            input: 31,
        },
        N::MaxWithRightUpperBound {
            left: 36,
            right: 37,
            right_maximum: bounds.max_3d_right,
        },
        N::Add {
            left: 38,
            right: 35,
        },
        N::Clamp {
            input: 39,
            minimum: -1.0,
            maximum: 1.0,
        },
        N::Noise {
            key: keys[6],
            xz_scale: 0.75,
            y_scale: 0.5,
        },
        N::Constant(0.37),
        N::Add {
            left: 41,
            right: 42,
        },
        N::YGradient {
            from_y: -10,
            to_y: 30,
            from_value: 0.3,
            to_value: 0.0,
        },
        N::Add {
            left: 43,
            right: 44,
        },
        N::Add {
            left: 30,
            right: 40,
        },
        N::MinWithRightLowerBound {
            left: 45,
            right: 46,
            right_minimum: bounds.min_entrance_right,
        },
        N::ConstantMultiply {
            input: 47,
            factor: 5.0,
        },
        N::MinWithRightLowerBound {
            left: 21,
            right: 48,
            right_minimum: bounds.min_surface_right,
        },
    ]);
    Ok(CavePreparation {
        nodes,
        definitions,
        bounds: bounds.composition,
    })
}
fn prepare() -> Result<([N; 50], Vec<NoiseDefinition>), ClimateBuildError> {
    let prepared = prepare_underground_caves()?;
    Ok((prepared.nodes, prepared.definitions))
}

#[derive(Debug)]
pub struct NormalOverworldCaveEntrances {
    programs: [DensityProgram; 2],
    state: WorldRandomState,
    base3d: NormalOverworldBase3d,
}
impl NormalOverworldCaveEntrances {
    pub fn new(seed: i64, credits: &mut Base3dCredits) -> Result<Self, CaveEntranceBuildError> {
        let input = CaveEntranceBuildError::Inputs;
        let (nodes, definitions) = prepare().map_err(input)?;
        let programs = [
            DensityProgram::new(&nodes, 47).map_err(|e| input(ClimateBuildError::Program(e)))?,
            DensityProgram::new(&nodes, 49).map_err(|e| input(ClimateBuildError::Program(e)))?,
        ];
        let state = WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0)
            .map_err(|e| input(ClimateBuildError::State(e)))?;
        let base3d =
            NormalOverworldBase3d::new(seed, credits).map_err(CaveEntranceBuildError::Base3d)?;
        Ok(Self {
            programs,
            state,
            base3d,
        })
    }
    pub fn cached_noise_count(&self) -> usize {
        self.state.cached_noise_count()
    }
    pub fn bind(
        &mut self,
        field: NormalCaveEntranceField,
        credits: &mut WorkCredits,
    ) -> Result<BoundDensityProgram<'_>, DensityError> {
        self.programs[field.index()].bind_with_base3d(&mut self.state, &self.base3d, credits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cave_entrances_private_canonical_radii_three_guards_and_overlap_witness()
    -> Result<(), String> {
        let show = |e| format!("{e:?}");
        let mut r = [0.0; 7];
        for (i, kind) in KINDS.into_iter().enumerate() {
            let p = normal_cave_entrance_noise(kind).map_err(show)?;
            r[i] = radius(&p).map_err(show)?;
            let target = p.plan().target_sum().value();
            assert_eq!(
                r[i].to_bits(),
                ((target * 0.3333333333333333_f64 * 6.0_f64) as f32).to_bits()
            );
        }
        assert!(r[..6].iter().all(|v| *v > 1.0));
        assert_ne!(r[6].to_bits(), 1.0_f32.to_bits()); // No guessed unit bounds.
        let mut coordinates = [0.0; 3];
        for (i, kind) in [
            NormalRouterNoise::Continentalness,
            NormalRouterNoise::Erosion,
            NormalRouterNoise::Ridge,
        ]
        .into_iter()
        .enumerate()
        {
            coordinates[i] = radius(&normal_router_noise(kind).map_err(show)?).map_err(show)?;
        }
        let bounds = contracts(r, coordinates).map_err(show)?;
        // Independently authored f32 coefficients for the two selected maps.
        assert_eq!(bounds.rough_mapping.map(f32::to_bits), [0xbd4c_cccd; 2]);
        assert_eq!(
            bounds.thickness_mapping.map(f32::to_bits),
            [0xbc3c_6a80, 0xbd9c_ac08]
        );
        let (nodes, definitions) = prepare().map_err(show)?;
        assert_eq!(definitions.len(), 14);
        assert_eq!(&nodes[..22], &normal_sloped_cheese_nodes().map_err(show)?);
        assert!(
            matches!(nodes[38],N::MaxWithRightUpperBound{right_maximum,..} if right_maximum.to_bits()==bounds.max_3d_right.to_bits())
        );
        assert!(
            matches!(nodes[47],N::MinWithRightLowerBound{right_minimum,..} if right_minimum.to_bits()==bounds.min_entrance_right.to_bits())
        );
        assert!(
            matches!(nodes[49],N::MinWithRightLowerBound{right_minimum,..} if right_minimum.to_bits()==bounds.min_surface_right.to_bits())
        );
        // Independently authored binary32 vectors for controlled radii2/3.
        // These exercise the fixed recipe, not observed Java noise outputs.
        let control = contracts([2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 3.0], [1.0; 3]).map_err(show)?;
        assert_eq!(control.max_3d_right.to_bits(), 0x4080_0000);
        assert_eq!(control.min_entrance_right.to_bits(), 0xbead_d2f2);
        assert_eq!(control.min_surface_right.to_bits(), 0xc152_6667);
        assert_eq!(bound_product(-0.0, -1.0).to_bits(), 0);
        assert_eq!(bound_product(0.0, -1.0).to_bits(), 0);
        assert_eq!(lo(0.0, -0.0).to_bits(), (-0.0_f32).to_bits());
        assert_eq!(hi(-0.0, 0.0).to_bits(), 0);
        for bad in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
            let mut invalid = r;
            invalid[0] = bad;
            assert!(contracts(invalid, coordinates).is_err());
        }
        assert!(contracts(r, [0.29, coordinates[1], coordinates[2]]).is_err());
        let mut no_overlap = r;
        no_overlap[6] = 0.1;
        assert!(contracts(no_overlap, coordinates).is_err());
        Ok(())
    }
}
