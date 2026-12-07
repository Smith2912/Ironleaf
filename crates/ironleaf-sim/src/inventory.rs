//! Original inventory policy: caller-selected bounds and opaque item identities.

/// Internal identity only; not a vanilla item registry number or metadata schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemId(pub u32);

/// Original bounded wear custody, not an item catalogue or a wire component.
/// Exhausted tools are absent; no valid retained state has damage == maximum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolWear {
    damage: u32,
    maximum: u32,
}

impl ToolWear {
    pub fn new(damage: u32, maximum: u32) -> Result<Self, InventoryError> {
        if maximum == 0 || damage >= maximum {
            return Err(InventoryError::InvalidToolWear);
        }
        Ok(Self { damage, maximum })
    }
    pub fn damage(self) -> u32 {
        self.damage
    }
    pub fn maximum(self) -> u32 {
        self.maximum
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stack {
    item: ItemId,
    count: u32,
    wear: Option<ToolWear>,
}

impl Stack {
    pub fn new(item: ItemId, count: u32) -> Result<Self, InventoryError> {
        if count == 0 {
            return Err(InventoryError::ZeroCount);
        }
        Ok(Self {
            item,
            count,
            wear: None,
        })
    }
    pub fn tool(item: ItemId, wear: ToolWear) -> Self {
        Self {
            item,
            count: 1,
            wear: Some(wear),
        }
    }
    pub fn item(self) -> ItemId {
        self.item
    }
    pub fn count(self) -> u32 {
        self.count
    }
    pub fn wear(self) -> Option<ToolWear> {
        self.wear
    }
    pub fn with_count(self, count: u32) -> Result<Self, InventoryError> {
        if count == 0 {
            return Err(InventoryError::ZeroCount);
        }
        if self.wear.is_some() && count != 1 {
            return Err(InventoryError::ToolCountCapacity);
        }
        Ok(Self { count, ..self })
    }
    /// Complete merge compatibility; equal tools still have capacity one.
    pub fn same_item(self, other: Self) -> bool {
        self.item == other.item && self.wear == other.wear
    }
    pub fn effective_max_count(self, global: u32) -> u32 {
        if self.wear.is_some() { 1 } else { global }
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
    InvalidToolWear,
    ToolCountCapacity,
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
        match stack {
            Some(value) if value.count > value.effective_max_count(self.max_count) => {
                return Err(if value.wear.is_some() {
                    InventoryError::ToolCountCapacity
                } else {
                    InventoryError::CountCapacity
                });
            }
            _ => {}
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
                if !stack.same_item(source_stack) {
                    return Err(InventoryError::ItemMismatch);
                }
                stack
                    .count
                    .checked_add(count)
                    .ok_or(InventoryError::CountOverflow)?
            }
            None => count,
        };
        if destination_count > source_stack.effective_max_count(self.max_count) {
            return Err(if source_stack.wear.is_some() {
                InventoryError::ToolCountCapacity
            } else {
                InventoryError::CountCapacity
            });
        }
        let source_after = if remaining == 0 {
            None
        } else {
            Some(source_stack.with_count(remaining)?)
        };
        let destination_after = source_stack.with_count(destination_count)?;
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

/// Absolute staging bound for the original cursor transaction model.
pub const MAXIMUM_TRANSACTION_SLOTS: usize = 256;

/// Owned slot roles are independent of automatic storage destinations.
/// Crafting inputs hold items only; no recipe or result behavior is implied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventorySlotRole {
    Hotbar,
    Storage,
    CraftingInput,
    Offhand,
}

/// Explicit ordinary storage, its hotbar subset, and optional auxiliary custody.
/// Armor, crafting results and dropped items are never owned by this layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventoryLayout {
    slot_count: usize,
    storage_start: usize,
    storage_end: usize,
    hotbar_start: usize,
    hotbar_end: usize,
    crafting_start: usize,
    crafting_end: usize,
    offhand: Option<usize>,
}

impl InventoryLayout {
    pub fn new(
        slot_count: usize,
        storage: std::ops::Range<usize>,
        hotbar: std::ops::Range<usize>,
    ) -> Result<Self, InventoryTransactionError> {
        if slot_count > MAXIMUM_TRANSACTION_SLOTS
            || storage.start >= storage.end
            || storage.end > slot_count
            || hotbar.start >= hotbar.end
            || hotbar.start < storage.start
            || hotbar.end > storage.end
        {
            return Err(InventoryTransactionError::InvalidLayout);
        }
        Ok(Self {
            slot_count,
            storage_start: storage.start,
            storage_end: storage.end,
            hotbar_start: hotbar.start,
            hotbar_end: hotbar.end,
            crafting_start: 0,
            crafting_end: 0,
            offhand: None,
        })
    }

    /// Controlled player model: hotbar 0..9, remaining storage 9..36.
    pub fn player_storage() -> Self {
        Self {
            slot_count: 36,
            storage_start: 0,
            storage_end: 36,
            hotbar_start: 0,
            hotbar_end: 9,
            crafting_start: 0,
            crafting_end: 0,
            offhand: None,
        }
    }

    /// Original player custody: storage0..36, four inputs36..40, offhand40.
    /// Automatic routing remains restricted to the original 36 storage slots.
    pub fn player_custody() -> Self {
        Self {
            slot_count: 41,
            crafting_start: 36,
            crafting_end: 40,
            offhand: Some(40),
            ..Self::player_storage()
        }
    }

    /// Add disjoint auxiliary roles to an already validated bounded layout.
    /// The ordinary storage and hotbar ranges are unchanged.
    pub fn with_auxiliary_roles(
        self,
        crafting_inputs: std::ops::Range<usize>,
        offhand: usize,
    ) -> Result<Self, InventoryTransactionError> {
        if crafting_inputs.start >= crafting_inputs.end
            || crafting_inputs.end > self.slot_count
            || (crafting_inputs.start < self.storage_end
                && crafting_inputs.end > self.storage_start)
            || offhand >= self.slot_count
            || self.ordinary_storage().contains(&offhand)
            || crafting_inputs.contains(&offhand)
        {
            return Err(InventoryTransactionError::InvalidLayout);
        }
        Ok(Self {
            crafting_start: crafting_inputs.start,
            crafting_end: crafting_inputs.end,
            offhand: Some(offhand),
            ..self
        })
    }

    pub fn slot_count(self) -> usize {
        self.slot_count
    }

    pub fn ordinary_storage(self) -> std::ops::Range<usize> {
        self.storage_start..self.storage_end
    }

    pub fn crafting_inputs(self) -> std::ops::Range<usize> {
        self.crafting_start..self.crafting_end
    }

    pub fn offhand_slot(self) -> Option<usize> {
        self.offhand
    }

    pub fn role(self, slot: usize) -> Option<InventorySlotRole> {
        if (self.hotbar_start..self.hotbar_end).contains(&slot) {
            Some(InventorySlotRole::Hotbar)
        } else if self.ordinary_storage().contains(&slot) {
            Some(InventorySlotRole::Storage)
        } else if self.crafting_inputs().contains(&slot) {
            Some(InventorySlotRole::CraftingInput)
        } else if self.offhand == Some(slot) {
            Some(InventorySlotRole::Offhand)
        } else {
            None
        }
    }

    /// Fixed player-custody mapping; legacy player_menu_slot stays storage-only.
    pub fn player_custody_slot(slot: i16) -> Result<usize, InventoryTransactionError> {
        match slot {
            1..=4 => Ok(36 + (slot - 1) as usize),
            45 => Ok(40),
            _ => Self::player_menu_slot(slot),
        }
    }

    pub fn player_custody_menu_index(slot: usize) -> Result<i16, InventoryTransactionError> {
        match slot {
            0..=8 => Ok((slot + 36) as i16),
            9..=35 => Ok(slot as i16),
            36..=39 => Ok((slot - 35) as i16),
            40 => Ok(45),
            _ => Err(InventoryTransactionError::UnsupportedSlot),
        }
    }

    /// Finite player-menu mapping used by the controlled host. Slots 0..8
    /// (crafting/equipment), 45 (offhand) and outside/drop targets are unsupported.
    pub fn player_menu_slot(slot: i16) -> Result<usize, InventoryTransactionError> {
        match slot {
            9..=35 => Ok(slot as usize),
            36..=44 => Ok((slot - 36) as usize),
            _ => Err(InventoryTransactionError::UnsupportedSlot),
        }
    }

    fn admits(self, slot: usize) -> bool {
        self.role(slot).is_some()
    }

    pub fn hotbar_slot(self, index: usize) -> Result<usize, InventoryTransactionError> {
        let slot = self
            .hotbar_start
            .checked_add(index)
            .ok_or(InventoryTransactionError::UnsupportedSlot)?;
        if slot >= self.hotbar_end {
            return Err(InventoryTransactionError::UnsupportedSlot);
        }
        Ok(slot)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickButton {
    Left,
    Right,
}

/// Original controlled distribution policy, not a universal 26.3 drag contract.
/// Capacity-clipped portions remain on the cursor and are never redistributed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistributionPolicy {
    /// Initial cursor count divided by the number of targets, rounded down.
    EvenEach,
    /// One item to each eligible target.
    OneEach,
}

/// Direction through the original logical player-menu collection order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionDirection {
    Forward,
    Reverse,
}

/// Unique internal destinations, bounded independently of any wire slot format.
/// All bits are validated against the admitted storage layout during prepare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DistributionTargets([u64; 4]);

impl DistributionTargets {
    pub const EMPTY: Self = Self([0; 4]);

    pub const fn from_mask(mask: [u64; 4]) -> Self {
        Self(mask)
    }

    pub const fn mask(self) -> [u64; 4] {
        self.0
    }

    pub fn len(self) -> u32 {
        self.0.iter().map(|word| word.count_ones()).sum()
    }

    pub fn is_empty(self) -> bool {
        self.0 == [0; 4]
    }

    pub fn contains(self, slot: usize) -> bool {
        slot < MAXIMUM_TRANSACTION_SLOTS && self.0[slot / 64] & (1u64 << (slot % 64)) != 0
    }

    /// Returns whether a new target was added. Repeating a target cannot add a
    /// second share; hosts may choose to refuse duplicate gesture messages.
    pub fn insert(&mut self, slot: usize) -> Result<bool, InventoryTransactionError> {
        if slot >= MAXIMUM_TRANSACTION_SLOTS {
            return Err(InventoryTransactionError::UnsupportedSlot);
        }
        let word = &mut self.0[slot / 64];
        let bit = 1u64 << (slot % 64);
        let added = *word & bit == 0;
        *word |= bit;
        Ok(added)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryAction {
    Click {
        slot: usize,
        button: ClickButton,
    },
    /// Move into the other storage group, merging before filling empty slots.
    /// Cursor custody is unchanged; equipment and crafting are excluded.
    QuickMove {
        slot: usize,
    },
    SwapHotbar {
        slot: usize,
        hotbar: usize,
    },
    /// Swap owned custody with offhand; no use/equipment effect is performed.
    SwapOffhand {
        slot: usize,
    },
    /// One atomic candidate across every destination and the remaining cursor.
    Distribute {
        targets: DistributionTargets,
        policy: DistributionPolicy,
    },
    /// Collect compatible owned stacks into an existing cursor. Owned inputs
    /// and offhand are plain custody here: no recipe or equipment callbacks.
    CollectToCursor {
        slot: usize,
        direction: CollectionDirection,
    },
    /// Also used on disconnect. Failure retains the live cursor and inventory.
    Close,
}

/// Source of a trusted positive extraction, separate from ordinary menu actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventorySource {
    Slot(usize),
    Cursor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventoryExtraction {
    pub source: InventorySource,
    pub expected_stack: Stack,
    pub count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryTransactionError {
    InvalidLayout,
    InventoryShape,
    StagingLimit,
    AllocationCapacity,
    UnsupportedSlot,
    StaleRevision {
        expected: u64,
        actual: u64,
    },
    RevisionOverflow,
    CursorReturnCapacity,
    CursorCountCapacity,
    EmptyCursor,
    DistributionTargetCount,
    IneligibleDistributionTarget,
    CraftingReturnCapacity,
    EmptyExtractionSource,
    ExtractionStackChanged {
        expected: Stack,
        actual: Option<Stack>,
    },
    InvalidExtractionCount {
        requested: u32,
        available: u32,
    },
}

/// Cursor custody is separate from Inventory so existing placement/debit owners
/// retain the same storage model. The caller must retain both on disconnect if
/// a close cannot return the cursor; discarding this owner would discard items.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InventorySession {
    revision: u64,
    cursor: Option<Stack>,
    origin: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipeTakeError {
    Transaction(InventoryTransactionError),
    Recipe(crate::crafting::CraftError),
    GridRole,
    UnmappedInput,
    CursorItem,
    OutputCapacity,
    Inventory(InventoryError),
}

#[must_use = "encode/admit complete grid and cursor output before commit, or discard unchanged"]
pub struct PreparedRecipeTake<'a> {
    prepared: PreparedInventoryTransaction<'a>,
    matched: crate::crafting::MatchedRecipe,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecipeTakeReport {
    pub transaction: InventoryTransactionReport,
    pub matched: crate::crafting::MatchedRecipe,
}
impl PreparedRecipeTake<'_> {
    pub fn inventory(&self) -> &Inventory {
        self.prepared.inventory()
    }
    pub fn cursor(&self) -> Option<Stack> {
        self.prepared.cursor()
    }
    pub fn revision(&self) -> u64 {
        self.prepared.revision()
    }
    pub fn matched(&self) -> crate::crafting::MatchedRecipe {
        self.matched
    }
    pub fn commit(self) -> RecipeTakeReport {
        RecipeTakeReport {
            transaction: self.prepared.commit(),
            matched: self.matched,
        }
    }
}

/// Trusted external inventory effects stage their revision alongside the actual
/// resource transaction. This guard alone creates or moves no items.
#[must_use = "commit with the external custody transaction or discard unchanged"]
#[derive(Debug)]
pub struct PreparedInventoryRevision<'a> {
    owner: &'a mut InventorySession,
    revision: u64,
}
impl PreparedInventoryRevision<'_> {
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn commit(self) -> u64 {
        self.owner.revision = self.revision;
        self.revision
    }
}

impl InventorySession {
    /// One server-derived recipe result to the owned cursor. This supplies no
    /// table admission, actor/resource ledger or native menu/prediction authority.
    /// Hosts must compose those guards with this complete preencoded transaction.
    pub fn prepare_recipe_take<'a>(
        &'a mut self,
        inventory: &'a mut Inventory,
        layout: InventoryLayout,
        expected_revision: u64,
        spec: crate::crafting::RecipeTakeSpec,
        maximum_staged_slots: usize,
    ) -> Result<PreparedRecipeTake<'a>, RecipeTakeError> {
        let (mut candidate, revision) = self
            .stage_inventory(inventory, layout, expected_revision, maximum_staged_slots)
            .map_err(RecipeTakeError::Transaction)?;
        let grid = spec
            .grid
            .read(&candidate)
            .map_err(RecipeTakeError::Recipe)?;
        if spec
            .grid
            .slots
            .iter()
            .flatten()
            .any(|&slot| layout.role(slot) != Some(InventorySlotRole::CraftingInput))
        {
            return Err(RecipeTakeError::GridRole);
        }
        if layout
            .crafting_inputs()
            .any(|slot| !spec.grid.slots.contains(&Some(slot)) && candidate.slots[slot].is_some())
        {
            return Err(RecipeTakeError::UnmappedInput);
        }
        let matched = spec
            .items
            .match_grid_with_rules(grid, spec.rules)
            .map_err(RecipeTakeError::Recipe)?;
        let count = match self.cursor {
            None => matched.output.count(),
            Some(stack) if stack.same_item(matched.output) => stack
                .count()
                .checked_add(matched.output.count())
                .ok_or(RecipeTakeError::OutputCapacity)?,
            Some(_) => return Err(RecipeTakeError::CursorItem),
        };
        if count > matched.output.effective_max_count(inventory.max_count) {
            return Err(RecipeTakeError::OutputCapacity);
        }
        let cursor = Some(
            matched
                .output
                .with_count(count)
                .map_err(RecipeTakeError::Inventory)?,
        );
        for (index, consumed) in matched.consumed.iter().copied().enumerate() {
            if !consumed {
                continue;
            }
            let slot = spec.grid.slots[index].ok_or(RecipeTakeError::GridRole)?;
            let stack = candidate.slots[slot].ok_or(RecipeTakeError::GridRole)?;
            let remaining = if stack.count() == 1 {
                None
            } else {
                Some(
                    stack
                        .with_count(stack.count() - 1)
                        .map_err(RecipeTakeError::Inventory)?,
                )
            };
            candidate
                .set_slot(slot, remaining)
                .map_err(RecipeTakeError::Inventory)?;
        }
        let origin = if self.cursor.is_some() {
            self.origin
        } else {
            None
        };
        Ok(PreparedRecipeTake {
            prepared: PreparedInventoryTransaction {
                session: self,
                inventory,
                candidate,
                cursor,
                origin,
                revision,
            },
            matched,
        })
    }
    pub fn new() -> Self {
        Self::default()
    }

    /// Trusted restored cursor custody. Host policy validates item/count and
    /// storage coherence before admitting this owner; no items are synthesized.
    pub fn with_cursor(cursor: Option<Stack>) -> Self {
        Self {
            cursor,
            ..Self::default()
        }
    }

    /// Trusted caller-owned sequence restoration with an initially empty cursor.
    pub fn at_revision(revision: u64) -> Self {
        Self {
            revision,
            ..Self::default()
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn cursor(&self) -> Option<Stack> {
        self.cursor
    }

    /// Trusted host hook for an already admitted external inventory mutation
    /// (for example placement debit). Preserves cursor custody. The host must
    /// preflight revision overflow before committing that external operation.
    pub fn advance_revision(
        &mut self,
        expected_revision: u64,
    ) -> Result<u64, InventoryTransactionError> {
        Ok(self.prepare_external_revision(expected_revision)?.commit())
    }
    pub fn prepare_external_revision(
        &mut self,
        expected_revision: u64,
    ) -> Result<PreparedInventoryRevision<'_>, InventoryTransactionError> {
        if expected_revision != self.revision {
            return Err(InventoryTransactionError::StaleRevision {
                expected: expected_revision,
                actual: self.revision,
            });
        }
        let revision = self
            .revision
            .checked_add(1)
            .ok_or(InventoryTransactionError::RevisionOverflow)?;
        Ok(PreparedInventoryRevision {
            owner: self,
            revision,
        })
    }

    fn stage_inventory(
        &self,
        inventory: &Inventory,
        layout: InventoryLayout,
        expected_revision: u64,
        maximum_staged_slots: usize,
    ) -> Result<(Inventory, u64), InventoryTransactionError> {
        if expected_revision != self.revision {
            return Err(InventoryTransactionError::StaleRevision {
                expected: expected_revision,
                actual: self.revision,
            });
        }
        if inventory.slots.len() != layout.slot_count {
            return Err(InventoryTransactionError::InventoryShape);
        }
        if self
            .cursor
            .is_some_and(|stack| stack.count > stack.effective_max_count(inventory.max_count))
        {
            return Err(InventoryTransactionError::CursorCountCapacity);
        }
        if maximum_staged_slots > MAXIMUM_TRANSACTION_SLOTS
            || inventory.slots.len() > maximum_staged_slots
        {
            return Err(InventoryTransactionError::StagingLimit);
        }
        let revision = self
            .revision
            .checked_add(1)
            .ok_or(InventoryTransactionError::RevisionOverflow)?;
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(inventory.slots.len())
            .map_err(|_| InventoryTransactionError::AllocationCapacity)?;
        slots.extend_from_slice(&inventory.slots);
        Ok((
            Inventory {
                slots,
                max_count: inventory.max_count,
            },
            revision,
        ))
    }

    /// Prepare an exact positive removal for a trusted composing owner. The
    /// removed stack must be retained and published with its destination; this
    /// primitive alone grants no drop, item destruction or network authority.
    pub fn prepare_extraction<'a>(
        &'a mut self,
        inventory: &'a mut Inventory,
        layout: InventoryLayout,
        expected_menu_revision: u64,
        extraction: InventoryExtraction,
        maximum_staged_slots: usize,
    ) -> Result<PreparedInventoryExtraction<'a>, InventoryTransactionError> {
        let (mut candidate, revision) = self.stage_inventory(
            inventory,
            layout,
            expected_menu_revision,
            maximum_staged_slots,
        )?;
        let actual = match extraction.source {
            InventorySource::Slot(slot) => {
                if !layout.admits(slot) {
                    return Err(InventoryTransactionError::UnsupportedSlot);
                }
                candidate.slots[slot]
            }
            InventorySource::Cursor => self.cursor,
        };
        let source = actual.ok_or(InventoryTransactionError::EmptyExtractionSource)?;
        if source != extraction.expected_stack {
            return Err(InventoryTransactionError::ExtractionStackChanged {
                expected: extraction.expected_stack,
                actual,
            });
        }
        if extraction.count == 0 || extraction.count > source.count {
            return Err(InventoryTransactionError::InvalidExtractionCount {
                requested: extraction.count,
                available: source.count,
            });
        }
        let removed = Stack {
            count: extraction.count,
            ..source
        };
        let after = remaining(source, source.count - extraction.count);
        let mut cursor = self.cursor;
        let mut origin = self.origin;
        match extraction.source {
            InventorySource::Slot(slot) => candidate.slots[slot] = after,
            InventorySource::Cursor => {
                cursor = after;
                if cursor.is_none() {
                    origin = None;
                }
            }
        }
        Ok(PreparedInventoryExtraction {
            prepared: PreparedInventoryTransaction {
                session: self,
                inventory,
                candidate,
                cursor,
                origin,
                revision,
            },
            removed,
        })
    }

    /// Stages all fallible work without changing either live owner. The guard
    /// holds exclusive borrows until commit or discard. Encode and reserve the
    /// complete preview output before commit; a rejected output simply drops it.
    /// Every accepted command advances revision, including a valid no-op, so an
    /// old command cannot later acquire a different meaning through replay.
    pub fn prepare<'a>(
        &'a mut self,
        inventory: &'a mut Inventory,
        layout: InventoryLayout,
        expected_revision: u64,
        action: InventoryAction,
        maximum_staged_slots: usize,
    ) -> Result<PreparedInventoryTransaction<'a>, InventoryTransactionError> {
        let (mut candidate, revision) =
            self.stage_inventory(inventory, layout, expected_revision, maximum_staged_slots)?;
        let mut cursor = self.cursor;
        let mut origin = self.origin;
        match action {
            InventoryAction::Click { slot, button } => {
                if !layout.admits(slot) {
                    return Err(InventoryTransactionError::UnsupportedSlot);
                }
                click(&mut candidate, &mut cursor, &mut origin, slot, button);
            }
            InventoryAction::QuickMove { slot } => {
                quick_move(&mut candidate, layout, slot)?;
            }
            InventoryAction::SwapHotbar { slot, hotbar } => {
                if !layout.admits(slot) {
                    return Err(InventoryTransactionError::UnsupportedSlot);
                }
                candidate.slots.swap(slot, layout.hotbar_slot(hotbar)?);
            }
            InventoryAction::SwapOffhand { slot } => {
                if !layout.admits(slot) {
                    return Err(InventoryTransactionError::UnsupportedSlot);
                }
                let offhand = layout
                    .offhand
                    .ok_or(InventoryTransactionError::UnsupportedSlot)?;
                candidate.slots.swap(slot, offhand);
            }
            InventoryAction::Distribute { targets, policy } => {
                distribute(
                    &mut candidate,
                    &mut cursor,
                    &mut origin,
                    layout,
                    targets,
                    policy,
                )?;
            }
            InventoryAction::CollectToCursor { slot, direction } => {
                if !layout.admits(slot) {
                    return Err(InventoryTransactionError::UnsupportedSlot);
                }
                collect_to_cursor(&mut candidate, &mut cursor, layout, slot, direction);
            }
            InventoryAction::Close => {
                return_cursor(&mut candidate, &mut cursor, &mut origin, layout)?;
                for slot in layout.crafting_inputs() {
                    if let Some(mut carried) = candidate.slots[slot] {
                        return_to_storage(&mut candidate, &mut carried, layout, None);
                        if carried.count != 0 {
                            return Err(InventoryTransactionError::CraftingReturnCapacity);
                        }
                        candidate.slots[slot] = None;
                    }
                }
            }
        }
        Ok(PreparedInventoryTransaction {
            session: self,
            inventory,
            candidate,
            cursor,
            origin,
            revision,
        })
    }
}

#[must_use = "encode/admit the preview, then commit, or discard without mutation"]
#[derive(Debug)]
pub struct PreparedInventoryTransaction<'a> {
    session: &'a mut InventorySession,
    inventory: &'a mut Inventory,
    candidate: Inventory,
    cursor: Option<Stack>,
    origin: Option<usize>,
    revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventoryTransactionReport {
    pub revision: u64,
    pub cursor: Option<Stack>,
}

#[must_use = "retain removed custody and admit its paired destination before commit"]
#[derive(Debug)]
pub struct PreparedInventoryExtraction<'a> {
    prepared: PreparedInventoryTransaction<'a>,
    removed: Stack,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventoryExtractionReport {
    pub transaction: InventoryTransactionReport,
    pub removed: Stack,
}

impl PreparedInventoryExtraction<'_> {
    pub fn inventory(&self) -> &Inventory {
        self.prepared.inventory()
    }
    pub fn cursor(&self) -> Option<Stack> {
        self.prepared.cursor()
    }
    pub fn removed(&self) -> Stack {
        self.removed
    }
    pub fn revision(&self) -> u64 {
        self.prepared.revision()
    }
    pub fn commit(self) -> InventoryExtractionReport {
        InventoryExtractionReport {
            transaction: self.prepared.commit(),
            removed: self.removed,
        }
    }
}

impl PreparedInventoryTransaction<'_> {
    pub fn inventory(&self) -> &Inventory {
        &self.candidate
    }

    pub fn cursor(&self) -> Option<Stack> {
        self.cursor
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// No allocation, callbacks or validation remain after output admission.
    pub fn commit(self) -> InventoryTransactionReport {
        *self.inventory = self.candidate;
        self.session.cursor = self.cursor;
        self.session.origin = self.origin;
        self.session.revision = self.revision;
        InventoryTransactionReport {
            revision: self.revision,
            cursor: self.cursor,
        }
    }
}

fn remaining(stack: Stack, count: u32) -> Option<Stack> {
    if count == 0 {
        None
    } else {
        Some(Stack { count, ..stack })
    }
}

fn collect_to_cursor(
    inventory: &mut Inventory,
    cursor: &mut Option<Stack>,
    layout: InventoryLayout,
    trigger: usize,
    direction: CollectionDirection,
) {
    let Some(mut carried) = *cursor else {
        return;
    };
    let maximum = carried.effective_max_count(inventory.max_count);
    // Every admitted owned role permits pickup in this original model. An
    // occupied trigger therefore does not collect, even if its item differs.
    if carried.count == maximum || inventory.slots[trigger].is_some() {
        return;
    }
    // These disjoint validated roles contain at most256 slots. This fixed
    // buffer adds no allocation, and does not mistake internal hotbar indices
    // for their later position in the player menu. No result/armor role exists.
    let mut order = [0usize; MAXIMUM_TRANSACTION_SLOTS];
    let mut length = 0;
    for slot in layout
        .crafting_inputs()
        .chain(
            layout
                .ordinary_storage()
                .filter(|slot| !(layout.hotbar_start..layout.hotbar_end).contains(slot)),
        )
        .chain(layout.hotbar_start..layout.hotbar_end)
        .chain(layout.offhand)
    {
        order[length] = slot;
        length += 1;
    }
    // Original controlled role policy: partial compatible sources precede full
    // sources. Arbitrary foreign slot/menu callbacks are not implemented.
    for full_sources in [false, true] {
        for index in 0..length {
            if carried.count == maximum {
                break;
            }
            let index = match direction {
                CollectionDirection::Forward => index,
                CollectionDirection::Reverse => length - 1 - index,
            };
            let slot = order[index];
            let Some(source) = inventory.slots[slot] else {
                continue;
            };
            if !source.same_item(carried)
                || (source.count == source.effective_max_count(inventory.max_count)) != full_sources
            {
                continue;
            }
            let moved = source.count.min(maximum - carried.count);
            carried.count += moved;
            inventory.slots[slot] = remaining(source, source.count - moved);
        }
    }
    *cursor = Some(carried);
}

fn quick_move(
    inventory: &mut Inventory,
    layout: InventoryLayout,
    source: usize,
) -> Result<(), InventoryTransactionError> {
    if !layout.admits(source) {
        return Err(InventoryTransactionError::UnsupportedSlot);
    }
    let Some(mut moving) = inventory.slots[source] else {
        return Ok(());
    };
    let source_role = layout.role(source);
    let regions: &[bool] = match source_role {
        Some(InventorySlotRole::Hotbar) => &[false],
        Some(InventorySlotRole::Storage) => &[true],
        Some(InventorySlotRole::CraftingInput | InventorySlotRole::Offhand) => &[false, true],
        None => return Err(InventoryTransactionError::UnsupportedSlot),
    };
    // Original controlled storage policy: ascending destinations, compatible
    // stacks before empty slots. Each pass is bounded by the admitted layout.
    for merge in [true, false] {
        for destination_is_hotbar in regions {
            for destination in layout.storage_start..layout.storage_end {
                if moving.count == 0 {
                    break;
                }
                let is_hotbar = (layout.hotbar_start..layout.hotbar_end).contains(&destination);
                if is_hotbar != *destination_is_hotbar {
                    continue;
                }
                let existing = inventory.slots[destination];
                let count = match existing {
                    Some(stack) if merge && stack.same_item(moving) => stack.count,
                    None if !merge => 0,
                    _ => continue,
                };
                let transferred = moving
                    .count
                    .min(moving.effective_max_count(inventory.max_count) - count);
                if transferred == 0 {
                    continue;
                }
                inventory.slots[destination] = Some(Stack {
                    count: count + transferred,
                    ..moving
                });
                moving.count -= transferred;
            }
        }
    }
    inventory.slots[source] = remaining(moving, moving.count);
    Ok(())
}

fn distribute(
    inventory: &mut Inventory,
    cursor: &mut Option<Stack>,
    origin: &mut Option<usize>,
    layout: InventoryLayout,
    targets: DistributionTargets,
    policy: DistributionPolicy,
) -> Result<(), InventoryTransactionError> {
    let carried = cursor.ok_or(InventoryTransactionError::EmptyCursor)?;
    let count = targets.len();
    if count == 0 || count > carried.count {
        return Err(InventoryTransactionError::DistributionTargetCount);
    }
    // Validate every target before changing the private candidate, including
    // bits beyond the inventory's shape or its owned slot roles.
    for slot in 0..MAXIMUM_TRANSACTION_SLOTS {
        if !targets.contains(slot) {
            continue;
        }
        if !layout.admits(slot) {
            return Err(InventoryTransactionError::UnsupportedSlot);
        }
        if inventory.slots[slot].is_some_and(|stack| {
            !stack.same_item(carried)
                || stack.count >= carried.effective_max_count(inventory.max_count)
        }) {
            return Err(InventoryTransactionError::IneligibleDistributionTarget);
        }
    }
    let portion = match policy {
        DistributionPolicy::EvenEach => carried.count / count,
        DistributionPolicy::OneEach => 1,
    };
    let mut left = carried.count;
    for slot in 0..inventory.slots.len() {
        if targets.contains(slot) {
            let existing = inventory.slots[slot].map_or(0, |stack| stack.count);
            let placed = portion.min(carried.effective_max_count(inventory.max_count) - existing);
            // portion * target_count <= initial carried count, so neither
            // clipping nor iteration order can overspend the cursor.
            left -= placed;
            inventory.slots[slot] = Some(Stack {
                count: existing + placed,
                ..carried
            });
        }
    }
    *cursor = remaining(carried, left);
    if cursor.is_none() {
        *origin = None;
    }
    Ok(())
}

fn click(
    inventory: &mut Inventory,
    cursor: &mut Option<Stack>,
    origin: &mut Option<usize>,
    slot: usize,
    button: ClickButton,
) {
    let target = inventory.slots[slot];
    match (*cursor, target) {
        (None, Some(stack)) => {
            let taken = match button {
                ClickButton::Left => stack.count,
                ClickButton::Right => stack.count / 2 + stack.count % 2,
            };
            *cursor = Some(Stack {
                count: taken,
                ..stack
            });
            *origin = Some(slot);
            inventory.slots[slot] = remaining(stack, stack.count - taken);
        }
        (Some(carried), None) => {
            let count = if button == ClickButton::Left {
                carried.count
            } else {
                1
            };
            inventory.slots[slot] = Some(Stack { count, ..carried });
            *cursor = remaining(carried, carried.count - count);
        }
        (Some(carried), Some(stack)) if carried.same_item(stack) => {
            let requested = if button == ClickButton::Left {
                carried.count
            } else {
                1
            };
            let count = requested.min(stack.effective_max_count(inventory.max_count) - stack.count);
            inventory.slots[slot] = Some(Stack {
                count: stack.count + count,
                ..stack
            });
            *cursor = remaining(carried, carried.count - count);
        }
        (Some(carried), Some(stack)) => {
            inventory.slots[slot] = Some(carried);
            *cursor = Some(stack);
            *origin = Some(slot);
        }
        (None, None) => {}
    }
    if cursor.is_none() {
        *origin = None;
    }
}

fn return_cursor(
    inventory: &mut Inventory,
    cursor: &mut Option<Stack>,
    origin: &mut Option<usize>,
    layout: InventoryLayout,
) -> Result<(), InventoryTransactionError> {
    let Some(mut carried) = *cursor else {
        return Ok(());
    };
    return_to_storage(inventory, &mut carried, layout, *origin);
    if carried.count != 0 {
        return Err(InventoryTransactionError::CursorReturnCapacity);
    }
    *cursor = None;
    *origin = None;
    Ok(())
}

fn return_to_storage(
    inventory: &mut Inventory,
    carried: &mut Stack,
    layout: InventoryLayout,
    origin: Option<usize>,
) {
    // An auxiliary pickup origin never becomes an automatic close destination.
    if let Some(slot) = origin.filter(|slot| layout.ordinary_storage().contains(slot)) {
        return_into(inventory, slot, carried);
    }
    for slot in layout.storage_start..layout.storage_end {
        if inventory.slots[slot].is_some_and(|stack| stack.same_item(*carried)) {
            return_into(inventory, slot, carried);
        }
    }
    for slot in layout.storage_start..layout.storage_end {
        if inventory.slots[slot].is_none() {
            return_into(inventory, slot, carried);
        }
    }
}

fn return_into(inventory: &mut Inventory, slot: usize, carried: &mut Stack) {
    if carried.count == 0 {
        return;
    }
    match inventory.slots[slot] {
        None => {
            inventory.slots[slot] = Some(*carried);
            carried.count = 0;
        }
        Some(stack) if stack.same_item(*carried) => {
            let count = carried
                .count
                .min(stack.effective_max_count(inventory.max_count) - stack.count);
            inventory.slots[slot] = Some(Stack {
                count: stack.count + count,
                ..stack
            });
            carried.count -= count;
        }
        Some(_) => {}
    }
}

#[cfg(test)]
mod quick_move_tests {
    use super::*;

    fn stack(id: u32, count: u32) -> Result<Stack, String> {
        Stack::new(ItemId(id), count).map_err(|e| format!("{e:?}"))
    }

    #[test]
    fn quick_move_hotbar_main_partial_merge_crafting_grid_and_full_noop() -> Result<(), String> {
        let layout = InventoryLayout::player_custody();
        let mut inv = Inventory::new(41, 41, 64).map_err(|e| format!("{e:?}"))?;
        let mut session = InventorySession::new();

        // Partial merge from main (slot 9) into existing hotbar stack (slot 0), overflow stays in slot 9.
        inv.set_slot(0, Some(stack(12, 50)?))
            .map_err(|e| format!("{e:?}"))?;
        inv.set_slot(9, Some(stack(12, 30)?))
            .map_err(|e| format!("{e:?}"))?;
        for hotbar in 1..9 {
            inv.set_slot(hotbar, Some(stack(23, 64)?))
                .map_err(|e| format!("{e:?}"))?;
        }
        session
            .prepare(
                &mut inv,
                layout,
                0,
                InventoryAction::QuickMove { slot: 9 },
                41,
            )
            .map_err(|e| format!("{e:?}"))?
            .commit();
        assert_eq!(inv.slots()[0].map(Stack::count), Some(64));
        assert_eq!(inv.slots()[9].map(Stack::count), Some(16));
        assert_eq!(session.cursor(), None);

        // Full hotbar no-op preserves slots and advances revision.
        session
            .prepare(
                &mut inv,
                layout,
                1,
                InventoryAction::QuickMove { slot: 9 },
                41,
            )
            .map_err(|e| format!("{e:?}"))?
            .commit();
        assert_eq!(inv.slots()[0].map(Stack::count), Some(64));
        assert_eq!(inv.slots()[9].map(Stack::count), Some(16));
        assert_eq!(session.revision(), 2);

        // Hotbar (slot 1) -> main storage (merges into matching slot 9 first, remainder into empty slot 10).
        inv.set_slot(1, Some(stack(12, 60)?))
            .map_err(|e| format!("{e:?}"))?;
        session
            .prepare(
                &mut inv,
                layout,
                2,
                InventoryAction::QuickMove { slot: 1 },
                41,
            )
            .map_err(|e| format!("{e:?}"))?
            .commit();
        assert_eq!(inv.slots()[1], None);
        assert_eq!(inv.slots()[9].map(Stack::count), Some(64));
        assert_eq!(inv.slots()[10].map(Stack::count), Some(12));

        // Crafting input (slot 36 = wire slot 1) -> merges into main first, then hotbar, then empty main.
        inv.set_slot(36, Some(stack(12, 60)?))
            .map_err(|e| format!("{e:?}"))?;
        session
            .prepare(
                &mut inv,
                layout,
                3,
                InventoryAction::QuickMove { slot: 36 },
                41,
            )
            .map_err(|e| format!("{e:?}"))?
            .commit();
        assert_eq!(inv.slots()[36], None);
        assert_eq!(inv.slots()[10].map(Stack::count), Some(64));
        assert_eq!(inv.slots()[11].map(Stack::count), Some(8));
        Ok(())
    }
}
