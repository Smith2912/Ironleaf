//! Nine semantic table cells, distinct from the unchanged player inventory.
//! No native menu identity, slot mapping or permission is represented here.
use crate::inventory::{InventoryError, Stack};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OwnedTableInputs {
    cells: [Option<Stack>; 9],
}
impl OwnedTableInputs {
    pub fn cells(&self) -> &[Option<Stack>; 9] {
        &self.cells
    }
    /// Checked typed restoration or private staging, never a resource grant.
    /// A composing owner must validate the complete material vector afterwards.
    pub fn from_cells(cells: [Option<Stack>; 9], maximum: u32) -> Result<Self, InventoryError> {
        if cells
            .iter()
            .flatten()
            .any(|stack| stack.count() > stack.effective_max_count(maximum))
        {
            return Err(InventoryError::CountCapacity);
        }
        Ok(Self { cells })
    }
    pub fn is_empty(&self) -> bool {
        self.cells.iter().all(Option::is_none)
    }
}
