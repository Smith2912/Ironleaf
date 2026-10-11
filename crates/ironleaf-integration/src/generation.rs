//! Original internal terrain staging into a dirty resident edit owner, without I/O.
use ironleaf_world::generation::{
    GenerationError, GenerationLimits, GenerationSpec, generate_chunk,
};

use crate::edit_owner::{ChunkEditor, EditError};

#[derive(Debug)]
pub enum GenerationEditError {
    Generation(GenerationError),
    Edit(EditError),
}

#[derive(Debug)]
pub struct GeneratedEditor {
    pub editor: ChunkEditor,
    pub samples: usize,
    pub draws: usize,
}

/// Generation respects the tighter staging/editor entry cap before allocation.
/// A successful new owner is dirty with no persisted generation. No disk read,
/// existing resident replacement, registry interpretation or vanilla generation.
pub fn generate_editor(
    spec: GenerationSpec,
    mut limits: GenerationLimits,
    maximum_editor_entries: usize,
) -> Result<GeneratedEditor, GenerationEditError> {
    limits.maximum_entries = limits.maximum_entries.min(maximum_editor_entries);
    let generated = generate_chunk(spec, limits).map_err(GenerationEditError::Generation)?;
    let editor = ChunkEditor::new(generated.snapshot, maximum_editor_entries)
        .map_err(GenerationEditError::Edit)?;
    Ok(GeneratedEditor {
        editor,
        samples: generated.samples,
        draws: generated.draws,
    })
}
