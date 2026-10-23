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

impl NoiseOctaves {
    pub(crate) fn sample_normal_fixed(
        &self,
        frame: crate::normal_corner_volume::CornerFrame,
        xz_scale: f64,
        y_scale: f64,
        source_amplitude: f32,
        limits: crate::normal_corner_volume::NormalCornerLimits,
    ) -> Result<
        crate::normal_corner_volume::NormalNoiseLattice,
        crate::normal_corner_volume::NormalCornerError,
    > {
        use crate::normal_corner_volume::{
            NormalCornerError as E, NormalCornerWork, NormalNoiseLattice,
        };
        if !xz_scale.is_finite() || !y_scale.is_finite() || !source_amplitude.is_finite() {
            return Err(E::InvalidScale);
        }
        let expected = frame.preflight(self.count, limits)?;
        let mut work = NormalCornerWork::default();
        // Fixed1280-byte coefficient payload, separate from output heap limits.
        // Preflight all layers without storing/copying their sampler states.
        let mut scaled_xz = [0.0_f64; MAX_NOISE_LAYERS];
        let mut scaled_y = [0.0_f64; MAX_NOISE_LAYERS];
        let mut weights = [0.0_f32; MAX_NOISE_LAYERS];
        let last = frame.last();
        for (index, slot) in self.layers[..self.count].iter().enumerate() {
            let layer = slot.as_ref().ok_or(E::MissingLayer { layer: index })?;
            scaled_xz[index] = xz_scale * layer.frequency;
            scaled_y[index] = y_scale * layer.frequency;
            weights[index] = source_amplitude * layer.amplitude;
            if !scaled_xz[index].is_finite() || !scaled_y[index].is_finite() {
                return Err(E::ScaledFrequency { layer: index });
            }
            if !weights[index].is_finite() {
                return Err(E::ScaledAmplitude { layer: index });
            }
            work.parameter_sets += 1;
            for (axis, last_coordinate) in last.into_iter().enumerate() {
                let scale = if axis == 1 {
                    scaled_y[index]
                } else {
                    scaled_xz[index]
                };
                for endpoint in [frame.origin[axis], last_coordinate] {
                    let coordinate = f64::from(endpoint) * scale;
                    let source = if !coordinate.is_finite() {
                        Some(NoiseError::NonFiniteCoordinate)
                    } else if coordinate.abs() > MAX_NOISE_COORDINATE {
                        Some(NoiseError::CoordinateLimit)
                    } else {
                        None
                    };
                    if let Some(source) = source {
                        return Err(E::LayerNoise {
                            layer: index,
                            source,
                        });
                    }
                    work.coordinate_admissions += 1;
                }
            }
        }
        let mut values = Vec::new();
        values
            .try_reserve_exact(frame.count())
            .map_err(|_| E::AllocationCapacity)?;
        values.resize(frame.count(), 0.0_f32);
        work.output_values = frame.count();
        for (layer_index, slot) in self.layers[..self.count].iter().enumerate() {
            let layer = slot
                .as_ref()
                .ok_or(E::MissingLayer { layer: layer_index })?;
            for z in 0..frame.sizes[2] {
                for x in 0..frame.sizes[0] {
                    for y in 0..frame.sizes[1] {
                        let block = frame.point(x, y, z);
                        let point = [
                            f64::from(block[0]) * scaled_xz[layer_index],
                            f64::from(block[1]) * scaled_y[layer_index],
                            f64::from(block[2]) * scaled_xz[layer_index],
                        ];
                        let index = frame.index(x, y, z);
                        // Never skip zero amplitude. The point path keeps the
                        // original three-coordinate admission and volume dot.
                        let sample =
                            layer
                                .noise
                                .sample_unsmeared_volume_point(point)
                                .map_err(|source| E::LayerNoise {
                                    layer: layer_index,
                                    source,
                                })?;
                        work.coordinate_admissions += 3;
                        work.layer_samples += 1;
                        if !sample.is_finite() {
                            return Err(E::NonFiniteSample {
                                layer: layer_index,
                                index,
                            });
                        }
                        let contribution = weights[layer_index] * sample;
                        if !contribution.is_finite() {
                            return Err(E::NonFiniteContribution {
                                layer: layer_index,
                                index,
                            });
                        }
                        let next = values[index] + contribution;
                        if !next.is_finite() {
                            return Err(E::NonFiniteAccumulation {
                                layer: layer_index,
                                index,
                            });
                        }
                        values[index] = next;
                        work.weighted_additions += 1;
                    }
                }
            }
        }
        NormalNoiseLattice::completed(frame, values, work, expected)
    }
}
