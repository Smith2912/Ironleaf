//! Original bounded ground-item custody. No packets, physical item movement,
//! reach checks, authenticated pickup, despawn or native scheduler are supplied.
//! Spawn is a trusted custody input, not authorization to create a resource.

use crate::inventory::{InventoryError, Stack};
use ironleaf_model::BlockPos;

pub const MAXIMUM_DROPPED_ITEMS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroundItem {
    pub id: u64,
    pub position: BlockPos,
    pub stack: Stack,
    pub available_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroundItemsSnapshot {
    pub revision: u64,
    pub tick: u64,
    pub next_id: u64,
    pub entries: Vec<GroundItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroundItemError {
    InvalidItemLimit,
    ItemCapacity,
    CountCapacity,
    CountOverflow,
    CountUnderflow,
    AllocationCapacity,
    InvalidId,
    DuplicateId,
    NonCanonicalOrder,
    InvalidNextId,
    IdOutsideSequence,
    IdOverflow,
    RevisionOverflow,
    TickOverflow,
    AvailabilityOverflow,
    UnexpectedTick { expected: u64, supplied: u64 },
    StaleRevision { expected: u64, actual: u64 },
    MissingItem,
    StackChanged,
    ZeroAmount,
    InsufficientCount { requested: u32, available: u32 },
    PickupDelayed { now: u64, available_at: u64 },
    Inventory(InventoryError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroundChange {
    Spawned(GroundItem),
    Taken {
        before: GroundItem,
        removed: Stack,
        after: Option<GroundItem>,
    },
}

#[derive(Debug)]
pub struct GroundItems {
    revision: u64,
    tick: u64,
    next_id: u64,
    entries: Vec<GroundItem>,
    maximum_items: usize,
    maximum_total_count: u64,
    total_count: u64,
}

#[must_use = "commit only with the owning server step, or discard unchanged"]
#[derive(Debug)]
pub struct PreparedGroundTick<'a> {
    tick: &'a mut u64,
    next: u64,
}

/// The scheduler explicitly chooses which owned tick governs pickup delay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroundTakeTiming {
    BeforeTick,
    AfterTick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroundTickBatchError {
    TooManyTakes,
    Ground(GroundItemError),
}
impl From<GroundItemError> for GroundTickBatchError {
    fn from(error: GroundItemError) -> Self {
        Self::Ground(error)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GroundTakeRequest {
    pub id: u64,
    /// For a repeated ID this must match the preceding staged remainder.
    pub expected_stack: Stack,
    pub amount: u32,
}

/// A bounded candidate; dropping it leaves tick and all item custody unchanged.
#[must_use = "commit only with the paired authoritative scheduler work"]
#[derive(Debug)]
pub struct PreparedGroundTickWithTakes<'a> {
    owner: &'a mut GroundItems,
    candidate: Vec<GroundItem>,
    tick: u64,
    revision: u64,
    total_count: u64,
    changes: [Option<GroundChange>; 2],
}
impl PreparedGroundTickWithTakes<'_> {
    pub fn changes(&self) -> &[Option<GroundChange>; 2] {
        &self.changes
    }
    pub fn preview(&self) -> &[GroundItem] {
        &self.candidate
    }
    /// All validation and allocation precede publication. No geometry, player
    /// authority, network output or crash-atomicity is established here.
    pub fn commit(self) -> [Option<GroundChange>; 2] {
        self.owner.entries = self.candidate;
        self.owner.tick = self.tick;
        self.owner.revision = self.revision;
        self.owner.total_count = self.total_count;
        self.changes
    }
}
impl PreparedGroundTick<'_> {
    pub fn tick(&self) -> u64 {
        self.next
    }
    pub fn commit(self) {
        *self.tick = self.next;
    }
}

impl GroundItems {
    /// Zero capacities are valid closed policies. No initial items are granted.
    pub fn new(maximum_items: usize, maximum_total_count: u64) -> Result<Self, GroundItemError> {
        if maximum_items > MAXIMUM_DROPPED_ITEMS {
            return Err(GroundItemError::InvalidItemLimit);
        }
        Ok(Self {
            revision: 0,
            tick: 0,
            next_id: 1,
            entries: Vec::new(),
            maximum_items,
            maximum_total_count,
            total_count: 0,
        })
    }

    /// Validate the entire borrowed snapshot before allocating its private copy.
    /// Historical revision/tick values grant no runtime timing or identity proof.
    pub fn from_snapshot(
        snapshot: &GroundItemsSnapshot,
        maximum_items: usize,
        maximum_total_count: u64,
    ) -> Result<Self, GroundItemError> {
        let mut owner = Self::new(maximum_items, maximum_total_count)?;
        if snapshot.entries.len() > maximum_items {
            return Err(GroundItemError::ItemCapacity);
        }
        if snapshot.next_id == 0 {
            return Err(GroundItemError::InvalidNextId);
        }
        let mut previous = None;
        let mut total_count = 0u64;
        for entry in &snapshot.entries {
            if entry.id == 0 {
                return Err(GroundItemError::InvalidId);
            }
            if let Some(previous) = previous {
                if entry.id == previous {
                    return Err(GroundItemError::DuplicateId);
                }
                if entry.id < previous {
                    return Err(GroundItemError::NonCanonicalOrder);
                }
            }
            if entry.id >= snapshot.next_id {
                return Err(GroundItemError::IdOutsideSequence);
            }
            previous = Some(entry.id);
            total_count = total_count
                .checked_add(u64::from(entry.stack.count()))
                .ok_or(GroundItemError::CountOverflow)?;
            if total_count > maximum_total_count {
                return Err(GroundItemError::CountCapacity);
            }
        }
        owner.entries = copy_entries(&snapshot.entries, 0)?;
        owner.revision = snapshot.revision;
        owner.tick = snapshot.tick;
        owner.next_id = snapshot.next_id;
        owner.total_count = total_count;
        Ok(owner)
    }

    pub fn try_snapshot(&self) -> Result<GroundItemsSnapshot, GroundItemError> {
        Ok(GroundItemsSnapshot {
            revision: self.revision,
            tick: self.tick,
            next_id: self.next_id,
            entries: copy_entries(&self.entries, 0)?,
        })
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn tick(&self) -> u64 {
        self.tick
    }
    pub fn next_id(&self) -> u64 {
        self.next_id
    }
    pub fn items(&self) -> &[GroundItem] {
        &self.entries
    }
    pub fn total_count(&self) -> u64 {
        self.total_count
    }

    /// One exact caller-owned logical interval. This changes no item revision.
    pub fn advance_tick(&mut self, next: u64) -> Result<(), GroundItemError> {
        self.prepare_tick(next)?.commit();
        Ok(())
    }
    pub fn prepare_tick(&mut self, next: u64) -> Result<PreparedGroundTick<'_>, GroundItemError> {
        let expected = self
            .tick
            .checked_add(1)
            .ok_or(GroundItemError::TickOverflow)?;
        if next != expected {
            return Err(GroundItemError::UnexpectedTick {
                expected,
                supplied: next,
            });
        }
        Ok(PreparedGroundTick {
            tick: &mut self.tick,
            next,
        })
    }

    /// Stage exactly one interval and at most two takes in caller-supplied order.
    /// The caller owns stable participant order; no sorting or actor authority is
    /// supplied here. Repeated IDs observe the preceding staged remainder.
    /// BeforeTick checks delay at the current tick; AfterTick at next_tick.
    ///
    /// Error precedence is batch length, tick overflow/exact-next, stale revision,
    /// whole-batch revision overflow, candidate allocation, then each request in
    /// slice order: ID, existence, exact stack, nonzero amount, sufficient count,
    /// delay, stack construction and total-count subtraction. In particular this
    /// is not the error precedence of sequential prepare_take calls.
    ///
    /// Zero takes still validate tick/revision and allocate the bounded candidate;
    /// commit advances only tick, even at revision u64::MAX. Every successful
    /// take advances revision once. Failure or dropping preparation changes no
    /// owner state. All fallible work finishes before the allocation-free commit.
    pub fn prepare_tick_with_takes(
        &mut self,
        next_tick: u64,
        expected_revision: u64,
        takes: &[GroundTakeRequest],
        timing: GroundTakeTiming,
    ) -> Result<PreparedGroundTickWithTakes<'_>, GroundTickBatchError> {
        if takes.len() > 2 {
            return Err(GroundTickBatchError::TooManyTakes);
        }
        let expected_tick = self
            .tick
            .checked_add(1)
            .ok_or(GroundItemError::TickOverflow)?;
        if next_tick != expected_tick {
            return Err(GroundItemError::UnexpectedTick {
                expected: expected_tick,
                supplied: next_tick,
            }
            .into());
        }
        if expected_revision != self.revision {
            return Err(GroundItemError::StaleRevision {
                expected: expected_revision,
                actual: self.revision,
            }
            .into());
        }
        let revision = self
            .revision
            .checked_add(takes.len() as u64)
            .ok_or(GroundItemError::RevisionOverflow)?;
        let now = match timing {
            GroundTakeTiming::BeforeTick => self.tick,
            GroundTakeTiming::AfterTick => next_tick,
        };
        let mut candidate = copy_entries(&self.entries, 0)?;
        let mut total_count = self.total_count;
        let mut changes = [None; 2];
        for (slot, request) in takes.iter().enumerate() {
            if request.id == 0 {
                return Err(GroundItemError::InvalidId.into());
            }
            let index = candidate
                .binary_search_by_key(&request.id, |entry| entry.id)
                .map_err(|_| GroundItemError::MissingItem)?;
            let before = candidate[index];
            if before.stack != request.expected_stack {
                return Err(GroundItemError::StackChanged.into());
            }
            if request.amount == 0 {
                return Err(GroundItemError::ZeroAmount.into());
            }
            if request.amount > before.stack.count() {
                return Err(GroundItemError::InsufficientCount {
                    requested: request.amount,
                    available: before.stack.count(),
                }
                .into());
            }
            if now < before.available_at {
                return Err(GroundItemError::PickupDelayed {
                    now,
                    available_at: before.available_at,
                }
                .into());
            }
            let removed = before
                .stack
                .with_count(request.amount)
                .map_err(GroundItemError::Inventory)?;
            let remaining = before
                .stack
                .count()
                .checked_sub(request.amount)
                .ok_or(GroundItemError::CountUnderflow)?;
            let after = if remaining == 0 {
                None
            } else {
                Some(GroundItem {
                    stack: before
                        .stack
                        .with_count(remaining)
                        .map_err(GroundItemError::Inventory)?,
                    ..before
                })
            };
            total_count = total_count
                .checked_sub(u64::from(request.amount))
                .ok_or(GroundItemError::CountUnderflow)?;
            match after {
                Some(entry) => candidate[index] = entry,
                None => {
                    candidate.remove(index);
                }
            }
            changes[slot] = Some(GroundChange::Taken {
                before,
                removed,
                after,
            });
        }
        Ok(PreparedGroundTickWithTakes {
            owner: self,
            candidate,
            tick: next_tick,
            revision,
            total_count,
            changes,
        })
    }

    fn next_revision(&self, expected: u64) -> Result<u64, GroundItemError> {
        if expected != self.revision {
            return Err(GroundItemError::StaleRevision {
                expected,
                actual: self.revision,
            });
        }
        self.revision
            .checked_add(1)
            .ok_or(GroundItemError::RevisionOverflow)
    }

    pub fn prepare_spawn(
        &mut self,
        expected_revision: u64,
        position: BlockPos,
        stack: Stack,
        pickup_delay: u64,
    ) -> Result<PreparedGroundChange<'_>, GroundItemError> {
        let revision = self.next_revision(expected_revision)?;
        if self.entries.len() >= self.maximum_items {
            return Err(GroundItemError::ItemCapacity);
        }
        let next_id = self
            .next_id
            .checked_add(1)
            .ok_or(GroundItemError::IdOverflow)?;
        let available_at = self
            .tick
            .checked_add(pickup_delay)
            .ok_or(GroundItemError::AvailabilityOverflow)?;
        let total_count = self
            .total_count
            .checked_add(u64::from(stack.count()))
            .ok_or(GroundItemError::CountOverflow)?;
        if total_count > self.maximum_total_count {
            return Err(GroundItemError::CountCapacity);
        }
        let entry = GroundItem {
            id: self.next_id,
            position,
            stack,
            available_at,
        };
        let mut candidate = copy_entries(&self.entries, 1)?;
        candidate.push(entry);
        Ok(PreparedGroundChange {
            owner: self,
            candidate,
            revision,
            next_id,
            total_count,
            change: GroundChange::Spawned(entry),
        })
    }

    /// Reach, player identity and insertion capacity belong to the composing
    /// caller. Exact captured ID/stack and the owned clock are checked here.
    pub fn prepare_take(
        &mut self,
        expected_revision: u64,
        id: u64,
        expected_stack: Stack,
        amount: u32,
    ) -> Result<PreparedGroundChange<'_>, GroundItemError> {
        let revision = self.next_revision(expected_revision)?;
        if id == 0 {
            return Err(GroundItemError::InvalidId);
        }
        let index = self
            .entries
            .binary_search_by_key(&id, |entry| entry.id)
            .map_err(|_| GroundItemError::MissingItem)?;
        let before = self.entries[index];
        if before.stack != expected_stack {
            return Err(GroundItemError::StackChanged);
        }
        if amount == 0 {
            return Err(GroundItemError::ZeroAmount);
        }
        if amount > before.stack.count() {
            return Err(GroundItemError::InsufficientCount {
                requested: amount,
                available: before.stack.count(),
            });
        }
        if self.tick < before.available_at {
            return Err(GroundItemError::PickupDelayed {
                now: self.tick,
                available_at: before.available_at,
            });
        }
        let removed = before
            .stack
            .with_count(amount)
            .map_err(GroundItemError::Inventory)?;
        let remaining = before.stack.count() - amount;
        let after = if remaining == 0 {
            None
        } else {
            Some(GroundItem {
                stack: before
                    .stack
                    .with_count(remaining)
                    .map_err(GroundItemError::Inventory)?,
                ..before
            })
        };
        let total_count = self
            .total_count
            .checked_sub(u64::from(amount))
            .ok_or(GroundItemError::CountUnderflow)?;
        let mut candidate = copy_entries(&self.entries, 0)?;
        match after {
            Some(entry) => candidate[index] = entry,
            None => {
                candidate.remove(index);
            }
        }
        let next_id = self.next_id;
        Ok(PreparedGroundChange {
            owner: self,
            candidate,
            revision,
            next_id,
            total_count,
            change: GroundChange::Taken {
                before,
                removed,
                after,
            },
        })
    }
}

fn copy_entries(entries: &[GroundItem], extra: usize) -> Result<Vec<GroundItem>, GroundItemError> {
    let capacity = entries
        .len()
        .checked_add(extra)
        .ok_or(GroundItemError::ItemCapacity)?;
    if capacity > MAXIMUM_DROPPED_ITEMS {
        return Err(GroundItemError::ItemCapacity);
    }
    let mut copy = Vec::new();
    copy.try_reserve_exact(capacity)
        .map_err(|_| GroundItemError::AllocationCapacity)?;
    copy.extend_from_slice(entries);
    Ok(copy)
}

#[must_use = "admit output and the paired custody transaction before commit, or drop unchanged"]
#[derive(Debug)]
pub struct PreparedGroundChange<'a> {
    owner: &'a mut GroundItems,
    candidate: Vec<GroundItem>,
    revision: u64,
    next_id: u64,
    total_count: u64,
    change: GroundChange,
}
// Authored retained-value ceilings; referenced Vec storage is bounded separately
// by MAXIMUM_DROPPED_ITEMS. These are not process or allocator peak claims.
const _: () = assert!(core::mem::size_of::<GroundItem>() <= 64);
const _: () = assert!(core::mem::size_of::<GroundItemsSnapshot>() <= 64);
const _: () = assert!(core::mem::size_of::<PreparedGroundChange<'static>>() <= 256);
impl PreparedGroundChange<'_> {
    pub fn change(&self) -> GroundChange {
        self.change
    }
    pub fn preview(&self) -> &[GroundItem] {
        &self.candidate
    }
    /// No allocation, callbacks or validation remain after publication begins.
    pub fn commit(self) -> GroundChange {
        self.owner.entries = self.candidate;
        self.owner.revision = self.revision;
        self.owner.next_id = self.next_id;
        self.owner.total_count = self.total_count;
        self.change
    }
}
