//! Aligned Overworld terrain only. Keep the general volume evaluator
//! for other graphs, blending and callers requesting density.
use super::*;
use std::sync::Mutex;

const LEVELS: usize = 49;
const STRIP: usize = 5 * LEVELS;
const SLOTS: usize = 2 * 32 * 32;

struct Strip {
    key: (i32, i32, bool),
    levels: usize,
    values: [f32; STRIP],
}

// A router belongs to one seed. Each slot holds one row or column of
// coarse samples, about 2 MiB per field (10 MiB at full allocation).
// No locks during noise evaluation.
#[derive(Default)]
pub(crate) struct TerrainEdges {
    terrain: CornerCache,
    caves: [CornerCache; 4],
}

#[derive(Default)]
struct CornerCache(Mutex<Vec<Option<Strip>>>);

impl CornerCache {
    fn slot((x, z, row): (i32, i32, bool)) -> usize {
        2 * ((x & 31) + 32 * (z & 31)) as usize + usize::from(row)
    }

    fn corners(
        &self,
        volume: DensityVolume,
        levels: usize,
        values: &mut [f32],
        sample: impl FnOnce(DensityVolume, &mut [f32]),
    ) {
        let x = volume.min_x >> 4;
        let z = volume.min_z >> 4;
        let keys = [
            (x, z, false),
            (x + 1, z, false),
            (x, z, true),
            (x, z + 1, true),
        ];
        let column = |side: usize, i: usize| match side {
            0 => 5 * i,
            1 => 5 * i + 4,
            2 => i,
            _ => i + 20,
        };
        let mut hit = [false; 4];
        if let Ok(slots) = self.0.try_lock() {
            for (side, key) in keys.into_iter().enumerate() {
                if let Some(Some(edge)) = slots.get(Self::slot(key))
                    && edge.key == key
                    && edge.levels >= levels
                {
                    for (i, src) in edge.values.as_chunks::<LEVELS>().0.iter().enumerate() {
                        let start = column(side, i) * levels;
                        values[start..start + levels].copy_from_slice(&src[..levels]);
                    }
                    hit[side] = true;
                }
            }
        }

        let [west, east, north, south] = hit.map(usize::from);
        let grid = DensityVolume {
            min_x: volume.min_x + 4 * west as i32,
            min_y: -64,
            min_z: volume.min_z + 4 * north as i32,
            size_x: 5 - west - east,
            size_y: levels,
            size_z: 5 - north - south,
            step_x: 4,
            step_y: 8,
            step_z: 4,
        };
        let mut interior = [0.0; 25 * LEVELS];
        sample(grid, &mut interior[..grid.size()]);
        let width = grid.size_x * levels;
        for row in 0..grid.size_z {
            let start = ((row + north) * 5 + west) * levels;
            values[start..start + width].copy_from_slice(&interior[row * width..][..width]);
        }
        if let Ok(mut slots) = self.0.try_lock() {
            if slots.is_empty() {
                slots.resize_with(SLOTS, || None);
            }
            for (side, key) in keys.into_iter().enumerate() {
                if !hit[side] {
                    let mut data = [0.0; STRIP];
                    for (i, dest) in data.as_chunks_mut::<LEVELS>().0.iter_mut().enumerate() {
                        let start = column(side, i) * levels;
                        dest[..levels].copy_from_slice(&values[start..start + levels]);
                    }
                    slots[Self::slot(key)] = Some(Strip {
                        key,
                        levels,
                        values: data,
                    });
                }
            }
        }
    }
}

// Visit contiguous Y columns. Compute each horizontal plane once and
// preserve the original Z, X, then repeated Y additions bit for bit.
pub(super) fn interpolate(columns: &[f32], height: usize, out: &mut [f32]) {
    interpolate_prefix(columns, height, height, out);
}

fn interpolate_prefix(columns: &[f32], height: usize, stride: usize, out: &mut [f32]) {
    let levels = (height - 1).div_ceil(8) + 1;
    for (index, dest) in out.chunks_exact_mut(stride).enumerate() {
        let col = &mut dest[..height];
        let x = index % 16;
        let z = index / 16;
        let offset = (x / 4 + z / 4 * 5) * levels;
        let ax = (x % 4) as f32 * 0.25;
        let az = (z % 4) as f32 * 0.25;
        let corner = |i: usize| &columns[offset + i * levels..][..levels];
        let (a, b, c, d) = (corner(0), corner(1), corner(5), corner(6));
        let plane = |i: usize| mth_lerp(ax, mth_lerp(az, a[i], c[i]), mth_lerp(az, b[i], d[i]));
        let mut lower = plane(0);
        let (cells, tail) = col.as_chunks_mut::<8>();
        for (y, cell) in cells.iter_mut().enumerate() {
            let upper = plane(y + 1);
            let step = (upper - lower) * 0.125;
            let mut val = lower + step * 0.0;
            for slot in cell {
                *slot = val;
                val += step;
            }
            lower = upper;
        }
        // Material volumes can end mid-cell. A single sample on a
        // plane needs no upper neighbor in the original evaluator.
        if !tail.is_empty() {
            let upper = if tail.len() == 1 {
                lower
            } else {
                plane(levels - 1)
            };
            let step = (upper - lower) * 0.125;
            let mut val = lower + step * 0.0;
            for slot in tail {
                *slot = val;
                val += step;
            }
        }
    }
}

// The ground bound evaluates the horizontal shape and vertical gradient.
// For the exact same grid points, complete the cached sum with its other
// operand instead of rebuilding all the terrain splines.
struct Slopes {
    values: [f32; 25 * 40],
    cache_id: usize,
    blend: usize,
    levels: usize,
}

impl Slopes {
    fn prepare(
        &self,
        arena: &CompiledDensityArena,
        ctx: &mut SamplerContext<'_>,
        volume: DensityVolume,
        grid: DensityVolume,
    ) {
        if !ctx.enable_caches || grid.size_y > 40 {
            return;
        }
        let dx = ((grid.min_x - volume.min_x) / 4) as usize;
        let dz = ((grid.min_z - volume.min_z) / 4) as usize;
        if ctx.cache_cells.len() <= self.cache_id {
            ctx.cache_cells
                .resize_with(self.cache_id + 1, CacheCell::default);
        }
        let mut buf = std::mem::take(&mut ctx.cache_cells[self.cache_id].buffer);
        buf.resize(grid.size(), 0.0);
        arena.eval_volume(ctx, self.blend, grid, &mut buf);
        for (i, col) in buf.chunks_exact_mut(grid.size_y).enumerate() {
            let start = 40 * (dx + i % grid.size_x + 5 * (dz + i / grid.size_x));
            for (sample, &slope) in col.iter_mut().zip(&self.values[start..]) {
                *sample += slope;
            }
        }
        let cell = &mut ctx.cache_cells[self.cache_id];
        cell.volume = Some(grid);
        cell.buffer = buf;
    }
}

impl CompiledDensityArena {
    // Recognize the fixed 4x8x4 ore mask. Its two absolute-value inputs
    // are independent of each other and of the toggle. A future graph
    // that no longer has this shape uses ordinary surface compilation.
    pub(crate) fn ore_ridges(
        &self,
        toggle: CompiledDensityRef,
        mask: CompiledDensityRef,
    ) -> Option<[CompiledDensityRef; 2]> {
        let cached = |i: usize| match self.ops[i] {
            CompiledOp::PreparedCache { input, .. } => Some(input),
            _ => None,
        };
        let lattice = |i: usize| match self.ops[i] {
            CompiledOp::Interpolated {
                cell_size_xz: 4,
                cell_size_y: 8,
                input,
                ..
            } => Some(CompiledDensityRef(input as u32)),
            _ => None,
        };
        lattice(cached(toggle.0 as usize)?)?;
        let CompiledOp::RangeChoice {
            input,
            min_inc: -0.4,
            max_exc: 0.4,
            when_in,
            when_out,
        } = self.ops[cached(mask.0 as usize)?]
        else {
            return None;
        };
        if input != toggle.0 as usize || !matches!(self.ops[when_in], CompiledOp::Constant(-1.0)) {
            return None;
        }
        let CompiledOp::ConstSub { left: 0.08, right } = self.ops[when_out] else {
            return None;
        };
        let CompiledOp::Max { left, right, .. } = self.ops[right] else {
            return None;
        };
        let ridge = |i: usize| match self.ops[i] {
            CompiledOp::Unary {
                op: UnaryOp::Abs,
                input,
            } => lattice(input),
            _ => None,
        };
        Some([ridge(left)?, ridge(right)?])
    }

    // The fixed noodle-cave graph has four aligned scalar lattices.
    // Evaluate only the corners in the arena, then blend and select in
    // the destination column. A changed graph uses ordinary evaluation.
    fn cave_fields(&self, root: usize) -> Option<[usize; 4]> {
        let CompiledOp::RangeChoice {
            input,
            min_inc: -1_000_000.0,
            max_exc: 0.0,
            when_in,
            when_out,
        } = self.ops[root]
        else {
            return None;
        };
        if !matches!(self.ops[when_in], CompiledOp::Constant(64.0)) {
            return None;
        }
        let CompiledOp::Add { left, right } = self.ops[when_out] else {
            return None;
        };
        let thickness = left;
        let CompiledOp::ConstMul { left, right: 1.5 } = self.ops[right] else {
            return None;
        };
        let CompiledOp::Max { left, right, .. } = self.ops[left] else {
            return None;
        };
        let lattice = |i: usize| match self.ops[i] {
            CompiledOp::Interpolated {
                input,
                cell_size_xz: 4,
                cell_size_y: 8,
                ..
            } => Some(input),
            _ => None,
        };
        let ridge = |i: usize| match self.ops[i] {
            CompiledOp::Unary {
                op: UnaryOp::Abs,
                input,
            } => lattice(input),
            _ => None,
        };
        Some([
            lattice(input)?,
            lattice(thickness)?,
            ridge(left)?,
            ridge(right)?,
        ])
    }

    fn apply_caves(
        &self,
        ctx: &mut SamplerContext<'_>,
        fields: [usize; 4],
        edges: &TerrainEdges,
        volume: DensityVolume,
        out: &mut [f32],
    ) {
        let levels = volume.size_y / 8 + 1;
        let mut corners = [[0.0; 25 * LEVELS]; 4];
        for ((field, values), cache) in fields.into_iter().zip(&mut corners).zip(&edges.caves) {
            cache.corners(volume, levels, values, |grid, dest| {
                self.eval_volume(ctx, field, grid, dest);
            });
        }
        Self::merge_caves(&corners, levels, out);
    }

    fn merge_caves(corners: &[[f32; 25 * LEVELS]; 4], levels: usize, out: &mut [f32]) {
        for (index, col) in out.as_chunks_mut::<384>().0.iter_mut().enumerate() {
            let (x, z) = (index % 16, index / 16);
            let offset = (x / 4 + z / 4 * 5) * levels;
            let ax = (x % 4) as f32 * 0.25;
            let az = (z % 4) as f32 * 0.25;
            let plane = |field: &[f32; 25 * LEVELS], y: usize| {
                let a = offset + y;
                let near = mth_lerp(az, field[a], field[a + 5 * levels]);
                let far = mth_lerp(az, field[a + levels], field[a + 6 * levels]);
                mth_lerp(ax, near, far)
            };
            let mut low = corners.each_ref().map(|field| plane(field, 0));
            for (y, cell) in col[..(levels - 1) * 8]
                .as_chunks_mut::<8>()
                .0
                .iter_mut()
                .enumerate()
            {
                let high = corners.each_ref().map(|field| plane(field, y + 1));
                let step: [f32; 4] = std::array::from_fn(|i| (high[i] - low[i]) * 0.125);
                let mut v: [f32; 4] = std::array::from_fn(|i| low[i] + step[i] * 0.0);
                for slot in cell.iter_mut() {
                    *slot = Self::eval_unary(UnaryOp::Squeeze, *slot);
                }
                // The vertical recurrence is deliberately additive. Multiplying
                // the step by the row number rounds differently at cave faces.
                let mut rows = [[0.0; 4]; 8];
                for row in &mut rows {
                    *row = v;
                    for i in 0..4 {
                        v[i] += step[i];
                    }
                }
                for (slot, [toggle, thickness, a, b]) in cell.iter_mut().zip(rows) {
                    let cave = thickness + a.abs().max(b.abs()) * 1.5;
                    if !(-1_000_000.0..0.0).contains(&toggle) && cave < *slot {
                        *slot = cave;
                    }
                }
                low = high;
            }
        }
    }

    #[cfg(test)]
    fn scalar_caves(corners: &[[f32; 25 * LEVELS]; 4], levels: usize, out: &mut [f32]) {
        for (index, col) in out.as_chunks_mut::<384>().0.iter_mut().enumerate() {
            let (x, z) = (index % 16, index / 16);
            let offset = (x / 4 + z / 4 * 5) * levels;
            let ax = (x % 4) as f32 * 0.25;
            let az = (z % 4) as f32 * 0.25;
            let plane = |field: &[f32; 25 * LEVELS], y: usize| {
                let a = offset + y;
                let near = mth_lerp(az, field[a], field[a + 5 * levels]);
                let far = mth_lerp(az, field[a + levels], field[a + 6 * levels]);
                mth_lerp(ax, near, far)
            };
            let mut low = corners.each_ref().map(|field| plane(field, 0));
            for (y, cell) in col[..(levels - 1) * 8]
                .as_chunks_mut::<8>()
                .0
                .iter_mut()
                .enumerate()
            {
                let high = corners.each_ref().map(|field| plane(field, y + 1));
                let step: [f32; 4] = std::array::from_fn(|i| (high[i] - low[i]) * 0.125);
                let mut v: [f32; 4] = std::array::from_fn(|i| low[i] + step[i] * 0.0);
                for slot in cell {
                    let base = Self::eval_unary(UnaryOp::Squeeze, *slot);
                    let cave = if (-1_000_000.0..0.0).contains(&v[0]) {
                        64.0
                    } else {
                        v[1] + v[2].abs().max(v[3].abs()) * 1.5
                    };
                    *slot = if cave < base { cave } else { base };
                    for i in 0..4 {
                        v[i] += step[i];
                    }
                }
                low = high;
            }
        }
    }

    // Bound sloped cheese before sampling the expensive 40-octave stack.
    // In the ordinary Overworld graph a negative slope can only be reduced
    // by the entrance branch. Above the top slide the result is constant.
    // Require the compiled shape before using either fact.
    fn terrain_levels(
        &self,
        ctx: &mut SamplerContext<'_>,
        input: usize,
        volume: DensityVolume,
        height: usize,
    ) -> Option<Slopes> {
        let CompiledOp::ConstMul { left, right } = self.ops[input] else {
            return None;
        };
        let CompiledOp::BlendDensity { input } = self.ops[left] else {
            return None;
        };
        let CompiledOp::ConstFirstLerp { alpha, second, .. } = self.ops[input] else {
            return None;
        };
        let CompiledOp::ConstFirstLerp {
            alpha: top,
            first: ceiling,
            second: branches,
        } = self.ops[second]
        else {
            return None;
        };
        let gradient = |i: usize, start, end, from, step| {
            matches!(
                self.ops[i],
                CompiledOp::GradientClamped {
                    axis: Axis::Y,
                    from_coord,
                    min_coord,
                    max_coord,
                    from_val,
                    factor,
                } if from_coord == start && min_coord == start && max_coord == end
                    && from_val == from && factor == step
            )
        };
        if right != 0.64
            || ceiling != -0.078125
            || !gradient(alpha, -64, -40, 0.0, 1.0 / 24.0)
            || !gradient(top, 240, 256, 1.0, -1.0 / 16.0)
        {
            return None;
        }
        let CompiledOp::RangeChoice {
            input: sloped,
            min_inc,
            max_exc,
            when_in,
            ..
        } = self.ops[branches]
        else {
            return None;
        };
        let CompiledOp::PreparedCache { input, cache_id } = self.ops[sloped] else {
            return None;
        };
        let CompiledOp::Add { left, right } = self.ops[input] else {
            return None;
        };
        let CompiledOp::OldBlendedNoise { blended_idx } = self.ops[right] else {
            return None;
        };
        if !matches!(self.ops[when_in], CompiledOp::Min { left, .. } if left == sloped)
            || min_inc > -10000.0
            || max_exc < 0.0
        {
            return None;
        }
        // The lower slide ends at level 3. Level 40 (Y=256) and all
        // levels above it have the same negative upper-slide value.
        let grid = DensityVolume {
            size_x: 5,
            size_y: 40,
            size_z: 5,
            step_x: 4,
            step_y: 8,
            step_z: 4,
            ..volume
        };
        let mut slopes = [0.0; 25 * 40];
        self.eval_volume(ctx, left, grid, &mut slopes);
        // The sampler's amplitude bound includes the smear term. Leave
        // extra margin for f32 rounding, interpolation and the branch floor.
        let bound = self.blended_noises[blended_idx].range().1 + 0.125;
        let mut cells = height.div_ceil(8).max(3);
        for col in slopes.as_chunks::<40>().0 {
            let eligible = |&v: &f32| !(-9000.0..-bound).contains(&v);
            if let Some(i) = col.iter().rposition(eligible) {
                cells = cells.max(i + 1);
            }
        }
        // Quantize upwards so neighboring chunks can share complete strips.
        Some(Slopes {
            values: slopes,
            cache_id,
            blend: right,
            levels: cells.next_multiple_of(4) + 1,
        })
    }

    // This private path only produces block decisions. The cave branch
    // of min(base, caves) cannot add solid above the last positive base
    // value. Keep the full aquifer and sea-level range in every column.
    pub(crate) fn terrain_density(
        &self,
        ctx: &mut SamplerContext<'_>,
        func: CompiledDensityRef,
        volume: DensityVolume,
        edges: &TerrainEdges,
        air_from: i32,
        out: &mut [f32],
    ) -> Option<usize> {
        if ctx.hook.has_blender()
            || volume != DensityVolume::block_grid(16, 384, 16, volume.min_x, -64, volume.min_z)
            || volume.min_x & 15 != 0
            || volume.min_z & 15 != 0
            || out.len() != volume.size()
        {
            return None;
        }
        let CompiledOp::Add { left, right } = self.ops[func.0 as usize] else {
            return None;
        };
        if !matches!(self.ops[right], CompiledOp::Beardifier) {
            return None;
        }
        let CompiledOp::Min { left, right, .. } = self.ops[left] else {
            return None;
        };
        let CompiledOp::Unary {
            op: UnaryOp::Squeeze,
            input,
        } = self.ops[left]
        else {
            return None;
        };
        let CompiledOp::Interpolated {
            input,
            cell_size_xz: 4,
            cell_size_y: 8,
            ..
        } = self.ops[input]
        else {
            return None;
        };
        #[cfg(test)]
        let time_coarse = std::time::Instant::now();
        let mut height = (air_from.clamp(-63, 320) + 64) as usize;
        // The Overworld graph adds the structure field *after* both
        // density branches. Only the input of the interpolator is shared.
        // A structure may also add solid high above the unmodified ground.
        let influence = if ctx.hook.has_beardifier() {
            let (lo, hi) = ctx.hook.beardifier_bounds();
            let start = (lo.clamp(-64, 320) + 64) as usize;
            let end = (hi.clamp(-65, 319) + 65) as usize;
            height = height.max(end);
            start.min(end)..end
        } else {
            0..0
        };
        let slopes = self.terrain_levels(ctx, input, volume, height);
        let levels = slopes.as_ref().map_or(LEVELS, |s| s.levels);
        let limit = (levels - 1) * 8;
        let mut corners = [0.0; 25 * LEVELS];
        edges
            .terrain
            .corners(volume, levels, &mut corners, |grid, buf| {
                if let Some(slopes) = &slopes {
                    slopes.prepare(self, ctx, volume, grid);
                }
                self.eval_volume(ctx, input, grid, buf);
            });
        #[cfg(test)]
        crate::vanilla_generator::record(21, time_coarse);
        #[cfg(test)]
        let time_interpolate = std::time::Instant::now();
        interpolate_prefix(&corners, limit, volume.size_y, out);
        for col in out.chunks_exact(volume.size_y) {
            if let Some(y) = col[height..limit].iter().rposition(|&v| v > 0.0) {
                height += y + 1;
            }
        }
        height = height.next_multiple_of(8);
        let lower = DensityVolume {
            size_y: height,
            ..volume
        };
        #[cfg(test)]
        crate::vanilla_generator::record(22, time_interpolate);
        #[cfg(test)]
        let time_caves = std::time::Instant::now();
        if let Some(fields) = self.cave_fields(right) {
            self.apply_caves(ctx, fields, edges, lower, out);
        } else {
            let mut caves = ctx.acquire_buffer(lower.size());
            self.eval_volume(ctx, right, lower, &mut caves);
            for (base, cave) in out
                .as_chunks_mut::<384>()
                .0
                .iter_mut()
                .zip(caves.chunks_exact(height))
            {
                for (v, &r) in base.iter_mut().zip(cave) {
                    let l = Self::eval_unary(UnaryOp::Squeeze, *v);
                    *v = if r < l { r } else { l };
                }
            }
            ctx.release_buffer(caves);
        }
        #[cfg(test)]
        crate::vanilla_generator::record(23, time_caves);
        if !influence.is_empty() {
            let mut field = [0.0; 384];
            let start = volume.block_y(influence.start);
            let field = &mut field[..influence.len()];
            for (index, col) in out.as_chunks_mut::<384>().0.iter_mut().enumerate() {
                let x = volume.block_x(index % 16);
                let z = volume.block_z(index / 16);
                ctx.hook.beardifier_column(x, start, z, field);
                for (slot, &v) in col[influence.clone()].iter_mut().zip(field.iter()) {
                    *slot += v;
                }
            }
        }
        Some(height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vanilla_router::{NoiseSettingsPreset, VanillaNoiseRouter};

    #[test]
    #[ignore = "compare vertical interpolation"]
    fn profile_unexplored_cave_interpolation() {
        use std::hint::black_box;
        let mut seed = 111_u32;
        let mut value = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed as i32 as f32) / 2_147_483_648.0
        };
        let corners = std::array::from_fn(|_| std::array::from_fn(|_| value()));
        let raw: Vec<_> = (0..256 * 384).map(|_| value()).collect();
        for levels in [18, 49] {
            let mut actual = raw.clone();
            let mut expected = raw.clone();
            CompiledDensityArena::scalar_caves(&corners, levels, &mut expected);
            CompiledDensityArena::merge_caves(&corners, levels, &mut actual);
            assert!(
                expected
                    .iter()
                    .zip(&actual)
                    .all(|(a, b)| a.to_bits() == b.to_bits())
            );
            for scalar in [true, false, false, true] {
                let start = std::time::Instant::now();
                for _ in 0..256 {
                    actual.copy_from_slice(&raw);
                    let grid = black_box(&corners);
                    if scalar {
                        CompiledDensityArena::scalar_caves(grid, levels, &mut actual);
                    } else {
                        CompiledDensityArena::merge_caves(grid, levels, &mut actual);
                    }
                    black_box(&actual);
                }
                eprintln!("cave trial {scalar} {levels} {:?}", start.elapsed());
            }
        }
    }

    #[test]
    fn coarse_sky_bound_keeps_every_possible_solid() -> Result<(), DensityError> {
        let router = VanillaNoiseRouter::from_preset(NoiseSettingsPreset::Overworld, -123)?;
        let arena = router.arena();
        let CompiledOp::Add { left, .. } = arena.ops[router.final_density.0 as usize] else {
            return Err(DensityError::InvalidRoot);
        };
        let CompiledOp::Min { left, right, .. } = arena.ops[left] else {
            return Err(DensityError::InvalidRoot);
        };
        assert!(arena.cave_fields(right).is_some());
        let CompiledOp::Unary { input, .. } = arena.ops[left] else {
            return Err(DensityError::InvalidRoot);
        };
        let CompiledOp::Interpolated { input, .. } = arena.ops[input] else {
            return Err(DensityError::InvalidRoot);
        };
        let mut trimmed = 0;
        for i in -32..32 {
            let grid = DensityVolume {
                size_x: 5,
                size_y: LEVELS,
                size_z: 5,
                min_x: i * 11264,
                min_y: -64,
                min_z: i * -5920,
                step_x: 4,
                step_y: 8,
                step_z: 4,
            };
            let mut ctx = SamplerContext::cached();
            let slopes = arena
                .terrain_levels(&mut ctx, input, grid, 141)
                .ok_or(DensityError::InvalidRoot)?;
            let levels = slopes.levels;
            assert!((19..=LEVELS).contains(&levels));
            trimmed += usize::from(levels < 41);
            let mut full = [0.0; 25 * LEVELS];
            arena.eval_volume(&mut SamplerContext::uncached(), input, grid, &mut full);
            let inner = DensityVolume {
                size_x: 3,
                size_z: 3,
                size_y: levels,
                min_x: grid.min_x + 4,
                min_z: grid.min_z + 4,
                ..grid
            };
            slopes.prepare(arena, &mut ctx, grid, inner);
            let mut actual = vec![0.0; inner.size()];
            arena.eval_volume(&mut ctx, input, inner, &mut actual);
            for (index, col) in actual.chunks_exact(levels).enumerate() {
                let start = ((index / 3 + 1) * 5 + index % 3 + 1) * LEVELS;
                assert_eq!(col, &full[start..start + levels]);
            }
            for col in full.as_chunks::<LEVELS>().0 {
                assert!(col[levels - 1..].iter().all(|&v| v < 0.0));
            }
        }
        assert!(trimmed > 0);
        Ok(())
    }
}
