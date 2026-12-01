//! Original supplied-state modern pair assembly. See ORIGINAL_NORMAL_NOISE.md.
//! The normalization factor and both Perlin states are supplied, never derived.

use crate::noise_octaves::{NoiseOctaves, OctaveError, PerlinLayer};
use crate::perlin_noise::PerlinNoise;

/// Original pair cap, fitting the existing fixed 64-layer stack.
pub const MAX_NORMAL_OCTAVES: usize = 32;
const SECOND_INPUT_FACTOR: f64 = 1.0181268882175227;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalNoiseError {
    InvalidFrequency,
    InvalidAmplitude,
    InvalidNormalizationFactor,
    OctaveLimit,
    NonFiniteWeightProduct { octave: usize },
    NonFiniteWeightCast { octave: usize },
    NonFiniteSecondFrequency { octave: usize },
    Stack(OctaveError),
}

/// Two validated original samplers and finite supplied double coefficients.
#[derive(Debug, Clone, Copy)]
pub struct NormalOctave {
    first: PerlinNoise,
    second: PerlinNoise,
    frequency: f64,
    amplitude: f64,
}

impl NormalOctave {
    /// Frequency is admitted before amplitude; finite signed zeros are kept.
    pub fn new(
        first: PerlinNoise,
        second: PerlinNoise,
        frequency: f64,
        amplitude: f64,
    ) -> Result<Self, NormalNoiseError> {
        if !frequency.is_finite() {
            return Err(NormalNoiseError::InvalidFrequency);
        }
        if !amplitude.is_finite() {
            return Err(NormalNoiseError::InvalidAmplitude);
        }
        Ok(Self {
            first,
            second,
            frequency,
            amplitude,
        })
    }

    pub fn coefficients(&self) -> (f64, f64) {
        (self.frequency, self.amplitude)
    }
}

/// Fixed-storage assembly delegates all scalar arithmetic to NoiseOctaves.
/// No random route, octave recipe or normalization-factor recipe is selected.
#[derive(Debug, Clone)]
pub struct SuppliedNormalNoise {
    stack: NoiseOctaves,
}

impl SuppliedNormalNoise {
    /// Validate the factor, then capacity, then each record's double weight,
    /// float cast and second double frequency, in that order. Only a completely
    /// assembled stack is returned; caller records are never changed.
    pub fn from_octaves(
        normalization_factor: f64,
        octaves: &[NormalOctave],
    ) -> Result<Self, NormalNoiseError> {
        if !normalization_factor.is_finite() {
            return Err(NormalNoiseError::InvalidNormalizationFactor);
        }
        if octaves.len() > MAX_NORMAL_OCTAVES {
            return Err(NormalNoiseError::OctaveLimit);
        }
        let mut stack = NoiseOctaves::from_layers(&[]).map_err(NormalNoiseError::Stack)?;
        for (index, octave) in octaves.iter().enumerate() {
            let weight_product = normalization_factor * octave.amplitude;
            if !weight_product.is_finite() {
                return Err(NormalNoiseError::NonFiniteWeightProduct { octave: index });
            }
            let weight = weight_product as f32;
            if !weight.is_finite() {
                return Err(NormalNoiseError::NonFiniteWeightCast { octave: index });
            }
            let second_frequency = octave.frequency * SECOND_INPUT_FACTOR;
            if !second_frequency.is_finite() {
                return Err(NormalNoiseError::NonFiniteSecondFrequency { octave: index });
            }
            let pair = [
                PerlinLayer::new(octave.first, octave.frequency, weight)
                    .map_err(NormalNoiseError::Stack)?,
                PerlinLayer::new(octave.second, second_frequency, weight)
                    .map_err(NormalNoiseError::Stack)?,
            ];
            let pair = NoiseOctaves::from_layers(&pair).map_err(NormalNoiseError::Stack)?;
            // Unity rescaling preserves each finite stored coefficient's bits.
            // Reuse the unchanged predecessor's ordered, fixed-storage append.
            stack
                .append_scaled(&pair, 1.0, 1.0)
                .map_err(NormalNoiseError::Stack)?;
        }
        Ok(Self { stack })
    }

    pub fn octave_count(&self) -> usize {
        self.stack.layer_count() / 2
    }

    pub fn layer_count(&self) -> usize {
        self.stack.layer_count()
    }

    pub fn layer_coefficients(&self, index: usize) -> Option<(f64, f32)> {
        self.stack.layer_coefficients(index)
    }

    /// Keep the predecessor's original-coordinate admission and flat errors.
    pub fn sample(&self, point: [f64; 3]) -> Result<f32, NormalNoiseError> {
        self.stack.sample(point).map_err(NormalNoiseError::Stack)
    }

    /// Keep the predecessor's planar dispatch and both Perlin wrapping stages.
    pub fn sample_xz(&self, x: f64, z: f64) -> Result<f32, NormalNoiseError> {
        self.stack.sample_xz(x, z).map_err(NormalNoiseError::Stack)
    }
}

impl SuppliedNormalNoise {
    /// Fixed normal main corner frame for a plain noise leaf. Supplied state
    /// and explicit scales carry no seed, terrain phase or Java-output proof.
    pub fn sample_normal_corners(
        &self,
        position: ironleaf_model::ChunkPos,
        xz_scale: f64,
        y_scale: f64,
        limits: crate::normal_corner_volume::NormalCornerLimits,
    ) -> Result<
        crate::normal_corner_volume::NormalNoiseLattice,
        crate::normal_corner_volume::NormalCornerError,
    > {
        self.stack.sample_normal_fixed(
            crate::normal_corner_volume::CornerFrame::main(position)?,
            xz_scale,
            y_scale,
            1.0_f32,
            limits,
        )
    }

    /// Raw ShiftB input plane: [worldZ,worldX,0], fixed .25/.25 and amplitude4
    /// applied to each layer before accumulation. No broadcast or phase cast.
    pub fn sample_shift_b_input(
        &self,
        position: ironleaf_model::ChunkPos,
        limits: crate::normal_corner_volume::NormalCornerLimits,
    ) -> Result<
        crate::normal_corner_volume::NormalNoiseLattice,
        crate::normal_corner_volume::NormalCornerError,
    > {
        self.stack.sample_normal_fixed(
            crate::normal_corner_volume::CornerFrame::shift_b(position)?,
            0.25_f64,
            0.25_f64,
            4.0_f32,
            limits,
        )
    }
}

impl SuppliedNormalNoise {
    /// Plain supplied leaf on the closed compiler-selected Y0 plane.
    pub fn sample_planar_y0(
        &self,
        position: ironleaf_model::ChunkPos,
        xz_scale: f64,
        y_scale: f64,
        limits: crate::normal_corner_volume::NormalCornerLimits,
    ) -> Result<
        crate::normal_corner_volume::NormalNoiseLattice,
        crate::normal_corner_volume::NormalCornerError,
    > {
        self.stack.sample_normal_fixed(
            crate::normal_corner_volume::CornerFrame::planar_y0(position)?,
            xz_scale,
            y_scale,
            1.0_f32,
            limits,
        )
    }
}
