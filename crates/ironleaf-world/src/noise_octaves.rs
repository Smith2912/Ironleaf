//! Original finite, explicit-state Perlin layer accumulation. See
//! ORIGINAL_NOISE_OCTAVES.md for the admitted scalar facts and original policies.

use crate::perlin_noise::{MAX_NOISE_COORDINATE, NoiseError, PerlinNoise};

/// Original storage cap; this is not a claim about a release's maximum octaves.
pub const MAX_NOISE_LAYERS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OctaveError {
    InvalidFrequency,
    InvalidAmplitude,
    LayerLimit,
    ScaledFrequency { source_layer: usize },
    ScaledAmplitude { source_layer: usize },
    Input(NoiseError),
    LayerNoise { layer: usize, error: NoiseError },
    NonFiniteContribution { layer: usize },
    NonFiniteAccumulation { layer: usize },
    MissingInternalLayer { layer: usize },
}

/// An independently supplied sampler and validated finite coefficients.
#[derive(Debug, Clone, Copy)]
pub struct PerlinLayer {
    noise: PerlinNoise,
    frequency: f64,
    amplitude: f32,
}

impl PerlinLayer {
    /// Frequency is checked before amplitude. Finite signed zeros are retained.
    pub fn new(noise: PerlinNoise, frequency: f64, amplitude: f32) -> Result<Self, OctaveError> {
        admit_coefficients(frequency, amplitude)?;
        Ok(Self {
            noise,
            frequency,
            amplitude,
        })
    }

    pub fn coefficients(&self) -> (f64, f32) {
        (self.frequency, self.amplitude)
    }
}

/// Fixed storage preserves supplied order, including explicit zero amplitudes.
/// There is no heap allocation in construction, append, inspection or sampling.
#[derive(Debug, Clone)]
pub struct NoiseOctaves {
    layers: [Option<PerlinLayer>; MAX_NOISE_LAYERS],
    count: usize,
}

impl NoiseOctaves {
    /// The cap is checked before any layer is copied. Empty stacks are valid.
    pub fn from_layers(layers: &[PerlinLayer]) -> Result<Self, OctaveError> {
        if layers.len() > MAX_NOISE_LAYERS {
            return Err(OctaveError::LayerLimit);
        }
        let mut stored = [None; MAX_NOISE_LAYERS];
        for (index, layer) in layers.iter().copied().enumerate() {
            stored[index] = Some(layer);
        }
        Ok(Self {
            layers: stored,
            count: layers.len(),
        })
    }

    pub fn layer_count(&self) -> usize {
        self.count
    }

    pub fn layer_coefficients(&self, index: usize) -> Option<(f64, f32)> {
        if index >= self.count {
            return None;
        }
        self.layers[index].as_ref().map(PerlinLayer::coefficients)
    }

    /// Argument frequency, then argument amplitude, then capacity are checked.
    /// Source layers are rescaled in order into private staging storage. No
    /// receiver field changes before every stored coefficient product passes.
    pub fn append_scaled(
        &mut self,
        source: &Self,
        frequency: f64,
        amplitude: f32,
    ) -> Result<(), OctaveError> {
        admit_coefficients(frequency, amplitude)?;
        let combined = self.count + source.count;
        if combined > MAX_NOISE_LAYERS {
            return Err(OctaveError::LayerLimit);
        }
        let mut staged = [None; MAX_NOISE_LAYERS];
        for (index, slot) in source.layers[..source.count].iter().enumerate() {
            let layer = slot.ok_or(OctaveError::MissingInternalLayer { layer: index })?;
            let new_frequency = layer.frequency * frequency;
            if !new_frequency.is_finite() {
                return Err(OctaveError::ScaledFrequency {
                    source_layer: index,
                });
            }
            let new_amplitude = layer.amplitude * amplitude;
            if !new_amplitude.is_finite() {
                return Err(OctaveError::ScaledAmplitude {
                    source_layer: index,
                });
            }
            staged[index] = Some(PerlinLayer {
                noise: layer.noise,
                frequency: new_frequency,
                amplitude: new_amplitude,
            });
        }
        for (index, layer) in staged[..source.count].iter().copied().enumerate() {
            self.layers[self.count + index] = layer;
        }
        self.count = combined;
        Ok(())
    }

    pub fn sample(&self, point: [f64; 3]) -> Result<f32, OctaveError> {
        admit_point(point)?;
        self.sample_layers(point, false)
    }

    /// Delegates to the admitted Perlin 2D path, including both wrapping stages.
    pub fn sample_xz(&self, x: f64, z: f64) -> Result<f32, OctaveError> {
        let point = [x, 0.0, z];
        admit_point(point)?;
        self.sample_layers(point, true)
    }

    fn sample_layers(&self, point: [f64; 3], planar: bool) -> Result<f32, OctaveError> {
        let mut total = 0.0_f32;
        for (index, slot) in self.layers[..self.count].iter().enumerate() {
            let layer = slot.ok_or(OctaveError::MissingInternalLayer { layer: index })?;
            let scaled = point.map(|coordinate| coordinate * layer.frequency);
            let sampled = if planar {
                layer.noise.sample_xz(scaled[0], scaled[2])
            } else {
                layer.noise.sample(scaled)
            }
            .map_err(|error| OctaveError::LayerNoise {
                layer: index,
                error,
            })?;
            // A zero amplitude never bypasses input validation or sampling.
            let contribution = layer.amplitude * sampled;
            if !contribution.is_finite() {
                return Err(OctaveError::NonFiniteContribution { layer: index });
            }
            let next = total + contribution;
            if !next.is_finite() {
                return Err(OctaveError::NonFiniteAccumulation { layer: index });
            }
            total = next;
        }
        Ok(total)
    }
}

fn admit_coefficients(frequency: f64, amplitude: f32) -> Result<(), OctaveError> {
    if !frequency.is_finite() {
        return Err(OctaveError::InvalidFrequency);
    }
    if !amplitude.is_finite() {
        return Err(OctaveError::InvalidAmplitude);
    }
    Ok(())
}

fn admit_point(point: [f64; 3]) -> Result<(), OctaveError> {
    for coordinate in point {
        if !coordinate.is_finite() {
            return Err(OctaveError::Input(NoiseError::NonFiniteCoordinate));
        }
        if coordinate.abs() > MAX_NOISE_COORDINATE {
            return Err(OctaveError::Input(NoiseError::CoordinateLimit));
        }
    }
    Ok(())
}
