//! Original scalar gradient sampler under the finite Java26.3 facts documented
//! in ORIGINAL_PERLIN_NOISE.md. No seed, random stream or terrain graph is chosen.

/// Original admission bound, applied to inputs before any coordinate wrapping.
pub const MAX_NOISE_COORDINATE: f64 = 1_099_511_627_776.0;
const PERIOD: f64 = 33_554_432.0;
// The representable double immediately below 2^24.
const FAST_LIMIT: f64 = f64::from_bits(0x416f_ffff_ffff_ffff);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoiseError {
    DuplicatePermutationEntry,
    InvalidOffset,
    NegativeZeroOffset,
    NonFiniteCoordinate,
    CoordinateLimit,
}

/// Injected sampler state. Construction and sampling allocate no heap memory.
#[derive(Debug, Clone, Copy)]
pub struct PerlinNoise {
    permutation: [u8; 256],
    offsets: [f64; 3],
}

impl PerlinNoise {
    /// Copy the explicit numeric state without exposing mutable sampler storage.
    pub fn parts(&self) -> ([u8; 256], [f64; 3]) {
        (self.permutation, self.offsets)
    }

    /// Accept an explicit permutation bijection and offsets in [0, 256).
    /// Negative-zero offsets are rejected by original policy. No PRNG is used.
    pub fn from_parts(permutation: [u8; 256], offsets: [f64; 3]) -> Result<Self, NoiseError> {
        let mut visited = [false; 256];
        for entry in permutation {
            if visited[usize::from(entry)] {
                return Err(NoiseError::DuplicatePermutationEntry);
            }
            visited[usize::from(entry)] = true;
        }
        for offset in offsets {
            if !offset.is_finite() || !(0.0..256.0).contains(&offset) {
                return Err(NoiseError::InvalidOffset);
            }
            if offset == 0.0 && offset.is_sign_negative() {
                return Err(NoiseError::NegativeZeroOffset);
            }
        }
        Ok(Self {
            permutation,
            offsets,
        })
    }

    /// Normal, debug-disabled scalar 3D path. Fractions are cast separately to
    /// f32 after f64 wrapping, offset addition, floor and subtraction.
    pub fn sample(&self, point: [f64; 3]) -> Result<f32, NoiseError> {
        admit(point)?;
        let mut cell = [0_i32; 3];
        let mut fraction = [0.0_f32; 3];
        for axis in 0..3 {
            let shifted = normal_wrap(point[axis]) + self.offsets[axis];
            let floor = shifted.floor();
            // Admitted input wrapping and offsets keep floor well inside i32.
            cell[axis] = floor as i32;
            fraction[axis] = (shifted - floor) as f32;
        }

        // Index bits encode x, y, z respectively. Hash composition remains a
        // separate lookup at each axis; all eight displacements use f32.
        let mut corner_values = [0.0_f32; 8];
        for (corner, value) in corner_values.iter_mut().enumerate() {
            let mut displacement = fraction;
            let mut hash = 0_i32;
            for axis in 0..3 {
                let upper = ((corner >> axis) & 1) as i32;
                hash = i32::from(self.permute(hash + cell[axis] + upper));
                displacement[axis] -= upper as f32;
            }
            *value = gradient_dot(hash as u8, displacement);
        }

        let alpha = fraction.map(smooth);
        let mut planes = [0.0_f32; 2];
        for (z, plane) in planes.iter_mut().enumerate() {
            let start = z * 4;
            let near = blend(alpha[0], corner_values[start], corner_values[start + 1]);
            let far = blend(alpha[0], corner_values[start + 2], corner_values[start + 3]);
            *plane = blend(alpha[1], near, far);
        }
        Ok(blend(alpha[2], planes[0], planes[1]))
    }

    /// The reference 2D arguments map to X and Z. Both are wrapped before the
    /// 3D path wraps again. The injected Y offset remains active at input Y=0.
    pub fn sample_xz(&self, x: f64, z: f64) -> Result<f32, NoiseError> {
        admit([x, 0.0, z])?;
        self.sample([normal_wrap(x), 0.0, normal_wrap(z)])
    }

    fn permute(&self, coordinate: i32) -> u8 {
        self.permutation[(coordinate & 255) as usize]
    }
}

fn admit(point: [f64; 3]) -> Result<(), NoiseError> {
    for coordinate in point {
        if !coordinate.is_finite() {
            return Err(NoiseError::NonFiniteCoordinate);
        }
        if coordinate.abs() > MAX_NOISE_COORDINATE {
            return Err(NoiseError::CoordinateLimit);
        }
    }
    Ok(())
}

fn normal_wrap(value: f64) -> f64 {
    if (-FAST_LIMIT..FAST_LIMIT).contains(&value) {
        value
    } else {
        let cycles = (value / PERIOD + 0.5).floor();
        value - cycles * PERIOD
    }
}

fn gradient_dot(hash: u8, point: [f32; 3]) -> f32 {
    let index = hash & 15;
    let sign_a = if index & 1 == 0 { 1.0_f32 } else { -1.0 };
    let sign_b = if index & 2 == 0 { 1.0_f32 } else { -1.0 };
    let coefficient = match index {
        0..=3 => [sign_a, sign_b, 0.0],
        4..=7 => [sign_a, 0.0, sign_b],
        8..=11 => [0.0, sign_a, sign_b],
        12 => [1.0, 1.0, 0.0],
        13 => [0.0, -1.0, 1.0],
        14 => [-1.0, 1.0, 0.0],
        _ => [0.0, -1.0, -1.0],
    };
    // Include zero terms and preserve the prescribed x+y, then z grouping.
    let xy = coefficient[0] * point[0] + coefficient[1] * point[1];
    xy + coefficient[2] * point[2]
}

fn smooth(t: f32) -> f32 {
    let square = t * t;
    let cubic = square * t;
    let linear = t * 6.0 - 15.0;
    let factor = t * linear + 10.0;
    cubic * factor
}

fn blend(alpha: f32, first: f32, second: f32) -> f32 {
    let difference = second - first;
    let scaled = alpha * difference;
    first + scaled
}
