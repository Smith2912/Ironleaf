//! Fixed normal-noise LEAF volumes over explicit supplied sampler state.
//! No seed, field phase, density graph or Java-output provenance is certified.
use crate::perlin_noise::NoiseError;
use ironleaf_model::ChunkPos;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalCornerLayout {
    MainCorners,
    ShiftBInput,
    PlanarY0,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalCornerError {
    CoordinateOverflow,
    InvalidScale,
    OutputLimit,
    LayerSampleLimit,
    ParameterLimit,
    CoordinateAdmissionLimit,
    WeightedAdditionLimit,
    StorageLimit,
    AllocationCapacity,
    MissingLayer { layer: usize },
    ScaledFrequency { layer: usize },
    ScaledAmplitude { layer: usize },
    LayerNoise { layer: usize, source: NoiseError },
    NonFiniteSample { layer: usize, index: usize },
    NonFiniteContribution { layer: usize, index: usize },
    NonFiniteAccumulation { layer: usize, index: usize },
    WorkAccounting,
}

/// Per-call units, not CPU time or changes to existing density/cache caps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NormalCornerLimits {
    pub maximum_output_values: usize,
    pub maximum_layer_samples: usize,
    pub maximum_parameter_sets: usize,
    pub maximum_coordinate_admissions: usize,
    pub maximum_weighted_additions: usize,
    /// New owned f32 output payload only. Excludes allocator, fixed stack and
    /// the borrowed sampler. Coefficient scratch arrays have1280 payload bytes.
    pub maximum_output_payload_bytes: usize,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NormalCornerWork {
    pub output_values: usize,
    pub layer_samples: usize,
    pub parameter_sets: usize,
    pub coordinate_admissions: usize,
    pub weighted_additions: usize,
}

/// Only the closed source domains can construct this internal frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CornerFrame {
    position: ChunkPos,
    layout: NormalCornerLayout,
    pub(crate) origin: [i32; 3],
    pub(crate) sizes: [usize; 3],
    steps: [i32; 3],
}

impl CornerFrame {
    fn origins(position: ChunkPos) -> Result<[i32; 2], NormalCornerError> {
        let mut result = [0; 2];
        for (index, chunk) in [position.x, position.z].into_iter().enumerate() {
            let start = i64::from(chunk) * 16;
            result[index] =
                i32::try_from(start).map_err(|_| NormalCornerError::CoordinateOverflow)?;
            // DensityVolume's inclusive extent is +19, not last sample+16.
            i32::try_from(start + 19).map_err(|_| NormalCornerError::CoordinateOverflow)?;
        }
        Ok(result)
    }

    pub(crate) fn main(position: ChunkPos) -> Result<Self, NormalCornerError> {
        let [x, z] = Self::origins(position)?;
        Ok(Self {
            position,
            layout: NormalCornerLayout::MainCorners,
            origin: [x, -64, z],
            sizes: [5, 49, 5],
            steps: [4, 8, 4],
        })
    }

    pub(crate) fn shift_b(position: ChunkPos) -> Result<Self, NormalCornerError> {
        let [x, z] = Self::origins(position)?;
        // YPrime is worldX, NOT the world's vertical/build-height axis.
        Ok(Self {
            position,
            layout: NormalCornerLayout::ShiftBInput,
            origin: [z, x, 0],
            sizes: [5, 5, 1],
            steps: [4, 4, 1],
        })
    }

    pub(crate) fn count(self) -> usize {
        self.sizes[0] * self.sizes[1] * self.sizes[2]
    }
    pub(crate) fn point(self, x: usize, y: usize, z: usize) -> [i32; 3] {
        [
            self.origin[0] + x as i32 * self.steps[0],
            self.origin[1] + y as i32 * self.steps[1],
            self.origin[2] + z as i32 * self.steps[2],
        ]
    }
    pub(crate) fn last(self) -> [i32; 3] {
        self.point(self.sizes[0] - 1, self.sizes[1] - 1, self.sizes[2] - 1)
    }
    pub(crate) fn index(self, x: usize, y: usize, z: usize) -> usize {
        y + (x + z * self.sizes[0]) * self.sizes[1]
    }

    pub(crate) fn preflight(
        self,
        layers: usize,
        limits: NormalCornerLimits,
    ) -> Result<NormalCornerWork, NormalCornerError> {
        let output_values = self.count();
        let layer_samples = output_values
            .checked_mul(layers)
            .ok_or(NormalCornerError::LayerSampleLimit)?;
        let coordinate_admissions = layers
            .checked_mul(6)
            .and_then(|n| layer_samples.checked_mul(3).and_then(|p| n.checked_add(p)))
            .ok_or(NormalCornerError::CoordinateAdmissionLimit)?;
        let payload = output_values
            .checked_mul(core::mem::size_of::<f32>())
            .ok_or(NormalCornerError::StorageLimit)?;
        if output_values > limits.maximum_output_values {
            return Err(NormalCornerError::OutputLimit);
        }
        if layer_samples > limits.maximum_layer_samples {
            return Err(NormalCornerError::LayerSampleLimit);
        }
        if layers > limits.maximum_parameter_sets {
            return Err(NormalCornerError::ParameterLimit);
        }
        if coordinate_admissions > limits.maximum_coordinate_admissions {
            return Err(NormalCornerError::CoordinateAdmissionLimit);
        }
        if layer_samples > limits.maximum_weighted_additions {
            return Err(NormalCornerError::WeightedAdditionLimit);
        }
        if payload > limits.maximum_output_payload_bytes {
            return Err(NormalCornerError::StorageLimit);
        }
        Ok(NormalCornerWork {
            output_values,
            layer_samples,
            parameter_sets: layers,
            coordinate_admissions,
            weighted_additions: layer_samples,
        })
    }
}

/// Values are calculated from supplied immutable state. This is not a native
/// terrain-density lattice, seed certificate or interpolation input phase cast.
#[derive(Debug)]
pub struct NormalNoiseLattice {
    frame: CornerFrame,
    values: Vec<f32>,
    work: NormalCornerWork,
}
impl NormalNoiseLattice {
    pub(crate) fn completed(
        frame: CornerFrame,
        values: Vec<f32>,
        work: NormalCornerWork,
        expected: NormalCornerWork,
    ) -> Result<Self, NormalCornerError> {
        if values.len() != frame.count() || work != expected {
            return Err(NormalCornerError::WorkAccounting);
        }
        Ok(Self {
            frame,
            values,
            work,
        })
    }
    pub fn position(&self) -> ChunkPos {
        self.frame.position
    }
    pub fn layout(&self) -> NormalCornerLayout {
        self.frame.layout
    }
    pub fn sizes(&self) -> [usize; 3] {
        self.frame.sizes
    }
    pub fn origin(&self) -> [i32; 3] {
        self.frame.origin
    }
    pub fn steps(&self) -> [i32; 3] {
        self.frame.steps
    }
    pub fn inclusive_max(&self) -> [i32; 3] {
        core::array::from_fn(|i| {
            self.frame.origin[i] + self.frame.sizes[i] as i32 * self.frame.steps[i] - 1
        })
    }
    pub fn values(&self) -> &[f32] {
        &self.values
    }
    pub fn work(&self) -> NormalCornerWork {
        self.work
    }
    pub fn coordinate(&self, x: u8, y: u8, z: u8) -> Option<[i32; 3]> {
        let [x, y, z] = [usize::from(x), usize::from(y), usize::from(z)];
        if x >= self.frame.sizes[0] || y >= self.frame.sizes[1] || z >= self.frame.sizes[2] {
            return None;
        }
        Some(self.frame.point(x, y, z))
    }
    pub fn value(&self, x: u8, y: u8, z: u8) -> Option<f32> {
        self.coordinate(x, y, z)?;
        Some(
            self.values[self
                .frame
                .index(usize::from(x), usize::from(y), usize::from(z))],
        )
    }
}

impl CornerFrame {
    /// Compiler-selected Y slice; keep the incoming main-volume Y stride.
    pub(crate) fn planar_y0(position: ChunkPos) -> Result<Self, NormalCornerError> {
        let [x, z] = Self::origins(position)?;
        Ok(Self {
            position,
            layout: NormalCornerLayout::PlanarY0,
            origin: [x, 0, z],
            sizes: [5, 1, 5],
            steps: [4, 8, 4],
        })
    }
}
