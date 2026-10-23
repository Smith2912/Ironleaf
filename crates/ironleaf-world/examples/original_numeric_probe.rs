//! Fixed original Ironleaf scalar output; not an official Java fixture.
//! Only composes qualified public samplers. External custody binds source,
//! binary and output hashes; this producer implements no new noise arithmetic.
use std::io::{self, Write};

use ironleaf_world::{
    blended_noise::{Base3dCredits, NormalOverworldBase3d},
    overworld_router::{
        NormalOverworldInput, NormalRouterNoise, normal_router_noise, normal_router_program,
    },
    unadjusted_normal_construction::ConstructionCredits,
    world_random_state::{DimensionScope, WorkCredits, WorldRandomState},
};

const MAX_OUTPUT_BYTES: usize = 128 * 1024;
const EXPECTED_VALUES: usize = 390;
const SEEDS: [i64; 5] = [i64::MIN, -1, 0, 1, i64::MAX];
const POINTS: [[i32; 3]; 6] = [
    [0, -64, 0],
    [0, 319, 0],
    [1, 0, -1],
    [-1, 63, 1],
    [16777217, 64, -16777217],
    [-30000000, 255, 30000000],
];
const FIELDS: [NormalOverworldInput; 6] = [
    NormalOverworldInput::Temperature,
    NormalOverworldInput::Vegetation,
    NormalOverworldInput::Continents,
    NormalOverworldInput::Erosion,
    NormalOverworldInput::Ridges,
    NormalOverworldInput::RidgesFolded,
];
const RAW: [(NormalRouterNoise, &str); 6] = [
    (NormalRouterNoise::Offset, "minecraft:offset"),
    (NormalRouterNoise::Temperature, "minecraft:temperature"),
    (NormalRouterNoise::Vegetation, "minecraft:vegetation"),
    (
        NormalRouterNoise::Continentalness,
        "minecraft:continentalness",
    ),
    (NormalRouterNoise::Erosion, "minecraft:erosion"),
    (NormalRouterNoise::Ridge, "minecraft:ridge"),
];

fn refused(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
fn failure(error: impl std::fmt::Debug) -> io::Error {
    refused(format!("qualified sampler refused: {error:?}"))
}

/// Stage the complete finite document before publishing stdout. Refuse a write
/// before it crosses the byte cap; reserve the entire admitted storage once.
struct Document(Vec<u8>);
impl Document {
    fn new() -> io::Result<Self> {
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(MAX_OUTPUT_BYTES)
            .map_err(|_| refused("output allocation capacity"))?;
        Ok(Self(bytes))
    }
}
impl Write for Document {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if !bytes.is_ascii() || bytes.len() > MAX_OUTPUT_BYTES - self.0.len() {
            return Err(refused("ASCII output byte limit"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn row(
    out: &mut Document,
    index: usize,
    seed: i64,
    point: [i32; 3],
    family: &str,
    name: &str,
    value: f32,
) -> io::Result<()> {
    if !value.is_finite() || index >= EXPECTED_VALUES {
        return Err(refused("nonfinite sample or excess value"));
    }
    let [x, y, z] = point;
    writeln!(
        out,
        "{{\"kind\":\"sample\",\"family\":\"{family}\",\"field\":\"{name}\",\"seed\":\"{seed}\",\"x\":{x},\"y\":{y},\"z\":{z},\"bits\":\"{:08x}\"}}",
        value.to_bits()
    )
}

fn render() -> io::Result<Document> {
    let mut out = Document::new()?;
    writeln!(
        out,
        "{{\"kind\":\"header\",\"schema\":\"ironleaf-original-numeric-v1\",\"expected_values\":390,\"float_format\":\"raw-ieee754-binary32\"}}"
    )?;
    let mut index = 0;
    for seed in SEEDS {
        let mut definitions = Vec::new();
        let mut keys = Vec::new();
        definitions
            .try_reserve_exact(RAW.len())
            .map_err(|_| refused("definition allocation capacity"))?;
        keys.try_reserve_exact(RAW.len())
            .map_err(|_| refused("key allocation capacity"))?;
        for (kind, name) in RAW {
            let plan = normal_router_noise(kind).map_err(failure)?;
            let key = plan.metadata().key;
            if key.as_bytes() != name.as_bytes() {
                return Err(refused("raw key identity"));
            }
            keys.push(key);
            definitions.push(plan.into_definition());
        }
        let mut state =
            WorldRandomState::new(seed, DimensionScope::Overworld, false, definitions, 0)
                .map_err(failure)?;
        let mut work = WorkCredits {
            resource_hashes: 6,
            construction: ConstructionCredits {
                parent_draws: 512,
                child_draws: 131072,
                named_hashes: 1024,
            },
        };
        let mut terrain_work = Base3dCredits {
            root_draws: 2,
            resource_hashes: 1,
            terrain_draws: 100000,
        };
        let terrain = NormalOverworldBase3d::new(seed, &mut terrain_work).map_err(failure)?;
        let programs = FIELDS.map(normal_router_program);
        for point in POINTS {
            for (field, program) in FIELDS.iter().zip(&programs) {
                let program = program.as_ref().map_err(failure)?;
                let value = program
                    .bind(&mut state, &mut work)
                    .map_err(failure)?
                    .sample(point, 8)
                    .map_err(failure)?
                    .value;
                row(
                    &mut out,
                    index,
                    seed,
                    point,
                    "named_input",
                    field.name(),
                    value,
                )?;
                index += 1;
            }
            let value = terrain
                .sampler()
                .sample_scalar(point, 40)
                .map_err(failure)?
                .value;
            row(
                &mut out,
                index,
                seed,
                point,
                "named_input",
                "minecraft:overworld/base_3d_noise",
                value,
            )?;
            index += 1;
            for ((_, name), key) in RAW.iter().zip(&keys) {
                let value = state
                    .noise(*key, &mut work)
                    .map_err(failure)?
                    .sampler
                    .sample(point.map(f64::from))
                    .map_err(failure)?;
                row(&mut out, index, seed, point, "raw_noise", name, value)?;
                index += 1;
            }
        }
        if state.cached_noise_count() != 6 || work.resource_hashes != 0 {
            return Err(refused("six-noise cache identity"));
        }
    }
    if index != EXPECTED_VALUES {
        return Err(refused("incomplete value count"));
    }
    writeln!(out, "{{\"kind\":\"complete\",\"values\":{index}}}")?;
    Ok(out)
}

fn main() -> io::Result<()> {
    if std::env::args_os().count() != 1 {
        return Err(refused("fixed input: arguments are refused"));
    }
    let document = render()?;
    let mut stdout = io::stdout().lock();
    stdout.write_all(&document.0)?;
    stdout.flush()
}
