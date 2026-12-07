//! Original bounded chunk rendering helpers; no authentication or output grant.
#[cfg(feature = "shared-snapshot-renderer")]
use crate::edit_owner::MAXIMUM_STAGED_WORLD_ENTRIES;
use crate::section_projection::{ProjectionCredits, ProjectionError, StateRegistryMap};
#[cfg(feature = "shared-snapshot-renderer")]
use ironleaf_java::core_profile::CandidateCoreProfile;
use ironleaf_java::{
    chunk_semantics::{
        ChunkGeometry, LightInput, SemanticError, SemanticLimits, encode_heightmaps, encode_light,
        encode_uniform_light, pack_heightmap,
    },
    core_profile::{CoreProfileError, ScopedId},
    section_wire::{
        FiniteBlockCatalogue, MAXIMUM_FINITE_SECTION_BYTES, SectionError, SectionInput,
        SectionLimits, encode_section, encode_section_with_catalogue,
    },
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
pub fn render_shared_snapshot_chunk(
    snapshot: &ironleaf_world::ChunkSnapshot,
    context: CandidateChunkContext,
    bindings: &crate::survival_projection::FiniteSurvivalBindings,
    limits: FiniteCandidateChunkLimits,
    credits: &mut ProjectionCredits,
) -> Result<Vec<u8>, CandidateChunkError> {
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
    render_mapped_snapshot_chunk(
        snapshot,
        bindings.map(),
        bindings.section_catalogue(),
        &[[0; 64]; 24],
        MappedChunkLimits {
            maximum_entries: MAXIMUM_STAGED_WORLD_ENTRIES,
            maximum_output_bytes: limits.maximum_output_bytes,
            ground_cover_id: None,
            leaves_id: None,
        },
        credits,
    )
}

pub(crate) struct MappedChunkLimits {
    pub maximum_entries: usize,
    pub maximum_output_bytes: usize,
    pub ground_cover_id: Option<i32>,
    pub leaves_id: Option<i32>,
}

/// Caller verifies material and scoped biome membership before rendering.
/// Credits are charged only after the complete chunk payload exists.
pub(crate) fn render_mapped_snapshot_chunk(
    snapshot: &ironleaf_world::ChunkSnapshot,
    map: &StateRegistryMap,
    catalogue: &FiniteBlockCatalogue,
    biome_sections: &[[i32; 64]; 24],
    limits: MappedChunkLimits,
    credits: &mut ProjectionCredits,
) -> Result<Vec<u8>, CandidateChunkError> {
    for axis in [snapshot.position.x, snapshot.position.z] {
        axis.checked_mul(16)
            .and_then(|base| base.checked_add(15))
            .ok_or(CandidateChunkError::CoordinateOverflow)?;
    }
    if snapshot.entries.len() > limits.maximum_entries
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
        if map.get(*state).is_none() {
            return Err(CandidateChunkError::UnmappedState(*state));
        }
    }
    let total_comparisons =
        CHUNK_CELLS
            .checked_mul(map.len())
            .ok_or(CandidateChunkError::Projection(
                ProjectionError::SizeOverflow,
            ))?;
    let mut staged_credits = *credits;
    if staged_credits.cells < CHUNK_CELLS || staged_credits.comparisons < total_comparisons {
        return Err(CandidateChunkError::Projection(ProjectionError::WorkLimit));
    }
    let default_id = map
        .get(snapshot.default_state)
        .ok_or(CandidateChunkError::Projection(
            ProjectionError::UnmappedState(snapshot.default_state),
        ))?
        .value();
    staged_credits.cells -= CHUNK_CELLS;
    staged_credits.comparisons -= total_comparisons;

    let light = cached_uniform_light()?;
    let mut section_buckets: [Vec<(u16, i32)>; 24] = core::array::from_fn(|_| Vec::new());
    for &(pos, state) in &snapshot.entries {
        let y_off = (pos.y + 64) as usize;
        let sec = y_off / 16;
        let idx = (y_off % 16) * 256 + usize::from(pos.z) * 16 + usize::from(pos.x);
        let id = map
            .get(state)
            .ok_or(CandidateChunkError::UnmappedState(state))?
            .value();
        section_buckets[sec].push((idx as u16, id));
    }

    let mut heights = [[0_u16; 256]; 3];
    let default_is_air = default_id == catalogue.air();
    if default_is_air {
        for (sec, bucket) in section_buckets.iter().enumerate() {
            for &(idx, id) in bucket {
                if id != catalogue.air() {
                    let index = usize::from(idx);
                    let height = (sec * 16 + index / 256 + 1) as u16;
                    let column = index % 256;
                    heights[0][column] = heights[0][column].max(height);
                    if limits.ground_cover_id != Some(id) {
                        heights[1][column] = heights[1][column].max(height);
                        if limits.leaves_id != Some(id) {
                            heights[2][column] = heights[2][column].max(height);
                        }
                    }
                }
            }
        }
    }

    let mut sections = Vec::new();
    sections
        .try_reserve_exact(24 * MAXIMUM_FINITE_SECTION_BYTES)
        .map_err(|_| CandidateChunkError::AllocationCapacity)?;
    let mut blocks = [default_id; 4096];
    let mut cached_empty_section: Option<(i32, Vec<u8>)> = None;
    for (section, biomes) in biome_sections.iter().enumerate() {
        let bucket = &section_buckets[section];
        if bucket.is_empty() && default_is_air {
            let uniform_biome = biomes
                .iter()
                .all(|&biome| biome == biomes[0])
                .then_some(biomes[0]);
            if let Some(biome) = uniform_biome
                && let Some((cached_biome, cached_bytes)) = &cached_empty_section
                && *cached_biome == biome
            {
                sections.extend_from_slice(cached_bytes);
                continue;
            }
            let encoded = encode_section_with_catalogue(
                SectionInput {
                    blocks: &blocks,
                    biomes,
                },
                catalogue,
                SectionLimits {
                    maximum_bytes: MAXIMUM_FINITE_SECTION_BYTES,
                    maximum_cells: 4160,
                    maximum_comparisons: catalogue.comparison_ceiling(),
                },
            )
            .map_err(CandidateChunkError::Section)?;
            if encoded.len() > MAXIMUM_FINITE_SECTION_BYTES {
                return Err(CandidateChunkError::OutputLimit);
            }
            if let Some(biome) = uniform_biome {
                cached_empty_section = Some((biome, encoded.clone()));
            }
            sections.extend_from_slice(&encoded);
            continue;
        }
        for &(idx, id) in bucket {
            blocks[usize::from(idx)] = id;
        }
        if !default_is_air {
            for (index, &id) in blocks.iter().enumerate() {
                if id != catalogue.air() {
                    let height = (section * 16 + index / 256 + 1) as u16;
                    let column = index % 256;
                    heights[0][column] = height;
                    if limits.ground_cover_id != Some(id) {
                        heights[1][column] = height;
                        if limits.leaves_id != Some(id) {
                            heights[2][column] = height;
                        }
                    }
                }
            }
        }
        let encoded = encode_section_with_catalogue(
            SectionInput {
                blocks: &blocks,
                biomes,
            },
            catalogue,
            SectionLimits {
                maximum_bytes: MAXIMUM_FINITE_SECTION_BYTES,
                maximum_cells: 4160,
                maximum_comparisons: catalogue.comparison_ceiling(),
            },
        )
        .map_err(CandidateChunkError::Section)?;
        for &(idx, _) in bucket {
            blocks[usize::from(idx)] = default_id;
        }
        if encoded.len() > MAXIMUM_FINITE_SECTION_BYTES {
            return Err(CandidateChunkError::OutputLimit);
        }
        sections.extend_from_slice(&encoded);
    }
    let payload = assemble_chunk_payload(
        snapshot.position,
        limits.maximum_output_bytes,
        &sections,
        &heights,
        light,
    )?;
    *credits = staged_credits;
    Ok(payload)
}

fn cached_uniform_light() -> Result<&'static [u8], CandidateChunkError> {
    static UNIFORM_LIGHT: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    if let Some(bytes) = UNIFORM_LIGHT.get() {
        return Ok(bytes.as_slice());
    }
    let geometry = ChunkGeometry::new(-64, 384).map_err(CandidateChunkError::Semantic)?;
    let light = encode_uniform_light(
        geometry,
        SemanticLimits {
            maximum_bytes: MAXIMUM_CHUNK_BYTES,
        },
    )
    .map_err(CandidateChunkError::Semantic)?;
    let _ = UNIFORM_LIGHT.set(light);
    UNIFORM_LIGHT
        .get()
        .map(Vec::as_slice)
        .ok_or(CandidateChunkError::AllocationCapacity)
}
fn assemble_chunk_payload(
    chunk: ChunkPos,
    maximum_output_bytes: usize,
    sections: &[u8],
    heights: &[[u16; 256]; 3],
    light: &[u8],
) -> Result<Vec<u8>, CandidateChunkError> {
    let geometry = ChunkGeometry::new(-64, 384).map_err(CandidateChunkError::Semantic)?;
    let semantic_limits = SemanticLimits {
        maximum_bytes: MAXIMUM_CHUNK_BYTES,
    };
    let [surface, motion, motion_without_leaves] = heights;
    let maps = [(1, surface), (4, motion), (5, motion_without_leaves)]
        .map(|(kind, columns)| pack_heightmap(kind, columns, geometry));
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
    payload.extend_from_slice(sections);
    payload.push(0); // no block entities in the restricted original air/stone model
    payload.extend_from_slice(light);
    Ok(payload)
}

/// Eight display-only empty/dark columns permit the center's initial mesh.
/// No editor, persisted terrain, projection debit or gameplay authority is created.
/// One original singleton-air section is encoded once and repeated 24 times.
pub fn render_loading_neighbors(
    center: ChunkPos,
    limits: CandidateChunkLimits,
) -> Result<Vec<Vec<u8>>, CandidateChunkError> {
    render_display_ring(center, 1, limits)
}

/// Display-only padding outside the nine resident chunks. These empty,
/// light-enabled columns support compiling the outer playable sections.
pub fn render_region_display_halo(
    center: ChunkPos,
    limits: CandidateChunkLimits,
) -> Result<Vec<Vec<u8>>, CandidateChunkError> {
    render_display_ring(center, 2, limits)
}

fn render_display_ring(
    center: ChunkPos,
    radius: i32,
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
        .try_reserve_exact((8 * radius) as usize)
        .map_err(|_| CandidateChunkError::AllocationCapacity)?;
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            if dx.abs().max(dz.abs()) != radius {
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
