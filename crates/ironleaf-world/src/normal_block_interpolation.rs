//! Fixed 4x8 normal-profile block interpolation over SUPPLIED finite corners.
//! This does not qualify a native bulk producer, phase, seed or generator.
use core::mem::size_of;
use ironleaf_model::ChunkPos;

pub const NORMAL_CORNER_COUNT: usize = 5 * 49 * 5;
pub const NORMAL_BLOCK_COUNT: usize = 16 * 384 * 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterpolationError {
    CornerCount,
    CoordinateOverflow,
    InvalidYRange,
    StorageLimit,
    SampleLimit,
    HorizontalLerpLimit,
    YSegmentLimit,
    YAdditionLimit,
    AllocationCapacity,
    NonFiniteInput { index: usize },
    NonFiniteOutput { index: usize },
    WorkAccounting,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InterpolationLimits {
    pub maximum_output_samples: usize,
    pub maximum_horizontal_lerps: usize,
    pub maximum_y_segments: usize,
    pub maximum_y_additions: usize,
    /// Owned input/output f32 payload; excludes caller buffer, allocator/stack.
    pub maximum_live_payload_bytes: usize,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InterpolationWork {
    pub output_samples: usize,
    pub horizontal_lerps: usize,
    pub y_segments: usize,
    pub y_additions: usize,
}
#[derive(Debug)]
pub struct SuppliedNormal4x8Corners {
    position: ChunkPos,
    origin: [i32; 2],
    values: Vec<f32>,
}
impl SuppliedNormal4x8Corners {
    /// Owns exactly 5x49x5 values in y+(x+z*5)*49 order. Only geometry and
    /// finiteness are certified; supplied values carry no native provenance.
    pub fn new(
        position: ChunkPos,
        values: &[f32],
        maximum_input_bytes: usize,
    ) -> Result<Self, InterpolationError> {
        if values.len() != NORMAL_CORNER_COUNT {
            return Err(InterpolationError::CornerCount);
        }
        let mut origin = [0; 2];
        for (i, chunk) in [position.x, position.z].into_iter().enumerate() {
            let start = i64::from(chunk) * 16;
            origin[i] = i32::try_from(start).map_err(|_| InterpolationError::CoordinateOverflow)?;
            // DensityVolume max=min+size*step-1, not the last sample at +16.
            i32::try_from(start + 19).map_err(|_| InterpolationError::CoordinateOverflow)?;
        }
        if NORMAL_CORNER_COUNT * size_of::<f32>() > maximum_input_bytes {
            return Err(InterpolationError::StorageLimit);
        }
        for (index, value) in values.iter().enumerate() {
            if !value.is_finite() {
                return Err(InterpolationError::NonFiniteInput { index });
            }
        }
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(NORMAL_CORNER_COUNT)
            .map_err(|_| InterpolationError::AllocationCapacity)?;
        owned.extend_from_slice(values);
        Ok(Self {
            position,
            origin,
            values: owned,
        })
    }
    pub fn position(&self) -> ChunkPos {
        self.position
    }
    pub fn values(&self) -> &[f32] {
        &self.values
    }
    pub fn inclusive_max(&self) -> [i32; 3] {
        [self.origin[0] + 19, 327, self.origin[1] + 19]
    }
    pub fn corner_coordinate(&self, x: u8, y: u8, z: u8) -> Option<[i32; 3]> {
        if x >= 5 || y >= 49 || z >= 5 {
            return None;
        }
        Some([
            self.origin[0] + i32::from(x) * 4,
            -64 + i32::from(y) * 8,
            self.origin[1] + i32::from(z) * 4,
        ])
    }
    fn corner(&self, x: usize, y: usize, z: usize) -> f32 {
        self.values[y + (x + z * 5) * 49]
    }

    /// Full 16x16 X/Z only, with a nonempty Y crop within [-64,320).
    /// A crop initializes its first Y value by multiplication, not by replaying
    /// earlier additions; it need not equal a slice of a full-volume result.
    pub fn interpolate(
        &self,
        minimum_y: i32,
        maximum_y: i32,
        limits: InterpolationLimits,
    ) -> Result<NormalInterpolatedBlockVolume, InterpolationError> {
        if minimum_y < -64 || maximum_y > 320 || minimum_y >= maximum_y {
            return Err(InterpolationError::InvalidYRange);
        }
        let height = (maximum_y - minimum_y) as usize;
        let first_y = minimum_y.div_euclid(8);
        let last_y = (maximum_y - 1).div_euclid(8);
        let y_cells = (last_y - first_y + 1) as usize;
        // Checked finite geometry fixes all factors; these maxima do not depend
        // on caller-provided sizes/strides or a general volume framework.
        let samples = height
            .checked_mul(256)
            .ok_or(InterpolationError::SampleLimit)?;
        let horizontal = y_cells
            .checked_mul(16 * 48)
            .ok_or(InterpolationError::HorizontalLerpLimit)?;
        let segments = y_cells
            .checked_mul(256)
            .ok_or(InterpolationError::YSegmentLimit)?;
        let expected = InterpolationWork {
            output_samples: samples,
            horizontal_lerps: horizontal,
            y_segments: segments,
            y_additions: samples,
        };
        if samples > limits.maximum_output_samples {
            return Err(InterpolationError::SampleLimit);
        }
        if horizontal > limits.maximum_horizontal_lerps {
            return Err(InterpolationError::HorizontalLerpLimit);
        }
        if segments > limits.maximum_y_segments {
            return Err(InterpolationError::YSegmentLimit);
        }
        if samples > limits.maximum_y_additions {
            return Err(InterpolationError::YAdditionLimit);
        }
        let live = self
            .values
            .len()
            .checked_add(samples)
            .and_then(|n| n.checked_mul(size_of::<f32>()))
            .ok_or(InterpolationError::StorageLimit)?;
        if live > limits.maximum_live_payload_bytes {
            return Err(InterpolationError::StorageLimit);
        }
        let mut values = Vec::new();
        values
            .try_reserve_exact(samples)
            .map_err(|_| InterpolationError::AllocationCapacity)?;
        values.resize(samples, 0.0_f32);
        let first_x = self.origin[0].div_euclid(4);
        let first_z = self.origin[1].div_euclid(4);
        let mut work = InterpolationWork::default();
        for cell_z in first_z..first_z + 4 {
            for cell_x in first_x..first_x + 4 {
                for cell_y in first_y..=last_y {
                    let ix = (cell_x - first_x) as usize;
                    let iz = (cell_z - first_z) as usize;
                    let iy = (cell_y + 8) as usize;
                    let base_y = cell_y * 8;
                    let y_start = minimum_y.max(base_y);
                    let y_end = maximum_y.min(base_y + 8);
                    let y0 = (y_start - base_y) as f32;
                    for z in 0..4 {
                        let alpha_z = z as f32 * 0.25_f32;
                        let a = lerp(
                            alpha_z,
                            self.corner(ix, iy, iz),
                            self.corner(ix, iy, iz + 1),
                        );
                        let b = lerp(
                            alpha_z,
                            self.corner(ix + 1, iy, iz),
                            self.corner(ix + 1, iy, iz + 1),
                        );
                        let c = lerp(
                            alpha_z,
                            self.corner(ix, iy + 1, iz),
                            self.corner(ix, iy + 1, iz + 1),
                        );
                        let d = lerp(
                            alpha_z,
                            self.corner(ix + 1, iy + 1, iz),
                            self.corner(ix + 1, iy + 1, iz + 1),
                        );
                        work.horizontal_lerps += 4;
                        for x in 0..4 {
                            let alpha_x = x as f32 * 0.25_f32;
                            let lower = lerp(alpha_x, a, b);
                            let upper = lerp(alpha_x, c, d);
                            work.horizontal_lerps += 2;
                            work.y_segments += 1;
                            let step = (upper - lower) * 0.125_f32;
                            let mut current = lower + step * y0;
                            let block_x = (cell_x * 4 + x - self.origin[0]) as usize;
                            let block_z = (cell_z * 4 + z - self.origin[1]) as usize;
                            let col_base = (block_x + block_z * 16) * height;
                            let y_off_start = (y_start - minimum_y) as usize;
                            let y_off_end = (y_end - minimum_y) as usize;
                            let out_slice =
                                &mut values[col_base + y_off_start..col_base + y_off_end];
                            for (dy, slot) in out_slice.iter_mut().enumerate() {
                                if !current.is_finite() {
                                    return Err(InterpolationError::NonFiniteOutput {
                                        index: col_base + y_off_start + dy,
                                    });
                                }
                                *slot = current;
                                // Source adds after each write, including the
                                // last unused value. Do not reject that unused
                                // overflow when every published value is finite.
                                current += step;
                            }
                            work.output_samples += out_slice.len();
                            work.y_additions += out_slice.len();
                        }
                    }
                }
            }
        }
        if work != expected {
            return Err(InterpolationError::WorkAccounting);
        }
        Ok(NormalInterpolatedBlockVolume {
            position: self.position,
            minimum_y,
            maximum_y,
            values,
            work,
        })
    }
}
fn lerp(alpha: f32, first: f32, second: f32) -> f32 {
    first + alpha * (second - first)
}

#[derive(Debug)]
pub struct NormalInterpolatedBlockVolume {
    position: ChunkPos,
    minimum_y: i32,
    maximum_y: i32,
    values: Vec<f32>,
    work: InterpolationWork,
}
impl NormalInterpolatedBlockVolume {
    pub fn position(&self) -> ChunkPos {
        self.position
    }
    pub fn minimum_y(&self) -> i32 {
        self.minimum_y
    }
    pub fn maximum_y(&self) -> i32 {
        self.maximum_y
    }
    pub fn values(&self) -> &[f32] {
        &self.values
    }
    pub fn work(&self) -> InterpolationWork {
        self.work
    }
    pub fn value(&self, x: u8, y: i32, z: u8) -> Option<f32> {
        if x >= 16 || z >= 16 || y < self.minimum_y || y >= self.maximum_y {
            return None;
        }
        Some(
            self.values[(y - self.minimum_y) as usize
                + (usize::from(x) + usize::from(z) * 16)
                    * (self.maximum_y - self.minimum_y) as usize],
        )
    }
}
