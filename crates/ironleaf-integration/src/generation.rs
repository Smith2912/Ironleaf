//! Original internal terrain staging into a dirty resident edit owner, without I/O.
use ironleaf_world::generation::{
    GenerationError, GenerationLimits, GenerationSpec, generate_chunk,
};

use crate::edit_owner::{ChunkEditor, EditError};
use crate::session::{SessionError, WorldSession};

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

#[derive(Debug)]
pub enum GenerationSessionError {
    Generation(GenerationError),
    Session(SessionError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GeneratedSessionReport {
    pub samples: usize,
    pub draws: usize,
    pub entries: usize,
}

/// Stage original terrain within available resident capacity, then admit only a
/// validated snapshot whose host record is absent. No checkpoint or implicit load.
pub fn generate_session_chunk(
    session: &mut WorldSession,
    spec: GenerationSpec,
    mut limits: GenerationLimits,
) -> Result<GeneratedSessionReport, GenerationSessionError> {
    let capacity = session
        .creation_entry_capacity(spec.position)
        .map_err(GenerationSessionError::Session)?;
    limits.maximum_entries = limits.maximum_entries.min(capacity);
    let generated = generate_chunk(spec, limits).map_err(GenerationSessionError::Generation)?;
    let report = GeneratedSessionReport {
        samples: generated.samples,
        draws: generated.draws,
        entries: generated.snapshot.entries.len(),
    };
    session
        .create_snapshot(generated.snapshot)
        .map_err(GenerationSessionError::Session)?;
    Ok(report)
}
