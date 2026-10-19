//! Original immutable one-chunk candidate payload, never a send/authentication grant.
//! Fixed omitted-core Overworld geometry (-64,384), plains biome0, and an explicit
//! caller mapping of editor default/fill to air0 and stone1 or cobblestone14.
//! The legacy renderer retains stone1. Sky15/block0 everywhere
//! is an original light model, not physical lighting or client acceptance proof.
use ironleaf_integration::{
    edit_owner::{ChunkEditor, MAXIMUM_STAGED_WORLD_ENTRIES},
    editor_section_projection::project_editor_section,
    section_projection::{
        MapLimits, ProjectionCredits, ProjectionError, ProjectionLimits, StateMapping,
        StateRegistryMap,
    },
};
use ironleaf_java::{
    chunk_semantics::{
        ChunkGeometry, LightInput, SemanticError, SemanticLimits, encode_heightmaps, encode_light,
        encode_uniform_light, pack_heightmap,
    },
    core_profile::{CandidateCoreProfile, CoreProfileError, ScopedId},
    section_wire::{
        SectionError, SectionInput, SectionLimits, encode_section, encode_section_with_fill_id,
    },
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_world::SnapshotCaptureError;

pub const MAXIMUM_CHUNK_BYTES: usize = 131_072;
pub const CHUNK_CELLS: usize = 98_304;
pub const CHUNK_COMPARISONS: usize = 196_608;
// Air/one finite solid indirect4 plus singleton biome0; all24 sections present.
const MAXIMUM_SECTION_BYTES: usize = 2058;
const HEIGHTMAP_BYTES: usize = 895;
const LIGHT_BYTES: usize = 53_314;
const MINIMUM_OUTPUT_BYTES: usize = 8 + HEIGHTMAP_BYTES + 2 + 24 * 8 + 1 + LIGHT_BYTES;

#[derive(Debug, Clone, Copy)]
pub struct CandidateChunkContext {
    pub minimum_y: i32,
    pub height: u16,
    pub dimension: ScopedId,
    pub biome: ScopedId,
    pub fill_state: BlockState,
}
#[derive(Debug, Clone, Copy)]
pub struct CandidateChunkLimits {
    pub maximum_output_bytes: usize,
    pub maximum_cells: usize,
    pub maximum_comparisons: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateChunkError {
    InvalidLimits,
    Context,
    Mapping,
    OutputLimit,
    WorkLimit,
    CoordinateOverflow,
    SourceOutsideDimension,
    AllocationCapacity,
    UnmappedState(BlockState),
    Source(SnapshotCaptureError),
    Profile(CoreProfileError),
    Projection(ProjectionError),
    Section(SectionError),
    Semantic(SemanticError),
}
#[derive(Debug)]
pub struct CandidateChunk {
    payload: Vec<u8>,
    context: CandidateChunkContext,
    chunk: ChunkPos,
    revision: u64,
    persisted_generation: Option<u64>,
}
impl CandidateChunk {
    /// CB2e payload only: no packet ID, framing, transport or delivery receipt.
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
    pub fn into_payload(self) -> Vec<u8> {
        self.payload
    }
    pub fn context(&self) -> CandidateChunkContext {
        self.context
    }
    pub fn chunk(&self) -> ChunkPos {
        self.chunk
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn persisted_generation(&self) -> Option<u64> {
        self.persisted_generation
    }
    pub fn sections(&self) -> usize {
        24
    }
}
fn varint_length(mut value: usize) -> usize {
    let mut bytes = 1;
    while value >= 128 {
        value >>= 7;
        bytes += 1;
    }
    bytes
}
fn append_length(output: &mut Vec<u8>, mut value: usize) {
    loop {
        let byte = (value & 127) as u8;
        value >>= 7;
        output.push(byte | if value != 0 { 128 } else { 0 });
        if value == 0 {
            return;
        }
    }
}
/// Complete output stages before the sole caller credit debit. The exact fixed
/// projection allowance is 98304 cells/196608 map inspections. A separate bounded
/// source copy/scan (<=4096 entries) precedes projection; section codecs each have
/// their own fixed work ceiling, not charged to projection credits. Temporary
/// snapshot, projected cells, sections, light and final output may coexist; this
/// bounds logical retained payload, not peak allocator bytes or RSS.
///
/// The fixed minimum output size is checked before projection. The actual palette
/// sizes determine the final exact quota check before final allocation; intermediate
/// section staging has a separate fixed 24*2058-byte bound. Dirty sources are legal.
pub fn render_candidate_chunk(
    editor: &ChunkEditor,
    context: CandidateChunkContext,
    limits: CandidateChunkLimits,
    credits: &mut ProjectionCredits,
) -> Result<CandidateChunk, CandidateChunkError> {
    render_candidate_chunk_with_fill_id(editor, context, 1, limits, credits)
}
/// Project the same immutable one-material model using its trusted wire profile.
/// Only nonfluid stone1 and cobblestone14 are admitted; no registry is imported.
/// Invalid mapping and every other failure leave caller credits unchanged.
pub fn render_candidate_chunk_with_fill_id(
    editor: &ChunkEditor,
    context: CandidateChunkContext,
    fill_id: i32,
    limits: CandidateChunkLimits,
    credits: &mut ProjectionCredits,
) -> Result<CandidateChunk, CandidateChunkError> {
    if limits.maximum_output_bytes > MAXIMUM_CHUNK_BYTES
        || limits.maximum_cells > CHUNK_CELLS
        || limits.maximum_comparisons > CHUNK_COMPARISONS
    {
        return Err(CandidateChunkError::InvalidLimits);
    }
    if limits.maximum_cells < CHUNK_CELLS
        || limits.maximum_comparisons < CHUNK_COMPARISONS
        || credits.cells < CHUNK_CELLS
        || credits.comparisons < CHUNK_COMPARISONS
    {
        return Err(CandidateChunkError::WorkLimit);
    }
    if limits.maximum_output_bytes < MINIMUM_OUTPUT_BYTES {
        return Err(CandidateChunkError::OutputLimit);
    }
    let profile = CandidateCoreProfile::new().map_err(CandidateChunkError::Profile)?;
    if context.minimum_y != -64
        || context.height != 384
        || profile
            .resolve_for("minecraft:dimension_type", context.dimension)
            .map_err(CandidateChunkError::Profile)?
            != "minecraft:overworld"
        || profile
            .resolve_for("minecraft:worldgen/biome", context.biome)
            .map_err(CandidateChunkError::Profile)?
            != "minecraft:plains"
        || context.dimension.wire_id() != 0
        || context.biome.wire_id() != 0
    {
        return Err(CandidateChunkError::Context);
    }
    if context.fill_state == editor.default_state() || !matches!(fill_id, 1 | 14) {
        return Err(CandidateChunkError::Mapping);
    }
    let chunk = editor.position();
    for axis in [chunk.x, chunk.z] {
        axis.checked_mul(16)
            .and_then(|base| base.checked_add(15))
            .ok_or(CandidateChunkError::CoordinateOverflow)?;
    }
    let source = editor
        .capture_projection_source(MAXIMUM_STAGED_WORLD_ENTRIES)
        .map_err(CandidateChunkError::Source)?;
    if source
        .entries
        .iter()
        .any(|(p, _)| !(-64..320).contains(&p.y))
    {
        return Err(CandidateChunkError::SourceOutsideDimension);
    }
    if let Some((_, state)) = source
        .entries
        .iter()
        .find(|(_, state)| *state != context.fill_state && *state != editor.default_state())
    {
        return Err(CandidateChunkError::UnmappedState(*state));
    }
    let map = StateRegistryMap::new(
        &[
            StateMapping {
                state: editor.default_state(),
                external_id: 0,
            },
            StateMapping {
                state: context.fill_state,
                external_id: fill_id,
            },
        ],
        MapLimits { maximum_entries: 2 },
    )
    .map_err(CandidateChunkError::Projection)?;
    let geometry = ChunkGeometry::new(-64, 384).map_err(CandidateChunkError::Semantic)?;
    let semantic_limits = SemanticLimits {
        maximum_bytes: MAXIMUM_CHUNK_BYTES,
    };
    let light =
        encode_uniform_light(geometry, semantic_limits).map_err(CandidateChunkError::Semantic)?;
    let mut sections = Vec::new();
    sections
        .try_reserve_exact(24 * MAXIMUM_SECTION_BYTES)
        .map_err(|_| CandidateChunkError::AllocationCapacity)?;
    let mut staged_credits = *credits;
    let mut heights = [0_u16; 256];
    let biomes = [0_i32; 64];
    for section in 0..24 {
        let projected = project_editor_section(
            editor,
            &map,
            -64 + section as i32 * 16,
            ProjectionLimits {
                maximum_cells: 4096,
                maximum_comparisons: 8192,
            },
            &mut staged_credits,
        )
        .map_err(CandidateChunkError::Projection)?;
        let mut blocks = [0_i32; 4096];
        for (index, state) in projected.cells().iter().enumerate() {
            blocks[index] = state.value();
            if state.value() != 0 {
                heights[index % 256] = (section * 16 + index / 256 + 1) as u16;
            }
        }
        let encoded = encode_section_with_fill_id(
            SectionInput {
                blocks: &blocks,
                biomes: &biomes,
            },
            fill_id,
            SectionLimits {
                maximum_bytes: MAXIMUM_SECTION_BYTES,
                maximum_cells: 4160,
                maximum_comparisons: 1_049_088,
            },
        )
        .map_err(CandidateChunkError::Section)?;
        sections.extend_from_slice(&encoded);
    }
    // For this air/solid-only original model all three no-fluid/no-leaves maps
    // share the same first-available solid height, normalized against minY.
    let maps = [1, 4, 5].map(|kind| pack_heightmap(kind, &heights, geometry));
    let [a, b, c] = maps;
    let heightmaps = encode_heightmaps(
        &[
            a.map_err(CandidateChunkError::Semantic)?,
            b.map_err(CandidateChunkError::Semantic)?,
            c.map_err(CandidateChunkError::Semantic)?,
        ],
        geometry,
        semantic_limits,
    )
    .map_err(CandidateChunkError::Semantic)?;
    let bytes =
        8 + heightmaps.len() + varint_length(sections.len()) + sections.len() + 1 + light.len();
    if bytes > limits.maximum_output_bytes {
        return Err(CandidateChunkError::OutputLimit);
    }
    let mut payload = Vec::new();
    payload
        .try_reserve_exact(bytes)
        .map_err(|_| CandidateChunkError::AllocationCapacity)?;
    payload.extend_from_slice(&chunk.x.to_be_bytes());
    payload.extend_from_slice(&chunk.z.to_be_bytes());
    payload.extend_from_slice(&heightmaps);
    append_length(&mut payload, sections.len());
    payload.extend_from_slice(&sections);
    payload.push(0); // no block entities in the restricted original air/stone model
    payload.extend_from_slice(&light);
    *credits = staged_credits;
    Ok(CandidateChunk {
        payload,
        context,
        chunk,
        revision: editor.revision(),
        persisted_generation: editor.persisted_generation(),
    })
}

/// Eight display-only empty/dark columns permit the center's initial mesh.
/// No editor, persisted terrain, projection debit or gameplay authority is created.
/// One original singleton-air section is encoded once and repeated 24 times.
pub(crate) fn render_loading_neighbors(
    center: ChunkPos,
    limits: CandidateChunkLimits,
) -> Result<Vec<Vec<u8>>, CandidateChunkError> {
    let geometry = ChunkGeometry::new(-64, 384).map_err(CandidateChunkError::Semantic)?;
    let semantic = SemanticLimits {
        maximum_bytes: MAXIMUM_CHUNK_BYTES,
    };
    let maps = [1, 4, 5].map(|kind| pack_heightmap(kind, &[0; 256], geometry));
    let [a, b, c] = maps;
    let heightmaps = encode_heightmaps(
        &[
            a.map_err(CandidateChunkError::Semantic)?,
            b.map_err(CandidateChunkError::Semantic)?,
            c.map_err(CandidateChunkError::Semantic)?,
        ],
        geometry,
        semantic,
    )
    .map_err(CandidateChunkError::Semantic)?;
    let section = encode_section(
        SectionInput {
            blocks: &[0; 4096],
            biomes: &[0; 64],
        },
        SectionLimits {
            maximum_bytes: MAXIMUM_SECTION_BYTES,
            maximum_cells: 4160,
            maximum_comparisons: 1_049_088,
        },
    )
    .map_err(CandidateChunkError::Section)?;
    let layers = (1_u32 << geometry.light_layers()) - 1;
    let light = encode_light(
        LightInput {
            masks: [0, 0, layers, layers],
            sky: &[],
            block: &[],
        },
        geometry,
        semantic,
    )
    .map_err(CandidateChunkError::Semantic)?;
    let section_bytes = section.len() * geometry.sections();
    let bytes =
        8 + heightmaps.len() + varint_length(section_bytes) + section_bytes + 1 + light.len();
    if bytes > limits.maximum_output_bytes {
        return Err(CandidateChunkError::OutputLimit);
    }
    let mut neighbors = Vec::new();
    neighbors
        .try_reserve_exact(8)
        .map_err(|_| CandidateChunkError::AllocationCapacity)?;
    for dz in -1_i32..=1 {
        for dx in -1_i32..=1 {
            if dx == 0 && dz == 0 {
                continue;
            }
            let x = center
                .x
                .checked_add(dx)
                .ok_or(CandidateChunkError::CoordinateOverflow)?;
            let z = center
                .z
                .checked_add(dz)
                .ok_or(CandidateChunkError::CoordinateOverflow)?;
            for axis in [x, z] {
                axis.checked_mul(16)
                    .and_then(|n| n.checked_add(15))
                    .ok_or(CandidateChunkError::CoordinateOverflow)?;
            }
            let mut payload = Vec::new();
            payload
                .try_reserve_exact(bytes)
                .map_err(|_| CandidateChunkError::AllocationCapacity)?;
            payload.extend_from_slice(&x.to_be_bytes());
            payload.extend_from_slice(&z.to_be_bytes());
            payload.extend_from_slice(&heightmaps);
            append_length(&mut payload, section_bytes);
            for _ in 0..geometry.sections() {
                payload.extend_from_slice(&section);
            }
            payload.push(0); // no block entities
            payload.extend_from_slice(&light);
            neighbors.push(payload);
        }
    }
    Ok(neighbors)
}

#[cfg(test)]
mod loading_neighbor_tests {
    use super::*;

    #[test]
    fn neighbor_block_coordinate_overflow_and_small_output_limit_are_refused() {
        let limits = CandidateChunkLimits {
            maximum_output_bytes: MAXIMUM_CHUNK_BYTES,
            maximum_cells: CHUNK_CELLS,
            maximum_comparisons: CHUNK_COMPARISONS,
        };
        // Center's final block still fits i32; the east neighbor cannot fit.
        let last = (i32::MAX - 15) / 16;
        assert_eq!(
            last.checked_mul(16).and_then(|v| v.checked_add(15)),
            Some(i32::MAX)
        );
        assert_eq!(
            render_loading_neighbors(ChunkPos { x: last, z: 0 }, limits).err(),
            Some(CandidateChunkError::CoordinateOverflow)
        );
        assert_eq!(
            render_loading_neighbors(
                ChunkPos { x: 0, z: 0 },
                CandidateChunkLimits {
                    maximum_output_bytes: 1,
                    ..limits
                }
            )
            .err(),
            Some(CandidateChunkError::OutputLimit)
        );
    }
}
