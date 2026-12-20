//! Aligned Overworld terrain only. Keep the general volume evaluator
//! for other graphs, blending and callers requesting density.
use super::*;
use std::sync::Mutex;

const LEVELS: usize = 49;
const STRIP: usize = 5 * LEVELS;
const SLOTS: usize = 2 * 32 * 32;

struct Strip {
    key: (i32, i32, bool),
    values: [f32; STRIP],
}

// A router belongs to one seed. Each slot holds one row or column of
// coarse samples, about 2 MiB in total. No locks during noise evaluation.
#[derive(Default)]
pub(crate) struct TerrainEdges(Mutex<Vec<Option<Strip>>>);

impl TerrainEdges {
    fn slot((x, z, row): (i32, i32, bool)) -> usize {
        2 * ((x & 31) + 32 * (z & 31)) as usize + usize::from(row)
    }

    fn corners(
        &self,
        volume: DensityVolume,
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
                {
                    for (i, src) in edge.values.as_chunks::<LEVELS>().0.iter().enumerate() {
                        let start = column(side, i) * LEVELS;
                        values[start..start + LEVELS].copy_from_slice(src);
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
            size_y: LEVELS,
            size_z: 5 - north - south,
            step_x: 4,
            step_y: 8,
            step_z: 4,
        };
        let mut interior = [0.0; 25 * LEVELS];
        sample(grid, &mut interior[..grid.size()]);
        let width = grid.size_x * LEVELS;
        for row in 0..grid.size_z {
            let start = ((row + north) * 5 + west) * LEVELS;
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
                        let start = column(side, i) * LEVELS;
                        dest.copy_from_slice(&values[start..start + LEVELS]);
                    }
                    slots[Self::slot(key)] = Some(Strip { key, values: data });
                }
            }
        }
    }
}

// Visit contiguous Y columns. Compute each horizontal plane once and
// preserve the original Z, X, then repeated Y additions bit for bit.
pub(super) fn interpolate(columns: &[f32], height: usize, out: &mut [f32]) {
    let levels = (height - 1).div_ceil(8) + 1;
    for (index, col) in out.chunks_exact_mut(height).enumerate() {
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

impl CompiledDensityArena {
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
        let mut corners = [0.0; 25 * LEVELS];
        edges.corners(volume, &mut corners, |grid, buf| {
            self.eval_volume(ctx, input, grid, buf);
        });
        #[cfg(test)]
        crate::vanilla_generator::record(21, time_coarse);
        #[cfg(test)]
        let time_interpolate = std::time::Instant::now();
        interpolate(&corners, volume.size_y, out);
        let mut height = (air_from.clamp(-63, 320) + 64) as usize;
        for col in out.chunks_exact(volume.size_y) {
            if let Some(y) = col[height..].iter().rposition(|&v| v > 0.0) {
                height += y + 1;
            }
        }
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
        height = height.next_multiple_of(8);
        let lower = DensityVolume {
            size_y: height,
            ..volume
        };
        #[cfg(test)]
        crate::vanilla_generator::record(22, time_interpolate);
        #[cfg(test)]
        let time_caves = std::time::Instant::now();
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
        #[cfg(test)]
        crate::vanilla_generator::record(23, time_caves);
        ctx.release_buffer(caves);
        if !influence.is_empty() {
            for (index, col) in out.as_chunks_mut::<384>().0.iter_mut().enumerate() {
                let x = volume.block_x(index % 16);
                let z = volume.block_z(index / 16);
                for i in influence.clone() {
                    col[i] += ctx.hook.beardifier(x, volume.block_y(i), z);
                }
            }
        }
        Some(height)
    }
}
