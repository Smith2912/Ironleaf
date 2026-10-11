//! Original inventory policy: caller-selected bounds and opaque item identities.

/// Internal identity only; not a vanilla item registry number or metadata schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stack {
    item: ItemId,
    count: u32,
}

impl Stack {
    pub fn new(item: ItemId, count: u32) -> Result<Self, InventoryError> {
        if count == 0 {
            return Err(InventoryError::ZeroCount);
        }
        Ok(Self { item, count })
    }
    pub fn item(self) -> ItemId {
        self.item
    }
    pub fn count(self) -> u32 {
        self.count
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryError {
    SlotCapacity,
    AllocationCapacity,
    InvalidCountLimit,
    SlotOutOfBounds,
    ZeroCount,
    SameSlot,
    EmptySource,
    InsufficientCount,
    ItemMismatch,
    CountOverflow,
    CountCapacity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransferEvent {
    pub source: usize,
    pub destination: usize,
    pub item: ItemId,
    pub count: u32,
    pub source_after: Option<Stack>,
    pub destination_after: Stack,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inventory {
    slots: Vec<Option<Stack>>,
    max_count: u32,
}

impl Inventory {
    /// Count limits are original caller policy, with no guessed vanilla limits.
    pub fn new(
        slot_count: usize,
        max_slots: usize,
        max_count: u32,
    ) -> Result<Self, InventoryError> {
        if slot_count > max_slots {
            return Err(InventoryError::SlotCapacity);
        }
        if max_count == 0 {
            return Err(InventoryError::InvalidCountLimit);
        }
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(slot_count)
            .map_err(|_| InventoryError::AllocationCapacity)?;
        slots.resize(slot_count, None);
        Ok(Self { slots, max_count })
    }

    pub fn slots(&self) -> &[Option<Stack>] {
        &self.slots
    }
    pub fn max_count(&self) -> u32 {
        self.max_count
    }

    /// Explicit caller-owned initialization/replacement, not an item creation rule.
    pub fn set_slot(
        &mut self,
        slot: usize,
        stack: Option<Stack>,
    ) -> Result<Option<Stack>, InventoryError> {
        let target = self
            .slots
            .get_mut(slot)
            .ok_or(InventoryError::SlotOutOfBounds)?;
        if stack.is_some_and(|value| value.count > self.max_count) {
            return Err(InventoryError::CountCapacity);
        }
        Ok(std::mem::replace(target, stack))
    }

    /// Validates both resulting slots before committing either. Errors change no
    /// slots; success conserves the requested item's total count exactly.
    pub fn transfer(
        &mut self,
        source: usize,
        destination: usize,
        count: u32,
    ) -> Result<TransferEvent, InventoryError> {
        let source_stack = *self
            .slots
            .get(source)
            .ok_or(InventoryError::SlotOutOfBounds)?;
        let destination_stack = *self
            .slots
            .get(destination)
            .ok_or(InventoryError::SlotOutOfBounds)?;
        if source == destination {
            return Err(InventoryError::SameSlot);
        }
        if count == 0 {
            return Err(InventoryError::ZeroCount);
        }
        let source_stack = source_stack.ok_or(InventoryError::EmptySource)?;
        let remaining = source_stack
            .count
            .checked_sub(count)
            .ok_or(InventoryError::InsufficientCount)?;
        let destination_count = match destination_stack {
            Some(stack) => {
                if stack.item != source_stack.item {
                    return Err(InventoryError::ItemMismatch);
                }
                stack
                    .count
                    .checked_add(count)
                    .ok_or(InventoryError::CountOverflow)?
            }
            None => count,
        };
        if destination_count > self.max_count {
            return Err(InventoryError::CountCapacity);
        }
        let source_after = if remaining == 0 {
            None
        } else {
            Some(Stack {
                item: source_stack.item,
                count: remaining,
            })
        };
        let destination_after = Stack {
            item: source_stack.item,
            count: destination_count,
        };
        self.slots[source] = source_after;
        self.slots[destination] = Some(destination_after);
        Ok(TransferEvent {
            source,
            destination,
            item: source_stack.item,
            count,
            source_after,
            destination_after,
        })
    }
}
