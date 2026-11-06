//! Bounded original-program scalar corner sampling, not a vanilla parity claim.
//! Each point uses the existing scalar sampler's fresh memo; this is not native
//! bulk/cache behavior and supplies no exporter or reference comparison.
use crate::{
    density_program::{BoundDensityProgram, DensityError},
    normal_block_interpolation::{
        InterpolationError, SuppliedNormal4x8Corners, NORMAL_CORNER_COUNT,
    },
};
use ironleaf_model::ChunkPos;

#[derive(Debug, Clone, Copy)]
pub struct CornerLimits {
    pub maximum_samples: usize,
    pub maximum_node_visits: usize,
    /// Logical two-array f32 payload at handoff; not a hard process-memory cap.
    /// Excludes allocator metadata/over-allocation and bound program state.
    pub maximum_live_payload_bytes: usize,
}
#[derive(Debug)]
pub enum CornerError {
    SampleLimit,
    StorageLimit,
    CoordinateOverflow,
    AllocationCapacity,
    Density(DensityError),
    Interpolation(InterpolationError),
}
#[derive(Debug)]
pub struct CornerField {
    pub corners: SuppliedNormal4x8Corners,
    pub samples: usize,
    pub node_visits: usize,
}

/// Samples a caller-selected already-bound program at x/z stride 4 and y stride 8.
/// Layout is y + (x + z*5)*49, including y=320. This does not select a
/// dimension, prove seed/settings, execute native volume code or provide surfaces.
pub fn sample_normal_corners(
    program: &mut BoundDensityProgram<'_>,
    chunk: ChunkPos,
    limits: CornerLimits,
) -> Result<CornerField, CornerError> {
    if limits.maximum_samples < NORMAL_CORNER_COUNT {
        return Err(CornerError::SampleLimit);
    }
    let bytes = NORMAL_CORNER_COUNT
        .checked_mul(core::mem::size_of::<f32>())
        .ok_or(CornerError::StorageLimit)?;
    if bytes.checked_mul(2).ok_or(CornerError::StorageLimit)? > limits.maximum_live_payload_bytes {
        return Err(CornerError::StorageLimit);
    }
    let origin = [chunk.x, chunk.z].map(|v| i64::from(v) * 16);
    for &v in &origin {
        i32::try_from(v).map_err(|_| CornerError::CoordinateOverflow)?;
        // Match the existing supplied-volume bound, including its extent through +19.
        i32::try_from(v + 19).map_err(|_| CornerError::CoordinateOverflow)?;
    }
    let mut values = Vec::new();
    values
        .try_reserve_exact(NORMAL_CORNER_COUNT)
        .map_err(|_| CornerError::AllocationCapacity)?;
    let mut visits = 0usize;
    for z in 0..5 {
        for x in 0..5 {
            for y in 0..49 {
                let remaining = limits
                    .maximum_node_visits
                    .checked_sub(visits)
                    .ok_or(CornerError::StorageLimit)?;
                let point = [
                    (origin[0] + x * 4) as i32,
                    -64 + y * 8,
                    (origin[1] + z * 4) as i32,
                ];
                let sample = program
                    .sample(point, remaining)
                    .map_err(CornerError::Density)?;
                visits = visits
                    .checked_add(sample.node_visits)
                    .ok_or(CornerError::StorageLimit)?;
                values.push(sample.value);
            }
        }
    }
    let corners =
        SuppliedNormal4x8Corners::new(chunk, &values, bytes).map_err(CornerError::Interpolation)?;
    Ok(CornerField {
        corners,
        samples: NORMAL_CORNER_COUNT,
        node_visits: visits,
    })
}
