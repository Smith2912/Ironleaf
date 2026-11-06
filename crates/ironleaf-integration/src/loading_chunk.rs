//! Original bounded chunk rendering helpers; no authentication or output grant.
#[cfg(feature = "shared-snapshot-renderer")]
use crate::edit_owner::MAXIMUM_STAGED_WORLD_ENTRIES;
use crate::section_projection::ProjectionError;
#[cfg(feature = "shared-snapshot-renderer")]
use crate::section_projection::{ProjectionCredits, ProjectionLimits};
#[cfg(feature = "shared-snapshot-renderer")]
use ironleaf_java::{chunk_semantics::encode_uniform_light, core_profile::CandidateCoreProfile};
use ironleaf_java::{
    chunk_semantics::{
        ChunkGeometry, LightInput, SemanticError, SemanticLimits, encode_heightmaps, encode_light,
        pack_heightmap,
    },
    core_profile::{CoreProfileError, ScopedId},
    section_wire::{SectionError, SectionInput, SectionLimits, encode_section},
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_world::SnapshotCaptureError;

pub const MAXIMUM_CHUNK_BYTES: usize = 131_072;
pub const CHUNK_CELLS: usize = 98_304;
pub const CHUNK_COMPARISONS: usize = 196_608;
pub const FINITE_CHUNK_COMPARISONS: usize = CHUNK_CELLS * 14;
// Air/one finite solid indirect4 plus singleton biome0; all24 sections present.
const MAXIMUM_SECTION_BYTES: usize = 2058;
#[cfg(feature = "shared-snapshot-renderer")]
const HEIGHTMAP_BYTES: usize = 895;
#[cfg(feature = "shared-snapshot-renderer")]
const LIGHT_BYTES: usize = 53_314;
#[cfg(feature = "shared-snapshot-renderer")]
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
/// Separate finite-catalogue ceiling; legacy two-state quotas are unchanged.
#[derive(Debug, Clone, Copy)]
pub struct FiniteCandidateChunkLimits {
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
#[cfg(feature = "shared-snapshot-renderer")]
struct StagedChunk {
    sections: Vec<u8>,
    heights: [u16; 256],
    light: Vec<u8>,
    credits: ProjectionCredits,
}

#[cfg(feature = "shared-snapshot-renderer")]
pub fn render_shared_snapshot_chunk(
    snapshot: &ironleaf_world::ChunkSnapshot,
    context: CandidateChunkContext,
    bindings: &crate::survival_projection::FiniteSurvivalBindings,
    limits: FiniteCandidateChunkLimits,
    credits: &mut ProjectionCredits,
) -> Result<Vec<u8>, CandidateChunkError> {
    use ironleaf_java::section_wire::{
        MAXIMUM_FINITE_SECTION_BYTES, encode_section_with_catalogue,
    };
    if limits.maximum_output_bytes > MAXIMUM_CHUNK_BYTES
        || limits.maximum_cells > CHUNK_CELLS
        || limits.maximum_comparisons > FINITE_CHUNK_COMPARISONS
    {
        return Err(CandidateChunkError::InvalidLimits);
    }
    let required = CHUNK_CELLS * bindings.map().len();
    if limits.maximum_cells < CHUNK_CELLS
        || limits.maximum_comparisons < required
        || credits.cells < CHUNK_CELLS
        || credits.comparisons < required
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
    if snapshot.default_state != bindings.profile().states()[0]
        || context.fill_state != bindings.profile().states()[2]
    {
        return Err(CandidateChunkError::Mapping);
    }
    for axis in [snapshot.position.x, snapshot.position.z] {
        axis.checked_mul(16)
            .and_then(|base| base.checked_add(15))
            .ok_or(CandidateChunkError::CoordinateOverflow)?;
    }
    if snapshot.entries.len() > MAXIMUM_STAGED_WORLD_ENTRIES
        || snapshot
            .entries
            .windows(2)
            .any(|pair| pair[0].0 >= pair[1].0)
    {
        return Err(CandidateChunkError::Mapping);
    }
    for (pos, state) in &snapshot.entries {
        if pos.x >= 16 || pos.z >= 16 || !(-64..320).contains(&pos.y) {
            return Err(CandidateChunkError::SourceOutsideDimension);
        }
        bindings
            .block_id(*state)
            .map_err(|_| CandidateChunkError::UnmappedState(*state))?;
    }
    let geometry = ChunkGeometry::new(-64, 384).map_err(CandidateChunkError::Semantic)?;
    let light = encode_uniform_light(
        geometry,
        SemanticLimits {
            maximum_bytes: MAXIMUM_CHUNK_BYTES,
        },
    )
    .map_err(CandidateChunkError::Semantic)?;
    let mut sections = Vec::new();
    sections
        .try_reserve_exact(24 * MAXIMUM_FINITE_SECTION_BYTES)
        .map_err(|_| CandidateChunkError::AllocationCapacity)?;
    let mut staged_credits = *credits;
    let mut heights = [0_u16; 256];
    let biomes = [0_i32; 64];
    for section in 0..24 {
        let projected = crate::editor_section_projection::project_snapshot_section(
            snapshot,
            bindings.map(),
            -64 + section as i32 * 16,
            ProjectionLimits {
                maximum_cells: 4096,
                maximum_comparisons: 4096 * bindings.map().len(),
            },
            &mut staged_credits,
        )
        .map_err(CandidateChunkError::Projection)?;
        let mut blocks = [0_i32; 4096];
        for (index, state) in projected.iter().enumerate() {
            blocks[index] = state.value();
            if state.value() != bindings.section_catalogue().air() {
                heights[index % 256] = (section * 16 + index / 256 + 1) as u16;
            }
        }
        let encoded = encode_section_with_catalogue(
            SectionInput {
                blocks: &blocks,
                biomes: &biomes,
            },
            bindings.section_catalogue(),
            SectionLimits {
                maximum_bytes: MAXIMUM_FINITE_SECTION_BYTES,
                maximum_cells: 4160,
                maximum_comparisons: bindings.section_catalogue().comparison_ceiling(),
            },
        )
        .map_err(CandidateChunkError::Section)?;
        if encoded.len() > MAXIMUM_FINITE_SECTION_BYTES {
            return Err(CandidateChunkError::OutputLimit);
        }
        sections.extend_from_slice(&encoded);
    }
    assemble_chunk_payload(
        snapshot.position,
        limits.maximum_output_bytes,
        credits,
        StagedChunk {
            sections,
            heights,
            light,
            credits: staged_credits,
        },
    )
}
#[cfg(feature = "shared-snapshot-renderer")]
fn assemble_chunk_payload(
    chunk: ChunkPos,
    maximum_output_bytes: usize,
    credits: &mut ProjectionCredits,
    staged: StagedChunk,
) -> Result<Vec<u8>, CandidateChunkError> {
    let StagedChunk {
        sections,
        heights,
        light,
        credits: staged_credits,
    } = staged;
    let geometry = ChunkGeometry::new(-64, 384).map_err(CandidateChunkError::Semantic)?;
    let semantic_limits = SemanticLimits {
        maximum_bytes: MAXIMUM_CHUNK_BYTES,
    };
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
    if bytes > maximum_output_bytes {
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
    Ok(payload)
}

/// Eight display-only empty/dark columns permit the center's initial mesh.
/// No editor, persisted terrain, projection debit or gameplay authority is created.
/// One original singleton-air section is encoded once and repeated 24 times.
pub fn render_loading_neighbors(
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
