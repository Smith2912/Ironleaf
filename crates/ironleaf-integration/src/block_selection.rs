//! Original exact bounded segment selection; no game shape or eye-position data.
use crate::session::WorldSession;
use ironleaf_model::{BlockPos, BlockState, BlockWorld, WorldError};

pub const TICKS_PER_CELL: u16 = 1024;
pub const MAXIMUM_CATALOG_ENTRIES: usize = 256;
pub const MAXIMUM_BOXES_PER_STATE: usize = 32;
pub const MAXIMUM_CANDIDATE_CELLS: usize = 4096;
pub const MAXIMUM_ABS_DELTA_TICKS: u32 = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeltaTicks {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}
/// A trusted caller's explicit point on the existing 1024-tick cell grid.
///
/// Each local coordinate must be in `0..TICKS_PER_CELL`. There is no float
/// conversion, rounding, eye height, stance or client-origin admission here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionOrigin {
    pub cell: BlockPos,
    pub local_ticks: [u16; 3],
}
impl SelectionOrigin {
    /// Preserve the original integer-cell-center selection contract exactly.
    pub const fn cell_center(cell: BlockPos) -> Self {
        Self {
            cell,
            local_ticks: [TICKS_PER_CELL / 2; 3],
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalBox {
    pub min: [u16; 3],
    pub max: [u16; 3],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapeEntry<'a> {
    pub state: BlockState,
    pub boxes: &'a [LocalBox],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogLimits {
    pub maximum_entries: usize,
    pub maximum_boxes_per_state: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogError {
    InvalidLimits,
    EntryLimit,
    BoxLimit,
    DuplicateState,
    InvalidBox,
    AllocationCapacity,
}
#[derive(Debug)]
struct OwnedShape {
    state: BlockState,
    boxes: Vec<LocalBox>,
}
#[derive(Debug)]
pub struct ShapeCatalog {
    entries: Vec<OwnedShape>,
    maximum_boxes: usize,
}
impl ShapeCatalog {
    pub fn new(entries: &[ShapeEntry<'_>], limits: CatalogLimits) -> Result<Self, CatalogError> {
        if limits.maximum_entries > MAXIMUM_CATALOG_ENTRIES
            || limits.maximum_boxes_per_state > MAXIMUM_BOXES_PER_STATE
        {
            return Err(CatalogError::InvalidLimits);
        }
        if entries.len() > limits.maximum_entries {
            return Err(CatalogError::EntryLimit);
        }
        let mut maximum_boxes = 0;
        for (index, entry) in entries.iter().enumerate() {
            if entries[..index]
                .iter()
                .any(|other| other.state == entry.state)
            {
                return Err(CatalogError::DuplicateState);
            }
            if entry.boxes.len() > limits.maximum_boxes_per_state {
                return Err(CatalogError::BoxLimit);
            }
            for shape in entry.boxes {
                for axis in 0..3 {
                    if shape.min[axis] >= shape.max[axis] || shape.max[axis] > TICKS_PER_CELL {
                        return Err(CatalogError::InvalidBox);
                    }
                }
            }
            maximum_boxes = maximum_boxes.max(entry.boxes.len());
        }
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(entries.len())
            .map_err(|_| CatalogError::AllocationCapacity)?;
        for entry in entries {
            let mut boxes = Vec::new();
            boxes
                .try_reserve_exact(entry.boxes.len())
                .map_err(|_| CatalogError::AllocationCapacity)?;
            boxes.extend_from_slice(entry.boxes);
            owned.push(OwnedShape {
                state: entry.state,
                boxes,
            });
        }
        Ok(Self {
            entries: owned,
            maximum_boxes,
        })
    }
    pub fn max_boxes_per_state(&self) -> usize {
        self.maximum_boxes
    }
    /// Empty boxes explicitly mean pass-through; None is an unmapped state.
    pub fn shapes(&self, state: BlockState) -> Option<&[LocalBox]> {
        self.entries
            .iter()
            .find(|entry| entry.state == state)
            .map(|entry| entry.boxes.as_slice())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    NegativeX,
    PositiveX,
    NegativeY,
    PositiveY,
    NegativeZ,
    PositiveZ,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HitFraction {
    numerator: u64,
    denominator: u64,
}
impl HitFraction {
    pub fn numerator(self) -> u64 {
        self.numerator
    }
    pub fn denominator(self) -> u64 {
        self.denominator
    }
    fn from_rational(value: Rational) -> Self {
        // Intersection clips to [0,1]; denominators are always positive.
        let numerator = value.numerator as u64;
        let denominator = value.denominator as u64;
        let mut a = numerator;
        let mut b = denominator;
        while b != 0 {
            let remainder = a % b;
            a = b;
            b = remainder;
        }
        Self {
            numerator: numerator / a,
            denominator: denominator / a,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionHit {
    pub position: BlockPos,
    pub state: BlockState,
    pub box_index: usize,
    pub face: Option<Face>,
    pub fraction: HitFraction,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionLimits {
    pub maximum_candidate_cells: usize,
    pub maximum_abs_delta_ticks: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionCredits {
    pub cells: usize,
    pub boxes: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionError {
    InvalidLimits,
    InvalidOrigin,
    ZeroDelta,
    DeltaLimit,
    CoordinateOverflow,
    CandidateLimit,
    SizeOverflow,
    WorkLimit,
    World {
        position: BlockPos,
        error: WorldError,
    },
    UnmappedState(BlockState),
}

/// Read-only adapter for the resident session. Selection never calls set_block.
pub(crate) struct ResidentRead<'a>(pub(crate) &'a WorldSession);
impl BlockWorld for ResidentRead<'_> {
    fn block(&self, position: BlockPos) -> Result<BlockState, WorldError> {
        self.0.block(position)
    }
    fn set_block(
        &mut self,
        _position: BlockPos,
        _state: BlockState,
    ) -> Result<BlockState, WorldError> {
        Err(WorldError::Unavailable)
    }
}

/// Resident-only convenience selection; performs no load, write or host access.
pub fn select_resident(
    session: &WorldSession,
    catalog: &ShapeCatalog,
    origin: BlockPos,
    delta: DeltaTicks,
    limits: SelectionLimits,
    credits: &mut SelectionCredits,
) -> Result<Option<SelectionHit>, SelectionError> {
    select(
        &ResidentRead(session),
        catalog,
        origin,
        delta,
        limits,
        credits,
    )
}

#[derive(Clone, Copy)]
struct Rational {
    numerator: i64,
    denominator: i64,
}
impl Rational {
    fn less(self, other: Self) -> bool {
        i128::from(self.numerator) * i128::from(other.denominator)
            < i128::from(other.numerator) * i128::from(self.denominator)
    }
}
const ZERO: Rational = Rational {
    numerator: 0,
    denominator: 1,
};
const ONE: Rational = Rational {
    numerator: 1,
    denominator: 1,
};

fn intersect(
    origin: [i64; 3],
    delta: [i64; 3],
    position: BlockPos,
    shape: LocalBox,
) -> Option<(Rational, Option<Face>)> {
    let cells = [position.x, position.y, position.z];
    let negative = [Face::NegativeX, Face::NegativeY, Face::NegativeZ];
    let positive = [Face::PositiveX, Face::PositiveY, Face::PositiveZ];
    let mut near = ZERO;
    let mut far = ONE;
    let mut face = None;
    let mut inside = true;
    for axis in 0..3 {
        let base = i64::from(cells[axis]) * i64::from(TICKS_PER_CELL);
        let low = base + i64::from(shape.min[axis]);
        let high = base + i64::from(shape.max[axis]);
        inside &= origin[axis] >= low && origin[axis] <= high;
        if delta[axis] == 0 {
            if origin[axis] < low || origin[axis] > high {
                return None;
            }
            continue;
        }
        let (entry, exit, entry_face) = if delta[axis] > 0 {
            (
                Rational {
                    numerator: low - origin[axis],
                    denominator: delta[axis],
                },
                Rational {
                    numerator: high - origin[axis],
                    denominator: delta[axis],
                },
                negative[axis],
            )
        } else {
            (
                Rational {
                    numerator: origin[axis] - high,
                    denominator: -delta[axis],
                },
                Rational {
                    numerator: origin[axis] - low,
                    denominator: -delta[axis],
                },
                positive[axis],
            )
        };
        // Strictly later only: tied entry faces retain X before Y before Z.
        if near.less(entry) {
            near = entry;
            face = Some(entry_face);
        }
        if exit.less(far) {
            far = exit;
        }
        if far.less(near) {
            return None;
        }
    }
    Some((near, if inside { None } else { face }))
}

/// Scan the complete closed conservative region, rejecting all unknown cells/maps.
/// Origin is the supplied integer cell's center, not an arbitrary eye position.
pub fn select(
    world: &impl BlockWorld,
    catalog: &ShapeCatalog,
    origin: BlockPos,
    delta: DeltaTicks,
    limits: SelectionLimits,
    credits: &mut SelectionCredits,
) -> Result<Option<SelectionHit>, SelectionError> {
    select_from_origin(
        world,
        catalog,
        SelectionOrigin::cell_center(origin),
        delta,
        limits,
        credits,
    )
}

/// Select from an explicit point on the existing fixed tick grid, retaining the
/// closed segment, exact fractions, complete conservative scan and work policy.
/// Invalid local coordinates refuse before world reads or credit consumption.
/// This does not define a gameplay eye/aim/stance or floating-point policy.
pub fn select_from_origin(
    world: &impl BlockWorld,
    catalog: &ShapeCatalog,
    origin: SelectionOrigin,
    delta: DeltaTicks,
    limits: SelectionLimits,
    credits: &mut SelectionCredits,
) -> Result<Option<SelectionHit>, SelectionError> {
    if limits.maximum_candidate_cells > MAXIMUM_CANDIDATE_CELLS
        || limits.maximum_abs_delta_ticks > MAXIMUM_ABS_DELTA_TICKS
    {
        return Err(SelectionError::InvalidLimits);
    }
    if origin
        .local_ticks
        .iter()
        .any(|&tick| tick >= TICKS_PER_CELL)
    {
        return Err(SelectionError::InvalidOrigin);
    }
    let delta = [i64::from(delta.x), i64::from(delta.y), i64::from(delta.z)];
    if delta == [0; 3] {
        return Err(SelectionError::ZeroDelta);
    }
    if delta
        .iter()
        .any(|value| value.unsigned_abs() > u64::from(limits.maximum_abs_delta_ticks))
    {
        return Err(SelectionError::DeltaLimit);
    }
    let cells = [origin.cell.x, origin.cell.y, origin.cell.z];
    // i32 cell *1024 plus a validated local tick fits i64, including both
    // signed extrema. Endpoint/closed-neighbor bounds remain checked below.
    let origin_ticks: [i64; 3] = std::array::from_fn(|axis| {
        i64::from(cells[axis]) * i64::from(TICKS_PER_CELL) + i64::from(origin.local_ticks[axis])
    });
    let mut low = [0i32; 3];
    let mut high = [0i32; 3];
    let mut volume = 1usize;
    for axis in 0..3 {
        let endpoint = origin_ticks[axis]
            .checked_add(delta[axis])
            .ok_or(SelectionError::CoordinateOverflow)?;
        let minimum = origin_ticks[axis].min(endpoint);
        let maximum = origin_ticks[axis].max(endpoint);
        let mut first = minimum.div_euclid(i64::from(TICKS_PER_CELL));
        if minimum.rem_euclid(i64::from(TICKS_PER_CELL)) == 0 {
            first = first
                .checked_sub(1)
                .ok_or(SelectionError::CoordinateOverflow)?;
        }
        let last = maximum.div_euclid(i64::from(TICKS_PER_CELL));
        low[axis] = i32::try_from(first).map_err(|_| SelectionError::CoordinateOverflow)?;
        high[axis] = i32::try_from(last).map_err(|_| SelectionError::CoordinateOverflow)?;
        let extent = usize::try_from(last - first + 1).map_err(|_| SelectionError::SizeOverflow)?;
        volume = volume
            .checked_mul(extent)
            .ok_or(SelectionError::SizeOverflow)?;
    }
    if volume > limits.maximum_candidate_cells {
        return Err(SelectionError::CandidateLimit);
    }
    let boxes = volume
        .checked_mul(catalog.max_boxes_per_state())
        .ok_or(SelectionError::SizeOverflow)?;
    if credits.cells < volume || credits.boxes < boxes {
        return Err(SelectionError::WorkLimit);
    }
    credits.cells -= volume;
    credits.boxes -= boxes;
    let mut best: Option<(SelectionHit, Rational)> = None;
    // Enumeration is lexicographic x,y,z; exact-distance ties preserve its first hit.
    for x in low[0]..=high[0] {
        for y in low[1]..=high[1] {
            for z in low[2]..=high[2] {
                let position = BlockPos { x, y, z };
                let state = world
                    .block(position)
                    .map_err(|error| SelectionError::World { position, error })?;
                let shapes = catalog
                    .shapes(state)
                    .ok_or(SelectionError::UnmappedState(state))?;
                for (box_index, &shape) in shapes.iter().enumerate() {
                    if let Some((fraction, face)) = intersect(origin_ticks, delta, position, shape)
                    {
                        if best
                            .as_ref()
                            .is_none_or(|(_, previous)| fraction.less(*previous))
                        {
                            best = Some((
                                SelectionHit {
                                    position,
                                    state,
                                    box_index,
                                    face,
                                    fraction: HitFraction::from_rational(fraction),
                                },
                                fraction,
                            ));
                        }
                    }
                }
            }
        }
    }
    Ok(best.map(|(hit, _)| hit))
}
