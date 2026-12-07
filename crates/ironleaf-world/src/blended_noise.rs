//! Original finite normal-Overworld base3D construction and selected samplers.
//! Scalar and volume kernels are distinct. This is not final density or terrain.
use crate::{
    ChunkSnapshot, LocalBlockPos,
    generation::{GenerationError, GenerationSpec},
    perlin_construction::{self, PerlinConstructionError},
    perlin_noise::{PerlinNoise, SmearError},
    world_random_state::{DimensionScope, KeyError, ResourceKey, StateError, WorldRandomState},
    xoroshiro::Xoroshiro128PlusPlus,
};
use core::{mem::size_of, ops::Range};
use ironleaf_model::ChunkPos;

pub const BASE3D_LAYERS: usize = 40;
const XZ: f64 = 684.412 * 0.25;
const Y: f64 = 684.412 * 0.125;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base3dError {
    RootDrawLimit,
    ResourceHashLimit,
    AllocationCapacity,
    LayerSampleLimit,
    SampleLimit,
    StorageLimit,
    EntryLimit,
    SeedMismatch,
    MissingLayer,
    Key(KeyError),
    State(StateError),
    Construction(PerlinConstructionError),
    Smear { layer: usize, source: SmearError },
    NonFinite { layer: usize },
    Geometry(GenerationError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Base3dCredits {
    pub root_draws: usize,
    pub resource_hashes: usize,
    pub terrain_draws: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct BlendedLayer {
    pub noise: PerlinNoise,
    pub frequency: f64,
    pub fudge_y_scale: f64,
    pub weight: f32,
}

#[derive(Debug)]
pub struct BlendedSampler {
    layers: Vec<BlendedLayer>,
    construction_draws: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Base3dSample {
    pub value: f32,
    pub choice: f32,
    pub layer_samples: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Base3dLimits {
    pub maximum_samples: usize,
    pub maximum_layer_samples: usize,
    pub maximum_entries: usize,
    /// Three peak f32 buffers, or final buffer plus staged entries; excludes
    /// allocator/Vec overhead and the already constructed caller-owned sampler.
    pub maximum_storage_bytes: usize,
}

#[derive(Debug)]
pub struct Base3dVolume {
    pub position: ChunkPos,
    pub minimum_y: i32,
    pub maximum_y: i32,
    values: Vec<f32>,
    pub layer_samples: usize,
}
impl Base3dVolume {
    pub fn values(&self) -> &[f32] {
        &self.values
    }
    pub fn value(&self, x: u8, y: i32, z: u8) -> Option<f32> {
        if x >= 16 || z >= 16 || y < self.minimum_y || y >= self.maximum_y {
            return None;
        }
        let height = (self.maximum_y - self.minimum_y) as usize;
        self.values
            .get((y - self.minimum_y) as usize + (usize::from(x) + usize::from(z) * 16) * height)
            .copied()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Base3dOutput {
    pub snapshot: ChunkSnapshot,
    pub samples: usize,
    pub layer_samples: usize,
}

#[allow(
    clippy::manual_clamp,
    reason = "Retain the selected Mth lower comparison and upper minimum sequence."
)]
fn clamp_choice(value: f32) -> f32 {
    if value < 0.0 { 0.0 } else { value.min(1.0) }
}
fn mix(choice: f32, first: f32, second: f32) -> f32 {
    if choice == 0.0 {
        first
    } else if choice == 1.0 {
        second
    } else {
        first + choice * (second - first)
    }
}
fn buffer(count: usize) -> Result<Vec<f32>, Base3dError> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(count)
        .map_err(|_| Base3dError::AllocationCapacity)?;
    values.resize(count, 0.0);
    Ok(values)
}

impl BlendedSampler {
    /// Fixed normal tuple(.25,.125,80,160,8). One sequential supplied stream,
    /// no positional forks or octave-name hashing. RNG/credit publication occurs
    /// only after all forty constructors succeed (original Rust failure policy).
    pub fn from_xoroshiro(
        random: &mut Xoroshiro128PlusPlus,
        remaining_draws: &mut usize,
    ) -> Result<Self, Base3dError> {
        let mut staged = *random;
        let mut remaining = *remaining_draws;
        let mut layers = Vec::new();
        layers
            .try_reserve_exact(BASE3D_LAYERS)
            .map_err(|_| Base3dError::AllocationCapacity)?;
        let limit_smear = Y * 8.0;
        for (count, smear, mut weight) in [
            (16, limit_smear, 0.9999847412109375_f64 / (65536.0 - 1.0)),
            (16, limit_smear, 0.9999847412109375_f64 / (65536.0 - 1.0)),
            (8, limit_smear / 160.0, 12.75_f64 / (256.0 - 1.0)),
        ] {
            let mut frequency = 1.0_f64;
            for _ in 0..count {
                let built = perlin_construction::from_xoroshiro(&mut staged, remaining)
                    .map_err(Base3dError::Construction)?;
                remaining -= built.draws;
                layers.push(BlendedLayer {
                    noise: built.noise,
                    frequency,
                    fudge_y_scale: smear * frequency,
                    weight: weight as f32,
                });
                frequency /= 2.0;
                weight *= 2.0;
            }
        }
        let result = Self {
            layers,
            construction_draws: *remaining_draws - remaining,
        };
        *random = staged;
        *remaining_draws = remaining;
        Ok(result)
    }
    pub fn layer(&self, index: usize) -> Option<&BlendedLayer> {
        self.layers.get(index)
    }
    pub fn construction_draws(&self) -> usize {
        self.construction_draws
    }

    fn scalar_group(
        &self,
        point: [i32; 3],
        range: Range<usize>,
        scales: [f64; 2],
        remaining: &mut usize,
    ) -> Result<f32, Base3dError> {
        let scaled = [
            f64::from(point[0]) * scales[0],
            f64::from(point[1]) * scales[1],
            f64::from(point[2]) * scales[0],
        ];
        let mut value = 0.0_f32;
        for index in range {
            if *remaining == 0 {
                return Err(Base3dError::LayerSampleLimit);
            }
            *remaining -= 1;
            let layer = self.layers.get(index).ok_or(Base3dError::MissingLayer)?;
            let sample = layer
                .noise
                .sample_smeared(scaled.map(|v| v * layer.frequency), layer.fudge_y_scale)
                .map_err(|source| Base3dError::Smear {
                    layer: index,
                    source,
                })?;
            let contribution = layer.weight * sample;
            value += contribution;
            if !contribution.is_finite() || !value.is_finite() {
                return Err(Base3dError::NonFinite { layer: index });
            }
        }
        Ok(value)
    }
    pub fn sample_scalar(
        &self,
        point: [i32; 3],
        maximum_layer_samples: usize,
    ) -> Result<Base3dSample, Base3dError> {
        let mut remaining = maximum_layer_samples;
        let main = self.scalar_group(point, 32..40, [XZ / 80.0, Y / 160.0], &mut remaining)?;
        let choice = clamp_choice(main + 0.5_f32);
        let value = if choice == 0.0 {
            self.scalar_group(point, 0..16, [XZ, Y], &mut remaining)?
        } else if choice == 1.0 {
            self.scalar_group(point, 16..32, [XZ, Y], &mut remaining)?
        } else {
            let first = self.scalar_group(point, 0..16, [XZ, Y], &mut remaining)?;
            let second = self.scalar_group(point, 16..32, [XZ, Y], &mut remaining)?;
            mix(choice, first, second)
        };
        Ok(Base3dSample {
            value,
            choice,
            layer_samples: maximum_layer_samples - remaining,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn scalar_column_group(
        &self,
        fx: f64,
        fz: f64,
        ys: &[i32],
        range: Range<usize>,
        scales: [f64; 2],
        acc: &mut [f32],
        mask: Option<&[bool]>,
    ) -> Result<(), Base3dError> {
        let scaled_x = fx * scales[0];
        let scaled_z = fz * scales[0];
        for index in range {
            let layer = self.layers.get(index).ok_or(Base3dError::MissingLayer)?;
            let xz = layer
                .noise
                .prepare_xz(scaled_x * layer.frequency, scaled_z * layer.frequency)
                .map_err(|source| Base3dError::Smear {
                    layer: index,
                    source: crate::perlin_noise::SmearError::Input(source),
                })?;
            let y_scale = scales[1] * layer.frequency;
            for (k, &cy) in ys.iter().enumerate() {
                if mask.is_some_and(|m| !m[k]) {
                    continue;
                }
                let sample = layer
                    .noise
                    .smeared_with_xz(&xz, f64::from(cy) * y_scale, layer.fudge_y_scale)
                    .map_err(|source| Base3dError::Smear {
                        layer: index,
                        source,
                    })?;
                let contribution = layer.weight * sample;
                acc[k] += contribution;
                if !contribution.is_finite() || !acc[k].is_finite() {
                    return Err(Base3dError::NonFinite { layer: index });
                }
            }
        }
        Ok(())
    }

    /// Column-batched scalar Base3D evaluation for up to 49 Y coordinates at
    /// one `(x, z)` column, hoisting X/Z setup once per layer.
    pub(crate) fn sample_scalar_column(
        &self,
        x: i32,
        z: i32,
        ys: &[i32],
        out: &mut [f32],
    ) -> Result<(), Base3dError> {
        let count = ys.len();
        if count > 49 || out.len() != count {
            return Err(Base3dError::SampleLimit);
        }
        if count == 0 {
            return Ok(());
        }
        let fx = f64::from(x);
        let fz = f64::from(z);

        let mut main_acc = [0.0_f32; 49];
        self.scalar_column_group(
            fx,
            fz,
            ys,
            32..40,
            [XZ / 80.0, Y / 160.0],
            &mut main_acc[..count],
            None,
        )?;

        let mut choice = [0.0_f32; 49];
        let mut need_first = [false; 49];
        let mut need_second = [false; 49];
        let mut any_first = false;
        let mut any_second = false;
        for k in 0..count {
            let c = clamp_choice(main_acc[k] + 0.5_f32);
            choice[k] = c;
            let f = c != 1.0_f32;
            let s = c != 0.0_f32;
            need_first[k] = f;
            need_second[k] = s;
            any_first |= f;
            any_second |= s;
        }

        let mut first_acc = [0.0_f32; 49];
        if any_first {
            self.scalar_column_group(
                fx,
                fz,
                ys,
                0..16,
                [XZ, Y],
                &mut first_acc[..count],
                Some(&need_first[..count]),
            )?;
        }

        let mut second_acc = [0.0_f32; 49];
        if any_second {
            self.scalar_column_group(
                fx,
                fz,
                ys,
                16..32,
                [XZ, Y],
                &mut second_acc[..count],
                Some(&need_second[..count]),
            )?;
        }

        for k in 0..count {
            let c = choice[k];
            out[k] = if c == 0.0_f32 {
                first_acc[k]
            } else if c == 1.0_f32 {
                second_acc[k]
            } else {
                mix(c, first_acc[k], second_acc[k])
            };
        }
        Ok(())
    }
    fn volume_group(
        &self,
        geometry: Geometry,
        range: Range<usize>,
        scales: [f64; 2],
        values: &mut [f32],
    ) -> Result<(), Base3dError> {
        for index in range {
            let layer = self.layers.get(index).ok_or(Base3dError::MissingLayer)?;
            let xz_scale = scales[0] * layer.frequency;
            let y_scale = scales[1] * layer.frequency;
            for z in 0..16 {
                for x in 0..16 {
                    for offset in 0..geometry.height {
                        let slot = offset + (x + z * 16) * geometry.height;
                        let point = [
                            f64::from(geometry.base_x + x as i32) * xz_scale,
                            f64::from(geometry.minimum_y + offset as i32) * y_scale,
                            f64::from(geometry.base_z + z as i32) * xz_scale,
                        ];
                        let sample = layer
                            .noise
                            .sample_smeared_volume(point, layer.fudge_y_scale)
                            .map_err(|source| Base3dError::Smear {
                                layer: index,
                                source,
                            })?;
                        let contribution = layer.weight * sample;
                        values[slot] += contribution;
                        if !contribution.is_finite() || !values[slot].is_finite() {
                            return Err(Base3dError::NonFinite { layer: index });
                        }
                    }
                }
            }
        }
        Ok(())
    }
    /// Dedicated selected volume kernel, not repeated scalar samples. Main,
    /// choice postprocess, min and max are eager and ordered as in the source.
    pub fn sample_volume(
        &self,
        position: ChunkPos,
        minimum_y: i32,
        maximum_y: i32,
        limits: Base3dLimits,
    ) -> Result<Base3dVolume, Base3dError> {
        let geometry = Geometry::new(position, minimum_y, maximum_y)?;
        let count = geometry.height * 256;
        if count > limits.maximum_samples {
            return Err(Base3dError::SampleLimit);
        }
        let layer_samples = count * BASE3D_LAYERS;
        if layer_samples > limits.maximum_layer_samples {
            return Err(Base3dError::LayerSampleLimit);
        }
        if count * size_of::<f32>() * 3 > limits.maximum_storage_bytes {
            return Err(Base3dError::StorageLimit);
        }
        let mut choice = buffer(count)?;
        let mut first = buffer(count)?;
        let mut second = buffer(count)?;
        self.volume_group(geometry, 32..40, [XZ / 80.0, Y / 160.0], &mut choice)?;
        for value in &mut choice {
            *value = clamp_choice(*value + 0.5_f32);
        }
        self.volume_group(geometry, 0..16, [XZ, Y], &mut first)?;
        self.volume_group(geometry, 16..32, [XZ, Y], &mut second)?;
        for ((value, first), second) in choice.iter_mut().zip(first).zip(second) {
            *value = mix(*value, first, second);
        }
        Ok(Base3dVolume {
            position,
            minimum_y,
            maximum_y,
            values: choice,
            layer_samples,
        })
    }
}

#[derive(Debug, Clone, Copy)]
struct Geometry {
    base_x: i32,
    base_z: i32,
    minimum_y: i32,
    height: usize,
}
impl Geometry {
    fn new(position: ChunkPos, minimum_y: i32, maximum_y: i32) -> Result<Self, Base3dError> {
        if minimum_y < crate::chunk_output::MINIMUM_Y
            || maximum_y > crate::chunk_output::MAXIMUM_Y
            || minimum_y > maximum_y
        {
            return Err(Base3dError::Geometry(GenerationError::InvalidRange));
        }
        let x = i64::from(position.x) * 16;
        let z = i64::from(position.z) * 16;
        for value in [x, x + 15, z, z + 15] {
            i32::try_from(value)
                .map_err(|_| Base3dError::Geometry(GenerationError::CoordinateOverflow))?;
        }
        Ok(Self {
            base_x: x as i32,
            base_z: z as i32,
            minimum_y,
            height: (maximum_y - minimum_y) as usize,
        })
    }
}

#[derive(Debug)]
pub struct NormalOverworldBase3d {
    seed: i64,
    sampler: BlendedSampler,
}
impl NormalOverworldBase3d {
    pub const fn name() -> &'static str {
        "minecraft:overworld/base_3d_noise"
    }
    /// Two world-fork words, one resource MD5 and actual sequential terrain
    /// words are charged on complete success only; no shared cache is mutated.
    pub fn new(seed: i64, credits: &mut Base3dCredits) -> Result<Self, Base3dError> {
        if credits.root_draws < 2 {
            return Err(Base3dError::RootDrawLimit);
        }
        if credits.resource_hashes == 0 {
            return Err(Base3dError::ResourceHashLimit);
        }
        let mut staged = *credits;
        let state = WorldRandomState::new(seed, DimensionScope::Overworld, false, vec![], 0)
            .map_err(Base3dError::State)?;
        let [world_low, world_high] = state.world_factory().state();
        let key = ResourceKey::new("minecraft:terrain").map_err(Base3dError::Key)?;
        let [low, high] = key.seed_words();
        let mut random = Xoroshiro128PlusPlus::from_state(low ^ world_low, high ^ world_high);
        let sampler = BlendedSampler::from_xoroshiro(&mut random, &mut staged.terrain_draws)?;
        staged.root_draws -= 2;
        staged.resource_hashes -= 1;
        *credits = staged;
        Ok(Self { seed, sampler })
    }
    pub(crate) fn seed(&self) -> i64 {
        self.seed
    }
    pub fn sampler(&self) -> &BlendedSampler {
        &self.sampler
    }
    /// Partial base3D sign materialization using the selected volume arithmetic
    /// route. No aquifer/surface/biome/final-density or full-chunk status follows.
    pub fn generate(
        &self,
        spec: GenerationSpec,
        limits: Base3dLimits,
    ) -> Result<Base3dOutput, Base3dError> {
        if spec.seed != self.seed {
            return Err(Base3dError::SeedMismatch);
        }
        let volume =
            self.sampler
                .sample_volume(spec.position, spec.minimum_y, spec.maximum_y, limits)?;
        let count = if spec.fill_state == spec.default_state {
            0
        } else {
            volume.values.iter().filter(|v| **v > 0.0).count()
        };
        if count > limits.maximum_entries {
            return Err(Base3dError::EntryLimit);
        }
        let bytes = count
            .checked_mul(size_of::<(LocalBlockPos, ironleaf_model::BlockState)>())
            .and_then(|v| v.checked_add(volume.values.len() * size_of::<f32>()))
            .ok_or(Base3dError::StorageLimit)?;
        if bytes > limits.maximum_storage_bytes {
            return Err(Base3dError::StorageLimit);
        }
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(count)
            .map_err(|_| Base3dError::AllocationCapacity)?;
        if spec.fill_state != spec.default_state {
            let height = (spec.maximum_y - spec.minimum_y) as usize;
            for (index, value) in volume.values.iter().enumerate() {
                if *value > 0.0 {
                    let column = index / height;
                    entries.push((
                        LocalBlockPos {
                            x: (column % 16) as u8,
                            y: spec.minimum_y + (index % height) as i32,
                            z: (column / 16) as u8,
                        },
                        spec.fill_state,
                    ));
                }
            }
            entries.sort_unstable_by_key(|(position, _)| *position);
        }
        Ok(Base3dOutput {
            snapshot: ChunkSnapshot {
                position: spec.position,
                default_state: spec.default_state,
                entries,
            },
            samples: volume.values.len(),
            layer_samples: volume.layer_samples,
        })
    }
}

/// Limits for the fixed native main-corner input, separate from block volumes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Base3dCornerLimits {
    pub maximum_output_values: usize,
    pub maximum_layer_samples: usize,
    /// Live logical f32 payload only; excludes allocator/Vec and sampler storage.
    pub maximum_live_f32_payload_bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base3dCornerError {
    Frame(crate::normal_corner_volume::NormalCornerError),
    ArithmeticOverflow,
    OutputLimit,
    LayerSampleLimit,
    StorageLimit,
    Kernel(Base3dError),
    NonFiniteBlend { index: usize },
    WorkAccounting,
}

/// Measured completed work; payload excludes allocator overhead and input state.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Base3dCornerWork {
    pub output_values: usize,
    pub layer_samples: usize,
    pub parameter_sets: usize,
    pub peak_f32_payload_bytes: usize,
}

/// Native Base3D input corners, not interpolated or final terrain density.
#[derive(Debug)]
pub struct Base3dCornerVolume {
    position: ChunkPos,
    frame: crate::normal_corner_volume::CornerFrame,
    values: Vec<f32>,
    work: Base3dCornerWork,
}

impl Base3dCornerVolume {
    pub fn position(&self) -> ChunkPos {
        self.position
    }
    pub fn origin(&self) -> [i32; 3] {
        self.frame.origin
    }
    pub fn sizes(&self) -> [usize; 3] {
        self.frame.sizes
    }
    pub fn steps(&self) -> [i32; 3] {
        [4, 8, 4]
    }
    pub fn inclusive_max(&self) -> [i32; 3] {
        let last = self.frame.last();
        [last[0] + 3, last[1] + 7, last[2] + 3]
    }
    /// Y-fast: y + (x + z*5)*49.
    pub fn values(&self) -> &[f32] {
        &self.values
    }
    pub fn work(&self) -> Base3dCornerWork {
        self.work
    }
    pub fn coordinate(&self, x: u8, y: u8, z: u8) -> Option<[i32; 3]> {
        let [x, y, z] = [usize::from(x), usize::from(y), usize::from(z)];
        if x >= 5 || y >= 49 || z >= 5 {
            return None;
        }
        Some(self.frame.point(x, y, z))
    }
    pub fn value(&self, x: u8, y: u8, z: u8) -> Option<f32> {
        self.coordinate(x, y, z)?;
        self.values
            .get(
                self.frame
                    .index(usize::from(x), usize::from(y), usize::from(z)),
            )
            .copied()
    }
}

impl BlendedSampler {
    fn corner_group(
        &self,
        frame: crate::normal_corner_volume::CornerFrame,
        range: Range<usize>,
        scales: [f64; 2],
        values: &mut [f32],
        work: &mut Base3dCornerWork,
    ) -> Result<(), Base3dCornerError> {
        for index in range {
            let layer = self
                .layers
                .get(index)
                .ok_or(Base3dCornerError::Kernel(Base3dError::MissingLayer))?;
            let xz_scale = scales[0] * layer.frequency;
            let y_scale = scales[1] * layer.frequency;
            work.parameter_sets += 1;
            for z in 0..5 {
                for x in 0..5 {
                    for y in 0..49 {
                        let integer = frame.point(x, y, z);
                        let point = [
                            f64::from(integer[0]) * xz_scale,
                            f64::from(integer[1]) * y_scale,
                            f64::from(integer[2]) * xz_scale,
                        ];
                        let sample = layer
                            .noise
                            .sample_smeared_volume(point, layer.fudge_y_scale)
                            .map_err(|source| {
                                Base3dCornerError::Kernel(Base3dError::Smear {
                                    layer: index,
                                    source,
                                })
                            })?;
                        let contribution = layer.weight * sample;
                        let slot = frame.index(x, y, z);
                        values[slot] += contribution;
                        if !contribution.is_finite() || !values[slot].is_finite() {
                            return Err(Base3dCornerError::Kernel(Base3dError::NonFinite {
                                layer: index,
                            }));
                        }
                        work.layer_samples += 1;
                    }
                }
            }
        }
        Ok(())
    }
}

impl NormalOverworldBase3d {
    /// Fixed normal main input: 5x49x5, stride4/8/4, including Y320.
    /// Eager native volume arithmetic; construction credits are never modified.
    pub fn sample_normal_corners(
        &self,
        position: ChunkPos,
        limits: Base3dCornerLimits,
    ) -> Result<Base3dCornerVolume, Base3dCornerError> {
        let frame = crate::normal_corner_volume::CornerFrame::main(position)
            .map_err(Base3dCornerError::Frame)?;
        let count = frame
            .sizes
            .into_iter()
            .try_fold(1_usize, |n, size| n.checked_mul(size))
            .ok_or(Base3dCornerError::ArithmeticOverflow)?;
        let layer_samples = count
            .checked_mul(BASE3D_LAYERS)
            .ok_or(Base3dCornerError::ArithmeticOverflow)?;
        let bytes = count
            .checked_mul(size_of::<f32>())
            .and_then(|n| n.checked_mul(3))
            .ok_or(Base3dCornerError::ArithmeticOverflow)?;
        if count > limits.maximum_output_values {
            return Err(Base3dCornerError::OutputLimit);
        }
        if layer_samples > limits.maximum_layer_samples {
            return Err(Base3dCornerError::LayerSampleLimit);
        }
        if bytes > limits.maximum_live_f32_payload_bytes {
            return Err(Base3dCornerError::StorageLimit);
        }
        let mut choice = buffer(count).map_err(Base3dCornerError::Kernel)?;
        let mut first = buffer(count).map_err(Base3dCornerError::Kernel)?;
        let mut second = buffer(count).map_err(Base3dCornerError::Kernel)?;
        let mut work = Base3dCornerWork {
            peak_f32_payload_bytes: core::mem::size_of_val(choice.as_slice())
                + core::mem::size_of_val(first.as_slice())
                + core::mem::size_of_val(second.as_slice()),
            ..Base3dCornerWork::default()
        };
        self.sampler.corner_group(
            frame,
            32..40,
            [XZ / 80.0, Y / 160.0],
            &mut choice,
            &mut work,
        )?;
        for value in &mut choice {
            *value = clamp_choice(*value + 0.5_f32);
        }
        self.sampler
            .corner_group(frame, 0..16, [XZ, Y], &mut first, &mut work)?;
        self.sampler
            .corner_group(frame, 16..32, [XZ, Y], &mut second, &mut work)?;
        for (index, ((value, first), second)) in
            choice.iter_mut().zip(first).zip(second).enumerate()
        {
            *value = mix(*value, first, second);
            if !value.is_finite() {
                return Err(Base3dCornerError::NonFiniteBlend { index });
            }
            work.output_values += 1;
        }
        let expected = Base3dCornerWork {
            output_values: count,
            layer_samples,
            parameter_sets: BASE3D_LAYERS,
            peak_f32_payload_bytes: bytes,
        };
        if work != expected || choice.len() != frame.count() {
            return Err(Base3dCornerError::WorkAccounting);
        }
        Ok(Base3dCornerVolume {
            position,
            frame,
            values: choice,
            work,
        })
    }
}
