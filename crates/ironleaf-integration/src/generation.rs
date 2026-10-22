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

#[derive(Debug)]
pub enum DensityGenerationSessionError {
    Generation(ironleaf_world::generation::DensityGenerationError),
    Session(SessionError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DensityGeneratedSessionReport {
    pub samples: usize,
    pub node_visits: usize,
    pub entries: usize,
}

#[derive(Debug)]
pub enum Base3dSessionError {
    Generation(ironleaf_world::blended_noise::Base3dError),
    Session(SessionError),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Base3dSessionReport {
    pub samples: usize,
    pub layer_samples: usize,
    pub entries: usize,
}

/// Explicit normal base3D volume staging, separate from scalar density programs
/// and final terrain. Existing resident/host records are never replaced.
pub fn generate_base3d_session_chunk(
    session: &mut WorldSession,
    spec: GenerationSpec,
    sampler: &ironleaf_world::blended_noise::NormalOverworldBase3d,
    mut limits: ironleaf_world::blended_noise::Base3dLimits,
) -> Result<Base3dSessionReport, Base3dSessionError> {
    let capacity = session
        .creation_entry_capacity(spec.position)
        .map_err(Base3dSessionError::Session)?;
    limits.maximum_entries = limits.maximum_entries.min(capacity);
    let generated = sampler
        .generate(spec, limits)
        .map_err(Base3dSessionError::Generation)?;
    let report = Base3dSessionReport {
        samples: generated.samples,
        layer_samples: generated.layer_samples,
        entries: generated.snapshot.entries.len(),
    };
    session
        .create_snapshot(generated.snapshot)
        .map_err(Base3dSessionError::Session)?;
    Ok(report)
}

/// Explicit partial base-density production entry. Reuses the existing vacant
/// resident/host-record admission and staged snapshot owner, with no checkpoint
/// or default-generator selection. Binding is caller-owned and precedes this
/// operation; sampling requires only existing noise-cache hits. Failure leaves
/// the session unchanged and never refunds completed binding work.
pub fn generate_density_session_chunk(
    session: &mut WorldSession,
    spec: GenerationSpec,
    program: &mut ironleaf_world::density_program::BoundDensityProgram<'_>,
    mut limits: ironleaf_world::generation::DensityGenerationLimits,
) -> Result<DensityGeneratedSessionReport, DensityGenerationSessionError> {
    let capacity = session
        .creation_entry_capacity(spec.position)
        .map_err(DensityGenerationSessionError::Session)?;
    limits.maximum_entries = limits.maximum_entries.min(capacity);
    let generated = ironleaf_world::generation::generate_density_chunk(spec, program, limits)
        .map_err(DensityGenerationSessionError::Generation)?;
    let report = DensityGeneratedSessionReport {
        samples: generated.samples,
        node_visits: generated.node_visits,
        entries: generated.snapshot.entries.len(),
    };
    session
        .create_snapshot(generated.snapshot)
        .map_err(DensityGenerationSessionError::Session)?;
    Ok(report)
}
