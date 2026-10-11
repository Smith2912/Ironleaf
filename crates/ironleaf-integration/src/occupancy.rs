//! Original immutable host body geometry and bounded readonly placement occupancy.
use crate::{
    actors::{ActorError, ActorHandle, Actors},
    block_selection::{ShapeCatalog, TICKS_PER_CELL},
};
use ironleaf_model::{BlockPos, BlockState};

pub const MAXIMUM_BODY_ENTRIES: usize = 256;
pub const MAXIMUM_BODY_BOXES: usize = 8;
pub const MAXIMUM_BODY_OFFSET_TICKS: i32 = 65_536;
pub const MAXIMUM_OCCUPANCY_SLOTS: usize = 4096;
pub const MAXIMUM_OCCUPANCY_PAIRS: usize = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyBox {
    pub min: [i32; 3],
    pub max: [i32; 3],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyEntry<'a> {
    pub handle: ActorHandle,
    pub boxes: &'a [BodyBox],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyCatalogLimits {
    pub maximum_entries: usize,
    pub maximum_boxes_per_actor: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyCatalogError {
    InvalidLimits,
    EntryLimit,
    BoxLimit,
    DuplicateActor,
    InvalidBox,
    AllocationCapacity,
}
#[derive(Debug)]
struct OwnedBody {
    handle: ActorHandle,
    boxes: Vec<BodyBox>,
}
#[derive(Debug)]
pub struct BodyCatalog {
    entries: Vec<OwnedBody>,
    maximum_boxes: usize,
    limits: BodyCatalogLimits,
}
impl BodyCatalog {
    pub fn new(
        entries: &[BodyEntry<'_>],
        limits: BodyCatalogLimits,
    ) -> Result<Self, BodyCatalogError> {
        if limits.maximum_entries > MAXIMUM_BODY_ENTRIES
            || limits.maximum_boxes_per_actor > MAXIMUM_BODY_BOXES
        {
            return Err(BodyCatalogError::InvalidLimits);
        }
        if entries.len() > limits.maximum_entries {
            return Err(BodyCatalogError::EntryLimit);
        }
        let mut maximum_boxes = 0;
        for (index, entry) in entries.iter().enumerate() {
            if entries[..index]
                .iter()
                .any(|other| other.handle == entry.handle)
            {
                return Err(BodyCatalogError::DuplicateActor);
            }
            if entry.boxes.len() > limits.maximum_boxes_per_actor {
                return Err(BodyCatalogError::BoxLimit);
            }
            for shape in entry.boxes {
                for axis in 0..3 {
                    if shape.min[axis] >= shape.max[axis]
                        || shape.min[axis] < -MAXIMUM_BODY_OFFSET_TICKS
                        || shape.max[axis] > MAXIMUM_BODY_OFFSET_TICKS
                    {
                        return Err(BodyCatalogError::InvalidBox);
                    }
                }
            }
            maximum_boxes = maximum_boxes.max(entry.boxes.len());
        }
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(entries.len())
            .map_err(|_| BodyCatalogError::AllocationCapacity)?;
        for entry in entries {
            let mut boxes = Vec::new();
            boxes
                .try_reserve_exact(entry.boxes.len())
                .map_err(|_| BodyCatalogError::AllocationCapacity)?;
            boxes.extend_from_slice(entry.boxes);
            owned.push(OwnedBody {
                handle: entry.handle,
                boxes,
            });
        }
        Ok(Self {
            entries: owned,
            maximum_boxes,
            limits,
        })
    }
    /// Stages a complete immutable copy under the original configured bounds.
    /// Neither the input mapping nor an actor owner is mutated on refusal.
    pub fn with_added_body(
        &self,
        handle: ActorHandle,
        boxes: &[BodyBox],
    ) -> Result<Self, BodyCatalogError> {
        if self.entries.iter().any(|entry| entry.handle == handle) {
            return Err(BodyCatalogError::DuplicateActor);
        }
        let count = self
            .entries
            .len()
            .checked_add(1)
            .ok_or(BodyCatalogError::EntryLimit)?;
        if count > self.limits.maximum_entries {
            return Err(BodyCatalogError::EntryLimit);
        }
        if boxes.len() > self.limits.maximum_boxes_per_actor {
            return Err(BodyCatalogError::BoxLimit);
        }
        for shape in boxes {
            for axis in 0..3 {
                if shape.min[axis] >= shape.max[axis]
                    || shape.min[axis] < -MAXIMUM_BODY_OFFSET_TICKS
                    || shape.max[axis] > MAXIMUM_BODY_OFFSET_TICKS
                {
                    return Err(BodyCatalogError::InvalidBox);
                }
            }
        }
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(count)
            .map_err(|_| BodyCatalogError::AllocationCapacity)?;
        for entry in &self.entries {
            let mut copied = Vec::new();
            copied
                .try_reserve_exact(entry.boxes.len())
                .map_err(|_| BodyCatalogError::AllocationCapacity)?;
            copied.extend_from_slice(&entry.boxes);
            entries.push(OwnedBody {
                handle: entry.handle,
                boxes: copied,
            });
        }
        let mut added = Vec::new();
        added
            .try_reserve_exact(boxes.len())
            .map_err(|_| BodyCatalogError::AllocationCapacity)?;
        added.extend_from_slice(boxes);
        entries.push(OwnedBody {
            handle,
            boxes: added,
        });
        Ok(Self {
            entries,
            maximum_boxes: self.maximum_boxes.max(boxes.len()),
            limits: self.limits,
        })
    }
    /// None is missing policy; an empty slice explicitly admits no blocking body.
    pub fn boxes(&self, handle: ActorHandle) -> Option<&[BodyBox]> {
        self.entries
            .iter()
            .find(|entry| entry.handle == handle)
            .map(|entry| entry.boxes.as_slice())
    }
    pub fn max_boxes_per_actor(&self) -> usize {
        self.maximum_boxes
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchPolicy {
    Blocks,
    Allows,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OccupancyLimits {
    pub maximum_slots: usize,
    pub maximum_box_pairs: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OccupancyCredits {
    pub slots: usize,
    pub box_pairs: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OccupancyReport {
    pub actor_change_revision: u64,
    pub inspected_slots: usize,
    pub box_pairs: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OccupancyError {
    InvalidLimits,
    SlotLimit,
    ActorLimit,
    ComparisonLimit,
    SizeOverflow,
    WorkLimit,
    UnmappedState(BlockState),
    UnmappedActor(ActorHandle),
    BodyBlocked { handle: ActorHandle },
    Actor(ActorError),
    CoordinateOverflow,
}

/// Includes every live actor, including the placer. No loads/writes/allocation.
#[allow(clippy::too_many_arguments)]
pub fn inspect_occupancy(
    actors: &Actors,
    bodies: &BodyCatalog,
    shapes: &ShapeCatalog,
    target: BlockPos,
    replacement: BlockState,
    touch: TouchPolicy,
    limits: OccupancyLimits,
    credits: &mut OccupancyCredits,
) -> Result<OccupancyReport, OccupancyError> {
    if limits.maximum_slots > MAXIMUM_OCCUPANCY_SLOTS
        || limits.maximum_box_pairs > MAXIMUM_OCCUPANCY_PAIRS
    {
        return Err(OccupancyError::InvalidLimits);
    }
    let slots = actors.slot_count();
    if slots > limits.maximum_slots {
        return Err(OccupancyError::SlotLimit);
    }
    let live = actors.count();
    if live > MAXIMUM_BODY_ENTRIES {
        return Err(OccupancyError::ActorLimit);
    }
    let replacement_boxes = shapes
        .shapes(replacement)
        .ok_or(OccupancyError::UnmappedState(replacement))?;
    let pairs = live
        .checked_mul(bodies.max_boxes_per_actor())
        .and_then(|count| count.checked_mul(replacement_boxes.len()))
        .ok_or(OccupancyError::SizeOverflow)?;
    if pairs > limits.maximum_box_pairs {
        return Err(OccupancyError::ComparisonLimit);
    }
    if credits.slots < slots || credits.box_pairs < pairs {
        return Err(OccupancyError::WorkLimit);
    }
    let base = corner(target)?;
    credits.slots -= slots;
    credits.box_pairs -= pairs;
    // A missing later policy is rejected even if an earlier body could block.
    // This scan also runs when replacement has an explicit empty shape.
    for slot in 0..slots {
        if let Some(handle) = actors.handle_at_slot(slot) {
            bodies
                .boxes(handle)
                .ok_or(OccupancyError::UnmappedActor(handle))?;
        }
    }
    for slot in 0..slots {
        if let Some(handle) = actors.handle_at_slot(slot) {
            let view = actors.view(handle).map_err(OccupancyError::Actor)?;
            let body_base = corner(view.position)?;
            let actor_boxes = bodies
                .boxes(handle)
                .ok_or(OccupancyError::UnmappedActor(handle))?;
            for body in actor_boxes {
                let body_min = offset(body_base, body.min)?;
                let body_max = offset(body_base, body.max)?;
                for shape in replacement_boxes {
                    let min = offset(base, shape.min.map(i32::from))?;
                    let max = offset(base, shape.max.map(i32::from))?;
                    if overlaps(body_min, body_max, min, max, touch) {
                        return Err(OccupancyError::BodyBlocked { handle });
                    }
                }
            }
        }
    }
    Ok(OccupancyReport {
        actor_change_revision: actors.change_revision(),
        inspected_slots: slots,
        box_pairs: pairs,
    })
}
fn corner(position: BlockPos) -> Result<[i64; 3], OccupancyError> {
    let mut result = [0; 3];
    for (axis, value) in [position.x, position.y, position.z].into_iter().enumerate() {
        result[axis] = i64::from(value)
            .checked_mul(i64::from(TICKS_PER_CELL))
            .ok_or(OccupancyError::CoordinateOverflow)?;
    }
    Ok(result)
}
fn offset(base: [i64; 3], offset: [i32; 3]) -> Result<[i64; 3], OccupancyError> {
    let mut result = [0; 3];
    for axis in 0..3 {
        result[axis] = base[axis]
            .checked_add(i64::from(offset[axis]))
            .ok_or(OccupancyError::CoordinateOverflow)?;
    }
    Ok(result)
}
fn overlaps(
    a_min: [i64; 3],
    a_max: [i64; 3],
    b_min: [i64; 3],
    b_max: [i64; 3],
    touch: TouchPolicy,
) -> bool {
    (0..3).all(|axis| match touch {
        TouchPolicy::Blocks => a_min[axis] <= b_max[axis] && b_min[axis] <= a_max[axis],
        TouchPolicy::Allows => a_min[axis] < b_max[axis] && b_min[axis] < a_max[axis],
    })
}
