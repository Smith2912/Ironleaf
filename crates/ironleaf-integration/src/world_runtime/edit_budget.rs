//! Admission for the single ILRG file shared by all dimensions.
//! A position always costs 16 bytes, including an intentional edit to air.
//! Leave space for inventory, loot and scheduled ticks between commits.

use super::*;
use ironleaf_storage::region_checkpoint::{
    MAX_REGION_CHECKPOINT_BYTES, MAX_REGION_DELTAS, MAX_REGION_V3_BLOCK_ENTITIES, MAX_SURVEYS,
    REGION_V3_DELTA_BYTES, SURVEY_BYTES,
};

const TRANSIENT_RESERVE: usize = 512 * 1024;
const BLOCK_ENTITY_ALLOWANCE: usize = 512;

#[derive(Default)]
pub(super) struct EditBudget {
    pub(super) restoring: bool,
    generation: Option<u64>,
    positions: usize,
    other_bytes: usize,
    reserved_bytes: usize,
    survey_bytes: usize,
    refused: u64,
    byte_failure: bool,
}

impl EditBudget {
    fn estimate(&self) -> usize {
        self.positions
            .saturating_mul(REGION_V3_DELTA_BYTES)
            .saturating_add(self.other_bytes)
            .saturating_add(self.reserved_bytes)
            .saturating_add(self.survey_bytes)
    }

    pub(super) fn check(
        &mut self,
        positions: usize,
        new: usize,
        entities: usize,
        new_entities: usize,
        extra: usize,
    ) -> Result<(), WorldError> {
        if self.restoring {
            return Ok(());
        }
        let growth = new
            .saturating_mul(REGION_V3_DELTA_BYTES)
            .saturating_add(new_entities.saturating_mul(BLOCK_ENTITY_ALLOWANCE))
            .saturating_add(extra);
        if positions.saturating_add(new) > MAX_REGION_DELTAS
            || entities.saturating_add(new_entities) > MAX_REGION_V3_BLOCK_ENTITIES
            || (growth != 0
                && (self.byte_failure
                    || self.estimate().saturating_add(growth)
                        > MAX_REGION_CHECKPOINT_BYTES - TRANSIENT_RESERVE))
        {
            self.refused = self.refused.saturating_add(1);
            return Err(WorldError::Capacity);
        }
        Ok(())
    }

    pub(super) fn record(&mut self, new: bool, new_entity: bool, extra: usize) {
        self.positions += usize::from(new);
        self.reserved_bytes = self
            .reserved_bytes
            .saturating_add(extra)
            .saturating_add(usize::from(new_entity) * BLOCK_ENTITY_ALLOWANCE);
    }
}

impl WorldRuntime {
    fn edit_count(&self) -> usize {
        self.overworld.block_deltas.len()
            + self.nether.block_deltas.len()
            + self.end.block_deltas.len()
    }

    pub(super) fn finish_edit_restore(&mut self) {
        self.edit_budget = EditBudget {
            positions: self.edit_count(),
            ..EditBudget::default()
        };
    }

    /// Rebase estimates only on an actual commit, never on an enqueue.
    /// Subtract the delta count from that generation, not the live map.
    pub fn update_save_budget(
        &mut self,
        generation: u64,
        bytes: usize,
        committed_positions: Option<usize>,
        committed_surveys: Option<usize>,
        byte_failure: bool,
    ) {
        if self.edit_budget.generation != Some(generation) {
            let live = self.edit_count();
            let saved = committed_positions.unwrap_or(live);
            let budget = &mut self.edit_budget;
            budget.generation = Some(generation);
            budget.positions = live;
            budget.other_bytes = bytes
                .saturating_sub(saved.saturating_mul(REGION_V3_DELTA_BYTES))
                .saturating_sub(
                    committed_surveys
                        .unwrap_or(self.surveys.len())
                        .saturating_mul(SURVEY_BYTES),
                );
            if live == saved {
                budget.reserved_bytes = 0;
            }
        }
        self.edit_budget.byte_failure = byte_failure;
    }

    pub fn set_survey_budget(&mut self) {
        self.edit_budget.survey_bytes = self.surveys.len().saturating_mul(SURVEY_BYTES);
    }

    // Charge the full 128x128 image before exchanging an empty map.
    // Byte accounting follows the committed generation even when another
    // map was created while that save was in flight.
    pub fn can_add_survey(&mut self) -> bool {
        self.set_survey_budget();
        self.surveys.len() < MAX_SURVEYS
            && self
                .check_growth(DimensionId::Overworld, std::iter::empty(), SURVEY_BYTES + 8)
                .is_ok()
    }

    /// Counts, estimated bytes and refused mutations for the host dashboard.
    pub fn edit_pressure(&self) -> Option<([usize; 3], usize, u64)> {
        let counts = [&self.overworld, &self.nether, &self.end].map(|rt| rt.block_deltas.len());
        let bytes = self.edit_budget.estimate();
        (counts.iter().any(|&n| n >= MAX_REGION_DELTAS * 9 / 10)
            || bytes >= (MAX_REGION_CHECKPOINT_BYTES - TRANSIENT_RESERVE) * 9 / 10
            || self.edit_budget.byte_failure
            || self.edit_budget.refused != 0)
            .then_some((counts, bytes, self.edit_budget.refused))
    }

    fn check_growth(
        &mut self,
        dim: DimensionId,
        positions: impl IntoIterator<Item = (BlockPos, bool)>,
        extra_bytes: usize,
    ) -> Result<(), WorldError> {
        self.edit_budget.positions = self.edit_count();
        let rt = self.dim_runtime(dim);
        let (mut new, mut new_entities) = (0usize, 0usize);
        for (pos, entity) in positions {
            new += usize::from(!rt.block_deltas.contains_key(&pos));
            new_entities += usize::from(entity && !rt.block_entities.contains_key(&pos));
        }
        let counts = (rt.block_deltas.len(), rt.block_entities.len());
        self.edit_budget
            .check(counts.0, new, counts.1, new_entities, extra_bytes)
    }

    pub(super) fn preflight_edits(
        &mut self,
        dim: DimensionId,
        positions: impl IntoIterator<Item = BlockPos>,
        state: VanillaBlockState,
    ) -> Result<(), WorldError> {
        let entity = vanilla_block_entity_type(state).is_some();
        self.check_growth(dim, positions.into_iter().map(|pos| (pos, entity)), 0)
    }

    pub(super) fn preflight_payload(
        &mut self,
        dim: DimensionId,
        pos: BlockPos,
        extra: usize,
    ) -> Result<(), WorldError> {
        self.check_growth(dim, [(pos, true)], extra)
    }

    /// Legacy shard editors run in parallel. Validate the union before
    /// any editor spends inventory or marks a position dirty.
    pub fn preflight_batch(
        &mut self,
        dim: DimensionId,
        changes: impl IntoIterator<Item = (BlockPos, VanillaBlockState)>,
    ) -> Result<(), WorldError> {
        let mut distinct = BTreeMap::new();
        for (pos, state) in changes {
            let entity = vanilla_block_entity_type(state).is_some();
            *distinct.entry(pos).or_insert(false) |= entity;
            if distinct.len() > MAX_REGION_DELTAS {
                return Err(WorldError::Capacity);
            }
        }
        if distinct.is_empty() {
            return Ok(());
        }
        self.check_growth(dim, distinct, 0)
    }

    /// Called before a server closes viewers or touches container contents.
    pub fn preflight_break(&mut self, dim: DimensionId, pos: BlockPos) -> Result<(), WorldError> {
        self.preflight_edits(dim, [pos], VanillaBlockState::AIR)
    }
}
