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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmearError {
    InvalidScale,
    FudgeFloorLimit,
    Input(NoiseError),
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
}

/// Precomputed column-invariant X/Z wrapping, cell, fraction, smoothstep, and
/// X permutation entries for reusing one `PerlinNoise` across multiple Y levels.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PreparedPerlinXz {
    px0: i32,
    px1: i32,
    cell_z: i32,
    fx: f32,
    fz: f32,
    ax: f32,
    az: f32,
}

impl PreparedPerlinXz {
    #[inline]
    pub(crate) fn with_z(self, z: &Self) -> Self {
        Self {
            cell_z: z.cell_z,
            fz: z.fz,
            az: z.az,
            ..self
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct PreparedPerlinY {
    cell: i32,
    fraction: f32,
    fade: f32,
}

// Common low octaves sample the same cell for many consecutive Y
// levels. Partition a whole grid once, keeping the two vertical inputs
// contiguous so the compiler can process independent lanes together.
struct VerticalRuns {
    ends: [u8; 13],
    cells: [i32; 13],
    count: usize,
    fraction: [f32; 49],
    fade: [f32; 49],
}

impl VerticalRuns {
    fn new(levels: &[Option<PreparedPerlinY>]) -> Option<Self> {
        if !(6..=49).contains(&levels.len()) {
            return None;
        }
        let mut runs = Self {
            ends: [0; 13],
            cells: [0; 13],
            count: 0,
            fraction: [0.0; 49],
            fade: [0.0; 49],
        };
        for (i, &sample) in levels.iter().enumerate() {
            let y = sample?;
            if runs.count == 0 || y.cell != runs.cells[runs.count - 1] {
                if runs.count >= levels.len().div_ceil(4) {
                    return None;
                }
                runs.cells[runs.count] = y.cell;
                runs.count += 1;
            }
            runs.ends[runs.count - 1] = (i + 1) as u8;
            runs.fraction[i] = y.fraction;
            runs.fade[i] = y.fade;
        }
        Some(runs)
    }
}

struct VerticalCell {
    horizontal: [f32; 8],
    vertical: [f32; 8],
}

impl VerticalCell {
    #[inline]
    fn value(&self, xz: &PreparedPerlinXz, fraction: f32, fade: f32) -> f32 {
        let corners = std::array::from_fn(|j| {
            let dy = fraction - ((j >> 1) & 1) as f32;
            self.horizontal[j] + self.vertical[j] * dy
        });
        interpolate_cell(xz, fade, corners)
    }
}

impl PerlinNoise {
    /// Precompute all X/Z invariants for a vertical `(x, z)` column.
    pub(crate) fn prepare_xz(&self, x: f64, z: f64) -> Result<PreparedPerlinXz, NoiseError> {
        admit([x, 0.0, z])?;
        let shifted_x = normal_wrap(x) + self.offsets[0];
        let floor_x = shifted_x.floor();
        let cell_x = floor_x as i32;
        let fx = (shifted_x - floor_x) as f32;

        let shifted_z = normal_wrap(z) + self.offsets[2];
        let floor_z = shifted_z.floor();
        let cell_z = floor_z as i32;
        let fz = (shifted_z - floor_z) as f32;

        Ok(PreparedPerlinXz {
            px0: i32::from(self.permute(cell_x)),
            px1: i32::from(self.permute(cell_x.wrapping_add(1))),
            cell_z,
            fx,
            fz,
            ax: smooth(fx),
            az: smooth(fz),
        })
    }

    /// Evaluate a smeared sample reusing precomputed X/Z column state.
    pub(crate) fn smeared_with_xz(
        &self,
        xz: &PreparedPerlinXz,
        y: f64,
        scale: f64,
    ) -> Result<f32, SmearError> {
        self.smeared_column_point(xz, y, scale, false)
    }

    #[inline]
    pub(crate) fn smeared_column_point(
        &self,
        xz: &PreparedPerlinXz,
        y: f64,
        scale: f64,
        volume: bool,
    ) -> Result<f32, SmearError> {
        let y = self.prepare_smeared_y(y, scale)?;
        Ok(self.sample_cell_prepared(xz, y.cell, y.fraction, y.fade, volume))
    }

    pub(crate) fn prepare_smeared_y(
        &self,
        y: f64,
        scale: f64,
    ) -> Result<PreparedPerlinY, SmearError> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err(SmearError::InvalidScale);
        }
        if !y.is_finite() {
            return Err(SmearError::Input(NoiseError::NonFiniteCoordinate));
        }
        if y.abs() > MAX_NOISE_COORDINATE {
            return Err(SmearError::Input(NoiseError::CoordinateLimit));
        }
        let shifted_y = normal_wrap(y) + self.offsets[1];
        let floor_y = shifted_y.floor();
        let cell_y = floor_y as i32;
        let rel_y = shifted_y - floor_y;
        let limit = if y >= 0.0 && y < rel_y { y } else { rel_y };
        let floor = (limit / scale + 1.0000000116860974e-7_f64).floor();
        if !floor.is_finite() || floor < f64::from(i32::MIN) || floor > f64::from(i32::MAX) {
            return Err(SmearError::FudgeFloorLimit);
        }
        let fudge = f64::from(floor as i32) * scale;
        let fy = (rel_y - fudge) as f32;
        Ok(PreparedPerlinY {
            cell: cell_y,
            fraction: fy,
            fade: smooth(rel_y as f32),
        })
    }

    #[inline]
    pub(crate) fn volume_point_with_xz(
        &self,
        xz: &PreparedPerlinXz,
        y: f64,
    ) -> Result<f32, NoiseError> {
        Ok(self.volume_prepared(xz, self.prepare_y(y)?))
    }

    #[inline]
    pub(crate) fn volume_prepared(&self, xz: &PreparedPerlinXz, y: PreparedPerlinY) -> f32 {
        self.sample_cell_prepared(xz, y.cell, y.fraction, y.fade, true)
    }

    #[inline]
    pub(crate) fn prepare_y(&self, y: f64) -> Result<PreparedPerlinY, NoiseError> {
        admit([0.0, y, 0.0])?;
        let shifted = normal_wrap(y) + self.offsets[1];
        let floor = shifted.floor();
        let fy = (shifted - floor) as f32;
        Ok(PreparedPerlinY {
            cell: floor as i32,
            fraction: fy,
            fade: smooth(fy),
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

        Ok(self.sample_cell(cell, fraction, fraction[1], false))
    }

    fn sample_cell(
        &self,
        cell: [i32; 3],
        fraction: [f32; 3],
        original_y: f32,
        volume: bool,
    ) -> f32 {
        let xz = PreparedPerlinXz {
            px0: i32::from(self.permute(cell[0])),
            px1: i32::from(self.permute(cell[0].wrapping_add(1))),
            cell_z: cell[2],
            fx: fraction[0],
            fz: fraction[2],
            ax: smooth(fraction[0]),
            az: smooth(fraction[2]),
        };
        self.sample_cell_prepared(&xz, cell[1], fraction[1], smooth(original_y), volume)
    }

    #[inline]
    fn sample_cell_prepared(
        &self,
        xz: &PreparedPerlinXz,
        cell_y: i32,
        fy: f32,
        ay: f32,
        volume: bool,
    ) -> f32 {
        let hashes = self.corner_gradients(xz, cell_y);
        Self::from_gradients(xz, hashes, fy, ay, volume)
    }

    #[inline]
    fn from_gradients(
        xz: &PreparedPerlinXz,
        hashes: [u32; 8],
        fy: f32,
        ay: f32,
        volume: bool,
    ) -> f32 {
        let fx0 = xz.fx;
        let fx1 = fx0 - 1.0_f32;
        let fy0 = fy;
        let fy1 = fy0 - 1.0_f32;
        let fz0 = xz.fz;
        let fz1 = fz0 - 1.0_f32;

        let dx = [fx0, fx1, fx0, fx1, fx0, fx1, fx0, fx1];
        let dy = [fy0, fy0, fy1, fy1, fy0, fy0, fy1, fy1];
        let dz = [fz0, fz0, fz0, fz0, fz1, fz1, fz1, fz1];

        let mut corner_values = [0.0_f32; 8];
        if volume {
            for i in 0..8 {
                let g = gradient(hashes[i]);
                let xz_dot = g[0] * dx[i] + g[2] * dz[i];
                corner_values[i] = xz_dot + g[1] * dy[i];
            }
        } else {
            for i in 0..8 {
                let g = gradient(hashes[i]);
                let xy_dot = g[0] * dx[i] + g[1] * dy[i];
                corner_values[i] = xy_dot + g[2] * dz[i];
            }
        }

        interpolate_cell(xz, ay, corner_values)
    }

    #[inline]
    fn z_indices(&self, xz: &PreparedPerlinXz, cell_y: i32) -> [i32; 4] {
        let py00 = i32::from(self.permute(xz.px0 + cell_y));
        let py10 = i32::from(self.permute(xz.px1 + cell_y));
        let cy1 = cell_y.wrapping_add(1);
        let py01 = i32::from(self.permute(xz.px0 + cy1));
        let py11 = i32::from(self.permute(xz.px1 + cy1));

        [py00, py10, py01, py11].map(|py| py + xz.cell_z)
    }

    #[inline]
    fn corner_gradients(&self, xz: &PreparedPerlinXz, cell_y: i32) -> [u32; 8] {
        // Keep one shared 64-byte table. Native cave owners embed many
        // samplers, so a separate gradient table per permutation would
        // exceed their fixed memory budget. Wrap both Z corners normally.
        let [a, b, c, d] = self.z_indices(xz, cell_y);
        [a, b, c, d, a + 1, b + 1, c + 1, d + 1]
            .map(|z| GRAD_BITS[usize::from(self.permute(z) & 15)])
    }

    // Expand only on the stack of a dense grid call. One shared
    // boundary element permits contiguous Z pairs through index 255
    // without adding a table to any persistent Perlin sampler.
    fn grid_gradients(&self) -> [u32; 257] {
        let mut gradients = [0; 257];
        for (dst, &byte) in gradients.iter_mut().zip(&self.permutation) {
            *dst = GRAD_BITS[usize::from(byte & 15)];
        }
        gradients[256] = gradients[0];
        gradients
    }

    #[inline]
    fn grid_point(&self, xz: &PreparedPerlinXz, y: PreparedPerlinY, table: &[u32; 257]) -> f32 {
        let [a, b, c, d] = self.z_indices(xz, y.cell).map(|i| (i & 255) as usize);
        let hashes = [
            table[a],
            table[b],
            table[c],
            table[d],
            table[a + 1],
            table[b + 1],
            table[c + 1],
            table[d + 1],
        ];
        Self::from_gradients(xz, hashes, y.fraction, y.fade, true)
    }

    #[inline]
    fn vertical_cell(&self, xz: &PreparedPerlinXz, y: i32) -> VerticalCell {
        let hashes = self.corner_gradients(xz, y);
        let mut horizontal = [0.0; 8];
        let mut vertical = [0.0; 8];
        for (j, hash) in hashes.into_iter().enumerate() {
            let g = gradient(hash);
            let dx = xz.fx - (j & 1) as f32;
            let dz = xz.fz - (j >> 2) as f32;
            horizontal[j] = g[0] * dx + g[2] * dz;
            vertical[j] = g[1];
        }
        VerticalCell {
            horizontal,
            vertical,
        }
    }

    fn add_runs(
        &self,
        xz: &PreparedPerlinXz,
        runs: &VerticalRuns,
        amplitude: f32,
        dst: &mut [f32],
        skip: Option<(&[f32], f32)>,
    ) {
        let mut start = 0;
        for i in 0..runs.count {
            let end = usize::from(runs.ends[i]);
            let range = start..end;
            start = end;
            let mask = skip.map(|(m, v)| (&m[range.clone()], v));
            if mask.is_some_and(|(m, v)| m.iter().all(|&s| s == v)) {
                continue;
            }
            let cell = self.vertical_cell(xz, runs.cells[i]);
            let dst = &mut dst[range.clone()];
            let fraction = &runs.fraction[range.clone()];
            let fade = &runs.fade[range];
            if let Some((mask, val)) = mask {
                for j in 0..dst.len() {
                    let value = dst[j] + amplitude * cell.value(xz, fraction[j], fade[j]);
                    if mask[j] != val {
                        dst[j] = value;
                    }
                }
            } else {
                for j in 0..dst.len() {
                    dst[j] += amplitude * cell.value(xz, fraction[j], fade[j]);
                }
            }
        }
    }

    // Low-frequency octaves can stay inside one cell for dozens of
    // samples. Horizontal dot products precede the Y term in the volume
    // kernel. Reuse exactly those products, with no reassociation.
    pub(crate) fn add_column(
        &self,
        xz: &PreparedPerlinXz,
        levels: &[Option<PreparedPerlinY>],
        amplitude: f32,
        dst: &mut [f32],
        skip: Option<(&[f32], f32)>,
    ) {
        let mut cell = None;
        for (i, (slot, &level)) in dst.iter_mut().zip(levels).enumerate() {
            let Some(y) = level else { continue };
            if skip.is_some_and(|(mask, val)| mask[i] == val) {
                continue;
            }
            let (key, dots) = cell.get_or_insert_with(|| (y.cell, self.vertical_cell(xz, y.cell)));
            if *key != y.cell {
                *key = y.cell;
                *dots = self.vertical_cell(xz, y.cell);
            }
            *slot += amplitude * dots.value(xz, y.fraction, y.fade);
        }
    }

    // Each X/Z pair is separable. Build at most five axis transforms
    // for a 5x5 lattice and combine the two halves in registers.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_terrain_grid(
        &self,
        shape: [usize; 2],
        horizontal: impl Fn(usize, usize) -> [f64; 2],
        levels: &[Option<PreparedPerlinY>],
        amplitude: f32,
        low_frequency: bool,
        dst: &mut [f32],
        skip: Option<(&[f32], f32)>,
    ) {
        let [width, depth] = shape;
        debug_assert!((1..=5).contains(&width) && (1..=5).contains(&depth));
        let axes: [_; 5] = std::array::from_fn(|i| {
            let [x, z] = horizontal(i.min(width - 1), i.min(depth - 1));
            self.prepare_xz(x, z).ok()
        });
        let height = levels.len();
        let table = (!low_frequency && width * depth * height >= 96).then(|| self.grid_gradients());
        let runs = if low_frequency {
            VerticalRuns::new(levels)
        } else {
            None
        };
        for (iz, &zs) in axes[..depth].iter().enumerate() {
            for (ix, &xs) in axes[..width].iter().enumerate() {
                let base = (iz * width + ix) * height;
                let skip = skip.map(|(mask, v)| (&mask[base..base + height], v));
                let xz = match (xs, zs) {
                    (Some(x), Some(z)) => x.with_z(&z),
                    _ => {
                        let [x, z] = horizontal(ix, iz);
                        let Ok(pair) = self.prepare_xz(x, z) else {
                            continue;
                        };
                        pair
                    }
                };
                let column = &mut dst[base..base + height];
                if let Some(runs) = &runs {
                    self.add_runs(&xz, runs, amplitude, column, skip);
                    continue;
                }
                if low_frequency {
                    self.add_column(&xz, levels, amplitude, column, skip);
                    continue;
                }
                for (i, (slot, &level)) in column.iter_mut().zip(levels).enumerate() {
                    if skip.is_some_and(|(mask, v)| mask[i] == v) {
                        continue;
                    }
                    if let Some(y) = level {
                        let value = match &table {
                            Some(t) => self.grid_point(&xz, y, t),
                            None => self.volume_prepared(&xz, y),
                        };
                        *slot += amplitude * value;
                    }
                }
            }
        }
    }

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    fn reference_grid(
        &self,
        shape: [usize; 2],
        horizontal: impl Fn(usize, usize) -> [f64; 2],
        levels: &[Option<PreparedPerlinY>],
        amplitude: f32,
        low_frequency: bool,
        dst: &mut [f32],
        skip: Option<(&[f32], f32)>,
    ) {
        let [width, depth] = shape;
        debug_assert!((1..=5).contains(&width) && (1..=5).contains(&depth));
        let axes: [_; 5] = std::array::from_fn(|i| {
            let [x, z] = horizontal(i.min(width - 1), i.min(depth - 1));
            self.prepare_xz(x, z).ok()
        });
        let height = levels.len();
        let runs = if low_frequency {
            VerticalRuns::new(levels)
        } else {
            None
        };
        for (iz, &zs) in axes[..depth].iter().enumerate() {
            for (ix, &xs) in axes[..width].iter().enumerate() {
                let base = (iz * width + ix) * height;
                let skip = skip.map(|(mask, v)| (&mask[base..base + height], v));
                let xz = match (xs, zs) {
                    (Some(x), Some(z)) => x.with_z(&z),
                    _ => {
                        let [x, z] = horizontal(ix, iz);
                        let Ok(pair) = self.prepare_xz(x, z) else {
                            continue;
                        };
                        pair
                    }
                };
                let column = &mut dst[base..base + height];
                if let Some(runs) = &runs {
                    self.add_runs(&xz, runs, amplitude, column, skip);
                    continue;
                }
                if low_frequency {
                    self.add_column(&xz, levels, amplitude, column, skip);
                    continue;
                }
                for (i, (slot, &level)) in column.iter_mut().zip(levels).enumerate() {
                    if skip.is_some_and(|(mask, v)| mask[i] == v) {
                        continue;
                    }
                    if let Some(y) = level {
                        *slot += amplitude * self.volume_prepared(&xz, y);
                    }
                }
            }
        }
    }

    // For an X/Z patch the two axis transforms are independent. All
    // points in one lattice cell also share their corner gradients. Keep
    // the scalar sample's (X + Y) + Z dot order, including at cell edges.
    pub(crate) fn add_surface_patch(
        &self,
        x: i32,
        z: i32,
        scale: f64,
        frequency: f64,
        amplitude: f32,
        output: &mut [f32; 256],
    ) -> Result<(), NoiseError> {
        let rows = output.as_chunks_mut::<16>().0;
        self.add_block_planes(
            [x, 0, z],
            scale,
            frequency,
            amplitude,
            rows.as_chunks_mut::<16>().0,
        )
    }

    /// Contiguous X rows in Z order, one square plane per Y level.
    pub(crate) fn add_block_planes<const SIDE: usize>(
        &self,
        [x, min_y, z]: [i32; 3],
        scale: f64,
        frequency: f64,
        amplitude: f32,
        planes: &mut [[[f32; SIDE]; SIDE]],
    ) -> Result<(), NoiseError> {
        // Apply the coordinate transform before the octave frequency.
        // Multiplying the constants first can change a lattice boundary.
        let sample = |p: i32, i: usize| (f64::from(p) + i as f64) * scale * frequency;
        let first = self.prepare_xz(sample(x, 0), sample(z, 0))?;
        let mut axes = [first; SIDE];
        for (i, slot) in axes.iter_mut().enumerate().skip(1) {
            *slot = self.prepare_xz(sample(x, i), sample(z, i))?;
        }
        for (iy, plane) in planes.iter_mut().enumerate() {
            let y = self.prepare_y((f64::from(min_y) + iy as f64) * frequency)?;
            for (row, &z_axis) in plane.iter_mut().zip(&axes) {
                let mut start = 0;
                for run in axes.chunk_by(|a, b| a.px0 == b.px0) {
                    let mut point = run[0].with_z(&z_axis);
                    let gradients = self.corner_gradients(&point, y.cell).map(gradient);
                    let dy: [f32; 8] = std::array::from_fn(|j| {
                        gradients[j][1] * (y.fraction - ((j >> 1) & 1) as f32)
                    });
                    let dz: [f32; 8] =
                        std::array::from_fn(|j| gradients[j][2] * (z_axis.fz - (j >> 2) as f32));
                    for (dst, axis) in row[start..].iter_mut().zip(run) {
                        point.ax = axis.ax;
                        let corners = std::array::from_fn(|j| {
                            let dx = axis.fx - (j & 1) as f32;
                            gradients[j][0] * dx + dy[j] + dz[j]
                        });
                        *dst += amplitude * interpolate_cell(&point, y.fade, corners);
                    }
                    start += run.len();
                }
            }
        }
        Ok(())
    }

    /// The reference 2D arguments map to X and Z. Both are wrapped before the
    /// 3D path wraps again. The injected Y offset remains active at input Y=0.
    pub fn sample_xz(&self, x: f64, z: f64) -> Result<f32, NoiseError> {
        admit([x, 0.0, z])?;
        self.sample([normal_wrap(x), 0.0, normal_wrap(z)])
    }

    /// Selected SmearedPerlin scalar path: gradient Y is fudged, fade Y is not.
    /// The admitted positive scale and finite floor domain cover the fixed
    /// normal-Overworld40-layer construction, not every foreign sampler mode.
    pub fn sample_smeared(&self, point: [f64; 3], scale: f64) -> Result<f32, SmearError> {
        self.smeared(point, scale, false)
    }

    /// One point of the selected volume kernel. It retains the source's XZ dot
    /// followed by Y term; this is intentionally distinct from the scalar dot.
    pub fn sample_smeared_volume(&self, point: [f64; 3], scale: f64) -> Result<f32, SmearError> {
        self.smeared(point, scale, true)
    }

    fn smeared(&self, point: [f64; 3], scale: f64, volume: bool) -> Result<f32, SmearError> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err(SmearError::InvalidScale);
        }
        admit(point).map_err(SmearError::Input)?;
        let mut cell = [0_i32; 3];
        let mut relative = [0.0_f64; 3];
        for axis in 0..3 {
            let shifted = normal_wrap(point[axis]) + self.offsets[axis];
            let floor = shifted.floor();
            cell[axis] = floor as i32;
            relative[axis] = shifted - floor;
        }
        let limit = if point[1] >= 0.0 && point[1] < relative[1] {
            point[1]
        } else {
            relative[1]
        };
        // Exact double promotion of the source1.0E-7F value, not1.0E-7D.
        let floor = (limit / scale + 1.0000000116860974e-7_f64).floor();
        if !floor.is_finite() || floor < f64::from(i32::MIN) || floor > f64::from(i32::MAX) {
            return Err(SmearError::FudgeFloorLimit);
        }
        let fudge = f64::from(floor as i32) * scale;
        let fraction = [
            relative[0] as f32,
            (relative[1] - fudge) as f32,
            relative[2] as f32,
        ];
        Ok(self.sample_cell(cell, fraction, relative[1] as f32, volume))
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

// Each gradient component is 0 or +/-1, so only its sign and
// exponent are significant. Fetch all three in one bounded lookup.
// Retain the scalar table as the single source of values.
const GRAD_BITS: [u32; 16] = {
    let mut result = [0; 16];
    let mut i = 0;
    while i < GRAD_TABLE.len() {
        let [x, y, z] = GRAD_TABLE[i];
        result[i] = (x.to_bits() >> 23) | ((y.to_bits() >> 23) << 9) | ((z.to_bits() >> 23) << 18);
        i += 1;
    }
    result
};

#[inline]
fn gradient(bits: u32) -> [f32; 3] {
    [
        f32::from_bits(bits << 23),
        f32::from_bits((bits >> 9) << 23),
        f32::from_bits((bits >> 18) << 23),
    ]
}

const GRAD_TABLE: [[f32; 3]; 16] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
    [1.0, 1.0, 0.0],
    [0.0, -1.0, 1.0],
    [-1.0, 1.0, 0.0],
    [0.0, -1.0, -1.0],
];

fn smooth(t: f32) -> f32 {
    let square = t * t;
    let cubic = square * t;
    let linear = t * 6.0 - 15.0;
    let factor = t * linear + 10.0;
    cubic * factor
}

#[inline]
fn interpolate_cell(xz: &PreparedPerlinXz, ay: f32, corner_values: [f32; 8]) -> f32 {
    let ax = xz.ax;
    let az = xz.az;
    let near0 = blend(ax, corner_values[0], corner_values[1]);
    let far0 = blend(ax, corner_values[2], corner_values[3]);
    let plane0 = blend(ay, near0, far0);
    let near1 = blend(ax, corner_values[4], corner_values[5]);
    let far1 = blend(ax, corner_values[6], corner_values[7]);
    let plane1 = blend(ay, near1, far1);
    blend(az, plane0, plane1)
}

fn blend(alpha: f32, first: f32, second: f32) -> f32 {
    let difference = second - first;
    let scaled = alpha * difference;
    first + scaled
}

impl PerlinNoise {
    /// One point of the unsmeared volume arithmetic, not the scalar dot path.
    /// Pure corner lookups can be recomputed without changing float grouping.
    pub(crate) fn sample_unsmeared_volume_point(&self, point: [f64; 3]) -> Result<f32, NoiseError> {
        admit(point)?;
        let mut cell = [0_i32; 3];
        let mut fraction = [0.0_f32; 3];
        for axis in 0..3 {
            let shifted = normal_wrap(point[axis]) + self.offsets[axis];
            let floor = shifted.floor();
            cell[axis] = floor as i32;
            fraction[axis] = (shifted - floor) as f32;
        }
        Ok(self.sample_cell(cell, fraction, fraction[1], true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_gradients_preserve_all_permutation_bytes() -> Result<(), NoiseError> {
        let permutation = std::array::from_fn(|i| (i as u8).wrapping_mul(53));
        let noise = PerlinNoise::from_parts(permutation, [0.0; 3])?;
        let p = |i: i32| i32::from(permutation[(i & 255) as usize]);
        for i in -128..128 {
            let point = noise.prepare_xz(f64::from(i), f64::from(5 * i))?;
            let actual = noise.corner_gradients(&point, -i).map(gradient);
            for (j, v) in actual.iter().enumerate() {
                let x = i + (j & 1) as i32;
                let y = -i + ((j >> 1) & 1) as i32;
                let z = 5 * i + (j >> 2) as i32;
                let hash = p(p(p(x) + y) + z);
                assert_eq!(
                    v.map(f32::to_bits),
                    GRAD_TABLE[(hash & 15) as usize].map(f32::to_bits)
                );
            }
        }
        assert_eq!(std::mem::size_of::<PerlinNoise>(), 256 + 3 * 8);
        let expanded = noise.grid_gradients();
        for i in 0..=256 {
            let bits = GRAD_BITS[usize::from(noise.permute(i) & 15)];
            assert_eq!(expanded[i as usize], bits);
            assert_eq!(
                gradient(bits).map(f32::to_bits),
                GRAD_TABLE[(p(i) & 15) as usize].map(f32::to_bits)
            );
        }
        Ok(())
    }

    #[test]
    #[ignore = "compare dense grid lookups with identical samples"]
    fn measure_gradient_grid() -> Result<(), NoiseError> {
        use std::hint::black_box;
        let permutation = std::array::from_fn(|i| (i as u8).wrapping_mul(53));
        let noise = PerlinNoise::from_parts(permutation, [29.0, 91.125, 4.5])?;
        let levels: [Option<PreparedPerlinY>; 25] =
            std::array::from_fn(|i| noise.prepare_y(-264.125 + i as f64 * 18.201).ok());
        let mask: [f32; 625] = std::array::from_fn(|i| f32::from((i % 7) as u16));
        let measure = |table: bool| {
            let timer = std::time::Instant::now();
            let mut dst = [-0.125; 625];
            for i in 0..16000 {
                let origin = f64::from(black_box(i) - 8000) * 19.321;
                let step =
                    |x: usize, z: usize| [origin + x as f64 * 21.17, origin + z as f64 * 21.17];
                let n = 3 + i as usize % 3;
                let s = [n, 4];
                let skip = (i % 2 == 0).then_some((&mask[..], 1.0));
                if table {
                    noise.add_terrain_grid(s, step, &levels, -2.0, false, &mut dst, skip);
                } else {
                    noise.reference_grid(s, step, &levels, -2.0, false, &mut dst, skip);
                }
            }
            eprintln!(
                "dense gradients expanded={table} elapsed={:?}",
                timer.elapsed()
            );
            black_box(dst.map(f32::to_bits))
        };
        let expected = measure(false);
        for table in [true, true, false, false, true] {
            assert!(measure(table) == expected);
        }
        Ok(())
    }

    #[test]
    fn mixed_axes_match_individual_volume_samples() -> Result<(), NoiseError> {
        let permutation = std::array::from_fn(|i| (i as u8).wrapping_mul(53));
        let noise = PerlinNoise::from_parts(permutation, [29.0, 91.125, 4.5])?;
        let levels: [Option<PreparedPerlinY>; 25] =
            std::array::from_fn(|i| noise.prepare_y(-2.0 + i as f64 * 0.201).ok());
        for width in 1..=5 {
            for depth in 1..=5 {
                let len = width * depth * levels.len();
                let mask: Vec<f32> = (0..len).map(|i| (i % 5) as f32).collect();
                let coords = |x: usize, z: usize| {
                    let a = if x == 2 { f64::INFINITY } else { 0.25 };
                    [-145.75 + x as f64 * a, 219.125 + z as f64 * 2.75]
                };
                for low in [false, true] {
                    let mut actual = vec![-0.125; len];
                    let mut expected = actual.clone();
                    noise.add_terrain_grid(
                        [width, depth],
                        coords,
                        &levels,
                        -2.0,
                        low,
                        &mut actual,
                        Some((&mask, 1.0)),
                    );
                    for (i, dst) in expected.iter_mut().enumerate() {
                        let col = i / levels.len();
                        let [x, z] = coords(col % width, col / width);
                        if mask[i] != 1.0
                            && let Ok(xz) = noise.prepare_xz(x, z)
                            && let Some(y) = levels[i % levels.len()]
                        {
                            *dst += -2.0 * noise.volume_prepared(&xz, y);
                        }
                    }
                    assert_eq!(actual, expected);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn surface_patches_preserve_scalar_dot_order() -> Result<(), NoiseError> {
        let permutation = std::array::from_fn(|i| (i as u8).wrapping_mul(37));
        let noise = PerlinNoise::from_parts(permutation, [83.25, 120.875, 173.0])?;
        for (x, z) in [(-29_999_920, 13), (-17, 0), (0, 0), (9216, 29_999_936)] {
            for scale in [1.0, 1.17, 1.28] {
                for f in [0.015625, 0.0625, 0.128, 0.93, 1.0, 256.0] {
                    let mut actual = [0.125; 256];
                    noise.add_surface_patch(x, z, scale, f, -0.75, &mut actual)?;
                    for (i, &value) in actual.iter().enumerate() {
                        let bx = f64::from(x + (i % 16) as i32) * scale;
                        let bz = f64::from(z + (i / 16) as i32) * scale;
                        let expected = 0.125 - 0.75 * noise.sample([bx * f, 0.0, bz * f])?;
                        assert_eq!(value.to_bits(), expected.to_bits(), "at {bx},{bz} f={f}");
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn geode_planes_preserve_scalar_dot_order() -> Result<(), NoiseError> {
        let permutation = std::array::from_fn(|i| (i as u8).wrapping_mul(147));
        let noise = PerlinNoise::from_parts(permutation, [0.0, 120.875, 195.75])?;
        let start = [-29_999_976, -16, 239];
        let mut planes = vec![[[0.0; 33]; 33]; 33];
        let layers = [(0.0625, -0.75), (0.0636, 1.125)];
        for (f, a) in layers {
            noise.add_block_planes(start, 1.0, f, a, &mut planes)?;
        }
        for (y, plane) in planes.iter().enumerate() {
            for (z, row) in plane.iter().enumerate() {
                for (x, &value) in row.iter().enumerate() {
                    let offsets = [x, y, z];
                    let mut expected = 0.0;
                    for (f, a) in layers {
                        let xyz =
                            std::array::from_fn(|i| f64::from(start[i] + offsets[i] as i32) * f);
                        expected += a * noise.sample(xyz)?;
                    }
                    assert_eq!(value.to_bits(), expected.to_bits());
                }
            }
        }
        Ok(())
    }

    #[test]
    fn grouped_vertical_samples_match_independent_points() -> Result<(), NoiseError> {
        let permutation = std::array::from_fn(|i| (i as u8).wrapping_mul(41));
        let noise = PerlinNoise::from_parts(permutation, [86.5, 244.8125, 0.75])?;
        let xz = noise.prepare_xz(790.0, -1234.5)?;
        let mask: [f32; 49] = std::array::from_fn(|i| (i / 6 % 2) as f32);
        for step in [-0.15625, -0.03125, 0.0, 0.025, 0.125] {
            let levels: [_; 49] = std::array::from_fn(|i| {
                let y = (i as f64 - 23.5) * step;
                if i % 3 == 0 {
                    noise.prepare_smeared_y(y, 0.125).ok()
                } else {
                    noise.prepare_y(y).ok()
                }
            });
            for n in 6..=49 {
                let Some(runs) = VerticalRuns::new(&levels[..n]) else {
                    assert!(n < 16);
                    continue;
                };
                for skip in [None, Some((&mask[..], 0.0)), Some((&mask[..], 1.0))] {
                    let mut expected = [0.25; 49];
                    let mut actual = expected;
                    noise.add_runs(&xz, &runs, 0.625, &mut actual[..n], skip);
                    for (i, &level) in levels[..n].iter().enumerate() {
                        if let Some(y) = level
                            && !skip.is_some_and(|(m, v)| m[i] == v)
                        {
                            expected[i] += 0.625 * noise.volume_prepared(&xz, y);
                        }
                    }
                    assert_eq!(expected.map(f32::to_bits), actual.map(f32::to_bits));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn vertical_cells_preserve_volume_bits() -> Result<(), NoiseError> {
        let permutation = std::array::from_fn(|i| (i as u8).wrapping_mul(37));
        let noise = PerlinNoise::from_parts(permutation, [83.25, 120.875, 173.0])?;
        let mask: [f32; 49] = std::array::from_fn(|i| (i % 3) as f32);
        for x in [-29_999_920.0, -16.5, 0.0, 193.125] {
            let xz = noise.prepare_xz(x, -1.75 * x)?;
            for step in [0.0001, -0.025, 0.27, 0.49, 1.0] {
                let levels: [Option<PreparedPerlinY>; 49] = std::array::from_fn(|i| {
                    let y = (i as f64 - 17.0) * step;
                    match i % 7 {
                        0 => None,
                        1..=3 => noise.prepare_smeared_y(y, 0.15625).ok(),
                        _ => noise.prepare_y(y).ok(),
                    }
                });
                for skip in [None, Some((&mask[..], 1.0))] {
                    let mut a = [-0.5_f32; 49];
                    let mut b = a;
                    noise.add_column(&xz, &levels, -0.875, &mut a, skip);
                    for (i, level) in levels.into_iter().enumerate() {
                        if let Some(y) = level
                            && !skip.is_some_and(|(m, v)| m[i] == v)
                        {
                            b[i] += -0.875 * noise.volume_prepared(&xz, y);
                        }
                    }
                    assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits));
                }
            }
        }
        Ok(())
    }
}
